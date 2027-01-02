//! Chats, their members, messages and files. Knows nothing about friends or AI: who may do what is decided by `collab`.
pub mod search;
mod store;

use std::collections::HashMap;

use axum::body::Bytes;
use futures_util::Stream;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::platform::{App, Conn, DAY, Fail, MINUTE, Res, Tx, not_found, now};

pub use store::{Actor, Chat, File, Message, Pref, Sent};

/// Between people; a Bot may be given more.
pub const MAX_TEXT: usize = 8000;
pub const MAX_TEXT_FOR_BOTS: usize = 50_000;
pub const MAX_PEOPLE: usize = 20;
pub const MAX_BOTS: usize = 12;
pub const MAX_FILES: usize = 10;
const RECALL: i64 = 2 * MINUTE;
pub const MAX_REACTIONS: i64 = 20;
const MAX_STICKERS: i64 = 300;
const MOST_SECONDS: i32 = 300;
/// What a recording can be made of.
const AUDIO: [&str; 5] = ["audio/mp4", "audio/webm", "audio/ogg", "audio/mpeg", "audio/wav"];
pub const IMAGES: [&str; 5] = ["image/png", "image/jpeg", "image/gif", "image/webp", "image/avif"];
/// Files that do something when opened.
const REFUSED: &str = " exe msi msix com scr pif bat cmd ps1 psm1 vbs vbe js jse mjs wsf wsh hta cpl dll sys jar apk app dmg pkg deb rpm sh bash \
                       reg lnk url html htm xhtml mht mhtml svg svgz xml ";

// ---- reading

pub async fn of_user(app: &App, user_id: &str) -> Res<Vec<String>> {
    store::chats_of(&app.db, Actor::User, user_id).await
}
pub async fn of_bot(app: &App, bot_id: &str) -> Res<Vec<String>> {
    store::chats_of(&app.db, Actor::Bot, bot_id).await
}
/// Inside a transaction everything is read through it: a second connection could be the one all others wait for.
pub async fn chats_in(tx: &mut Tx, who: (Actor, &str)) -> Res<Vec<String>> {
    store::chats_of(&mut **tx, who.0, who.1).await
}
/// How each of these messages begins.
/// Every chat in this user's list, the ones with the newest message first.
pub async fn listed(conn: &mut Conn, user_id: &str) -> Res<Vec<store::Listed>> {
    store::listed(conn, user_id).await
}
pub async fn first_lines(app: &App, ids: &[String]) -> Res<HashMap<String, String>> {
    store::first_lines(&app.db, ids).await
}
pub async fn newest_first(app: &App, ids: &[String]) -> Res<Vec<String>> {
    store::newest_first(&app.db, ids).await
}
pub async fn share_a_chat(app: &App, a: (Actor, &str), b: (Actor, &str)) -> Res<bool> {
    store::share_a_chat(&app.db, a, b).await
}
pub async fn members(app: &App, chat_id: &str, kind: Actor) -> Res<Vec<String>> {
    store::members(&app.db, chat_id, kind).await
}
pub async fn members_in(tx: &mut Tx, chat_id: &str, kind: Actor) -> Res<Vec<String>> {
    store::members(&mut **tx, chat_id, kind).await
}
pub async fn members_in_conn(conn: &mut Conn, chat_id: &str, kind: Actor) -> Res<Vec<String>> {
    store::members(&mut *conn, chat_id, kind).await
}
pub async fn nicknames(tx: &mut Tx, chat_id: &str) -> Res<HashMap<String, String>> {
    store::nicknames(&mut **tx, chat_id).await
}
pub async fn nicknames_in(conn: &mut Conn, chat_id: &str) -> Res<HashMap<String, String>> {
    store::nicknames(&mut *conn, chat_id).await
}
/// What Bots are there for in this group, where its owner said so.
pub async fn duties(tx: &mut Tx, chat_id: &str) -> Res<HashMap<String, String>> {
    store::duties(&mut **tx, chat_id).await
}
pub async fn duties_in(conn: &mut Conn, chat_id: &str) -> Res<HashMap<String, String>> {
    store::duties(&mut *conn, chat_id).await
}
/// An inner `None` goes back to the name and duty the Bot has everywhere.
pub async fn set_part(tx: &mut Tx, chat_id: &str, bot_id: &str, nickname: Option<Option<&str>>, duty: Option<Option<&str>>) -> Res<()> {
    store::set_part(tx, chat_id, bot_id, nickname, duty).await
}
pub async fn prefs(conn: &mut Conn, user_id: &str, since: i64) -> Res<Vec<Value>> {
    store::prefs(&mut *conn, user_id, since).await
}
pub async fn pref(app: &App, user_id: &str, chat_id: &str) -> Res<Option<Pref>> {
    store::pref(&app.db, user_id, chat_id).await
}
pub async fn pref_in(conn: &mut Conn, user_id: &str, chat_id: &str) -> Res<Option<Pref>> {
    store::pref(conn, user_id, chat_id).await
}
pub async fn get(tx: &mut Tx, chat_id: &str) -> Res<Chat> {
    store::chat(&mut **tx, chat_id).await?.ok_or_else(not_found)
}
pub async fn get_in(conn: &mut Conn, chat_id: &str) -> Res<Chat> {
    store::chat(&mut *conn, chat_id).await?.ok_or_else(not_found)
}
/// Check if this sender already posted a message with `client_id` in this chat.
pub async fn sent_id(tx: &mut Tx, chat_id: &str, sender: &str, client_id: &str) -> Res<Option<(String, i64)>> {
    store::sent_before(tx, chat_id, sender, client_id).await
}
/// The topic of a chat in which this was sent already.
pub async fn topic_with(tx: &mut Tx, parent: &str, sender: &str, client_id: &str) -> Res<Option<String>> {
    store::topic_with(tx, parent, sender, client_id).await
}
pub async fn message_in(tx: &mut Tx, id: &str) -> Res<Option<Message>> {
    store::message(&mut **tx, id).await
}
/// Messages of a chat after one place and up to another, oldest first; at most the last `most`.
pub async fn between(tx: &mut Tx, chat_id: &str, after: i64, upto: i64, most: i64) -> Res<Vec<Message>> {
    store::between(tx, chat_id, after, upto, most).await
}

pub struct Changes {
    pub chat: Chat,
    pub reset: bool,
    pub members: Vec<Value>,
    pub messages: Vec<Value>,
}

/// What changed in a chat after version `since`, for those who see it after place `hidden`. With 0, or after a very long absence:
/// the last `first` messages and `reset`.
pub async fn changes(conn: &mut Conn, chat_id: &str, hidden: i64, since: i64, first: i64) -> Res<Changes> {
    let reset = since == 0 || store::many_changed(&mut *conn, chat_id, since).await?;
    let messages = if reset {
        store::page(&mut *conn, chat_id, hidden, i64::MAX, first).await?
    } else {
        store::changed(&mut *conn, chat_id, since, hidden).await?
    };
    Ok(Changes {
        chat: store::chat(&mut *conn, chat_id).await?.ok_or_else(not_found)?,
        members: store::member_rows(&mut *conn, chat_id, if reset { 0 } else { since }).await?,
        reset,
        messages,
    })
}

/// Earlier messages; with `until`, everything back to that one (to jump to a quoted message). And whether there are more.
pub async fn older(conn: &mut Conn, chat_id: &str, user_id: &str, before: i64, until: Option<i64>) -> Res<(Vec<Value>, bool)> {
    let mine = pref_in(conn, user_id, chat_id).await?.ok_or_else(not_found)?;
    let limit = until.map_or(50, |until| (before - until + 10).clamp(50, 500));
    let rows = store::page(&mut *conn, chat_id, mine.hidden_before_seq, before, limit).await?;
    let more = rows.len() as i64 == limit;
    Ok((rows, more))
}

// ---- for administrators; whoever calls these has asked who it is for

pub async fn all_of(app: &App, user_id: &str) -> Res<Vec<Value>> {
    store::all_of(&app.db, user_id).await
}
pub async fn any_message(conn: &mut Conn, id: &str) -> Res<Option<Message>> {
    store::message(&mut *conn, id).await
}
/// Messages before that one, whoever deleted the chat for themself, and whether there are more.
pub async fn any_page(conn: &mut Conn, chat_id: &str, before: i64) -> Res<(Vec<Value>, bool)> {
    let rows = store::page(&mut *conn, chat_id, 0, before, 50).await?;
    let more = rows.len() == 50;
    Ok((rows, more))
}
pub async fn said_since(app: &App, from: i64) -> Res<i64> {
    store::said_since(&app.db, from).await
}
pub async fn per_user(app: &App) -> Res<Vec<(String, i64, i64, i64, i64)>> {
    store::per_user(&app.db).await
}

/// The chat, when this user is in it.
pub async fn open_for(tx: &mut Tx, user_id: &str, chat_id: &str) -> Res<Chat> {
    pref_in(tx, user_id, chat_id).await?.ok_or_else(not_found)?;
    get(tx, chat_id).await
}

/// A message this user can see.
pub async fn readable(app: &App, user_id: &str, message_id: &str) -> Res<Message> {
    let row = store::message(&app.db, message_id).await?.ok_or_else(not_found)?;
    let mine = pref(app, user_id, &row.chat_id).await?.ok_or_else(not_found)?;
    if row.seq <= mine.hidden_before_seq || row.recalled || row.sender_kind == "system" {
        return Err(not_found());
    }
    Ok(row)
}

// ---- chats and groups (users are locked before chats, see Tx)

fn direct_key(a: &str, b: &str) -> String {
    if a < b { format!("{a}:{b}") } else { format!("{b}:{a}") }
}

/// The one chat of a user and another user or a Bot, made when it does not exist yet. The users are locked by the caller,
/// so of two calls at once the second waits and finds the chat.
pub async fn open_direct(tx: &mut Tx, user_id: &str, other: (Actor, &str)) -> Res<String> {
    let key = direct_key(user_id, other.1);
    if let Some(id) = store::direct(tx, &key).await? {
        return Ok(id);
    }
    let id = store::add_chat(tx, "direct", None, None, Some(&key)).await?;
    store::add_member(tx, &id, Actor::User, user_id, None, 0).await?;
    store::add_member(tx, &id, other.0, other.1, None, 0).await?;
    Ok(id)
}

pub async fn direct_of(tx: &mut Tx, a: &str, b: &str) -> Res<Option<String>> {
    store::direct(tx, &direct_key(a, b)).await
}

/// A chat with the Bot of a friend, until then. It is quiet: whoever is in it looks at it.
pub async fn add_guest_chat(tx: &mut Tx, user_id: &str, bot_id: &str, until: i64) -> Res<String> {
    let id = store::add_guest_chat(tx, until).await?;
    store::add_member(tx, &id, Actor::User, user_id, None, 0).await?;
    store::add_member(tx, &id, Actor::Bot, bot_id, None, 0).await?;
    store::set_flags(tx, user_id, &id, Some(true), None).await?;
    Ok(id)
}
pub async fn guest_chat(tx: &mut Tx, user_id: &str, bot_id: &str) -> Res<Option<String>> {
    store::guest_chat(tx, user_id, bot_id).await
}
pub async fn keep_guest_chat(tx: &mut Tx, id: &str, until: i64) -> Res<()> {
    store::keep_guest_chat(tx, id, until).await
}
/// Where somebody said something for the owner of the Bot, and has been silent since.
pub async fn untold(app: &App, silent_since: i64) -> Res<Vec<String>> {
    store::untold(&app.db, silent_since).await
}
/// Everything in it counts as told now. Returns up to where it was before; none: somebody else has just told it.
pub async fn tell_guest_chat(tx: &mut Tx, chat: &Chat) -> Res<Option<i64>> {
    store::tell_guest_chat(tx, &chat.id, chat.last_seq).await
}
pub async fn written_since(tx: &mut Tx, chat_id: &str, user_id: &str, since: i64) -> Res<i64> {
    store::written_since(tx, chat_id, user_id, since).await
}
pub async fn end_guest_chat(tx: &mut Tx, id: &str) -> Res<()> {
    store::end_guest_chat(tx, id).await
}
pub async fn ended_guest_chats(app: &App) -> Res<Vec<String>> {
    store::ended_guest_chats(&app.db).await
}

/// A topic of the chat `parent` between a user and a Bot, empty or as a branch from a message.
pub async fn add_topic(tx: &mut Tx, user_id: &str, bot_id: &str, parent: &str, from: Option<(&str, i64)>) -> Res<String> {
    let id = store::add_topic(tx, parent, from).await?;
    store::add_member(tx, &id, Actor::User, user_id, None, 0).await?;
    store::add_member(tx, &id, Actor::Bot, bot_id, None, 0).await?;
    Ok(id)
}
pub async fn topics_of(tx: &mut Tx, parent: &str) -> Res<Vec<String>> {
    store::topics_of(tx, parent).await
}
/// A topic in which nothing was said yet.
pub async fn unused_topic(tx: &mut Tx, parent: &str) -> Res<Option<String>> {
    store::unused_topic(tx, parent).await
}
pub async fn deleted_topics(app: &App) -> Res<Vec<String>> {
    store::deleted_topics(&app.db).await
}
pub async fn erase_topic(tx: &mut Tx, topic: &Chat) -> Res<Vec<String>> {
    store::leave_kept(tx, &topic.id, topic.home()).await?;
    store::erase(tx, &topic.id).await
}
pub async fn set_title(tx: &mut Tx, chat_id: &str, title: &str) -> Res<()> {
    store::set_title(tx, chat_id, title).await
}
pub async fn clear(tx: &mut Tx, user_id: &str, chat_id: &str) -> Res<()> {
    store::clear(tx, user_id, chat_id).await
}
pub async fn set_own_title(tx: &mut Tx, chat_id: &str, title: &str, by: &str) -> Res<()> {
    store::set_own_title(tx, chat_id, title, by).await
}
/// Nothing in it is new to this user.
pub async fn read_all(tx: &mut Tx, user_id: &str, chat_id: &str) -> Res<()> {
    let upto = get(tx, chat_id).await?.last_seq;
    store::read_up_to(tx, user_id, chat_id, upto).await
}

/// A line in the middle of a chat: who did what.
pub async fn add_event(tx: &mut Tx, chat_id: &str, event: &str, by: &str, who: &[String], text: &str) -> Res<()> {
    add_line(tx, chat_id, json!({"kind": "event", "event": event, "by": by, "who": who, "text": text})).await?;
    Ok(())
}
pub async fn add_line(tx: &mut Tx, chat_id: &str, part: Value) -> Res<String> {
    Ok(store::add_message(tx, chat_id, "system", None, &json!([part]), None, None).await?.0)
}

pub struct Joining<'a> {
    pub kind: Actor,
    pub id: &'a str,
    pub nickname: Option<String>,
}

fn check_size(people: usize, bots: usize) -> Res<()> {
    if people > MAX_PEOPLE {
        return Err(Fail::new(400, "group_full", format!("一个群最多 {MAX_PEOPLE} 个人")));
    }
    if bots > MAX_BOTS {
        return Err(Fail::new(400, "group_full", format!("一个群最多 {MAX_BOTS} 个 Bot")));
    }
    Ok(())
}

/// The owner and all users that join are locked by the caller.
pub async fn create_group(tx: &mut Tx, owner_id: &str, title: &str, joining: &[Joining<'_>]) -> Res<String> {
    let bots = joining.iter().filter(|j| j.kind == Actor::Bot).count();
    check_size(joining.len() - bots + 1, bots)?;
    let id = store::add_chat(tx, "group", Some(title), Some(owner_id), None).await?;
    store::add_member(tx, &id, Actor::User, owner_id, None, 0).await?;
    for j in joining {
        store::add_member(tx, &id, j.kind, j.id, j.nickname.as_deref(), 0).await?;
    }
    let who: Vec<String> = joining.iter().map(|j| j.id.to_owned()).collect();
    add_event(tx, &id, "created", owner_id, &who, "").await?;
    store::read_up_to(tx, owner_id, &id, 1).await?;
    Ok(id)
}

pub async fn group_for(tx: &mut Tx, user_id: &str, chat_id: &str, owner_only: bool) -> Res<Chat> {
    let chat = open_for(tx, user_id, chat_id).await?;
    if chat.kind != "group" {
        return Err(not_found());
    }
    if owner_only && chat.owner_id.as_deref() != Some(user_id) {
        return Err(Fail::new(403, "owner_only", "仅群主可执行此操作"));
    }
    Ok(chat)
}

pub async fn rename_group(tx: &mut Tx, by: &str, chat_id: &str, title: &str) -> Res<()> {
    store::set_title(tx, chat_id, title).await?;
    add_event(tx, chat_id, "renamed", by, &[], title).await
}

/// Newcomers see what is said from now on. Users and the chat are locked by the caller.
pub async fn add_to_group(tx: &mut Tx, by: &str, chat: &Chat, joining: &[Joining<'_>]) -> Res<()> {
    let people = members_in(tx, &chat.id, Actor::User).await?;
    let bots = members_in(tx, &chat.id, Actor::Bot).await?;
    let new: Vec<_> = joining.iter().filter(|j| !people.iter().chain(&bots).any(|id| id == j.id)).collect();
    if new.is_empty() {
        return Ok(());
    }
    let new_bots = new.iter().filter(|j| j.kind == Actor::Bot).count();
    check_size(people.len() + new.len() - new_bots, bots.len() + new_bots)?;
    for j in &new {
        store::add_member(tx, &chat.id, j.kind, j.id, j.nickname.as_deref(), chat.last_seq).await?;
    }
    let who: Vec<String> = new.iter().map(|j| j.id.to_owned()).collect();
    add_event(tx, &chat.id, "added", by, &who, "").await
}

pub async fn drop_member(tx: &mut Tx, by: &str, chat_id: &str, who: (Actor, &str)) -> Res<()> {
    store::drop_member(tx, chat_id, who.0, who.1).await?;
    add_event(tx, chat_id, if by == who.1 { "left" } else { "removed" }, by, &[who.1.to_owned()], "").await
}

/// Nobody is in it any more. Its members are locked by the caller.
pub async fn dissolve(tx: &mut Tx, chat_id: &str) -> Res<()> {
    for kind in [Actor::User, Actor::Bot] {
        for id in members_in(tx, chat_id, kind).await? {
            store::drop_member(tx, chat_id, kind, &id).await?;
        }
    }
    Ok(())
}

pub async fn set_owner(tx: &mut Tx, chat_id: &str, user_id: &str) -> Res<()> {
    store::set_owner(tx, chat_id, user_id).await
}

/// The name or picture of this member changed: everyone in the chat reads it again.
pub async fn touch_member(tx: &mut Tx, chat_id: &str, who: (Actor, &str)) -> Res<()> {
    store::touch_member(tx, chat_id, who.0, who.1).await
}

// ---- messages

pub struct Post<'a> {
    pub text: &'a str,
    pub files: &'a [String],
    /// Users and Bots, for the page to mark.
    pub mentions: &'a [String],
    pub reply_to: Option<&'a str>,
    pub client_id: &'a str,
}
pub struct Posted {
    pub id: String,
    pub seq: i64,
    /// The same client_id was used before: nothing was written now.
    pub repeated: bool,
}

async fn sent_before(tx: &mut Tx, chat_id: &str, sender: &str, client_id: &str) -> Res<Option<Posted>> {
    tx.chat(chat_id).await?;
    Ok(store::sent_before(tx, chat_id, sender, client_id).await?.map(|(id, seq)| Posted { id, seq, repeated: true }))
}

/// Write a message. Sending the same client_id again returns the first one. `notice` are the users among the mentions.
pub async fn post(tx: &mut Tx, chat_id: &str, sender: &str, post: &Post<'_>, notice: &[String]) -> Res<Posted> {
    if let Some(before) = sent_before(tx, chat_id, sender, post.client_id).await? {
        return Ok(before);
    }
    if let Some(quoted) = post.reply_to {
        let quoted = store::message(&mut **tx, quoted).await?;
        quoted.filter(|m| m.chat_id == chat_id && m.sender_kind != "system").ok_or_else(not_found)?;
    }
    let mut parts = Vec::new();
    let text = post.text.trim_matches('\n');
    if !text.trim().is_empty() {
        let mut part = json!({"kind": "text", "text": text});
        if !post.mentions.is_empty() {
            part["mentions"] = json!(post.mentions);
        }
        parts.push(part);
    }
    let mut wanted: Vec<String> = Vec::new();
    for id in post.files {
        if !wanted.contains(id) {
            wanted.push(id.clone());
        }
    }
    let mut files = store::waiting_files(tx, &wanted, chat_id, sender).await?;
    if files.len() != wanted.len() {
        return Err(Fail::new(400, "file_missing", "附件已失效，请重新选择"));
    }
    files.sort_by_key(|f| wanted.iter().position(|id| f["id"] == id.as_str()));
    parts.extend(files);
    if parts.is_empty() {
        return Err(Fail::new(400, "empty", "消息为空"));
    }
    let (id, seq) =
        store::add_message(tx, chat_id, "user", Some(sender), &Value::Array(parts), post.reply_to, Some(post.client_id)).await?;
    store::attach(tx, &wanted, &id).await?;
    store::read_up_to(tx, sender, chat_id, seq).await?;
    for user in notice {
        store::set_mention(tx, user, chat_id, seq).await?;
    }
    Ok(Posted { id, seq, repeated: false })
}

/// What a message consists of; messages that were passed on together are looked into.
pub fn leaves_mut(parts: &mut Value) -> Vec<&mut Value> {
    let mut out = Vec::new();
    for part in parts.as_array_mut().into_iter().flatten() {
        if part["kind"] == "record" {
            out.extend(part["items"].as_array_mut().into_iter().flatten().flat_map(|item| leaves_mut(&mut item["parts"])));
        } else {
            out.push(part);
        }
    }
    out
}
pub fn files_in(parts: &Value) -> Vec<&Value> {
    let mut out = Vec::new();
    for part in parts.as_array().into_iter().flatten() {
        match part["kind"].as_str() {
            Some("record") => out.extend(part["items"].as_array().into_iter().flatten().flat_map(|item| files_in(&item["parts"]))),
            Some("file") => out.push(part),
            _ => {}
        }
    }
    out
}

/// Forward: the same words and files, as a new message of the one who forwards it.
pub async fn post_copy(tx: &mut Tx, chat_id: &str, sender: &str, parts: &Value, client_id: &str) -> Res<Posted> {
    if let Some(before) = sent_before(tx, chat_id, sender, client_id).await? {
        return Ok(before);
    }
    let (mut out, mut copied) = (parts.clone(), Vec::new());
    for part in leaves_mut(&mut out) {
        if part["kind"] == "file" {
            // It is gone when the message was recalled in this very moment.
            let id = store::copy_file(tx, part["id"].as_str().unwrap_or_default(), chat_id, sender).await?.ok_or_else(not_found)?;
            part["id"] = id.as_str().into();
            copied.push(id);
        }
        if let Some(part) = part.as_object_mut() {
            part.remove("mentions");
        }
    }
    let posted = post_once(tx, chat_id, sender, &out, client_id).await?;
    store::attach(tx, &copied, &posted.id).await?;
    Ok(posted)
}
/// A message of a person that fan put together. Sending it again changes nothing.
pub async fn post_once(tx: &mut Tx, chat_id: &str, sender: &str, parts: &Value, client_id: &str) -> Res<Posted> {
    if let Some(before) = sent_before(tx, chat_id, sender, client_id).await? {
        return Ok(before);
    }
    let (id, seq) = store::add_message(tx, chat_id, "user", Some(sender), parts, None, Some(client_id)).await?;
    store::read_up_to(tx, sender, chat_id, seq).await?;
    Ok(Posted { id, seq, repeated: false })
}

/// A message that nobody typed: a card, or the place of an answer that is only beginning.
pub async fn post_as(tx: &mut Tx, chat_id: &str, sender: (Actor, &str), parts: &Value, reply_to: Option<&str>) -> Res<(String, i64)> {
    store::add_message(tx, chat_id, sender.0.as_str(), Some(sender.1), parts, reply_to, None).await
}
pub async fn set_parts(tx: &mut Tx, chat_id: &str, message_id: &str, parts: &Value) -> Res<()> {
    store::set_parts(tx, chat_id, message_id, parts).await
}

/// The files that belonged only to this message are returned: delete them after the commit.
pub async fn recall(tx: &mut Tx, user_id: &str, row: &Message, any_time: bool) -> Res<Vec<String>> {
    if row.sender_id.as_deref() != Some(user_id) {
        return Err(not_found());
    }
    if !any_time && row.created_at < now() - RECALL {
        return Err(Fail::new(400, "too_late", "发出超过 2 分钟，不能撤回了"));
    }
    store::recall(tx, &row.id, &row.chat_id).await?;
    store::drop_files(tx, &row.id).await
}

/// It belongs to the message: nothing new is said, no Bot is asked and nobody is told. The chat is locked by the caller.
pub async fn react(tx: &mut Tx, row: &Message, user_id: &str, emoji: &str, on: bool) -> Res<()> {
    // Any emoji, also one made of several, but no words.
    let fits = emoji.chars().count() <= 12
        && !emoji.is_ascii()
        && !emoji.chars().any(|c| c.is_alphabetic() || c.is_whitespace() || c.is_control());
    if !fits {
        return Err(Fail::new(422, "invalid", "只能用表情回应"));
    }
    if on && store::other_reactions(tx, &row.id, emoji).await? >= MAX_REACTIONS {
        return Err(Fail::new(400, "too_many", "该消息的表情已达上限"));
    }
    store::react(tx, row, user_id, emoji, on).await
}

/// Something this user has already scrolled past is finished only now.
pub async fn mark_news(tx: &mut Tx, user_id: &str, chat_id: &str) -> Res<()> {
    store::mark_news(tx, user_id, chat_id).await
}

#[derive(Default)]
pub struct PrefChange {
    pub read_seq: Option<i64>,
    pub muted: Option<bool>,
    pub pinned: Option<bool>,
    /// Undo of `hide`: show what was said after this place again.
    pub hidden_before_seq: Option<i64>,
    /// How the plugins beside this chat are laid out for this user.
    pub desk: Option<Vec<Tile>>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Tile {
    pub id: String,
    pub size: TileSize,
}
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TileSize {
    Icon,
    Small,
    Wide,
    Large,
}

pub async fn set_prefs(app: &App, user_id: &str, chat_id: &str, change: PrefChange) -> Res<()> {
    let mut tx = Tx::begin(&app.db).await?;
    tx.user(user_id).await?;
    let chat = open_for(&mut tx, user_id, chat_id).await?;
    if let Some(seq) = change.read_seq {
        store::read_up_to(&mut tx, user_id, chat_id, seq.min(chat.last_seq)).await?;
    }
    if change.muted.is_some() || change.pinned.is_some() {
        store::set_flags(&mut tx, user_id, chat_id, change.muted, change.pinned).await?;
    }
    if let Some(desk) = change.desk {
        // Those that were removed may still be in it; more than that is no layout.
        if desk.len() > 100 || desk.iter().any(|t| t.id.len() > 40) {
            return Err(Fail::new(422, "invalid", "插件过多，无法保存布局"));
        }
        store::set_desk(&mut tx, user_id, chat_id, &json!(desk)).await?;
    }
    if let Some(before) = change.hidden_before_seq {
        store::unhide(&mut tx, user_id, chat_id, before).await?;
    }
    tx.commit().await
}

/// The pinned chats of this user, in the order they were dragged to.
pub async fn pin(app: &App, user_id: &str, chats: &[String]) -> Res<()> {
    let mut tx = Tx::begin(&app.db).await?;
    store::pin(&mut tx, user_id, chats).await?;
    tx.commit().await
}

/// Delete a chat for this user only: it leaves the list until something new is said.
pub async fn hide(app: &App, user_id: &str, chat_id: &str) -> Res<()> {
    let mut tx = Tx::begin(&app.db).await?;
    tx.user(user_id).await?;
    let chat = open_for(&mut tx, user_id, chat_id).await?;
    store::hide(&mut tx, user_id, chat_id, chat.last_seq).await?;
    tx.commit().await
}

// ---- files

pub struct Upload<'a> {
    pub chat_id: &'a str,
    pub name: &'a str,
    pub mime: &'a str,
    pub width: Option<i32>,
    pub height: Option<i32>,
    /// How long it is, when it is a recording.
    pub seconds: Option<i32>,
}

fn fair_name(name: &str) -> Res<String> {
    let name = name.replace('\\', "/");
    let name: String = name.rsplit('/').next().unwrap_or_default().trim().chars().filter(|c| !c.is_control()).take(200).collect();
    let name = if name.is_empty() { "文件".to_owned() } else { name };
    if name.rsplit_once('.').is_some_and(|(_, ending)| REFUSED.contains(&format!(" {} ", ending.trim().to_lowercase()))) {
        return Err(Fail::new(400, "file_refused", "不能发送程序、脚本和网页文件，可以先压缩再发"));
    }
    Ok(name)
}

/// A file on the computer of a Bot, which it has a copy of under the name `held`.
pub struct Held<'a> {
    pub machine_id: &'a str,
    pub held: &'a str,
    pub name: &'a str,
    pub mime: &'a str,
    pub size: i64,
    pub sha256: &'a str,
    pub width: Option<i32>,
    pub height: Option<i32>,
    /// A small picture of it, or empty.
    pub blob: &'a str,
}
const MOST_HELD: i64 = 200 << 20;
const MOST_SENT: i64 = 10;
/// Puts it to the message the Bot is writing. Returns the name it is shown with.
pub async fn send_held(tx: &mut Tx, message_id: &str, owner_id: &str, file: Held<'_>) -> Res<String> {
    let hex = |text: &str, long: usize| text.len() == long && text.bytes().all(|b| b.is_ascii_hexdigit());
    if !(1..=MOST_HELD).contains(&file.size) || !hex(file.sha256, 64) || !file.held.strip_prefix("s_").is_some_and(|id| hex(id, 32)) {
        return Err(Fail::new(400, "invalid", "文件无效或超过 200 MB"));
    }
    let name = fair_name(file.name)?;
    let picture = IMAGES.contains(&file.mime) && !file.blob.is_empty();
    let mime = if picture || file.mime == "application/pdf" { file.mime } else { "application/octet-stream" };
    let message = store::message(&mut **tx, message_id).await?.filter(|m| !m.recalled).ok_or_else(not_found)?;
    if !store::add_held(tx, &message, owner_id, &Held { name: &name, mime, ..file }, MOST_SENT).await? {
        return Err(Fail::new(400, "too_many", format!("一条消息最多带 {MOST_SENT} 个文件")));
    }
    Ok(name)
}
pub async fn sent_in(tx: &mut Tx, message_id: &str) -> Res<Vec<Value>> {
    store::sent_in(tx, message_id).await
}
pub async fn has_component_card(tx: &mut Tx, user_id: &str, component_id: &str) -> Res<bool> {
    store::has_component_card(tx, user_id, component_id).await
}
/// The copies that computer has to keep.
pub async fn held_on(app: &App, machine_id: &str) -> Res<Vec<String>> {
    store::held_on(&app.db, machine_id).await
}

fn bare(mime: &str) -> &str {
    mime.split(';').next().unwrap_or_default().trim()
}
/// The kind of a recording, or `None` when it is something else.
pub fn audio(mime: &str) -> Option<&str> {
    Some(bare(mime)).filter(|m| AUDIO.contains(m))
}

pub async fn upload<E>(app: &App, user_id: &str, file: Upload<'_>, body: impl Stream<Item = Result<Bytes, E>> + Unpin) -> Res<Value> {
    pref(app, user_id, file.chat_id).await?.ok_or_else(not_found)?;
    let name = fair_name(file.name)?;
    let bare = bare(file.mime);
    let image = IMAGES.contains(&bare);
    let seconds = file.seconds.filter(|_| audio(bare).is_some());
    if seconds.is_some_and(|s| s < 1) {
        return Err(Fail::new(400, "invalid", "语音长度无效"));
    }
    if seconds.is_some_and(|s| s > MOST_SECONDS) {
        return Err(Fail::new(400, "voice_too_long", "语音最长 5 分钟"));
    }
    let mime = if image || seconds.is_some() || bare == "application/pdf" { bare } else { "application/octet-stream" };
    let saved = app.files.save(body, if image { 10 << 20 } else { 20 << 20 }).await?;
    store::add_file(&app.db, &Upload { name: &name, mime, seconds, ..file }, user_id, &saved).await
}

pub async fn readable_file(app: &App, user_id: &str, id: &str) -> Res<File> {
    let file = store::file(&app.db, id).await?.ok_or_else(not_found)?;
    let mine = pref(app, user_id, &file.chat_id).await?.ok_or_else(not_found)?;
    let allowed = match file.seq {
        _ if file.kept => true,
        Some(seq) => seq > mine.hidden_before_seq,
        None => file.owner_id == user_id,
    };
    if allowed { Ok(file) } else { Err(not_found()) }
}
/// Without a check: the caller knows that this file may be read.
pub async fn file(app: &App, id: &str) -> Res<File> {
    store::file(&app.db, id).await?.ok_or_else(not_found)
}
/// The same within a transaction, or `None`.
pub async fn file_in(tx: &mut Tx, id: &str) -> Res<Option<File>> {
    store::file(&mut **tx, id).await
}
/// Files sent after one place and before another, the newest first; `words` all have to be in the name.
pub async fn files_between(tx: &mut Tx, chat_id: &str, after: i64, before: i64, words: &[String], most: i64) -> Res<Vec<Sent>> {
    store::files_between(tx, chat_id, after, before, words, most).await
}
pub async fn own_voices(app: &App, user_id: &str, ids: &[String]) -> Res<Vec<File>> {
    store::own_voices(&app.db, user_id, ids).await
}
/// What is said in a recording, for everybody in the chat.
pub async fn write_down(tx: &mut Tx, file: &File, text: &str) -> Res<String> {
    store::write_down(tx, file, text).await
}
pub async fn files_of(tx: &mut Tx, message_id: &str) -> Res<Vec<File>> {
    store::files_of(tx, message_id).await
}

/// Pictures shown in the sidebar: everybody in the chat sees them, and they stay when no message has them. Only those of the chat
/// that this user could see are taken; returns how many that were.
pub async fn keep_files(tx: &mut Tx, chat_id: &str, user_id: &str, ids: &[String]) -> Res<usize> {
    store::keep_files(tx, chat_id, user_id, ids).await
}
pub async fn release_files(tx: &mut Tx, ids: &[String]) -> Res<()> {
    store::release_files(tx, ids).await
}

// ---- stickers: pictures a person keeps to send them again

pub async fn stickers(app: &App, user_id: &str) -> Res<Vec<Value>> {
    store::stickers(&app.db, user_id).await
}
pub async fn add_sticker(app: &App, user_id: &str, file_id: &str) -> Res<()> {
    let file = readable_file(app, user_id, file_id).await?;
    if !IMAGES.contains(&file.mime.as_str()) || file.size > 5 << 20 {
        return Err(Fail::new(400, "bad_image", "只能收藏 5 MB 以内的图片"));
    }
    if file.held.is_some() {
        return Err(Fail::new(400, "bad_image", "请先保存图片，再从相册添加"));
    }
    if store::add_sticker(&app.db, user_id, file_id, MAX_STICKERS).await? {
        Ok(())
    } else {
        Err(Fail::new(400, "too_many", format!("最多收藏 {MAX_STICKERS} 个表情")))
    }
}
pub async fn sticker(app: &App, user_id: &str, id: &str) -> Res<(String, String)> {
    store::sticker(&app.db, user_id, id).await?.ok_or_else(not_found)
}
pub async fn drop_sticker(app: &App, user_id: &str, id: &str) -> Res<()> {
    let mut tx = Tx::begin(&app.db).await?;
    let unused = store::drop_sticker(&mut tx, user_id, id).await?;
    tx.commit().await?;
    app.files.delete(&unused).await;
    Ok(())
}
/// Put it into a chat like a file that was just chosen.
pub async fn use_sticker(app: &App, user_id: &str, id: &str, chat_id: &str) -> Res<Value> {
    pref(app, user_id, chat_id).await?.ok_or_else(not_found)?;
    store::use_sticker(&app.db, user_id, id, chat_id).await?.ok_or_else(not_found)
}
/// Nobody is left who could read this chat: what was said in it goes. Returns the contents of files nobody uses any more.
pub async fn erase(tx: &mut Tx, chat_id: &str) -> Res<Vec<String>> {
    store::erase(tx, chat_id).await
}

pub async fn tidy(app: &App) -> Res<()> {
    let mut tx = Tx::begin(&app.db).await?;
    let unused = store::drop_unsent(&mut tx, now() - DAY).await?;
    tx.commit().await?;
    app.files.delete(&unused).await;
    Ok(())
}
