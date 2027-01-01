use std::collections::BTreeMap;

use axum::{
    Json, Router,
    body::Body as RawBody,
    extract::{Path, Query, State},
    http::{HeaderMap, header},
    response::{IntoResponse, Response},
    routing::{delete, get, patch, post, put},
};
use serde::Deserialize;
use serde_json::{Value, json};

use super::{
    super::web::{Body, Caller, Done, Me, done, give_login, named, reply, take_login, within},
    Id, S,
    files::send_file,
};
use crate::{
    collab::{
        people::{self, Newcomer},
        team,
    },
    identity::{self, UserChange},
    platform::{App, Fail, Res, not_found},
};

pub(super) fn routes() -> Router<App> {
    Router::new()
        .route("/health", get(health))
        .route("/site", get(site))
        .route("/setup", get(is_new).post(set_up))
        .route("/login", post(log_in))
        .route("/login/requests", post(ask_login))
        .route("/login/requests/{code}", get(asking).post(allow_login))
        .route("/login/ticket", post(log_in_with_ticket))
        .route("/logout", post(log_out))
        .route("/me", get(whoami).patch(edit_me))
        .route("/me/password", post(change_password))
        .route("/me/avatar", put(set_avatar).delete(drop_avatar))
        .route("/avatars/{key}", get(avatar))
        .route("/users", get(users).post(add_user))
        .route("/users/find", get(find_user))
        .route("/users/{id}", patch(edit_user).delete(delete_user))
        .route("/settings/invites", put(switch_invites))
        .route("/invites", get(invites).post(invite))
        .route("/invites/{id}", delete(revoke_invite))
        .route("/join/{code}", get(inviter).post(join))
}

async fn health(State(app): S) -> Done {
    let _: i32 = crate::platform::qs!("SELECT 1").fetch_one(&app.db).await?;
    reply(json!({"ok": true, "version": env!("CARGO_PKG_VERSION")}))
}

/// For a page that was opened on the server itself: links for others need the address they use.
async fn site(State(app): S) -> Done {
    reply(json!({"address": app.config.address()}))
}

// ---- the first account

async fn is_new(State(app): S) -> Done {
    reply(json!({"open": identity::is_new(&app).await?}))
}
#[derive(Deserialize)]
struct First {
    key: String,
    username: String,
    display_name: String,
    password: String,
    device: Option<String>,
}
async fn set_up(State(app): S, Caller(client): Caller, Body(b): Body<First>) -> Res<Response> {
    let new = (b.username.trim(), b.display_name.as_str(), b.password.as_str());
    Ok(give_login(&identity::first_admin(&app, &b.key, new, &named(client, b.device.as_deref())).await?))
}

// ---- login and account

#[derive(Deserialize)]
struct Login {
    username: String,
    password: String,
    device: Option<String>,
}
async fn log_in(State(app): S, Caller(client): Caller, Body(b): Body<Login>) -> Res<Response> {
    Ok(give_login(&identity::log_in(&app, within(&b.username, 100)?, &b.password, &named(client, b.device.as_deref())).await?))
}
#[derive(Deserialize)]
struct Ticket {
    ticket: String,
}
#[derive(Deserialize)]
struct Asker {
    device: Option<String>,
}
/// A code for a phone that is signed in already. The ticket stays with whoever asked.
async fn ask_login(State(app): S, Caller(client): Caller, Body(b): Body<Asker>) -> Done {
    let (code, ticket) = identity::ask_login(&app, &named(client, b.device.as_deref())).await?;
    reply(json!({"code": code, "ticket": ticket, "minutes": 5}))
}
async fn asking(State(app): S, Me(user): Me, Path(code): Id) -> Done {
    reply(json!(identity::asking(&app, &user, &code).await?))
}
async fn allow_login(State(app): S, Me(user): Me, Path(code): Id) -> Done {
    identity::allow_login(&app, &user, &code).await?;
    done()
}
async fn log_in_with_ticket(State(app): S, Caller(client): Caller, Body(b): Body<Ticket>) -> Res<Response> {
    Ok(match identity::use_ticket(&app, within(&b.ticket, 100)?, &client).await? {
        Some(login) => give_login(&login),
        None => Json(json!({"waiting": true})).into_response(),
    })
}
async fn log_out(State(app): S, Me(user): Me) -> Res<Response> {
    identity::log_out(&app, &user).await?;
    Ok(take_login())
}

/// Who is signed in: for other pages under the same address, which hand on the cookie they were called with.
async fn whoami(Me(user): Me) -> Done {
    reply(
        json!({"id": user.id, "username": user.username, "display_name": user.display_name, "role": user.role, "is_admin": user.role == "admin"}),
    )
}
#[derive(Deserialize)]
struct Profile {
    display_name: Option<String>,
    about: Option<String>,
    call_name: Option<String>,
    wishes: Option<String>,
    preferences: Option<BTreeMap<String, Value>>,
}
async fn edit_me(State(app): S, Me(user): Me, Body(b): Body<Profile>) -> Done {
    if let Some(name) = b.display_name {
        people::set_name(&app, &user, &name).await?;
    }
    if let Some(about) = b.about {
        people::set_about(&app, &user, &about).await?;
    }
    if b.call_name.is_some() || b.wishes.is_some() {
        people::set_for_bots(&app, &user, b.call_name.as_deref(), b.wishes.as_deref()).await?;
    }
    if let Some(changes) = b.preferences {
        let changes = json!(changes);
        if changes.to_string().len() > 8000 {
            return Err(Fail::new(422, "invalid", "内容过长"));
        }
        identity::set_preferences(&app, &user.id, &changes).await?;
    }
    done()
}

#[derive(Deserialize)]
struct NewPassword {
    old: String,
    new: String,
}
async fn change_password(State(app): S, Me(user): Me, Body(b): Body<NewPassword>) -> Done {
    identity::change_password(&app, &user, &b.old, &b.new).await?;
    done()
}
fn sniff_avatar(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("image/jpeg")
    } else if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some("image/webp")
    } else {
        None
    }
}
async fn set_avatar(State(app): S, Me(user): Me, headers: HeaderMap, body: RawBody) -> Done {
    let kind = headers.get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).unwrap_or_default();
    if !["image/jpeg", "image/webp", "image/png"].contains(&kind) {
        return Err(Fail::new(400, "bad_image", "请选择图片"));
    }
    let bytes = axum::body::to_bytes(body, (1 << 20) + 1).await.map_err(|_| Fail::new(413, "file_too_large", "头像不能超过 1 MB"))?;
    if bytes.len() > (1 << 20) {
        return Err(Fail::new(413, "file_too_large", "头像不能超过 1 MB"));
    }
    if sniff_avatar(&bytes).is_none() {
        return Err(Fail::new(400, "bad_image", "请选择有效的图片"));
    }
    let saved = app.files.save(futures_util::stream::iter([Ok::<_, std::io::Error>(bytes)]), 1 << 20).await?;
    people::set_avatar(&app, &user, Some(&saved.key)).await?;
    done()
}
async fn drop_avatar(State(app): S, Me(user): Me) -> Done {
    people::set_avatar(&app, &user, None).await?;
    done()
}
async fn avatar(State(app): S, Me(_): Me, Path(key): Id) -> Res<Response> {
    if key.len() != 28 || !key.starts_with("b_") || !key.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return Err(not_found());
    }
    if !identity::has_avatar(&app, &key).await? {
        return Err(not_found());
    }
    let mut head = [0u8; 12];
    let n = {
        use tokio::io::AsyncReadExt;
        let mut f = tokio::fs::File::open(app.files.path(&key)).await.map_err(|_| not_found())?;
        f.read(&mut head).await.unwrap_or(0)
    };
    let mime = sniff_avatar(&head[..n]).unwrap_or("image/webp");
    // The key changes with the picture, so it may be kept.
    send_file(&app, &key, mime, "private, max-age=31536000, immutable", None).await
}

// ---- users, for administrators

#[derive(Deserialize)]
struct NewUser {
    username: String,
    display_name: String,
    password: String,
    #[serde(default)]
    role: Role,
}
#[derive(Deserialize, Default, Clone, Copy)]
#[serde(rename_all = "lowercase")]
enum Role {
    Admin,
    #[default]
    User,
}
impl Role {
    fn name(self) -> &'static str {
        if matches!(self, Self::Admin) { "admin" } else { "user" }
    }
}
async fn users(State(app): S, Me(user): Me) -> Done {
    reply(json!({"items": identity::all_users(&app, &user).await?, "invites_open": identity::invites_open(&app).await?}))
}
async fn add_user(State(app): S, Me(user): Me, Body(b): Body<NewUser>) -> Done {
    let id = identity::create_user(&app, Some(&user), b.username.trim(), &b.display_name, &b.password, b.role.name()).await?;
    reply(json!({"id": id}))
}
#[derive(Deserialize)]
struct ByName {
    username: String,
}
async fn find_user(State(app): S, Me(user): Me, Query(q): Query<ByName>) -> Done {
    reply(identity::find(&app, &user, within(&q.username, 100)?).await?)
}
#[derive(Deserialize)]
struct EditUser {
    enabled: Option<bool>,
    role: Option<Role>,
    password: Option<String>,
}
async fn edit_user(State(app): S, Me(user): Me, Path(id): Id, Body(b): Body<EditUser>) -> Done {
    let change = UserChange { enabled: b.enabled, role: b.role.map(Role::name), password: b.password.as_deref() };
    identity::edit_user(&app, &user, &id, change).await?;
    if b.enabled == Some(false) {
        team::cut_off(&app, &id, false).await?;
    }
    done()
}
async fn delete_user(State(app): S, Me(user): Me, Path(id): Id) -> Done {
    people::delete_user(&app, &user, &id).await?;
    done()
}
#[derive(Deserialize)]
struct Switch {
    open: bool,
}
async fn switch_invites(State(app): S, Me(user): Me, Body(b): Body<Switch>) -> Done {
    identity::set_invites_open(&app, &user, b.open).await?;
    done()
}

// ---- invitations

async fn invites(State(app): S, Me(user): Me) -> Done {
    reply(json!({"items": identity::invites(&app, &user).await?, "open": identity::invites_open(&app).await?}))
}
async fn invite(State(app): S, Me(user): Me) -> Done {
    reply(identity::invite(&app, &user).await?)
}
async fn revoke_invite(State(app): S, Me(user): Me, Path(id): Id) -> Done {
    identity::revoke_invite(&app, &user, &id).await?;
    done()
}
async fn inviter(State(app): S, Caller(client): Caller, Path(code): Id) -> Done {
    let person = identity::inviter(&app, &code, &client.ip).await?;
    reply(json!({"name": person.name}))
}
#[derive(Deserialize)]
struct Join {
    username: String,
    display_name: String,
    password: String,
    device: Option<String>,
}
async fn join(State(app): S, Caller(client): Caller, Path(code): Id, Body(b): Body<Join>) -> Res<Response> {
    let new = Newcomer { username: b.username.trim(), name: &b.display_name, password: &b.password };
    Ok(give_login(&people::register(&app, &code, &new, &named(client, b.device.as_deref())).await?))
}
