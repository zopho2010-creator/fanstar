//! Friends: the address book, requests and blocking. A friendship of two people is one row on each side; a Bot that was shared
//! with somebody is one row on theirs.
mod store;

use serde_json::Value;

use crate::platform::{App, Conn, DAY, Fail, Res, Tx, not_found, now};

pub async fn contacts(conn: &mut Conn, user_id: &str, since: i64) -> Res<Vec<Value>> {
    store::contacts(&mut *conn, user_id, since).await
}
pub async fn requests(conn: &mut Conn, user_id: &str, since: i64) -> Res<Vec<Value>> {
    store::requests(&mut *conn, user_id, since).await
}

async fn both(tx: &mut Tx, a: &str, b: &str) -> Res<(Option<String>, Option<String>)> {
    Ok((store::state(tx, a, b).await?, store::state(tx, b, a).await?))
}

/// May this user write to the other one? Call it with the user's own scope locked: ending a friendship locks it too.
pub async fn check_can_write(tx: &mut Tx, user_id: &str, other_id: &str) -> Res<()> {
    let (mine, theirs) = both(tx, user_id, other_id).await?;
    match (mine.as_deref(), theirs.as_deref()) {
        (Some("blocked"), _) => Err(Fail::new(403, "blocked_by_you", "你已拉黑对方，解除后才能发消息")),
        (_, Some("blocked")) => Err(Fail::new(403, "send_failed", "发送失败")), // deliberately without a reason
        (Some("friend"), Some("friend")) => Ok(()),
        _ => Err(Fail::new(403, "not_friends", "你们还不是好友，加好友后才能发消息")),
    }
}

pub async fn are_friends(tx: &mut Tx, a: &str, b: &str) -> Res<bool> {
    let (mine, theirs) = both(tx, a, b).await?;
    Ok(mine.as_deref() == Some("friend") && theirs.as_deref() == Some("friend"))
}

pub enum Asked {
    /// The other one had asked already: the caller makes them friends at once.
    Mutual,
    Sent,
    /// Looks sent and reaches nobody.
    Unheard,
}

pub async fn request(tx: &mut Tx, from: &str, to: &str, note: &str) -> Res<Asked> {
    if from == to {
        return Err(Fail::new(400, "yourself", "不能加自己为好友"));
    }
    tx.users([from, to]).await?;
    let (mine, theirs) = both(tx, from, to).await?;
    if mine.as_deref() == Some("friend") && theirs.as_deref() == Some("friend") {
        return Err(Fail::new(409, "already_friends", "你们已经是好友了"));
    }
    if mine.as_deref() == Some("blocked") {
        return Err(Fail::new(400, "blocked_by_you", "你已拉黑对方，请先解除"));
    }
    let blocked = theirs.as_deref() == Some("blocked");
    if !blocked && store::has_asked(tx, to, from).await? {
        return Ok(Asked::Mutual);
    }
    if store::last_request(tx, from, to).await?.is_some_and(|at| at > now() - 7 * DAY) {
        return Err(Fail::new(429, "asked_already", "已提交申请，7 天内只能申请一次"));
    }
    store::add_request(tx, from, to, note, if blocked { "ignored" } else { "pending" }).await?;
    Ok(if blocked { Asked::Unheard } else { Asked::Sent })
}

/// Who sent this request, while it is open.
pub async fn open_request(app: &App, user_id: &str, id: &str) -> Res<String> {
    store::open_request(&app.db, id, user_id).await?.ok_or_else(|| Fail::new(404, "request_closed", "该申请已处理"))
}

/// Re-checks under both users' locks that the request is still pending and neither side blocked the other.
pub async fn check_accept(tx: &mut Tx, user_id: &str, request_id: &str, from: &str) -> Res<()> {
    tx.users([user_id, from]).await?;
    if store::open_request(&mut **tx, request_id, user_id).await?.as_deref() != Some(from) {
        return Err(Fail::new(404, "request_closed", "该申请已处理"));
    }
    let (mine, theirs) = both(tx, user_id, from).await?;
    if mine.as_deref() == Some("blocked") {
        return Err(Fail::new(400, "blocked_by_you", "你已拉黑对方，请先解除"));
    }
    if theirs.as_deref() == Some("blocked") {
        return Err(Fail::new(404, "request_closed", "该申请已处理"));
    }
    Ok(())
}

pub async fn befriend(tx: &mut Tx, a: &str, b: &str) -> Res<()> {
    tx.users([a, b]).await?;
    for (one, other) in [(a, b), (b, a)] {
        store::set_state(tx, one, other, "friend").await?;
        store::close_requests(tx, one, other, "accepted").await?;
    }
    Ok(())
}

pub async fn ignore(app: &App, user_id: &str, id: &str) -> Res<()> {
    let from = open_request(app, user_id, id).await?;
    let mut tx = Tx::begin(&app.db).await?;
    store::close_requests(&mut tx, &from, user_id, "ignored").await?;
    tx.commit().await
}

/// Both sides are locked by the caller.
pub async fn unfriend(tx: &mut Tx, user_id: &str, other_id: &str) -> Res<()> {
    let (mine, theirs) = both(tx, user_id, other_id).await?;
    if mine.is_none() {
        return Err(not_found());
    }
    store::set_state(tx, user_id, other_id, "removed").await?;
    if theirs.as_deref() == Some("friend") {
        store::set_state(tx, other_id, user_id, "removed").await?;
    }
    Ok(())
}

/// A deleted account: everyone it knew (locked by the caller) is no longer its friend.
pub async fn drop_everyone(tx: &mut Tx, user_id: &str, known: &[String]) -> Res<()> {
    for other in known {
        for (one, two) in [(user_id, other.as_str()), (other.as_str(), user_id)] {
            if store::state(tx, one, two).await?.as_deref() == Some("friend") {
                store::set_state(tx, one, two, "removed").await?;
            }
            store::close_requests(tx, one, two, "ignored").await?;
        }
    }
    Ok(())
}

/// Every user this one has in the address book, or is in the address book of.
pub async fn everyone_known(app: &App, user_id: &str) -> Res<Vec<String>> {
    store::everyone_known(&app.db, user_id).await
}

pub async fn block(app: &App, user_id: &str, other_id: &str, on: bool) -> Res<()> {
    let mut tx = Tx::begin(&app.db).await?;
    tx.users([user_id, other_id]).await?;
    let (mine, theirs) = both(&mut tx, user_id, other_id).await?;
    if on {
        store::set_state(&mut tx, user_id, other_id, "blocked").await?;
        store::close_requests(&mut tx, other_id, user_id, "ignored").await?;
    } else if mine.as_deref() == Some("blocked") {
        // The other side was never told, so a friendship it still shows is simply back.
        let state = if theirs.as_deref() == Some("friend") { "friend" } else { "removed" };
        store::set_state(&mut tx, user_id, other_id, state).await?;
    }
    tx.commit().await
}

pub async fn set_remark(app: &App, user_id: &str, other_id: &str, remark: &str) -> Res<()> {
    let remark: String = remark.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(30).collect();
    let mut tx = Tx::begin(&app.db).await?;
    if !store::set_remark(&mut tx, user_id, other_id, Some(remark).filter(|r| !r.is_empty())).await? {
        return Err(not_found());
    }
    tx.commit().await
}
