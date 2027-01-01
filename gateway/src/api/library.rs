//! Skills, MCP servers and packs. A secret goes in and never comes out again, except to a computer of its owner.
use axum::{
    Router,
    extract::{Path, Query, State},
    http::HeaderMap,
    routing::{get, patch, post, put},
};
use serde::Deserialize;
use serde_json::json;

use super::{
    link,
    routes::few,
    web::{Big, Body, Done, Me, done, reply},
};
use crate::{
    collab::library as desk,
    library::{self, Change, New, Plan},
    platform::{App, Fail, Tx},
};

type S = State<App>;
type Id = Path<String>;

pub fn routes() -> Router<App> {
    Router::new()
        .route("/abilities", post(add))
        .route("/abilities/{id}", get(detail).patch(edit).delete(remove))
        .route("/abilities/{id}/accept", post(accept))
        .route("/abilities/{id}/secrets/{name}", put(set_secret))
        .route("/packs", post(add_pack))
        .route("/packs/{id}", patch(edit_pack).delete(remove_pack))
        .route("/machines/{id}/abilities", get(missing).post(import))
        .route("/bots/{id}/abilities", post(give))
        .route("/bots/{id}/inventory", get(inventory))
        .route("/runs/{id}/skills/{name}", get(used).post(keep_used))
        .route("/runs/{id}/inventory", get(inventory_of_run))
        .route("/machine/skills/{hash}", get(skill))
}

#[derive(Deserialize)]
struct NewAbility {
    #[serde(default)]
    name: String,
    #[serde(default)]
    about: String,
    #[serde(default)]
    license: String,
    #[serde(default)]
    looks: bool,
    body: library::Body,
}
async fn add(State(app): S, Me(user): Me, Big(b): Big<NewAbility>) -> Done {
    let mut tx = Tx::begin(&app.db).await?;
    let new = New {
        name: &b.name,
        about: &b.about,
        license: &b.license,
        source: "",
        only_for: None,
        looks: b.looks,
        body: b.body,
        proposed: None,
    };
    let id = library::add(&mut tx, &user.id, new).await?;
    tx.commit().await?;
    reply(json!({"id": id}))
}
#[derive(Deserialize)]
struct At {
    version: Option<i32>,
}
async fn detail(State(app): S, Me(user): Me, Path(id): Id, Query(q): Query<At>) -> Done {
    reply(library::detail(&app, &user.id, &id, q.version).await?)
}
#[derive(Deserialize)]
struct EditAbility {
    about: Option<String>,
    license: Option<String>,
    looks: Option<bool>,
    body: Option<library::Body>,
    version: Option<i32>,
}
async fn edit(State(app): S, Me(user): Me, Path(id): Id, Big(b): Big<EditAbility>) -> Done {
    let EditAbility { about, license, looks, body, version } = b;
    let mut tx = Tx::begin(&app.db).await?;
    library::edit(&mut tx, &user.id, &id, Change { about, license, looks, body, version }).await?;
    tx.commit().await?;
    done()
}
async fn remove(State(app): S, Me(user): Me, Path(id): Id) -> Done {
    let mut tx = Tx::begin(&app.db).await?;
    library::remove(&mut tx, &user.id, &id).await?;
    tx.commit().await?;
    done()
}
async fn accept(State(app): S, Me(user): Me, Path(id): Id) -> Done {
    let mut tx = Tx::begin(&app.db).await?;
    let id = library::accept(&mut tx, &user.id, &id).await?;
    tx.commit().await?;
    reply(json!({"id": id}))
}
#[derive(Deserialize)]
struct Secret {
    value: Option<String>,
}
async fn set_secret(State(app): S, Me(user): Me, Path((id, name)): Path<(String, String)>, Body(b): Body<Secret>) -> Done {
    if b.value.as_ref().is_some_and(|v| v.is_empty() || v.len() > 20_000) {
        return Err(Fail::new(422, "invalid", "密钥为空或过长"));
    }
    let mut tx = Tx::begin(&app.db).await?;
    library::set_secret(&app, &mut tx, &user.id, &id, &name, b.value.as_deref()).await?;
    tx.commit().await?;
    done()
}

async fn add_pack(State(app): S, Me(user): Me, Body(b): Body<Plan>) -> Done {
    reply(json!({"id": desk::save_pack(&app, &user, None, b).await?}))
}
async fn edit_pack(State(app): S, Me(user): Me, Path(id): Id, Body(b): Body<Plan>) -> Done {
    desk::save_pack(&app, &user, Some(&id), b).await?;
    done()
}
async fn remove_pack(State(app): S, Me(user): Me, Path(id): Id) -> Done {
    desk::remove_pack(&app, &user, &id).await?;
    done()
}

#[derive(Deserialize)]
struct Chosen {
    ids: Vec<String>,
    #[serde(default)]
    unlicensed: bool,
    #[serde(flatten)]
    into: desk::Into,
}
async fn import(State(app): S, Me(user): Me, Path(id): Id, Body(b): Body<Chosen>) -> Done {
    few(&b.ids, 50)?;
    reply(desk::import(&app, &user, &id, &b.ids, b.unlicensed, &b.into).await?)
}
#[derive(Deserialize)]
struct Items {
    ids: Vec<String>,
}
/// What is in the library already, for the pack of this Bot.
async fn give(State(app): S, Me(user): Me, Path(id): Id, Body(b): Body<Items>) -> Done {
    few(&b.ids, 50)?;
    let into = desk::Into { bot_id: Some(id), pack_id: None };
    reply(json!({"pack_id": desk::give(&app, &user, &into, &b.ids).await?}))
}
async fn used(State(app): S, Me(user): Me, Path((id, name)): Path<(String, String)>) -> Done {
    reply(desk::look_at_used(&app, &user, &id, &name).await?)
}
#[derive(Deserialize)]
struct Keep {
    /// The content the owner saw.
    id: String,
    #[serde(default)]
    unlicensed: bool,
    #[serde(flatten)]
    into: desk::Into,
}
async fn keep_used(State(app): S, Me(user): Me, Path((id, name)): Path<(String, String)>, Body(b): Body<Keep>) -> Done {
    reply(desk::keep_used(&app, &user, &id, &name, &b.id, b.unlicensed, &b.into).await?)
}
async fn missing(State(app): S, Me(user): Me, Path(id): Id) -> Done {
    reply(desk::missing_on(&app, &user, &id).await?)
}
async fn inventory(State(app): S, Me(user): Me, Path(id): Id) -> Done {
    reply(desk::inventory(&app, &user, &id).await?)
}
async fn inventory_of_run(State(app): S, Me(user): Me, Path(id): Id) -> Done {
    reply(desk::inventory_of_run(&app, &user, &id).await?)
}

/// A computer fetches a skill for a conversation it opens.
async fn skill(State(app): S, headers: HeaderMap, Path(hash): Id) -> Done {
    let machine = link::known(&app, &headers).await?;
    reply(library::skill(&app, &machine.owner_id, &hash).await?)
}
