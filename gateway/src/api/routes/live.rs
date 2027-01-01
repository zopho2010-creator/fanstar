use std::collections::BTreeMap;

use axum::{
    Router,
    extract::State,
    response::Response,
    routing::{get, post},
};
use serde::Deserialize;
use serde_json::{Value, json};

use super::{
    super::{
        stream,
        web::{Body, Done, Me, done, reply, within},
    },
    S,
};
use crate::{
    collab::work,
    platform::{App, push},
};

pub(super) fn routes() -> Router<App> {
    Router::new()
        .route("/push", get(push_key).post(subscribe).delete(unsubscribe))
        .route("/presence", post(presence))
        .route("/stream", post(updates))
}

async fn push_key(State(app): S, Me(_): Me) -> Done {
    reply(json!({"key": push::public_key(&app.db).await?, "kinds": app.config.vendors.state()}))
}
#[derive(Deserialize)]
struct Subscribe {
    /// What the phone or browser is known as to the service of `kind`.
    endpoint: String,
    #[serde(default)]
    kind: Option<String>,
    #[serde(default)]
    keys: Value,
}
async fn subscribe(State(app): S, Me(user): Me, Body(b): Body<Subscribe>) -> Done {
    push::subscribe(&app, &user.id, &user.login_id, b.kind.as_deref().unwrap_or("web"), within(&b.endpoint, 1000)?, &b.keys).await?;
    done()
}
async fn unsubscribe(State(app): S, Me(user): Me, Body(b): Body<Subscribe>) -> Done {
    push::unsubscribe(&app, &user.id, &b.endpoint).await?;
    done()
}
#[derive(Deserialize)]
struct Presence {
    page: String,
    visible: bool,
}
async fn presence(State(app): S, Me(user): Me, Body(b): Body<Presence>) -> Done {
    if push::seen(&app, &user.id, within(&b.page, 64)?, b.visible).await? {
        work::touch_waiting_decider(&app, &user.id).await?;
    }
    done()
}

#[derive(Deserialize)]
struct Have {
    #[serde(default)]
    user: i64,
    #[serde(default)]
    chats: BTreeMap<String, i64>,
}
async fn updates(State(app): S, Me(user): Me, Body(b): Body<Have>) -> Response {
    let reader = stream::Reader { user_id: user.id, login_id: user.login_id, user_rev: b.user, chat_revs: b.chats };
    stream::respond(app, reader)
}
