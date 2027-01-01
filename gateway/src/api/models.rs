//! Model APIs: adding, testing and what was used. The key goes in and never comes out.
use axum::{
    Router,
    extract::{Path, Query, State},
    routing::{get, patch, post},
};
use serde::Deserialize;
use serde_json::json;

use super::{
    routes::few,
    web::{Body, Done, Me, done, reply, within},
};
use crate::{
    collab::apis,
    models::Draft,
    platform::{App, Fail, Res},
};

type S = State<App>;
type Id = Path<String>;

pub fn routes() -> Router<App> {
    Router::new()
        .route("/apis", post(add))
        .route("/apis/test", post(test))
        .route("/apis/{id}", patch(edit).delete(remove).get(about))
        .route("/apis/{id}/refresh", post(refresh))
        .route("/apis/{id}/balance", post(balance))
        .route("/usage", get(usage))
}

fn shape(draft: &Draft) -> Res<()> {
    within(&draft.name, 200)?;
    within(&draft.base_url, 500)?;
    within(draft.client_id.as_deref().unwrap_or_default(), 100)?;
    few(&draft.typed, 100)?;
    few(draft.chosen.as_deref().unwrap_or_default(), 2000)
}

async fn add(State(app): S, Me(user): Me, Body(draft): Body<Draft>) -> Done {
    shape(&draft)?;
    reply(json!({"id": apis::add(&app, &user, &draft).await?}))
}
#[derive(Deserialize)]
struct Test {
    /// The one that is being changed: its key is used when none is given.
    id: Option<String>,
    draft: Draft,
}
async fn test(State(app): S, Me(user): Me, Body(b): Body<Test>) -> Done {
    shape(&b.draft)?;
    reply(apis::test(&app, &user, b.id.as_deref(), &b.draft).await?)
}
#[derive(Deserialize)]
struct Change {
    draft: Option<Draft>,
    enabled: Option<bool>,
}
async fn edit(State(app): S, Me(user): Me, Path(id): Id, Body(b): Body<Change>) -> Done {
    if b.draft.is_none() && b.enabled.is_none() {
        return Err(Fail::new(422, "invalid", "没有需要修改的内容"));
    }
    if let Some(draft) = &b.draft {
        shape(draft)?;
        apis::edit(&app, &user, &id, draft).await?;
    }
    if let Some(enabled) = b.enabled {
        apis::enable(&app, &user, &id, enabled).await?;
    }
    done()
}
async fn remove(State(app): S, Me(user): Me, Path(id): Id) -> Done {
    apis::remove(&app, &user, &id).await?;
    done()
}
async fn about(State(app): S, Me(user): Me, Path(id): Id) -> Done {
    reply(apis::about(&app, &user, &id).await?)
}
async fn refresh(State(app): S, Me(user): Me, Path(id): Id) -> Done {
    reply(apis::refresh(&app, &user, &id).await?)
}
#[derive(Deserialize)]
struct Now {
    #[serde(default)]
    now: bool,
}
async fn balance(State(app): S, Me(user): Me, Path(id): Id, Body(b): Body<Now>) -> Done {
    apis::balance(&app, &user, &id, b.now).await?;
    done()
}
#[derive(Deserialize)]
struct Since {
    #[serde(default)]
    since: i64,
}
async fn usage(State(app): S, Me(user): Me, Query(q): Query<Since>) -> Done {
    reply(apis::usage(&app, &user, q.since).await?)
}
