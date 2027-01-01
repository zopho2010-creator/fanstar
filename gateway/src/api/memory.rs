//! Memories.
use axum::{
    Router,
    extract::{Path, Query, State},
    routing::{get, post},
};
use serde::Deserialize;
use serde_json::json;

use super::web::{Body, Done, Me, done, reply, within};
use crate::{
    collab::{
        memory::{self, Change, Note},
        remembered,
    },
    memory::Filter,
    platform::App,
};

type S = State<App>;
type Id = Path<String>;

pub fn routes() -> Router<App> {
    Router::new()
        .route("/memories", get(list).post(add))
        .route("/memories/overview", get(overview))
        .route("/memories/{id}", get(one).patch(edit).delete(delete))
        .route("/memories/{id}/confirm", post(confirm))
        .route("/chats/{id}/about", get(about))
        .route("/runs/{id}/memories", get(of_run))
        .route("/machines/{id}/harnesses/{harness}/memories", get(remembered).post(bring))
        .route("/memory-imports/{id}", get(import_of).delete(undo))
        .route("/memory-imports/{id}/back", post(back))
}

async fn overview(State(app): S, Me(user): Me) -> Done {
    reply(memory::overview(&app, &user).await?)
}
#[derive(Deserialize)]
struct Which {
    scope: Option<String>,
    place: Option<String>,
    #[serde(default)]
    find: String,
    #[serde(default)]
    skip: i64,
}
async fn list(State(app): S, Me(user): Me, Query(q): Query<Which>) -> Done {
    let filter = Filter {
        scope: q.scope.as_deref(),
        place_id: q.place.as_deref(),
        find: within(&q.find, 200)?,
        skip: q.skip.max(0),
        pending: false,
    };
    let (items, more) = memory::list(&app, &user, &filter).await?;
    reply(json!({"items": items, "more": more}))
}
#[derive(Deserialize)]
struct Add {
    scope: String,
    /// The Bot, `group/Bot` or the group; nothing for what all of one's Bots shall know.
    #[serde(default)]
    place: String,
    text: String,
    #[serde(default)]
    always: bool,
    message_id: Option<String>,
}
async fn add(State(app): S, Me(user): Me, Body(b): Body<Add>) -> Done {
    let note =
        Note { scope: &b.scope, place_id: &b.place, text: &b.text, always: b.always, message_id: b.message_id.as_deref(), replaces: None };
    let saved = memory::add(&app, &user, &note).await?;
    reply(json!({"id": saved.id, "known": saved.known, "masked": saved.masked}))
}
async fn one(State(app): S, Me(user): Me, Path(id): Id) -> Done {
    reply(memory::get(&app, &user, &id).await?)
}
#[derive(Deserialize)]
struct Edit {
    text: Option<String>,
    always: Option<bool>,
}
async fn edit(State(app): S, Me(user): Me, Path(id): Id, Body(b): Body<Edit>) -> Done {
    let change = Change { text: b.text.as_deref(), always: b.always };
    reply(json!({"masked": memory::edit(&app, &user, &id, &change).await?}))
}
async fn delete(State(app): S, Me(user): Me, Path(id): Id) -> Done {
    memory::delete(&app, &user, &id).await?;
    done()
}
async fn confirm(State(app): S, Me(user): Me, Path(id): Id) -> Done {
    memory::confirm(&app, &user, &id).await?;
    done()
}
async fn about(State(app): S, Me(user): Me, Path(id): Id) -> Done {
    reply(memory::about(&app, &user, &id).await?)
}
async fn of_run(State(app): S, Me(user): Me, Path(id): Id) -> Done {
    reply(memory::of_run(&app, &user, &id).await?)
}

/// What a program on a computer of one's own remembered before.
async fn remembered(State(app): S, Me(user): Me, Path((id, harness)): Path<(String, String)>) -> Done {
    reply(remembered::list(&app, &user, &id, &harness).await?)
}
#[derive(Deserialize)]
struct Bring {
    bot_id: String,
    projects: Vec<String>,
}
async fn bring(State(app): S, Me(user): Me, Path((id, harness)): Path<(String, String)>, Body(b): Body<Bring>) -> Done {
    reply(json!({"id": remembered::begin(&app, &user, &id, &harness, &b.bot_id, &b.projects).await?}))
}
async fn import_of(State(app): S, Me(user): Me, Path(id): Id) -> Done {
    reply(remembered::get(&app, &user, &id).await?)
}
#[derive(Deserialize)]
struct Back {
    n: usize,
}
async fn back(State(app): S, Me(user): Me, Path(id): Id, Body(b): Body<Back>) -> Done {
    remembered::bring_back(&app, &user, &id, b.n).await?;
    done()
}
async fn undo(State(app): S, Me(user): Me, Path(id): Id) -> Done {
    remembered::undo(&app, &user, &id).await?;
    done()
}
