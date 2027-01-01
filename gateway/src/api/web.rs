//! What every request goes through: who is asking, from which address, and whether this site's own page sent it.
use std::{
    net::SocketAddr,
    time::{Duration, Instant},
};

use axum::{
    Json,
    extract::{ConnectInfo, FromRequest, FromRequestParts, MatchedPath, Request, State},
    http::{HeaderMap, HeaderName, HeaderValue, Method, StatusCode, header, request::Parts},
    middleware::Next,
    response::{IntoResponse, Response},
};
use serde::{Serialize, de::DeserializeOwned};
use serde_json::{Value, json};
use tower_http::cors::CorsLayer;
use tracing::Instrument;

use crate::{
    identity::{self, Client, Login, User},
    platform::{App, Fail, Res, config::Config, now, trace},
};

const COOKIE: &str = "__Host-fan";
/// The oldest client of each kind that still understands us.
pub const OLDEST: [(&str, u32); 3] = [("web", 1), ("ios", 1), ("android", 1)];
/// These hold their login themselves instead of in a cookie.
const APPS: [&str; 2] = ["ios", "android"];
/// Even a client that is too old may ask these.
const ALWAYS: [&str; 2] = ["/api/version", "/api/health"];
const CSP: &str = "default-src 'self'; img-src 'self' blob: data:; media-src 'self' blob: data:; style-src 'self' 'unsafe-inline'; frame-src 'self' blob:; \
                   object-src 'none'; base-uri 'none'; form-action 'self'; frame-ancestors 'none'";

fn text<'a>(headers: &'a HeaderMap, name: &str) -> &'a str {
    headers.get(name).and_then(|v| v.to_str().ok()).unwrap_or_default()
}

fn client(headers: &HeaderMap) -> (&str, &str) {
    text(headers, "x-fan-client").split_once('/').unwrap_or_default()
}

/// Refuses requests another website made in the user's name, and clients too old to understand the answers.
fn problem(app: &App, method: &Method, path: &str, headers: &HeaderMap) -> Option<Fail> {
    let (kind, version) = client(headers);
    let major: Option<u32> = version.split('.').next().and_then(|v| v.parse().ok());
    if !ALWAYS.contains(&path) && OLDEST.iter().any(|(k, oldest)| *k == kind && major.is_some_and(|m| m < *oldest)) {
        return Some(Fail::new(426, "client_outdated", if kind == "web" { "版本太旧，请刷新页面" } else { "版本太旧，请更新 APP" }));
    }
    // Another website can send neither of these headers without being allowed to first. Apps and computers use no cookie.
    let not_a_page = headers.contains_key(header::AUTHORIZATION) || kind == "host" || APPS.contains(&kind);
    if method == Method::GET || method == Method::HEAD || not_a_page {
        return None;
    }
    let origin = text(headers, "origin");
    let host = origin.split_once("://").map_or("", |(_, host)| host);
    let own = !host.is_empty() && (host == text(headers, "host") || app.config.origins.iter().any(|o| o == origin));
    (text(headers, "x-fan") != "1" || !own).then(|| Fail::new(403, "wrong_origin", "请求被拒绝，请刷新页面"))
}

/// The pages inside an app come from an address of the phone itself and may only use a token.
pub fn from_apps(config: &Config) -> CorsLayer {
    let origins: Vec<HeaderValue> = config.app_origins.iter().filter_map(|o| o.parse().ok()).collect();
    CorsLayer::new()
        .allow_origin(origins)
        .allow_methods([Method::GET, Method::POST, Method::PUT, Method::PATCH, Method::DELETE])
        .allow_headers([
            header::AUTHORIZATION,
            header::CONTENT_TYPE,
            HeaderName::from_static("x-fan"),
            HeaderName::from_static("x-fan-client"),
            HeaderName::from_static("x-request-id"),
        ])
        .expose_headers([header::CONTENT_DISPOSITION, HeaderName::from_static("x-request-id")])
        .max_age(Duration::from_secs(86400))
}

/// These wait for something else, so how long they take says nothing about the gateway.
const WAIT: [&str; 6] = ["/api/stream", "/api/files", "/api/files/{id}", "/api/me/avatar", "/api/machines/{id}/ask", "/api/machine/link"];

/// Every request has a number: from the client when it sends one, back in the answer, and in each line of the log about it.
/// What is logged and counted names the route, never what was asked for.
pub async fn guard(State(app): State<App>, request: Request, next: Next) -> Response {
    if !request.uri().path().starts_with("/api/") {
        return checked(&app, request, next).await;
    }
    let (id, begun) = (trace::number(text(request.headers(), "x-request-id")), Instant::now());
    let route = request.extensions().get::<MatchedPath>().map_or("/api/?", MatchedPath::as_str).to_owned();
    let what = format!("{} {route}", request.method());
    let span = tracing::info_span!("request", id);
    let mut response = trace::within(id.clone(), checked(&app, request, next)).instrument(span.clone()).await;
    let (status, ms) = (response.status().as_u16(), begun.elapsed().as_millis() as i64);
    span.in_scope(|| tracing::info!(status, ms, "{what}"));
    app.stats.count(
        "requests",
        match status {
            500.. => "broken",
            400.. => "refused",
            _ => "ok",
        },
    );
    if status >= 500 {
        app.stats.count("broken", what);
    }
    if !WAIT.contains(&route.as_str()) {
        app.stats.took("answers", ms);
    }
    if let Ok(id) = HeaderValue::from_str(&id) {
        response.headers_mut().insert("x-request-id", id);
    }
    response
}

async fn checked(app: &App, request: Request, next: Next) -> Response {
    let api = request.uri().path().starts_with("/api/");
    let mut response = if request.uri().path().contains("%00") {
        crate::platform::not_found().into_response() // the database cannot even look for it
    } else {
        match problem(app, request.method(), request.uri().path(), request.headers()).filter(|_| api) {
            Some(fail) => fail.into_response(),
            None => next.run(request).await,
        }
    };
    let headers = response.headers_mut();
    let mut set = |name: HeaderName, value: &'static str| {
        headers.entry(name).or_insert(HeaderValue::from_static(value));
    };
    set(header::X_CONTENT_TYPE_OPTIONS, "nosniff");
    set(header::REFERRER_POLICY, "same-origin");
    set(header::CONTENT_SECURITY_POLICY, CSP);
    if api {
        set(header::CACHE_CONTROL, "no-store");
    }
    response
}

/// Only our own proxy may say whom it speaks for.
fn ip(config: &Config, parts: &Parts) -> String {
    let direct = parts.extensions.get::<ConnectInfo<SocketAddr>>().map(|c| c.0.ip());
    match direct {
        Some(direct) if config.proxies.contains(&direct) => text(&parts.headers, "x-forwarded-for")
            .rsplit(',')
            .next()
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .map_or(direct.to_string(), str::to_owned),
        Some(direct) => direct.to_string(),
        None => "?".into(),
    }
}

/// The page of a component may only be shown inside a page of ours, or by an app in a window of its own.
pub fn is_app(headers: &HeaderMap) -> bool {
    APPS.contains(&client(headers).0)
}

/// The secret a request signs in with: an app or computer sends it as a header, a page as a cookie.
pub fn secret(headers: &HeaderMap) -> String {
    if let Some((kind, value)) = text(headers, "authorization").split_once(' ')
        && kind.eq_ignore_ascii_case("bearer")
    {
        return value.trim().to_owned();
    }
    if is_app(headers) {
        return String::new();
    }
    let cookies = headers.get_all(header::COOKIE).iter().filter_map(|v| v.to_str().ok()).flat_map(|v| v.split(';'));
    cookies
        .filter_map(|c| c.trim().split_once('='))
        .find(|(name, _)| *name == COOKIE)
        .map(|(_, value)| value.to_owned())
        .unwrap_or_default()
}

/// The signed-in user. A route that names it cannot be reached without a login.
pub struct Me(pub User);

impl FromRequestParts<App> for Me {
    type Rejection = Fail;
    async fn from_request_parts(parts: &mut Parts, app: &App) -> Res<Self> {
        let secret = secret(&parts.headers);
        let user = if secret.is_empty() { None } else { identity::current_user(app, &secret).await? };
        user.map(Me).ok_or_else(|| Fail::new(401, "signed_out", "请先登录"))
    }
}

/// What kind of client this is, with a name for the list of devices.
pub struct Caller(pub Client);

impl FromRequestParts<App> for Caller {
    type Rejection = Fail;
    async fn from_request_parts(parts: &mut Parts, app: &App) -> Res<Self> {
        let kind = client(&parts.headers).0;
        let agent = text(&parts.headers, "user-agent");
        let first = |names: &[(&str, &'static str)]| names.iter().find(|(mark, _)| agent.contains(mark)).map(|(_, name)| *name);
        let system = first(&[
            ("iPhone", "iPhone"),
            ("iPad", "iPad"),
            ("Android", "Android 手机"),
            ("Windows", "Windows 电脑"),
            ("Macintosh", "Mac"),
            ("Linux", "Linux"),
        ]);
        let browser = first(&[
            ("MicroMessenger", "微信"),
            ("Edg", "Edge"),
            ("Firefox", "Firefox"),
            ("Chrome", "Chrome"),
            ("CriOS", "Chrome"),
            ("Safari", "Safari"),
        ]);
        let device: Vec<&str> = [system, browser].into_iter().flatten().collect();
        Ok(Self(Client {
            kind: if APPS.contains(&kind) { kind } else { "web" }.into(),
            device: (!device.is_empty()).then(|| device.join(" · ")),
            ip: ip(&app.config, parts),
        }))
    }
}

/// An app can say better than its headers what the device is called.
pub fn named(client: Client, device: Option<&str>) -> Client {
    let device = device.map(|name| name.trim().chars().take(30).collect::<String>()).filter(|name| !name.is_empty());
    Client { device: device.or(client.device), ..client }
}

/// A page keeps its login in a cookie scripts cannot read; an app is handed the token and stores it itself.
pub fn give_login(login: &Login) -> Response {
    let Login { client, secret, expires_at } = login;
    if client != "web" {
        return Json(json!({"token": secret, "expires_at": expires_at})).into_response();
    }
    let seconds = (expires_at - now()) / 1000;
    let cookie = format!("{COOKIE}={secret}; Max-Age={seconds}; Path=/; Secure; HttpOnly; SameSite=Lax");
    ([(header::SET_COOKIE, cookie)], Json(json!({"expires_at": expires_at}))).into_response()
}
pub fn take_login() -> Response {
    ([(header::SET_COOKIE, format!("{COOKIE}=; Max-Age=0; Path=/; Secure; HttpOnly; SameSite=Lax"))], Json(json!({}))).into_response()
}

/// A body of the expected shape. Characters the database cannot store are taken out.
pub struct Body<T>(pub T);

pub fn clean(value: &mut Value) {
    match value {
        Value::String(s) if s.contains('\0') => s.retain(|c| c != '\0'),
        Value::Array(items) => items.iter_mut().for_each(clean),
        Value::Object(fields) => fields.values_mut().for_each(clean),
        _ => {}
    }
}

async fn read<T: DeserializeOwned>(request: Request, most: usize) -> Res<T> {
    let invalid = |detail: String| Fail { detail: Some(detail), ..Fail::new(422, "invalid", "请求内容无效，请刷新后重试") };
    let bytes = axum::body::to_bytes(request.into_body(), most).await.map_err(|e| invalid(e.to_string()))?;
    let mut value: Value = serde_json::from_slice(&bytes).map_err(|e| invalid(e.to_string()))?;
    clean(&mut value);
    serde_json::from_value(value).map_err(|e| invalid(e.to_string()))
}
impl<T: DeserializeOwned> FromRequest<App> for Body<T> {
    type Rejection = Fail;
    async fn from_request(request: Request, _app: &App) -> Res<Self> {
        read(request, 512 << 10).await.map(Self)
    }
}
/// The same for the few requests that carry a whole component or everything in it.
pub struct Big<T>(pub T);
impl<T: DeserializeOwned> FromRequest<App> for Big<T> {
    type Rejection = Fail;
    async fn from_request(request: Request, _app: &App) -> Res<Self> {
        read(request, 32 << 20).await.map(Self)
    }
}

/// The answer of a route that has nothing to tell.
pub type Done = Res<Json<Value>>;
pub fn done() -> Done {
    Ok(Json(json!({})))
}
pub fn reply(value: impl Serialize) -> Done {
    Ok(Json(serde_json::to_value(value)?))
}
pub async fn unknown() -> Response {
    crate::platform::not_found().into_response()
}
pub fn broken(_: Box<dyn std::any::Any + Send>) -> Response {
    (StatusCode::INTERNAL_SERVER_ERROR, Fail::new(500, "broken", "服务器出错，请稍后重试")).into_response()
}

/// Text a client sends for a name, code or note.
pub fn within(text: &str, most: usize) -> Res<&str> {
    if text.chars().count() <= most { Ok(text.trim()) } else { Err(Fail::new(422, "invalid", "内容过长")) }
}
