pub mod imports;

use std::collections::HashMap;

use serde_json::Value;
use sqlx::{AssertSqlSafe, FromRow, types::Json};

use super::{Filter, New, Want};
use crate::platform::{Conn, Res, Tx, new_id, now, q, qa, qs};

#[derive(Debug, Clone, FromRow)]
pub struct Memory {
    pub id: String,
    pub scope: String,
    pub place_id: String,
    pub owner_id: String,
    pub text: String,
    pub always: bool,
    pub pending: bool,
    pub by_kind: String,
    pub by_id: String,
    pub updated_at: i64,
}
const COLUMNS: &str = "m.id, m.scope, m.place_id, m.owner_id, m.text, m.always, m.pending, m.by_kind, m.by_id, m.updated_at";

/// As a page gets it. In a list long texts are only begun.
fn shown(text: &str) -> String {
    format!(
        "SELECT jsonb_strip_nulls(jsonb_build_object('id', m.id, 'scope', m.scope, 'place_id', m.place_id, 'text', {text}, 'long', length(m.text) > 300, \
         'always', m.always, 'pending', m.pending, 'by_kind', m.by_kind, 'by_id', m.by_id, 'source', m.source, 'created_at', m.created_at, 'updated_at', m.updated_at, \
         'deleted', m.deleted, 'mutes', '[]'::jsonb))"
    )
}

pub async fn get(conn: &mut Conn, id: &str) -> Res<Option<Memory>> {
    let sql = format!("SELECT {COLUMNS} FROM memories m WHERE m.id = $1 AND NOT m.deleted");
    Ok(qa!(AssertSqlSafe(sql), id).fetch_optional(conn).await?)
}
pub async fn row(conn: &mut Conn, id: &str) -> Res<Option<Value>> {
    let sql = format!("{} FROM memories m WHERE m.id = $1 AND NOT m.deleted", shown("m.text"));
    Ok(qs!(AssertSqlSafe(sql), id).fetch_optional(conn).await?)
}
/// The one with the same content that is still valid.
pub async fn same(conn: &mut Conn, scope: &str, place_id: &str, hash: &str) -> Res<Option<Memory>> {
    let sql = format!(
        "SELECT {COLUMNS} FROM memories m WHERE m.scope = $1 AND m.place_id = $2 AND m.hash = $3 AND NOT m.deleted AND m.void_at IS NULL"
    );
    Ok(qa!(AssertSqlSafe(sql), scope, place_id, hash).fetch_optional(conn).await?)
}
/// Somebody deleted the same.
pub async fn was_deleted(conn: &mut Conn, scope: &str, place_id: &str, hash: &str) -> Res<bool> {
    let sql = "SELECT EXISTS (SELECT 1 FROM memories WHERE scope = $1 AND place_id = $2 AND hash = $3 AND deleted)";
    Ok(qs!(sql, scope, place_id, hash).fetch_one(conn).await?)
}
pub async fn owned(conn: &mut Conn, owner_id: &str) -> Res<i64> {
    Ok(qs!("SELECT count(*) FROM memories WHERE owner_id = $1 AND NOT deleted", owner_id).fetch_one(conn).await?)
}

pub async fn add(tx: &mut Tx, new: &New<'_>, text: &str, hash: &str) -> Res<String> {
    let (id, rev, at) = (new_id("mem"), tx.user(new.owner_id).await?, now());
    let sql = "INSERT INTO memories (id, scope, place_id, owner_id, text, hash, always, pending, by_kind, by_id, source, created_at, updated_at, rev) \
               VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$12,$13)";
    let query = q!(sql, &id, new.scope, new.place_id, new.owner_id, text, hash, new.always, new.pending);
    query.bind(new.by.0).bind(new.by.1).bind(Json(&new.source)).bind(at).bind(rev).execute(&mut **tx).await?;
    Ok(id)
}
pub async fn set_text(tx: &mut Tx, memory: &Memory, text: &str, hash: &str) -> Res<()> {
    let rev = tx.user(&memory.owner_id).await?;
    q!("UPDATE memories SET text = $2, hash = $3, updated_at = $4, rev = $5 WHERE id = $1", &memory.id, text, hash, now(), rev)
        .execute(&mut **tx)
        .await?;
    Ok(())
}
pub async fn set(tx: &mut Tx, memory: &Memory, always: bool, pending: bool) -> Res<()> {
    let rev = tx.user(&memory.owner_id).await?;
    q!("UPDATE memories SET always = $2, pending = $3, rev = $4 WHERE id = $1", &memory.id, always, pending, rev)
        .execute(&mut **tx)
        .await?;
    Ok(())
}
/// The words are gone for good; that there was one stays, for the runs that had it. `known_again`: its fingerprint stays as well.
pub async fn delete(tx: &mut Tx, memory: &Memory, known_again: bool) -> Res<()> {
    let rev = tx.user(&memory.owner_id).await?;
    let sql = "UPDATE memories SET deleted = true, pending = false, text = '', hash = CASE WHEN $3 THEN hash ELSE '' END, source = '{}', rev = $2 WHERE id = $1";
    q!(sql, &memory.id, rev, known_again).execute(&mut **tx).await?;
    Ok(())
}
/// What somebody keeps for themself: everything, or only for one Bot.
pub async fn of_owner(tx: &mut Tx, owner_id: &str, bot_id: Option<&str>) -> Res<Vec<Memory>> {
    let sql = format!(
        "SELECT {COLUMNS} FROM memories m WHERE m.owner_id = $1 AND NOT m.deleted AND ($2::text IS NULL OR (m.scope = 'bot' AND m.place_id = $2) OR (m.scope = 'member' AND split_part(m.place_id, '/', 2) = $2))"
    );
    Ok(qa!(AssertSqlSafe(sql), owner_id, bot_id).fetch_all(&mut **tx).await?)
}
/// All of a group that is deleted. Somebody who has left it is not told; there is nothing of it on their pages.
pub async fn clear(tx: &mut Tx, chat_id: &str, locked: &[String]) -> Res<()> {
    let of_group = "scope IN ('member', 'intro', 'chat') AND split_part(place_id, '/', 1) = $1 AND NOT deleted";
    let gone = "deleted = true, pending = false, text = '', hash = '', source = '{}'";
    for user_id in locked {
        let rev = tx.user(user_id).await?;
        let sql = format!("UPDATE memories SET {gone}, rev = $3 WHERE {of_group} AND owner_id = $2");
        q!(AssertSqlSafe(sql), chat_id, user_id, rev).execute(&mut **tx).await?;
    }
    q!(AssertSqlSafe(format!("UPDATE memories SET {gone} WHERE {of_group}")), chat_id).execute(&mut **tx).await?;
    Ok(())
}
pub async fn waiting(conn: &mut Conn, scope: &str, place_id: &str) -> Res<i64> {
    let sql = "SELECT count(*) FROM memories WHERE scope = $1 AND place_id = $2 AND pending AND NOT deleted";
    Ok(qs!(sql, scope, place_id).fetch_one(conn).await?)
}

// ---- finding

/// `$1`: whose.
const REACH: &str = "m.owner_id = $1 AND m.scope IN ('bot', 'member', 'user', 'intro') AND NOT m.deleted AND m.void_at IS NULL";

/// How many there are, by place.
pub async fn counts(conn: &mut Conn, owner_id: &str) -> Res<Vec<Value>> {
    let sql = format!(
        "SELECT jsonb_build_object('scope', m.scope, 'place_id', m.place_id, 'count', count(*) FILTER (WHERE NOT m.pending), 'pending', count(*) FILTER (WHERE m.pending)) \
         FROM memories m WHERE {REACH} GROUP BY m.scope, m.place_id"
    );
    Ok(qs!(AssertSqlSafe(sql), owner_id).fetch_all(conn).await?)
}
pub async fn list(conn: &mut Conn, owner_id: &str, f: &Filter<'_>, most: i64) -> Res<Vec<Value>> {
    let sql = format!(
        "{} FROM memories m WHERE {REACH} AND ($2::text IS NULL OR m.scope = $2) AND ($3::text IS NULL OR m.place_id = $3) \
         AND ($4 = '' OR strpos(lower(m.text), lower($4)) > 0) AND m.pending = $5 ORDER BY m.always DESC, m.updated_at DESC, m.id DESC OFFSET $6 LIMIT $7",
        shown("left(m.text, 300)")
    );
    Ok(qs!(AssertSqlSafe(sql), owner_id, f.scope, f.place_id, f.find, f.pending, f.skip, most).fetch_all(conn).await?)
}

/// Those of these places with the most and the rarest of these words first. In a round those
/// that always go along come before them.
pub async fn fitting(conn: &mut Conn, places: &[String], want: &Want<'_>, most: i64) -> Res<Vec<Memory>> {
    let (words, always, not, all, skip): (&[String], bool, &[String], bool, i64) = match want {
        Want::Round { words, not } => (words, true, not, false, 0),
        Want::Words(words) => (words, false, &[], false, 0),
        Want::All { skip } => (&[], false, &[], true, *skip),
    };
    let sql = format!(
        "WITH own AS (SELECT {COLUMNS} FROM memories m WHERE m.scope || ':' || m.place_id = ANY($1) AND NOT m.deleted AND NOT m.pending AND m.void_at IS NULL \
                      AND NOT m.id = ANY($4)), \
              hits AS (SELECT own.id, w.word FROM own, unnest($2::text[]) w(word) WHERE strpos(lower(own.text), w.word) > 0), \
              worth AS (SELECT word, ln(1 + (SELECT count(*) FROM own)::float8 / count(*)) AS n FROM hits GROUP BY word), \
              scores AS (SELECT hits.id, sum(worth.n) AS score FROM hits JOIN worth USING (word) GROUP BY hits.id) \
         SELECT {COLUMNS} FROM own m LEFT JOIN scores s ON s.id = m.id WHERE ($3 AND m.always) OR s.score > 0 OR $5 \
         ORDER BY ($3 AND m.always) DESC, s.score DESC NULLS LAST, m.updated_at DESC, m.id OFFSET $6 LIMIT $7"
    );
    Ok(qa!(AssertSqlSafe(sql), places, words, always, not, all, skip, most).fetch_all(conn).await?)
}

/// How many memories a Bot has there, and in how many of them each of these words is. Of words in none it says nothing.
pub async fn spread(conn: &mut Conn, places: &[String], words: &[String]) -> Res<(i64, HashMap<String, i64>)> {
    let sql = "WITH own AS (SELECT lower(m.text) AS text FROM memories m WHERE m.scope || ':' || m.place_id = ANY($1) AND NOT m.deleted AND NOT m.pending AND m.void_at IS NULL) \
               SELECT w.word, (SELECT count(*) FROM own WHERE strpos(own.text, w.word) > 0) AS there, (SELECT count(*) FROM own) AS every FROM unnest($2::text[]) w(word)";
    let rows: Vec<(String, i64, i64)> = qa!(sql, places, words).fetch_all(conn).await?;
    Ok((rows.first().map_or(0, |r| r.2), rows.into_iter().filter(|r| r.1 > 0).map(|r| (r.0, r.1)).collect()))
}

// ---- what a page is told without asking

pub async fn user_news(conn: &mut Conn, owner_id: &str, since: i64) -> Res<Option<Value>> {
    let sql = "SELECT jsonb_build_object('rev', max(rev), 'pending', count(*) FILTER (WHERE pending AND NOT deleted), \
               'bots', (SELECT coalesce(jsonb_object_agg(b.place_id, b.n), '{}') FROM (SELECT place_id, count(*) AS n FROM memories \
                        WHERE owner_id = $1 AND scope IN ('bot', 'member') AND NOT deleted GROUP BY place_id) b)) \
               FROM memories WHERE owner_id = $1 AND scope IN ('bot', 'member', 'user', 'intro') HAVING max(rev) > $2";
    Ok(qs!(sql, owner_id, since).fetch_optional(conn).await?)
}

// ---- what a run was given

pub async fn used(tx: &mut Tx, chat_id: &str, run_id: &str, ids: &[String]) -> Res<()> {
    let rev = tx.chat(chat_id).await?;
    let sql = "INSERT INTO memory_uses (run_id, memory_id, chat_id, used_at, rev) SELECT $1, id, $2, $3, $4 FROM unnest($5::text[]) id ON CONFLICT DO NOTHING";
    q!(sql, run_id, chat_id, now(), rev, ids).execute(&mut **tx).await?;
    Ok(())
}
/// The Bot wrote it down in this run.
pub async fn wrote(tx: &mut Tx, chat_id: &str, run_id: &str, id: &str, instead: bool) -> Res<()> {
    let rev = tx.chat(chat_id).await?;
    let sql = "INSERT INTO memory_uses (run_id, memory_id, chat_id, used_at, rev, given, saved, instead) VALUES ($1, $2, $3, $4, $5, false, true, $6) ON CONFLICT DO NOTHING";
    q!(sql, run_id, id, chat_id, now(), rev, instead).execute(&mut **tx).await?;
    Ok(())
}
/// It took back what it had written down in the same run, which then is nothing to tell.
pub async fn took_back(tx: &mut Tx, chat_id: &str, run_id: &str, id: &str) -> Res<()> {
    let rev = tx.chat(chat_id).await?;
    q!("UPDATE memory_uses SET saved = false, rev = $3 WHERE run_id = $1 AND memory_id = $2 AND saved", run_id, id, rev)
        .execute(&mut **tx)
        .await?;
    Ok(())
}
/// Per run how many it was given and how many it wrote down; of the runs where that changed after `since`, or of these.
pub async fn uses(conn: &mut Conn, chat_id: &str, since: i64, runs: Option<&[String]>) -> Res<Vec<Value>> {
    let sql = "SELECT jsonb_build_object('run_id', run_id, 'count', count(*) FILTER (WHERE given), 'saved', count(*) FILTER (WHERE saved)) FROM memory_uses WHERE chat_id = $1 AND ($3::text[] IS NULL OR run_id = ANY($3)) \
               GROUP BY run_id HAVING max(rev) > $2 ORDER BY run_id";
    Ok(qs!(sql, chat_id, since, runs).fetch_all(conn).await?)
}
pub async fn given(conn: &mut Conn, runs: &[String]) -> Res<Vec<String>> {
    let sql = "SELECT DISTINCT u.memory_id FROM memory_uses u JOIN memories m ON m.id = u.memory_id WHERE u.run_id = ANY($1) AND m.updated_at <= u.used_at";
    Ok(qs!(sql, runs).fetch_all(conn).await?)
}
/// What it was given, or with `saved` what it wrote down.
pub async fn of_run(conn: &mut Conn, run_id: &str, owner_id: &str, saved: bool) -> Res<Vec<Value>> {
    let sql = format!(
        "SELECT x.row || jsonb_build_object('changed', x.updated_at > x.used_at, 'instead', x.instead) FROM (SELECT ({} FROM (SELECT) one) AS row, m.updated_at, u.used_at, u.instead, m.always, m.id \
         FROM memory_uses u JOIN memories m ON m.id = u.memory_id WHERE u.run_id = $1 AND m.owner_id = $2 AND CASE WHEN $3 THEN u.saved ELSE u.given END) x \
         ORDER BY x.always DESC, x.id",
        shown("m.text")
    );
    Ok(qs!(AssertSqlSafe(sql), run_id, owner_id, saved).fetch_all(conn).await?)
}
