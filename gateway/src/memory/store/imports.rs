//! What was brought in from the notes of a program: one row for each time.
use serde_json::Value;
use sqlx::{FromRow, types::Json};

use crate::platform::{Conn, Db, Fail, Res, Tx, new_id, not_found, now, q, qa, qs};

#[derive(Debug, Clone, FromRow)]
pub struct Import {
    pub id: String,
    pub owner_id: String,
    pub machine_id: String,
    pub harness: String,
    pub bot_id: String,
    pub state: String,
    pub note: String,
    pub read: Json<Vec<String>>,
    pub saved: Json<Vec<Value>>,
    pub skipped: Json<Vec<Value>>,
    pub created_at: i64,
    pub touched_at: i64,
}

/// The owner is locked by the caller. Only one at a time for a program.
pub async fn begin(tx: &mut Tx, owner_id: &str, machine_id: &str, harness: &str, bot_id: &str) -> Res<String> {
    let sql = "SELECT EXISTS (SELECT 1 FROM memory_imports WHERE owner_id = $1 AND machine_id = $2 AND harness = $3 AND state = 'working')";
    if qs!(sql, owner_id, machine_id, harness).fetch_one(&mut **tx).await? {
        return Err(Fail::new(409, "busy", "正在导入，请等待完成"));
    }
    let id = new_id("imp");
    let sql =
        "INSERT INTO memory_imports (id, owner_id, machine_id, harness, bot_id, created_at, touched_at) VALUES ($1,$2,$3,$4,$5,$6,$6)";
    q!(sql, &id, owner_id, machine_id, harness, bot_id, now()).execute(&mut **tx).await?;
    Ok(id)
}
pub async fn get(conn: &mut Conn, owner_id: &str, id: &str) -> Res<Import> {
    let sql = "SELECT * FROM memory_imports WHERE id = $1 AND owner_id = $2";
    qa!(sql, id, owner_id).fetch_optional(conn).await?.ok_or_else(not_found)
}
/// Those of this program that count, the latest first.
pub async fn of(conn: &mut Conn, owner_id: &str, machine_id: &str, harness: &str) -> Res<Vec<Import>> {
    let sql = "SELECT * FROM memory_imports WHERE owner_id = $1 AND machine_id = $2 AND harness = $3 AND state IN ('working', 'done') \
               ORDER BY created_at DESC";
    Ok(qa!(sql, owner_id, machine_id, harness).fetch_all(conn).await?)
}
/// Whoever follows it says so. `quiet`: only when nobody did for so long.
pub async fn touch(db: &Db, id: &str, quiet: i64) -> Res<bool> {
    let sql = "UPDATE memory_imports SET touched_at = $2 WHERE id = $1 AND state = 'working' AND touched_at <= $2 - $3";
    Ok(q!(sql, id, now(), quiet).execute(db).await?.rows_affected() == 1)
}
pub async fn set(tx: &mut Tx, import: &Import) -> Res<()> {
    let sql = "UPDATE memory_imports SET state = $2, note = $3, read = $4, saved = $5, skipped = $6 WHERE id = $1";
    q!(sql, &import.id, &import.state, &import.note, &import.read, &import.saved, &import.skipped).execute(&mut **tx).await?;
    Ok(())
}
pub async fn forget(tx: &mut Tx, owner_id: &str) -> Res<()> {
    q!("DELETE FROM memory_imports WHERE owner_id = $1", owner_id).execute(&mut **tx).await?;
    Ok(())
}
