use axum::{
    Router,
    extract::{Path, Query, State},
    routing::{delete, get, patch, post, put},
};
use fan_protocol::Awake;
use serde::Deserialize;
use serde_json::{Value, json};

use super::{
    super::{
        link, tools,
        web::{Body, Done, Me, done, reply, within},
    },
    Id, S, few, given,
};
use crate::{
    bots::Draft,
    collab::{
        assistant::{self, Choice},
        computers::{self, Old},
        team::{self, Given},
    },
    identity,
    machines::{self, Folder},
    platform::{App, Fail, MINUTE, not_found},
};

pub(super) fn routes() -> Router<App> {
    Router::new()
        .route("/bots", post(add_bot))
        .route("/bots/{id}", patch(edit_bot).delete(delete_bot))
        .route("/bots/{id}/visit", post(visit_bot))
        .route("/me/assistant", get(own_assistant).put(choose_assistant))
        .route("/letters/{message}", get(letter))
        .route("/friends/{id}/bots", get(bots_of_friend))
        .route("/machines/{id}/shares/{user}", put(share_machine).delete(unshare_machine))
        .route("/machines/client", get(client))
        .route("/machines/{id}", patch(edit_machine).delete(remove_machine))
        .route("/machines/{id}/ask", post(ask_machine))
        .route("/machines/{id}/update", post(update_machine))
        .route("/machines/{id}/logins/{login}/code", post(sign_in))
        .route("/machines/{id}/harnesses/{harness}/accounts/{account}", delete(remove_account))
        .route("/machines/{id}/harnesses/{harness}/sessions", get(old_sessions))
        .route("/machines/{id}/harnesses/{harness}/sessions/said", get(old_session))
        .route("/machines/{id}/directories", delete(forget_directory))
        .route("/pairings/{code}", get(pairing).post(approve_pairing))
        .route("/machine/pair", post(link::pair))
        .route("/machine/link", get(link::connect))
        .route("/machine/files/{id}", get(link::file))
        .route("/machine/sent", get(link::sent))
        .route("/machine/tools", get(tools::list))
        .route("/machine/aloud", post(tools::aloud))
        .route("/machine/shortened", post(tools::shortened))
        .route("/machine/tools/{name}", post(tools::call))
}

#[derive(Deserialize)]
struct NewBot {
    name: String,
    shape: i32,
    color: i32,
    machine_id: Option<String>,
    harness: Option<String>,
    api_id: Option<String>,
    directory: Option<String>,
    model: Option<String>,
    effort: Option<String>,
    context_limit: Option<i64>,
    compact_at: Option<i16>,
    permission: String,
    #[serde(default)]
    joinable: bool,
    pack_id: Option<String>,
    account: Option<String>,
    #[serde(default)]
    persona: String,
}
async fn add_bot(State(app): S, Me(user): Me, Body(b): Body<NewBot>) -> Done {
    let NewBot {
        name,
        shape,
        color,
        machine_id,
        harness,
        api_id,
        directory,
        model,
        effort,
        context_limit,
        compact_at,
        permission,
        joinable,
        pack_id,
        account,
        persona,
    } = b;
    let made = team::create(
        &app,
        &user,
        Draft {
            name,
            shape,
            color,
            duty: String::new(),
            machine_id,
            harness,
            api_id,
            directory,
            model,
            effort,
            context_limit,
            compact_at,
            permission,
            joinable,
            pack_id,
            account,
            persona,
            lent: false,
        },
    )
    .await?;
    reply(json!({"id": made.id, "chat_id": made.chat_id}))
}
#[derive(Deserialize)]
struct EditBot {
    name: Option<String>,
    shape: Option<i32>,
    color: Option<i32>,
    #[serde(default, deserialize_with = "given")]
    machine_id: Option<Option<String>>,
    #[serde(default, deserialize_with = "given")]
    harness: Option<Option<String>>,
    #[serde(default, deserialize_with = "given")]
    api_id: Option<Option<String>>,
    #[serde(default, deserialize_with = "given")]
    directory: Option<Option<String>>,
    #[serde(default, deserialize_with = "given")]
    model: Option<Option<String>>,
    #[serde(default, deserialize_with = "given")]
    effort: Option<Option<String>>,
    #[serde(default, deserialize_with = "given")]
    context_limit: Option<Option<i64>>,
    #[serde(default, deserialize_with = "given")]
    compact_at: Option<Option<i16>>,
    permission: Option<String>,
    joinable: Option<bool>,
    #[serde(default, deserialize_with = "given")]
    pack_id: Option<Option<String>>,
    account: Option<Option<String>>,
    persona: Option<String>,
    archived: Option<bool>,
}
async fn edit_bot(State(app): S, Me(user): Me, Path(id): Id, Body(b): Body<EditBot>) -> Done {
    if b.archived == Some(false) {
        team::restore(&app, &user, &id).await?;
    }
    team::edit(&app, &user, &id, |d| {
        macro_rules! take { ($($field:ident),*) => { $(if let Some(value) = b.$field { d.$field = value; })* } }
        if b.context_limit.is_some() {
            d.compact_at = None; // the newer choice holds
        }
        take!(
            name,
            shape,
            color,
            machine_id,
            harness,
            api_id,
            directory,
            model,
            effort,
            context_limit,
            compact_at,
            permission,
            joinable,
            pack_id,
            account,
            persona
        );
    })
    .await?;
    done()
}
async fn delete_bot(State(app): S, Me(user): Me, Path(id): Id) -> Done {
    team::delete(&app, &user, &id).await?;
    done()
}
async fn visit_bot(State(app): S, Me(user): Me, Path(id): Id) -> Done {
    reply(json!({"chat_id": assistant::visit(&app, &user, &id).await?}))
}
#[derive(Deserialize)]
struct Chosen {
    enabled: bool,
    bot_id: Option<String>,
    friends: Option<Vec<String>>,
    #[serde(default)]
    status: String,
}
async fn own_assistant(State(app): S, Me(user): Me) -> Done {
    reply(assistant::show(&app, &user).await?)
}
async fn choose_assistant(State(app): S, Me(user): Me, Body(Chosen { enabled, bot_id, friends, status }): Body<Chosen>) -> Done {
    if let Some(ids) = &friends {
        few(ids, 500)?;
    }
    assistant::choose(&app, &user, &Choice { enabled, bot_id, friends, status }).await?;
    done()
}
async fn letter(State(app): S, Me(user): Me, Path(message): Id) -> Done {
    reply(assistant::words(&app, &user, &message).await?)
}
async fn bots_of_friend(State(app): S, Me(user): Me, Path(id): Id) -> Done {
    reply(assistant::joinable(&app, &user, &id).await?)
}

#[derive(Deserialize)]
struct ShareLevel {
    harnesses: Vec<String>,
    level: String,
    #[serde(default)]
    folders: Vec<Folder>,
    /// Left out: as before.
    show_quota: Option<bool>,
}
async fn share_machine(State(app): S, Me(user): Me, Path((id, to)): Path<(String, String)>, Body(b): Body<ShareLevel>) -> Done {
    let ShareLevel { harnesses, level, folders, show_quota } = &b;
    team::share(&app, &user, &id, &to, &Given { harnesses, level, folders, show_quota: *show_quota }).await?;
    done()
}
async fn unshare_machine(State(app): S, Me(user): Me, Path((id, from)): Path<(String, String)>) -> Done {
    team::unshare(&app, &user, &id, &from).await?;
    done()
}

#[derive(Deserialize)]
struct MachineChange {
    name: Option<String>,
    auto_update: Option<bool>,
    awake: Option<Awake>,
}
async fn edit_machine(State(app): S, Me(user): Me, Path(id): Id, Body(b): Body<MachineChange>) -> Done {
    if let Some(name) = &b.name {
        machines::rename(&app, &user.id, &id, &identity::check_name(name)?).await?;
    }
    if b.auto_update.is_some() || b.awake.is_some() {
        machines::set_up(&app, &user.id, &id, b.auto_update, b.awake).await?;
    }
    done()
}
async fn remove_machine(State(app): S, Me(user): Me, Path(id): Id) -> Done {
    team::remove_machine(&app, &user, &id).await?;
    done()
}
#[derive(Deserialize)]
struct Ask {
    op: String,
    #[serde(default)]
    args: Value,
}
/// Only the owner looks around on a computer and sets it up. What needs a decision here has a request of its own.
async fn ask_machine(State(app): S, Me(user): Me, Path(id): Id, Body(b): Body<Ask>) -> Done {
    let machine = machines::mine(&app, &user.id, &id).await?;
    let args = if b.args.is_null() { json!({}) } else { b.args };
    if !args.is_object() {
        return Err(Fail::new(422, "invalid", "没有写明要做什么"));
    }
    reply(match b.op.as_str() {
        "fs.list" | "fs.mkdir" | "screen.off" => machines::ask(&app, &machine, &b.op, args).await?,
        "harness.scan" | "library.scan" | "harness.set" | "harness.update" | "account.login" | "account.cancel" | "account.read" => {
            machines::ask_patiently(&app, &machine, &b.op, args).await?
        }
        "acp.find" | "acp.try" | "acp.set" | "acp.remove" => computers::added(&app, &machine, &b.op, args).await?,
        _ => return Err(not_found()),
    })
}
async fn update_machine(State(app): S, Me(user): Me, Path(id): Id) -> Done {
    reply(json!({"started": computers::update(&app, &user, &id).await?}))
}
#[derive(Deserialize)]
struct Code {
    code: String,
}
async fn sign_in(State(app): S, Me(user): Me, Path((id, login)): Path<(String, String)>, Body(b): Body<Code>) -> Done {
    computers::sign_in(&app, &user, &id, &login, within(&b.code, 4096)?).await?;
    done()
}
#[derive(Deserialize)]
struct MoveTo {
    to: Option<String>,
}
async fn remove_account(
    State(app): S,
    Me(user): Me,
    Path((id, harness, account)): Path<(String, String, String)>,
    Query(q): Query<MoveTo>,
) -> Done {
    computers::remove_account(&app, &user, &id, &harness, &account, q.to.as_deref()).await?;
    done()
}
#[derive(Deserialize)]
struct WithAccount {
    account: Option<String>,
}
async fn old_sessions(State(app): S, Me(user): Me, Path((id, harness)): Path<(String, String)>, Query(q): Query<WithAccount>) -> Done {
    reply(computers::history(&app, &user, &id, &harness, q.account.as_deref()).await?)
}
#[derive(Deserialize)]
struct OldSession {
    account: Option<String>,
    id: String,
    directory: String,
    #[serde(default)]
    foreign: bool,
}
async fn old_session(State(app): S, Me(user): Me, Path((id, harness)): Path<(String, String)>, Query(q): Query<OldSession>) -> Done {
    let old = Old { harness, account: q.account, id: q.id, directory: q.directory, title: String::new(), foreign: q.foreign, topic: false };
    reply(computers::read(&app, &user, &id, &old).await?)
}
#[derive(Deserialize)]
struct ByPath {
    path: String,
}
async fn forget_directory(State(app): S, Me(user): Me, Path(id): Id, Query(q): Query<ByPath>) -> Done {
    machines::forget_directory(&app, &user.id, &id, &q.path).await?;
    done()
}
/// Whether this server has a client for Windows to hand out.
async fn client(State(app): S, Me(_): Me) -> Done {
    reply(json!({"windows": machines::pack::windows(&app).await.is_some()}))
}
async fn pairing(State(app): S, Me(user): Me, Path(code): Id) -> Done {
    identity::limit(&app, &format!("pair:{}", user.id), 30, 10 * MINUTE).await?;
    let row = machines::pairing(&app, &code).await?;
    let same = machines::same(&app, &user.id, &row).await?;
    reply(json!({"name": row.name, "platform": row.platform, "ip": row.ip, "machine_id": same}))
}
#[derive(Deserialize)]
struct Approve {
    name: Option<String>,
    machine_id: Option<String>,
}
async fn approve_pairing(State(app): S, Me(user): Me, Path(code): Id, Body(b): Body<Approve>) -> Done {
    identity::limit(&app, &format!("pair:{}", user.id), 30, 10 * MINUTE).await?;
    reply(json!({"id": team::approve(&app, &user, &code, b.name.as_deref(), b.machine_id.as_deref()).await?}))
}
