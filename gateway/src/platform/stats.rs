//! How well this installation runs: counts by the hour, without any content. Each gateway counts in memory and adds that to the
//! database now and then, so counting costs a request nothing.
use std::{
    collections::HashMap,
    path::Path,
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicI32, Ordering::Relaxed},
    },
};

use serde_json::{Value, json};
use sysinfo::{Disks, System};

use super::{App, DAY, Db, MINUTE, Res, new_id, now, q, qa, qs};

const HOUR: i64 = 60 * MINUTE;
const KEEP: i64 = 30 * DAY;
/// A message or answer took at most this long, in milliseconds.
const STEPS: [i64; 7] = [50, 100, 300, 1000, 3000, 10_000, i64::MAX];

type Key = (i64, &'static str, String);

#[derive(Clone)]
pub struct Stats(Arc<Inner>);
struct Inner {
    id: String,
    started_at: i64,
    pages: AtomicI32,
    counts: Mutex<HashMap<Key, i64>>,
    system: Mutex<Option<System>>,
}
impl Default for Stats {
    fn default() -> Self {
        Self(Arc::new(Inner {
            id: new_id("g"),
            started_at: now(),
            pages: AtomicI32::new(0),
            counts: Mutex::default(),
            system: Mutex::default(),
        }))
    }
}

/// An open page. It counts until it is dropped.
pub struct Open(Arc<Inner>);
impl Drop for Open {
    fn drop(&mut self) {
        self.0.pages.fetch_sub(1, Relaxed);
    }
}

impl Stats {
    pub fn count(&self, name: &'static str, key: impl Into<String>) {
        let hour = now() / HOUR * HOUR;
        *self.0.counts.lock().unwrap_or_else(PoisonError::into_inner).entry((hour, name, key.into())).or_default() += 1;
    }
    /// How long something took, as one of a few steps.
    pub fn took(&self, name: &'static str, ms: i64) {
        let step = STEPS.into_iter().find(|step| ms <= *step).unwrap_or(i64::MAX);
        self.count(name, step.to_string());
    }
    pub fn open(&self) -> Open {
        self.0.pages.fetch_add(1, Relaxed);
        Open(self.0.clone())
    }

    /// How busy this machine is: the processor since the last time, the memory, and the disk that `root` is on.
    fn load(&self, root: &Path) -> Value {
        let mut held = self.0.system.lock().unwrap_or_else(PoisonError::into_inner);
        if held.is_none() {
            *held = System::new().ok();
        }
        let Some(system) = held.as_mut() else { return Value::Null }; // not to be had here
        system.refresh_cpu_usage();
        system.refresh_memory();
        let root = std::path::absolute(root).unwrap_or_default();
        let disk = Disks::new_with_refreshed_list().ok().and_then(|disks| {
            let on = disks.iter().filter(|d| root.starts_with(d.mount_point())).max_by_key(|d| d.mount_point().as_os_str().len())?;
            Some([on.total_space().saturating_sub(on.available_space()), on.total_space()])
        });
        json!({"host": System::host_name().ok(), "cpu": system.global_cpu_usage().round(), "memory": [system.used_memory(), system.total_memory()], "disk": disk})
    }

    /// Add what was counted to the database, and say that this gateway is alive.
    pub async fn store(&self, db: &Db, root: &Path) -> Res<()> {
        let sql = "INSERT INTO gateways (id, version, started_at, pages, seen_at, load) VALUES ($1,$2,$3,$4,$5,$6) ON CONFLICT (id) DO UPDATE SET pages = $4, seen_at = $5, load = $6";
        q!(sql, &self.0.id, env!("CARGO_PKG_VERSION"), self.0.started_at, self.0.pages.load(Relaxed), now(), self.load(root))
            .execute(db)
            .await?;
        let counted = std::mem::take(&mut *self.0.counts.lock().unwrap_or_else(PoisonError::into_inner));
        if counted.is_empty() {
            return Ok(());
        }
        let mut rows: Vec<(Key, i64)> = counted.into_iter().collect();
        rows.sort(); // several gateways write the same rows: always in the same order
        let hours: Vec<i64> = rows.iter().map(|((hour, ..), _)| *hour).collect();
        let names: Vec<&str> = rows.iter().map(|((_, name, _), _)| *name).collect();
        let keys: Vec<&str> = rows.iter().map(|((.., key), _)| key.as_str()).collect();
        let counts: Vec<i64> = rows.iter().map(|(_, count)| *count).collect();
        let sql = "INSERT INTO counts (hour, name, key, count) SELECT * FROM unnest($1::bigint[], $2::text[], $3::text[], $4::bigint[]) \
                   ON CONFLICT (hour, name, key) DO UPDATE SET count = counts.count + excluded.count";
        let done = q!(sql, hours, names, keys, counts).execute(db).await;
        if done.is_err() {
            let mut held = self.0.counts.lock().unwrap_or_else(PoisonError::into_inner);
            rows.into_iter().for_each(|(key, count)| *held.entry(key).or_default() += count); // tried again with the next ones
        }
        done?;
        Ok(())
    }
}

/// All counts since then, `{name: {key: count}}`, and the gateways that run now.
pub async fn since(app: &App, from: i64) -> Res<Value> {
    app.stats.store(&app.db, app.files.root()).await?;
    let rows: Vec<(String, String, i64)> =
        qa!("SELECT name, key, sum(count)::bigint FROM counts WHERE hour >= $1 GROUP BY name, key", from / HOUR * HOUR)
            .fetch_all(&app.db)
            .await?;
    let mut counts = json!({});
    for (name, key, count) in rows {
        counts[name][key] = count.into();
    }
    let sql = "SELECT jsonb_build_object('version', version, 'started_at', started_at, 'pages', pages, 'load', load) FROM gateways WHERE seen_at > $1 ORDER BY started_at";
    let gateways: Vec<Value> = qs!(sql, now() - MINUTE).fetch_all(&app.db).await?;
    Ok(json!({"counts": counts, "gateways": gateways}))
}

pub async fn tidy(app: &App) -> Res<()> {
    q!("DELETE FROM counts WHERE hour < $1", now() - KEEP).execute(&app.db).await?;
    q!("DELETE FROM gateways WHERE seen_at < $1", now() - DAY).execute(&app.db).await?;
    Ok(())
}
