//! The pages of the administrators, at /admin. Each function below asks first who it is for.
use axum::{
    Router,
    body::Body as RawBody,
    extract::{Path, Query, State},
    http::{HeaderMap, Method, header},
    response::Response,
    routing::{get, post, put},
};
use serde::Deserialize;
use serde_json::{Value, json};

use super::{
    routes::files::{How, hand_over, send_file},
    web::{Body, Caller, Done, Me, done, reply, within},
};
use crate::{
    chat,
    collab::{admin, feedback},
    identity::check_admin,
    platform::{App, Fail, Res, keeper},
};

type S = State<App>;
type Id = Path<String>;

pub fn routes() -> Router<App> {
    Router::new()
        .route("/admin/server", get(server).post(change_server))
        .route("/admin/overview", get(overview))
        .route("/admin/users", get(users))
        .route("/admin/users/{id}/chats", get(chats))
        .route("/admin/users/{id}/search", post(find))
        .route("/admin/chats/{id}/messages", get(messages))
        .route("/admin/runs", get(runs))
        .route("/admin/runs/{id}", get(run))
        .route("/admin/runs/{id}/steps/{pos}", get(step))
        .route("/admin/files/{id}", get(file))
        .route("/admin/feedback", get(all_feedback))
        .route("/admin/feedback/{id}", get(one_feedback).patch(answer))
        .route("/feedback", get(my_feedback).post(tell))
        .route("/feedback/{id}/pictures", put(add_picture))
        .route("/feedback/{id}/pictures/{n}", get(picture))
}

/// Only where a program looks after this server.
async fn server(State(app): S, Me(user): Me) -> Done {
    check_admin(&user)?;
    reply(json!({"kept": keeper::ask(&app, Method::GET, "/state", &json!({})).await?}))
}
async fn change_server(State(app): S, Me(user): Me, Body(b): Body<Value>) -> Done {
    check_admin(&user)?;
    reply(keeper::ask(&app, Method::POST, "/do", &b).await?.ok_or_else(crate::platform::not_found)?)
}

#[derive(Deserialize)]
struct Today {
    from: i64,
}
async fn overview(State(app): S, Me(user): Me, Query(q): Query<Today>) -> Done {
    reply(admin::overview(&app, &user, q.from).await?)
}
async fn users(State(app): S, Me(user): Me) -> Done {
    reply(admin::users(&app, &user).await?)
}
async fn chats(State(app): S, Me(user): Me, Path(id): Id) -> Done {
    reply(admin::chats(&app, &user, &id).await?)
}
#[derive(Deserialize)]
struct Find {
    text: String,
    before: Option<String>,
}
async fn find(State(app): S, Me(user): Me, Path(id): Id, Body(b): Body<Find>) -> Done {
    reply(admin::find(&app, &user, &id, within(&b.text, 200)?, b.before.as_deref()).await?)
}
#[derive(Deserialize)]
struct Before {
    before: Option<i64>,
}
async fn messages(State(app): S, Me(user): Me, Path(id): Id, Query(q): Query<Before>) -> Done {
    reply(admin::messages(&app, &user, &id, q.before.unwrap_or(i64::MAX)).await?)
}
#[derive(Deserialize)]
struct Which {
    #[serde(default)]
    state: String,
    user: Option<String>,
    #[serde(default)]
    before: String,
}
async fn runs(State(app): S, Me(user): Me, Query(q): Query<Which>) -> Done {
    reply(admin::runs(&app, &user, &q.state, q.user.as_deref(), &q.before).await?)
}
async fn run(State(app): S, Me(user): Me, Path(id): Id) -> Done {
    reply(admin::run(&app, &user, &id).await?)
}
async fn step(State(app): S, Me(user): Me, Path((id, pos)): Path<(String, i64)>) -> Done {
    reply(admin::step(&app, &user, &id, pos).await?)
}
async fn file(State(app): S, Me(user): Me, Path(id): Id, Query(how): Query<How>) -> Res<Response> {
    let file = admin::file(&app, &user, &id).await?;
    hand_over(&app, &file, &how).await
}

// ---- feedback

#[derive(Deserialize)]
struct Tell {
    client_id: String,
    kind: String,
    text: String,
    message_id: Option<String>,
    version: Option<String>,
}
async fn tell(State(app): S, Me(user): Me, Caller(client): Caller, Body(b): Body<Tell>) -> Done {
    let version = b.version.as_deref().map(|v| within(v, 60)).transpose()?;
    let told = feedback::Told {
        client_id: within(&b.client_id, 64)?,
        kind: &b.kind,
        text: within(&b.text, 4000)?,
        message_id: b.message_id.as_deref(),
        device: client.device.as_deref(),
        version,
    };
    reply(json!({"id": feedback::tell(&app, &user, &told).await?}))
}
async fn my_feedback(State(app): S, Me(user): Me) -> Done {
    reply(feedback::of_user(&app, &user).await?)
}
async fn add_picture(State(app): S, Me(user): Me, Path(id): Id, headers: HeaderMap, body: RawBody) -> Done {
    let mime = headers.get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).unwrap_or_default();
    if !chat::IMAGES.contains(&mime) {
        return Err(Fail::new(400, "bad_image", "请选择图片"));
    }
    let saved = app.files.save(body.into_data_stream(), 10 << 20).await?;
    let kept = feedback::add_picture(&app, &user, &id, &saved.key, mime).await;
    if kept.is_err() {
        app.files.delete(&[saved.key]).await;
    }
    kept?;
    done()
}
async fn picture(State(app): S, Me(user): Me, Path((id, n)): Path<(String, usize)>) -> Res<Response> {
    let (blob, mime) = feedback::picture(&app, &user, &id, n).await?;
    send_file(&app, &blob, &mime, "private, max-age=86400", Some("图片")).await
}
#[derive(Deserialize)]
struct WhichState {
    #[serde(default)]
    state: String,
}
async fn all_feedback(State(app): S, Me(user): Me, Query(q): Query<WhichState>) -> Done {
    reply(feedback::all(&app, &user, if q.state == "done" { "done" } else { "open" }).await?)
}
async fn one_feedback(State(app): S, Me(user): Me, Path(id): Id) -> Done {
    reply(feedback::detail(&app, &user, &id).await?)
}
#[derive(Deserialize)]
struct Answer {
    reply: Option<String>,
    done: Option<bool>,
}
async fn answer(State(app): S, Me(user): Me, Path(id): Id, Body(b): Body<Answer>) -> Done {
    let text = b.reply.as_deref().map(|r| within(r, 2000)).transpose()?;
    feedback::answer(&app, &user, &id, text, b.done).await?;
    done()
}
