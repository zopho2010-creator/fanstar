//! How the gateway and the client reach the running one: on this computer only, and only with the key in `control.json`.
use std::{sync::Arc, time::Duration};

use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, Request, State},
    http::StatusCode,
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use serde_json::{Value, json};

use crate::{
    keep::{Keeper, Order},
    place::{Place, Res, text},
};

type S = State<Arc<Keeper>>;

pub async fn serve(keeper: Arc<Keeper>) -> Res<String> {
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await.map_err(text)?;
    let at = format!("http://{}", listener.local_addr().map_err(text)?);
    keeper.place.write("control.json", &json!({"at": at, "key": keeper.key}))?;
    let routes = Router::new()
        .route("/state", get(state))
        .route("/do", post(change))
        .route("/stop", post(end))
        .layer(DefaultBodyLimit::max(64 << 10))
        .layer(middleware::from_fn_with_state(keeper.clone(), known))
        .with_state(keeper);
    tokio::spawn(async move { axum::serve(listener, routes).await });
    Ok(at)
}
/// A page in a browser can send no such header here without asking first, and nobody answers that.
async fn known(State(keeper): S, request: Request, next: Next) -> Response {
    if request.headers().get("x-key").is_some_and(|key| key == keeper.key.as_str()) {
        next.run(request).await
    } else {
        StatusCode::FORBIDDEN.into_response()
    }
}
async fn state(State(keeper): S) -> Json<Value> {
    Json(keeper.told().await)
}
async fn change(State(keeper): S, Json(order): Json<Value>) -> Response {
    let done = match serde_json::from_value::<Order>(order) {
        Ok(order) => keeper.change(order).await,
        Err(_) => Err("版本不一致，请刷新页面".into()),
    };
    match done {
        Ok(()) => Json(json!({})).into_response(),
        Err(message) => (StatusCode::BAD_REQUEST, Json(json!({"message": message}))).into_response(),
    }
}
async fn end(State(keeper): S) -> Json<Value> {
    keeper.end();
    Json(json!({}))
}

/// Ends the running one and waits until everything is written.
pub async fn stop(place: &Place) {
    if !place.is_running() {
        return;
    }
    let said = place.read("control.json");
    let (Some(at), Some(key)) = (said["at"].as_str(), said["key"].as_str()) else { return };
    let Ok(http) = reqwest::Client::builder().no_proxy().timeout(Duration::from_secs(5)).build() else { return };
    let _ = http.post(format!("{at}/stop")).header("x-key", key).send().await;
    for _ in 0..300 {
        if !place.is_running() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
}
