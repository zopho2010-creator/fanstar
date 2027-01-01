//! The sidebar: components, their contents, and the page a component runs in.
use std::sync::LazyLock;

use axum::{
    Router,
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
    routing::{get, patch, post, put},
};
use serde::Deserialize;
use serde_json::json;

use super::{
    routes::few,
    web::{Big, Body, Done, Me, done, is_app, reply, within},
};
use crate::{
    collab::{
        side::{self, Who},
        tasks,
    },
    panel::{self, Converted, Edit, ICONS},
    platform::{App, Res, not_found, sha256_hex},
};

type S = State<App>;
type Id = Path<String>;

pub fn routes() -> Router<App> {
    Router::new()
        .route("/components", get(library).post(import))
        .route("/components/{id}", get(about))
        .route("/components/{id}/keep", put(keep).delete(unkeep))
        .route("/components/{id}/copy", post(copy))
        .route("/components/{id}/share", post(share))
        .route("/code/{hash}", get(manifest))
        .route("/drafts/{id}/take", post(take_draft))
        .route("/chats/{id}/components", post(place))
        .route("/placements/{id}", patch(edit))
        .route("/placements/{id}/items", get(items).post(write))
        .route("/placements/{id}/items/{item}/runs", get(past))
        .route("/placements/{id}/history", get(history))
        .route("/changes/undo", post(undo))
}

// ---- the page of a component

/// What every component starts with: the colours and controls of fan, and `fan` itself.
static HEAD: LazyLock<String> = LazyLock::new(|| {
    let css = [
        include_str!("../../../web/src/styles/colors.css"),
        include_str!("../../../web/src/styles/kit.css"),
        include_str!("../../components/frame.css"),
    ]
    .join("\n");
    let sdk = include_str!("../../components/sdk.js").replace("/*icons*/{}", ICONS);
    format!(
        "<!doctype html><html lang=\"zh-CN\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1,viewport-fit=cover\">\
         <style>@layer base, components;\n{css}</style><script>{sdk}</script></head><body>"
    )
});
static KIT: LazyLock<String> = LazyLock::new(|| sha256_hex(&HEAD)[..16].to_owned());

#[derive(Deserialize)]
pub struct PageQuery {
    #[serde(default)]
    c: Option<String>,
}
/// Found by its hash, without a login: the frame it runs in has none. The page around it only allows frames of this site, so a
/// component cannot replace itself by another page either.
pub async fn page(State(app): S, Path(hash): Id, Query(q): Query<PageQuery>, headers: HeaderMap) -> Res<Response> {
    // As a page of its own it could lead somebody elsewhere.
    if !is_app(&headers) && headers.get("sec-fetch-dest").is_some_and(|dest| dest != "iframe") {
        return Err(not_found());
    }
    if let Some(reason) = panel::disabled_reason_of_hash(&app, &hash, q.c.as_deref()).await? {
        return Err(panel::disabled_error(Some(&reason)));
    }
    let (manifest, html) = panel::code(&app, &hash).await?;
    let tag = format!("\"{}-{}\"", hash.get(..16).unwrap_or_default(), *KIT);
    let hosts = if manifest.hosts.is_empty() {
        "'none'".to_owned()
    } else {
        manifest.hosts.iter().map(|h| format!("https://{h}")).collect::<Vec<_>>().join(" ")
    };
    let frames = std::iter::once("'self'")
        .chain(app.config.app_origins.iter().map(String::as_str).filter(|s| !s.is_empty()))
        .collect::<Vec<_>>()
        .join(" ");
    let csp = format!(
        "sandbox allow-scripts; default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; img-src data: blob:; font-src data:; connect-src {hosts}; \
         base-uri 'none'; form-action 'none'; frame-ancestors {frames}; require-trusted-types-for 'script'; trusted-types default"
    );
    let known = headers.get(header::IF_NONE_MATCH).is_some_and(|v| v.as_bytes().windows(tag.len()).any(|w| w == tag.as_bytes()));
    let head = [
        (header::ETAG, tag),
        (header::CACHE_CONTROL, "private, no-cache".into()),
        (header::CONTENT_SECURITY_POLICY, csp),
        (header::CONTENT_TYPE, "text/html; charset=utf-8".into()),
    ];
    Ok(if known {
        (StatusCode::NOT_MODIFIED, head).into_response()
    } else {
        (head, format!("{}{html}</body></html>", *HEAD)).into_response()
    })
}
/// What a component says about itself.
async fn manifest(State(app): S, Me(_): Me, Path(hash): Id) -> Done {
    let (manifest, html) = panel::code(&app, &hash).await?;
    reply(json!({"manifest": manifest, "html": html}))
}

// ---- my components

async fn library(State(app): S, Me(user): Me) -> Done {
    reply(json!({"items": side::library(&app, &user).await?, "own": side::with_fan(&user)}))
}
async fn about(State(app): S, Me(user): Me, Path(id): Id) -> Done {
    reply(side::about(&app, &user, &id).await?)
}
#[derive(Deserialize)]
struct Which {
    version: Option<i64>,
    /// Whoever showed it.
    from: Option<String>,
    #[serde(default)]
    confirm_permissions: bool,
}
async fn keep(State(app): S, Me(user): Me, Path(id): Id, Body(b): Body<Which>) -> Done {
    side::keep(&app, &user, &id, b.version, b.from.as_deref(), b.confirm_permissions).await?;
    done()
}
async fn unkeep(State(app): S, Me(user): Me, Path(id): Id) -> Done {
    panel::unkeep(&app, &user.id, &id).await?;
    done()
}
async fn copy(State(app): S, Me(user): Me, Path(id): Id, Body(b): Body<Which>) -> Done {
    reply(json!({"id": side::copy(&app, &user, &id, b.version).await?}))
}
#[derive(Deserialize)]
struct Share {
    client_id: String,
    version: Option<i64>,
    chats: Vec<String>,
    #[serde(default)]
    note: String,
}
async fn share(State(app): S, Me(user): Me, Path(id): Id, Body(b): Body<Share>) -> Done {
    few(&b.chats, 20)?;
    side::share(&app, &user, &id, b.version, &b.chats, within(&b.note, crate::chat::MAX_TEXT)?, within(&b.client_id, 100)?).await?;
    done()
}
async fn import(State(app): S, Me(user): Me, Big(b): Big<panel::ExportedFile>) -> Done {
    reply(json!({"id": crate::collab::market::import_exported(&app, &user, b, Some("file")).await?}))
}
#[derive(Deserialize)]
struct Take {
    chat_id: Option<String>,
}
async fn take_draft(State(app): S, Me(user): Me, Path(id): Id, Body(b): Body<Take>) -> Done {
    let (component, placement) = side::take_draft(&app, &user, &id, b.chat_id.as_deref()).await?;
    reply(json!({"id": component, "placement_id": placement}))
}

async fn past(State(app): S, Me(user): Me, Path((id, item)): Path<(String, String)>) -> Done {
    reply(json!({"items": tasks::past(&app, &user.id, &id, &item).await?}))
}

// ---- in a chat

#[derive(Deserialize)]
struct Place {
    component_id: String,
    version: Option<i64>,
}
async fn place(State(app): S, Me(user): Me, Path(id): Id, Body(b): Body<Place>) -> Done {
    reply(json!({"id": side::place(&app, &user, &id, &b.component_id, b.version).await?}))
}
#[derive(Deserialize)]
struct EditPlace {
    removed: Option<bool>,
    version: Option<i64>,
    converted: Option<Vec<Converted>>,
    #[serde(default)]
    confirm_permissions: bool,
}
async fn edit(State(app): S, Me(user): Me, Path(id): Id, Big(b): Big<EditPlace>) -> Done {
    if let Some(removed) = b.removed {
        side::set_removed(&app, &user, &id, removed).await?;
    }
    if let Some(version) = b.version {
        side::set_version(&app, &user, &id, version, b.converted, b.confirm_permissions).await?;
    }
    done()
}

#[derive(Deserialize)]
struct Since {
    #[serde(default)]
    since: i64,
}
async fn items(State(app): S, Me(user): Me, Path(id): Id, Query(q): Query<Since>) -> Done {
    let got = side::items(&app, &user.id, &id, q.since).await?;
    let mut answer = json!({"items": got.items, "rev": got.rev, "hash": got.placed.hash});
    if q.since == 0 {
        answer["manifest"] = json!(got.placed.manifest.0);
    }
    reply(answer)
}
#[derive(Deserialize)]
struct Edits {
    edits: Vec<Edit>,
}
async fn write(State(app): S, Me(user): Me, Path(id): Id, Body(b): Body<Edits>) -> Done {
    reply(json!({"change": side::write(&app, Who::user(&user), &id, b.edits).await?.change_id}))
}
#[derive(Deserialize)]
struct Before {
    before: Option<i64>,
}
async fn history(State(app): S, Me(user): Me, Path(id): Id, Query(q): Query<Before>) -> Done {
    reply(json!({"items": side::history(&app, &user, &id, q.before.unwrap_or(i64::MAX)).await?}))
}
#[derive(Deserialize)]
struct Undo {
    changes: Vec<String>,
}
async fn undo(State(app): S, Me(user): Me, Body(b): Body<Undo>) -> Done {
    reply(json!({"left": side::undo(&app, Who::user(&user), &b.changes).await?}))
}
