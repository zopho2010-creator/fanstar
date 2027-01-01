use fan_protocol::{Answer, Given, Input, Inventory, Part, Permission, RunState, Spec};
use serde_json::{Value, json};
use sqlx::{AssertSqlSafe, FromRow, PgExecutor, types::Json};

use crate::platform::{Db, Res, Tx, new_id, now, q, qa, qs, trace};

#[derive(Debug, Clone, FromRow)]
pub struct Slot {
    pub chat_id: String,
    pub bot_id: String,
    pub session_id: String,
    pub model: Option<String>,
    pub effort: Option<String>,
    pub permission: Option<String>,
    pub directory: Option<String>,
    pub branch: Option<Value>,
    pub seen_seq: i64,
    pub paused: bool,
    /// With so much in its context it begins a new one, which goes on from what was said; 0 is as full as can be.
    pub context_limit: Option<i64>,
    /// The same in percent, as older pages choose it. The newer choice of the two holds.
    pub compact_at: Option<i16>,
    /// The repository the owner of the Bot lets it push to.
    pub repo: Option<String>,
    pub shared: Option<Value>,
    /// Everybody in this group may see what is left of its quota.
    pub show_quota: bool,
    /// What its owner may have it do here, everybody in this group may.
    pub for_members: bool,
    /// The conversation of those who may not, and up to where that one was told what is said here.
    pub room_session_id: Option<String>,
    pub room_seen_seq: i64,
    /// `session_id` and `seen_seq` are those of that one, see `runs::in_room`.
    pub room: bool,
}

/// Only what is given changes. An inner `None` goes back to the Bot's own setting.
#[derive(Debug, Clone, Default)]
pub struct SlotChange {
    pub model: Option<Option<String>>,
    pub effort: Option<Option<String>>,
    pub permission: Option<Option<String>>,
    pub directory: Option<Option<String>>,
    pub branch: Option<Value>,
    pub seen_seq: Option<i64>,
    pub room_seen_seq: Option<i64>,
    pub paused: Option<bool>,
    pub context_limit: Option<Option<i64>>,
    pub compact_at: Option<Option<i16>>,
    pub repo: Option<Option<String>>,
    pub shared: Option<Value>,
    pub show_quota: Option<bool>,
    pub for_members: Option<bool>,
}

#[derive(Debug, Clone, FromRow)]
pub struct Session {
    pub id: String,
    pub chat_id: String,
    pub bot_id: String,
    pub machine_id: Option<String>,
    pub harness: Option<String>,
    pub place: Option<Value>,
    pub model: Option<String>,
    pub effort: Option<String>,
    pub native_id: Option<String>,
    /// It goes on from an earlier one: what was said from this message on comes along.
    pub carry_from: Option<i64>,
    /// It was held in a room, and can only be continued there.
    pub room: bool,
}

/// A branch some run made itself.
#[derive(Debug, Clone, FromRow)]
pub struct MadeBranch {
    /// Where the repository lies on that computer, the same for all its checkouts.
    pub repo: String,
    pub name: String,
    pub chat_id: String,
    pub bot_id: String,
}

pub struct Imported<'a> {
    pub machine_id: &'a str,
    pub harness: &'a str,
    pub title: &'a str,
    pub native_id: Option<&'a String>,
    pub place: Option<Value>,
    pub carry: Option<String>,
}

/// A message one Bot has to answer.
#[derive(Debug, Clone, FromRow)]
pub struct Due {
    pub message_id: String,
    pub bot_id: String,
    pub turn: i64,
    pub chat_id: String,
    pub seq: i64,
    pub session_id: String,
    pub requested_by: String,
    pub run_id: Option<String>,
    pub root_id: String,
    pub via: String,
    pub hop: i64,
    pub from_bot: Option<String>,
    pub accepted: bool,
    pub dropped: bool,
    pub hurry: bool,
    /// Its computer was away for so long that whoever asked decides whether it is still to be done.
    pub late: bool,
    /// The request that asked for it.
    pub trace: Option<String>,
}
impl Due {
    /// Nobody wrote anything: the Harness speaks by itself.
    pub fn is_background(&self) -> bool {
        self.via == "background"
    }
    /// What a friend left with the assistant is to be put in order.
    pub fn is_letter(&self) -> bool {
        self.via == "letter"
    }
    /// The same message can be asked again: the id says which time.
    pub fn input_id(&self) -> String {
        format!("{}:{}", self.message_id, self.turn)
    }
}

pub struct NewDue<'a> {
    pub message_id: &'a str,
    pub seq: i64,
    pub chat_id: &'a str,
    pub bot_id: &'a str,
    pub session_id: &'a str,
    pub requested_by: &'a str,
    pub root_id: &'a str,
    pub via: &'a str,
    pub hop: i64,
    pub from_bot: Option<&'a str>,
    pub hurry: bool,
}

#[derive(Debug, Clone, FromRow)]
pub struct Run {
    pub id: String,
    pub chat_id: String,
    pub bot_id: String,
    pub session_id: String,
    /// Without a computer a gateway does it: `worker`, as soon as one has taken it.
    pub machine_id: Option<String>,
    pub journal_id: Option<String>,
    pub worker: Option<String>,
    pub api_id: Option<String>,
    pub requested_by: String,
    pub decider_id: String,
    pub billed_to: String,
    pub root_id: String,
    pub upto_seq: i64,
    pub spec: Json<Spec>,
    pub usage: Option<Value>,
    /// The model the Harness went over to by itself.
    pub model: Option<String>,
    pub state: String,
    pub reason: Option<String>,
    pub detail: Option<String>,
    pub stop_requested: bool,
    pub yields: bool,
    pub wanted: i64,
    pub ver: i64,
    pub progress_at: i64,
    /// The request that last had to do with it.
    pub trace: Option<String>,
}
impl Run {
    pub fn is_active(&self) -> bool {
        matches!(self.state.as_str(), "starting" | "running" | "waiting")
    }
    pub fn enter(&mut self, state: RunState) {
        self.state = state.as_str().into();
    }
}

pub struct NewRun<'a> {
    pub chat_id: &'a str,
    pub bot_id: &'a str,
    pub session_id: &'a str,
    pub machine_id: Option<&'a str>,
    pub journal_id: Option<&'a str>,
    pub api_id: Option<&'a str>,
    pub requested_by: &'a str,
    pub decider_id: &'a str,
    pub billed_to: &'a str,
    pub root_id: &'a str,
    pub upto_seq: i64,
    pub spec: &'a Spec,
}

#[derive(Debug, Clone, FromRow)]
pub struct Reply {
    pub message_id: String,
    pub from_pos: i64,
}

const ACTIVE: &str = "state IN ('starting','running','waiting')";
const DUE: &str = "SELECT message_id, bot_id, turn, chat_id, seq, session_id, requested_by, run_id, root_id, via, hop, from_bot, accepted, dropped, hurry, late, trace FROM inbox WHERE ";
const RUN: &str = "SELECT id, chat_id, bot_id, session_id, machine_id, journal_id, worker, api_id, requested_by, decider_id, billed_to, root_id, upto_seq, spec, usage, model, state, reason, detail, \
                   stop_requested, yields, wanted, ver, progress_at, trace FROM runs WHERE ";

fn sql(start: &str, rest: &str) -> AssertSqlSafe<String> {
    AssertSqlSafe(format!("{start}{rest}"))
}

// ---- slots and sessions

pub async fn slot(tx: &mut Tx, chat_id: &str, bot_id: &str) -> Res<Option<Slot>> {
    let sql = "SELECT chat_id, bot_id, session_id, model, effort, permission, directory, branch, seen_seq, paused, context_limit, compact_at, repo, shared, show_quota, for_members, room_session_id, room_seen_seq, false AS room FROM chat_bots WHERE chat_id = $1 AND bot_id = $2";
    Ok(qa!(sql, chat_id, bot_id).fetch_optional(&mut **tx).await?)
}
pub async fn branch(tx: &mut Tx, chat_id: &str, bot_id: &str) -> Res<Option<String>> {
    let found: Option<Option<String>> =
        qs!("SELECT branch->>'name' FROM chat_bots WHERE chat_id = $1 AND bot_id = $2", chat_id, bot_id).fetch_optional(&mut **tx).await?;
    Ok(found.flatten())
}
pub async fn add_made(tx: &mut Tx, run: &Run, made: &fan_protocol::Made) -> Res<()> {
    let sql = "INSERT INTO made_branches (machine_id, repo, name, chat_id, bot_id, made_at) SELECT $1, $2, name, $4, $5, $6 FROM unnest($3::text[]) name \
               ON CONFLICT (machine_id, repo, name) DO UPDATE SET chat_id = excluded.chat_id, bot_id = excluded.bot_id, made_at = excluded.made_at \
               WHERE made_branches.chat_id <> excluded.chat_id OR made_branches.bot_id <> excluded.bot_id";
    q!(sql, &run.machine_id, &made.repo, &made.names, &run.chat_id, &run.bot_id, now()).execute(&mut **tx).await?;
    Ok(())
}
pub async fn made_on(tx: &mut Tx, machine_id: &str) -> Res<Vec<MadeBranch>> {
    Ok(qa!("SELECT repo, name, chat_id, bot_id FROM made_branches WHERE machine_id = $1", machine_id).fetch_all(&mut **tx).await?)
}
pub async fn brief(tx: &mut Tx, id: &str) -> Res<Value> {
    let sql = "SELECT jsonb_build_object('id', id, 'state', state, 'reason', reason, 'created_at', created_at, 'ended_at', ended_at,
        'files', (SELECT count(DISTINCT path) FROM run_parts p, jsonb_array_elements_text(p.body->'paths') path
            WHERE p.run_id = runs.id AND p.body->>'kind' = 'step' AND p.body->>'tool' = 'edit' AND p.body->>'status' = 'done')) FROM runs WHERE id = $1";
    Ok(qs!(sql, id).fetch_one(&mut **tx).await?)
}
pub async fn add_slot(tx: &mut Tx, chat_id: &str, bot_id: &str, session_id: &str) -> Res<()> {
    let rev = tx.chat(chat_id).await?;
    q!("INSERT INTO chat_bots (chat_id, bot_id, session_id, rev) VALUES ($1,$2,$3,$4)", chat_id, bot_id, session_id, rev)
        .execute(&mut **tx)
        .await?;
    Ok(())
}
pub async fn set_slot(tx: &mut Tx, chat_id: &str, bot_id: &str, c: &SlotChange) -> Res<()> {
    let rev = tx.chat(chat_id).await?;
    let sql = "UPDATE chat_bots SET model = CASE WHEN $3 THEN $4 ELSE model END, effort = CASE WHEN $5 THEN $6 ELSE effort END, \
               permission = CASE WHEN $7 THEN $8 ELSE permission END, directory = CASE WHEN $9 THEN $10 ELSE directory END, \
               branch = coalesce($11, branch), seen_seq = greatest(seen_seq, coalesce($12, seen_seq)), paused = coalesce($13, paused), rev = $14, context_limit = CASE WHEN $15 THEN $16 ELSE context_limit END, \
               repo = CASE WHEN $17 THEN $18 ELSE repo END, shared = coalesce($19, shared), show_quota = coalesce($20, show_quota), for_members = coalesce($21, for_members), compact_at = CASE WHEN $22 THEN $23 ELSE compact_at END, room_seen_seq = greatest(room_seen_seq, coalesce($24, room_seen_seq)) \
               WHERE chat_id = $1 AND bot_id = $2";
    fn pair(v: &Option<Option<String>>) -> (bool, Option<&String>) {
        (v.is_some(), v.as_ref().and_then(Option::as_ref))
    }
    let (model, effort, permission, directory) = (pair(&c.model), pair(&c.effort), pair(&c.permission), pair(&c.directory));
    let compact_at = c.compact_at.or(c.context_limit.map(|_| None));
    q!(
        sql,
        chat_id,
        bot_id,
        model.0,
        model.1,
        effort.0,
        effort.1,
        permission.0,
        permission.1,
        directory.0,
        directory.1,
        &c.branch,
        c.seen_seq,
        c.paused,
        rev,
        c.context_limit.is_some(),
        c.context_limit.flatten(),
        pair(&c.repo).0,
        pair(&c.repo).1,
        &c.shared,
        c.show_quota,
        c.for_members,
        compact_at.is_some(),
        compact_at.flatten(),
        c.room_seen_seq
    )
    .execute(&mut **tx)
    .await?;
    Ok(())
}
/// One that goes on from another keeps its model.
pub async fn add_session(
    tx: &mut Tx,
    chat_id: &str,
    bot_id: &str,
    previous: Option<&str>,
    carry_from: Option<i64>,
    room: bool,
) -> Res<String> {
    let id = new_id("s");
    let sql = "INSERT INTO sessions (id, chat_id, bot_id, previous_id, created_at, last_used_at, carry_from, room, model, effort) VALUES ($1,$2,$3,$4,$5,$5,$6,$7, \
               (SELECT model FROM sessions WHERE id = $4 AND $6 IS NOT NULL), (SELECT effort FROM sessions WHERE id = $4 AND $6 IS NOT NULL))";
    q!(sql, &id, chat_id, bot_id, previous, now(), carry_from, room).execute(&mut **tx).await?;
    Ok(id)
}
pub async fn session(tx: &mut Tx, id: &str) -> Res<Option<Session>> {
    let sql =
        "SELECT id, chat_id, bot_id, machine_id, harness, place, model, effort, native_id, carry_from, room FROM sessions WHERE id = $1";
    Ok(qa!(sql, id).fetch_optional(&mut **tx).await?)
}
pub async fn import(tx: &mut Tx, id: &str, i: &Imported<'_>) -> Res<()> {
    let sql = "UPDATE sessions SET machine_id = CASE WHEN $4::text IS NULL THEN NULL ELSE $2 END, harness = CASE WHEN $4::text IS NULL THEN NULL ELSE $3 END, native_id = $4, \
               title = $5, place = $6, carry = $7, last_used_at = $8 WHERE id = $1";
    q!(sql, id, i.machine_id, i.harness, i.native_id, i.title, &i.place, &i.carry, now()).execute(&mut **tx).await?;
    Ok(())
}
pub async fn carry(tx: &mut Tx, id: &str) -> Res<Option<String>> {
    let sql = "SELECT carry FROM sessions s WHERE id = $1 AND carry IS NOT NULL AND NOT EXISTS (SELECT 1 FROM inbox i WHERE i.session_id = s.id AND i.accepted)";
    Ok(qs!(sql, id).fetch_optional(&mut **tx).await?)
}
pub async fn set_carry(tx: &mut Tx, id: &str, carry: &str) -> Res<()> {
    q!("UPDATE sessions SET carry = $2 WHERE id = $1", id, carry).execute(&mut **tx).await?;
    Ok(())
}
pub async fn worked_in(tx: &mut Tx, chat_id: &str, bot_id: &str, place: &Value) -> Res<bool> {
    let sql = "SELECT EXISTS (SELECT 1 FROM sessions WHERE chat_id = $1 AND bot_id = $2 AND place @> $3)";
    Ok(qs!(sql, chat_id, bot_id, place).fetch_one(&mut **tx).await?)
}
pub async fn natives(db: &Db, machine_id: &str, harness: &str) -> Res<Vec<String>> {
    Ok(qs!("SELECT native_id FROM sessions WHERE machine_id = $1 AND harness = $2 AND native_id IS NOT NULL", machine_id, harness)
        .fetch_all(db)
        .await?)
}
pub async fn by_native(tx: &mut Tx, machine_id: &str, harness: &str, native_id: &str) -> Res<Option<Session>> {
    let sql = "SELECT id, chat_id, bot_id, machine_id, harness, place, model, effort, native_id, carry_from, room FROM sessions WHERE machine_id = $1 AND harness = $2 AND native_id = $3 LIMIT 1";
    Ok(qa!(sql, machine_id, harness, native_id).fetch_optional(&mut **tx).await?)
}
pub async fn use_session(tx: &mut Tx, chat_id: &str, bot_id: &str, id: &str, room: bool) -> Res<()> {
    let rev = tx.chat(chat_id).await?;
    let sql = if room {
        "UPDATE chat_bots SET room_session_id = $3, paused = false, rev = $4 WHERE chat_id = $1 AND bot_id = $2"
    } else {
        "UPDATE chat_bots SET session_id = $3, paused = false, rev = $4 WHERE chat_id = $1 AND bot_id = $2"
    };
    q!(sql, chat_id, bot_id, id, rev).execute(&mut **tx).await?;
    Ok(())
}
pub async fn end_room(tx: &mut Tx, chat_id: &str, bot_id: &str) -> Res<()> {
    q!("UPDATE chat_bots SET room_session_id = NULL WHERE chat_id = $1 AND bot_id = $2", chat_id, bot_id).execute(&mut **tx).await?;
    Ok(())
}
pub async fn finished_since(tx: &mut Tx, chat_id: &str, session_id: &str, most: i64) -> Res<Vec<String>> {
    let sql = "SELECT p.message_id FROM runs r JOIN replies p ON p.run_id = r.id WHERE r.chat_id = $1 AND r.session_id <> $2 AND r.ended_at > \
               (SELECT max(o.created_at) FROM runs o WHERE o.session_id = $2 AND EXISTS (SELECT 1 FROM inbox i WHERE i.run_id = o.id AND i.accepted)) \
               ORDER BY r.ended_at DESC LIMIT $3";
    Ok(qs!(sql, chat_id, session_id, most).fetch_all(&mut **tx).await?)
}
/// Which of these messages were written in this conversation.
pub async fn said_in(tx: &mut Tx, session_id: &str, messages: &[String]) -> Res<Vec<String>> {
    let sql = "SELECT p.message_id FROM replies p JOIN runs r ON r.id = p.run_id WHERE r.session_id = $1 AND p.message_id = ANY($2)";
    Ok(qs!(sql, session_id, messages).fetch_all(&mut **tx).await?)
}
pub async fn fill_session(tx: &mut Tx, id: &str, spec: &Spec, place: &Value, machine_id: Option<&str>) -> Res<()> {
    let sql = "UPDATE sessions SET machine_id = $2, harness = $3, place = $4, model = coalesce(model, $5), effort = coalesce(effort, $6), last_used_at = $7 WHERE id = $1";
    q!(sql, id, machine_id, &spec.harness, place, &spec.model, &spec.effort, now()).execute(&mut **tx).await?;
    Ok(())
}
pub async fn set_native(tx: &mut Tx, id: &str, native_id: &str) -> Res<()> {
    q!("UPDATE sessions SET native_id = $2 WHERE id = $1", id, native_id).execute(&mut **tx).await?;
    Ok(())
}
pub async fn told_of_panel(tx: &mut Tx, id: &str, upto: i64) -> Res<i64> {
    let sql = "UPDATE sessions s SET seen_panel = $2 FROM (SELECT id, seen_panel FROM sessions WHERE id = $1 FOR UPDATE) old WHERE s.id = old.id RETURNING old.seen_panel";
    Ok(qs!(sql, id, upto).fetch_one(&mut **tx).await?)
}
/// Notes what a conversation was told to be, and returns what it was told before.
pub async fn told_role(tx: &mut Tx, id: &str, role: &str) -> Res<Option<String>> {
    let sql = "UPDATE sessions s SET told_role = $2 FROM (SELECT id, told_role FROM sessions WHERE id = $1 FOR UPDATE) old WHERE s.id = old.id RETURNING old.told_role";
    Ok(qs!(sql, id, role).fetch_one(&mut **tx).await?)
}
/// The first message it was given, and whether it has heard anything yet.
pub async fn begun(tx: &mut Tx, id: &str) -> Res<(Option<i64>, bool)> {
    Ok(qa!("SELECT min(seq) FILTER (WHERE run_id IS NOT NULL), coalesce(bool_or(accepted), false) FROM inbox WHERE session_id = $1 AND NOT dropped", id).fetch_one(&mut **tx).await?)
}
/// How much was in it at the end of its last run, and how much fits: what the Harness said.
pub async fn fill(tx: &mut Tx, id: &str) -> Res<Option<(i64, i64)>> {
    let sql = "SELECT (usage->>'used')::bigint, coalesce((usage->>'size')::bigint, 0) FROM runs WHERE session_id = $1 AND usage->>'used' IS NOT NULL ORDER BY id DESC LIMIT 1";
    Ok(qa!(sql, id).fetch_optional(&mut **tx).await?)
}
/// It is another amount now than at the end of its last run. While one goes on, that one tells it.
pub async fn set_fill(tx: &mut Tx, id: &str, used: Option<i64>, size: Option<i64>) -> Res<()> {
    let Some(used) = used.filter(|n| *n >= 0) else { return Ok(()) };
    let Some(session) = session(tx, id).await? else { return Ok(()) };
    let rev = tx.chat(&session.chat_id).await?;
    let new = match size.filter(|n| *n > 0) {
        Some(size) => json!({"used": used, "size": size}),
        None => json!({"used": used}),
    };
    let sql = "UPDATE runs SET usage = usage || $2, rev = $3 WHERE ended_at IS NOT NULL AND usage->>'used' <> $4 \
               AND id = (SELECT id FROM runs WHERE session_id = $1 AND usage->>'used' IS NOT NULL ORDER BY id DESC LIMIT 1) \
               AND NOT EXISTS (SELECT 1 FROM runs WHERE session_id = $1 AND ended_at IS NULL)";
    if q!(sql, id, &new, rev, used.to_string()).execute(&mut **tx).await?.rows_affected() > 0 {
        q!("UPDATE chat_bots SET rev = $3 WHERE chat_id = $1 AND bot_id = $2", &session.chat_id, &session.bot_id, rev)
            .execute(&mut **tx)
            .await?;
    }
    Ok(())
}
/// It was made shorter after its last run.
pub async fn folded(tx: &mut Tx, id: &str) -> Res<()> {
    let sql = "UPDATE runs SET usage = coalesce(usage, '{}') || jsonb_build_object('shortened', coalesce((usage->>'shortened')::int, 0) + 1) \
               WHERE id = (SELECT id FROM runs WHERE session_id = $1 ORDER BY id DESC LIMIT 1)";
    q!(sql, id).execute(&mut **tx).await?;
    Ok(())
}
/// The runs of a conversation whose messages are still in it as they were: those after it was last made shorter. Not every program
/// says that it did so, but then much less is in it than before. Without those that are asked again.
pub async fn still_there(tx: &mut Tx, id: &str, asked: &[String]) -> Res<Vec<String>> {
    let sql = "WITH all_runs AS (SELECT id, usage, lag((usage->>'used')::bigint) OVER (ORDER BY id) AS before FROM runs WHERE session_id = $1), \
               last AS (SELECT greatest(max(id), (SELECT summary_upto FROM sessions WHERE id = $1), '') AS id FROM all_runs \
                 WHERE (usage->>'shortened')::int > 0 OR (usage->>'used')::bigint * 3 < before * 2) \
               SELECT r.id FROM all_runs r, last WHERE r.id > last.id AND EXISTS (SELECT 1 FROM inbox i WHERE i.run_id = r.id AND i.accepted) \
                 AND NOT EXISTS (SELECT 1 FROM inbox i WHERE i.run_id = r.id AND i.message_id = ANY($2))";
    Ok(qs!(sql, id, asked).fetch_all(&mut **tx).await?)
}
/// How much fits into the context of a model, as it was last told to this owner.
pub async fn window(tx: &mut Tx, owner_id: &str, harness: Option<&str>, model: &str) -> Res<Option<i64>> {
    let sql = "SELECT (usage->>'size')::bigint FROM runs WHERE billed_to = $1 AND ($2::text IS NULL OR spec->>'harness' = $2) AND spec->>'model' = $3 \
               AND usage->>'size' IS NOT NULL ORDER BY id DESC LIMIT 1";
    Ok(qs!(sql, owner_id, harness, model).fetch_optional(&mut **tx).await?)
}
/// The same for a Bot that uses the model its program begins with.
pub async fn window_here(tx: &mut Tx, chat_id: &str, bot_id: &str) -> Res<Option<i64>> {
    let sql = "SELECT (usage->>'size')::bigint FROM runs WHERE chat_id = $1 AND bot_id = $2 AND usage->>'size' IS NOT NULL ORDER BY id DESC LIMIT 1";
    Ok(qs!(sql, chat_id, bot_id).fetch_optional(&mut **tx).await?)
}
/// How the last run of a conversation was started, and what the program last told about its context.
pub async fn last_told(tx: &mut Tx, session_id: &str) -> Res<Option<(Value, Value)>> {
    let sql = "SELECT spec, coalesce((SELECT usage FROM runs WHERE session_id = $1 AND usage->>'used' IS NOT NULL ORDER BY id DESC LIMIT 1), '{}') \
               FROM runs WHERE session_id = $1 ORDER BY id DESC LIMIT 1";
    Ok(sqlx::query_as(sql).bind(session_id).fetch_optional(&mut **tx).await?)
}
/// Roughly how many tokens there are of what was said, done and shown in a conversation, and of its role: a token is a Chinese
/// character or four others, and about 1600 are a picture.
pub async fn weights(tx: &mut Tx, session_id: &str, role: &str) -> Res<[i64; 4]> {
    let sql = "WITH told AS (SELECT body FROM inbox WHERE session_id = $1 AND NOT dropped AND body IS NOT NULL), \
               done AS (SELECT p.body FROM runs r JOIN run_parts p ON p.run_id = r.id WHERE r.session_id = $1), \
               texts (n, t) AS (SELECT 1, body->>'text' FROM told UNION ALL SELECT 1, body->>'text' FROM done WHERE body->>'kind' = 'text' \
                 UNION ALL SELECT 2, concat(coalesce(body->>'command', body->>'title'), body->>'output', nullif(body->>'diffs', '[]')) FROM done WHERE body->>'kind' = 'step' \
                 UNION ALL SELECT 4, $2), \
               sums AS (SELECT n, sum((octet_length(t) - char_length(t)) / 2 + (char_length(t) - (octet_length(t) - char_length(t)) / 2) / 4)::bigint AS s FROM texts GROUP BY n), \
               shown AS (SELECT f FROM told, jsonb_array_elements(coalesce(body->'files', '[]')) f WHERE f->>'mime' LIKE 'image/%' \
                 UNION ALL SELECT f FROM done, jsonb_array_elements(coalesce(body->'pictures', '[]')) f) \
               SELECT ARRAY[coalesce((SELECT s FROM sums WHERE n = 1), 0), coalesce((SELECT s FROM sums WHERE n = 2), 0), \
                 (SELECT count(*) * 1600 FROM shown), coalesce((SELECT s FROM sums WHERE n = 4), 0)]";
    let all: Vec<i64> = sqlx::query_scalar(sql).bind(session_id).bind(role).fetch_one(&mut **tx).await?;
    Ok(all.try_into().unwrap_or_default())
}
pub async fn previous(tx: &mut Tx, id: &str) -> Res<Option<String>> {
    Ok(qs!("SELECT previous_id FROM sessions WHERE id = $1", id).fetch_one(&mut **tx).await?)
}
/// What was chosen for this Bot in its chats does not exist where it works now.
pub async fn forget_choices(tx: &mut Tx, chat_id: &str, bot_id: &str) -> Res<()> {
    let rev = tx.chat(chat_id).await?;
    let sql = "UPDATE chat_bots SET model = NULL, effort = NULL, rev = $3 WHERE chat_id = $1 AND bot_id = $2 AND (model IS NOT NULL OR effort IS NOT NULL)";
    q!(sql, chat_id, bot_id, rev).execute(&mut **tx).await?;
    Ok(())
}
pub async fn runs_in(tx: &mut Tx, id: &str) -> Res<i64> {
    Ok(qs!("SELECT count(*) FROM runs WHERE session_id = $1", id).fetch_one(&mut **tx).await?)
}
/// The files it changed in this conversation, those of the last runs first.
pub async fn edited(tx: &mut Tx, id: &str) -> Res<Vec<String>> {
    let sql = "SELECT path FROM runs r JOIN run_parts p ON p.run_id = r.id, jsonb_array_elements_text(p.body->'paths') path \
               WHERE r.session_id = $1 AND p.body->>'kind' = 'step' AND p.body->>'tool' = 'edit' AND p.body->>'status' = 'done' GROUP BY path ORDER BY max(r.id) DESC, path LIMIT 200";
    Ok(qs!(sql, id).fetch_all(&mut **tx).await?)
}
pub async fn is_used(tx: &mut Tx, id: &str) -> Res<bool> {
    Ok(qs!("SELECT EXISTS (SELECT 1 FROM inbox WHERE session_id = $1 AND NOT dropped)", id).fetch_one(&mut **tx).await?)
}
pub async fn answered(db: &Db, chat_id: &str) -> Res<i64> {
    Ok(qs!("SELECT count(*) FROM runs WHERE chat_id = $1 AND state = 'done'", chat_id).fetch_one(db).await?)
}
pub async fn ever_used(db: &Db, bot_id: &str) -> Res<bool> {
    Ok(qs!("SELECT EXISTS (SELECT 1 FROM inbox WHERE bot_id = $1)", bot_id).fetch_one(db).await?)
}
/// Every context in which something was said, with its first message for a title.
pub async fn sessions(db: &Db, chat_id: &str, bot_id: &str) -> Res<Vec<Value>> {
    let sql = "SELECT jsonb_build_object('id', s.id, 'created_at', s.created_at, 'last_used_at', s.last_used_at, 'model', s.model, 'from_seq', i.first, 'to_seq', i.last, \
               'title', coalesce(left(f.body->>'text', 200), s.title, ''), 'message_id', f.message_id, \
               'current', s.id = (SELECT session_id FROM chat_bots b WHERE b.chat_id = $1 AND b.bot_id = $2)) \
               FROM sessions s JOIN LATERAL (SELECT min(seq) AS first, max(seq) AS last FROM inbox WHERE session_id = s.id AND NOT dropped) i ON i.first IS NOT NULL OR s.title IS NOT NULL \
               LEFT JOIN LATERAL (SELECT body, message_id FROM inbox WHERE session_id = s.id AND NOT dropped ORDER BY seq LIMIT 1) f ON true \
               WHERE s.chat_id = $1 AND s.bot_id = $2 AND NOT s.room ORDER BY i.last DESC NULLS FIRST LIMIT 200";
    Ok(qs!(sql, chat_id, bot_id).fetch_all(db).await?)
}

// ---- inbox

pub async fn add_due(tx: &mut Tx, d: &NewDue<'_>) -> Res<()> {
    let rev = tx.chat(d.chat_id).await?;
    let sql = "INSERT INTO inbox (message_id, bot_id, turn, chat_id, seq, session_id, requested_by, root_id, via, hop, from_bot, hurry, created_at, rev, trace) \
               SELECT $1, $2, coalesce((SELECT max(turn) + 1 FROM inbox WHERE message_id = $1 AND bot_id = $2), 0), $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14";
    q!(
        sql,
        d.message_id,
        d.bot_id,
        d.chat_id,
        d.seq,
        d.session_id,
        d.requested_by,
        d.root_id,
        d.via,
        d.hop,
        d.from_bot,
        d.hurry,
        now(),
        rev,
        trace::current()
    )
    .execute(&mut **tx)
    .await?;
    Ok(())
}
pub async fn waiting(tx: &mut Tx, chat_id: &str, bot_id: &str) -> Res<Vec<Due>> {
    let sql = sql(DUE, "chat_id = $1 AND bot_id = $2 AND run_id IS NULL AND NOT dropped ORDER BY hurry DESC, seq, turn");
    Ok(qa!(sql, chat_id, bot_id).fetch_all(&mut **tx).await?)
}
/// What was heard last in this context.
pub async fn last_heard(tx: &mut Tx, session_id: &str) -> Res<Option<Due>> {
    Ok(qa!(sql(DUE, "session_id = $1 AND accepted ORDER BY seq DESC, turn DESC LIMIT 1"), session_id).fetch_optional(&mut **tx).await?)
}
pub async fn dues_of_message(tx: &mut Tx, id: &str) -> Res<Vec<Due>> {
    Ok(qa!(sql(DUE, "message_id = $1 AND NOT dropped ORDER BY bot_id, turn"), id).fetch_all(&mut **tx).await?)
}
pub async fn dues_of_run(tx: &mut Tx, id: &str) -> Res<Vec<Due>> {
    Ok(qa!(sql(DUE, "run_id = $1 ORDER BY seq, turn"), id).fetch_all(&mut **tx).await?)
}
pub async fn dues_of_root(tx: &mut Tx, id: &str) -> Res<Vec<Due>> {
    Ok(qa!(sql(DUE, "root_id = $1 AND NOT dropped ORDER BY seq, turn"), id).fetch_all(&mut **tx).await?)
}
pub async fn drop_due(tx: &mut Tx, d: &Due) -> Res<()> {
    let rev = tx.chat(&d.chat_id).await?;
    let sql = "UPDATE inbox SET dropped = true, rev = $4 WHERE message_id = $1 AND bot_id = $2 AND turn = $3 AND run_id IS NULL";
    q!(sql, &d.message_id, &d.bot_id, d.turn, rev).execute(&mut **tx).await?;
    Ok(())
}
pub async fn hurry(tx: &mut Tx, d: &Due) -> Res<()> {
    let rev = tx.chat(&d.chat_id).await?;
    let sql = "UPDATE inbox SET hurry = true, late = false, rev = $4 WHERE message_id = $1 AND bot_id = $2 AND turn = $3";
    q!(sql, &d.message_id, &d.bot_id, d.turn, rev).execute(&mut **tx).await?;
    Ok(())
}
const KEPT: &str = "FROM inbox i JOIN chat_bots b USING (chat_id, bot_id) WHERE i.bot_id = ANY($1) AND i.created_at < $2 \
                    AND i.run_id IS NULL AND NOT i.dropped AND NOT i.late AND NOT b.paused";
/// Where something waits for these Bots since before `before`, without anybody having halted them, and who asked for it.
pub async fn kept(db: &Db, bot_ids: &[String], before: i64) -> Res<Vec<(String, String)>> {
    let sql = format!("SELECT DISTINCT i.chat_id, i.requested_by {KEPT}");
    Ok(qa!(AssertSqlSafe(sql), bot_ids, before).fetch_all(db).await?)
}
pub async fn make_late(tx: &mut Tx, bot_ids: &[String], before: i64, chat_id: &str, user_id: &str) -> Res<bool> {
    let rev = tx.chat(chat_id).await?;
    let sql = format!(
        "UPDATE inbox SET late = true, rev = $5 WHERE chat_id = $3 AND requested_by = $4 \
         AND (message_id, bot_id, turn) IN (SELECT i.message_id, i.bot_id, i.turn {KEPT})"
    );
    Ok(q!(AssertSqlSafe(sql), bot_ids, before, chat_id, user_id, rev).execute(&mut **tx).await?.rows_affected() > 0)
}
pub async fn late(tx: &mut Tx, chat_id: &str, user_id: &str) -> Res<Vec<Due>> {
    let sql = sql(DUE, "chat_id = $1 AND requested_by = $2 AND late AND run_id IS NULL AND NOT dropped ORDER BY seq, turn");
    Ok(qa!(sql, chat_id, user_id).fetch_all(&mut **tx).await?)
}
pub async fn not_late(tx: &mut Tx, d: &Due) -> Res<()> {
    let rev = tx.chat(&d.chat_id).await?;
    let sql = "UPDATE inbox SET late = false, rev = $4 WHERE message_id = $1 AND bot_id = $2 AND turn = $3";
    q!(sql, &d.message_id, &d.bot_id, d.turn, rev).execute(&mut **tx).await?;
    Ok(())
}
pub async fn move_dues(tx: &mut Tx, chat_id: &str, bot_id: &str, session_id: &str) -> Res<()> {
    let rev = tx.chat(chat_id).await?;
    let sql = "UPDATE inbox SET session_id = $3, rev = $4 WHERE chat_id = $1 AND bot_id = $2 AND run_id IS NULL AND NOT dropped";
    q!(sql, chat_id, bot_id, session_id, rev).execute(&mut **tx).await?;
    Ok(())
}
/// It is told in the conversation of that run.
pub async fn assign(tx: &mut Tx, d: &Due, run_id: &str, root_id: &str, input: &Input) -> Res<()> {
    let rev = tx.chat(&d.chat_id).await?;
    let sql = "UPDATE inbox SET run_id = $4, session_id = (SELECT session_id FROM runs WHERE id = $4), root_id = $5, body = $6, rev = $7 WHERE message_id = $1 AND bot_id = $2 AND turn = $3";
    q!(sql, &d.message_id, &d.bot_id, d.turn, run_id, root_id, Json(input), rev).execute(&mut **tx).await?;
    Ok(())
}
pub async fn accept(tx: &mut Tx, run: &Run, message_id: &str, turn: i64) -> Res<()> {
    let rev = tx.chat(&run.chat_id).await?;
    let sql = "UPDATE inbox SET accepted = true, rev = $4 WHERE run_id = $1 AND message_id = $2 AND turn = $3 AND NOT accepted";
    q!(sql, &run.id, message_id, turn, rev).execute(&mut **tx).await?;
    Ok(())
}
pub async fn return_unread(tx: &mut Tx, run: &Run) -> Res<()> {
    let rev = tx.chat(&run.chat_id).await?;
    q!("UPDATE inbox SET run_id = NULL, body = NULL, rev = $2 WHERE run_id = $1 AND NOT accepted", &run.id, rev).execute(&mut **tx).await?;
    Ok(())
}
pub async fn idle_with_work(db: &Db) -> Res<Vec<(String, String)>> {
    let sql = format!(
        "SELECT DISTINCT i.chat_id, i.bot_id FROM inbox i JOIN chat_bots b USING (chat_id, bot_id) WHERE i.run_id IS NULL AND NOT i.dropped \
         AND NOT i.late AND NOT b.paused AND NOT EXISTS (SELECT 1 FROM runs r WHERE r.chat_id = i.chat_id AND r.bot_id = i.bot_id AND r.{ACTIVE})"
    );
    Ok(qa!(AssertSqlSafe(sql)).fetch_all(db).await?)
}

// ---- runs

pub async fn run(db: impl PgExecutor<'_>, id: &str) -> Res<Option<Run>> {
    Ok(qa!(sql(RUN, "id = $1"), id).fetch_optional(db).await?)
}
pub async fn active(tx: &mut Tx, chat_id: &str, bot_id: &str) -> Res<Option<Run>> {
    Ok(qa!(sql(RUN, &format!("chat_id = $1 AND bot_id = $2 AND {ACTIVE}")), chat_id, bot_id).fetch_optional(&mut **tx).await?)
}
pub async fn at_work(db: &Db, session_id: &str) -> Res<(Option<String>, Option<Run>)> {
    let machine: Option<Option<String>> = qs!("SELECT machine_id FROM sessions WHERE id = $1", session_id).fetch_optional(db).await?;
    let run = qa!(sql(RUN, &format!("session_id = $1 AND {ACTIVE}")), session_id).fetch_optional(db).await?;
    Ok((machine.flatten(), run))
}
pub async fn active_on(db: &Db, machine_id: &str) -> Res<Vec<Run>> {
    Ok(qa!(sql(RUN, &format!("machine_id = $1 AND {ACTIVE} ORDER BY id")), machine_id).fetch_all(db).await?)
}
pub async fn active_of_bot(db: &Db, bot_id: &str) -> Res<Vec<Run>> {
    Ok(qa!(sql(RUN, &format!("bot_id = $1 AND {ACTIVE} ORDER BY id")), bot_id).fetch_all(db).await?)
}
pub async fn outcomes(db: &Db, from: i64) -> Res<Vec<Value>> {
    let sql = "SELECT jsonb_build_object('state', state, 'reason', reason, 'count', count(*)) FROM runs WHERE created_at >= $1 GROUP BY state, reason ORDER BY count(*) DESC";
    Ok(qs!(sql, from).fetch_all(db).await?)
}
pub async fn add_run(tx: &mut Tx, n: &NewRun<'_>, trace: Option<&str>) -> Res<String> {
    let (id, rev) = (new_id("run"), tx.chat(n.chat_id).await?);
    let sql = "INSERT INTO runs (id, chat_id, bot_id, session_id, machine_id, journal_id, requested_by, decider_id, billed_to, root_id, upto_seq, api_id, spec, state, \
               created_at, progress_at, rev, trace) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,'starting',$14,$14,$15,$16)";
    let query = q!(
        sql,
        &id,
        n.chat_id,
        n.bot_id,
        n.session_id,
        n.machine_id,
        n.journal_id,
        n.requested_by,
        n.decider_id,
        n.billed_to,
        n.root_id,
        n.upto_seq
    );
    query.bind(n.api_id).bind(Json(n.spec)).bind(now()).bind(rev).bind(trace).execute(&mut **tx).await?;
    Ok(id)
}
pub async fn want(tx: &mut Tx, run: &Run) -> Res<()> {
    let rev = tx.chat(&run.chat_id).await?;
    q!("UPDATE runs SET wanted = wanted + 1, trace = coalesce($3, trace), rev = $2 WHERE id = $1", &run.id, rev, trace::current())
        .execute(&mut **tx)
        .await?;
    Ok(())
}
pub async fn stop(tx: &mut Tx, run: &Run, by: Option<&str>, yields: bool) -> Res<()> {
    // Once somebody really stopped it, making room does not turn that into going on.
    let sql = "UPDATE runs SET yields = CASE WHEN stop_requested THEN yields AND $3 ELSE $3 END, stop_requested = true, stopped_by = coalesce($2, stopped_by) WHERE id = $1";
    q!(sql, &run.id, by, yields).execute(&mut **tx).await?;
    Ok(())
}
/// It may do more or less from now on.
pub async fn permit(tx: &mut Tx, run: &Run, permission: Permission) -> Res<()> {
    let sql = "UPDATE runs SET spec = jsonb_set(spec, '{permission}', $2) WHERE id = $1";
    q!(sql, &run.id).bind(Json(permission)).execute(&mut **tx).await?;
    Ok(())
}
/// Waiting runs decided by this user: their rev is bumped when presence flips so open clients update immediately.
pub async fn waiting_chats_for_decider(db: &Db, user_id: &str) -> Res<Vec<String>> {
    Ok(qs!("SELECT DISTINCT chat_id FROM runs WHERE decider_id = $1 AND state = 'waiting' ORDER BY chat_id", user_id).fetch_all(db).await?)
}
pub async fn touch_waiting_decider(tx: &mut Tx, chat_id: &str, user_id: &str) -> Res<()> {
    let rev = tx.chat(chat_id).await?;
    q!("UPDATE runs SET rev = $3 WHERE chat_id = $1 AND decider_id = $2 AND state = 'waiting'", chat_id, user_id, rev)
        .execute(&mut **tx)
        .await?;
    Ok(())
}
/// Active waiting runs in a chat.
pub async fn waiting_in(conn: &mut crate::platform::Conn, chat_id: &str) -> Res<Vec<Run>> {
    Ok(qa!(sql(RUN, "chat_id = $1 AND state = 'waiting' ORDER BY created_at, id"), chat_id).fetch_all(&mut *conn).await?)
}
/// The latest open ask's title only (safe to share when transferring).
pub async fn ask_title(tx: &mut Tx, run_id: &str) -> Res<Option<String>> {
    let sql = "SELECT body->>'title' FROM run_parts WHERE run_id = $1 AND body->>'kind' = 'ask' AND body->'closed' IS DISTINCT FROM 'true' ORDER BY pos DESC LIMIT 1";
    Ok(qs!(sql, run_id).fetch_optional(&mut **tx).await?.flatten())
}
pub async fn set_state(tx: &mut Tx, run: &Run) -> Res<()> {
    let rev = tx.chat(&run.chat_id).await?;
    let sql = "UPDATE runs SET state = $2, reason = $3, detail = $4, usage = coalesce($5, usage), ver = $6, progress_at = $7, ended_at = $8, rev = $9, model = coalesce($10, model) WHERE id = $1";
    let ended = (!run.is_active()).then(now);
    q!(sql, &run.id, &run.state, &run.reason, &run.detail, &run.usage, run.ver, now(), ended, rev, &run.model).execute(&mut **tx).await?;
    Ok(())
}
pub async fn set_inventory(tx: &mut Tx, id: &str, inventory: &Inventory) -> Res<()> {
    q!("UPDATE runs SET inventory = $2 WHERE id = $1", id, Json(inventory)).execute(&mut **tx).await?;
    Ok(())
}
pub async fn inventory(db: &Db, id: &str) -> Res<Option<Value>> {
    let found: Option<Option<Value>> = qs!("SELECT inventory FROM runs WHERE id = $1", id).fetch_optional(db).await?;
    Ok(found.flatten())
}
pub async fn last_inventory(db: &Db, bot_id: &str, requester: &str) -> Res<Option<Value>> {
    let sql = "SELECT jsonb_build_object('inventory', inventory, 'at', created_at, 'harness', spec->>'harness', 'machine_id', machine_id) FROM runs \
               WHERE bot_id = $1 AND requested_by = $2 AND inventory IS NOT NULL ORDER BY id DESC LIMIT 1";
    Ok(qs!(sql, bot_id, requester).fetch_optional(db).await?)
}
/// Runs that have said nothing since `before` and were not marked for it yet.
pub async fn quiet(db: &Db, before: i64) -> Res<Vec<Run>> {
    Ok(qa!(sql(RUN, "state IN ('starting','running') AND reason IS NULL AND progress_at < $1 ORDER BY id"), before).fetch_all(db).await?)
}
/// Whether this gateway was the one to mark it. The next word of the run takes the mark away.
pub async fn mark_stalled(tx: &mut Tx, run: &Run, before: i64) -> Res<bool> {
    let rev = tx.chat(&run.chat_id).await?;
    let sql = "UPDATE runs SET reason = 'stalled', rev = $2 WHERE id = $1 AND state IN ('starting','running') AND reason IS NULL AND progress_at < $3";
    Ok(q!(sql, &run.id, rev, before).execute(&mut **tx).await?.rows_affected() > 0)
}
pub async fn inputs_and_answers(db: &Db, run_id: &str) -> Res<(Vec<Input>, Vec<Given>)> {
    let inputs: Vec<Json<Input>> =
        qs!("SELECT body FROM inbox WHERE run_id = $1 AND body IS NOT NULL ORDER BY seq, turn", run_id).fetch_all(db).await?;
    let answers: Vec<(i64, Json<Answer>)> = qa!("SELECT pos, answer FROM answers WHERE run_id = $1", run_id).fetch_all(db).await?;
    Ok((inputs.into_iter().map(|i| i.0).collect(), answers.into_iter().map(|(pos, a)| Given { pos, answer: a.0 }).collect()))
}
pub async fn machine_works_on(db: &Db, machine_id: &str, message_id: &str) -> Res<bool> {
    let sql = "SELECT EXISTS (SELECT 1 FROM inbox i JOIN runs r ON r.id = i.run_id WHERE i.message_id = $1 AND r.machine_id = $2)";
    Ok(qs!(sql, message_id, machine_id).fetch_one(db).await?)
}

// ---- done by a gateway itself

/// One run nobody has taken yet. Two gateways never get the same.
pub async fn claim(db: &Db, worker: &str, until: i64) -> Res<Option<Run>> {
    let sql = format!(
        "UPDATE runs SET worker = $1, lease_until = $2 WHERE id = (SELECT id FROM runs WHERE machine_id IS NULL AND {ACTIVE} AND worker IS NULL \
         ORDER BY id LIMIT 1 FOR UPDATE SKIP LOCKED) RETURNING id"
    );
    let id: Option<String> = qs!(AssertSqlSafe(sql), worker, until).fetch_optional(db).await?;
    match id {
        Some(id) => run(db, &id).await,
        None => Ok(None),
    }
}
pub async fn renew(db: &Db, worker: &str, ids: &[String], until: i64) -> Res<()> {
    if ids.is_empty() {
        return Ok(());
    }
    let sql = format!("UPDATE runs SET lease_until = $3 WHERE machine_id IS NULL AND {ACTIVE} AND worker = $1 AND id = ANY($2)");
    q!(AssertSqlSafe(sql), worker, ids, until).execute(db).await?;
    Ok(())
}
const LEFT: &str = "machine_id IS NULL AND state IN ('starting','running','waiting') AND lease_until < $1";
pub async fn left(db: impl PgExecutor<'_>, now: i64) -> Res<Vec<Run>> {
    Ok(qa!(sql(RUN, LEFT), now).fetch_all(db).await?)
}
/// What was under way when it ended will not be finished.
pub async fn close_steps(tx: &mut Tx, run: &Run) -> Res<()> {
    let rev = tx.chat(&run.chat_id).await?;
    let sql = "UPDATE run_parts SET body = body || CASE body->>'kind' WHEN 'step' THEN '{\"status\": \"failed\"}'::jsonb ELSE '{\"closed\": true}' END, rev = $2 \
               WHERE run_id = $1 AND (body->>'kind' = 'step' AND body->>'status' = 'running' OR body->>'kind' = 'ask' AND body->>'answer' IS NULL AND body->'closed' IS DISTINCT FROM 'true')";
    q!(sql, &run.id, rev).execute(&mut **tx).await?;
    Ok(())
}

/// One earlier run of a conversation: what it was given and what it answered.
#[derive(Debug, Clone, FromRow)]
pub struct Turn {
    pub run_id: String,
    pub inputs: Json<Vec<Input>>,
    pub text: String,
}
/// The conversation before a run, from what is summed up already.
pub async fn history(db: &Db, run: &Run) -> Res<(Option<String>, Vec<Turn>)> {
    let (summary, upto): (Option<String>, Option<String>) =
        qa!("SELECT summary, summary_upto FROM sessions WHERE id = $1", &run.session_id).fetch_one(db).await?;
    let sql = "SELECT r.id AS run_id, i.inputs, coalesce((SELECT string_agg(body->>'text', '' ORDER BY pos) FROM run_parts p WHERE p.run_id = r.id AND body->>'kind' = 'text'), '') AS text \
               FROM runs r JOIN LATERAL (SELECT jsonb_agg(body ORDER BY seq, turn) AS inputs FROM inbox WHERE run_id = r.id AND accepted AND body IS NOT NULL) i ON i.inputs IS NOT NULL \
               WHERE r.session_id = $1 AND r.id < $2 AND r.id > $3 ORDER BY r.id";
    Ok((summary, qa!(sql, &run.session_id, &run.id, upto.unwrap_or_default()).fetch_all(db).await?))
}
pub async fn sum_up(db: &Db, session_id: &str, summary: &str, upto: &str) -> Res<()> {
    q!("UPDATE sessions SET summary = $2, summary_upto = $3 WHERE id = $1", session_id, summary, upto).execute(db).await?;
    Ok(())
}

// ---- output

pub async fn add_reply(tx: &mut Tx, message_id: &str, run_id: &str, from_pos: i64) -> Res<()> {
    q!("INSERT INTO replies (message_id, run_id, from_pos) VALUES ($1,$2,$3)", message_id, run_id, from_pos).execute(&mut **tx).await?;
    Ok(())
}
pub async fn is_reply(tx: &mut Tx, message_id: &str) -> Res<bool> {
    Ok(qs!("SELECT EXISTS (SELECT 1 FROM replies WHERE message_id = $1)", message_id).fetch_one(&mut **tx).await?)
}
pub async fn replies(tx: &mut Tx, run_id: &str) -> Res<Vec<Reply>> {
    Ok(qa!("SELECT message_id, from_pos FROM replies WHERE run_id = $1 ORDER BY from_pos", run_id).fetch_all(&mut **tx).await?)
}
pub async fn of_reply(tx: &mut Tx, message_id: &str) -> Res<Option<String>> {
    Ok(qs!("SELECT run_id FROM replies WHERE message_id = $1", message_id).fetch_optional(&mut **tx).await?)
}
pub async fn set_parts(tx: &mut Tx, run: &Run, parts: &[Part]) -> Res<()> {
    if parts.is_empty() {
        return Ok(());
    }
    let rev = tx.chat(&run.chat_id).await?;
    let positions: Vec<i64> = parts.iter().map(|p| p.pos).collect();
    let bodies: Vec<Value> = parts.iter().map(|p| serde_json::to_value(&p.body)).collect::<Result<_, _>>()?;
    let sql = "INSERT INTO run_parts (run_id, pos, chat_id, body, rev) SELECT $1, p, $2, b, $3 FROM unnest($4::bigint[], $5::jsonb[]) AS x (p, b) \
               ON CONFLICT (run_id, pos) DO UPDATE SET body = excluded.body, rev = excluded.rev";
    q!(sql, &run.id, &run.chat_id, rev, positions, bodies).execute(&mut **tx).await?;
    Ok(())
}
pub async fn course(tx: &mut Tx, run_id: &str) -> Res<Vec<(i64, Value)>> {
    let sql = "SELECT pos, jsonb_build_object('kind', body->'kind', 'title', body->'title', 'tool', body->'tool', 'parent', body->'parent', \
               'text', CASE WHEN body->>'kind' = 'text' THEN body->'text' END) FROM run_parts WHERE run_id = $1 ORDER BY pos";
    Ok(qa!(sql, run_id).fetch_all(&mut **tx).await?)
}
/// The words a run was given.
pub async fn texts_given(tx: &mut Tx, run_id: &str) -> Res<Vec<String>> {
    Ok(qs!("SELECT body->>'text' FROM inbox WHERE run_id = $1 AND body IS NOT NULL ORDER BY seq, turn", run_id)
        .fetch_all(&mut **tx)
        .await?)
}
pub async fn ask_is_open(tx: &mut Tx, run: &Run, pos: i64) -> Res<bool> {
    let sql = "SELECT EXISTS (SELECT 1 FROM run_parts WHERE run_id = $1 AND pos = $2 AND body->>'kind' = 'ask' AND body->'closed' IS DISTINCT FROM 'true')";
    Ok(run.is_active() && qs!(sql, &run.id, pos).fetch_one(&mut **tx).await?)
}
pub async fn add_answer(tx: &mut Tx, run: &Run, pos: i64, answer: &Answer, by: &str) -> Res<bool> {
    let rev = tx.chat(&run.chat_id).await?;
    let sql = "INSERT INTO answers (run_id, pos, answer, user_id, created_at) VALUES ($1,$2,$3,$4,$5) ON CONFLICT DO NOTHING";
    if q!(sql, &run.id, pos, Json(answer), by, now()).execute(&mut **tx).await?.rows_affected() == 0 {
        return Ok(false);
    }
    q!("UPDATE run_parts SET rev = $3 WHERE run_id = $1 AND pos = $2", &run.id, pos, rev).execute(&mut **tx).await?;
    Ok(true)
}

// ---- for the page. A run belongs to the messages that show it.

/// `m` is the reply a run is shown in.
const RUNS: &str = "SELECT jsonb_strip_nulls(jsonb_build_object('id', r.id, 'bot_id', r.bot_id, 'session_id', r.session_id, 'goes_on', (SELECT true FROM sessions s WHERE s.id = r.session_id AND s.carry_from IS NOT NULL), 'state', r.state, 'reason', r.reason, \
    'detail', r.detail, 'requested_by', r.requested_by, 'decider_id', r.decider_id, 'stop_requested', r.stop_requested, 'yields', r.yields, 'created_at', r.created_at, \
    'progress_at', r.progress_at, 'ended_at', r.ended_at, 'usage', r.usage, 'model', r.spec->>'model', 'ran_on', r.model, 'effort', r.spec->>'effort', 'permission', r.spec->>'permission', \
    'replies', (SELECT jsonb_agg(jsonb_build_object('message_id', p.message_id, 'from_pos', p.from_pos) ORDER BY p.from_pos) FROM replies p WHERE p.run_id = r.id))) \
    FROM runs r WHERE r.chat_id = $1 AND ";
const SHOWN: &str =
    "EXISTS (SELECT 1 FROM replies p JOIN messages m ON m.id = p.message_id WHERE p.run_id = r.id AND m.seq >= $2 AND m.seq < $3)";
/// Steps go without their output, which can be long: the page asks for it when it is opened.
const PARTS: &str = "SELECT jsonb_build_object('run_id', x.run_id, 'pos', x.pos, 'body', (CASE WHEN x.body->>'kind' = 'step' THEN x.body - 'output' - 'diffs' - 'command' || \
    jsonb_build_object('more', length(x.body->>'output') > 0 OR jsonb_array_length(x.body->'diffs') > 0 OR x.body ? 'command') ELSE x.body END) || \
    CASE WHEN a.answer IS NULL THEN '{}'::jsonb ELSE jsonb_build_object('answer', a.answer, 'answered_by', a.user_id) END) \
    FROM run_parts x JOIN runs r ON r.id = x.run_id LEFT JOIN answers a ON a.run_id = x.run_id AND a.pos = x.pos WHERE x.chat_id = $1 AND ";
/// More than so many in one conversation are not told.
const MOST_BEHIND: usize = 50;
const DUES: &str = "SELECT jsonb_strip_nulls(jsonb_build_object('message_id', message_id, 'bot_id', bot_id, 'turn', turn, 'seq', seq, 'session_id', session_id, \
    'goes_on', (SELECT true FROM sessions s WHERE s.id = inbox.session_id AND s.carry_from IS NOT NULL), 'run_id', run_id, \
    'root_id', root_id, 'via', via, 'hop', hop, 'from_bot', from_bot, 'requested_by', requested_by, 'dropped', dropped, 'hurry', hurry, 'late', nullif(late, false))) FROM inbox WHERE chat_id = $1 AND via NOT IN ('background','letter') AND ";
const END: i64 = i64::MAX;

/// What was left running in the background on a computer, by conversation: this is all of it. The chats hear of what is different.
pub async fn set_behind(tx: &mut Tx, machine_id: &str, tasks: &[fan_protocol::Behind]) -> Res<()> {
    let ids: Vec<&str> = tasks.iter().map(|t| t.session_id.as_str()).collect();
    let sql = "SELECT id, chat_id, bot_id, coalesce(behind, '[]') FROM sessions WHERE machine_id = $1 AND (behind IS NOT NULL OR id = ANY($2)) ORDER BY chat_id, id";
    let held: Vec<(String, String, String, Value)> = qa!(sql, machine_id, &ids).fetch_all(&mut **tx).await?;
    for (id, chat_id, bot_id, before) in held {
        let list: Vec<Value> = tasks
            .iter()
            .filter(|t| t.session_id == id)
            .take(MOST_BEHIND)
            .map(|t| {
                let known = before.as_array().into_iter().flatten().find(|b| b["id"] == t.id && b["name"] == t.name);
                known.cloned().unwrap_or_else(|| json!({"id": t.id, "name": t.name, "at": now() - t.ms.max(0)}))
            })
            .collect();
        let list = Value::Array(list);
        if list == before {
            continue;
        }
        let rev = tx.chat(&chat_id).await?;
        q!("UPDATE sessions SET behind = nullif($2, '[]'::jsonb) WHERE id = $1", &id, &list).execute(&mut **tx).await?;
        q!("UPDATE chat_bots SET rev = $3 WHERE chat_id = $1 AND bot_id = $2", &chat_id, &bot_id, rev).execute(&mut **tx).await?;
    }
    Ok(())
}
pub async fn slots_news(db: impl PgExecutor<'_>, chat_id: &str, since: i64) -> Res<Vec<Value>> {
    let sql = "SELECT jsonb_build_object('bot_id', c.bot_id, 'session_id', c.session_id, 'model', c.model, 'effort', c.effort, 'permission', c.permission, 'directory', c.directory, \
               'branch', c.branch, 'paused', c.paused, 'previous_id', s.previous_id, 'goes_on', s.carry_from IS NOT NULL, 'session_model', s.model, 'session_effort', s.effort, 'session_title', s.title, 'context_limit', c.context_limit, 'compact_at', c.compact_at, 'repo', c.repo, 'shared', c.shared, 'show_quota', c.show_quota, 'for_members', c.for_members, \
               'context', (SELECT r.usage || jsonb_build_object('model', r.spec->>'model') FROM runs r WHERE r.session_id = c.session_id AND r.usage->>'used' IS NOT NULL ORDER BY r.id DESC LIMIT 1), \
               'behind', (SELECT jsonb_agg(b) FROM sessions o, jsonb_array_elements(o.behind) b WHERE o.id IN (c.session_id, c.room_session_id)), \
               'fresh', NOT EXISTS (SELECT 1 FROM inbox i WHERE i.session_id = c.session_id AND NOT i.dropped)) \
               FROM chat_bots c JOIN sessions s ON s.id = c.session_id WHERE c.chat_id = $1 AND c.rev > $2";
    Ok(qs!(sql, chat_id, since).fetch_all(db).await?)
}
pub async fn runs_news(db: impl PgExecutor<'_>, chat_id: &str, since: i64, from_seq: i64) -> Res<Vec<Value>> {
    let rest = format!("r.rev > $4 AND ({ACTIVE} OR {SHOWN}) ORDER BY r.id");
    Ok(qs!(sql(RUNS, &rest), chat_id, from_seq, END, since).fetch_all(db).await?)
}
pub async fn runs_between(db: impl PgExecutor<'_>, chat_id: &str, from_seq: i64, before: i64) -> Res<Vec<Value>> {
    Ok(qs!(sql(RUNS, &format!("{SHOWN} ORDER BY r.id")), chat_id, from_seq, before).fetch_all(db).await?)
}
pub async fn parts_news(db: impl PgExecutor<'_>, chat_id: &str, since: i64, from_seq: i64) -> Res<Vec<Value>> {
    let rest = format!("x.rev > $4 AND ({ACTIVE} OR {SHOWN}) ORDER BY x.run_id, x.pos");
    Ok(qs!(sql(PARTS, &rest), chat_id, from_seq, END, since).fetch_all(db).await?)
}
pub async fn parts_between(db: impl PgExecutor<'_>, chat_id: &str, from_seq: i64, before: i64) -> Res<Vec<Value>> {
    Ok(qs!(sql(PARTS, &format!("{SHOWN} ORDER BY x.run_id, x.pos")), chat_id, from_seq, before).fetch_all(db).await?)
}
pub async fn dues_news(db: impl PgExecutor<'_>, chat_id: &str, since: i64, from_seq: i64) -> Res<Vec<Value>> {
    Ok(qs!(sql(DUES, "rev > $2 AND (seq >= $3 OR (run_id IS NULL AND NOT dropped)) ORDER BY seq, turn"), chat_id, since, from_seq)
        .fetch_all(db)
        .await?)
}
pub async fn dues_between(db: impl PgExecutor<'_>, chat_id: &str, from_seq: i64, before: i64) -> Res<Vec<Value>> {
    Ok(qs!(sql(DUES, "seq >= $2 AND seq < $3 ORDER BY seq, turn"), chat_id, from_seq, before).fetch_all(db).await?)
}

// ---- for administrators

const ONE: &str = "r.id = $2";
pub async fn shown_run(db: &Db, chat_id: &str, id: &str) -> Res<Option<Value>> {
    Ok(qs!(sql(RUNS, ONE), chat_id, id).fetch_optional(db).await?)
}
pub async fn shown_parts(db: &Db, chat_id: &str, id: &str) -> Res<Vec<Value>> {
    Ok(qs!(sql(PARTS, "r.id = $2 ORDER BY x.pos"), chat_id, id).fetch_all(db).await?)
}
/// How many work, and how many messages wait for a Bot that is busy or away.
pub async fn load(db: &Db) -> Res<(i64, i64)> {
    let sql = "SELECT (SELECT count(*) FROM runs WHERE state IN ('starting','running','waiting')), \
               (SELECT count(*) FROM inbox WHERE run_id IS NULL AND NOT dropped AND via NOT IN ('background','letter'))";
    Ok(qa!(sql).fetch_one(db).await?)
}
/// When each began and ended; one that goes on has no end.
pub async fn spans(db: &Db, from: i64) -> Res<Vec<(i64, Option<i64>)>> {
    Ok(qa!("SELECT created_at, ended_at FROM runs WHERE created_at >= $1 OR coalesce(ended_at, $1) >= $1", from).fetch_all(db).await?)
}
pub async fn failed_since(db: &Db, from: i64) -> Res<i64> {
    Ok(qs!("SELECT count(*) FROM runs WHERE state IN ('failed','unknown') AND created_at >= $1", from).fetch_one(db).await?)
}
pub async fn listed(db: &Db, states: &[&str], user_id: Option<&str>, before: &str, most: i64) -> Res<Vec<Value>> {
    let sql = "SELECT jsonb_build_object('id', id, 'chat_id', chat_id, 'bot_id', bot_id, 'requested_by', requested_by, 'state', state, 'reason', reason, \
               'model', spec->>'model', 'created_at', created_at, 'ended_at', ended_at) FROM runs \
               WHERE state = ANY($1) AND ($2::text IS NULL OR requested_by = $2) AND ($3 = '' OR id < $3) ORDER BY id DESC LIMIT $4";
    Ok(qs!(sql, states, user_id, before, most).fetch_all(db).await?)
}
/// How many runs each user started, and how many bytes of the database they take.
pub async fn per_user(db: &Db) -> Res<Vec<(String, i64, i64)>> {
    let sql = "SELECT r.requested_by, count(*), coalesce(sum(p.bytes), 0)::bigint FROM runs r \
               LEFT JOIN (SELECT run_id, sum(pg_column_size(run_parts)) AS bytes FROM run_parts GROUP BY run_id) p ON p.run_id = r.id GROUP BY r.requested_by";
    Ok(qa!(sql).fetch_all(db).await?)
}
pub async fn part(db: &Db, run_id: &str, pos: i64) -> Res<Option<Value>> {
    Ok(qs!("SELECT body FROM run_parts WHERE run_id = $1 AND pos = $2", run_id, pos).fetch_optional(db).await?)
}
/// The computer a run was on, and a picture one of its steps looked at.
pub async fn picture(db: &Db, run_id: &str, pos: i64, n: i32) -> Res<Option<(Option<String>, Option<Value>)>> {
    let sql =
        "SELECT r.machine_id, p.body->'pictures'->$3 FROM run_parts p JOIN runs r ON r.id = p.run_id WHERE p.run_id = $1 AND p.pos = $2";
    Ok(qa!(sql, run_id, pos, n).fetch_optional(db).await?)
}
/// The copies of such pictures that computer has to keep: those since `since`.
pub async fn pictures_on(db: &Db, machine_id: &str, since: i64) -> Res<Vec<String>> {
    let sql = "SELECT x->>'held' FROM runs r JOIN run_parts p ON p.run_id = r.id, jsonb_array_elements(p.body->'pictures') x \
               WHERE r.machine_id = $1 AND r.created_at >= $2 AND p.body ? 'pictures'";
    Ok(qs!(sql, machine_id, since).fetch_all(db).await?)
}
pub async fn paths_of_skill(db: &Db, run_id: &str, name: &str) -> Res<Option<Vec<String>>> {
    let sql = "SELECT body->'paths' FROM run_parts WHERE run_id = $1 AND body->>'kind' = 'step' AND body->'source'->>'kind' = 'skill' \
               AND body->'source'->>'source' <> 'pack' AND body->'source'->>'name' = $2";
    let steps: Vec<Option<Json<Vec<String>>>> = qs!(sql, run_id, name).fetch_all(db).await?;
    Ok((!steps.is_empty()).then(|| steps.into_iter().flatten().flat_map(|s| s.0).collect()))
}
pub async fn named_file(db: &Db, chat_id: &str, bot_id: &str, path: &str) -> Res<bool> {
    let sql = "SELECT EXISTS (SELECT 1 FROM run_parts x JOIN runs r ON r.id = x.run_id WHERE r.chat_id = $1 AND r.bot_id = $2 AND r.spec->'limits'->'range' = 'null' \
               AND ((x.body->>'kind' = 'step' AND x.body->'paths' ? $3) OR (x.body->>'kind' = 'text' AND strpos(x.body->>'text', $3) > 0)))";
    Ok(qs!(sql, chat_id, bot_id, path).fetch_one(db).await?)
}
pub async fn any_active(tx: &mut Tx, chat_id: &str) -> Res<bool> {
    let sql = format!("SELECT EXISTS (SELECT 1 FROM runs r WHERE r.chat_id = $1 AND {ACTIVE})");
    Ok(qs!(AssertSqlSafe(sql), chat_id).fetch_one(&mut **tx).await?)
}
pub async fn erase(tx: &mut Tx, chat_id: &str) -> Res<()> {
    q!("DELETE FROM made_branches WHERE chat_id = $1", chat_id).execute(&mut **tx).await?;
    q!("DELETE FROM answers WHERE run_id IN (SELECT id FROM runs WHERE chat_id = $1)", chat_id).execute(&mut **tx).await?;
    q!("DELETE FROM run_parts WHERE chat_id = $1", chat_id).execute(&mut **tx).await?;
    q!("UPDATE inbox SET body = NULL WHERE chat_id = $1", chat_id).execute(&mut **tx).await?;
    q!("UPDATE sessions SET title = NULL, native_id = NULL WHERE chat_id = $1", chat_id).execute(&mut **tx).await?;
    Ok(())
}
