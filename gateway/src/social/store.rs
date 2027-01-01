use serde_json::Value;
use sqlx::PgExecutor;

use crate::platform::{Db, Res, Tx, new_id, now, q, qs};

pub async fn contacts(db: impl PgExecutor<'_>, user_id: &str, since: i64) -> Res<Vec<Value>> {
    let sql = "SELECT jsonb_build_object('kind', other_kind, 'id', other_id, 'state', state, 'remark', remark) FROM contacts WHERE user_id = $1 AND rev > $2";
    Ok(qs!(sql, user_id, since).fetch_all(db).await?)
}
pub async fn requests(db: impl PgExecutor<'_>, user_id: &str, since: i64) -> Res<Vec<Value>> {
    let sql = "SELECT jsonb_build_object('id', id, 'from_id', from_id, 'note', note, 'state', state, 'created_at', created_at) \
               FROM friend_requests WHERE to_id = $1 AND rev > $2";
    Ok(qs!(sql, user_id, since).fetch_all(db).await?)
}

pub async fn state(tx: &mut Tx, user_id: &str, other_id: &str) -> Res<Option<String>> {
    let sql = "SELECT state FROM contacts WHERE user_id = $1 AND other_kind = 'user' AND other_id = $2";
    Ok(qs!(sql, user_id, other_id).fetch_optional(&mut **tx).await?)
}
pub async fn set_state(tx: &mut Tx, user_id: &str, other_id: &str, state: &str) -> Res<()> {
    let rev = tx.user(user_id).await?;
    let sql = "INSERT INTO contacts (user_id, other_kind, other_id, state, created_at, rev) VALUES ($1,'user',$2,$3,$4,$5) \
               ON CONFLICT (user_id, other_kind, other_id) DO UPDATE SET state = $3, rev = $5";
    q!(sql, user_id, other_id, state, now(), rev).execute(&mut **tx).await?;
    Ok(())
}
pub async fn set_remark(tx: &mut Tx, user_id: &str, other_id: &str, remark: Option<String>) -> Res<bool> {
    let rev = tx.user(user_id).await?;
    let sql = "UPDATE contacts SET remark = $3, rev = $4 WHERE user_id = $1 AND other_kind = 'user' AND other_id = $2";
    Ok(q!(sql, user_id, other_id, remark, rev).execute(&mut **tx).await?.rows_affected() > 0)
}
pub async fn everyone_known(db: &Db, user_id: &str) -> Res<Vec<String>> {
    let sql = "SELECT other_id FROM contacts WHERE user_id = $1 AND other_kind = 'user' UNION \
               SELECT user_id FROM contacts WHERE other_id = $1 AND other_kind = 'user'";
    Ok(qs!(sql, user_id).fetch_all(db).await?)
}

pub async fn last_request(tx: &mut Tx, from: &str, to: &str) -> Res<Option<i64>> {
    let sql = "SELECT max(created_at) FROM friend_requests WHERE from_id = $1 AND to_id = $2 AND state <> 'accepted'";
    Ok(qs!(sql, from, to).fetch_one(&mut **tx).await?)
}
pub async fn add_request(tx: &mut Tx, from: &str, to: &str, note: &str, state: &str) -> Res<()> {
    let rev = tx.user(to).await?;
    let sql = "INSERT INTO friend_requests (id, from_id, to_id, note, state, created_at, rev) VALUES ($1,$2,$3,$4,$5,$6,$7) \
               ON CONFLICT (from_id, to_id) WHERE state = 'pending' DO UPDATE SET note = $4, created_at = $6, rev = $7";
    q!(sql, new_id("r"), from, to, note, state, now(), rev).execute(&mut **tx).await?;
    Ok(())
}
pub async fn open_request(db: impl PgExecutor<'_>, id: &str, to: &str) -> Res<Option<String>> {
    Ok(qs!("SELECT from_id FROM friend_requests WHERE id = $1 AND to_id = $2 AND state = 'pending'", id, to).fetch_optional(db).await?)
}
pub async fn close_requests(tx: &mut Tx, from: &str, to: &str, state: &str) -> Res<()> {
    let rev = tx.user(to).await?;
    let sql = "UPDATE friend_requests SET state = $3, rev = $4 WHERE from_id = $1 AND to_id = $2 AND state = 'pending'";
    q!(sql, from, to, state, rev).execute(&mut **tx).await?;
    Ok(())
}
pub async fn has_asked(tx: &mut Tx, from: &str, to: &str) -> Res<bool> {
    let sql = "SELECT EXISTS (SELECT 1 FROM friend_requests WHERE from_id = $1 AND to_id = $2 AND state = 'pending')";
    Ok(qs!(sql, from, to).fetch_one(&mut **tx).await?)
}
