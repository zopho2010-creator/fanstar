use axum::{
    Router,
    extract::{Path, State},
    routing::{get, post},
};
use serde::Deserialize;
use serde_json::json;

use super::{
    super::web::{Body, Done, Me, done, reply},
    Id, S,
};
use crate::{
    collab::people,
    identity,
    platform::{App, not_found},
    social,
};

pub(super) fn routes() -> Router<App> {
    Router::new()
        .route("/friend-requests", post(request_friend))
        .route("/friend-requests/{id}/accept", post(accept_friend))
        .route("/friend-requests/{id}/ignore", post(ignore_friend))
        .route("/contacts/user/{id}", get(card).patch(edit_contact).delete(unfriend))
}

#[derive(Deserialize)]
struct FriendRequest {
    username: Option<String>,
    user_id: Option<String>,
    #[serde(default)]
    note: String,
}
async fn request_friend(State(app): S, Me(user): Me, Body(b): Body<FriendRequest>) -> Done {
    let name = b.username.as_deref().map(str::trim).filter(|n| !n.is_empty());
    reply(json!({"friends": people::request(&app, &user, name, b.user_id.as_deref(), &b.note).await?}))
}
async fn accept_friend(State(app): S, Me(user): Me, Path(id): Id) -> Done {
    people::accept(&app, &user, &id).await?;
    done()
}
async fn ignore_friend(State(app): S, Me(user): Me, Path(id): Id) -> Done {
    social::ignore(&app, &user.id, &id).await?;
    done()
}
#[derive(Deserialize)]
struct ContactChange {
    remark: Option<String>,
    blocked: Option<bool>,
}
async fn edit_contact(State(app): S, Me(user): Me, Path(id): Id, Body(b): Body<ContactChange>) -> Done {
    if let Some(blocked) = b.blocked {
        if id == user.id || !identity::exists(&app, &id).await? {
            return Err(not_found());
        }
        people::block(&app, &user, &id, blocked).await?;
    }
    if let Some(remark) = b.remark {
        social::set_remark(&app, &user.id, &id, &remark).await?;
    }
    done()
}
async fn card(State(app): S, Me(user): Me, Path(id): Id) -> Done {
    reply(people::card(&app, &user, &id).await?)
}
async fn unfriend(State(app): S, Me(user): Me, Path(id): Id) -> Done {
    people::unfriend(&app, &user, &id).await?;
    done()
}
