use axum::{
    Router,
    extract::{Path, Query, State},
    response::Response,
    routing::{delete, get, post},
};
use fan_protocol::Answer;
use serde::Deserialize;
use serde_json::json;

use super::{
    super::web::{Body, Done, Me, done, reply, within},
    Id, S, few, relay_held,
};
use crate::{
    chat,
    collab::{
        news, record,
        talk::{self, NewMessage},
        work,
    },
    identity::User,
    platform::{App, Res, Tx, not_found},
    runs,
};

pub(super) fn routes() -> Router<App> {
    Router::new()
        .route("/chats/{id}/messages", get(older).post(send))
        .route("/messages/forward", post(forward))
        .route("/messages/{id}", delete(recall))
        .route("/messages/{id}/now", post(say_now))
        .route("/runs/{id}/stop", post(stop))
        .route("/runs/{id}/again", post(again))
        .route("/runs/{id}/record", get(run_record))
        .route("/runs/{id}/steps/{pos}", get(step))
        .route("/runs/{id}/steps/{pos}/pictures/{n}", get(picture))
        .route("/runs/{id}/answers/{pos}", post(answer))
}

#[derive(Deserialize)]
struct Older {
    before: i64,
    until: Option<i64>,
}
async fn older(State(app): S, Me(user): Me, Path(id): Id, Query(q): Query<Older>) -> Done {
    reply(news::older(&app, &id, &user.id, q.before, q.until).await?)
}
#[derive(Deserialize)]
struct SendMessage {
    client_id: String,
    #[serde(default)]
    text: String,
    #[serde(default)]
    files: Vec<String>,
    #[serde(default)]
    mentions: Vec<String>,
    reply_to: Option<String>,
    #[serde(default)]
    now: bool,
}
async fn send(State(app): S, Me(user): Me, Path(id): Id, Body(b): Body<SendMessage>) -> Done {
    few(&b.mentions, 40)?;
    let client_id = within(&b.client_id, 100)?;
    let new = NewMessage { text: &b.text, files: &b.files, mentions: &b.mentions, reply_to: b.reply_to.as_deref(), client_id, now: b.now };
    let posted = talk::send(&app, &user, &id, &new).await?;
    reply(json!({"id": posted.id, "seq": posted.seq}))
}
#[derive(Deserialize)]
struct Forward {
    client_id: String,
    messages: Vec<String>,
    chats: Vec<String>,
    #[serde(default)]
    note: String,
    /// One of those that were passed on together, by its place in this message.
    item: Option<usize>,
}
async fn forward(State(app): S, Me(user): Me, Body(b): Body<Forward>) -> Done {
    few(&b.messages, 50)?;
    few(&b.chats, 20)?;
    let what = talk::Passed { messages: &b.messages, item: b.item };
    talk::forward(&app, &user, &what, &b.chats, within(&b.note, chat::MAX_TEXT)?, within(&b.client_id, 100)?).await?;
    done()
}
#[derive(Deserialize)]
struct Recall {
    #[serde(default)]
    waiting: bool,
}
async fn recall(State(app): S, Me(user): Me, Path(id): Id, Query(q): Query<Recall>) -> Done {
    reply(json!({"started": talk::recall(&app, &user, &id, q.waiting).await?}))
}
async fn say_now(State(app): S, Me(user): Me, Path(id): Id) -> Done {
    work::say_now(&app, &user, &id).await?;
    done()
}

// ---- runs

async fn stop(State(app): S, Me(user): Me, Path(id): Id) -> Done {
    work::stop(&app, &user, &id).await?;
    done()
}
async fn again(State(app): S, Me(user): Me, Path(id): Id) -> Done {
    work::again(&app, &user, &id).await?;
    done()
}
async fn run_record(State(app): S, Me(user): Me, Path(id): Id) -> Done {
    reply(record::of_run(&app, &user, &id).await?)
}
async fn check_run_visible(app: &App, user: &User, run_id: &str) -> Res<()> {
    let run = runs::get(app, run_id).await?.ok_or_else(not_found)?;
    chat::pref(app, &user.id, &run.chat_id).await?.ok_or_else(not_found)?;
    let mut tx = Tx::begin(&app.db).await?;
    if let Some(first) = runs::replies(&mut tx, run_id).await?.into_iter().next() {
        chat::readable(app, &user.id, &first.message_id).await?;
    }
    Ok(())
}
async fn step(State(app): S, Me(user): Me, Path((id, pos)): Path<(String, i64)>) -> Done {
    check_run_visible(&app, &user, &id).await?;
    reply(runs::part(&app, &id, pos).await?)
}
async fn picture(State(app): S, Me(user): Me, Path((id, pos, n)): Path<(String, i64, i32)>) -> Res<Response> {
    check_run_visible(&app, &user, &id).await?;
    let (machine, picture) = runs::picture(&app, &id, pos, n).await?.ok_or_else(not_found)?;
    let (Some(machine), Some(picture)) = (machine, picture) else { return Err(not_found()) };
    let word = |name: &str| picture[name].as_str().unwrap_or_default();
    relay_held(&app, &machine, word("held"), "图片", word("mime"), false).await
}
async fn answer(State(app): S, Me(user): Me, Path((id, pos)): Path<(String, i64)>, Body(b): Body<Answer>) -> Done {
    work::answer(&app, &user, &id, pos, &b).await?;
    done()
}
