//! Accounts, logins and invitations.
mod passwords;
mod store;

use std::collections::HashMap;

use serde::Serialize;
use serde_json::{Value, json};

use crate::platform::{
    App, Conn, DAY, Fail, MINUTE, Res, Tx,
    ids::{code_hash, short_code},
    not_found, now, push, sha256_hex, token,
};

pub use passwords::make as hash_password;
pub use store::{Asking, Export, User};

const QUARTER: i64 = 15 * MINUTE;

/// What kind of program signs in, and a name for the list of devices.
#[derive(Clone)]
pub struct Client {
    pub kind: String,
    pub device: Option<String>,
    pub ip: String,
}

pub fn check_username(name: &str) -> Res<()> {
    let good = (3..=32).contains(&name.len())
        && name.starts_with(|c: char| c.is_ascii_alphanumeric())
        && name.chars().all(|c| c.is_ascii_alphanumeric() || "_.-".contains(c));
    if good {
        Ok(())
    } else {
        Err(Fail::new(400, "bad_username", "账户名要 3 到 32 位，只能用字母、数字、点、横线和下划线"))
    }
}

/// Names of people, Bots and groups: one line, 1 to 30 characters.
pub fn check_name(name: &str) -> Res<String> {
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    if (1..=30).contains(&name.chars().count()) { Ok(name) } else { Err(Fail::new(400, "bad_name", "名称要 1 到 30 个字")) }
}

pub fn check_password(password: &str) -> Res<()> {
    if (6..=200).contains(&password.chars().count()) { Ok(()) } else { Err(Fail::new(400, "bad_password", "密码至少 6 位")) }
}

pub async fn limit(app: &App, key: &str, most: i64, period: i64) -> Res<()> {
    if store::attempts(&app.db, key, now() - period).await? >= most {
        return Err(Fail::new(429, "too_many_attempts", "操作过于频繁，请稍后重试"));
    }
    store::add_attempts(&app.db, &[key]).await
}

// ---- logging in

/// So long a login lasts, counted from when it was made or last renewed.
const LOGIN: i64 = 90 * DAY;
/// So long the secret before a renewal still counts: the answer may get lost, and other requests are on their way.
const OVERLAP: i64 = 10 * MINUTE;

/// What a client keeps to stay signed in.
pub struct Login {
    /// web, ios or android
    pub client: String,
    pub secret: String,
    pub expires_at: i64,
}

/// Only the hash of the secret is stored.
pub async fn new_login(tx: &mut Tx, user_id: &str, client: &Client) -> Res<Login> {
    let (secret, expires_at) = (token(), now() + LOGIN);
    store::add_login(tx, user_id, &sha256_hex(&secret), client, expires_at).await?;
    Ok(Login { client: client.kind.clone(), secret, expires_at })
}

/// The same login with a new secret and its full time again. Whoever asks twice with the old one gets the same answer.
pub async fn renew(app: &App, secret: &str) -> Res<Login> {
    if secret.is_empty() {
        return Err(Fail::new(401, "signed_out", "请先登录"));
    }
    let hash = sha256_hex(secret);
    let mut tx = Tx::begin(&app.db).await?;
    let login = store::lock_login(&mut tx, &hash).await?.ok_or_else(|| Fail::new(401, "signed_out", "请先登录"))?;
    if login.token_hash != hash {
        let secret = app.vault.read(&login.renewed.unwrap_or_default(), &login.id)?;
        return Ok(Login { client: login.client, secret, expires_at: login.expires_at });
    }
    let (secret, expires_at) = (token(), now() + LOGIN);
    store::renew(&mut tx, &login.id, &sha256_hex(&secret), &app.vault.seal(&secret, &login.id)?, now() + OVERLAP, expires_at).await?;
    tx.commit().await?;
    Ok(Login { client: login.client, secret, expires_at })
}

pub async fn log_in(app: &App, username: &str, password: &str, client: &Client) -> Res<Login> {
    let (mine, whole) = (format!("login:{}|{}", username.to_lowercase(), client.ip), format!("login-ip:{}", client.ip));
    let since = now() - QUARTER;
    if store::attempts(&app.db, &mine, since).await? >= 5 || store::attempts(&app.db, &whole, since).await? >= 30 {
        return Err(Fail::new(429, "too_many_attempts", "尝试次数过多，请 15 分钟后重试"));
    }
    // Counted before the slow check, so many guesses at once do not slip through.
    store::add_attempts(&app.db, &[&mine, &whole]).await?;
    let user = store::by_username(&app.db, username).await?;
    let right = passwords::matches(password, user.as_ref().map(|u| u.password.as_str())).await?;
    let Some(user) = user.filter(|_| right) else { return Err(Fail::new(401, "wrong_login", "账户名或密码错误")) };
    if !user.enabled {
        return Err(Fail::new(403, "disabled", "账户已停用，请联系管理员"));
    }
    store::forget_attempts(&app.db, &mine).await?;
    let renewed = if passwords::is_old(&user.password) { Some(passwords::make(password).await?) } else { None };
    let mut tx = Tx::begin(&app.db).await?;
    if renewed.is_some() {
        store::edit(&mut tx, &user.id, None, None, renewed.as_deref()).await?;
    }
    let login = new_login(&mut tx, &user.id, client).await?;
    tx.commit().await?;
    Ok(login)
}

// Signing in with a phone: the new device shows a code, whoever is signed in elsewhere allows it, and the ticket only the new
// device knows is then good for one login.

const ASKING: i64 = 5 * MINUTE;

/// The code to show, and the ticket to keep.
pub async fn ask_login(app: &App, client: &Client) -> Res<(String, String)> {
    limit(app, &format!("login-ask:{}", client.ip), 30, 10 * MINUTE).await?;
    let (code, ticket) = (short_code(), token());
    let asking = Asking { device: client.device.clone().unwrap_or_else(|| "未知设备".into()), ip: client.ip.clone() };
    store::add_request(&app.db, &code_hash(&code), &sha256_hex(&ticket), &asking, now() + ASKING).await?;
    Ok((code, ticket))
}
fn old_code() -> Fail {
    Fail::new(404, "bad_code", "二维码已失效，请刷新后重新扫描")
}
pub async fn asking(app: &App, user: &User, code: &str) -> Res<Asking> {
    limit(app, &format!("login-allow:{}", user.id), 30, 10 * MINUTE).await?;
    store::request(&app.db, &code_hash(code)).await?.ok_or_else(old_code)
}
pub async fn allow_login(app: &App, user: &User, code: &str) -> Res<()> {
    limit(app, &format!("login-allow:{}", user.id), 30, 10 * MINUTE).await?;
    let mut tx = Tx::begin(&app.db).await?;
    let (ticket_hash, device) = store::take_request(&mut tx, &code_hash(code)).await?.ok_or_else(old_code)?;
    store::add_ticket(&mut tx, &user.id, &ticket_hash, &device, now() + ASKING).await?;
    tx.commit().await
}
/// `None`: nobody has said yes yet. The new device asks again and again, so only what is not known counts as an attempt.
pub async fn use_ticket(app: &App, ticket: &str, client: &Client) -> Res<Option<Login>> {
    let hash = sha256_hex(ticket);
    if store::is_asking(&app.db, &hash).await? {
        return Ok(None);
    }
    limit(app, &format!("ticket:{}", client.ip), 30, 10 * MINUTE).await?;
    let mut tx = Tx::begin(&app.db).await?;
    let Some((user_id, device)) = store::take_ticket(&mut tx, &hash).await? else {
        return Err(Fail::new(401, "bad_ticket", "二维码已失效，请刷新后重新扫描"));
    };
    let login = new_login(&mut tx, &user_id, &Client { device: Some(device), ..client.clone() }).await?;
    tx.commit().await?;
    Ok(Some(login))
}

pub async fn current_user(app: &App, secret: &str) -> Res<Option<User>> {
    seen(app, store::login(&app.db, &sha256_hex(secret), "").await?).await
}
/// The same login a little later, whatever its secret is by now.
pub async fn still_here(app: &App, login_id: &str) -> Res<Option<User>> {
    seen(app, store::login(&app.db, "", login_id).await?).await
}
async fn seen(app: &App, user: Option<User>) -> Res<Option<User>> {
    if let Some(user) = &user
        && user.last_seen_at < now() - 10 * MINUTE
    {
        store::seen(&app.db, &user.login_id).await?;
    }
    Ok(user)
}

async fn end_logins(app: &App, user_id: &str, only: Option<&str>) -> Res<()> {
    let mut tx = Tx::begin(&app.db).await?;
    drop_logins(&mut tx, user_id, only, None).await?;
    tx.commit().await
}

async fn drop_logins(tx: &mut Tx, user_id: &str, only: Option<&str>, keep: Option<&str>) -> Res<()> {
    let ended = store::drop_logins(tx, user_id, only, keep).await?;
    push::forget_logins(&mut **tx, &ended).await?;
    tx.tell("login", user_id);
    Ok(())
}

pub async fn log_out(app: &App, user: &User) -> Res<()> {
    end_logins(app, &user.id, Some(&user.login_id)).await
}
pub async fn drop_login(app: &App, user: &User, login_id: &str) -> Res<()> {
    end_logins(app, &user.id, Some(login_id)).await
}
/// Everywhere but here.
pub async fn drop_other_logins(app: &App, user: &User) -> Res<()> {
    let mut tx = Tx::begin(&app.db).await?;
    drop_logins(&mut tx, &user.id, None, Some(&user.login_id)).await?;
    tx.commit().await
}
pub async fn name_login(app: &App, user: &User, login_id: &str, name: &str) -> Res<()> {
    if store::name_login(&app.db, &user.id, login_id, &check_name(name)?).await? { Ok(()) } else { Err(not_found()) }
}
pub async fn logins(app: &App, user: &User) -> Res<Vec<Value>> {
    store::logins(&app.db, &user.id, &user.login_id).await
}

async fn check_own_password(app: &App, user: &User, password: &str, wrong: &'static str) -> Res<()> {
    limit(app, &format!("password:{}", user.id), 10, QUARTER).await?;
    let stored = store::by_id(&app.db, &user.id).await?.ok_or_else(not_found)?;
    if passwords::matches(password, Some(&stored.password)).await? { Ok(()) } else { Err(Fail::new(400, "wrong_password", wrong)) }
}

pub async fn change_password(app: &App, user: &User, old: &str, new: &str) -> Res<()> {
    check_password(new)?;
    check_own_password(app, user, old, "原密码错误").await?;
    let hashed = passwords::make(new).await?;
    let mut tx = Tx::begin(&app.db).await?;
    store::edit(&mut tx, &user.id, None, None, Some(&hashed)).await?;
    drop_logins(&mut tx, &user.id, None, Some(&user.login_id)).await?;
    tx.commit().await
}

// ---- people

pub async fn me(conn: &mut Conn, user_id: &str, since: i64) -> Res<Option<Value>> {
    store::changed(&mut *conn, user_id, since).await
}

/// What anyone who shares a chat with them may see.
#[derive(Serialize, Clone)]
pub struct Person {
    pub id: String,
    pub name: String,
    pub avatar: Option<String>,
}

pub async fn people(conn: &mut Conn, ids: &[String]) -> Res<Vec<Person>> {
    store::people(&mut *conn, ids).await
}
pub async fn names(conn: &mut Conn, ids: &[String]) -> Res<HashMap<String, String>> {
    Ok(store::people(&mut *conn, ids).await?.into_iter().map(|p| (p.id, p.name)).collect())
}
pub async fn usernames(conn: &mut Conn, ids: &[String]) -> Res<HashMap<String, String>> {
    store::usernames(&mut *conn, ids).await
}
pub async fn exists(app: &App, user_id: &str) -> Res<bool> {
    Ok(store::by_id(&app.db, user_id).await?.is_some_and(|u| u.enabled))
}
pub async fn any_active(app: &App, ids: &[String]) -> Res<bool> {
    if ids.is_empty() { Ok(false) } else { store::any_active(&app.db, ids).await }
}

pub async fn is_enabled(conn: &mut Conn, user_id: &str) -> Res<bool> {
    Ok(store::by_id(&mut *conn, user_id).await?.is_some_and(|u| u.enabled))
}

pub async fn is_admin(conn: &mut Conn, user_id: &str) -> Res<bool> {
    store::is_admin(conn, user_id).await
}

pub async fn find(app: &App, user: &User, username: &str) -> Res<Value> {
    limit(app, &format!("find:{}", user.id), 30, 10 * MINUTE).await?;
    let found = store::by_username(&app.db, username.trim()).await?.filter(|u| u.enabled);
    let found = found.ok_or_else(|| Fail::new(404, "no_such_user", "未找到该用户，请输入完整的账户名"))?;
    Ok(json!({"id": found.id, "username": found.username, "name": found.display_name, "avatar": found.avatar}))
}

pub async fn set_name(tx: &mut Tx, user_id: &str, name: &str) -> Res<()> {
    store::set_name(tx, user_id, name).await
}
/// What somebody says about themself, for friends.
pub async fn set_about(tx: &mut Tx, user_id: &str, about: &str) -> Res<()> {
    let about = about.trim();
    if about.chars().count() > 200 {
        return Err(Fail::new(422, "invalid", "个人简介最多 200 字"));
    }
    store::set_about(tx, user_id, about).await
}
pub const MOST_WISHES: usize = 1000;
/// How one's own Bots call one, and what they all shall know. Nobody else sees it.
pub async fn set_call_name(tx: &mut Tx, user_id: &str, name: &str) -> Res<()> {
    let name = name.trim();
    if name.chars().count() > 30 {
        return Err(Fail::new(422, "invalid", "称呼最多 30 字"));
    }
    store::set_call_name(tx, user_id, name).await
}
pub async fn set_wishes(tx: &mut Tx, user_id: &str, text: &str) -> Res<()> {
    let text = text.trim();
    if text.chars().count() > MOST_WISHES {
        return Err(Fail::new(422, "invalid", format!("个人偏好最多 {MOST_WISHES} 字")));
    }
    store::set_wishes(tx, user_id, text).await
}
/// Both of them.
pub async fn for_bots(tx: &mut Tx, user_id: &str) -> Res<(String, String)> {
    store::for_bots(tx, user_id).await
}
pub async fn about(tx: &mut Tx, user_id: &str) -> Res<Option<String>> {
    store::about(tx, user_id).await
}
pub async fn set_avatar(tx: &mut Tx, user_id: &str, key: Option<&str>) -> Res<()> {
    store::set_avatar(tx, user_id, key).await
}

pub async fn set_preferences(app: &App, user_id: &str, changes: &Value) -> Res<()> {
    let mut tx = Tx::begin(&app.db).await?;
    store::merge_preferences(&mut tx, user_id, changes).await?;
    tx.commit().await
}

/// Preferences are on until somebody switches them off.
pub async fn switched_off(app: &App, user_id: &str, name: &str) -> Res<bool> {
    store::switched_off(&app.db, user_id, name).await
}
/// A notification, unless they switched this kind off (preference `push_<kind>`).
pub async fn tell(tx: &mut Tx, user_id: &str, note: &push::Push<'_>) -> Res<()> {
    if store::switched_off(&mut **tx, user_id, &format!("push_{}", note.kind)).await? {
        Ok(())
    } else {
        push::push(tx, user_id, note).await
    }
}

// ---- managed by an administrator

pub fn check_admin(user: &User) -> Res<()> {
    if user.role == "admin" { Ok(()) } else { Err(not_found()) }
}

pub async fn all_users(app: &App, by: &User) -> Res<Vec<Value>> {
    check_admin(by)?;
    store::all_users(&app.db).await
}

pub async fn admins(tx: &mut Tx) -> Res<Vec<String>> {
    store::admins(tx).await
}
/// By user: when they were last here, how many devices, and who invited them.
pub async fn last_here(app: &App) -> Res<HashMap<String, (Option<i64>, i64, Option<String>)>> {
    Ok(store::last_here(&app.db).await?.into_iter().map(|(id, at, n, by)| (id, (at, n, by))).collect())
}

pub async fn add_user(tx: &mut Tx, username: &str, name: &str, hashed: &str, role: &str) -> Res<String> {
    store::add(tx, username, name, hashed, role).await?.ok_or_else(|| Fail::new(409, "username_taken", "该账户名已被使用"))
}

/// Without `by` it is the command line of the server itself.
pub async fn create_user(app: &App, by: Option<&User>, username: &str, name: &str, password: &str, role: &str) -> Res<String> {
    if let Some(by) = by {
        check_admin(by)?;
    }
    check_username(username)?;
    check_password(password)?;
    let (name, hashed) = (check_name(name)?, passwords::make(password).await?);
    let mut tx = Tx::begin(&app.db).await?;
    let id = add_user(&mut tx, username, &name, &hashed, role).await?;
    tx.commit().await?;
    Ok(id)
}

// The first account, made in the page by whoever holds the key this server was started with.

pub async fn is_new(app: &App) -> Res<bool> {
    if app.config.setup_key.is_none() {
        return Ok(false);
    }
    store::nobody_yet(&mut Tx::begin(&app.db).await?).await
}
pub async fn first_admin(app: &App, key: &str, (username, name, password): (&str, &str, &str), client: &Client) -> Res<Login> {
    let closed = || Fail::new(403, "setup_closed", "管理员已创建，请直接登录");
    if app.config.setup_key.as_ref().is_none_or(|k| sha256_hex(k) != sha256_hex(key)) {
        return Err(Fail::new(403, "wrong_key", "请在作为服务器的电脑上完成设置"));
    }
    if !is_new(app).await? {
        return Err(closed());
    }
    check_username(username)?;
    check_password(password)?;
    let (name, hashed) = (check_name(name)?, passwords::make(password).await?);
    let mut tx = Tx::begin(&app.db).await?;
    if !store::nobody_yet(&mut tx).await? {
        return Err(closed());
    }
    let id = add_user(&mut tx, username, &name, &hashed, "admin").await?;
    let login = new_login(&mut tx, &id, client).await?;
    tx.commit().await?;
    Ok(login)
}

/// From the command line of the server: a new administrator, or a new password for a user who then is one.
pub async fn make_admin(app: &App, username: &str, password: &str) -> Res<()> {
    check_password(password)?;
    let Some(user) = store::by_username(&app.db, username).await? else {
        return create_user(app, None, username, username, password, "admin").await.map(drop);
    };
    let hashed = passwords::make(password).await?;
    let mut tx = Tx::begin(&app.db).await?;
    store::edit(&mut tx, &user.id, Some(true), Some("admin"), Some(&hashed)).await?;
    drop_logins(&mut tx, &user.id, None, None).await?;
    tx.commit().await
}

pub struct UserChange<'a> {
    pub enabled: Option<bool>,
    pub role: Option<&'a str>,
    pub password: Option<&'a str>,
}

pub async fn has_avatar(app: &App, key: &str) -> Res<bool> {
    store::has_avatar(&app.db, key).await
}

pub async fn edit_user(app: &App, by: &User, user_id: &str, change: UserChange<'_>) -> Res<()> {
    check_admin(by)?;
    if user_id == by.id && (change.enabled == Some(false) || change.role == Some("user")) {
        return Err(Fail::new(400, "yourself", "不能停用自己，也不能取消自己的管理员"));
    }
    store::by_id(&app.db, user_id).await?.ok_or_else(not_found)?;
    let hashed = match change.password {
        Some(password) => {
            check_password(password)?;
            Some(passwords::make(password).await?)
        }
        None => None,
    };
    let mut tx = Tx::begin(&app.db).await?;
    if (change.enabled == Some(false) || change.role == Some("user")) && !store::other_admin_in(&mut tx, user_id).await? {
        return Err(Fail::new(409, "last_admin", "不能停用或取消最后一个管理员"));
    }
    store::edit(&mut tx, user_id, change.enabled, change.role, hashed.as_deref()).await?;
    if change.enabled == Some(false) || hashed.is_some() {
        drop_logins(&mut tx, user_id, None, None).await?;
    }
    tx.commit().await
}

pub async fn check_may_delete(app: &App, by: &User, user_id: &str) -> Res<()> {
    check_admin(by)?;
    if user_id == by.id {
        return Err(Fail::new(400, "yourself", "不能删除自己"));
    }
    store::by_id(&app.db, user_id).await?.ok_or_else(not_found)?;
    Ok(())
}
/// They close their own account.
pub async fn check_may_leave(app: &App, user: &User, password: &str) -> Res<()> {
    check_own_password(app, user, password, "密码错误").await?;
    if user.role == "admin" && !store::other_admin(&app.db, &user.id).await? {
        return Err(Fail::new(409, "last_admin", "你是唯一的管理员，请先设置其他管理员"));
    }
    Ok(())
}
/// Returns the picture they had.
pub async fn delete_user(tx: &mut Tx, user_id: &str, keep_admin: bool) -> Res<Option<String>> {
    if keep_admin && !store::other_admin_in(tx, user_id).await? {
        return Err(Fail::new(409, "last_admin", "你是唯一的管理员，请先设置其他管理员"));
    }
    let avatar = store::delete(tx, user_id).await?;
    store::revoke_all_invites(tx, user_id).await?;
    drop_logins(tx, user_id, None, None).await?;
    push::forget_user(tx, user_id).await?;
    Ok(avatar)
}

// ---- what they take along

/// So long it can be fetched.
const EXPORT_KEPT: i64 = 3 * DAY;
/// Somebody else goes on with one that has not been heard of for this long.
const EXPORT_LEASE: i64 = 10 * MINUTE;

pub async fn export_of(app: &App, user_id: &str) -> Res<Option<Export>> {
    store::export_of(&app.db, user_id).await
}
/// Asks for a new one; returns those it replaces.
pub async fn ask_export(app: &App, user_id: &str) -> Res<Vec<String>> {
    limit(app, &format!("export:{user_id}"), 5, DAY).await?;
    let mut tx = Tx::begin(&app.db).await?;
    let old = store::drop_exports(&mut *tx, Some(user_id), false).await?;
    store::add_export(&mut tx, user_id, now() + EXPORT_KEPT).await?;
    tx.tell("export", "all");
    tx.commit().await?;
    Ok(old)
}
pub async fn next_export(app: &App) -> Res<Option<Export>> {
    store::next_export(&app.db, now() + EXPORT_LEASE).await
}
pub async fn hold_export(app: &App, id: &str) -> Res<bool> {
    store::hold_export(&app.db, id, now() + EXPORT_LEASE).await
}
pub async fn end_export(tx: &mut Tx, id: &str, size: i64) -> Res<bool> {
    store::end_export(tx, id, size).await
}
/// All of a user, or what has expired; returns which.
pub async fn drop_exports(app: &App, user_id: Option<&str>) -> Res<Vec<String>> {
    store::drop_exports(&app.db, user_id, true).await
}

// ---- invitations

pub async fn invites_open(app: &App) -> Res<bool> {
    Ok(choice(app, "invites").await?.as_bool().unwrap_or(true))
}

pub async fn set_invites_open(app: &App, by: &User, open: bool) -> Res<()> {
    check_admin(by)?;
    set_choice(app, "invites", &json!(open)).await
}

/// What an administrator chose for the whole installation, under a name; null when nothing.
pub async fn choice(app: &App, name: &str) -> Res<Value> {
    store::choice(&app.db, name).await
}
/// The caller has checked who does it.
pub async fn set_choice(app: &App, name: &str, value: &Value) -> Res<()> {
    store::set_choice(&app.db, name, value).await
}

/// Shown one at a time while an answer is on its way.
pub const LINES: [&str; 6] = ["正在想", "让我想想", "正在翻资料", "正在理思路", "再看一眼", "马上就好"];
const MOST_LINES: usize = 500;

pub async fn lines(app: &App) -> Res<Vec<String>> {
    let set = store::lines(&app.db).await?;
    Ok(if set.is_empty() { LINES.map(str::to_owned).to_vec() } else { set })
}
/// Pages that are open have them from the next time they connect. An empty list goes back to those of fan.
pub async fn set_lines(app: &App, by: &User, lines: &[String]) -> Res<()> {
    check_admin(by)?;
    let lines: Vec<String> =
        lines.iter().map(|l| l.trim().chars().take(60).collect::<String>()).filter(|l| !l.is_empty()).take(MOST_LINES).collect();
    set_choice(app, "lines", &json!(lines)).await
}

/// How the face of a Bot moves meanwhile; `any` is one of the others by chance. The first is the usual one.
const MOTIONS: [&str; 6] = ["hop", "look", "sway", "breathe", "roll", "any"];

pub async fn motion(app: &App) -> Res<&'static str> {
    let set = choice(app, "motion").await?;
    Ok(MOTIONS.into_iter().find(|m| set == *m).unwrap_or(MOTIONS[0]))
}
pub async fn set_motion(app: &App, by: &User, motion: &str) -> Res<()> {
    check_admin(by)?;
    if !MOTIONS.contains(&motion) {
        return Err(Fail::new(422, "invalid", "没有这种等待动作"));
    }
    set_choice(app, "motion", &json!(motion)).await
}

pub async fn invite(app: &App, user: &User) -> Res<Value> {
    if !invites_open(app).await? {
        return Err(Fail::new(403, "invites_closed", "管理员已关闭邀请"));
    }
    limit(app, &format!("invite:{}", user.id), 20, DAY).await?;
    let (code, expires) = (token(), now() + 7 * DAY);
    let id = store::add_invite(&app.db, &user.id, &sha256_hex(&code), expires).await?;
    Ok(json!({"id": id, "code": code, "expires_at": expires}))
}
pub async fn invites(app: &App, user: &User) -> Res<Vec<Value>> {
    store::invites(&app.db, &user.id).await
}
pub async fn revoke_invite(app: &App, user: &User, id: &str) -> Res<()> {
    store::revoke_invite(&app.db, id, &user.id).await
}

fn bad_invite() -> Fail {
    Fail::new(404, "bad_invite", "邀请链接已失效，请让对方重新发一个")
}

pub async fn inviter(app: &App, code: &str, ip: &str) -> Res<Person> {
    limit(app, &format!("join:{ip}"), 60, QUARTER).await?;
    if !invites_open(app).await? {
        return Err(bad_invite());
    }
    let (_, inviter) = store::open_invite(&app.db, &sha256_hex(code), false).await?.ok_or_else(bad_invite)?;
    people(&mut *app.db.acquire().await?, &[inviter]).await?.pop().ok_or_else(bad_invite)
}

/// Lock an invite for this transaction: its id and who made it. Fails when somebody else took it first.
pub async fn take_invite(app: &App, tx: &mut Tx, code: &str) -> Res<(String, String)> {
    if !invites_open(app).await? {
        return Err(bad_invite());
    }
    store::open_invite(&mut **tx, &sha256_hex(code), true).await?.ok_or_else(bad_invite)
}
pub async fn use_invite(tx: &mut Tx, invite_id: &str, user_id: &str) -> Res<()> {
    store::use_invite(tx, invite_id, user_id).await
}

pub async fn tidy(app: &App) -> Res<()> {
    store::tidy(&app.db).await
}
