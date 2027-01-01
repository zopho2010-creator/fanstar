//! Tells every gateway "this changed". It carries no content and may lose a notice: readers compare versions regularly.
//! Today it is the notification channel of PostgreSQL; replacing it only means replacing `run` (and Tx::commit).
use std::{
    collections::{BTreeSet, HashMap},
    sync::{
        Arc, Mutex, MutexGuard,
        atomic::{AtomicBool, AtomicU64, Ordering::SeqCst},
    },
    time::Duration,
};

use sqlx::postgres::PgListener;
use tokio::{sync::Notify, time::Instant};

use super::db::CHANNEL;

/// Notices may have been missed: compare everything.
pub const GAP: &str = "gap";

/// Who listens for what on this gateway: open pages, computers, and requests waiting for an answer from elsewhere.
#[derive(Clone, Default)]
pub struct Hub(Arc<Inner>);

#[derive(Default)]
struct Inner {
    ears: Mutex<HashMap<String, HashMap<u64, Arc<Mark>>>>,
    count: AtomicU64,
    closing: AtomicBool,
}
#[derive(Default)]
struct Mark {
    heard: Mutex<BTreeSet<String>>,
    wake: Notify,
}

fn lock<T>(what: &Mutex<T>) -> MutexGuard<'_, T> {
    what.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}
impl Mark {
    fn hear(&self, key: &str) {
        lock(&self.heard).insert(key.to_owned());
        self.wake.notify_one();
    }
}

impl Hub {
    pub fn ear(&self) -> Ear {
        let ear = Ear { hub: self.clone(), id: self.0.count.fetch_add(1, SeqCst), mark: Arc::default(), keys: BTreeSet::new() };
        lock(&self.0.ears).entry(GAP.to_owned()).or_default().insert(ear.id, ear.mark.clone());
        ear
    }
    pub fn tell(&self, key: &str) {
        if let Some(ears) = lock(&self.0.ears).get(key) {
            ears.values().for_each(|mark| mark.hear(key));
        }
    }
    /// Let every page and computer go, so they come back to another gateway.
    pub fn close(&self) {
        self.0.closing.store(true, SeqCst);
        self.tell(GAP);
    }
    pub fn closing(&self) -> bool {
        self.0.closing.load(SeqCst)
    }

    /// Passes on what the database announces, until the program ends.
    pub async fn run(&self, url: &str) {
        loop {
            match PgListener::connect(url).await {
                Ok(mut listener) => {
                    if listener.listen(CHANNEL).await.is_ok() {
                        self.tell(GAP);
                        // `None` means the connection was lost in between.
                        while let Ok(Some(notice)) = listener.try_recv().await {
                            notice.payload().split(' ').for_each(|key| self.tell(key));
                        }
                    }
                    tracing::warn!("notifications interrupted");
                }
                Err(error) => tracing::warn!("notifications interrupted: {error}"),
            }
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
    }
}

pub struct Ear {
    hub: Hub,
    id: u64,
    mark: Arc<Mark>,
    keys: BTreeSet<String>,
}

impl Ear {
    pub fn follow(&mut self, key: String) {
        lock(&self.hub.0.ears).entry(key.clone()).or_default().insert(self.id, self.mark.clone());
        self.keys.insert(key);
    }
    pub fn leave(&mut self, key: &str) {
        self.keys.remove(key);
        self.remove(key);
    }
    fn remove(&self, key: &str) {
        let mut ears = lock(&self.hub.0.ears);
        if let Some(marks) = ears.get_mut(key) {
            marks.remove(&self.id);
            if marks.is_empty() {
                ears.remove(key);
            }
        }
    }
    /// The keys that changed; empty when nothing did for this long.
    pub async fn wait(&self, at_most: Duration) -> BTreeSet<String> {
        let until = Instant::now() + at_most;
        loop {
            let heard = std::mem::take(&mut *lock(&self.mark.heard));
            if !heard.is_empty() || tokio::time::timeout_at(until, self.mark.wake.notified()).await.is_err() {
                return heard;
            }
        }
    }
}
impl Drop for Ear {
    fn drop(&mut self) {
        self.remove(GAP);
        self.keys.iter().for_each(|key| self.remove(key));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn an_ear_hears_what_it_follows_and_leaves_nothing_behind() {
        let hub = Hub::default();
        let mut ear = hub.ear();
        ear.follow("chat:1".into());
        hub.tell("chat:1");
        hub.tell("chat:2");
        hub.tell(GAP);
        assert_eq!(ear.wait(Duration::ZERO).await, BTreeSet::from(["chat:1".to_owned(), GAP.to_owned()]));
        assert!(ear.wait(Duration::from_millis(1)).await.is_empty());
        drop(ear);
        assert!(lock(&hub.0.ears).is_empty());
    }
}
