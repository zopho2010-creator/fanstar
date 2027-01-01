use serde_json::Value;
use sqlx::FromRow;

use crate::platform::{Conn, Db, Res, Tx, new_id, now, q, qa, qs};

// ---- market, disabling, indexes and reports

#[derive(Debug, Clone, FromRow)]
pub struct ComponentMeta {
    pub id: String,
    pub author_id: Option<String>,
    pub origin_author: Option<String>,
    pub origin_source: Option<String>,
    pub disabled_at: Option<i64>,
    pub disabled_reason: Option<String>,
    pub listed_state: Option<String>,
    pub listed_version: Option<i64>,
}

pub async fn component_meta(conn: &mut Conn, id: &str) -> Res<Option<ComponentMeta>> {
    let sql = "SELECT c.id, c.author_id, c.origin_author, c.origin_source, c.disabled_at, c.disabled_reason, ml.state AS listed_state, ml.version AS listed_version \
               FROM components c LEFT JOIN market_listings ml ON ml.component_id = c.id WHERE c.id = $1";
    Ok(qa!(sql, id).fetch_optional(conn).await?)
}

pub async fn component_used_by_user(conn: &mut Conn, user_id: &str, component_id: &str, chats: &[String]) -> Res<bool> {
    let in_lib: bool = qs!("SELECT EXISTS (SELECT 1 FROM library WHERE user_id = $1 AND component_id = $2)", user_id, component_id)
        .fetch_one(&mut *conn)
        .await?;
    if in_lib {
        return Ok(true);
    }
    Ok(qs!("SELECT EXISTS (SELECT 1 FROM placements WHERE component_id = $1 AND chat_id = ANY($2))", component_id, chats)
        .fetch_one(&mut *conn)
        .await?)
}

pub async fn hash_disabled(db: &Db, hash: &str, component_id: Option<&str>) -> Res<Option<String>> {
    if let Some(id) = component_id {
        return Ok(qs!("SELECT coalesce(disabled_reason, '') FROM components WHERE id = $1 AND disabled_at IS NOT NULL", id)
            .fetch_optional(db)
            .await?);
    }
    let any_active: bool = qs!(
        "SELECT EXISTS (SELECT 1 FROM component_versions v JOIN components c ON c.id = v.component_id WHERE v.hash = $1 AND c.disabled_at IS NULL)",
        hash
    )
    .fetch_one(db)
    .await?;
    if any_active {
        return Ok(None);
    }
    Ok(qs!(
        "SELECT coalesce(c.disabled_reason, '') FROM component_versions v JOIN components c ON c.id = v.component_id WHERE v.hash = $1 AND c.disabled_at IS NOT NULL LIMIT 1",
        hash
    )
    .fetch_optional(db)
    .await?)
}

pub async fn chats_with_component(conn: &mut Conn, component_id: &str) -> Res<Vec<String>> {
    Ok(qs!("SELECT DISTINCT chat_id FROM placements WHERE component_id = $1 ORDER BY chat_id", component_id).fetch_all(conn).await?)
}

/// Bump every placement row of a component in one chat so sync streams deliver updated state immediately.
pub async fn touch_placements_in_chat(tx: &mut Tx, chat_id: &str, component_id: &str) -> Res<()> {
    let rev = tx.chat(chat_id).await?;
    q!("UPDATE placements SET rev = $3 WHERE chat_id = $1 AND component_id = $2", chat_id, component_id, rev).execute(&mut **tx).await?;
    Ok(())
}

pub async fn upsert_listing(tx: &mut Tx, component_id: &str, version: i64, category: &str, summary: &str, search_text: &str) -> Res<()> {
    let t = now();
    let sql = "INSERT INTO market_listings (component_id, version, category, search_text, state, summary, listed_at, updated_at, unlisted_at) \
               VALUES ($1,$2,$3,$4,'listed',$5,$6,$6,NULL) \
               ON CONFLICT (component_id) DO UPDATE SET version = $2, category = $3, search_text = $4, state = 'listed', summary = $5, updated_at = $6, unlisted_at = NULL";
    q!(sql, component_id, version, category, search_text, summary, t).execute(&mut **tx).await?;
    Ok(())
}

pub async fn unlist(tx: &mut Tx, component_id: &str) -> Res<bool> {
    let n = q!("UPDATE market_listings SET state = 'unlisted', unlisted_at = coalesce(unlisted_at, $2), updated_at = $2 WHERE component_id = $1 AND state = 'listed'", component_id, now())
        .execute(&mut **tx)
        .await?
        .rows_affected();
    Ok(n > 0)
}

pub async fn set_disabled(tx: &mut Tx, component_id: &str, by: Option<&str>, reason: Option<&str>) -> Res<()> {
    let at = reason.map(|_| now());
    q!("UPDATE components SET disabled_at = $2, disabled_by = $3, disabled_reason = $4 WHERE id = $1", component_id, at, by, reason)
        .execute(&mut **tx)
        .await?;
    Ok(())
}

#[derive(Debug, Clone)]
pub struct ListingQuery<'a> {
    pub user_id: &'a str,
    pub category: Option<&'a str>,
    pub like_pattern: Option<&'a str>,
    pub include_unlisted: bool,
    pub include_disabled: bool,
    pub limit: i64,
    pub offset: i64,
}

const LISTING_JSON: &str = "jsonb_build_object(\
    'component_id', l.component_id, 'version', l.version, 'latest_version', (SELECT max(version) FROM component_versions WHERE component_id = c.id), \
    'category', l.category, 'state', l.state, 'summary', l.summary, 'listed_at', l.listed_at, 'updated_at', l.updated_at, 'unlisted_at', l.unlisted_at, \
    'name', b.manifest->'name', 'icon', b.manifest->'icon', 'color', b.manifest->'color', 'about', b.manifest->'about', \
    'license', b.manifest->'license', 'permissions', b.manifest->'permissions', 'hosts', b.manifest->'hosts', 'news', b.manifest->'news', 'hash', b.hash, \
    'author_id', c.author_id, 'origin_author', c.origin_author, 'origin_source', c.origin_source, \
    'disabled', c.disabled_at IS NOT NULL, 'disabled_reason', c.disabled_reason, \
    'user_count', (SELECT count(*) FROM library lb WHERE lb.component_id = c.id), \
    'chat_count', (SELECT count(*) FROM placements p WHERE p.component_id = c.id AND p.removed_at IS NULL), \
    'in_library', EXISTS (SELECT 1 FROM library lb WHERE lb.component_id = c.id AND lb.user_id = $1), \
    'installed_version', (SELECT lb.version FROM library lb WHERE lb.component_id = c.id AND lb.user_id = $1), \
    'shots', coalesce((SELECT jsonb_agg(jsonb_build_object('id', s.id, 'mime', s.mime, 'size', s.size, 'url', '/api/market/shots/' || s.id) ORDER BY s.sort, s.id) \
        FROM market_shots s WHERE s.component_id = c.id), '[]'))";

pub async fn browse_listings(db: &Db, q: &ListingQuery<'_>) -> Res<(Vec<Value>, i64)> {
    let where_sql = "WHERE ($2::boolean OR l.state = 'listed') AND ($3::boolean OR c.disabled_at IS NULL) \
                     AND ($4::text IS NULL OR l.category = $4) AND ($5::text IS NULL OR l.search_text LIKE $5 ESCAPE '\\')";
    let count_sql = format!("SELECT count(*) FROM market_listings l JOIN components c ON c.id = l.component_id {where_sql}");
    let total: i64 = qs!(sqlx::AssertSqlSafe(count_sql), q.user_id, q.include_unlisted, q.include_disabled, q.category, q.like_pattern)
        .fetch_one(db)
        .await?;
    let sql = format!(
        "SELECT {LISTING_JSON} FROM market_listings l JOIN components c ON c.id = l.component_id \
         JOIN component_versions v ON v.component_id = c.id AND v.version = l.version \
         JOIN bundles b ON b.hash = v.hash {where_sql} ORDER BY l.updated_at DESC, l.component_id LIMIT $6 OFFSET $7"
    );
    let items: Vec<Value> =
        qs!(sqlx::AssertSqlSafe(sql), q.user_id, q.include_unlisted, q.include_disabled, q.category, q.like_pattern, q.limit, q.offset)
            .fetch_all(db)
            .await?;
    Ok((items, total))
}

pub async fn listing(db: &Db, user_id: &str, component_id: &str) -> Res<Option<Value>> {
    let sql = format!(
        "SELECT {LISTING_JSON} FROM market_listings l JOIN components c ON c.id = l.component_id \
         JOIN component_versions v ON v.component_id = c.id AND v.version = l.version \
         JOIN bundles b ON b.hash = v.hash WHERE l.component_id = $2"
    );
    Ok(qs!(sqlx::AssertSqlSafe(sql), user_id, component_id).fetch_optional(db).await?)
}

pub async fn public_index(db: &Db) -> Res<Vec<Value>> {
    let sql = "SELECT jsonb_build_object(\
        'id', l.component_id, 'version', l.version, 'name', b.manifest->'name', 'icon', b.manifest->'icon', 'color', b.manifest->'color', \
        'category', l.category, 'about', b.manifest->'about', 'summary', l.summary, 'author_id', c.author_id, 'origin_author', c.origin_author, \
        'license', b.manifest->'license', 'permissions', b.manifest->'permissions', 'hosts', b.manifest->'hosts', \
        'users', (SELECT count(*) FROM library lb WHERE lb.component_id = c.id), 'updated_at', l.updated_at) \
        FROM market_listings l JOIN components c ON c.id = l.component_id \
        JOIN component_versions v ON v.component_id = c.id AND v.version = l.version \
        JOIN bundles b ON b.hash = v.hash WHERE l.state = 'listed' AND c.disabled_at IS NULL \
        ORDER BY l.updated_at DESC, l.component_id LIMIT 500";
    Ok(qs!(sql).fetch_all(db).await?)
}

// ---- screenshots

pub async fn shot_count(tx: &mut Tx, component_id: &str) -> Res<i64> {
    Ok(qs!("SELECT count(*) FROM market_shots WHERE component_id = $1", component_id).fetch_one(&mut **tx).await?)
}

pub async fn add_shot(tx: &mut Tx, component_id: &str, blob: &str, mime: &str, size: i64) -> Res<String> {
    let id = new_id("s");
    let sql = "INSERT INTO market_shots (id, component_id, blob, mime, size, sort, created_at) \
               VALUES ($1,$2,$3,$4,$5,(SELECT coalesce(max(sort), 0) + 1 FROM market_shots WHERE component_id = $2),$6)";
    q!(sql, &id, component_id, blob, mime, size, now()).execute(&mut **tx).await?;
    Ok(id)
}

pub async fn shot(db: &Db, id: &str) -> Res<Option<(String, String, String)>> {
    Ok(qa!("SELECT component_id, blob, mime FROM market_shots WHERE id = $1", id).fetch_optional(db).await?)
}

pub async fn remove_shot(tx: &mut Tx, component_id: &str, shot_id: &str) -> Res<Option<String>> {
    Ok(qs!("DELETE FROM market_shots WHERE id = $1 AND component_id = $2 RETURNING blob", shot_id, component_id)
        .fetch_optional(&mut **tx)
        .await?)
}

// ---- external market indexes

pub async fn add_index(db: &Db, url: &str, name: &str, by: &str) -> Res<Option<String>> {
    let id = new_id("x");
    Ok(qs!("INSERT INTO market_indexes (id, url, name, added_by, created_at) VALUES ($1,$2,$3,$4,$5) ON CONFLICT (url) DO NOTHING RETURNING id", &id, url, name, by, now())
        .fetch_optional(db)
        .await?)
}

pub async fn list_indexes(db: &Db) -> Res<Vec<Value>> {
    Ok(qs!("SELECT jsonb_build_object('id', id, 'url', url, 'name', name, 'added_by', added_by, 'created_at', created_at) FROM market_indexes ORDER BY created_at DESC, id").fetch_all(db).await?)
}

pub async fn get_index(db: &Db, id: &str) -> Res<Option<(String, String)>> {
    Ok(qa!("SELECT url, name FROM market_indexes WHERE id = $1", id).fetch_optional(db).await?)
}

pub async fn remove_index(db: &Db, id: &str) -> Res<bool> {
    Ok(q!("DELETE FROM market_indexes WHERE id = $1", id).execute(db).await?.rows_affected() > 0)
}

// ---- reports

pub async fn has_open_report(db: &Db, component_id: &str, reporter_id: &str) -> Res<bool> {
    Ok(qs!(
        "SELECT EXISTS (SELECT 1 FROM market_reports WHERE component_id = $1 AND reporter_id = $2 AND state = 'open')",
        component_id,
        reporter_id
    )
    .fetch_one(db)
    .await?)
}

pub async fn add_report(db: &Db, component_id: &str, reporter_id: &str, reason: &str, detail: &str) -> Res<String> {
    let id = new_id("r");
    q!(
        "INSERT INTO market_reports (id, component_id, reporter_id, reason, detail, state, created_at) VALUES ($1,$2,$3,$4,$5,'open',$6)",
        &id,
        component_id,
        reporter_id,
        reason,
        detail,
        now()
    )
    .execute(db)
    .await?;
    Ok(id)
}

pub async fn reports(db: &Db, state: Option<&str>, limit: i64, offset: i64) -> Res<(Vec<Value>, i64)> {
    let total: i64 = qs!("SELECT count(*) FROM market_reports WHERE ($1::text IS NULL OR state = $1)", state).fetch_one(db).await?;
    let sql = "SELECT jsonb_build_object('id', r.id, 'component_id', r.component_id, 'reporter_id', r.reporter_id, \
               'reason', r.reason, 'detail', r.detail, 'state', r.state, 'resolution', r.resolution, 'handled_by', r.handled_by, \
               'created_at', r.created_at, 'handled_at', r.handled_at, \
               'author_id', c.author_id, 'disabled', c.disabled_at IS NOT NULL, 'disabled_reason', c.disabled_reason, 'listed_state', ml.state, \
               'name', (SELECT b.manifest->'name' FROM component_versions v JOIN bundles b ON b.hash = v.hash WHERE v.component_id = c.id ORDER BY v.version DESC LIMIT 1)) \
               FROM market_reports r JOIN components c ON c.id = r.component_id LEFT JOIN market_listings ml ON ml.component_id = c.id \
               WHERE ($1::text IS NULL OR r.state = $1) ORDER BY r.created_at DESC, r.id LIMIT $2 OFFSET $3";
    let items: Vec<Value> = qs!(sql, state, limit, offset).fetch_all(db).await?;
    Ok((items, total))
}

#[derive(Debug, Clone, FromRow)]
pub struct ReportRow {
    pub id: String,
    pub component_id: String,
    pub reason: String,
    pub state: String,
}

pub async fn report(tx: &mut Tx, id: &str) -> Res<Option<ReportRow>> {
    Ok(qa!("SELECT id, component_id, reason, state FROM market_reports WHERE id = $1 FOR UPDATE", id).fetch_optional(&mut **tx).await?)
}

pub async fn handle_report(tx: &mut Tx, id: &str, state: &str, by: &str, resolution: &str) -> Res<()> {
    q!(
        "UPDATE market_reports SET state = $2, handled_by = $3, resolution = $4, handled_at = $5 WHERE id = $1",
        id,
        state,
        by,
        resolution,
        now()
    )
    .execute(&mut **tx)
    .await?;
    Ok(())
}
