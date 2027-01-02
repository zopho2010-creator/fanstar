use std::collections::{HashMap, HashSet};

use serde_json::Value;
use sqlx::{AssertSqlSafe, FromRow, PgExecutor};

use super::Upload;
use crate::platform::{Db, Res, Tx, files::Saved, new_id, not_found, now, q, qa, qs};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Actor {
    User,
    Bot,
}
impl Actor {
    pub fn as_str(self) -> &'static str {
        if self == Self::User { "user" } else { "bot" }
    }
}

#[derive(Debug, Clone, FromRow)]
pub struct Chat {
    pub id: String,
    pub kind: String,
    pub title: Option<String>,
    pub owner_id: Option<String>,
    pub direct_key: Option<String>,
    pub last_seq: i64,
    /// Set in a topic: the chat with the Bot it was opened from.
    pub parent_id: Option<String>,
    /// Set in a branch: the chat it came out of, and the last message that came along.
    pub from_chat: Option<String>,
    pub from_seq: Option<i64>,
    /// Set when a friend of its owner talks to the Bot for a while: when that is over.
    pub guest_until: Option<i64>,
    /// Where the title comes from, unless somebody wrote it.
    pub title_by: Option<String>,
}
impl Chat {
    /// What a notice puts beside the name of the Bot: its first chat goes by that name alone.
    pub fn heading(&self) -> Option<&str> {
        self.title.as_deref().filter(|_| self.kind == "group" || self.parent_id.is_some())
    }
    /// The chat that holds what all topics share, such as the plugins.
    pub fn home(&self) -> &str {
        self.parent_id.as_deref().unwrap_or(&self.id)
    }
}
#[derive(Debug, Clone, FromRow)]
pub struct Pref {
    pub read_seq: i64,
    pub hidden_before_seq: i64,
    pub muted: bool,
}
#[derive(Debug, Clone, FromRow)]
pub struct Message {
    pub id: String,
    pub chat_id: String,
    pub seq: i64,
    pub sender_kind: String,
    pub sender_id: Option<String>,
    pub reply_to: Option<String>,
    pub parts: Value,
    pub created_at: i64,
    pub recalled: bool,
}
#[derive(Debug, Clone, FromRow)]
pub struct File {
    pub id: String,
    pub chat_id: String,
    pub owner_id: String,
    pub message_id: Option<String>,
    pub blob: String,
    pub name: String,
    pub mime: String,
    pub size: i64,
    pub sha256: String,
    pub kept: bool,
    /// How long it is, when it is a recording, and what is said in it, once that was written down.
    pub seconds: Option<i32>,
    pub text: Option<String>,
    /// The computer that has it, and its name there. Then `blob` is only a small picture of it, or empty.
    pub machine_id: Option<String>,
    pub held: Option<String>,
    pub seq: Option<i64>,
}

const MESSAGE: &str =
    "SELECT id, chat_id, seq, sender_kind, sender_id, reply_to, parts, created_at, recalled_at IS NOT NULL AS recalled FROM messages ";
/// A message as pages get it, with just enough of a quoted one to recognise it.
const SHOWN: &str = "SELECT jsonb_strip_nulls(jsonb_build_object('id', m.id, 'seq', m.seq, 'sender_kind', m.sender_kind, 'sender_id', m.sender_id, \
    'parts', m.parts, 'reactions', (SELECT jsonb_agg(jsonb_build_object('emoji', emoji, 'users', users) ORDER BY first) FROM \
    (SELECT emoji, jsonb_agg(user_id ORDER BY created_at) AS users, min(created_at) AS first FROM reactions WHERE message_id = m.id GROUP BY emoji) r), \
    'client_id', m.client_id, 'created_at', m.created_at, 'recalled', m.recalled_at IS NOT NULL, \
    'quote', CASE WHEN q.id IS NULL THEN NULL ELSE jsonb_build_object('id', q.id, 'seq', q.seq, 'sender_kind', q.sender_kind, 'sender_id', q.sender_id, \
    'recalled', q.recalled_at IS NOT NULL, 'part', CASE WHEN q.parts->0->>'kind' = 'text' \
    THEN jsonb_build_object('kind', 'text', 'text', left(q.parts->0->>'text', 200)) WHEN q.parts->0->>'kind' = 'record' \
    THEN q.parts->0 || '{\"items\": []}' ELSE q.parts->0 END) END)) \
    FROM messages m LEFT JOIN messages q ON q.id = m.reply_to ";

fn sql(start: &str, rest: &str) -> AssertSqlSafe<String> {
    AssertSqlSafe(format!("{start}{rest}"))
}

// ---- chats and members

pub async fn chat(db: impl PgExecutor<'_>, id: &str) -> Res<Option<Chat>> {
    Ok(qa!(
        "SELECT id, kind, title, owner_id, direct_key, last_seq, parent_id, from_chat, from_seq, guest_until, title_by FROM chats WHERE id = $1",
        id
    )
    .fetch_optional(db)
    .await?)
}
pub async fn direct(tx: &mut Tx, key: &str) -> Res<Option<String>> {
    Ok(qs!("SELECT id FROM chats WHERE direct_key = $1", key).fetch_optional(&mut **tx).await?)
}
pub async fn add_chat(tx: &mut Tx, kind: &str, title: Option<&str>, owner_id: Option<&str>, direct_key: Option<&str>) -> Res<String> {
    let id = new_id("c");
    let rev = tx.chat(&id).await?;
    let sql = "INSERT INTO chats (id, kind, title, owner_id, direct_key, created_at, rev) VALUES ($1,$2,$3,$4,$5,$6,$7)";
    q!(sql, &id, kind, title, owner_id, direct_key, now(), rev).execute(&mut **tx).await?;
    Ok(id)
}
/// Its id comes before those of all other chats, so whoever has locked a topic may still lock the chat it belongs to (see `Tx`).
pub async fn add_topic(tx: &mut Tx, parent: &str, from: Option<(&str, i64)>) -> Res<String> {
    let id = new_id("c0");
    let rev = tx.chat(&id).await?;
    let sql = "INSERT INTO chats (id, kind, parent_id, from_chat, from_seq, created_at, rev) VALUES ($1,'direct',$2,$3,$4,$5,$6)";
    q!(sql, &id, parent, from.map(|f| f.0), from.map(|f| f.1), now(), rev).execute(&mut **tx).await?;
    Ok(id)
}
pub async fn add_guest_chat(tx: &mut Tx, until: i64) -> Res<String> {
    let id = add_chat(tx, "direct", None, None, None).await?;
    q!("UPDATE chats SET guest_until = $2 WHERE id = $1", &id, until).execute(&mut **tx).await?;
    Ok(id)
}
/// The one of this person with this Bot that is not over.
pub async fn guest_chat(tx: &mut Tx, user_id: &str, bot_id: &str) -> Res<Option<String>> {
    let sql = "SELECT c.id FROM chats c JOIN chat_members u ON u.chat_id = c.id AND u.actor_kind = 'user' AND u.actor_id = $1 AND u.left_at IS NULL \
               JOIN chat_members b ON b.chat_id = c.id AND b.actor_kind = 'bot' AND b.actor_id = $2 AND b.left_at IS NULL \
               WHERE c.guest_until > $3 ORDER BY c.id LIMIT 1";
    Ok(qs!(sql, user_id, bot_id, now()).fetch_optional(&mut **tx).await?)
}
pub async fn keep_guest_chat(tx: &mut Tx, id: &str, until: i64) -> Res<()> {
    let rev = tx.chat(id).await?;
    q!("UPDATE chats SET guest_until = $2, rev = $3 WHERE id = $1", id, until, rev).execute(&mut **tx).await?;
    Ok(())
}
/// Those in which the guest said something its owner has not been told, and nobody anything since then.
pub async fn untold(db: &Db, silent_since: i64) -> Res<Vec<String>> {
    let sql = format!(
        "SELECT c.id FROM chats c WHERE c.guest_until IS NOT NULL AND c.erased_at IS NULL AND c.last_seq > c.told_seq AND {THERE} \
         AND EXISTS (SELECT 1 FROM messages m WHERE m.chat_id = c.id AND m.seq > c.told_seq AND m.sender_kind = 'user') \
         AND NOT EXISTS (SELECT 1 FROM messages m WHERE m.chat_id = c.id AND m.seq > c.told_seq AND m.created_at > $1) ORDER BY c.id LIMIT 100"
    );
    Ok(qs!(AssertSqlSafe(sql), silent_since).fetch_all(db).await?)
}
/// Up to where it had been told, unless somebody else tells it right now.
pub async fn tell_guest_chat(tx: &mut Tx, id: &str, upto: i64) -> Res<Option<i64>> {
    let sql = "UPDATE chats c SET told_seq = $2 FROM (SELECT id, told_seq FROM chats WHERE id = $1 FOR UPDATE) old \
               WHERE c.id = old.id AND old.told_seq < $2 RETURNING old.told_seq";
    Ok(qs!(sql, id, upto).fetch_optional(&mut **tx).await?)
}
pub async fn written_since(tx: &mut Tx, chat_id: &str, user_id: &str, since: i64) -> Res<i64> {
    let sql = "SELECT count(*) FROM messages WHERE chat_id = $1 AND sender_kind = 'user' AND sender_id = $2 AND created_at > $3";
    Ok(qs!(sql, chat_id, user_id, since).fetch_one(&mut **tx).await?)
}
pub async fn end_guest_chat(tx: &mut Tx, id: &str) -> Res<()> {
    let rev = tx.chat(id).await?;
    q!("UPDATE chats SET guest_until = least(guest_until, $2), rev = $3 WHERE id = $1", id, now(), rev).execute(&mut **tx).await?;
    Ok(())
}
pub async fn ended_guest_chats(db: &Db) -> Res<Vec<String>> {
    let sql = format!("SELECT c.id FROM chats c WHERE c.guest_until <= $1 AND c.erased_at IS NULL AND {THERE} ORDER BY c.id LIMIT 100");
    Ok(qs!(AssertSqlSafe(sql), now()).fetch_all(db).await?)
}
const THERE: &str = "EXISTS (SELECT 1 FROM chat_members m WHERE m.chat_id = c.id AND m.left_at IS NULL)";
pub async fn topics_of(tx: &mut Tx, parent: &str) -> Res<Vec<String>> {
    let sql = format!("SELECT c.id FROM chats c WHERE c.parent_id = $1 AND {THERE} ORDER BY c.id");
    Ok(qs!(AssertSqlSafe(sql), parent).fetch_all(&mut **tx).await?)
}
pub async fn unused_topic(tx: &mut Tx, parent: &str) -> Res<Option<String>> {
    let sql =
        format!("SELECT c.id FROM chats c WHERE c.parent_id = $1 AND c.last_seq = 0 AND c.title IS NULL AND {THERE} ORDER BY c.id LIMIT 1");
    Ok(qs!(AssertSqlSafe(sql), parent).fetch_optional(&mut **tx).await?)
}
/// Topics that were deleted, and chats of guests that are over, which still hold what was said in them.
pub async fn deleted_topics(db: &Db) -> Res<Vec<String>> {
    let sql = format!(
        "SELECT c.id FROM chats c WHERE (c.parent_id IS NOT NULL OR c.guest_until IS NOT NULL) AND c.erased_at IS NULL AND NOT {THERE} ORDER BY c.id LIMIT 100"
    );
    Ok(qs!(AssertSqlSafe(sql)).fetch_all(db).await?)
}
/// Pictures that plugins show belong to the chat of the plugins from now on.
pub async fn leave_kept(tx: &mut Tx, topic: &str, home: &str) -> Res<()> {
    q!("UPDATE files SET chat_id = $2, message_id = NULL WHERE chat_id = $1 AND kept", topic, home).execute(&mut **tx).await?;
    q!("UPDATE chats SET erased_at = $2 WHERE id = $1", topic, now()).execute(&mut **tx).await?;
    Ok(())
}
pub async fn set_title(tx: &mut Tx, id: &str, title: &str) -> Res<()> {
    let rev = tx.chat(id).await?;
    q!("UPDATE chats SET title = $2, title_by = NULL, rev = $3 WHERE id = $1", id, title, rev).execute(&mut **tx).await?;
    Ok(())
}
/// A title nobody wrote, and where it comes from.
pub async fn set_own_title(tx: &mut Tx, id: &str, title: &str, by: &str) -> Res<()> {
    let rev = tx.chat(id).await?;
    q!("UPDATE chats SET title = $2, title_by = $3, rev = $4 WHERE id = $1", id, title, by, rev).execute(&mut **tx).await?;
    Ok(())
}
pub async fn set_owner(tx: &mut Tx, id: &str, user_id: &str) -> Res<()> {
    let rev = tx.chat(id).await?;
    q!("UPDATE chats SET owner_id = $2, rev = $3 WHERE id = $1", id, user_id, rev).execute(&mut **tx).await?;
    Ok(())
}
pub async fn add_member(tx: &mut Tx, chat_id: &str, kind: Actor, id: &str, nickname: Option<&str>, hidden_before: i64) -> Res<()> {
    let user_rev = if kind == Actor::User { Some(tx.user(id).await?) } else { None };
    let rev = tx.chat(chat_id).await?;
    let sql = "INSERT INTO chat_members (chat_id, actor_kind, actor_id, nickname, joined_at, rev) VALUES ($1,$2,$3,$4,$5,$6) \
               ON CONFLICT (chat_id, actor_kind, actor_id) DO UPDATE SET left_at = NULL, joined_at = $5, nickname = $4, rev = $6";
    q!(sql, chat_id, kind.as_str(), id, nickname, now(), rev).execute(&mut **tx).await?;
    if let Some(rev) = user_rev {
        let sql = "INSERT INTO chat_prefs (user_id, chat_id, read_seq, hidden_before_seq, rev) VALUES ($1,$2,$3,$3,$4) ON CONFLICT (user_id, chat_id) \
                   DO UPDATE SET gone = false, news = false, read_seq = $3, mention_seq = 0, hidden_before_seq = $3, rev = $4";
        q!(sql, id, chat_id, hidden_before, rev).execute(&mut **tx).await?;
    }
    Ok(())
}
pub async fn drop_member(tx: &mut Tx, chat_id: &str, kind: Actor, id: &str) -> Res<()> {
    let user_rev = if kind == Actor::User { Some(tx.user(id).await?) } else { None };
    let rev = tx.chat(chat_id).await?;
    let sql = "UPDATE chat_members SET left_at = $4, rev = $5 WHERE chat_id = $1 AND actor_kind = $2 AND actor_id = $3";
    q!(sql, chat_id, kind.as_str(), id, now(), rev).execute(&mut **tx).await?;
    if let Some(rev) = user_rev {
        q!("UPDATE chat_prefs SET gone = true, rev = $3 WHERE user_id = $1 AND chat_id = $2", id, chat_id, rev).execute(&mut **tx).await?;
    }
    Ok(())
}
pub async fn touch_member(tx: &mut Tx, chat_id: &str, kind: Actor, id: &str) -> Res<()> {
    let rev = tx.chat(chat_id).await?;
    let sql = "UPDATE chat_members SET rev = $4 WHERE chat_id = $1 AND actor_kind = $2 AND actor_id = $3";
    q!(sql, chat_id, kind.as_str(), id, rev).execute(&mut **tx).await?;
    Ok(())
}
pub async fn members(db: impl PgExecutor<'_>, chat_id: &str, kind: Actor) -> Res<Vec<String>> {
    let sql = "SELECT actor_id FROM chat_members WHERE chat_id = $1 AND actor_kind = $2 AND left_at IS NULL ORDER BY joined_at, actor_id";
    Ok(qs!(sql, chat_id, kind.as_str()).fetch_all(db).await?)
}
pub async fn nicknames(db: impl PgExecutor<'_>, chat_id: &str) -> Res<HashMap<String, String>> {
    let sql = "SELECT actor_id, nickname FROM chat_members WHERE chat_id = $1 AND nickname IS NOT NULL";
    let rows: Vec<(String, String)> = qa!(sql, chat_id).fetch_all(db).await?;
    Ok(rows.into_iter().collect())
}
pub async fn duties(db: impl PgExecutor<'_>, chat_id: &str) -> Res<HashMap<String, String>> {
    let rows: Vec<(String, String)> =
        qa!("SELECT actor_id, duty FROM chat_members WHERE chat_id = $1 AND duty IS NOT NULL", chat_id).fetch_all(db).await?;
    Ok(rows.into_iter().collect())
}
pub async fn set_part(tx: &mut Tx, chat_id: &str, bot_id: &str, nickname: Option<Option<&str>>, duty: Option<Option<&str>>) -> Res<()> {
    let rev = tx.chat(chat_id).await?;
    let sql = "UPDATE chat_members SET nickname = CASE WHEN $3 THEN $4 ELSE nickname END, duty = CASE WHEN $5 THEN $6 ELSE duty END, rev = $7 \
               WHERE chat_id = $1 AND actor_kind = 'bot' AND actor_id = $2";
    q!(sql, chat_id, bot_id, nickname.is_some(), nickname.flatten(), duty.is_some(), duty.flatten(), rev).execute(&mut **tx).await?;
    Ok(())
}
pub async fn member_rows(db: impl PgExecutor<'_>, chat_id: &str, since: i64) -> Res<Vec<Value>> {
    let sql = "SELECT jsonb_build_object('kind', actor_kind, 'id', actor_id, 'nickname', nickname, 'duty', duty, 'left', left_at IS NOT NULL) FROM chat_members \
               WHERE chat_id = $1 AND rev > $2 ORDER BY joined_at, actor_id";
    Ok(qs!(sql, chat_id, since).fetch_all(db).await?)
}
pub async fn chats_of(db: impl PgExecutor<'_>, kind: Actor, id: &str) -> Res<Vec<String>> {
    let sql = "SELECT chat_id FROM chat_members WHERE actor_kind = $1 AND actor_id = $2 AND left_at IS NULL ORDER BY chat_id";
    Ok(qs!(sql, kind.as_str(), id).fetch_all(db).await?)
}
#[derive(Debug, FromRow)]
pub struct Listed {
    pub id: String,
    pub title: Option<String>,
    /// Whom a private chat is with; nobody in a group.
    pub kind: Option<String>,
    pub other: Option<String>,
    pub topic: bool,
}
pub async fn listed(db: impl PgExecutor<'_>, user_id: &str) -> Res<Vec<Listed>> {
    let sql = "SELECT c.id, c.title, o.actor_kind AS kind, o.actor_id AS other, c.parent_id IS NOT NULL AS topic FROM chat_prefs p JOIN chats c ON c.id = p.chat_id \
               LEFT JOIN chat_members o ON c.kind = 'direct' AND o.chat_id = c.id AND o.actor_id <> $1 \
               LEFT JOIN messages m ON m.chat_id = c.id AND m.seq = c.last_seq \
               WHERE p.user_id = $1 AND NOT p.gone AND c.guest_until IS NULL ORDER BY m.created_at DESC NULLS LAST, c.id";
    Ok(qa!(sql, user_id).fetch_all(db).await?)
}
pub async fn newest_first(db: &Db, ids: &[String]) -> Res<Vec<String>> {
    let sql = "SELECT c.id FROM chats c LEFT JOIN messages m ON m.chat_id = c.id AND m.seq = c.last_seq WHERE c.id = ANY($1) ORDER BY m.created_at DESC NULLS LAST";
    Ok(qs!(sql, ids).fetch_all(db).await?)
}
pub async fn share_a_chat(db: &Db, a: (Actor, &str), b: (Actor, &str)) -> Res<bool> {
    let sql = "SELECT EXISTS (SELECT 1 FROM chat_members x JOIN chat_members y USING (chat_id) WHERE x.actor_kind = $1 AND x.actor_id = $2 \
               AND y.actor_kind = $3 AND y.actor_id = $4 AND x.left_at IS NULL AND y.left_at IS NULL)";
    Ok(qs!(sql, a.0.as_str(), a.1, b.0.as_str(), b.1).fetch_one(db).await?)
}

// ---- what each member keeps for themself

pub async fn prefs(db: impl PgExecutor<'_>, user_id: &str, since: i64) -> Res<Vec<Value>> {
    Ok(qs!("SELECT to_jsonb(p) - 'user_id' - 'rev' FROM chat_prefs p WHERE user_id = $1 AND rev > $2", user_id, since)
        .fetch_all(db)
        .await?)
}
pub async fn pref(db: impl PgExecutor<'_>, user_id: &str, chat_id: &str) -> Res<Option<Pref>> {
    let sql = "SELECT read_seq, hidden_before_seq, muted FROM chat_prefs WHERE user_id = $1 AND chat_id = $2 AND NOT gone";
    Ok(qa!(sql, user_id, chat_id).fetch_optional(db).await?)
}
pub async fn set_flags(tx: &mut Tx, user_id: &str, chat_id: &str, muted: Option<bool>, pinned: Option<bool>) -> Res<()> {
    let rev = tx.user(user_id).await?;
    let sql = "UPDATE chat_prefs SET muted = coalesce($3, muted), pinned = coalesce($4, pinned), \
               sort = CASE WHEN $4 IS NULL THEN sort END, rev = $5 \
               WHERE user_id = $1 AND chat_id = $2";
    q!(sql, user_id, chat_id, muted, pinned, rev).execute(&mut **tx).await?;
    Ok(())
}
pub async fn set_desk(tx: &mut Tx, user_id: &str, chat_id: &str, desk: &Value) -> Res<()> {
    let rev = tx.user(user_id).await?;
    q!("UPDATE chat_prefs SET desk = $3, rev = $4 WHERE user_id = $1 AND chat_id = $2", user_id, chat_id, desk, rev)
        .execute(&mut **tx)
        .await?;
    Ok(())
}
/// These are pinned, in this order. One that is only pinned later has no place yet and comes first.
pub async fn pin(tx: &mut Tx, user_id: &str, chats: &[String]) -> Res<()> {
    let rev = tx.user(user_id).await?;
    let sql = "UPDATE chat_prefs p SET pinned = true, sort = x.i, rev = $3 FROM unnest($2::text[]) WITH ORDINALITY AS x (id, i) \
               WHERE p.user_id = $1 AND p.chat_id = x.id AND NOT p.gone";
    q!(sql, user_id, chats, rev).execute(&mut **tx).await?;
    Ok(())
}
pub async fn hide(tx: &mut Tx, user_id: &str, chat_id: &str, seq: i64) -> Res<()> {
    let rev = tx.user(user_id).await?;
    let sql = "UPDATE chat_prefs SET hidden_before_seq = $3, read_seq = $3, news = false, pinned = false, rev = $4 \
               WHERE user_id = $1 AND chat_id = $2";
    q!(sql, user_id, chat_id, seq, rev).execute(&mut **tx).await?;
    Ok(())
}
/// The first chat with a Bot, deleted as one topic among others: empty and without a name, where it was.
pub async fn clear(tx: &mut Tx, user_id: &str, chat_id: &str) -> Res<()> {
    let rev = tx.chat(chat_id).await?;
    q!("UPDATE chats SET title = NULL, title_by = NULL, rev = $2 WHERE id = $1", chat_id, rev).execute(&mut **tx).await?;
    let rev = tx.user(user_id).await?;
    let sql = "UPDATE chat_prefs p SET hidden_before_seq = c.last_seq, read_seq = c.last_seq, mention_seq = 0, news = false, rev = $3 \
               FROM chats c WHERE p.user_id = $1 AND p.chat_id = $2 AND c.id = p.chat_id";
    q!(sql, user_id, chat_id, rev).execute(&mut **tx).await?;
    Ok(())
}
/// Never further back than what this member was allowed to see when they joined.
pub async fn unhide(tx: &mut Tx, user_id: &str, chat_id: &str, before: i64) -> Res<()> {
    let rev = tx.user(user_id).await?;
    let sql = "UPDATE chat_prefs SET hidden_before_seq = greatest($3, (SELECT coalesce(max(m.seq), 0) FROM messages m JOIN chat_members c \
               ON c.chat_id = m.chat_id AND c.actor_kind = 'user' AND c.actor_id = $1 WHERE m.chat_id = $2 AND m.created_at < c.joined_at)), rev = $4 \
               WHERE user_id = $1 AND chat_id = $2 AND hidden_before_seq > $3";
    q!(sql, user_id, chat_id, before.max(0), rev).execute(&mut **tx).await?;
    Ok(())
}
pub async fn read_up_to(tx: &mut Tx, user_id: &str, chat_id: &str, seq: i64) -> Res<()> {
    let rev = tx.user(user_id).await?;
    let sql = "UPDATE chat_prefs SET read_seq = greatest(read_seq, $3), news = false, rev = $4 WHERE user_id = $1 AND chat_id = $2";
    q!(sql, user_id, chat_id, seq, rev).execute(&mut **tx).await?;
    Ok(())
}
pub async fn mark_news(tx: &mut Tx, user_id: &str, chat_id: &str) -> Res<()> {
    let rev = tx.user(user_id).await?;
    q!("UPDATE chat_prefs SET news = true, rev = $3 WHERE user_id = $1 AND chat_id = $2 AND NOT gone", user_id, chat_id, rev)
        .execute(&mut **tx)
        .await?;
    Ok(())
}
pub async fn set_mention(tx: &mut Tx, user_id: &str, chat_id: &str, seq: i64) -> Res<()> {
    let rev = tx.user(user_id).await?;
    q!("UPDATE chat_prefs SET mention_seq = $3, rev = $4 WHERE user_id = $1 AND chat_id = $2", user_id, chat_id, seq, rev)
        .execute(&mut **tx)
        .await?;
    Ok(())
}

// ---- messages

pub async fn add_message(
    tx: &mut Tx,
    chat_id: &str,
    kind: &str,
    sender: Option<&str>,
    parts: &Value,
    reply_to: Option<&str>,
    client_id: Option<&str>,
) -> Res<(String, i64)> {
    let (rev, id) = (tx.chat(chat_id).await?, new_id("m"));
    let sql = "UPDATE chats SET last_seq = last_seq + 1, rev = $2 WHERE id = $1 RETURNING last_seq";
    let seq: i64 = qs!(sql, chat_id, rev).fetch_one(&mut **tx).await?;
    let sql = "INSERT INTO messages (id, chat_id, seq, sender_kind, sender_id, parts, reply_to, client_id, created_at, rev) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10)";
    q!(sql, &id, chat_id, seq, kind, sender, parts, reply_to, client_id, now(), rev).execute(&mut **tx).await?;
    Ok((id, seq))
}
/// Messages that quote this one show a line of it, so they change too.
pub async fn set_parts(tx: &mut Tx, chat_id: &str, id: &str, parts: &Value) -> Res<()> {
    let rev = tx.chat(chat_id).await?;
    q!("UPDATE messages SET parts = $2, rev = $3 WHERE id = $1", id, parts, rev).execute(&mut **tx).await?;
    q!("UPDATE messages SET rev = $2 WHERE reply_to = $1", id, rev).execute(&mut **tx).await?;
    Ok(())
}
pub async fn recall(tx: &mut Tx, id: &str, chat_id: &str) -> Res<()> {
    let rev = tx.chat(chat_id).await?;
    q!("DELETE FROM reactions WHERE message_id = $1", id).execute(&mut **tx).await?;
    q!("UPDATE messages SET parts = '[]', recalled_at = $2, rev = $3 WHERE id = $1", id, now(), rev).execute(&mut **tx).await?;
    q!("UPDATE messages SET rev = $2 WHERE reply_to = $1", id, rev).execute(&mut **tx).await?;
    Ok(())
}
pub async fn sent_before(tx: &mut Tx, chat_id: &str, sender: &str, client_id: &str) -> Res<Option<(String, i64)>> {
    let sql = "SELECT id, seq FROM messages WHERE chat_id = $1 AND sender_id = $2 AND client_id = $3";
    Ok(qa!(sql, chat_id, sender, client_id).fetch_optional(&mut **tx).await?)
}
/// The topic of a chat in which this was sent already.
pub async fn topic_with(tx: &mut Tx, parent: &str, sender: &str, client_id: &str) -> Res<Option<String>> {
    let sql = "SELECT c.id FROM chats c JOIN messages m ON m.chat_id = c.id WHERE c.parent_id = $1 AND m.sender_id = $2 AND m.client_id = $3 LIMIT 1";
    Ok(qs!(sql, parent, sender, client_id).fetch_optional(&mut **tx).await?)
}
pub async fn message(db: impl PgExecutor<'_>, id: &str) -> Res<Option<Message>> {
    Ok(qa!(sql(MESSAGE, "WHERE id = $1"), id).fetch_optional(db).await?)
}
pub async fn first_lines(db: &Db, ids: &[String]) -> Res<HashMap<String, String>> {
    let sql =
        "SELECT id, left(coalesce(parts->0->>'text', parts->0->>'name', parts->0->>'title', ''), 100) FROM messages WHERE id = ANY($1)";
    let rows: Vec<(String, String)> = qa!(sql, ids).fetch_all(db).await?;
    Ok(rows.into_iter().collect())
}
pub async fn between(tx: &mut Tx, chat_id: &str, after: i64, upto: i64, most: i64) -> Res<Vec<Message>> {
    let sql = sql(MESSAGE, "WHERE chat_id = $1 AND seq > $2 AND seq <= $3 ORDER BY seq DESC LIMIT $4");
    let mut rows: Vec<Message> = qa!(sql, chat_id, after, upto, most).fetch_all(&mut **tx).await?;
    rows.reverse();
    Ok(rows)
}
pub async fn many_changed(db: impl PgExecutor<'_>, chat_id: &str, since: i64) -> Res<bool> {
    let sql = "SELECT count(*) > 500 FROM (SELECT 1 FROM messages WHERE chat_id = $1 AND rev > $2 LIMIT 501) x";
    Ok(qs!(sql, chat_id, since).fetch_one(db).await?)
}
pub async fn changed(db: impl PgExecutor<'_>, chat_id: &str, since: i64, after: i64) -> Res<Vec<Value>> {
    Ok(qs!(sql(SHOWN, "WHERE m.chat_id = $1 AND m.rev > $2 AND m.seq > $3 ORDER BY m.seq"), chat_id, since, after).fetch_all(db).await?)
}
pub async fn page(db: impl PgExecutor<'_>, chat_id: &str, after: i64, before: i64, limit: i64) -> Res<Vec<Value>> {
    let sql = sql(SHOWN, "WHERE m.chat_id = $1 AND m.seq > $2 AND m.seq < $3 ORDER BY m.seq DESC LIMIT $4");
    let mut rows: Vec<Value> = qs!(sql, chat_id, after, before, limit).fetch_all(db).await?;
    rows.reverse();
    Ok(rows)
}

// ---- for administrators

/// Every chat somebody is or was in, with the newest first.
pub async fn all_of(db: &Db, user_id: &str) -> Res<Vec<Value>> {
    let sql = "SELECT jsonb_build_object('id', c.id, 'kind', c.kind, 'title', c.title, 'parent_id', c.parent_id, 'gone', p.gone, 'other_kind', o.actor_kind, 'other_id', o.actor_id, \
               'count', (SELECT count(*) FROM messages x WHERE x.chat_id = c.id AND x.sender_kind <> 'system'), 'last_at', m.created_at) \
               FROM chat_prefs p JOIN chats c ON c.id = p.chat_id LEFT JOIN messages m ON m.chat_id = c.id AND m.seq = c.last_seq \
               LEFT JOIN chat_members o ON c.kind = 'direct' AND o.chat_id = c.id AND o.actor_id <> $1 \
               WHERE p.user_id = $1 AND c.erased_at IS NULL ORDER BY m.created_at DESC NULLS LAST, c.id";
    Ok(qs!(sql, user_id).fetch_all(db).await?)
}
pub async fn said_since(db: &Db, from: i64) -> Res<i64> {
    Ok(qs!("SELECT count(*) FROM messages WHERE created_at >= $1 AND sender_kind <> 'system'", from).fetch_one(db).await?)
}
/// For each user: chats, messages, what those take in the database, and what their files take on the disk.
pub async fn per_user(db: &Db) -> Res<Vec<(String, i64, i64, i64, i64)>> {
    let sql = "SELECT u.id, coalesce(c.n, 0), coalesce(m.n, 0), coalesce(m.bytes, 0)::bigint, coalesce(f.bytes, 0)::bigint FROM \
               (SELECT DISTINCT user_id AS id FROM chat_prefs) u \
               LEFT JOIN (SELECT user_id, count(*) AS n FROM chat_prefs WHERE NOT gone GROUP BY user_id) c ON c.user_id = u.id \
               LEFT JOIN (SELECT sender_id, count(*) AS n, sum(pg_column_size(messages)) AS bytes FROM messages WHERE sender_kind = 'user' GROUP BY sender_id) m ON m.sender_id = u.id \
               LEFT JOIN (SELECT owner_id, sum(size) AS bytes FROM files WHERE blob <> '' AND held IS NULL GROUP BY owner_id) f ON f.owner_id = u.id";
    Ok(qa!(sql).fetch_all(db).await?)
}

// ---- files

const PART: &str = "jsonb_build_object('kind', 'file', 'id', id, 'name', name, 'mime', mime, 'size', size, 'width', width, 'height', height, 'seconds', seconds, 'text', text, 'held', nullif(held IS NOT NULL, false))";
const FILE: &str = "SELECT f.id, f.chat_id, f.owner_id, f.message_id, f.blob, f.name, f.mime, f.size, f.sha256, f.kept, f.seconds, f.text, f.machine_id, f.held, m.seq \
                    FROM files f LEFT JOIN messages m ON m.id = f.message_id ";

pub async fn add_file(db: &Db, file: &Upload<'_>, owner_id: &str, saved: &Saved) -> Res<Value> {
    let start = "INSERT INTO files (id, chat_id, owner_id, blob, name, mime, size, sha256, width, height, seconds, created_at) \
                 VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12) RETURNING ";
    let query = qs!(sql(start, PART), new_id("f"), file.chat_id, owner_id, &saved.key, file.name, file.mime, saved.size, &saved.sha256);
    Ok(query.bind(file.width).bind(file.height).bind(file.seconds).bind(now()).fetch_one(db).await?)
}
pub async fn waiting_files(tx: &mut Tx, ids: &[String], chat_id: &str, owner_id: &str) -> Res<Vec<Value>> {
    let rest = format!("{PART} FROM files WHERE id = ANY($1) AND chat_id = $2 AND owner_id = $3 AND message_id IS NULL FOR UPDATE");
    Ok(qs!(sql("SELECT ", &rest), ids, chat_id, owner_id).fetch_all(&mut **tx).await?)
}
pub async fn attach(tx: &mut Tx, ids: &[String], message_id: &str) -> Res<()> {
    q!("UPDATE files SET message_id = $2 WHERE id = ANY($1)", ids, message_id).execute(&mut **tx).await?;
    Ok(())
}
pub async fn copy_file(tx: &mut Tx, id: &str, chat_id: &str, owner_id: &str) -> Res<Option<String>> {
    let sql = "INSERT INTO files (id, chat_id, owner_id, blob, name, mime, size, sha256, width, height, seconds, text, machine_id, held, created_at) \
               SELECT $2,$3,$4, blob, name, mime, size, sha256, width, height, seconds, text, machine_id, held, $5 FROM files WHERE id = $1 RETURNING id";
    Ok(qs!(sql, id, new_id("f"), chat_id, owner_id, now()).fetch_optional(&mut **tx).await?)
}
pub async fn file(db: impl PgExecutor<'_>, id: &str) -> Res<Option<File>> {
    Ok(qa!(sql(FILE, "WHERE f.id = $1"), id).fetch_optional(db).await?)
}
/// Recordings of this person without words that no message has yet.
#[derive(Debug, FromRow)]
pub struct Sent {
    pub id: String,
    pub name: String,
    pub mime: String,
    pub size: i64,
    pub seconds: Option<i32>,
    pub seq: i64,
    pub sender_id: Option<String>,
    pub created_at: i64,
}
pub async fn files_between(tx: &mut Tx, chat_id: &str, after: i64, before: i64, words: &[String], most: i64) -> Res<Vec<Sent>> {
    let sql = "SELECT f.id, f.name, f.mime, f.size, f.seconds, m.seq, m.sender_id, m.created_at FROM files f JOIN messages m ON m.id = f.message_id \
               WHERE m.chat_id = $1 AND m.seq > $2 AND m.seq < $3 AND m.recalled_at IS NULL \
               AND NOT EXISTS (SELECT 1 FROM unnest($4::text[]) AS word WHERE strpos(lower(f.name), word) = 0) ORDER BY m.seq DESC, f.id LIMIT $5";
    Ok(qa!(sql, chat_id, after, before, words, most).fetch_all(&mut **tx).await?)
}
pub async fn own_voices(db: &Db, user_id: &str, ids: &[String]) -> Res<Vec<File>> {
    let rest = "WHERE f.id = ANY($1) AND f.owner_id = $2 AND f.message_id IS NULL AND f.seconds IS NOT NULL AND f.text IS NULL";
    Ok(qa!(sql(FILE, rest), ids, user_id).fetch_all(db).await?)
}
/// The first words stay; a message that has the recording has them too. Returns the words that count.
pub async fn write_down(tx: &mut Tx, file: &File, text: &str) -> Res<String> {
    tx.chat(&file.chat_id).await?;
    let sql = "UPDATE files SET text = coalesce(text, $2) WHERE id = $1 RETURNING message_id, text";
    let row: Option<(Option<String>, String)> = qa!(sql, &file.id, text).fetch_optional(&mut **tx).await?;
    let (message, text) = row.ok_or_else(not_found)?;
    let message = match message {
        Some(id) => self::message(&mut **tx, &id).await?.filter(|m| !m.recalled),
        None => None,
    };
    if let Some(mut message) = message {
        for part in super::leaves_mut(&mut message.parts).into_iter().filter(|p| p["kind"] == "file" && p["id"] == file.id.as_str()) {
            part["text"] = text.as_str().into();
        }
        set_parts(tx, &file.chat_id, &message.id, &message.parts).await?;
    }
    Ok(text)
}
/// A file that stays on the computer of the Bot, at the end of its message. False when the message has enough of them.
pub async fn add_held(tx: &mut Tx, message: &Message, owner_id: &str, h: &super::Held<'_>, most: i64) -> Res<bool> {
    let rev = tx.chat(&message.chat_id).await?;
    let sql = "SELECT count(*) FROM files WHERE message_id = $1";
    let there: i64 = qs!(sql, &message.id).fetch_one(&mut **tx).await?;
    if there >= most {
        return Ok(false);
    }
    let start = "INSERT INTO files (id, chat_id, owner_id, message_id, blob, name, mime, size, sha256, width, height, machine_id, held, created_at) \
                 VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14) RETURNING ";
    let query = qs!(self::sql(start, PART), new_id("f"), &message.chat_id, owner_id, &message.id, h.blob, h.name, h.mime, h.size, h.sha256);
    let part: Value = query.bind(h.width).bind(h.height).bind(h.machine_id).bind(h.held).bind(now()).fetch_one(&mut **tx).await?;
    q!("UPDATE messages SET parts = parts || $2, rev = $3 WHERE id = $1", &message.id, Value::Array(vec![part]), rev)
        .execute(&mut **tx)
        .await?;
    Ok(true)
}
/// What was sent with it, as it is shown.
pub async fn sent_in(tx: &mut Tx, message_id: &str) -> Res<Vec<Value>> {
    let rest = format!("{PART} FROM files WHERE message_id = $1 AND held IS NOT NULL ORDER BY created_at, id");
    Ok(qs!(sql("SELECT ", &rest), message_id).fetch_all(&mut **tx).await?)
}
pub async fn held_on(db: &Db, machine_id: &str) -> Res<Vec<String>> {
    Ok(qs!("SELECT DISTINCT held FROM files WHERE machine_id = $1 AND held IS NOT NULL", machine_id).fetch_all(db).await?)
}
pub async fn files_of(tx: &mut Tx, message_id: &str) -> Res<Vec<File>> {
    Ok(qa!(sql(FILE, "WHERE f.message_id = $1 ORDER BY f.id"), message_id).fetch_all(&mut **tx).await?)
}
async fn unused(tx: &mut Tx, blobs: Vec<String>) -> Res<Vec<String>> {
    let used: Vec<String> = qs!("SELECT blob FROM files WHERE blob = ANY($1) UNION SELECT blob FROM stickers WHERE blob = ANY($1)", &blobs)
        .fetch_all(&mut **tx)
        .await?;
    let gone: HashSet<String> = blobs.into_iter().filter(|b| !b.is_empty() && !used.contains(b)).collect();
    Ok(gone.into_iter().collect())
}
/// Forget the files of a message; returns the contents nobody uses any more.
pub async fn drop_files(tx: &mut Tx, message_id: &str) -> Res<Vec<String>> {
    q!("UPDATE files SET message_id = NULL WHERE message_id = $1 AND kept", message_id).execute(&mut **tx).await?;
    let blobs = qs!("DELETE FROM files WHERE message_id = $1 RETURNING blob", message_id).fetch_all(&mut **tx).await?;
    unused(tx, blobs).await
}
pub async fn keep_files(tx: &mut Tx, chat_id: &str, user_id: &str, ids: &[String]) -> Res<usize> {
    let sql = "UPDATE files SET kept = true WHERE id = ANY($1) AND chat_id IN (SELECT id FROM chats WHERE id = $2 OR parent_id = $2) \
               AND mime LIKE 'image/%' AND (kept OR owner_id = $3 OR EXISTS (SELECT 1 FROM messages m JOIN chat_prefs p ON p.chat_id = m.chat_id AND p.user_id = $3 WHERE m.id = files.message_id AND m.seq > p.hidden_before_seq))";
    Ok(q!(sql, ids, chat_id, user_id).execute(&mut **tx).await?.rows_affected() as usize)
}
pub async fn release_files(tx: &mut Tx, ids: &[String]) -> Res<()> {
    q!("UPDATE files SET kept = false WHERE id = ANY($1)", ids).execute(&mut **tx).await?;
    Ok(())
}
pub async fn drop_unsent(tx: &mut Tx, before: i64) -> Res<Vec<String>> {
    let blobs = qs!("DELETE FROM files WHERE message_id IS NULL AND NOT kept AND created_at < $1 RETURNING blob", before)
        .fetch_all(&mut **tx)
        .await?;
    unused(tx, blobs).await
}
// ---- searching

/// What to look for: words that all have to be there, in small letters.
pub struct Wanted<'a> {
    pub user_id: &'a str,
    pub words: &'a [String],
    /// Only there; `None`: everywhere.
    pub chats: Option<Vec<String>>,
    /// The last one of the page before.
    pub before: (i64, &'a str),
}
#[derive(Debug, FromRow)]
pub struct Found {
    pub id: String,
    pub created_at: i64,
    pub text: String,
    pub row: Value,
}
/// `$1` user, `$2` chats, `$3` words, `$4` and `$5` where the page begins. The index finds candidates; letters that only stand
/// near each other are sorted out afterwards, from the newest on, until a page is full.
const CAN_SEE: &str = "p.user_id = $1 AND NOT p.gone AND ($2::text[] IS NULL OR p.chat_id = ANY($2)) AND m.seq > p.hidden_before_seq AND m.sender_kind <> 'system' \
                       AND m.recalled_at IS NULL";
const IN_FULL: &str = "(SELECT bool_and(strpos(lower(text), word) > 0) FROM unnest($3::text[]) AS word)";

/// A chat with the topics below it.
pub async fn with_topics(db: &Db, chat_id: &str) -> Res<Vec<String>> {
    Ok(qs!("SELECT id FROM chats WHERE id = $1 OR parent_id = $1", chat_id).fetch_all(db).await?)
}
async fn found(db: &Db, sql: String, w: &Wanted<'_>, most: i64) -> Res<Vec<Found>> {
    Ok(qa!(AssertSqlSafe(sql), w.user_id, &w.chats, w.words, w.before.0, w.before.1, most).fetch_all(db).await?)
}
pub async fn find_messages(db: &Db, w: &Wanted<'_>, most: i64) -> Res<Vec<Found>> {
    let sql = format!(
        "SELECT id, created_at, text, row FROM (SELECT m.id, m.created_at, message_words(m.parts) AS text, \
         jsonb_build_object('id', m.id, 'chat_id', m.chat_id, 'seq', m.seq, 'sender_kind', m.sender_kind, 'sender_id', m.sender_id, 'created_at', m.created_at) AS row \
         FROM messages m JOIN chat_prefs p ON p.chat_id = m.chat_id WHERE {CAN_SEE} AND (m.created_at, m.id) < ($4, $5) AND search_grams(message_words(m.parts)) @@ search_query($3) \
         ORDER BY m.created_at DESC, m.id DESC OFFSET 0) x WHERE {IN_FULL} LIMIT $6"
    );
    found(db, sql, w, most).await
}
pub async fn find_files(db: &Db, w: &Wanted<'_>, most: i64) -> Res<Vec<Found>> {
    let sql = format!(
        "SELECT id, created_at, text, row FROM (SELECT f.id, m.created_at, f.name AS text, jsonb_build_object('id', f.id, 'name', f.name, 'mime', f.mime, 'size', f.size, \
         'chat_id', m.chat_id, 'seq', m.seq, 'sender_kind', m.sender_kind, 'sender_id', m.sender_id, 'created_at', m.created_at) AS row \
         FROM files f JOIN messages m ON m.id = f.message_id JOIN chat_prefs p ON p.chat_id = m.chat_id \
         WHERE {CAN_SEE} AND (m.created_at, f.id) < ($4, $5) AND f.message_id IS NOT NULL AND f.seconds IS NULL AND search_grams(f.name) @@ search_query($3) \
         ORDER BY m.created_at DESC, f.id DESC OFFSET 0) x WHERE {IN_FULL} LIMIT $6"
    );
    found(db, sql, w, most).await
}

// ---- reactions and stickers

pub async fn react(tx: &mut Tx, message: &Message, user_id: &str, emoji: &str, on: bool) -> Res<()> {
    let rev = tx.chat(&message.chat_id).await?;
    let sql = if on {
        "INSERT INTO reactions (message_id, user_id, emoji, created_at) VALUES ($1,$2,$3,$4) ON CONFLICT DO NOTHING"
    } else {
        "DELETE FROM reactions WHERE message_id = $1 AND user_id = $2 AND emoji = $3 AND $4 > 0"
    };
    q!(sql, &message.id, user_id, emoji, now()).execute(&mut **tx).await?;
    q!("UPDATE messages SET rev = $2 WHERE id = $1", &message.id, rev).execute(&mut **tx).await?;
    Ok(())
}
/// How many different ones a message has besides this one.
pub async fn other_reactions(tx: &mut Tx, message_id: &str, emoji: &str) -> Res<i64> {
    Ok(qs!("SELECT count(DISTINCT emoji) FROM reactions WHERE message_id = $1 AND emoji <> $2", message_id, emoji)
        .fetch_one(&mut **tx)
        .await?)
}

pub async fn stickers(db: &Db, user_id: &str) -> Res<Vec<Value>> {
    let sql = "SELECT jsonb_build_object('id', id, 'width', width, 'height', height) FROM stickers WHERE user_id = $1 ORDER BY created_at DESC, id";
    Ok(qs!(sql, user_id).fetch_all(db).await?)
}
/// False when there are too many already. The same picture twice is one.
pub async fn add_sticker(db: &Db, user_id: &str, file_id: &str, most: i64) -> Res<bool> {
    let sql = "INSERT INTO stickers (id, user_id, blob, name, mime, size, sha256, width, height, created_at) \
               SELECT $1, $2, blob, name, mime, size, sha256, width, height, $4 FROM files WHERE id = $3 AND held IS NULL \
               AND ((SELECT count(*) FROM stickers WHERE user_id = $2) < $5 OR EXISTS (SELECT 1 FROM stickers s WHERE s.user_id = $2 AND s.sha256 = files.sha256)) \
               ON CONFLICT (user_id, sha256) DO UPDATE SET created_at = $4";
    Ok(q!(sql, new_id("k"), user_id, file_id, now(), most).execute(db).await?.rows_affected() > 0)
}
/// Where its bytes are, and what they are.
pub async fn sticker(db: &Db, user_id: &str, id: &str) -> Res<Option<(String, String)>> {
    Ok(qa!("SELECT blob, mime FROM stickers WHERE user_id = $1 AND id = $2", user_id, id).fetch_optional(db).await?)
}
pub async fn drop_sticker(tx: &mut Tx, user_id: &str, id: &str) -> Res<Vec<String>> {
    let blobs = qs!("DELETE FROM stickers WHERE user_id = $1 AND id = $2 RETURNING blob", user_id, id).fetch_all(&mut **tx).await?;
    unused(tx, blobs).await
}
/// As an attachment that is not sent yet.
pub async fn use_sticker(db: &Db, user_id: &str, id: &str, chat_id: &str) -> Res<Option<Value>> {
    let start = "INSERT INTO files (id, chat_id, owner_id, blob, name, mime, size, sha256, width, height, created_at) \
                 SELECT $1, $2, $3, blob, name, mime, size, sha256, width, height, $5 FROM stickers WHERE user_id = $3 AND id = $4 RETURNING ";
    Ok(qs!(sql(start, PART), new_id("f"), chat_id, user_id, id, now()).fetch_optional(db).await?)
}
pub async fn erase(tx: &mut Tx, chat_id: &str) -> Res<Vec<String>> {
    let rev = tx.chat(chat_id).await?;
    q!("UPDATE chats SET title = NULL, rev = $2 WHERE id = $1", chat_id, rev).execute(&mut **tx).await?;
    q!("UPDATE messages SET parts = '[]', rev = $2 WHERE chat_id = $1", chat_id, rev).execute(&mut **tx).await?;
    let blobs = qs!("DELETE FROM files WHERE chat_id = $1 RETURNING blob", chat_id).fetch_all(&mut **tx).await?;
    unused(tx, blobs).await
}
/// Whether this user can see a shared component card for `component_id` in any of their chats.
pub async fn has_component_card(tx: &mut Tx, user_id: &str, component_id: &str) -> Res<bool> {
    let sql = "SELECT EXISTS (SELECT 1 FROM messages m JOIN chat_prefs p ON p.chat_id = m.chat_id AND p.user_id = $1 AND NOT p.gone, \
               jsonb_build_array(jsonb_build_object('kind', 'card', 'type', 'component', 'id', $2)) AS card \
               WHERE m.recalled_at IS NULL AND m.seq > p.hidden_before_seq \
               AND (m.parts @> card OR m.parts @> jsonb_build_array(jsonb_build_object('kind', 'record', 'items', jsonb_build_array(jsonb_build_object('parts', card))))))";
    Ok(qs!(sql, user_id, component_id).fetch_one(&mut **tx).await?)
}
