use std::collections::BTreeMap;

use fan_protocol::{Awake, Harness, Limits, Place, Range, Update};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::{AssertSqlSafe, FromRow, PgExecutor, types::Json};

use super::Greeting;
use crate::platform::{Db, MINUTE, Res, Tx, new_id, now, q, qa, qs, trace};

/// Id, operation, arguments, and the request that asks.
pub type Asked = (String, String, Value, Option<String>);

#[derive(Debug, Clone, FromRow)]
pub struct Machine {
    pub id: String,
    pub owner_id: String,
    pub name: String,
    pub platform: String,
    pub build: String,
    pub files: Json<BTreeMap<String, String>>,
    pub protocol: Option<i64>,
    pub journal_id: Option<String>,
    pub harnesses: Json<Vec<Harness>>,
    pub online: bool,
    pub conn: Option<String>,
    pub removed: bool,
    /// It takes a newer program without being asked.
    pub auto_update: bool,
    awake: String,
    /// Its screen can be switched off.
    pub screen: bool,
}

impl Machine {
    pub fn awake(&self) -> Awake {
        match self.awake.as_str() {
            "off" => Awake::Off,
            "always" => Awake::Always,
            _ => Awake::Work,
        }
    }
    pub fn harness(&self, id: &str) -> Option<&Harness> {
        self.harnesses.iter().find(|h| h.id == id)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Folder {
    pub path: String,
    #[serde(default)]
    pub write: bool,
}
/// What a friend may do on a computer: have Bots of their own there.
#[derive(Debug, Clone, FromRow)]
pub struct Share {
    pub machine_id: String,
    pub user_id: String,
    pub owner_id: String,
    /// The programs they may use.
    pub harnesses: Json<Vec<String>>,
    pub level: String,
    pub folders: Json<Vec<Folder>>,
    /// They may see what is left of the quota.
    pub show_quota: bool,
}
impl Share {
    /// What it comes to for a run in this folder.
    pub fn limits(&self, workspace: &Place) -> Limits {
        let mut range = Range { write: vec![workspace.clone()], read: vec![] };
        match self.level.as_str() {
            // Commands cannot be kept inside a folder, so a range would only pretend.
            "commands" => return Limits { commands: true, range: None },
            "folders" => {
                for folder in &self.folders.0 {
                    let place = Place::Directory(folder.path.clone());
                    if folder.write { range.write.push(place) } else { range.read.push(place) }
                }
            }
            _ => {}
        }
        Limits { commands: false, range: Some(range) }
    }
}

#[derive(Debug, Clone, FromRow, Serialize)]
pub struct Pairing {
    #[serde(skip)]
    pub credential_hash: String,
    pub name: String,
    pub platform: String,
    pub ip: String,
    /// Which computer it is, whatever its name. Older programs do not say.
    #[serde(skip)]
    pub device: Option<String>,
}

const MACHINE: &str = "SELECT id, owner_id, name, platform, build, files, protocol, journal_id, harnesses, online, conn, removed_at IS NOT NULL AS removed, auto_update, awake, screen FROM machines ";

fn sql(rest: &str) -> AssertSqlSafe<String> {
    AssertSqlSafe(format!("{MACHINE}{rest}"))
}

// pairing

pub async fn add_pairing(db: &Db, code_hash: &str, row: &Pairing, expires_at: i64) -> Res<()> {
    // Asking again gives a new code for the same computer; the old one is void.
    let sql = "INSERT INTO pairings (code_hash, credential_hash, name, platform, ip, expires_at, device) VALUES ($1,$2,$3,$4,$5,$6,$7) \
               ON CONFLICT (credential_hash) DO UPDATE SET code_hash = $1, name = $3, platform = $4, ip = $5, expires_at = $6, device = $7";
    q!(sql, code_hash, &row.credential_hash, &row.name, &row.platform, &row.ip, expires_at, &row.device).execute(db).await?;
    Ok(())
}
pub async fn pairing(db: &Db, code_hash: &str) -> Res<Option<Pairing>> {
    let sql = "SELECT credential_hash, name, platform, ip, device FROM pairings WHERE code_hash = $1 AND expires_at > $2";
    Ok(qa!(sql, code_hash, now()).fetch_optional(db).await?)
}
pub async fn take_pairing(tx: &mut Tx, code_hash: &str) -> Res<Option<Pairing>> {
    let sql = "DELETE FROM pairings WHERE code_hash = $1 AND expires_at > $2 RETURNING credential_hash, name, platform, ip, device";
    Ok(qa!(sql, code_hash, now()).fetch_optional(&mut **tx).await?)
}

// machines

pub async fn add(tx: &mut Tx, owner_id: &str, name: &str, row: &Pairing) -> Res<String> {
    let (id, rev) = (new_id("pc"), tx.user(owner_id).await?);
    let sql =
        "INSERT INTO machines (id, owner_id, name, credential_hash, platform, created_at, rev, device) VALUES ($1,$2,$3,$4,$5,$6,$7,$8)";
    q!(sql, &id, owner_id, name, &row.credential_hash, &row.platform, now(), rev, &row.device).execute(&mut **tx).await?;
    Ok(id)
}
/// The one of its owner that is this very computer. The program there was set up anew, or it would not ask.
pub async fn same(db: impl PgExecutor<'_>, owner_id: &str, row: &Pairing) -> Res<Option<String>> {
    let sql =
        "SELECT id FROM machines WHERE owner_id = $1 AND device = $2 AND removed_at IS NULL ORDER BY last_seen_at DESC NULLS LAST LIMIT 1";
    Ok(qs!(sql, owner_id, &row.device).fetch_optional(db).await?)
}
pub async fn replace(tx: &mut Tx, owner_id: &str, id: &str, row: &Pairing) -> Res<bool> {
    let rev = tx.user(owner_id).await?;
    let sql = "UPDATE machines SET credential_hash = $3, platform = $4, rev = $5, online = false, conn = NULL, device = coalesce($6, device) \
               WHERE id = $1 AND owner_id = $2 AND removed_at IS NULL AND (NOT online OR device = $6)";
    Ok(q!(sql, id, owner_id, &row.credential_hash, &row.platform, rev, &row.device).execute(&mut **tx).await?.rows_affected() > 0)
}
pub async fn changed(db: impl PgExecutor<'_>, owner_id: &str, since: i64) -> Res<Vec<Value>> {
    let sql = "SELECT jsonb_build_object('id', id, 'name', name, 'platform', platform, 'version', version, 'protocol', protocol, 'harnesses', harnesses, \
               'online', online, 'build', build, 'files', files, 'update', host_update, 'last_seen_at', last_seen_at, 'created_at', created_at, 'removed', removed_at IS NOT NULL, 'known', device IS NOT NULL, \
               'auto_update', auto_update, 'awake', awake, 'screen', screen, 'directories', \
               (SELECT coalesce(jsonb_agg(path ORDER BY last_used_at DESC), '[]') FROM machine_dirs d WHERE d.machine_id = m.id)) \
               FROM machines m WHERE owner_id = $1 AND rev > $2 ORDER BY created_at";
    Ok(qs!(sql, owner_id, since).fetch_all(db).await?)
}
pub async fn get(db: impl PgExecutor<'_>, id: &str) -> Res<Option<Machine>> {
    Ok(qa!(sql("WHERE id = $1"), id).fetch_optional(db).await?)
}
pub async fn many(db: impl PgExecutor<'_>, ids: &[String]) -> Res<Vec<Machine>> {
    Ok(qa!(sql("WHERE id = ANY($1)"), ids).fetch_all(db).await?)
}
pub async fn by_credential(db: &Db, hash: &str) -> Res<Option<Machine>> {
    Ok(qa!(sql("WHERE credential_hash = $1 AND removed_at IS NULL"), hash).fetch_optional(db).await?)
}
pub async fn credential_hash(db: &Db, id: &str) -> Res<Option<String>> {
    Ok(qs!("SELECT credential_hash FROM machines WHERE id = $1 AND removed_at IS NULL", id).fetch_optional(db).await?)
}
pub async fn of_owner(tx: &mut Tx, owner_id: &str) -> Res<Vec<String>> {
    Ok(qs!("SELECT id FROM machines WHERE owner_id = $1 AND removed_at IS NULL", owner_id).fetch_all(&mut **tx).await?)
}
pub async fn rename(tx: &mut Tx, owner_id: &str, id: &str, name: &str) -> Res<()> {
    let rev = tx.user(owner_id).await?;
    q!("UPDATE machines SET name = $2, rev = $3 WHERE id = $1", id, name, rev).execute(&mut **tx).await?;
    Ok(())
}
/// What is `None` stays as it is.
pub async fn set_up(tx: &mut Tx, owner_id: &str, id: &str, auto_update: Option<bool>, awake: Option<Awake>) -> Res<()> {
    let rev = tx.user(owner_id).await?;
    let awake = awake.map(|a| match a {
        Awake::Off => "off",
        Awake::Work => "work",
        Awake::Always => "always",
    });
    let sql = "UPDATE machines SET auto_update = coalesce($2, auto_update), awake = coalesce($3, awake), rev = $4 WHERE id = $1";
    q!(sql, id, auto_update, awake, rev).execute(&mut **tx).await?;
    Ok(())
}
pub async fn remove(tx: &mut Tx, owner_id: &str, id: &str) -> Res<()> {
    let rev = tx.user(owner_id).await?;
    q!("UPDATE machines SET removed_at = $2, online = false, conn = NULL, rev = $3 WHERE id = $1", id, now(), rev)
        .execute(&mut **tx)
        .await?;
    Ok(())
}
pub async fn used_directory(tx: &mut Tx, owner_id: &str, id: &str, path: &str) -> Res<()> {
    let rev = tx.user(owner_id).await?;
    let sql = "INSERT INTO machine_dirs (machine_id, path, last_used_at) VALUES ($1,$2,$3) ON CONFLICT (machine_id, path) DO UPDATE SET last_used_at = $3";
    q!(sql, id, path, now()).execute(&mut **tx).await?;
    q!("UPDATE machines SET rev = $2 WHERE id = $1", id, rev).execute(&mut **tx).await?;
    Ok(())
}
pub async fn forget_directory(tx: &mut Tx, owner_id: &str, id: &str, path: &str) -> Res<()> {
    let rev = tx.user(owner_id).await?;
    q!("DELETE FROM machine_dirs WHERE machine_id = $1 AND path = $2", id, path).execute(&mut **tx).await?;
    q!("UPDATE machines SET rev = $2 WHERE id = $1", id, rev).execute(&mut **tx).await?;
    Ok(())
}

// online

pub async fn count_online(db: &Db) -> Res<(i64, i64)> {
    Ok(qa!("SELECT count(*) FILTER (WHERE online), count(*) FROM machines WHERE removed_at IS NULL").fetch_one(db).await?)
}

pub async fn per_owner(db: &Db) -> Res<Vec<(String, i64)>> {
    Ok(qa!("SELECT owner_id, count(*) FROM machines WHERE removed_at IS NULL GROUP BY owner_id").fetch_all(db).await?)
}
pub async fn last_seen(db: &Db, id: &str) -> Res<Option<i64>> {
    Ok(qs!("SELECT last_seen_at FROM machines WHERE id = $1", id).fetch_one(db).await?)
}
pub async fn connected(tx: &mut Tx, machine: &Machine, hello: &Greeting<'_>, until: i64) -> Res<()> {
    let rev = tx.user(&machine.owner_id).await?;
    let sql = "UPDATE machines SET online = true, online_until = $2, conn = $3, protocol = $4, version = $5, journal_id = $6, platform = $7, harnesses = $8, \
               last_seen_at = $9, rev = $10, build = $11, host_update = $12, device = coalesce($13, device), files = $14, \
               screen = $15, \
               update_next = CASE WHEN $12::jsonb IS NULL THEN 0 ELSE update_next END WHERE id = $1 AND removed_at IS NULL";
    let harnesses = Json(hello.harnesses);
    q!(sql, &machine.id, until, hello.conn, hello.protocol, hello.version, hello.journal_id, hello.platform, harnesses, now(), rev)
        .bind(hello.build)
        .bind(hello.update.map(Json))
        .bind(hello.device)
        .bind(Json(hello.files))
        .bind(hello.screen)
        .execute(&mut **tx)
        .await?;
    Ok(())
}
pub async fn set_harnesses(tx: &mut Tx, machine: &Machine, harnesses: &[Harness], update: Option<&Update>) -> Res<()> {
    let rev = tx.user(&machine.owner_id).await?;
    // An update that fails while the computer stays connected was not fetched whole: another time it may be.
    let sql = "UPDATE machines SET harnesses = $2, host_update = $3, rev = $4, update_next = CASE WHEN $3::jsonb->>'state' = 'failed' \
               AND coalesce(host_update->>'state', '') <> 'failed' THEN $5 ELSE update_next END WHERE id = $1";
    q!(sql, &machine.id, Json(harnesses), update.map(Json), rev, now() + 60 * MINUTE).execute(&mut **tx).await?;
    Ok(())
}
pub async fn all_online(db: &Db) -> Res<Vec<Machine>> {
    Ok(qa!(sql("WHERE online AND removed_at IS NULL")).fetch_all(db).await?)
}
/// Several gateways ask this at the same time: one of them gets it. No version is tried more than three times.
pub async fn try_version(db: &Db, id: &str, version: &str) -> Res<bool> {
    let sql = "UPDATE machines SET update_tries = CASE WHEN update_tried = $2 THEN update_tries + 1 ELSE 1 END, update_tried = $2, update_next = NULL \
               WHERE id = $1 AND online AND coalesce(host_update->>'state', '') NOT IN ('fetching', 'waiting') \
               AND (update_tried IS DISTINCT FROM $2 OR (update_tries < 3 AND update_next <= $3))";
    Ok(q!(sql, id, version, now()).execute(db).await?.rows_affected() > 0)
}
pub async fn tried_by_hand(db: &Db, id: &str, version: &str) -> Res<()> {
    q!("UPDATE machines SET update_tried = $2, update_tries = 1, update_next = NULL WHERE id = $1", id, version).execute(db).await?;
    Ok(())
}
pub async fn try_again_soon(db: &Db, id: &str) -> Res<()> {
    q!("UPDATE machines SET update_next = $2 WHERE id = $1", id, now() + 10 * MINUTE).execute(db).await?;
    Ok(())
}
pub async fn beat(db: &Db, id: &str, conn: &str, until: i64) -> Res<bool> {
    let sql = "UPDATE machines SET online_until = $3, last_seen_at = $4 WHERE id = $1 AND conn = $2 AND online AND removed_at IS NULL";
    Ok(q!(sql, id, conn, until, now()).execute(db).await?.rows_affected() > 0)
}
/// Without a connection: only when its lease has run out.
pub async fn offline(tx: &mut Tx, machine: &Machine, conn: Option<&str>) -> Res<bool> {
    let rev = tx.user(&machine.owner_id).await?;
    let sql = "UPDATE machines SET online = false, conn = NULL, rev = $4 WHERE id = $1 AND online AND (conn = $2 OR ($2 IS NULL AND online_until < $3))";
    Ok(q!(sql, &machine.id, conn, now(), rev).execute(&mut **tx).await?.rows_affected() > 0)
}
pub async fn silent(db: &Db) -> Res<Vec<Machine>> {
    Ok(qa!(sql("WHERE online AND online_until < $1"), now()).fetch_all(db).await?)
}

// shares

const SHARE: &str =
    "SELECT machine_id, user_id, owner_id, harnesses, level, folders, show_quota FROM machine_shares WHERE revoked_at IS NULL AND ";

pub async fn share(db: impl PgExecutor<'_>, machine_id: &str, user_id: &str) -> Res<Option<Share>> {
    let sql = format!("{SHARE} machine_id = $1 AND user_id = $2");
    Ok(qa!(AssertSqlSafe(sql), machine_id, user_id).fetch_optional(db).await?)
}
pub async fn shared_with(db: impl PgExecutor<'_>, machine_id: &str) -> Res<Vec<String>> {
    let sql = "SELECT user_id FROM machine_shares WHERE machine_id = $1 AND revoked_at IS NULL ORDER BY user_id";
    Ok(qs!(sql, machine_id).fetch_all(db).await?)
}
/// In both directions; without `other` all that this person has given or got.
pub async fn shares_of(db: impl PgExecutor<'_>, user_id: &str, other: Option<&str>) -> Res<Vec<Share>> {
    let sql = format!(
        "{SHARE} ((owner_id = $1 AND ($2::text IS NULL OR user_id = $2)) OR (user_id = $1 AND ($2::text IS NULL OR owner_id = $2))) ORDER BY machine_id, user_id"
    );
    Ok(qa!(AssertSqlSafe(sql), user_id, other).fetch_all(db).await?)
}
pub async fn set_share(tx: &mut Tx, s: &Share) -> Res<()> {
    let (owner_rev, user_rev) = (tx.user(&s.owner_id).await?, tx.user(&s.user_id).await?);
    let sql = "INSERT INTO machine_shares (machine_id, user_id, owner_id, harnesses, level, folders, show_quota, created_at, owner_rev, user_rev) \
               VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10) ON CONFLICT (machine_id, user_id) DO UPDATE SET harnesses = $4, level = $5, folders = $6, \
               show_quota = $7, revoked_at = NULL, owner_rev = $9, user_rev = $10";
    q!(sql, &s.machine_id, &s.user_id, &s.owner_id, &s.harnesses, &s.level, &s.folders, s.show_quota, now(), owner_rev, user_rev)
        .execute(&mut **tx)
        .await?;
    Ok(())
}
pub async fn revoke(tx: &mut Tx, s: &Share) -> Res<()> {
    let (owner_rev, user_rev) = (tx.user(&s.owner_id).await?, tx.user(&s.user_id).await?);
    let sql = "UPDATE machine_shares SET revoked_at = $3, owner_rev = $4, user_rev = $5 WHERE machine_id = $1 AND user_id = $2 AND revoked_at IS NULL";
    q!(sql, &s.machine_id, &s.user_id, now(), owner_rev, user_rev).execute(&mut **tx).await?;
    Ok(())
}
/// This friend reads the computer again.
pub async fn touch_share(tx: &mut Tx, machine_id: &str, user_id: &str) -> Res<()> {
    let rev = tx.user(user_id).await?;
    q!("UPDATE machine_shares SET user_rev = $3 WHERE machine_id = $1 AND user_id = $2", machine_id, user_id, rev)
        .execute(&mut **tx)
        .await?;
    Ok(())
}
pub async fn given(db: impl PgExecutor<'_>, owner_id: &str, since: i64) -> Res<Vec<Value>> {
    let sql = "SELECT jsonb_build_object('machine_id', machine_id, 'user_id', user_id, 'harnesses', harnesses, 'level', level, 'folders', folders, \
               'show_quota', show_quota, 'revoked', revoked_at IS NOT NULL) FROM machine_shares WHERE owner_id = $1 AND owner_rev > $2 ORDER BY created_at";
    Ok(qs!(sql, owner_id, since).fetch_all(db).await?)
}
/// What this person got: the computer, what they may do there, and whether it was taken back.
#[derive(Debug, FromRow)]
pub struct Got {
    pub id: String,
    pub owner_id: String,
    pub name: String,
    pub platform: String,
    pub protocol: Option<i64>,
    pub online: bool,
    pub found: Json<Vec<Harness>>,
    pub harnesses: Json<Vec<String>>,
    pub level: String,
    pub show_quota: bool,
    pub revoked: bool,
}
pub async fn got(db: impl PgExecutor<'_>, user_id: &str, since: i64) -> Res<Vec<Got>> {
    let sql = "SELECT m.id, m.owner_id, m.name, m.platform, m.protocol, m.online, m.harnesses AS found, s.harnesses, s.level, s.show_quota, \
               s.revoked_at IS NOT NULL AS revoked FROM machine_shares s JOIN machines m ON m.id = s.machine_id \
               WHERE s.user_id = $1 AND s.user_rev > $2 ORDER BY s.created_at";
    Ok(qa!(sql, user_id, since).fetch_all(db).await?)
}

// asks

pub async fn add_ask(tx: &mut Tx, id: &str, machine_id: &str, op: &str, args: &Value) -> Res<()> {
    let sql = "INSERT INTO machine_asks (id, machine_id, op, args, created_at, trace) VALUES ($1,$2,$3,$4,$5,$6)";
    q!(sql, id, machine_id, op, args, now(), trace::current()).execute(&mut **tx).await?;
    Ok(())
}
pub async fn take_asks(db: &Db, machine_id: &str) -> Res<Vec<Asked>> {
    let sql = "UPDATE machine_asks SET taken = true WHERE machine_id = $1 AND NOT taken AND created_at > $2 RETURNING id, op, args, trace";
    Ok(qa!(sql, machine_id, now() - MINUTE).fetch_all(db).await?)
}
pub async fn answer(db: &Db, id: &str) -> Res<Option<(Option<Value>, Option<Value>)>> {
    Ok(qa!("SELECT result, error FROM machine_asks WHERE id = $1 AND (result IS NOT NULL OR error IS NOT NULL)", id)
        .fetch_optional(db)
        .await?)
}
pub async fn set_answer(tx: &mut Tx, machine_id: &str, id: &str, result: &Value, error: Option<Value>) -> Res<()> {
    q!("UPDATE machine_asks SET result = $3, error = $4 WHERE id = $1 AND machine_id = $2", id, machine_id, result, error)
        .execute(&mut **tx)
        .await?;
    Ok(())
}
pub async fn drop_ask(db: &Db, id: &str) -> Res<()> {
    q!("DELETE FROM machine_asks WHERE id = $1", id).execute(db).await?;
    Ok(())
}
pub async fn tidy(db: &Db) -> Res<()> {
    q!("DELETE FROM machine_asks WHERE created_at < $1", now() - 5 * MINUTE).execute(db).await?;
    q!("DELETE FROM pairings WHERE expires_at < $1", now()).execute(db).await?;
    Ok(())
}
