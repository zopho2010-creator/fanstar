//! What the tests share: `World` (two gateways on one fresh database), `Page` (a signed-in client that keeps itself up to date
//! like the real one), `Computer` (the computer program without a Harness, driven by the test) and `FakeApi` (a model service).
mod api;
mod computer;
mod page;
mod pc;
mod world;

use std::{
    sync::{Mutex, MutexGuard, PoisonError},
    time::{Duration, Instant},
};

pub use api::{Asked, FakeApi, Reply};
pub use computer::{Computer, Order};
pub use page::{Chat, Page, State};
pub use pc::Pc;
pub use serde_json::{Value, json};
pub use sqlx;
pub use world::{World, program};

pub fn random() -> u64 {
    getrandom::u64().expect("random")
}

pub fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).expect("after 1970").as_millis() as i64
}

/// Repeat `check` until it gives something.
pub async fn until<T>(what: &str, seconds: u64, check: impl Fn() -> Option<T>) -> T {
    let end = Instant::now() + Duration::from_secs(seconds);
    loop {
        if let Some(value) = check() {
            return value;
        }
        assert!(Instant::now() < end, "waited in vain for: {what}");
        tokio::time::sleep(Duration::from_millis(15)).await;
    }
}

/// A failed test still tidies up, so a lock somebody panicked with is no obstacle.
fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
