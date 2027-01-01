//! The number of the request that is being answered. It stands in the log of the gateway, goes to the database with whatever the
//! request sets going, and from there to the computer that does the work.
use tokio::task_local;

task_local! { static CURRENT: String; }

/// The number the client gave, when it is one, else a new one.
pub fn number(given: &str) -> String {
    let fits = (8..=64).contains(&given.len()) && given.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
    if fits { given.to_owned() } else { super::new_id("q") }
}
pub async fn within<T>(id: String, work: impl Future<Output = T>) -> T {
    CURRENT.scope(id, work).await
}
pub fn current() -> Option<String> {
    CURRENT.try_with(Clone::clone).ok()
}
