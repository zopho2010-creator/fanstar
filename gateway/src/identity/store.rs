use std::collections::HashMap;

use serde::Serialize;
use serde_json::Value;
use sqlx::{AssertSqlSafe, FromRow, PgExecutor};

use super::{Client, Person};
use crate::platform::{DAY, Db, Res, Tx, new_id, now, q, qa, qs};

#[derive(Clone, FromRow)]
pub struct User {
    pub login_id: String,
    pub last_seen_at: i64,
    /// When this login ends unless it is renewed.
    pub expires_at: i64,
    pub id: String,
    pub username: String,
    pub display_name: String,
    pub role: String,
}

#[derive(FromRow)]
pub struct Renewable {
    pub id: String,
    pub client: String,
    pub token_hash: String,
    pub expires_at: i64,
    /// The present secret, sealed: only while the one before it still counts.
    pub renewed: Option<Vec<u8>>,
}

#[derive(FromRow)]
pub struct Account {
    pub id: String,
    pub username: String,
    pub display_name: String,
    pub password: String,
    pub enabled: bool,
    pub avatar: Option<String>,
}

const ACCOUNT: &str = "SELECT id, username, display_name, password, enabled, avatar FROM users WHERE deleted_at IS NULL AND ";

pub async fn by_username(db: &Db, name: &str) -> Res<Option<Account>> {
    Ok(qa!(AssertSqlSafe(format!("{ACCOUNT} lower(username) = lower($1)")), name).fetch_optional(db).await?)
}
pub async fn by_id(db: impl PgExecutor<'_>, id: &str) -> Res<Option<Account>> {
    Ok(qa!(AssertSqlSafe(format!("{ACCOUNT} id = $1")), id).fetch_optional(db).await?)
}

pub async fn changed(db: impl PgExecutor<'_>, id: &str, since: i64) -> Res<Option<Value>> {
    let sql = "SELECT jsonb_build_object('id', id, 'username', username, 'name', display_name, 'role', role, 'avatar', avatar, \
               'about', about, 'call_name', call_name, 'wishes', wishes, 'preferences', preferences, 'readonly', readonly) FROM users WHERE id = $1 AND rev > $2";
    Ok(qs!(sql, id, since).fetch_optional(db).await?)
}

pub async fn people(db: impl PgExecutor<'_>, ids: &[String]) -> Res<Vec<Person>> {
    let sql = "SELECT id, CASE WHEN deleted_at IS NULL THEN display_name ELSE '已注销用户' END, avatar FROM users WHERE id = ANY($1)";
    let rows: Vec<(String, String, Option<String>)> = qa!(sql, ids).fetch_all(db).await?;
    Ok(rows.into_iter().map(|(id, name, avatar)| Person { id, name, avatar }).collect())
}

pub async fn usernames(db: impl PgExecutor<'_>, ids: &[String]) -> Res<HashMap<String, String>> {
    let rows: Vec<(String, String)> = qa!("SELECT id, username FROM users WHERE id = ANY($1)", ids).fetch_all(db).await?;
    Ok(rows.into_iter().collect())
}

pub async fn other_admin(db: &Db, id: &str) -> Res<bool> {
    Ok(qs!("SELECT EXISTS (SELECT 1 FROM users WHERE role = 'admin' AND enabled AND deleted_at IS NULL AND id <> $1)", id)
        .fetch_one(db)
        .await?)
}
/// Whether nobody was ever here. Two who ask at once do so one after the other.
pub async fn nobody_yet(tx: &mut Tx) -> Res<bool> {
    let _: Value = qs!("SELECT to_jsonb(pg_advisory_xact_lock(715519)::text)").fetch_one(&mut **tx).await?;
    Ok(!qs!("SELECT EXISTS (SELECT 1 FROM users)").fetch_one(&mut **tx).await?)
}
/// Serialises concurrent self-closures of the last admins so at least one remains.
pub async fn other_admin_in(tx: &mut Tx, id: &str) -> Res<bool> {
    let _: Value = qs!("SELECT to_jsonb(pg_advisory_xact_lock(715518)::text)").fetch_one(&mut **tx).await?;
    let is_admin: bool =
        qs!("SELECT EXISTS (SELECT 1 FROM users WHERE id = $1 AND role = 'admin' AND deleted_at IS NULL)", id).fetch_one(&mut **tx).await?;
    if !is_admin {
        return Ok(true);
    }
    Ok(qs!("SELECT EXISTS (SELECT 1 FROM users WHERE role = 'admin' AND enabled AND deleted_at IS NULL AND id <> $1)", id)
        .fetch_one(&mut **tx)
        .await?)
}
pub async fn any_active(db: &Db, ids: &[String]) -> Res<bool> {
    Ok(qs!("SELECT EXISTS (SELECT 1 FROM users WHERE id = ANY($1) AND deleted_at IS NULL)", ids).fetch_one(db).await?)
}
pub async fn has_avatar(db: &Db, key: &str) -> Res<bool> {
    Ok(qs!("SELECT EXISTS (SELECT 1 FROM users WHERE avatar = $1)", key).fetch_one(db).await?)
}
pub async fn all_users(db: &Db) -> Res<Vec<Value>> {
    let sql = "SELECT jsonb_build_object('id', id, 'username', username, 'name', display_name, 'role', role, 'avatar', avatar, \
               'enabled', enabled, 'readonly', readonly, 'created_at', created_at) FROM users WHERE deleted_at IS NULL ORDER BY created_at";
    Ok(qs!(sql).fetch_all(db).await?)
}

pub async fn admins(tx: &mut Tx) -> Res<Vec<String>> {
    Ok(qs!("SELECT id FROM users WHERE role = 'admin' AND enabled AND deleted_at IS NULL ORDER BY id").fetch_all(&mut **tx).await?)
}
/// When each user was last here, on how many devices they are signed in, and who invited them.
pub async fn last_here(db: &Db) -> Res<Vec<(String, Option<i64>, i64, Option<String>)>> {
    let sql = "SELECT u.id, max(l.last_seen_at), count(l.id), (SELECT x.display_name FROM invites i JOIN users x ON x.id = i.inviter_id WHERE i.used_by = u.id LIMIT 1) \
               FROM users u LEFT JOIN logins l ON l.user_id = u.id AND l.expires_at > $1 WHERE u.deleted_at IS NULL GROUP BY u.id";
    Ok(qa!(sql, now()).fetch_all(db).await?)
}

/// `None` when the username is taken.
pub async fn add(tx: &mut Tx, username: &str, name: &str, password: &str, role: &str) -> Res<Option<String>> {
    let id = new_id("u");
    let rev = tx.user(&id).await?;
    let sql = "INSERT INTO users (id, username, display_name, password, role, created_at, rev) VALUES ($1,$2,$3,$4,$5,$6,$7) \
               ON CONFLICT (lower(username)) DO NOTHING RETURNING id";
    Ok(qs!(sql, &id, username, name, password, role, now(), rev).fetch_optional(&mut **tx).await?)
}

pub async fn set_name(tx: &mut Tx, id: &str, name: &str) -> Res<()> {
    let rev = tx.user(id).await?;
    q!("UPDATE users SET display_name = $2, rev = $3 WHERE id = $1", id, name, rev).execute(&mut **tx).await?;
    Ok(())
}
pub async fn set_about(tx: &mut Tx, id: &str, about: &str) -> Res<()> {
    let rev = tx.user(id).await?;
    q!("UPDATE users SET about = $2, rev = $3 WHERE id = $1", id, about, rev).execute(&mut **tx).await?;
    Ok(())
}
pub async fn set_call_name(tx: &mut Tx, id: &str, name: &str) -> Res<()> {
    let rev = tx.user(id).await?;
    q!("UPDATE users SET call_name = $2, rev = $3 WHERE id = $1", id, name, rev).execute(&mut **tx).await?;
    Ok(())
}
pub async fn set_wishes(tx: &mut Tx, id: &str, text: &str) -> Res<()> {
    let rev = tx.user(id).await?;
    q!("UPDATE users SET wishes = $2, rev = $3 WHERE id = $1", id, text, rev).execute(&mut **tx).await?;
    Ok(())
}
pub async fn for_bots(tx: &mut Tx, id: &str) -> Res<(String, String)> {
    Ok(qa!("SELECT call_name, wishes FROM users WHERE id = $1", id).fetch_optional(&mut **tx).await?.unwrap_or_default())
}
pub async fn about(tx: &mut Tx, id: &str) -> Res<Option<String>> {
    Ok(qs!("SELECT about FROM users WHERE id = $1 AND deleted_at IS NULL", id).fetch_optional(&mut **tx).await?)
}
pub async fn set_avatar(tx: &mut Tx, id: &str, key: Option<&str>) -> Res<()> {
    let rev = tx.user(id).await?;
    q!("UPDATE users SET avatar = $2, rev = $3 WHERE id = $1", id, key, rev).execute(&mut **tx).await?;
    Ok(())
}

pub async fn edit(tx: &mut Tx, id: &str, enabled: Option<bool>, role: Option<&str>, password: Option<&str>) -> Res<()> {
    let rev = tx.user(id).await?;
    let sql = "UPDATE users SET enabled = coalesce($2, enabled), role = coalesce($3, role), password = coalesce($4, password), \
               rev = $5 WHERE id = $1";
    q!(sql, id, enabled, role, password, rev).execute(&mut **tx).await?;
    Ok(())
}

/// Returns the picture they had.
pub async fn delete(tx: &mut Tx, id: &str) -> Res<Option<String>> {
    let rev = tx.user(id).await?;
    let avatar = qs!("SELECT avatar FROM users WHERE id = $1", id).fetch_one(&mut **tx).await?;
    let sql = "UPDATE users SET username = 'deleted:' || id, display_name = '', about = '', call_name = '', wishes = '', role = 'user', preferences = '{}', enabled = false, avatar = NULL, password = '', \
               deleted_at = $2, rev = $3 WHERE id = $1";
    q!(sql, id, now(), rev).execute(&mut **tx).await?;
    Ok(avatar)
}

pub async fn switched_off(db: impl PgExecutor<'_>, id: &str, name: &str) -> Res<bool> {
    let sql = "SELECT EXISTS (SELECT 1 FROM users WHERE id = $1 AND preferences->$2 = 'false'::jsonb)";
    Ok(qs!(sql, id, name).fetch_one(db).await?)
}
pub async fn merge_preferences(tx: &mut Tx, id: &str, changes: &Value) -> Res<()> {
    let rev = tx.user(id).await?;
    q!("UPDATE users SET preferences = jsonb_strip_nulls(preferences || $2), rev = $3 WHERE id = $1", id, changes, rev)
        .execute(&mut **tx)
        .await?;
    Ok(())
}

// logins

pub async fn add_login(tx: &mut Tx, user_id: &str, token_hash: &str, client: &Client, expires_at: i64) -> Res<()> {
    let sql = "INSERT INTO logins (id, token_hash, user_id, client, device_name, created_at, last_seen_at, expires_at) VALUES ($1,$2,$3,$4,$5,$6,$6,$7)";
    q!(sql, new_id("l"), token_hash, user_id, &client.kind, &client.device, now(), expires_at).execute(&mut **tx).await?;
    Ok(())
}

/// A device that wants to sign in, as the one who allows it sees it.
#[derive(FromRow, Serialize)]
pub struct Asking {
    pub device: String,
    pub ip: String,
}
pub async fn add_request(db: &Db, code_hash: &str, ticket_hash: &str, who: &Asking, expires_at: i64) -> Res<()> {
    let sql = "INSERT INTO login_requests (code_hash, ticket_hash, device, ip, expires_at) VALUES ($1,$2,$3,$4,$5)";
    q!(sql, code_hash, ticket_hash, &who.device, &who.ip, expires_at).execute(db).await?;
    Ok(())
}
pub async fn request(db: &Db, code_hash: &str) -> Res<Option<Asking>> {
    let sql = "SELECT device, ip FROM login_requests WHERE code_hash = $1 AND expires_at > $2";
    Ok(qa!(sql, code_hash, now()).fetch_optional(db).await?)
}
pub async fn take_request(tx: &mut Tx, code_hash: &str) -> Res<Option<(String, String)>> {
    let sql = "DELETE FROM login_requests WHERE code_hash = $1 AND expires_at > $2 RETURNING ticket_hash, device";
    Ok(qa!(sql, code_hash, now()).fetch_optional(&mut **tx).await?)
}
pub async fn is_asking(db: &Db, ticket_hash: &str) -> Res<bool> {
    let sql = "SELECT EXISTS (SELECT 1 FROM login_requests WHERE ticket_hash = $1 AND expires_at > $2)";
    Ok(qs!(sql, ticket_hash, now()).fetch_one(db).await?)
}
pub async fn add_ticket(tx: &mut Tx, user_id: &str, hash: &str, device: &str, expires_at: i64) -> Res<()> {
    let sql = "INSERT INTO login_tickets (hash, user_id, machine_id, device, expires_at) VALUES ($1,$2,'',$3,$4)";
    q!(sql, hash, user_id, device, expires_at).execute(&mut **tx).await?;
    Ok(())
}
pub async fn take_ticket(tx: &mut Tx, hash: &str) -> Res<Option<(String, String)>> {
    let sql = "DELETE FROM login_tickets t USING users u WHERE t.hash = $1 AND t.expires_at > $2 AND u.id = t.user_id AND u.enabled \
               AND u.deleted_at IS NULL RETURNING t.user_id, t.device";
    Ok(qa!(sql, hash, now()).fetch_optional(&mut **tx).await?)
}

/// By the secret it is used with (its hash), or by its id. Give an empty text for the other one.
pub async fn login(db: &Db, token_hash: &str, id: &str) -> Res<Option<User>> {
    let sql = "SELECT l.id AS login_id, l.last_seen_at, l.expires_at, u.id, u.username, u.display_name, u.role FROM logins l JOIN users u ON u.id = l.user_id \
               WHERE (l.token_hash = $1 OR l.id = $2 OR (l.old_hash = $1 AND l.old_until > $3)) AND l.expires_at > $3 AND u.enabled AND u.deleted_at IS NULL";
    Ok(qa!(sql, token_hash, id, now()).fetch_optional(db).await?)
}
/// The login of a secret, which nobody else renews at the same time.
pub async fn lock_login(tx: &mut Tx, token_hash: &str) -> Res<Option<Renewable>> {
    let sql = "SELECT l.id, l.client, l.token_hash, l.expires_at, l.renewed FROM logins l JOIN users u ON u.id = l.user_id \
               WHERE (l.token_hash = $1 OR (l.old_hash = $1 AND l.old_until > $2)) AND l.expires_at > $2 AND u.enabled AND u.deleted_at IS NULL \
               FOR UPDATE OF l";
    Ok(qa!(sql, token_hash, now()).fetch_optional(&mut **tx).await?)
}
pub async fn renew(tx: &mut Tx, id: &str, token_hash: &str, renewed: &[u8], old_until: i64, expires_at: i64) -> Res<()> {
    let sql = "UPDATE logins SET old_hash = token_hash, token_hash = $2, renewed = $3, old_until = $4, expires_at = $5, last_seen_at = $6 WHERE id = $1";
    q!(sql, id, token_hash, renewed, old_until, expires_at, now()).execute(&mut **tx).await?;
    Ok(())
}
pub async fn name_login(db: &Db, user_id: &str, id: &str, name: &str) -> Res<bool> {
    let sql = "UPDATE logins SET device_name = $3 WHERE id = $2 AND user_id = $1";
    Ok(q!(sql, user_id, id, name).execute(db).await?.rows_affected() > 0)
}
pub async fn seen(db: &Db, login_id: &str) -> Res<()> {
    q!("UPDATE logins SET last_seen_at = $2 WHERE id = $1", login_id, now()).execute(db).await?;
    Ok(())
}
pub async fn logins(db: &Db, user_id: &str, current: &str) -> Res<Vec<Value>> {
    let sql = "SELECT jsonb_build_object('id', id, 'client', client, 'device', device_name, 'created_at', created_at, 'last_seen_at', last_seen_at, \
               'expires_at', expires_at, 'current', id = $3) FROM logins WHERE user_id = $1 AND expires_at > $2 ORDER BY last_seen_at DESC";
    Ok(qs!(sql, user_id, now(), current).fetch_all(db).await?)
}
pub async fn drop_logins(tx: &mut Tx, user_id: &str, only: Option<&str>, keep: Option<&str>) -> Res<Vec<String>> {
    let sql = "DELETE FROM logins WHERE user_id = $1 AND ($2::text IS NULL OR id = $2) AND ($3::text IS NULL OR id <> $3) RETURNING id";
    Ok(qs!(sql, user_id, only, keep).fetch_all(&mut **tx).await?)
}

// limits

pub async fn attempts(db: &Db, key: &str, since: i64) -> Res<i64> {
    Ok(qs!("SELECT count(*) FROM attempts WHERE key = $1 AND at > $2", key, since).fetch_one(db).await?)
}
pub async fn add_attempts(db: &Db, keys: &[&str]) -> Res<()> {
    q!("INSERT INTO attempts (key, at) SELECT unnest($1::text[]), $2", keys, now()).execute(db).await?;
    Ok(())
}
pub async fn forget_attempts(db: &Db, key: &str) -> Res<()> {
    q!("DELETE FROM attempts WHERE key = $1", key).execute(db).await?;
    Ok(())
}
pub async fn tidy(db: &Db) -> Res<()> {
    q!("DELETE FROM attempts WHERE at < $1", now() - DAY).execute(db).await?;
    q!("DELETE FROM logins WHERE expires_at < $1", now()).execute(db).await?;
    q!("DELETE FROM login_requests WHERE expires_at < $1", now()).execute(db).await?;
    q!("DELETE FROM login_tickets WHERE expires_at < $1", now()).execute(db).await?;
    q!("UPDATE logins SET old_hash = NULL, renewed = NULL WHERE old_hash IS NOT NULL AND old_until < $1", now()).execute(db).await?;
    Ok(())
}

// what they take along

#[derive(FromRow)]
pub struct Export {
    pub id: String,
    pub user_id: String,
    pub state: String,
    pub size: Option<i64>,
    pub created_at: i64,
    pub expires_at: i64,
}
const EXPORT: &str = "id, user_id, state, size, created_at, expires_at";

pub async fn export_of(db: &Db, user_id: &str) -> Res<Option<Export>> {
    let sql = format!("SELECT {EXPORT} FROM exports WHERE user_id = $1 AND expires_at > $2");
    Ok(qa!(AssertSqlSafe(sql), user_id, now()).fetch_optional(db).await?)
}
/// One that is being made stays.
pub async fn add_export(tx: &mut Tx, user_id: &str, expires_at: i64) -> Res<()> {
    let sql = "INSERT INTO exports (id, user_id, state, created_at, expires_at) VALUES ($1,$2,'waiting',$3,$4) ON CONFLICT DO NOTHING";
    q!(sql, new_id("x"), user_id, now(), expires_at).execute(&mut **tx).await?;
    Ok(())
}
/// The next one that nobody works on. After three tries it has failed.
pub async fn next_export(db: &Db, until: i64) -> Res<Option<Export>> {
    q!("UPDATE exports SET state = 'failed' WHERE state = 'waiting' AND tries >= 3 AND leased_until < $1", now()).execute(db).await?;
    let sql = format!(
        "UPDATE exports SET leased_until = $1, tries = tries + 1 WHERE id = (SELECT id FROM exports WHERE state = 'waiting' AND leased_until < $2 \
         ORDER BY created_at LIMIT 1 FOR UPDATE SKIP LOCKED) RETURNING {EXPORT}"
    );
    Ok(qa!(AssertSqlSafe(sql), until, now()).fetch_optional(db).await?)
}
/// False when it is not wanted any more.
pub async fn hold_export(db: &Db, id: &str, until: i64) -> Res<bool> {
    Ok(q!("UPDATE exports SET leased_until = $2 WHERE id = $1 AND state = 'waiting'", id, until).execute(db).await?.rows_affected() > 0)
}
pub async fn end_export(tx: &mut Tx, id: &str, size: i64) -> Res<bool> {
    Ok(q!("UPDATE exports SET state = 'ready', size = $2 WHERE id = $1 AND state = 'waiting'", id, size)
        .execute(&mut **tx)
        .await?
        .rows_affected()
        > 0)
}
/// Those of one user, with `waiting` also one that is being made; without a user what has expired.
pub async fn drop_exports(db: impl PgExecutor<'_>, user_id: Option<&str>, waiting: bool) -> Res<Vec<String>> {
    let sql = "DELETE FROM exports WHERE CASE WHEN $1::text IS NULL THEN expires_at < $3 ELSE user_id = $1 AND ($2 OR state <> 'waiting') END RETURNING id";
    Ok(qs!(sql, user_id, waiting, now()).fetch_all(db).await?)
}

// invites and settings

pub async fn add_invite(db: &Db, user_id: &str, code_hash: &str, expires_at: i64) -> Res<String> {
    let id = new_id("i");
    let sql = "INSERT INTO invites (id, code_hash, inviter_id, created_at, expires_at) VALUES ($1,$2,$3,$4,$5)";
    q!(sql, &id, code_hash, user_id, now(), expires_at).execute(db).await?;
    Ok(id)
}
pub async fn invites(db: &Db, user_id: &str) -> Res<Vec<Value>> {
    let sql = "SELECT jsonb_build_object('id', i.id, 'created_at', i.created_at, 'expires_at', i.expires_at, 'revoked', i.revoked_at IS NOT NULL, \
               'used_by', u.display_name) FROM invites i LEFT JOIN users u ON u.id = i.used_by WHERE inviter_id = $1 ORDER BY i.created_at DESC LIMIT 50";
    Ok(qs!(sql, user_id).fetch_all(db).await?)
}
/// An invite that can still be used: its id and who made it. When locked, only one person can take it.
pub async fn open_invite(db: impl PgExecutor<'_>, code_hash: &str, lock: bool) -> Res<Option<(String, String)>> {
    let sql = format!(
        "SELECT i.id, i.inviter_id FROM invites i JOIN users u ON u.id = i.inviter_id WHERE i.code_hash = $1 AND i.used_by IS NULL \
         AND i.revoked_at IS NULL AND i.expires_at > $2 AND u.enabled AND u.deleted_at IS NULL{}",
        if lock { " FOR UPDATE OF i" } else { "" }
    );
    Ok(qa!(AssertSqlSafe(sql), code_hash, now()).fetch_optional(db).await?)
}
pub async fn use_invite(tx: &mut Tx, id: &str, user_id: &str) -> Res<()> {
    q!("UPDATE invites SET used_by = $2 WHERE id = $1", id, user_id).execute(&mut **tx).await?;
    Ok(())
}
pub async fn revoke_invite(db: &Db, id: &str, user_id: &str) -> Res<()> {
    q!("UPDATE invites SET revoked_at = $3 WHERE id = $1 AND inviter_id = $2 AND used_by IS NULL", id, user_id, now()).execute(db).await?;
    Ok(())
}
pub async fn is_admin(db: impl PgExecutor<'_>, id: &str) -> Res<bool> {
    Ok(qs!("SELECT EXISTS (SELECT 1 FROM users WHERE id = $1 AND role = 'admin' AND enabled AND deleted_at IS NULL)", id)
        .fetch_one(db)
        .await?)
}
/// What is shown while an answer is on its way, for everybody without lines of their own. Empty: as fan comes.
pub async fn lines(db: &Db) -> Res<Vec<String>> {
    Ok(serde_json::from_value(choice(db, "lines").await?).unwrap_or_default())
}
pub async fn choice(db: &Db, name: &str) -> Res<Value> {
    Ok(qs!("SELECT value FROM settings WHERE name = $1", name).fetch_optional(db).await?.unwrap_or_default())
}
pub async fn set_choice(db: &Db, name: &str, value: &Value) -> Res<()> {
    q!("INSERT INTO settings (name, value) VALUES ($1, $2) ON CONFLICT (name) DO UPDATE SET value = $2", name, value).execute(db).await?;
    Ok(())
}
pub async fn revoke_all_invites(tx: &mut Tx, user_id: &str) -> Res<()> {
    q!("UPDATE invites SET revoked_at = $2 WHERE inviter_id = $1 AND used_by IS NULL AND revoked_at IS NULL", user_id, now())
        .execute(&mut **tx)
        .await?;
    Ok(())
}
