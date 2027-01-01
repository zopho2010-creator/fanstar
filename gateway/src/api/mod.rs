//! HTTP, the stream of a page and the connection of a computer. No decisions are made here.
mod account;
mod admin;
mod install;
mod library;
mod link;
mod market;
mod memory;
mod models;
mod routes;
mod server;
mod side;
mod stream;
mod talk;
mod tools;
mod web;

use std::path::{Component, Path};

use axum::{
    Router,
    extract::State,
    http::{StatusCode, Uri, header},
    middleware,
    response::{IntoResponse, Response},
    routing::get,
};
use tower_http::{catch_panic::CatchPanicLayer, compression::CompressionLayer};

use crate::platform::App;

pub fn router(app: App) -> Router {
    Router::new()
        .nest(
            "/api",
            routes::routes()
                .merge(side::routes())
                .merge(memory::routes())
                .merge(library::routes())
                .merge(models::routes())
                .merge(talk::routes())
                .merge(server::routes())
                .merge(account::routes())
                .merge(admin::routes())
                .merge(market::routes())
                .fallback(web::unknown),
        )
        .route("/component/{hash}", get(side::page))
        .merge(install::routes())
        .fallback(page)
        .layer(CatchPanicLayer::custom(web::broken))
        .layer(middleware::from_fn_with_state(app.clone(), web::guard))
        .layer(web::from_apps(&app.config))
        .layer(CompressionLayer::new())
        .with_state(app)
}

fn mime(path: &str) -> &'static str {
    match path.rsplit('.').next().unwrap_or_default() {
        "html" => "text/html; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" | "map" => "application/json",
        "webmanifest" => "application/manifest+json",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "ico" => "image/x-icon",
        "webp" => "image/webp",
        "woff2" => "font/woff2",
        "txt" => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}

/// The web page: a file of the build, or the page itself for every address it handles.
async fn page(State(app): State<App>, uri: Uri) -> Response {
    let path = uri.path().trim_start_matches('/');
    let plain =
        !path.is_empty() && Path::new(path).components().all(|c| matches!(c, Component::Normal(_))) && !path.contains([':', '\\', '%']);
    let assets = path.starts_with("assets/"); // their names contain a hash
    if plain && let Ok(bytes) = tokio::fs::read(app.config.web_dist.join(path)).await {
        let cache = if assets { "public, max-age=31536000, immutable" } else { "no-cache" };
        return ([(header::CONTENT_TYPE, mime(path)), (header::CACHE_CONTROL, cache)], bytes).into_response();
    }
    if assets {
        return StatusCode::NOT_FOUND.into_response(); // a page of an older build: it loads itself again
    }
    match tokio::fs::read(app.config.web_dist.join("index.html")).await {
        Ok(bytes) => ([(header::CONTENT_TYPE, mime("html")), (header::CACHE_CONTROL, "no-cache")], bytes).into_response(),
        Err(_) => (StatusCode::SERVICE_UNAVAILABLE, "网页还没有构建：在 web/ 里运行 npm run build").into_response(),
    }
}
