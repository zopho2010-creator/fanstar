//! Around messages: finding them again, reactions, stickers, and the order of pinned chats.
use axum::{
    Router,
    extract::{Path, State},
    response::Response,
    routing::{get, post, put},
};
use serde::Deserialize;
use serde_json::json;

use super::{
    routes::{few, send_file},
    web::{Body, Done, Me, done, reply, within},
};
use crate::{
    chat::{
        self,
        search::{self, Kind, Search},
    },
    collab::{find::names, talk},
    platform::{App, Res},
};

type S = State<App>;
type Id = Path<String>;

pub fn routes() -> Router<App> {
    Router::new()
        .route("/search", post(find))
        .route("/chats/pinned", put(pin))
        .route("/messages/{id}/reactions", post(react))
        .route("/stickers", get(stickers).post(add_sticker))
        .route("/stickers/{id}", get(sticker).delete(drop_sticker))
        .route("/stickers/{id}/use", post(use_sticker))
}

/// Not part of the address, so that what somebody looks for ends up in no log.
#[derive(Deserialize)]
struct Find {
    text: String,
    #[serde(default)]
    kind: Kind,
    chat_id: Option<String>,
    #[serde(default)]
    topics: bool,
    before: Option<String>,
}
async fn find(State(app): S, Me(user): Me, Body(b): Body<Find>) -> Done {
    let text = within(&b.text, 200)?;
    if b.kind == Kind::Names {
        return reply(names(&app, &user.id, text).await?);
    }
    let search = Search {
        user_id: &user.id,
        text,
        chat_id: b.chat_id.as_deref(),
        topics: b.topics,
        files: b.kind == Kind::Files,
        before: b.before.as_deref(),
    };
    reply(search::search(&app, &search).await?)
}

#[derive(Deserialize)]
struct Chats {
    ids: Vec<String>,
}
async fn pin(State(app): S, Me(user): Me, Body(b): Body<Chats>) -> Done {
    few(&b.ids, 500)?;
    chat::pin(&app, &user.id, &b.ids).await?;
    done()
}

#[derive(Deserialize)]
struct Reaction {
    emoji: String,
    on: bool,
}
async fn react(State(app): S, Me(user): Me, Path(id): Id, Body(b): Body<Reaction>) -> Done {
    talk::react(&app, &user, &id, &b.emoji, b.on).await?;
    done()
}

async fn stickers(State(app): S, Me(user): Me) -> Done {
    reply(json!({"items": chat::stickers(&app, &user.id).await?}))
}
#[derive(Deserialize)]
struct Keep {
    file_id: String,
}
async fn add_sticker(State(app): S, Me(user): Me, Body(b): Body<Keep>) -> Done {
    chat::add_sticker(&app, &user.id, &b.file_id).await?;
    done()
}
async fn sticker(State(app): S, Me(user): Me, Path(id): Id) -> Res<Response> {
    let (blob, mime) = chat::sticker(&app, &user.id, &id).await?;
    send_file(&app, &blob, &mime, "private, max-age=86400", Some("表情")).await
}
async fn drop_sticker(State(app): S, Me(user): Me, Path(id): Id) -> Done {
    chat::drop_sticker(&app, &user.id, &id).await?;
    done()
}
#[derive(Deserialize)]
struct Into {
    chat_id: String,
}
async fn use_sticker(State(app): S, Me(user): Me, Path(id): Id, Body(b): Body<Into>) -> Done {
    reply(chat::use_sticker(&app, &user.id, &id, &b.chat_id).await?)
}
