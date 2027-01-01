//! Public HTTP routes for the component market (X9 X10 X11 X12, V7 reports).
use axum::{
    Router,
    body::Body as RawBody,
    extract::{Path, Query, State},
    http::{HeaderMap, header},
    response::{IntoResponse, Response},
    routing::{delete, get, post},
};
use serde::Deserialize;
use serde_json::json;

use super::web::{Body, Done, Me, done, reply, within};
use crate::{
    collab::market,
    panel::market as rules,
    platform::{App, Fail, Res},
};

type S = State<App>;
type Id = Path<String>;

pub fn routes() -> Router<App> {
    Router::new()
        .route("/market", get(browse))
        .route("/market/categories", get(categories))
        .route("/market/index", get(local_index))
        .route("/market/public/{id}", get(public_export))
        .route("/market/listings", post(publish))
        .route("/market/listings/{id}", get(detail).delete(unlist))
        .route("/market/listings/{id}/shots", post(add_shot))
        .route("/market/listings/{id}/shots/{shot}", delete(remove_shot))
        .route("/market/shots/{shot}", get(read_shot))
        .route("/market/indexes", get(list_indexes).post(add_index))
        .route("/market/indexes/{id}", get(read_index).delete(remove_index))
        .route("/market/import/github", post(import_github))
        .route("/market/import/url", post(import_url))
        .route("/market/components/{id}/disable", post(disable).delete(enable))
        .route("/market/reports", get(list_reports).post(report))
        .route("/market/reports/{id}/handle", post(handle_report))
        .route("/components/{id}/export", get(export))
}

#[derive(Deserialize)]
struct BrowseQuery {
    category: Option<String>,
    q: Option<String>,
    #[serde(default)]
    include_unlisted: bool,
    #[serde(default)]
    include_disabled: bool,
    #[serde(default = "default_limit")]
    limit: i64,
    #[serde(default)]
    offset: i64,
}
fn default_limit() -> i64 {
    20
}

async fn categories() -> Done {
    reply(json!({"items": rules::categories()}))
}

async fn browse(State(app): S, Me(user): Me, Query(q): Query<BrowseQuery>) -> Done {
    let req = market::Browse {
        category: q.category.as_deref(),
        q: q.q.as_deref(),
        include_unlisted: q.include_unlisted,
        include_disabled: q.include_disabled,
        limit: q.limit,
        offset: q.offset,
    };
    reply(market::browse(&app, &user, req).await?)
}

async fn detail(State(app): S, Me(user): Me, Path(id): Id) -> Done {
    reply(market::detail(&app, &user, &id).await?)
}

#[derive(Deserialize)]
struct PublishBody {
    component_id: String,
    version: Option<i64>,
    category: String,
    #[serde(default)]
    summary: String,
}
async fn publish(State(app): S, Me(user): Me, Body(b): Body<PublishBody>) -> Done {
    let req = market::Publish {
        component_id: within(&b.component_id, 64)?,
        version: b.version,
        category: within(&b.category, 40)?,
        summary: &b.summary,
    };
    reply(market::publish(&app, &user, req).await?)
}

async fn unlist(State(app): S, Me(user): Me, Path(id): Id) -> Done {
    market::unlist(&app, &user, &id).await?;
    done()
}

async fn add_shot(State(app): S, Me(user): Me, Path(id): Id, headers: HeaderMap, body: RawBody) -> Done {
    let mime =
        headers.get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).unwrap_or_default().split(';').next().unwrap_or_default().trim();
    reply(market::add_shot(&app, &user, &id, mime, body.into_data_stream()).await?)
}

async fn remove_shot(State(app): S, Me(user): Me, Path((id, shot)): Path<(String, String)>) -> Done {
    market::remove_shot(&app, &user, &id, &shot).await?;
    done()
}

async fn read_shot(State(app): S, Me(user): Me, Path(shot): Id) -> Res<Response> {
    let (blob, mime) = market::read_shot(&app, &user, &shot).await?;
    let file = tokio::fs::File::open(app.files.path(&blob)).await.map_err(|_| crate::platform::not_found())?;
    let size = file.metadata().await?.len();
    let body = RawBody::from_stream(tokio_util::io::ReaderStream::new(file));
    Ok((
        [
            (header::CONTENT_LENGTH, size.to_string()),
            (header::CONTENT_TYPE, mime),
            (header::CACHE_CONTROL, "private, max-age=86400".into()),
            (header::CONTENT_SECURITY_POLICY, "default-src 'none'; sandbox".into()),
        ],
        body,
    )
        .into_response())
}

// ---- export / import

#[derive(Deserialize)]
struct VersionQuery {
    version: Option<i64>,
}
fn export_response(filename: &str, data: serde_json::Value) -> Res<Response> {
    let bytes = serde_json::to_vec_pretty(&data)?;
    let encoded: String = filename
        .bytes()
        .map(|b| if b.is_ascii_alphanumeric() || b"-._~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") })
        .collect();
    Ok((
        [
            (header::CONTENT_TYPE, "application/json; charset=utf-8".to_owned()),
            (header::CONTENT_DISPOSITION, format!("attachment; filename*=UTF-8''{encoded}")),
            (header::CACHE_CONTROL, "no-store".to_owned()),
        ],
        bytes,
    )
        .into_response())
}

async fn export(State(app): S, Me(user): Me, Path(id): Id, Query(q): Query<VersionQuery>) -> Res<Response> {
    let (filename, data) = market::export(&app, Some(&user), &id, q.version, false).await?;
    export_response(&filename, data)
}

async fn public_export(State(app): S, Path(id): Id) -> Res<Response> {
    let (_, data) = market::export(&app, None, &id, None, true).await?;
    Ok((
        [(header::CONTENT_TYPE, "application/json; charset=utf-8"), (header::CACHE_CONTROL, "public, max-age=300")],
        serde_json::to_vec(&data)?,
    )
        .into_response())
}

fn origin_of(app: &App, headers: &HeaderMap) -> String {
    if let Some(first) = app.config.origins.first() {
        return first.clone();
    }
    let host = headers
        .get(header::HOST)
        .and_then(|v| v.to_str().ok())
        .filter(|h| !h.is_empty() && h.len() < 254 && h.chars().all(|c| c.is_ascii_alphanumeric() || ".-:[]".contains(c)))
        .unwrap_or("localhost");
    let proto =
        headers.get("x-forwarded-proto").and_then(|v| v.to_str().ok()).filter(|p| matches!(*p, "http" | "https")).unwrap_or("https");
    format!("{proto}://{host}")
}

async fn local_index(State(app): S, headers: HeaderMap) -> Res<Response> {
    let data = market::local_index(&app, &origin_of(&app, &headers)).await?;
    Ok((
        [(header::CONTENT_TYPE, "application/json; charset=utf-8"), (header::CACHE_CONTROL, "public, max-age=60")],
        serde_json::to_vec(&data)?,
    )
        .into_response())
}

#[derive(Deserialize)]
struct AddIndex {
    url: String,
    name: Option<String>,
}
async fn list_indexes(State(app): S, Me(user): Me) -> Done {
    reply(market::list_indexes(&app, &user).await?)
}
async fn add_index(State(app): S, Me(user): Me, Body(b): Body<AddIndex>) -> Done {
    reply(market::add_index(&app, &user, within(&b.url, 500)?, b.name.as_deref()).await?)
}
async fn remove_index(State(app): S, Me(user): Me, Path(id): Id) -> Done {
    market::remove_index(&app, &user, &id).await?;
    done()
}
#[derive(Deserialize)]
struct IndexFilter {
    category: Option<String>,
    q: Option<String>,
}
async fn read_index(State(app): S, Me(user): Me, Path(id): Id, Query(q): Query<IndexFilter>) -> Done {
    reply(market::read_index(&app, &user, &id, q.category.as_deref(), q.q.as_deref()).await?)
}

#[derive(Deserialize)]
struct ImportGithub {
    url: String,
    #[serde(rename = "ref")]
    git_ref: Option<String>,
    path: Option<String>,
}
async fn import_github(State(app): S, Me(user): Me, Body(b): Body<ImportGithub>) -> Done {
    reply(market::import_from_github(&app, &user, within(&b.url, 500)?, b.git_ref.as_deref(), b.path.as_deref()).await?)
}

#[derive(Deserialize)]
struct ImportUrl {
    url: String,
}
async fn import_url(State(app): S, Me(user): Me, Body(b): Body<ImportUrl>) -> Done {
    reply(json!({"id": market::import_from_url(&app, &user, within(&b.url, 500)?).await?}))
}

// ---- disable / enable / reports

#[derive(Deserialize)]
struct DisableBody {
    reason: String,
}
async fn disable(State(app): S, Me(user): Me, Path(id): Id, Body(b): Body<DisableBody>) -> Done {
    market::disable(&app, &user, &id, &b.reason).await?;
    done()
}
async fn enable(State(app): S, Me(user): Me, Path(id): Id) -> Done {
    market::enable(&app, &user, &id).await?;
    done()
}

#[derive(Deserialize)]
struct NewReport {
    component_id: String,
    reason: String,
    #[serde(default)]
    detail: String,
}
async fn report(State(app): S, Me(user): Me, Body(b): Body<NewReport>) -> Done {
    reply(market::report(&app, &user, within(&b.component_id, 64)?, within(&b.reason, 40)?, &b.detail).await?)
}

#[derive(Deserialize)]
struct ReportQuery {
    state: Option<String>,
    #[serde(default = "default_limit")]
    limit: i64,
    #[serde(default)]
    offset: i64,
}
async fn list_reports(State(app): S, Me(user): Me, Query(q): Query<ReportQuery>) -> Done {
    reply(market::list_reports(&app, &user, q.state.as_deref(), q.limit, q.offset).await?)
}

#[derive(Deserialize)]
struct HandleReport {
    action: String,
    #[serde(default)]
    note: String,
}
async fn handle_report(State(app): S, Me(user): Me, Path(id): Id, Body(b): Body<HandleReport>) -> Done {
    let action = within(&b.action, 20)?;
    if !["dismiss", "unlist", "disable"].contains(&action) {
        return Err(Fail::new(422, "invalid", "不支持的处理方式"));
    }
    market::handle_report(&app, &user, &id, action, &b.note).await?;
    done()
}
