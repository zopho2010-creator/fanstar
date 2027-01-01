//! Keeps the server going: gets it ready, starts it again when it ends, and does what is chosen in the page of the administrator.
//! One thing at a time touches the running programs (`running`).
use std::{
    path::PathBuf,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::{Duration, Instant, SystemTime},
};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use time::{OffsetDateTime, UtcOffset};
use tokio::sync::{Mutex as Turn, Notify};

use crate::{
    awake::Hold,
    backup, control,
    database::Database,
    gateway::{Gateway, Keys},
    place::{Config, Place, Res, is_free, secret, text},
    programs::{self, Source},
    tailscale,
};

const LOOK: Duration = Duration::from_secs(2);
/// So often it is asked whether there is a newer version.
const NEWER: Duration = Duration::from_secs(12 * 3600);

/// For the client: which of the three steps, and how far.
#[derive(Clone, Copy, Serialize, PartialEq)]
#[serde(rename_all = "snake_case")]
enum At {
    Fetch,
    Database,
    Start,
    Ready,
    Failed,
}

/// What an administrator can choose.
#[derive(Deserialize, Clone)]
#[serde(tag = "what", rename_all = "snake_case")]
pub enum Order {
    Autostart { on: bool },
    Awake { on: bool },
    Backup { on: bool },
    Folder { folder: String },
    BackUp,
    Restore { name: String },
    Update,
    SignIn,
    Open,
}
impl Order {
    /// What takes a while, by the name the page knows it by.
    fn job(&self) -> Option<&'static str> {
        match self {
            Self::BackUp => Some("backup"),
            Self::Restore { .. } => Some("restore"),
            Self::Update => Some("update"),
            Self::SignIn => Some("sign_in"),
            Self::Open => Some("open"),
            _ => None,
        }
    }
}

struct Live {
    at: At,
    percent: u64,
    wrong: String,
    /// The first administrator is still to be made.
    open: bool,
    busy: Option<&'static str>,
    /// The last thing that did not work, and why.
    failed: Option<(&'static str, String)>,
    /// A page that somebody has to open for Tailscale.
    page: Option<String>,
    newest: Option<String>,
    asked: Option<Instant>,
}

struct Running {
    database: Database,
    gateway: Gateway,
}

pub struct Keeper {
    pub place: Place,
    pub key: String,
    setup: String,
    at: Mutex<String>,
    sources: Vec<Source>,
    config: Mutex<Config>,
    live: Mutex<Live>,
    running: Turn<Option<Running>>,
    hold: Option<Mutex<Hold>>,
    ending: Notify,
    /// When this program was written: later there may be a newer one in its place.
    born: Option<SystemTime>,
}

fn born() -> Option<SystemTime> {
    std::env::current_exe().and_then(std::fs::metadata).and_then(|m| m.modified()).ok()
}
fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Whatever is started from here ends with this program, however it ends.
fn end_together() -> Res<()> {
    let mut limits = win32job::ExtendedLimitInfo::new();
    limits.limit_kill_on_job_close();
    let job = win32job::Job::create_with_limit_info(&limits).map_err(text)?;
    job.assign_current_process().map_err(text)?;
    std::mem::forget(job); // open as long as this program lives
    Ok(())
}

pub async fn run(place: Place, beside: Option<PathBuf>) {
    say_nothing(&place); // after a power cut it still says that all is well
    let config = match place.config() {
        Ok(config) => config,
        Err(why) => {
            let _ = place.write("state.json", &json!({"at": At::Failed, "wrong": why}));
            tokio::time::sleep(Duration::from_secs(5)).await; // somebody sees it, and it is not tried without a pause
            return;
        }
    };
    let _ = end_together();
    let keeper = Arc::new(Keeper {
        key: secret(),
        setup: secret(),
        at: Mutex::default(),
        sources: programs::sources(&place, beside.as_deref()),
        config: Mutex::new(config),
        live: Mutex::new(Live {
            at: At::Fetch,
            percent: 0,
            wrong: String::new(),
            open: false,
            busy: None,
            failed: None,
            page: None,
            newest: None,
            asked: None,
        }),
        running: Turn::new(None),
        hold: Hold::new().map(Mutex::new),
        ending: Notify::new(),
        born: born(),
        place,
    });
    tokio::select! {
        () = keeper.work() => {}
        () = keeper.ending.notified() => {}
    }
    keeper.rest().await;
}

impl Keeper {
    pub fn end(&self) {
        self.ending.notify_one();
    }
    fn config(&self) -> Config {
        locked(&self.config).clone()
    }
    fn keep(&self, change: impl FnOnce(&mut Config)) -> Res<()> {
        let mut config = locked(&self.config);
        let mut new = config.clone();
        change(&mut new);
        self.place.write("config.json", &new).map_err(|e| format!("无法保存设置：{e}"))?;
        *config = new;
        Ok(())
    }
    fn say(&self, change: impl FnOnce(&mut Live)) {
        let mut live = locked(&self.live);
        change(&mut live);
        let config = locked(&self.config);
        let setup = (live.at == At::Ready && live.open).then_some(&self.setup);
        let now = json!({"at": live.at, "percent": live.percent, "wrong": live.wrong, "port": config.port, "setup": setup});
        let _ = self.place.write("state.json", &now);
    }

    async fn work(self: &Arc<Self>) {
        if let Err(why) = self.begin().await {
            self.say(|l| (l.at, l.wrong) = (At::Failed, why));
        }
        let mut pause = 5;
        loop {
            match self.prepare().await {
                Ok(()) => {
                    pause = 5;
                    self.look_after().await;
                }
                Err(why) => {
                    self.say(|l| (l.at, l.wrong) = (At::Failed, why));
                    tokio::time::sleep(Duration::from_secs(pause)).await;
                    pause = (pause * 2).min(300);
                }
            }
        }
    }
    /// What is chosen once: ports nobody uses, a password nobody knows, and where the backups go.
    async fn begin(self: &Arc<Self>) -> Res<()> {
        let mut config = self.config();
        if config.port == 0 {
            config.port = (8800..8900).find(|p| is_free(*p)).ok_or("没有可用的端口")?;
        }
        if config.password.is_empty() {
            config.password = secret();
        }
        if config.backups.as_os_str().is_empty() {
            config.backups = backup::usual_folder(&self.place);
        }
        self.keep(|c| *c = Config { wanted: true, ..config })?;
        self.hold_awake();
        *locked(&self.at) = control::serve(self.clone()).await?;
        Ok(())
    }
    fn hold_awake(&self) {
        if let Some(hold) = &self.hold {
            locked(hold).set(self.config().awake);
        }
    }
    fn programs(&self, version: &str) -> PathBuf {
        self.place.programs().join(version)
    }

    async fn prepare(self: &Arc<Self>) -> Res<()> {
        let mut running = self.running.lock().await;
        self.stop(&mut running).await;
        let has = self.config().version.filter(|v| self.programs(v).join("complete").exists());
        let version = match has {
            Some(version) => version,
            None => {
                self.say(|l| (l.at, l.percent, l.wrong) = (At::Fetch, 0, String::new()));
                let found = programs::newest(&self.sources).await?;
                self.fetch(&found).await?;
                self.keep(|c| c.version = Some(found.1.version.clone()))?;
                found.1.version
            }
        };
        self.say(|l| (l.at, l.percent, l.wrong) = (At::Database, l.percent.max(80), String::new()));
        let mut database = Database::new(&self.place, &version, &self.config())?;
        database.create().await?;
        self.say(|l| l.percent = 95);
        self.start_database(&mut database).await?;
        // A newer version was tried out when the power went.
        if let Some((_, name)) = self.config().trying {
            backup::restore(&self.place, &database, &self.config().backups, &name).await?;
            self.keep(|c| c.trying = None)?;
        }
        self.say(|l| (l.at, l.percent) = (At::Start, 0));
        match self.gateway(&version, &database).await {
            Ok(gateway) => *running = Some(Running { database, gateway }),
            Err(why) => {
                database.stop().await;
                return Err(why);
            }
        }
        self.ready(&running).await;
        Ok(())
    }
    async fn fetch(self: &Arc<Self>, found: &(Source, programs::Offer)) -> Res<PathBuf> {
        let own = self.clone();
        // Unpacking is most of the second step.
        programs::install(&self.place, found, move |unpacking, percent| {
            let next = if unpacking { (At::Database, percent * 8 / 10) } else { (At::Fetch, percent) };
            let changed = { locked(&own.live).percent != next.1 };
            if changed && locked(&own.live).at != At::Ready {
                own.say(|l| (l.at, l.percent) = next);
            }
        })
        .await
    }
    async fn start_database(&self, database: &mut Database) -> Res<()> {
        database.start().await?;
        if database.port() != self.config().database_port {
            self.keep(|c| c.database_port = database.port())?;
        }
        Ok(())
    }
    async fn gateway(&self, version: &str, database: &Database) -> Res<Gateway> {
        let (config, at) = (self.config(), locked(&self.at).clone());
        for _ in 0..20 {
            if is_free(config.port) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(500)).await; // the one before may still be letting go
        }
        if !is_free(config.port) {
            return Err(format!("端口 {} 被其他程序占用。请关闭该程序，或重新启动电脑", config.port));
        }
        let keys = Keys { keeper: &at, key: &self.key, setup: &self.setup };
        Gateway::start(&self.place, &self.programs(version), &config, &database.url(), &keys).await
    }
    async fn ready(&self, running: &Option<Running>) {
        let open = match running {
            Some(r) => r.gateway.get("/api/setup").await.is_some_and(|said| said["open"] == true),
            None => false,
        };
        if !open && !self.config().settled {
            let _ = self.keep(|c| c.settled = true);
        }
        self.say(|l| (l.at, l.percent, l.wrong, l.open) = (At::Ready, 100, String::new(), open));
    }
    async fn stop(&self, running: &mut Option<Running>) {
        if let Some(mut was) = running.take() {
            was.gateway.stop().await;
            was.database.stop().await;
        }
    }
    async fn rest(&self) {
        // Something that takes long is not waited for: whatever it left half done is taken back at the next start.
        if let Ok(mut running) = tokio::time::timeout(Duration::from_secs(20), self.running.lock()).await {
            self.stop(&mut running).await;
        }
        say_nothing(&self.place);
    }

    /// Returns when something has ended that must be started again.
    async fn look_after(self: &Arc<Self>) {
        let mut turns = 0u32;
        loop {
            tokio::time::sleep(LOOK).await;
            turns += 1;
            {
                let mut running = self.running.lock().await;
                let Some(now) = running.as_mut() else { return };
                let gone = now.gateway.ended() || (turns.is_multiple_of(15) && !now.database.is_there().await);
                if gone {
                    return;
                }
                if locked(&self.live).open {
                    self.ready(&running).await;
                }
            }
            if turns == 1 {
                self.same_address().await;
            }
            let quiet = locked(&self.live).busy.is_none();
            let config = self.config();
            if quiet && config.backup && config.settled && backup::is_due(config.backed_up, here(OffsetDateTime::now_utc())) {
                // One that failed is tried again after an hour, not every two seconds.
                if turns == 1 || turns.is_multiple_of(1800) || config.backup_failed.is_none() {
                    let _ = self.change(Order::BackUp).await;
                }
            } else if quiet && turns > 30 && self.born.is_some() && born().is_some_and(|b| Some(b) != self.born) {
                // A newer version of this program lies in its place. The client starts it.
                self.end();
                std::future::pending::<()>().await;
            }
            if quiet && locked(&self.live).asked.is_none_or(|at| at.elapsed() > NEWER) {
                let newest = programs::newest(&self.sources).await.ok().map(|(_, offer)| offer.version);
                let mut live = locked(&self.live);
                (live.newest, live.asked) = (newest.or(live.newest.take()), Some(Instant::now()));
            }
        }
    }

    /// The address that phones know leads here again after the computer got another name or the entry was lost.
    async fn same_address(self: &Arc<Self>) {
        let (config, net) = (self.config(), tailscale::state().await);
        if let Some(address) = config.address
            && net.signed_in
            && !tailscale::leads_here(&address, &net.name, config.port).await
        {
            let _ = self.change(Order::Open).await;
        }
    }

    // ---- the page of the administrator

    pub async fn told(&self) -> Value {
        let config = self.config();
        let net = tailscale::state().await;
        let (folder, own) = (config.backups.clone(), config.clone());
        let list = tokio::task::spawn_blocking(move || backup::list(&folder)).await.unwrap_or_default();
        let live = locked(&self.live);
        let newer = live.newest.as_ref().filter(|n| own.version.as_ref().is_some_and(|v| programs::order(n, v).is_gt()));
        json!({
            "name": std::env::var("COMPUTERNAME").unwrap_or_default(),
            "version": own.version,
            "newer": newer,
            "checked": live.newest.is_some(),
            "address": own.address,
            "tailscale": net,
            "page": live.page,
            "autostart": own.autostart,
            "awake": own.awake,
            "backup": {"on": own.backup, "folder": own.backups, "last": (own.backed_up > 0).then_some(own.backed_up), "failed": own.backup_failed, "list": list},
            "busy": live.busy,
            "failed": live.failed.as_ref().map(|(what, why)| json!({"what": what, "why": why})),
        })
    }

    pub async fn change(self: &Arc<Self>, order: Order) -> Res<()> {
        let Some(job) = order.job() else {
            return match order {
                Order::Autostart { on } => self.keep(|c| c.autostart = on),
                Order::Awake { on } => {
                    self.keep(|c| c.awake = on)?;
                    self.hold_awake();
                    Ok(())
                }
                Order::Backup { on } => self.keep(|c| c.backup = on),
                Order::Folder { folder } => {
                    let folder = backup::check(&self.place, &folder).await?;
                    // The next night begins there with a whole one.
                    self.keep(|c| (c.backups, c.backup_failed) = (folder, None))
                }
                _ => Ok(()),
            };
        };
        // The one of last night began by itself: nobody has to know about it.
        for _ in 0..150 {
            if locked(&self.live).busy != Some("backup") {
                break;
            }
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
        {
            let mut live = locked(&self.live);
            if live.busy.is_some() {
                return Err("正在进行其他操作，请稍后重试".into());
            }
            (live.busy, live.failed, live.page) = (Some(job), None, None);
        }
        let own = self.clone();
        tokio::spawn(async move {
            let done = own.perform(&order).await;
            let mut live = locked(&own.live);
            (live.busy, live.page) = (None, None);
            live.failed = done.err().map(|why| (job, why));
        });
        Ok(())
    }
    async fn perform(self: &Arc<Self>, order: &Order) -> Res<()> {
        let page = |url: String| locked(&self.live).page = Some(url);
        match order {
            Order::BackUp => self.back_up().await.map(drop),
            Order::Restore { name } => self.restore(name).await,
            Order::Update => self.update().await,
            Order::SignIn => tailscale::sign_in(page).await,
            Order::Open => {
                let address = tailscale::open(self.config().port, page).await?;
                self.keep(|c| c.address = Some(address))?;
                self.start_again().await
            }
            _ => Ok(()),
        }
    }
    /// The gateway reads its settings only when it starts.
    async fn start_again(&self) -> Res<()> {
        let mut running = self.running.lock().await;
        let Some(now) = running.as_mut() else { return Ok(()) };
        now.gateway.stop().await;
        now.gateway = self.gateway(&self.config().version.unwrap_or_default(), &now.database).await?;
        Ok(())
    }
    async fn back_up(&self) -> Res<String> {
        let (running, config) = (self.running.lock().await, self.config());
        let Some(now) = running.as_ref() else { return Err("服务器没有运行".into()) };
        let done = backup::make(&self.place, &now.database, &config.backups).await;
        let failed = done.as_ref().err().cloned();
        self.keep(|c| {
            if failed.is_none() {
                c.backed_up = backup::now();
            }
            c.backup_failed = failed;
        })?;
        done
    }
    async fn restore(&self, name: &str) -> Res<()> {
        // What is there now is not lost either.
        let before = self.back_up().await?;
        let (mut running, config) = (self.running.lock().await, self.config());
        let Some(now) = running.as_mut() else { return Err("服务器没有运行".into()) };
        let version = config.version.unwrap_or_default();
        now.gateway.stop().await;
        let done = async {
            backup::restore(&self.place, &now.database, &config.backups, name).await?;
            self.gateway(&version, &now.database).await
        };
        match done.await {
            Ok(gateway) => now.gateway = gateway,
            Err(why) => {
                backup::restore(&self.place, &now.database, &config.backups, &before).await?;
                now.gateway = self.gateway(&version, &now.database).await?;
                return Err(format!("未能恢复，数据没有改变：{why}"));
            }
        }
        self.ready(&running).await;
        Ok(())
    }
    async fn update(self: &Arc<Self>) -> Res<()> {
        let found = programs::newest(&self.sources).await?;
        let (old, new) = (self.config().version.unwrap_or_default(), found.1.version.clone());
        if programs::order(&new, &old).is_le() {
            return Ok(());
        }
        self.fetch(&found).await?;
        let before = self.back_up().await.map_err(|e| format!("未能备份，没有升级：{e}"))?;
        let mut running = self.running.lock().await;
        self.keep(|c| c.trying = Some((new.clone(), before.clone())))?;
        self.stop(&mut running).await;
        match self.start_version(&new).await {
            Ok(started) => {
                *running = Some(started);
                self.keep(|c| (c.version, c.trying) = (Some(new.clone()), None))?;
                programs::tidy(&self.place, &[&new, &old]);
                Ok(())
            }
            Err(why) => {
                let mut database = Database::new(&self.place, &old, &self.config())?;
                self.start_database(&mut database).await?;
                backup::restore(&self.place, &database, &self.config().backups, &before).await?;
                self.keep(|c| c.trying = None)?;
                let gateway = self.gateway(&old, &database).await?;
                *running = Some(Running { database, gateway });
                Err(format!("新版本无法启动，已恢复原版本：{why}"))
            }
        }
    }
    async fn start_version(&self, version: &str) -> Res<Running> {
        let mut database = Database::new(&self.place, version, &self.config())?;
        let started = async {
            self.start_database(&mut database).await?;
            self.gateway(version, &database).await
        };
        match started.await {
            Ok(gateway) => Ok(Running { database, gateway }),
            Err(why) => {
                database.stop().await;
                Err(why)
            }
        }
    }
}

fn say_nothing(place: &Place) {
    for file in ["state.json", "control.json"] {
        let _ = std::fs::remove_file(place.root.join(file));
    }
}
/// By the clock of this computer.
fn here(at: OffsetDateTime) -> OffsetDateTime {
    at.to_offset(UtcOffset::current_local_offset().unwrap_or(UtcOffset::UTC))
}
/// Chosen by somebody who then thought better of it: the client asks again next time. Nothing that anybody made is touched.
pub fn forget(place: &Place) {
    if let Ok(config) = place.config()
        && !config.settled
    {
        let _ = place.write("config.json", &Config { wanted: false, ..config });
    }
}
/// What lies outside of our folders goes with the program; the data stays.
pub async fn leave(place: &Place) {
    if let Some(address) = place.config().ok().and_then(|c| c.address) {
        tailscale::close(&address).await;
    }
    place.unlink();
}
