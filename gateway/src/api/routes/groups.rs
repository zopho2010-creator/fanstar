use axum::{
    Router,
    extract::{Path, State},
    routing::{delete, patch, post},
};
use serde::Deserialize;
use serde_json::json;

use super::{
    super::web::{Body, Done, Me, done, reply, within},
    Id, S, few, given,
};
use crate::{
    collab::groups::{self, GroupChange, Guests},
    platform::App,
};

pub(super) fn routes() -> Router<App> {
    Router::new()
        .route("/groups", post(create_group))
        .route("/groups/{id}", patch(edit_group).delete(dissolve_group))
        .route("/groups/{id}/members", post(add_to_group))
        .route("/groups/{id}/members/user/{other}", delete(remove_user))
        .route("/groups/{id}/members/bot/{other}", patch(edit_part).delete(remove_bot))
        .route("/rounds/{id}/continue", post(continue_round))
        .route("/rounds/{id}/end", post(end_round))
}

#[derive(Deserialize)]
struct NewGroup {
    title: String,
    #[serde(default)]
    users: Vec<String>,
    #[serde(default)]
    bots: Vec<String>,
}
async fn create_group(State(app): S, Me(user): Me, Body(b): Body<NewGroup>) -> Done {
    few(&b.users, 50)?;
    few(&b.bots, 50)?;
    reply(json!({"id": groups::create(&app, &user, &b.title, &Guests { users: b.users, bots: b.bots }).await?}))
}
#[derive(Deserialize)]
struct EditGroup {
    title: Option<String>,
    #[serde(default, deserialize_with = "given")]
    coordinator_id: Option<Option<String>>,
    relay_limit: Option<i64>,
    worktrees: Option<bool>,
    panel_locked: Option<bool>,
    /// Where Bots on different computers exchange their branches.
    #[serde(default, deserialize_with = "given")]
    repo: Option<Option<String>>,
    goal: Option<String>,
}
async fn edit_group(State(app): S, Me(user): Me, Path(id): Id, Body(b): Body<EditGroup>) -> Done {
    let EditGroup { title, coordinator_id, relay_limit, worktrees, panel_locked, repo, goal } = b;
    let goal = goal.map(|g| within(&g, 1000).map(str::to_owned)).transpose()?;
    groups::edit(&app, &user, &id, GroupChange { title, coordinator_id, relay_limit, worktrees, panel_locked, repo, goal }).await?;
    done()
}
async fn dissolve_group(State(app): S, Me(user): Me, Path(id): Id) -> Done {
    groups::dissolve(&app, &user, &id).await?;
    done()
}
#[derive(Deserialize)]
struct NewMembers {
    #[serde(default)]
    users: Vec<String>,
    #[serde(default)]
    bots: Vec<String>,
}
async fn add_to_group(State(app): S, Me(user): Me, Path(id): Id, Body(b): Body<NewMembers>) -> Done {
    few(&b.users, 50)?;
    few(&b.bots, 50)?;
    groups::add(&app, &user, &id, &Guests { users: b.users, bots: b.bots }).await?;
    done()
}
async fn remove_user(State(app): S, Me(user): Me, Path((id, other)): Path<(String, String)>) -> Done {
    groups::remove_user(&app, &user, &id, &other).await?;
    done()
}
async fn remove_bot(State(app): S, Me(user): Me, Path((id, other)): Path<(String, String)>) -> Done {
    groups::remove_bot(&app, &user, &id, &other).await?;
    done()
}
#[derive(Deserialize)]
struct EditPart {
    #[serde(default, deserialize_with = "given")]
    nickname: Option<Option<String>>,
    #[serde(default, deserialize_with = "given")]
    duty: Option<Option<String>>,
    #[serde(default, deserialize_with = "given")]
    context_limit: Option<Option<i64>>,
    #[serde(default, deserialize_with = "given")]
    compact_at: Option<Option<i16>>,
}
async fn edit_part(State(app): S, Me(user): Me, Path((id, bot)): Path<(String, String)>, Body(b): Body<EditPart>) -> Done {
    groups::edit_part(
        &app,
        &user,
        &id,
        &bot,
        groups::PartChange { nickname: b.nickname, duty: b.duty, context_limit: b.context_limit, compact_at: b.compact_at },
    )
    .await?;
    done()
}
async fn continue_round(State(app): S, Me(user): Me, Path(id): Id) -> Done {
    groups::resume_round(&app, &user, &id, true).await?;
    done()
}
async fn end_round(State(app): S, Me(user): Me, Path(id): Id) -> Done {
    groups::resume_round(&app, &user, &id, false).await?;
    done()
}
