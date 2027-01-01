//! What an administrator sees and sets for the whole installation.
use axum::{
    Router,
    extract::{Query, State},
    routing::{get, put},
};
use serde::Deserialize;
use serde_json::json;

use super::web::{Body, Done, Me, done, reply};
use crate::{
    collab::{health, speech},
    identity,
    platform::App,
};

pub fn routes() -> Router<App> {
    Router::new()
        .route("/server", get(report))
        .route("/settings/lines", put(set_lines))
        .route("/settings/motion", put(set_motion))
        .route("/settings/speech", put(set_speech))
}

#[derive(Deserialize)]
struct Since {
    #[serde(default)]
    days: i64,
}
async fn report(State(app): State<App>, Me(user): Me, Query(q): Query<Since>) -> Done {
    reply(health::report(&app, &user, q.days.clamp(1, 30)).await?)
}
/// `null` turns it off. Left out, as by a page from before, it is refused.
#[derive(Deserialize)]
struct Speech {
    #[serde(deserialize_with = "Option::deserialize")]
    service: Option<speech::Draft>,
}
async fn set_speech(State(app): State<App>, Me(user): Me, Body(b): Body<Speech>) -> Done {
    reply(json!({"unsure": speech::choose(&app, &user, b.service).await?}))
}
#[derive(Deserialize)]
struct Lines {
    lines: Vec<String>,
}
async fn set_lines(State(app): State<App>, Me(user): Me, Body(b): Body<Lines>) -> Done {
    identity::set_lines(&app, &user, &b.lines).await?;
    done()
}
#[derive(Deserialize)]
struct Motion {
    motion: String,
}
async fn set_motion(State(app): State<App>, Me(user): Me, Body(b): Body<Motion>) -> Done {
    identity::set_motion(&app, &user, &b.motion).await?;
    done()
}
