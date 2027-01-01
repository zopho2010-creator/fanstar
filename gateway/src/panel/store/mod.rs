mod market;
pub use market::*;

use serde_json::{Map, Value, json};
use sqlx::{FromRow, PgExecutor, types::Json};

use super::{Manifest, manifest::Collection};
use crate::platform::{Conn, Db, Res, Tx, new_id, now, q, qa, qs};

pub type Fields = Map<String, Value>;

/// One component in one chat, with what the version used there says about itself.
#[derive(Debug, Clone, FromRow)]
pub struct Placed {
    pub id: String,
    pub chat_id: String,
    pub component_id: String,
    pub version: i64,
    pub hash: String,
    pub bytes: i64,
    pub removed_at: Option<i64>,
    pub disabled_at: Option<i64>,
    pub disabled_reason: Option<String>,
    pub listed_state: Option<String>,
    pub latest_version: i64,
    pub manifest: Json<Manifest>,
}
impl Placed {
    pub fn collection(&self, id: &str) -> Option<&Collection> {
        self.manifest.collections.get(id)
    }
}
#[derive(Debug, Clone, FromRow)]
pub struct Item {
    pub collection: String,
    pub id: String,
    pub body: Json<Fields>,
    pub change_id: String,
}
#[derive(Debug, Clone, FromRow)]
pub struct Draft {
    pub id: String,
    pub chat_id: String,
    pub user_id: String,
    pub bot_id: String,
    pub component_id: Option<String>,
    pub hash: String,
}
pub struct Reminder {
    pub placed: Placed,
    pub collection: String,
    pub body: Fields,
}

// ---- code

pub async fn add_bundle(db: impl PgExecutor<'_>, hash: &str, manifest: &Manifest, html: &str) -> Res<()> {
    q!(
        "INSERT INTO bundles (hash, manifest, html, created_at) VALUES ($1,$2,$3,$4) ON CONFLICT DO NOTHING",
        hash,
        Json(manifest),
        html,
        now()
    )
    .execute(db)
    .await?;
    Ok(())
}
pub async fn bundle(db: &Db, hash: &str) -> Res<Option<(Json<Manifest>, String)>> {
    Ok(qa!("SELECT manifest, html FROM bundles WHERE hash = $1", hash).fetch_optional(db).await?)
}
/// The components that come with fan: a changed one becomes a new version, whichever gateway notices first.
pub async fn seed(tx: &mut Tx, id: &str, hash: &str) -> Res<()> {
    let _: Value = qs!("SELECT to_jsonb(pg_advisory_xact_lock(715517)::text)").fetch_one(&mut **tx).await?;
    q!("INSERT INTO components (id, created_at) VALUES ($1,$2) ON CONFLICT DO NOTHING", id, now()).execute(&mut **tx).await?;
    let newest: Option<(i64, String)> = newest(tx, id).await?;
    if newest.as_ref().is_none_or(|(_, h)| h != hash) {
        add_version(tx, id, newest.map_or(1, |(v, _)| v + 1), hash).await?;
    }
    Ok(())
}
/// What comes with fan is brought up to date with it, wherever its contents still have the same form.
pub async fn renew(tx: &mut Tx, id: &str) -> Res<()> {
    let Some((version, _)) = newest(tx, id).await? else { return Ok(()) };
    let sql = "SELECT DISTINCT p.chat_id FROM placements p JOIN component_versions o ON o.component_id = p.component_id AND o.version = p.version \
               JOIN bundles b ON b.hash = o.hash WHERE p.component_id = $1 AND p.version < $2 AND b.manifest->>'format' = \
               (SELECT nb.manifest->>'format' FROM component_versions n JOIN bundles nb ON nb.hash = n.hash WHERE n.component_id = $1 AND n.version = $2) ORDER BY 1";
    let chats: Vec<String> = qs!(sql, id, version).fetch_all(&mut **tx).await?;
    for chat_id in chats {
        let rev = tx.chat(&chat_id).await?;
        q!(
            "UPDATE placements SET version = $3, rev = $4 WHERE chat_id = $1 AND component_id = $2 AND version < $3",
            &chat_id,
            id,
            version,
            rev
        )
        .execute(&mut **tx)
        .await?;
    }
    Ok(())
}
/// Taken down by an administrator, it stays down.
pub async fn seed_listing(tx: &mut Tx, id: &str, version: i64, category: &str, search_text: &str) -> Res<()> {
    q!("UPDATE components SET origin_author = '繁星' WHERE id = $1 AND origin_author IS NULL", id).execute(&mut **tx).await?;
    let sql = "INSERT INTO market_listings (component_id, version, category, search_text, listed_at, updated_at) VALUES ($1,$2,$3,$4,$5,$5) \
               ON CONFLICT (component_id) DO UPDATE SET version = $2, search_text = $4, updated_at = $5 WHERE market_listings.version <> $2";
    q!(sql, id, version, category, search_text, now()).execute(&mut **tx).await?;
    Ok(())
}
pub async fn newest(conn: &mut Conn, id: &str) -> Res<Option<(i64, String)>> {
    Ok(qa!("SELECT version, hash FROM component_versions WHERE component_id = $1 ORDER BY version DESC LIMIT 1", id)
        .fetch_optional(conn)
        .await?)
}
pub async fn version(conn: &mut Conn, id: &str, version: i64) -> Res<Option<String>> {
    Ok(qs!("SELECT hash FROM component_versions WHERE component_id = $1 AND version = $2", id, version).fetch_optional(conn).await?)
}
pub async fn add_version(tx: &mut Tx, id: &str, version: i64, hash: &str) -> Res<()> {
    q!("INSERT INTO component_versions (component_id, version, hash, created_at) VALUES ($1,$2,$3,$4)", id, version, hash, now())
        .execute(&mut **tx)
        .await?;
    Ok(())
}
pub async fn add_component_with_origin(
    tx: &mut Tx,
    author_id: &str,
    origin_id: Option<&str>,
    origin_author: Option<&str>,
    origin_source: Option<&str>,
    hash: &str,
) -> Res<String> {
    let id = new_id("c");
    q!(
        "INSERT INTO components (id, author_id, origin_id, origin_author, origin_source, created_at) VALUES ($1,$2,$3,$4,$5,$6)",
        &id,
        author_id,
        origin_id,
        origin_author,
        origin_source,
        now()
    )
    .execute(&mut **tx)
    .await?;
    add_version(tx, &id, 1, hash).await?;
    Ok(id)
}
pub async fn add_component(tx: &mut Tx, author_id: &str, origin_id: Option<&str>, hash: &str) -> Res<String> {
    add_component_with_origin(tx, author_id, origin_id, None, None, hash).await
}
/// Its author, and what it was copied from. The row is locked, so two new versions get two numbers.
pub async fn component(tx: &mut Tx, id: &str) -> Res<Option<(Option<String>, Option<String>)>> {
    Ok(qa!("SELECT author_id, origin_id FROM components WHERE id = $1 FOR UPDATE", id).fetch_optional(&mut **tx).await?)
}
/// Everything there is to know about a component, newest version first.
pub async fn about(db: &Db, id: &str) -> Res<Option<Value>> {
    let sql = "SELECT jsonb_build_object('id', c.id, 'author_id', c.author_id, 'origin_id', c.origin_id, 'origin_author_id', o.author_id, \
               'origin_author', c.origin_author, 'origin_source', c.origin_source, \
               'disabled', c.disabled_at IS NOT NULL, 'disabled_at', c.disabled_at, 'disabled_reason', c.disabled_reason, \
               'listed_state', l.state, 'listed_version', l.version, 'listed_category', l.category, 'unlisted_at', l.unlisted_at, \
               'versions', (SELECT jsonb_agg(jsonb_build_object('version', v.version, 'hash', v.hash, 'created_at', v.created_at, 'manifest', b.manifest) ORDER BY v.version DESC) \
               FROM component_versions v JOIN bundles b ON b.hash = v.hash WHERE v.component_id = c.id)) \
               FROM components c LEFT JOIN components o ON o.id = c.origin_id LEFT JOIN market_listings l ON l.component_id = c.id WHERE c.id = $1";
    Ok(qs!(sql, id).fetch_optional(db).await?)
}

// ---- my components

/// With the places among these chats where each is used.
pub async fn library(db: &Db, user_id: &str, chats: &[String]) -> Res<Vec<Value>> {
    let sql = "SELECT jsonb_build_object('id', l.component_id, 'version', l.version, 'from_id', l.from_id, 'author_id', c.author_id, 'origin_author', c.origin_author, 'origin_source', c.origin_source, \
               'name', b.manifest->'name', 'icon', b.manifest->'icon', 'color', b.manifest->'color', 'license', b.manifest->'license', 'hash', b.hash, \
               'disabled', c.disabled_at IS NOT NULL, 'disabled_reason', c.disabled_reason, 'listed_state', ml.state, 'unlisted_at', ml.unlisted_at, \
               'latest', (SELECT max(version) FROM component_versions WHERE component_id = c.id), \
               'chats', (SELECT coalesce(jsonb_agg(jsonb_build_object('chat_id', p.chat_id, 'placement_id', p.id, 'version', p.version)), '[]') FROM placements p WHERE p.component_id = c.id AND p.removed_at IS NULL \
               AND p.chat_id = ANY($2))) \
               FROM library l JOIN components c ON c.id = l.component_id JOIN component_versions v ON v.component_id = c.id AND v.version = l.version JOIN bundles b ON b.hash = v.hash \
               LEFT JOIN market_listings ml ON ml.component_id = c.id \
               WHERE l.user_id = $1 ORDER BY l.created_at DESC";
    Ok(qs!(sql, user_id, chats).fetch_all(db).await?)
}
pub async fn library_version(conn: &mut Conn, user_id: &str, component_id: &str) -> Res<Option<i64>> {
    Ok(qs!("SELECT version FROM library WHERE user_id = $1 AND component_id = $2", user_id, component_id).fetch_optional(conn).await?)
}
pub async fn bundle_manifest(conn: &mut Conn, component_id: &str, version: i64) -> Res<Option<Json<Manifest>>> {
    Ok(qs!(
        "SELECT b.manifest FROM component_versions v JOIN bundles b ON b.hash = v.hash WHERE v.component_id = $1 AND v.version = $2",
        component_id,
        version
    )
    .fetch_optional(conn)
    .await?)
}
/// Where a component is used, among these chats.
pub async fn used_in(db: &Db, component_id: &str, chats: &[String]) -> Res<Vec<Value>> {
    let sql = "SELECT jsonb_build_object('chat_id', chat_id, 'placement_id', id, 'version', version) FROM placements WHERE component_id = $1 AND chat_id = ANY($2) AND removed_at IS NULL ORDER BY id";
    Ok(qs!(sql, component_id, chats).fetch_all(db).await?)
}
pub async fn keep(tx: &mut Tx, user_id: &str, component_id: &str, version: i64, from_id: Option<&str>) -> Res<()> {
    let sql = "INSERT INTO library (user_id, component_id, version, from_id, created_at) VALUES ($1,$2,$3,$4,$5) ON CONFLICT (user_id, component_id) DO UPDATE SET version = $3";
    q!(sql, user_id, component_id, version, from_id, now()).execute(&mut **tx).await?;
    Ok(())
}
pub async fn unkeep(db: &Db, user_id: &str, component_id: &str) -> Res<()> {
    q!("DELETE FROM library WHERE user_id = $1 AND component_id = $2", user_id, component_id).execute(db).await?;
    Ok(())
}

// ---- what a Bot made and nobody has taken yet

pub async fn add_draft(tx: &mut Tx, draft: &Draft, run_id: &str) -> Res<()> {
    let rev = tx.chat(&draft.chat_id).await?;
    let sql = "INSERT INTO drafts (id, chat_id, user_id, bot_id, run_id, component_id, hash, created_at, rev) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9)";
    q!(sql, &draft.id, &draft.chat_id, &draft.user_id, &draft.bot_id, run_id, &draft.component_id, &draft.hash, now(), rev)
        .execute(&mut **tx)
        .await?;
    Ok(())
}
pub async fn draft(tx: &mut Tx, id: &str) -> Res<Option<Draft>> {
    Ok(qa!("SELECT id, chat_id, user_id, bot_id, component_id, hash FROM drafts WHERE id = $1", id).fetch_optional(&mut **tx).await?)
}
/// It became this component: made again, it is the next version of it.
pub async fn settle_drafts(tx: &mut Tx, draft: &Draft, component_id: &str) -> Res<()> {
    let rev = tx.chat(&draft.chat_id).await?;
    q!("UPDATE drafts SET component_id = $2, rev = $3 WHERE id = $1", &draft.id, component_id, rev).execute(&mut **tx).await?;
    Ok(())
}

// ---- in a chat

/// Components of fan are always used in their newest version, others in the one that was agreed to.
fn placed_sql(more: &str, rest: &str) -> sqlx::AssertSqlSafe<String> {
    sqlx::AssertSqlSafe(format!(
        "SELECT p.id, p.chat_id, p.component_id, v.version, v.hash, p.bytes, p.removed_at, c.disabled_at, c.disabled_reason, ml.state AS listed_state, \
         coalesce((SELECT max(version) FROM component_versions WHERE component_id = c.id), v.version) AS latest_version, b.manifest {more} \
         FROM placements p JOIN components c ON c.id = p.component_id \
         LEFT JOIN market_listings ml ON ml.component_id = c.id \
         JOIN LATERAL (SELECT version, hash FROM component_versions WHERE component_id = c.id AND (c.author_id IS NULL OR version = p.version) ORDER BY version DESC LIMIT 1) v ON true \
         JOIN bundles b ON b.hash = v.hash {rest}"
    ))
}

pub async fn placed(conn: &mut Conn, id: &str) -> Res<Option<Placed>> {
    Ok(qa!(placed_sql("", "WHERE p.id = $1"), id).fetch_optional(conn).await?)
}
pub async fn placed_in(conn: &mut Conn, chat_id: &str) -> Res<Vec<Placed>> {
    Ok(qa!(placed_sql("", "WHERE p.chat_id = $1 AND p.removed_at IS NULL ORDER BY p.sort, p.id"), chat_id).fetch_all(conn).await?)
}
pub async fn ever_placed(tx: &mut Tx, chat_id: &str) -> Res<bool> {
    Ok(qs!("SELECT EXISTS (SELECT 1 FROM placements WHERE chat_id = $1)", chat_id).fetch_one(&mut **tx).await?)
}
pub async fn place(tx: &mut Tx, chat_id: &str, component_id: &str, version: i64, by: Option<&str>) -> Res<String> {
    let (id, rev) = (new_id("w"), tx.chat(chat_id).await?);
    let sql = "INSERT INTO placements (id, chat_id, component_id, version, placed_by, created_at, items_rev, rev, sort) \
               VALUES ($1,$2,$3,$4,$5,$6,$7,$7,(SELECT coalesce(max(sort), 0) + 1 FROM placements WHERE chat_id = $2))";
    q!(sql, &id, chat_id, component_id, version, by, now(), rev).execute(&mut **tx).await?;
    Ok(id)
}
pub async fn set_removed(tx: &mut Tx, placed: &Placed, removed: bool) -> Res<()> {
    let rev = tx.chat(&placed.chat_id).await?;
    q!("UPDATE placements SET removed_at = $2, rev = $3 WHERE id = $1", &placed.id, removed.then(now), rev).execute(&mut **tx).await?;
    Ok(())
}
pub async fn set_version(tx: &mut Tx, placed: &Placed, version: i64, snapshot: Option<&Value>) -> Res<()> {
    let rev = tx.chat(&placed.chat_id).await?;
    q!("UPDATE placements SET version = $2, snapshot = coalesce($3, snapshot), rev = $4 WHERE id = $1", &placed.id, version, snapshot, rev)
        .execute(&mut **tx)
        .await?;
    Ok(())
}
pub async fn snapshot(tx: &mut Tx, id: &str) -> Res<Option<Value>> {
    Ok(qs!("SELECT snapshot FROM placements WHERE id = $1", id).fetch_one(&mut **tx).await?)
}

/// What everybody in the chat sees: the components, what was done to their contents, and preview drafts.
pub async fn news(conn: &mut Conn, chat_id: &str, since: i64) -> Res<Vec<(Placed, Value)>> {
    #[derive(FromRow)]
    struct Row {
        #[sqlx(flatten)]
        placed: Placed,
        row: Value,
    }
    let more = ", jsonb_build_object('sort', p.sort, 'placed_by', p.placed_by, 'items_rev', p.items_rev, 'counts', p.counts, 'created_at', p.created_at) AS row";
    let sql =
        placed_sql(more, "WHERE p.chat_id = $1 AND p.rev > $2 AND ($2 > 0 OR p.removed_at IS NULL OR p.removed_at > $3) ORDER BY p.sort");
    let rows: Vec<Row> = qa!(sql, chat_id, since, now() - super::KEPT).fetch_all(conn).await?;
    Ok(rows.into_iter().map(|r| (r.placed, r.row)).collect())
}
pub async fn has_items(tx: &mut Tx, chat_id: &str) -> Res<bool> {
    let sql = "SELECT EXISTS (SELECT 1 FROM items i JOIN placements p ON p.id = i.placement_id WHERE p.chat_id = $1 AND p.removed_at IS NULL AND NOT i.deleted)";
    Ok(qs!(sql, chat_id).fetch_one(&mut **tx).await?)
}
pub async fn changed_since(tx: &mut Tx, chat_id: &str, since: i64) -> Res<bool> {
    Ok(qs!("SELECT EXISTS (SELECT 1 FROM placements WHERE chat_id = $1 AND rev > $2)", chat_id, since).fetch_one(&mut **tx).await?)
}
const CHANGE: &str = "jsonb_build_object('id', id, 'placement_id', placement_id, 'run_id', run_id, 'by_kind', by_kind, 'by_id', by_id, 'added', added, 'changed', changed, 'removed', removed, \
                      'undone', undone, 'created_at', created_at) FROM item_changes";
/// Those of Bots are shown below their answers.
pub async fn changes_of_runs(conn: &mut Conn, chat_id: &str, since: i64, runs: Option<&[String]>) -> Res<Vec<Value>> {
    let sql = format!(
        "SELECT {CHANGE} WHERE chat_id = $1 AND rev > $2 AND run_id IS NOT NULL AND ($3::text[] IS NULL OR run_id = ANY($3)) ORDER BY id"
    );
    Ok(qs!(sqlx::AssertSqlSafe(sql), chat_id, since, runs).fetch_all(conn).await?)
}
pub async fn drafts_of_runs(conn: &mut Conn, chat_id: &str, since: i64, runs: Option<&[String]>) -> Res<Vec<Value>> {
    let sql = "SELECT jsonb_build_object('id', d.id, 'run_id', d.run_id, 'user_id', d.user_id, 'component_id', d.component_id, 'hash', d.hash, 'name', b.manifest->'name', 'icon', b.manifest->'icon', 'color', b.manifest->'color', \
               'created_at', d.created_at) FROM drafts d JOIN bundles b ON b.hash = d.hash WHERE d.chat_id = $1 AND d.rev > $2 AND ($3::text[] IS NULL OR d.run_id = ANY($3)) ORDER BY d.id";
    Ok(qs!(sql, chat_id, since, runs).fetch_all(conn).await?)
}

// ---- contents

const ITEM: &str = "jsonb_build_object('collection', collection, 'id', id, 'body', body, 'by_kind', by_kind, 'by_id', by_id, 'created_at', created_at, 'updated_at', updated_at, 'deleted', deleted) FROM items";
pub async fn items_since(conn: &mut Conn, placement_id: &str, since: i64) -> Res<Vec<Value>> {
    let sql = format!("SELECT {ITEM} WHERE placement_id = $1 AND rev > $2 AND ($2 > 0 OR NOT deleted) ORDER BY created_at, id");
    Ok(qs!(sqlx::AssertSqlSafe(sql), placement_id, since).fetch_all(conn).await?)
}
pub async fn items_page(conn: &mut Conn, placement_id: &str, collection: &str, with: &Fields, skip: i64, most: i64) -> Res<Vec<Value>> {
    let sql = format!(
        "SELECT {ITEM} WHERE placement_id = $1 AND collection = $2 AND body @> $3 AND NOT deleted ORDER BY created_at DESC, id LIMIT $5 OFFSET $4"
    );
    Ok(qs!(sqlx::AssertSqlSafe(sql), placement_id, collection, Json(with), skip, most).fetch_all(conn).await?)
}
pub async fn count(conn: &mut Conn, placement_id: &str, collection: &str, with: &Fields) -> Res<i64> {
    let sql = "SELECT count(*) FROM items WHERE placement_id = $1 AND collection = $2 AND body @> $3 AND NOT deleted";
    Ok(qs!(sql, placement_id, collection, Json(with)).fetch_one(conn).await?)
}
pub async fn how_many(conn: &mut Conn, placement_id: &str) -> Res<Vec<(String, i64)>> {
    Ok(qa!(
        "SELECT collection, count(*) FROM items WHERE placement_id = $1 AND NOT deleted GROUP BY collection ORDER BY collection",
        placement_id
    )
    .fetch_all(conn)
    .await?)
}
pub async fn existing(tx: &mut Tx, placement_id: &str, ids: &[String]) -> Res<Vec<Item>> {
    let sql = "SELECT collection, id, body, change_id FROM items WHERE placement_id = $1 AND id = ANY($2) AND NOT deleted";
    Ok(qa!(sql, placement_id, ids).fetch_all(&mut **tx).await?)
}
pub async fn all(tx: &mut Tx, placement_id: &str) -> Res<Vec<Item>> {
    Ok(qa!("SELECT collection, id, body, change_id FROM items WHERE placement_id = $1 AND NOT deleted", placement_id)
        .fetch_all(&mut **tx)
        .await?)
}

pub struct Step {
    pub collection: String,
    pub id: String,
    pub before: Option<Fields>,
    pub after: Option<Fields>,
    pub remind_at: Option<i64>,
}
pub struct Change<'a> {
    pub id: &'a str,
    pub run_id: Option<&'a str>,
    pub chat_id: Option<&'a str>,
    pub by: (&'a str, &'a str),
}
pub async fn apply(tx: &mut Tx, placed: &Placed, change: &Change<'_>, steps: &[Step]) -> Res<i64> {
    let (rev, at) = (tx.chat(&placed.chat_id).await?, now());
    let shown_in = change.chat_id.unwrap_or(&placed.chat_id);
    let shown_rev = tx.chat(shown_in).await?;
    let n = |f: &dyn Fn(&Step) -> bool| steps.iter().filter(|s| f(s)).count() as i64;
    let added = n(&|s| s.before.is_none() && s.after.is_some());
    let changed = n(&|s| s.before.is_some() && s.after.is_some());
    let removed = n(&|s| s.before.is_some() && s.after.is_none());
    let sql = "INSERT INTO item_changes (id, chat_id, placement_id, run_id, by_kind, by_id, added, changed, removed, created_at, rev) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11)";
    q!(sql, change.id, shown_in, &placed.id, change.run_id, change.by.0, change.by.1, added, changed, removed, at, shown_rev)
        .execute(&mut **tx)
        .await?;
    let mut bytes = 0;
    let size = |f: &Option<Fields>| f.as_ref().map_or(0, |f| serde_json::to_string(f).map_or(0, |t| t.len() as i64));
    for s in steps {
        bytes += size(&s.after) - size(&s.before);
        q!(
            "INSERT INTO item_history (change_id, collection, id, before) VALUES ($1,$2,$3,$4)",
            change.id,
            &s.collection,
            &s.id,
            s.before.as_ref().map(Json)
        )
        .execute(&mut **tx)
        .await?;
        match &s.after {
            Some(body) => {
                let sql = "INSERT INTO items (placement_id, collection, id, body, by_kind, by_id, created_at, updated_at, remind_at, change_id, rev) VALUES ($1,$2,$3,$4,$5,$6,$7,$7,$8,$9,$10) \
                           ON CONFLICT (placement_id, collection, id) DO UPDATE SET body = $4, updated_at = $7, deleted = false, remind_at = $8, change_id = $9, rev = $10";
                q!(sql, &placed.id, &s.collection, &s.id, Json(body), change.by.0, change.by.1, at, s.remind_at, change.id, rev)
                    .execute(&mut **tx)
                    .await?;
            }
            None => {
                let sql = "UPDATE items SET deleted = true, remind_at = NULL, updated_at = $4, change_id = $5, rev = $6 WHERE placement_id = $1 AND collection = $2 AND id = $3";
                q!(sql, &placed.id, &s.collection, &s.id, at, change.id, rev).execute(&mut **tx).await?;
            }
        }
    }
    let mut counts: Vec<i64> = Vec::new();
    for one in &placed.manifest.summary {
        counts.push(count(tx, &placed.id, &one.collection, &one.with).await?);
    }
    let sql = "UPDATE placements SET counts = $2, bytes = bytes + $3, items_rev = $4, rev = $4 WHERE id = $1 RETURNING bytes";
    Ok(qs!(sql, &placed.id, json!(counts), bytes, rev).fetch_one(&mut **tx).await?)
}

// ---- what was done, and taking it back

pub async fn history(db: &Db, placement_id: &str, before: i64) -> Res<Vec<Value>> {
    let items = "'items', (SELECT coalesce(jsonb_agg(jsonb_build_object('collection', h.collection, 'id', h.id, 'before', h.before, 'now', (SELECT i.body FROM items i WHERE i.placement_id = c.placement_id AND \
                 i.collection = h.collection AND i.id = h.id))), '[]') FROM (SELECT * FROM item_history WHERE change_id = c.id LIMIT 5) h))";
    let sql = format!(
        "SELECT {} c WHERE placement_id = $1 AND created_at < $2 ORDER BY created_at DESC, id DESC LIMIT 50",
        CHANGE.replacen("'created_at', created_at)", &format!("'created_at', created_at, {items}"), 1)
    );
    Ok(qs!(sqlx::AssertSqlSafe(sql), placement_id, before).fetch_all(db).await?)
}
/// The items of these changes as they were before the first of them, and by which change they are as they are now.
pub async fn before(tx: &mut Tx, placement_id: &str, changes: &[String]) -> Res<Vec<(String, String, Option<Json<Fields>>)>> {
    let sql = "SELECT DISTINCT ON (h.collection, h.id) h.collection, h.id, h.before FROM item_history h JOIN item_changes c ON c.id = h.change_id \
               WHERE c.placement_id = $1 AND c.id = ANY($2) AND NOT c.undone ORDER BY h.collection, h.id, c.created_at, c.id";
    Ok(qa!(sql, placement_id, changes).fetch_all(&mut **tx).await?)
}
pub async fn last_changes(tx: &mut Tx, placement_id: &str, ids: &[String]) -> Res<Vec<Item>> {
    let sql = "SELECT collection, id, body, change_id FROM items WHERE placement_id = $1 AND id = ANY($2)";
    Ok(qa!(sql, placement_id, ids).fetch_all(&mut **tx).await?)
}
pub async fn change_place(db: &Db, change_id: &str) -> Res<Option<String>> {
    Ok(qs!("SELECT placement_id FROM item_changes WHERE id = $1", change_id).fetch_optional(db).await?)
}
pub async fn newest_change_of(tx: &mut Tx, run_id: &str) -> Res<Option<(String, String)>> {
    let sql = "SELECT id, placement_id FROM item_changes WHERE run_id = $1 AND NOT undone ORDER BY created_at DESC, id DESC LIMIT 1";
    Ok(qa!(sql, run_id).fetch_optional(&mut **tx).await?)
}
pub async fn chats_of_changes(tx: &mut Tx, changes: &[String]) -> Res<Vec<String>> {
    Ok(qs!("SELECT DISTINCT chat_id FROM item_changes WHERE id = ANY($1) ORDER BY chat_id", changes).fetch_all(&mut **tx).await?)
}
pub async fn set_undone(tx: &mut Tx, changes: &[String]) -> Res<()> {
    for chat_id in chats_of_changes(tx, changes).await? {
        let rev = tx.chat(&chat_id).await?;
        q!("UPDATE item_changes SET undone = true, rev = $3 WHERE chat_id = $1 AND id = ANY($2)", &chat_id, changes, rev)
            .execute(&mut **tx)
            .await?;
    }
    Ok(())
}
/// Contents in another form: what was done to them before means nothing any more.
pub async fn forget_history(tx: &mut Tx, placement_id: &str) -> Res<()> {
    q!("DELETE FROM item_changes WHERE placement_id = $1", placement_id).execute(&mut **tx).await?;
    Ok(())
}

// ---- reminders and tidying

/// Each reminder goes out once, whichever gateway gets here first.
pub async fn due(tx: &mut Tx) -> Res<Vec<Reminder>> {
    let sql = "UPDATE items SET remind_at = NULL WHERE (placement_id, collection, id) IN \
               (SELECT placement_id, collection, id FROM items WHERE remind_at <= $1 ORDER BY remind_at LIMIT 50 FOR UPDATE SKIP LOCKED) RETURNING placement_id, collection, body";
    let rows: Vec<(String, String, Json<Fields>)> = qa!(sql, now()).fetch_all(&mut **tx).await?;
    let mut out = Vec::new();
    for (placement_id, collection, body) in rows {
        if let Some(placed) = placed(tx, &placement_id).await?.filter(|p| p.removed_at.is_none()) {
            out.push(Reminder { placed, collection, body: body.0 });
        }
    }
    Ok(out)
}
/// Contents of components that were taken out long ago; returns the bodies, which may name pictures.
pub async fn purge(tx: &mut Tx, before: i64) -> Res<Vec<Json<Fields>>> {
    let old: Vec<String> =
        qs!("UPDATE placements SET bytes = -1, snapshot = NULL WHERE removed_at < $1 AND bytes >= 0 RETURNING id", before)
            .fetch_all(&mut **tx)
            .await?;
    q!("DELETE FROM item_changes WHERE placement_id = ANY($1) OR created_at < $2", &old, before).execute(&mut **tx).await?;
    let mut gone: Vec<Json<Fields>> =
        qs!("DELETE FROM items WHERE placement_id = ANY($1) RETURNING body", &old).fetch_all(&mut **tx).await?;
    // The marks of what was deleted are kept as long as a page may have to hear of it.
    gone.extend(qs!("DELETE FROM items WHERE deleted AND updated_at < $1 RETURNING body", before).fetch_all(&mut **tx).await?);
    q!("DELETE FROM drafts WHERE created_at < $1", before).execute(&mut **tx).await?;
    let sql = "DELETE FROM bundles b WHERE created_at < $1 AND NOT EXISTS (SELECT 1 FROM component_versions WHERE hash = b.hash) AND NOT EXISTS (SELECT 1 FROM drafts WHERE hash = b.hash)";
    q!(sql, before).execute(&mut **tx).await?;
    Ok(gone)
}
pub async fn mentions(tx: &mut Tx, file_id: &str) -> Res<bool> {
    Ok(qs!("SELECT EXISTS (SELECT 1 FROM items WHERE NOT deleted AND body::text LIKE '%' || $1 || '%')", file_id)
        .fetch_one(&mut **tx)
        .await?)
}
pub async fn erase(tx: &mut Tx, chat_id: &str) -> Res<()> {
    q!("DELETE FROM item_changes WHERE chat_id = $1", chat_id).execute(&mut **tx).await?;
    q!("DELETE FROM drafts WHERE chat_id = $1", chat_id).execute(&mut **tx).await?;
    q!("DELETE FROM items WHERE placement_id IN (SELECT id FROM placements WHERE chat_id = $1)", chat_id).execute(&mut **tx).await?;
    q!("UPDATE placements SET snapshot = NULL, counts = '[]', bytes = 0 WHERE chat_id = $1", chat_id).execute(&mut **tx).await?;
    Ok(())
}
