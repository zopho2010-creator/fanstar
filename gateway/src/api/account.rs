//! Staying signed in, the devices somebody is signed in on, and what people do with their account as a whole: take their data
//! along, close it.
use axum::{
    Router,
    body::Body as RawBody,
    extract::{Path, State},
    http::{HeaderMap, header},
    response::{IntoResponse, Response},
    routing::{get, patch, post},
};
use serde::Deserialize;
use serde_json::{Value, json};

use super::{
    routes::file_headers,
    web::{Body, Done, Me, OLDEST, done, give_login, reply, secret, take_login},
};
use crate::{
    collab::{export, people},
    identity,
    machines::pack,
    platform::{App, Res, not_found},
};

type S = State<App>;

pub fn routes() -> Router<App> {
    Router::new()
        .route("/version", get(version))
        .route("/login/renew", post(renew))
        .route("/me/logins", get(logins).delete(drop_others))
        .route("/me/logins/{id}", patch(name_login).delete(drop_login))
        .route("/me/export", get(state).post(ask))
        .route("/me/export/file", get(file))
        .route("/me/close", post(close))
}

/// For everybody: what runs here, the oldest clients it still understands, and where a newer app is to be had.
async fn version(State(app): S, headers: HeaderMap) -> Done {
    let oldest: serde_json::Map<String, Value> = OLDEST.iter().map(|(kind, version)| ((*kind).to_owned(), json!(version))).collect();
    let [ios, android] = app.config.app_downloads.each_ref().map(|address| Some(address.clone()).filter(|a| !a.is_empty()));
    let (windows, linux, apk) = (pack::windows(&app).await, pack::linux(&app).await, pack::android(&app).await);
    // An address set by hand comes first, a store for example.
    let android = android.or_else(|| apk.as_ref().and(super::install::origin(&headers)).map(|origin| format!("{origin}/install/android")));
    let client = |c: Option<pack::Client>| c.map(|c| json!({"version": c.version, "size": c.size}));
    reply(json!({
        "version": env!("CARGO_PKG_VERSION"), "oldest": oldest, "download": {"ios": ios, "android": android},
        "clients": {"windows": client(windows), "linux": client(linux), "android": client(apk)},
    }))
}

// ---- devices

async fn renew(State(app): S, headers: HeaderMap) -> Res<Response> {
    Ok(give_login(&identity::renew(&app, &secret(&headers)).await?))
}
async fn logins(State(app): S, Me(user): Me) -> Done {
    reply(json!({"items": identity::logins(&app, &user).await?}))
}
#[derive(Deserialize)]
struct Device {
    device: String,
}
async fn name_login(State(app): S, Me(user): Me, Path(id): Path<String>, Body(b): Body<Device>) -> Done {
    identity::name_login(&app, &user, &id, &b.device).await?;
    done()
}
async fn drop_login(State(app): S, Me(user): Me, Path(id): Path<String>) -> Done {
    identity::drop_login(&app, &user, &id).await?;
    done()
}
async fn drop_others(State(app): S, Me(user): Me) -> Done {
    identity::drop_other_logins(&app, &user).await?;
    done()
}

// ---- the account as a whole

async fn state(State(app): S, Me(user): Me) -> Done {
    reply(export::state(&app, &user.id).await?)
}
async fn ask(State(app): S, Me(user): Me) -> Done {
    export::ask(&app, &user.id).await?;
    reply(export::state(&app, &user.id).await?)
}
/// The address is the same for everybody and only gives them their own.
async fn file(State(app): S, Me(user): Me) -> Res<Response> {
    let file = tokio::fs::File::open(export::file(&app, &user.id).await?).await.map_err(|_| not_found())?;
    let length = [(header::CONTENT_LENGTH, file.metadata().await?.len().to_string())];
    let body = RawBody::from_stream(tokio_util::io::ReaderStream::new(file));
    Ok((length, file_headers("我的繁星数据.zip", "application/zip", "no-store", true), body).into_response())
}

#[derive(Deserialize)]
struct Close {
    password: String,
}
async fn close(State(app): S, Me(user): Me, Body(b): Body<Close>) -> Res<Response> {
    people::close_account(&app, &user, &b.password).await?;
    Ok(take_login())
}
