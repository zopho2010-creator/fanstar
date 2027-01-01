use std::collections::HashMap;

use serde_json::{Value, json};
use sqlx::{FromRow, PgExecutor, types::Json};

use super::{Pack, Plan};
use crate::platform::{Db, Res, Tx, now, q, qa, qs};

/// With the content of the version in use.
#[derive(Debug, Clone, FromRow)]
pub struct Ability {
    pub id: String,
    pub kind: String,
    pub name: String,
    pub about: String,
    pub license: String,
    pub looks: bool,
    pub hash: String,
    pub body: Json<Value>,
}
pub struct Row<'a> {
    pub id: &'a str,
    pub owner_id: &'a str,
    pub kind: &'a str,
    pub name: &'a str,
    pub about: &'a str,
    pub license: &'a str,
    pub source: &'a str,
    pub only_for: Option<&'a str>,
    pub looks: bool,
    pub by: Option<&'a str>,
    pub why: &'a str,
}

macro_rules! ability {
    ($rest:literal) => {
        concat!(
            "SELECT a.id, a.kind, a.name, a.about, a.license, a.looks, v.hash, v.body FROM abilities a JOIN ability_versions v ON v.ability_id = a.id AND v.version = a.version ",
            "WHERE a.owner_id = $1 AND a.removed_at IS NULL AND ",
            $rest
        )
    };
}

pub async fn abilities(db: impl PgExecutor<'_>, owner_id: &str, since: i64) -> Res<Vec<Value>> {
    let sql = "SELECT jsonb_build_object('id', a.id, 'kind', a.kind, 'name', a.name, 'about', a.about, 'license', a.license, 'source', a.source, 'only_for', a.only_for, \
               'looks', a.looks, 'version', a.version, 'proposed_by', a.proposed_by, 'why', a.why, 'removed', a.removed_at IS NOT NULL, \
               'secrets', (SELECT coalesce(jsonb_agg(jsonb_build_object('name', n, 'set', EXISTS (SELECT 1 FROM ability_secrets s WHERE s.ability_id = a.id AND s.name = n)) ORDER BY n), '[]') \
               FROM jsonb_array_elements_text(v.needs) n)) \
               FROM abilities a JOIN ability_versions v ON v.ability_id = a.id AND v.version = a.version WHERE a.owner_id = $1 AND a.rev > $2 ORDER BY a.id";
    Ok(qs!(sql, owner_id, since).fetch_all(db).await?)
}
pub async fn versions(db: &Db, owner_id: &str, id: &str) -> Res<Vec<Value>> {
    let sql = "SELECT jsonb_build_object('version', v.version, 'created_at', v.created_at) FROM ability_versions v JOIN abilities a ON a.id = v.ability_id \
               WHERE a.owner_id = $1 AND a.id = $2 AND a.removed_at IS NULL ORDER BY v.version DESC";
    Ok(qs!(sql, owner_id, id).fetch_all(db).await?)
}
pub async fn body(db: &Db, owner_id: &str, id: &str, version: Option<i32>) -> Res<Option<(i32, Value)>> {
    let sql = "SELECT v.version, v.body FROM ability_versions v JOIN abilities a ON a.id = v.ability_id \
               WHERE a.owner_id = $1 AND a.id = $2 AND a.removed_at IS NULL AND v.version = coalesce($3, a.version)";
    Ok(qa!(sql, owner_id, id, version).fetch_optional(db).await?)
}
pub async fn ability(tx: &mut Tx, owner_id: &str, id: &str) -> Res<Option<Ability>> {
    Ok(qa!(ability!("a.id = $2 AND a.proposed_by IS NULL"), owner_id, id).fetch_optional(&mut **tx).await?)
}
pub async fn proposal(tx: &mut Tx, owner_id: &str, id: &str) -> Res<Option<Ability>> {
    Ok(qa!(ability!("a.id = $2 AND a.proposed_by IS NOT NULL"), owner_id, id).fetch_optional(&mut **tx).await?)
}
/// The same thing, proposed before and not decided yet.
pub async fn proposed(tx: &mut Tx, owner_id: &str, kind: &str, name: &str, hash: &str) -> Res<Option<Ability>> {
    let sql = ability!("a.kind = $2 AND a.name = $3 AND v.hash = $4 AND a.proposed_by IS NOT NULL LIMIT 1");
    Ok(qa!(sql, owner_id, kind, name, hash).fetch_optional(&mut **tx).await?)
}
pub async fn named(tx: &mut Tx, owner_id: &str, kind: &str, name: &str) -> Res<Option<Ability>> {
    Ok(qa!(ability!("a.kind = $2 AND a.name = $3 AND a.proposed_by IS NULL"), owner_id, kind, name).fetch_optional(&mut **tx).await?)
}
pub async fn some(db: impl PgExecutor<'_>, owner_id: &str, ids: &[String]) -> Res<Vec<Ability>> {
    Ok(qa!(ability!("a.id = ANY($2) AND a.proposed_by IS NULL ORDER BY a.name"), owner_id, ids).fetch_all(db).await?)
}
pub async fn is_own(tx: &mut Tx, owner_id: &str, id: &str) -> Res<bool> {
    Ok(qs!("SELECT EXISTS (SELECT 1 FROM abilities WHERE owner_id = $1 AND id = $2 AND removed_at IS NULL)", owner_id, id)
        .fetch_one(&mut **tx)
        .await?)
}
pub async fn count(tx: &mut Tx, owner_id: &str) -> Res<i64> {
    Ok(qs!("SELECT count(*) FROM abilities WHERE owner_id = $1 AND removed_at IS NULL", owner_id).fetch_one(&mut **tx).await?)
}
pub async fn add(tx: &mut Tx, r: &Row<'_>, rev: i64) -> Res<()> {
    let sql = "INSERT INTO abilities (id, owner_id, kind, name, about, license, source, only_for, looks, proposed_by, why, created_at, rev) \
               VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13)";
    q!(sql, r.id, r.owner_id, r.kind, r.name, r.about, r.license, r.source, r.only_for, r.looks, r.by, r.why, now(), rev)
        .execute(&mut **tx)
        .await?;
    Ok(())
}
pub async fn edit(tx: &mut Tx, id: &str, about: Option<&str>, license: Option<&str>, looks: Option<bool>, rev: i64) -> Res<()> {
    let sql = "UPDATE abilities SET about = coalesce($2, about), license = coalesce($3, license), looks = coalesce($4, looks), rev = $5 WHERE id = $1";
    q!(sql, id, about, license, looks, rev).execute(&mut **tx).await?;
    Ok(())
}
pub async fn accept(tx: &mut Tx, id: &str, rev: i64) -> Res<()> {
    q!("UPDATE abilities SET proposed_by = NULL, rev = $2 WHERE id = $1", id, rev).execute(&mut **tx).await?;
    Ok(())
}
/// Where a proposal went that became a version of another ability.
pub async fn accepted_into(tx: &mut Tx, owner_id: &str, id: &str) -> Res<Option<String>> {
    let sql = "SELECT b.id FROM abilities a JOIN ability_versions v ON v.ability_id = a.id \
               JOIN abilities b ON b.owner_id = a.owner_id AND b.kind = a.kind AND b.name = a.name AND b.removed_at IS NULL AND b.proposed_by IS NULL \
               JOIN ability_versions w ON w.ability_id = b.id AND w.hash = v.hash \
               WHERE a.owner_id = $1 AND a.id = $2 AND a.proposed_by IS NOT NULL AND a.removed_at IS NOT NULL";
    Ok(qs!(sql, owner_id, id).fetch_optional(&mut **tx).await?)
}
pub async fn remove(tx: &mut Tx, id: &str, rev: i64) -> Res<()> {
    forget_secrets(tx, id).await?;
    q!("UPDATE abilities SET removed_at = $2, rev = $3 WHERE id = $1", id, now(), rev).execute(&mut **tx).await?;
    Ok(())
}

// versions

pub async fn newest(tx: &mut Tx, id: &str) -> Res<i32> {
    Ok(qs!("SELECT coalesce(max(version), 0) FROM ability_versions WHERE ability_id = $1", id).fetch_one(&mut **tx).await?)
}
pub async fn version_of(tx: &mut Tx, id: &str, hash: &str) -> Res<Option<i32>> {
    Ok(qs!("SELECT version FROM ability_versions WHERE ability_id = $1 AND hash = $2", id, hash).fetch_optional(&mut **tx).await?)
}
pub async fn add_version(tx: &mut Tx, id: &str, version: i32, hash: &str, body: &Value, needs: &Value) -> Res<()> {
    let sql = "INSERT INTO ability_versions (ability_id, version, hash, body, needs, created_at) VALUES ($1,$2,$3,$4,$5,$6)";
    q!(sql, id, version, hash, body, needs, now()).execute(&mut **tx).await?;
    Ok(())
}
/// False when there is no such version.
pub async fn use_version(tx: &mut Tx, id: &str, version: i32, rev: i64) -> Res<bool> {
    let sql = "UPDATE abilities SET version = $2, rev = $3 WHERE id = $1 AND EXISTS (SELECT 1 FROM ability_versions WHERE ability_id = $1 AND version = $2)";
    Ok(q!(sql, id, version, rev).execute(&mut **tx).await?.rows_affected() > 0)
}
pub async fn skill(db: &Db, owner_id: &str, hash: &str) -> Res<Option<Value>> {
    let sql = "SELECT v.body FROM ability_versions v JOIN abilities a ON a.id = v.ability_id \
               WHERE a.owner_id = $1 AND a.kind = 'skill' AND a.proposed_by IS NULL AND v.hash = $2 LIMIT 1";
    Ok(qs!(sql, owner_id, hash).fetch_optional(db).await?)
}
pub async fn programs(db: &Db, owner_id: &str) -> Res<HashMap<String, String>> {
    let sql = "SELECT a.id, v.body->>'command' FROM abilities a JOIN ability_versions v ON v.ability_id = a.id AND v.version = a.version \
               WHERE a.owner_id = $1 AND a.kind = 'mcp' AND a.removed_at IS NULL AND a.proposed_by IS NULL AND v.body->>'command' <> ''";
    let rows: Vec<(String, String)> = qa!(sql, owner_id).fetch_all(db).await?;
    Ok(rows.into_iter().collect())
}

// secrets

pub async fn forget_secrets(tx: &mut Tx, id: &str) -> Res<()> {
    q!("DELETE FROM ability_secrets WHERE ability_id = $1", id).execute(&mut **tx).await?;
    Ok(())
}
pub async fn set_secret(tx: &mut Tx, id: &str, name: &str, sealed: Option<&[u8]>, rev: i64) -> Res<()> {
    let query = match sealed {
        Some(sealed) => q!(
            "INSERT INTO ability_secrets (ability_id, name, value) VALUES ($1,$2,$3) ON CONFLICT (ability_id, name) DO UPDATE SET value = $3",
            id,
            name,
            sealed
        ),
        None => q!("DELETE FROM ability_secrets WHERE ability_id = $1 AND name = $2", id, name),
    };
    query.execute(&mut **tx).await?;
    q!("UPDATE abilities SET rev = $2 WHERE id = $1", id, rev).execute(&mut **tx).await?;
    Ok(())
}
pub async fn secrets(db: &Db, owner_id: &str, ids: &[String]) -> Res<Vec<(String, String, Vec<u8>)>> {
    let sql = "SELECT s.ability_id, s.name, s.value FROM ability_secrets s JOIN abilities a ON a.id = s.ability_id WHERE a.owner_id = $1 AND a.id = ANY($2)";
    Ok(qa!(sql, owner_id, ids).fetch_all(db).await?)
}

// packs

pub async fn packs(db: impl PgExecutor<'_>, owner_id: &str, since: i64) -> Res<Vec<Value>> {
    let sql = "SELECT jsonb_build_object('id', id, 'name', name, 'items', items, 'removed', removed_at IS NOT NULL) FROM packs \
               WHERE owner_id = $1 AND rev > $2 ORDER BY id";
    Ok(qs!(sql, owner_id, since).fetch_all(db).await?)
}
pub async fn briefs(db: impl PgExecutor<'_>, ids: &[String]) -> Res<HashMap<String, Value>> {
    let rows: Vec<(String, Value)> =
        qa!("SELECT id, jsonb_build_object('id', id, 'name', name) FROM packs WHERE id = ANY($1)", ids).fetch_all(db).await?;
    Ok(rows.into_iter().collect())
}
pub async fn pack(db: impl PgExecutor<'_>, owner_id: &str, id: &str) -> Res<Option<Pack>> {
    let sql = "SELECT to_jsonb(p) FROM packs p WHERE owner_id = $1 AND id = $2";
    let row: Option<Json<Pack>> = qs!(sql, owner_id, id).fetch_optional(db).await?;
    Ok(row.map(|r| r.0))
}
pub async fn pack_named(tx: &mut Tx, owner_id: &str, name: &str) -> Res<Option<Pack>> {
    let sql = "SELECT to_jsonb(p) FROM packs p WHERE owner_id = $1 AND lower(name) = lower($2) AND removed_at IS NULL";
    let row: Option<Json<Pack>> = qs!(sql, owner_id, name).fetch_optional(&mut **tx).await?;
    Ok(row.map(|r| r.0))
}
pub async fn save_pack(tx: &mut Tx, owner_id: &str, id: &str, p: &Plan, rev: i64) -> Res<()> {
    let sql = "INSERT INTO packs (id, owner_id, name, items, created_at, rev) VALUES ($1,$2,$3,$4,$5,$6) \
               ON CONFLICT (id) DO UPDATE SET name = $3, items = $4, rev = $6";
    q!(sql, id, owner_id, &p.name, json!(p.items), now(), rev).execute(&mut **tx).await?;
    Ok(())
}
pub async fn remove_pack(tx: &mut Tx, owner_id: &str, id: &str, rev: i64) -> Res<bool> {
    let sql = "UPDATE packs SET removed_at = $3, rev = $4 WHERE owner_id = $1 AND id = $2 AND removed_at IS NULL";
    Ok(q!(sql, owner_id, id, now(), rev).execute(&mut **tx).await?.rows_affected() > 0)
}
pub async fn leave_packs(tx: &mut Tx, owner_id: &str, ability_id: &str, rev: i64) -> Res<()> {
    q!("UPDATE packs SET items = items - $2, rev = $3 WHERE owner_id = $1 AND items ? $2", owner_id, ability_id, rev)
        .execute(&mut **tx)
        .await?;
    Ok(())
}
