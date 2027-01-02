//! The rules of a group and its rounds: how far Bots may pass on what one message of a person started.
use std::collections::HashMap;

use serde_json::Value;
use sqlx::{FromRow, PgExecutor};

use crate::platform::{Conn, DAY, Db, Res, Tx, new_id, now, q, qa, qs};

#[derive(Debug, Clone, FromRow)]
pub struct Group {
    pub coordinator_id: Option<String>,
    pub relay_limit: i64,
    pub worktrees: bool,
    /// Only the owner decides which components there are.
    pub panel_locked: bool,
    /// Where Bots on different computers exchange their branches.
    pub repo: Option<String>,
    pub goal: String,
}
#[derive(Debug, Clone, FromRow)]
pub struct Round {
    pub root_id: String,
    pub hops: i64,
    pub allowed: i64,
}

pub async fn add_group(tx: &mut Tx, chat_id: &str, coordinator_id: Option<&str>) -> Res<()> {
    let rev = tx.chat(chat_id).await?;
    q!("INSERT INTO groups (chat_id, coordinator_id, rev) VALUES ($1,$2,$3)", chat_id, coordinator_id, rev).execute(&mut **tx).await?;
    Ok(())
}
pub async fn group(conn: &mut Conn, chat_id: &str) -> Res<Option<Group>> {
    Ok(qa!("SELECT coordinator_id, relay_limit, worktrees, panel_locked, repo, goal FROM groups WHERE chat_id = $1", chat_id)
        .fetch_optional(conn)
        .await?)
}
pub async fn set_group(tx: &mut Tx, chat_id: &str, group: &Group) -> Res<()> {
    let rev = tx.chat(chat_id).await?;
    let sql = "UPDATE groups SET coordinator_id = $2, relay_limit = $3, worktrees = $4, rev = $5, panel_locked = $6, repo = $7, goal = $8 WHERE chat_id = $1";
    q!(sql, chat_id, &group.coordinator_id, group.relay_limit, group.worktrees, rev, group.panel_locked, &group.repo, &group.goal)
        .execute(&mut **tx)
        .await?;
    Ok(())
}
pub async fn group_news(db: impl PgExecutor<'_>, chat_id: &str, since: i64) -> Res<Option<Value>> {
    let sql = "SELECT jsonb_build_object('coordinator_id', coordinator_id, 'relay_limit', relay_limit, 'worktrees', worktrees, 'panel_locked', panel_locked, 'repo', repo, 'goal', goal) FROM groups WHERE chat_id = $1 AND rev > $2";
    Ok(qs!(sql, chat_id, since).fetch_optional(db).await?)
}

/// Which Bot of a user talks to their friends.
#[derive(Debug, Clone, Default, FromRow)]
pub struct Assistant {
    pub enabled: bool,
    pub bot_id: Option<String>,
    /// Those who may talk to it; none: all friends.
    pub friends: Option<Value>,
    pub status: String,
    /// Where its owner gets what was said.
    pub topic_id: Option<String>,
}
pub async fn assistant(tx: &mut Tx, user_id: &str) -> Res<Option<Assistant>> {
    let sql = "SELECT enabled, bot_id, friends, status, topic_id FROM assistants WHERE user_id = $1";
    Ok(qa!(sql, user_id).fetch_optional(&mut **tx).await?)
}
pub async fn set_assistant(tx: &mut Tx, user_id: &str, a: &Assistant) -> Res<()> {
    let sql = "INSERT INTO assistants (user_id, enabled, bot_id, friends, status, topic_id) VALUES ($1,$2,$3,$4,$5,$6) \
               ON CONFLICT (user_id) DO UPDATE SET enabled = $2, bot_id = $3, friends = $4, status = $5, topic_id = $6";
    q!(sql, user_id, a.enabled, &a.bot_id, &a.friends, &a.status, &a.topic_id).execute(&mut **tx).await?;
    Ok(())
}

pub async fn round(tx: &mut Tx, chat_id: &str, root_id: &str, allowed: i64) -> Res<Round> {
    let rev = tx.chat(chat_id).await?;
    // Asking again for an old message continues its round.
    let sql = "INSERT INTO rounds (root_id, chat_id, allowed, rev) VALUES ($1,$2,$3,$4) ON CONFLICT (root_id) DO UPDATE SET rev = $4 RETURNING root_id, hops, allowed";
    Ok(qa!(sql, root_id, chat_id, allowed, rev).fetch_one(&mut **tx).await?)
}
pub async fn set_round(tx: &mut Tx, chat_id: &str, round: &Round) -> Res<()> {
    let rev = tx.chat(chat_id).await?;
    q!("UPDATE rounds SET hops = $2, allowed = $3, rev = $4 WHERE root_id = $1", &round.root_id, round.hops, round.allowed, rev)
        .execute(&mut **tx)
        .await?;
    Ok(())
}
pub async fn rounds(tx: &mut Tx, roots: &[String]) -> Res<HashMap<String, Round>> {
    let rows: Vec<Round> = qa!("SELECT root_id, hops, allowed FROM rounds WHERE root_id = ANY($1)", roots).fetch_all(&mut **tx).await?;
    Ok(rows.into_iter().map(|r| (r.root_id.clone(), r)).collect())
}
pub async fn rounds_news(db: impl PgExecutor<'_>, chat_id: &str, since: i64) -> Res<Vec<Value>> {
    let sql = "SELECT jsonb_build_object('root_id', root_id, 'hops', hops, 'allowed', allowed) FROM rounds WHERE chat_id = $1 AND rev > $2 ORDER BY rev DESC LIMIT 100";
    Ok(qs!(sql, chat_id, since).fetch_all(db).await?)
}

// ---- which message gives which task to whom

#[derive(Debug, Clone, FromRow)]
pub struct TaskLink {
    pub message_id: String,
    pub bot_id: String,
    pub placement_id: String,
    pub item_id: String,
    pub role: String,
}
macro_rules! links {
    ($tail:literal) => {
        concat!("SELECT message_id, bot_id, placement_id, item_id, role FROM task_links ", $tail)
    };
}
/// `message` is the chat and the id of the message that comes with it; a topic is not the chat the component is in.
pub async fn link_task(tx: &mut Tx, message: (&str, &str), bot_id: &str, placement_id: &str, item_id: &str, role: &str) -> Res<()> {
    let sql = "INSERT INTO task_links (message_id, bot_id, chat_id, placement_id, item_id, role, created_at) VALUES ($1,$2,$3,$4,$5,$6,$7) \
               ON CONFLICT (message_id, bot_id, item_id) DO UPDATE SET role = $6, state = 'open'";
    q!(sql, message.1, bot_id, message.0, placement_id, item_id, role, now()).execute(&mut **tx).await?;
    Ok(())
}
pub async fn links_of_message(tx: &mut Tx, message_id: &str, bot_id: &str) -> Res<Vec<TaskLink>> {
    Ok(qa!(links!("WHERE message_id = $1 AND bot_id = $2 AND state <> 'closed' ORDER BY created_at"), message_id, bot_id)
        .fetch_all(&mut **tx)
        .await?)
}
pub async fn links_of_messages(tx: &mut Tx, messages: &[String]) -> Res<Vec<TaskLink>> {
    Ok(qa!(links!("WHERE message_id = ANY($1) AND state <> 'closed' ORDER BY created_at"), messages).fetch_all(&mut **tx).await?)
}
pub async fn links_of_item(tx: &mut Tx, placement_id: &str, item_id: &str) -> Res<Vec<TaskLink>> {
    Ok(qa!(links!("WHERE placement_id = $1 AND item_id = $2 ORDER BY created_at DESC LIMIT 50"), placement_id, item_id)
        .fetch_all(&mut **tx)
        .await?)
}
/// What a Bot is at: given by these messages, by the one that began the round, or cut short before.
pub async fn open_links(tx: &mut Tx, chat_id: &str, bot_id: &str, messages: &[String], root_id: &str) -> Res<Vec<TaskLink>> {
    let sql = links!(
        "WHERE chat_id = $1 AND bot_id = $2 AND ((state = 'open' AND (message_id = ANY($3) OR message_id = $4)) OR state = 'cut') ORDER BY created_at"
    );
    Ok(qa!(sql, chat_id, bot_id, messages, root_id).fetch_all(&mut **tx).await?)
}
/// What a Bot was given in this chat and has not done (work or review).
pub async fn work_of(tx: &mut Tx, chat_id: &str, bot_id: &str) -> Res<Vec<TaskLink>> {
    Ok(qa!(
        links!("WHERE chat_id = $1 AND bot_id = $2 AND role IN ('work', 'review') AND state <> 'closed' ORDER BY created_at"),
        chat_id,
        bot_id
    )
    .fetch_all(&mut **tx)
    .await?)
}
pub async fn cut_links(tx: &mut Tx, bot_id: &str, messages: &[String]) -> Res<()> {
    q!("UPDATE task_links SET state = 'cut' WHERE bot_id = $1 AND state = 'open' AND message_id = ANY($2)", bot_id, messages)
        .execute(&mut **tx)
        .await?;
    Ok(())
}
pub async fn close_link(tx: &mut Tx, link: &TaskLink) -> Res<()> {
    let sql = "UPDATE task_links SET state = 'closed' WHERE message_id = $1 AND bot_id = $2 AND item_id = $3";
    q!(sql, &link.message_id, &link.bot_id, &link.item_id).execute(&mut **tx).await?;
    Ok(())
}
/// An answer can be several messages; what it gave to others goes with the last.
pub async fn move_links(tx: &mut Tx, from: &[String], to: &str) -> Res<()> {
    q!("UPDATE task_links SET message_id = $2 WHERE message_id = ANY($1) AND message_id <> $2 AND state <> 'closed'", from, to)
        .execute(&mut **tx)
        .await?;
    Ok(())
}
/// The Bots that worked on it, the last one first.
pub async fn workers(tx: &mut Tx, placement_id: &str, item_id: &str) -> Res<Vec<String>> {
    let sql = "SELECT bot_id FROM task_links WHERE placement_id = $1 AND item_id = $2 AND role = 'work' GROUP BY bot_id ORDER BY max(created_at) DESC";
    Ok(qs!(sql, placement_id, item_id).fetch_all(&mut **tx).await?)
}

// ---- what Bots propose

pub struct Proposal<'a> {
    pub id: &'a str,
    pub chat_id: &'a str,
    pub run_id: &'a str,
    pub bot_id: &'a str,
    pub kind: &'a str,
    /// An answer may propose several things; about the same one the last proposal counts.
    pub about: &'a str,
    /// Whom work is handed to, and with which words.
    pub to_bot: Option<&'a str>,
    pub note: &'a str,
    /// Everything else, as its kind needs it.
    pub what: Option<&'a Value>,
}
pub async fn propose(tx: &mut Tx, p: &Proposal<'_>) -> Res<()> {
    let rev = tx.chat(p.chat_id).await?;
    let sql = "INSERT INTO proposals (id, chat_id, run_id, bot_id, kind, about, to_bot, note, what, created_at, rev) \
               VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11) ON CONFLICT (run_id, kind, about) \
               DO UPDATE SET to_bot = $7, note = $8, what = $9, state = 'open', created_at = $10, rev = $11";
    q!(sql, p.id, p.chat_id, p.run_id, p.bot_id, p.kind, p.about, p.to_bot, p.note, p.what, now(), rev).execute(&mut **tx).await?;
    Ok(())
}
pub async fn chat_of_proposal(tx: &mut Tx, id: &str) -> Res<Option<String>> {
    Ok(qs!("SELECT chat_id FROM proposals WHERE id = $1", id).fetch_optional(&mut **tx).await?)
}
/// Whether it was still open.
pub async fn set_proposal(tx: &mut Tx, chat_id: &str, id: &str, state: &str) -> Res<bool> {
    let rev = tx.chat(chat_id).await?;
    let sql = "UPDATE proposals SET state = $3, rev = $4 WHERE id = $1 AND chat_id = $2 AND state = 'open'";
    Ok(q!(sql, id, chat_id, state, rev).execute(&mut **tx).await?.rows_affected() > 0)
}
/// It could not be done after all.
pub async fn reopen(tx: &mut Tx, chat_id: &str, id: &str) -> Res<()> {
    let rev = tx.chat(chat_id).await?;
    q!("UPDATE proposals SET state = 'open', rev = $2 WHERE id = $1 AND state = 'done'", id, rev).execute(&mut **tx).await?;
    Ok(())
}
/// What a Bot would do outside this chat, unlike work it would hand over.
#[derive(Debug, FromRow)]
pub struct Offer {
    pub id: String,
    pub chat_id: String,
    pub run_id: String,
    pub bot_id: String,
    pub kind: String,
    pub what: Value,
    pub created_at: i64,
}
pub async fn offer(tx: &mut Tx, id: &str) -> Res<Option<Offer>> {
    let sql = "SELECT id, chat_id, run_id, bot_id, kind, what, created_at FROM proposals WHERE id = $1 AND what IS NOT NULL";
    Ok(qa!(sql, id).fetch_optional(&mut **tx).await?)
}
pub async fn offered(tx: &mut Tx, run_id: &str) -> Res<i64> {
    Ok(qs!("SELECT count(*) FROM proposals WHERE run_id = $1 AND what IS NOT NULL", run_id).fetch_one(&mut **tx).await?)
}
pub async fn erase_proposals(tx: &mut Tx, chat_id: &str) -> Res<()> {
    q!("DELETE FROM proposals WHERE chat_id = $1", chat_id).execute(&mut **tx).await?;
    Ok(())
}
/// Those of these runs, or everything that changed: work to hand over, and everything else. Older pages know only the first.
pub async fn proposals_news(db: impl PgExecutor<'_>, chat_id: &str, since: i64, runs: Option<&[String]>) -> Res<(Vec<Value>, Vec<Value>)> {
    let sql = "SELECT jsonb_build_object('id', id, 'run_id', run_id, 'bot_id', bot_id, 'state', state) || CASE WHEN what IS NULL \
               THEN jsonb_build_object('to_bot', to_bot, 'note', note) ELSE jsonb_build_object('kind', kind, 'what', what) END FROM proposals \
               WHERE chat_id = $1 AND rev > $2 AND ($3::text[] IS NULL OR run_id = ANY($3)) ORDER BY id";
    let all: Vec<Value> = qs!(sql, chat_id, since, runs).fetch_all(db).await?;
    Ok(all.into_iter().partition(|p| p["what"].is_null()))
}

// ---- feedback

pub struct NewFeedback<'a> {
    pub user_id: &'a str,
    pub client_id: &'a str,
    pub kind: &'a str,
    pub text: &'a str,
    pub message_id: Option<&'a str>,
    pub chat_id: Option<&'a str>,
    pub run_id: Option<&'a str>,
    pub device: Option<&'a str>,
    pub version: Option<&'a str>,
}
pub async fn feedback_sent(tx: &mut Tx, user_id: &str, client_id: &str) -> Res<Option<String>> {
    Ok(qs!("SELECT id FROM feedback WHERE user_id = $1 AND client_id = $2", user_id, client_id).fetch_optional(&mut **tx).await?)
}
pub async fn feedback_today(tx: &mut Tx, user_id: &str) -> Res<i64> {
    Ok(qs!("SELECT count(*) FROM feedback WHERE user_id = $1 AND created_at > $2", user_id, now() - DAY).fetch_one(&mut **tx).await?)
}
pub async fn add_feedback(tx: &mut Tx, n: &NewFeedback<'_>) -> Res<String> {
    let id = new_id("fb");
    let sql = "INSERT INTO feedback (id, user_id, client_id, kind, text, message_id, chat_id, run_id, device, version, created_at) \
               VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11)";
    let query = q!(sql, &id, n.user_id, n.client_id, n.kind, n.text, n.message_id, n.chat_id, n.run_id, n.device, n.version, now());
    query.execute(&mut **tx).await?;
    Ok(id)
}
pub async fn add_feedback_picture(tx: &mut Tx, id: &str, user_id: &str, picture: &Value, most: i64) -> Res<bool> {
    let sql = "UPDATE feedback SET pictures = pictures || $3 WHERE id = $1 AND user_id = $2 AND jsonb_array_length(pictures) < $4";
    Ok(q!(sql, id, user_id, picture, most).execute(&mut **tx).await?.rows_affected() == 1)
}
pub async fn feedback(db: &Db, id: &str) -> Res<Option<Value>> {
    Ok(qs!("SELECT to_jsonb(f) - 'client_id' FROM feedback f WHERE id = $1", id).fetch_optional(db).await?)
}
pub async fn feedback_list(db: &Db, user_id: Option<&str>, state: Option<&str>) -> Res<Vec<Value>> {
    let sql = "SELECT to_jsonb(f) - 'client_id' FROM feedback f WHERE ($1::text IS NULL OR user_id = $1) AND ($2::text IS NULL OR state = $2) ORDER BY created_at DESC LIMIT 200";
    Ok(qs!(sql, user_id, state).fetch_all(db).await?)
}
pub async fn feedback_waiting(db: &Db) -> Res<i64> {
    Ok(qs!("SELECT count(*) FROM feedback WHERE state = 'open'").fetch_one(db).await?)
}
pub async fn answer_feedback(tx: &mut Tx, id: &str, reply: Option<&str>, done: Option<bool>) -> Res<()> {
    let state = done.map(|d| if d { "done" } else { "open" });
    let sql = "UPDATE feedback SET reply = coalesce($2, reply), replied_at = CASE WHEN $2::text IS NULL THEN replied_at ELSE $4 END, state = coalesce($3, state) WHERE id = $1";
    q!(sql, id, reply, state, now()).execute(&mut **tx).await?;
    Ok(())
}
/// With a user go their words and pictures; the files are the caller's to delete.
pub async fn drop_feedback(tx: &mut Tx, user_id: &str) -> Res<Vec<String>> {
    let sql = "DELETE FROM feedback WHERE user_id = $1 RETURNING ARRAY(SELECT p->>'blob' FROM jsonb_array_elements(pictures) p)";
    let rows: Vec<Vec<String>> = qs!(sql, user_id).fetch_all(&mut **tx).await?;
    Ok(rows.into_iter().flatten().collect())
}
