use axum::{
    Router,
    extract::{Path, Query, State},
    response::Response,
    routing::{get, patch, post, put},
};
use serde::Deserialize;
use serde_json::{Map, Value, json};

use super::{
    super::web::{Body, Done, Me, done, reply, within},
    Id, S,
    files::relay,
    given,
};
use crate::{
    chat::{self, PrefChange},
    collab::{
        commands,
        computers::{self, Old},
        contents, handover, memory, offers, team, topics, work,
    },
    platform::{App, Fail, Res},
    runs::{self, SlotChange},
};

pub(super) fn routes() -> Router<App> {
    Router::new()
        .route("/chats", post(open_chat))
        .route("/chats/{id}", patch(edit_chat).delete(hide_chat))
        .route("/chats/{id}/topics", post(open_topic))
        .route("/chats/{id}/bots/{bot}", patch(edit_slot))
        .route("/chats/{id}/bots/{bot}/quota", get(quota))
        .route("/chats/{id}/bots/{bot}/commands", get(commands_of))
        .route("/chats/{id}/bots/{bot}/context", get(contents_of))
        .route("/chats/{id}/bots/{bot}/continue", post(go_on))
        .route("/chats/{id}/late", post(decide_late))
        .route("/chats/{id}/bots/{bot}/sessions", get(sessions).post(clear))
        .route("/chats/{id}/bots/{bot}/compact", post(compact))
        .route("/chats/{id}/brief", get(group_brief))
        .route("/chats/{id}/waiting", get(waiting_runs))
        .route("/chats/{id}/bots/{bot}/handover", get(see_handover).post(hand_over))
        .route("/proposals/{id}/accept", post(accept_proposal))
        .route("/proposals/{id}/ignore", post(ignore_proposal))
        .route("/chats/{id}/bots/{bot}/sessions/import", post(import_session))
        .route("/chats/{id}/bots/{bot}/session", put(use_session))
        .route("/chats/{id}/bots/{bot}/tree", get(tree))
        .route("/chats/{id}/bots/{bot}/changes", get(changes))
        .route("/chats/{id}/bots/{bot}/diff", get(diff))
        .route("/chats/{id}/bots/{bot}/file", get(machine_file))
        .route("/chats/{id}/bots/{bot}/merge", post(merge))
        .route("/chats/{id}/bots/{bot}/discard", post(discard))
        .route("/runs/{id}/transfer", post(transfer_run))
}

#[derive(Deserialize)]
struct NewChat {
    user_id: Option<String>,
    bot_id: Option<String>,
}
async fn open_chat(State(app): S, Me(user): Me, Body(b): Body<NewChat>) -> Done {
    reply(json!({"id": team::open_chat(&app, &user, b.user_id.as_deref(), b.bot_id.as_deref()).await?}))
}
#[derive(Deserialize)]
struct EditChat {
    read_seq: Option<i64>,
    muted: Option<bool>,
    pinned: Option<bool>,
    hidden_before_seq: Option<i64>,
    desk: Option<Vec<chat::Tile>>,
    /// Only of a topic.
    title: Option<String>,
}
async fn edit_chat(State(app): S, Me(user): Me, Path(id): Id, Body(b): Body<EditChat>) -> Done {
    let EditChat { read_seq, muted, pinned, hidden_before_seq, desk, title } = b;
    if let Some(title) = title {
        topics::rename(&app, &user, &id, &title).await?;
    }
    chat::set_prefs(&app, &user.id, &id, PrefChange { read_seq, muted, pinned, hidden_before_seq, desk }).await?;
    done()
}
async fn hide_chat(State(app): S, Me(user): Me, Path(id): Id) -> Done {
    topics::remove(&app, &user, &id).await?;
    done()
}

#[derive(Deserialize)]
struct NewTopic {
    /// A branch: what was said up to this message comes along.
    message_id: Option<String>,
}
async fn open_topic(State(app): S, Me(user): Me, Path(id): Id, Body(b): Body<NewTopic>) -> Done {
    reply(json!({"id": topics::open(&app, &user, &id, b.message_id.as_deref()).await?}))
}

#[derive(Deserialize)]
struct EditSlot {
    #[serde(default, deserialize_with = "given")]
    model: Option<Option<String>>,
    #[serde(default, deserialize_with = "given")]
    effort: Option<Option<String>>,
    #[serde(default, deserialize_with = "given")]
    context_limit: Option<Option<i64>>,
    #[serde(default, deserialize_with = "given")]
    compact_at: Option<Option<i16>>,
    #[serde(default, deserialize_with = "given")]
    permission: Option<Option<String>>,
    #[serde(default, deserialize_with = "given")]
    directory: Option<Option<String>>,
    /// The address the owner of the Bot saw and agrees to push to.
    #[serde(default, deserialize_with = "given")]
    repo: Option<Option<String>>,
    show_quota: Option<bool>,
    for_members: Option<bool>,
}
async fn edit_slot(State(app): S, Me(user): Me, Path((id, bot)): Path<(String, String)>, Body(b): Body<EditSlot>) -> Done {
    let EditSlot { model, effort, context_limit, compact_at, permission, directory, repo, show_quota, for_members } = b;
    team::edit_slot(
        &app,
        &user,
        &id,
        &bot,
        &SlotChange {
            model,
            effort,
            context_limit,
            compact_at,
            permission,
            directory,
            repo,
            show_quota,
            for_members,
            ..Default::default()
        },
    )
    .await?;
    done()
}
async fn quota(State(app): S, Me(user): Me, Path((id, bot)): Path<(String, String)>) -> Done {
    reply(team::quota(&app, &user, &id, &bot).await?)
}
async fn commands_of(State(app): S, Me(user): Me, Path((id, bot)): Path<(String, String)>) -> Done {
    reply(json!({"items": commands::list(&app, &user, &id, &bot).await?}))
}
async fn contents_of(State(app): S, Me(user): Me, Path((id, bot)): Path<(String, String)>) -> Done {
    reply(contents::of(&app, &user, &id, &bot).await?)
}
async fn go_on(State(app): S, Me(user): Me, Path((id, bot)): Path<(String, String)>) -> Done {
    work::go_on_in(&app, &user, &id, &bot).await?;
    done()
}
#[derive(Deserialize)]
struct Late {
    go_on: bool,
}
async fn decide_late(State(app): S, Me(user): Me, Path(id): Id, Body(b): Body<Late>) -> Done {
    work::decide_late(&app, &user, &id, b.go_on).await?;
    done()
}
async fn sessions(State(app): S, Me(user): Me, Path((id, bot)): Path<(String, String)>) -> Done {
    reply(json!({"items": work::sessions(&app, &user, &id, &bot).await?}))
}
async fn clear(State(app): S, Me(user): Me, Path((id, bot)): Path<(String, String)>) -> Done {
    reply(json!({"id": work::clear(&app, &user, &id, &bot).await?}))
}
async fn compact(State(app): S, Me(user): Me, Path((id, bot)): Path<(String, String)>) -> Done {
    reply(json!({"id": work::compact(&app, &user, &id, &bot).await?}))
}

#[derive(Deserialize)]
struct Pack {
    messages: i64,
    changes: bool,
}
async fn group_brief(State(app): S, Me(user): Me, Path(id): Id) -> Done {
    reply(memory::brief(&app, &user, &id).await?)
}
async fn waiting_runs(State(app): S, Me(user): Me, Path(id): Id) -> Done {
    reply(handover::waiting(&app, &user, &id).await?)
}
#[derive(Deserialize)]
struct TransferRun {
    to: String,
    #[serde(default)]
    note: String,
    #[serde(default = "default_transfer_messages")]
    messages: i64,
    client_id: String,
}
fn default_transfer_messages() -> i64 {
    20
}
async fn transfer_run(State(app): S, Me(user): Me, Path(id): Id, Body(b): Body<TransferRun>) -> Done {
    let req = handover::Transfer { to: &b.to, note: &b.note, messages: b.messages, client_id: within(&b.client_id, 64)? };
    reply(handover::transfer(&app, &user, &id, &req).await?)
}
async fn see_handover(State(app): S, Me(user): Me, Path((id, bot)): Path<(String, String)>, Query(q): Query<Pack>) -> Done {
    reply(handover::preview(&app, &user, &id, &bot, &handover::Pack { messages: q.messages, changes: q.changes }).await?)
}
#[derive(Deserialize)]
struct HandOver {
    to: String,
    #[serde(default)]
    note: String,
    messages: i64,
    changes: bool,
    #[serde(default)]
    stop: bool,
    proposal: Option<String>,
    client_id: String,
}
async fn hand_over(State(app): S, Me(user): Me, Path((id, bot)): Path<(String, String)>, Body(b): Body<HandOver>) -> Done {
    let what = handover::Pack { messages: b.messages, changes: b.changes };
    let new = handover::Handover {
        to: &b.to,
        note: &b.note,
        what,
        stop: b.stop,
        proposal: b.proposal.as_deref(),
        client_id: within(&b.client_id, 64)?,
    };
    reply(json!({"chat_id": handover::hand_over(&app, &user, &id, &bot, &new).await?}))
}
/// What the person changed before they agreed, see `offers::changed`.
#[derive(Deserialize)]
struct Accept {
    #[serde(default)]
    what: Map<String, Value>,
}
async fn accept_proposal(State(app): S, Me(user): Me, Path(id): Id, Body(b): Body<Accept>) -> Done {
    // On its own: a page that goes away in the middle leaves nothing half done.
    let done = tokio::spawn(async move { offers::accept(&app, &user, &id, &b.what).await });
    reply(json!({"chat_id": done.await.map_err(Fail::broken)??}))
}
async fn ignore_proposal(State(app): S, Me(user): Me, Path(id): Id) -> Done {
    handover::ignore(&app, &user, &id).await?;
    done()
}
#[derive(Deserialize)]
struct UseSession {
    id: String,
}
async fn use_session(State(app): S, Me(user): Me, Path((id, bot)): Path<(String, String)>, Body(b): Body<UseSession>) -> Done {
    work::use_session(&app, &user, &id, &bot, &b.id).await?;
    done()
}

#[derive(Deserialize)]
struct Import {
    harness: String,
    account: Option<String>,
    id: String,
    directory: String,
    #[serde(default)]
    title: String,
    #[serde(default)]
    foreign: bool,
    #[serde(default)]
    topic: bool,
}
async fn import_session(State(app): S, Me(user): Me, Path((id, bot)): Path<(String, String)>, Body(b): Body<Import>) -> Done {
    let Import { harness, account, id: native, directory, title, foreign, topic } = b;
    let old =
        Old { harness, account, id: within(&native, 300)?.into(), directory: within(&directory, 1000)?.into(), title, foreign, topic };
    let made = computers::import(&app, &user, &id, &bot, &old).await?;
    reply(json!({"id": made.id, "chat_id": made.chat_id}))
}

// ---- the folder a Bot works in

#[derive(Deserialize)]
struct Beside {
    branch: Option<String>,
    inside: Option<String>,
}
#[derive(Deserialize)]
struct ByFile {
    path: String,
    branch: Option<String>,
    inside: Option<String>,
}
async fn tree(State(app): S, Me(user): Me, Path((id, bot)): Path<(String, String)>, Query(q): Query<Beside>) -> Done {
    reply(work::tree(&app, &user, &id, &bot, q.inside.as_deref()).await?)
}
async fn changes(State(app): S, Me(user): Me, Path((id, bot)): Path<(String, String)>, Query(q): Query<Beside>) -> Done {
    let aside = work::Aside { branch: q.branch.as_deref(), inside: q.inside.as_deref() };
    reply(work::ask_there(&app, &user, (&id, &bot), "git.status", json!({}), aside).await?)
}
async fn diff(State(app): S, Me(user): Me, Path((id, bot)): Path<(String, String)>, Query(q): Query<ByFile>) -> Done {
    let aside = work::Aside { branch: q.branch.as_deref(), inside: q.inside.as_deref() };
    reply(work::ask_there(&app, &user, (&id, &bot), "git.diff", json!({"path": q.path}), aside).await?)
}
#[derive(Deserialize)]
struct GetFile {
    path: String,
    #[serde(default)]
    download: bool,
}
async fn machine_file(State(app): S, Me(user): Me, Path((id, bot)): Path<(String, String)>, Query(q): Query<GetFile>) -> Res<Response> {
    let named = runs::named_file(&app, &id, &bot, &q.path).await? && work::sees_all(&app, &user, &id, &bot).await?;
    let (machine, _, mut args) = work::workplace(&app, &user, &id, &bot).await?;
    args["path"] = json!(q.path);
    args["named"] = json!(named);
    args["from"] = json!(0);
    relay(&app, &machine.id, "fs.read", args, None, q.download).await
}
#[derive(Deserialize)]
struct Head {
    /// The commit the page has seen: anything newer is not touched.
    head: String,
    /// Another branch than the one the Bot works on here.
    branch: Option<String>,
}
async fn merge(State(app): S, Me(user): Me, Path((id, bot)): Path<(String, String)>, Body(b): Body<Head>) -> Done {
    reply(work::finish_branch(&app, &user, (&id, &bot), true, &b.head, b.branch.as_deref()).await?)
}
async fn discard(State(app): S, Me(user): Me, Path((id, bot)): Path<(String, String)>, Body(b): Body<Head>) -> Done {
    reply(work::finish_branch(&app, &user, (&id, &bot), false, &b.head, b.branch.as_deref()).await?)
}
