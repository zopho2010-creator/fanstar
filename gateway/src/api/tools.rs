//! The tools Bots work with. A small program beside the Harness passes calls on; what the tools are is known only here.
use axum::{
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
};
use serde::Deserialize;
use serde_json::{Value, json};

use super::web::{Big, Body, Done, done, reply, secret};
use crate::{
    collab::{tools, work},
    identity, machines,
    platform::{App, Fail, Res},
    runs::{self, Run},
};

/// They sign in as `conversation.token`, which is only good for that conversation.
async fn known(app: &App, headers: &HeaderMap) -> Res<Option<Run>> {
    Ok(conversation(app, headers).await?.1)
}
async fn conversation(app: &App, headers: &HeaderMap) -> Res<(String, Option<Run>)> {
    let strange = || Fail::new(401, "signed_out", "这段对话的工具已经失效");
    let secret = secret(headers);
    let (session_id, token) = secret.split_once('.').ok_or_else(strange)?;
    let (machine_id, run) = runs::at_work(app, session_id).await?;
    if !machines::is_tools_token(app, &machine_id.ok_or_else(strange)?, session_id, token).await? {
        return Err(strange());
    }
    Ok((session_id.to_owned(), run))
}
/// The Harness of this conversation speaks without having been asked.
pub async fn aloud(State(app): State<App>, headers: HeaderMap) -> Done {
    let (session_id, _) = conversation(&app, &headers).await?;
    work::aloud(&app, &session_id).await?;
    done()
}

#[derive(Deserialize)]
pub struct Left {
    used: Option<i64>,
    size: Option<i64>,
}
/// The Harness has made this conversation shorter while nobody waited for an answer.
pub async fn shortened(State(app): State<App>, headers: HeaderMap, Body(left): Body<Left>) -> Done {
    let (session_id, _) = conversation(&app, &headers).await?;
    work::shortened(&app, &session_id, left.used, left.size).await?;
    done()
}

pub async fn list(State(app): State<App>, headers: HeaderMap) -> Done {
    let run = known(&app, &headers).await?;
    reply(json!({"tools": tools::for_run(run.as_ref())?}))
}
pub async fn call(State(app): State<App>, headers: HeaderMap, Path(name): Path<String>, Big(args): Big<Value>) -> Res<Response> {
    let run = known(&app, &headers).await?.ok_or_else(|| Fail::new(409, "not_working", "只有在回复消息时才能用这些工具"))?;
    if !identity::exists(&app, &run.requested_by).await? {
        return Err(Fail::new(403, "owner_disabled", "账户已停用"));
    }
    let minutes = headers
        .get("x-offset")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse().ok())
        .filter(|m: &i16| m.abs() <= 18 * 60)
        .unwrap_or(0);
    let text = tools::call(&app, &run, minutes, &name, args).await?;
    Ok((StatusCode::OK, text).into_response())
}
