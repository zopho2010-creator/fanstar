//! What many pages ask for at the same moment is worked out once. A message in a group reaches everybody there, and what they are
//! told about it is the same.
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use serde_json::Value;

use super::Res;

/// Everybody asks within moments; later it is worked out anew.
const KEPT: Duration = Duration::from_secs(3);

pub struct Piece {
    /// The version it shows.
    pub rev: i64,
    /// As it is sent to all of them.
    pub text: String,
    /// What each of them picks their own from.
    pub rest: Value,
}
type Slot = Arc<tokio::sync::Mutex<Option<Arc<Piece>>>>;

#[derive(Clone, Default)]
pub struct Share(Arc<Mutex<HashMap<String, (Instant, Slot)>>>);

impl Share {
    fn slot(&self, key: String) -> Slot {
        let mut all = self.0.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let now = Instant::now();
        all.retain(|_, (since, _)| now.duration_since(*since) < KEPT);
        all.entry(key).or_insert_with(|| (now, Slot::default())).1.clone()
    }
    /// The piece for this key, not older than version `least`. Whoever comes while it is being worked out waits for it.
    pub async fn get(&self, key: String, least: i64, make: impl Future<Output = Res<Piece>>) -> Res<Arc<Piece>> {
        let slot = self.slot(key);
        let mut held = slot.lock().await;
        if let Some(piece) = held.as_ref().filter(|p| p.rev >= least) {
            return Ok(piece.clone());
        }
        let piece = Arc::new(make.await?);
        *held = Some(piece.clone());
        Ok(piece)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicI64, Ordering};

    use serde_json::Value;

    use super::{Piece, Share};

    #[tokio::test]
    async fn works_it_out_once_and_again_for_something_newer() {
        let (share, made) = (Share::default(), AtomicI64::new(0));
        let ask = |least: i64| {
            share.get("chat".into(), least, async {
                tokio::task::yield_now().await;
                Ok(Piece { rev: 4 + made.fetch_add(1, Ordering::Relaxed), text: String::new(), rest: Value::Null })
            })
        };
        let (a, b, c) = tokio::join!(ask(3), ask(4), ask(4));
        assert_eq!((a.unwrap().rev, b.unwrap().rev, c.unwrap().rev, made.load(Ordering::Relaxed)), (4, 4, 4, 1));
        assert_eq!(ask(5).await.unwrap().rev, 5);
        assert_eq!(made.load(Ordering::Relaxed), 2);
    }
}
