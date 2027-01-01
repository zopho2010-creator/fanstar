//! The sidebar: components, where they are placed, and their contents. Knows nothing about AI, and never runs a component's code:
//! what it may contain is written in its manifest and checked here.
mod manifest;
pub mod market;
mod store;

use std::collections::{HashMap, HashSet};

use serde::Deserialize;
use serde_json::{Value, json};

use crate::platform::{App, Conn, DAY, Fail, Res, Tx, new_id, not_found, now, sha256_hex};

pub use manifest::{Collection, Field, ICONS, Kind, Manifest, icon_names};
pub use market::{
    CATEGORIES, ExportedFile, IndexItem, MAX_FETCH_BUNDLE_BYTES, MAX_FETCH_INDEX_BYTES, MAX_FETCH_TAR_BYTES, MAX_SHOT_BYTES, MAX_SHOTS,
    MarketIndex, Origin, REPORT_REASONS,
};
pub use store::{ComponentMeta, Draft, Fields, ListingQuery, Placed, Reminder, ReportRow};

/// How long contents can be brought back.
const KEPT: i64 = 30 * DAY;
const MAX_BYTES: i64 = 20 << 20;
const MAX_STEPS: usize = 500;
const MAX_PLACED: usize = 30;

pub const TODO: &str = "c_todo";
pub const ALBUM: &str = "c_album";
pub const STATUS: &str = "c_status";
pub const SERVER: &str = "c_server";

/// Those that come with fan. The last two are drawn by fan itself: they show what no component may read.
fn own() -> [(&'static str, Manifest, &'static str); 4] {
    let native = |name: &str, icon: &str, color: i32, about: &str| Manifest {
        name: name.into(),
        icon: icon.into(),
        color,
        about: about.into(),
        format: 1,
        native: true,
        ..Default::default()
    };
    [
        (TODO, read(include_str!("../../components/todo/manifest.json")), include_str!("../../components/todo/index.html")),
        (ALBUM, read(include_str!("../../components/album/manifest.json")), include_str!("../../components/album/index.html")),
        (STATUS, native("状态", "activity", 258, "Bot 正在做什么、模型、上下文、额度和改动的文件"), ""),
        (SERVER, native("服务器", "server", 128, "服务器负载和运行状态，仅管理员可查看"), ""),
    ]
}
fn read(text: &str) -> Manifest {
    serde_json::from_str(text).expect("checked by a test")
}
/// Made with nothing but what every component has, and offered in the market: id, category, manifest, page.
fn examples() -> [(&'static str, &'static str, Manifest, &'static str); 3] {
    [
        ("c_plan", "life", read(include_str!("../../components/plan/manifest.json")), include_str!("../../components/plan/index.html")),
        ("c_saved", "life", read(include_str!("../../components/saved/manifest.json")), include_str!("../../components/saved/index.html")),
        (
            "c_notes",
            "productivity",
            read(include_str!("../../components/notes/manifest.json")),
            include_str!("../../components/notes/index.html"),
        ),
    ]
}
pub async fn seed(app: &App) -> Res<()> {
    for (id, manifest, html) in own() {
        let mut tx = Tx::begin(&app.db).await?;
        let hash = keep_code(&mut tx, &manifest, html).await?;
        store::seed(&mut tx, id, &hash).await?;
        store::renew(&mut tx, id).await?;
        tx.commit().await?;
    }
    for (id, category, manifest, html) in examples() {
        let mut tx = Tx::begin(&app.db).await?;
        let hash = keep_code(&mut tx, &manifest, html).await?;
        store::seed(&mut tx, id, &hash).await?;
        let version = store::newest(&mut tx, id).await?.map_or(1, |(version, _)| version);
        store::seed_listing(&mut tx, id, version, category, &market::search_text(&manifest.name, &manifest.about, "", category)).await?;
        tx.commit().await?;
    }
    Ok(())
}
async fn keep_code(tx: &mut Tx, manifest: &Manifest, html: &str) -> Res<String> {
    let hash = sha256_hex(&format!("{}\n{html}", serde_json::to_string(manifest)?));
    store::add_bundle(&mut **tx, &hash, manifest, html).await?;
    Ok(hash)
}

// ---- components

/// The code by its hash, which nobody can guess. Refused when the component was disabled by an administrator.
pub async fn code(app: &App, hash: &str) -> Res<(Manifest, String)> {
    let (manifest, html) = store::bundle(&app.db, hash).await?.ok_or_else(not_found)?;
    Ok((manifest.0, html))
}
pub async fn disabled_reason_of_hash(app: &App, hash: &str, component_id: Option<&str>) -> Res<Option<String>> {
    store::hash_disabled(&app.db, hash, component_id).await
}
pub fn disabled_error(reason: Option<&str>) -> Fail {
    let msg = match reason.map(str::trim).filter(|r| !r.is_empty()) {
        Some(r) => format!("这个插件已被管理员停用：{r}"),
        None => "这个插件已被管理员停用".into(),
    };
    Fail::new(403, "component_disabled", msg)
}
pub async fn component_meta(conn: &mut Conn, id: &str) -> Res<ComponentMeta> {
    store::component_meta(conn, id).await?.ok_or_else(not_found)
}
pub async fn ensure_enabled(conn: &mut Conn, id: &str) -> Res<ComponentMeta> {
    let meta = component_meta(conn, id).await?;
    if meta.disabled_at.is_some() {
        return Err(disabled_error(meta.disabled_reason.as_deref()));
    }
    Ok(meta)
}
pub async fn version_manifest(conn: &mut Conn, id: &str, version: i64) -> Res<Manifest> {
    store::bundle_manifest(conn, id, version).await?.map(|j| j.0).ok_or_else(not_found)
}
pub async fn version_hash(conn: &mut Conn, id: &str, version: Option<i64>) -> Res<(i64, String)> {
    let found = match version {
        Some(v) => store::version(conn, id, v).await?.map(|h| (v, h)),
        None => store::newest(conn, id).await?,
    };
    found.ok_or_else(not_found)
}
pub async fn used_by_user(conn: &mut Conn, user_id: &str, component_id: &str, chats: &[String]) -> Res<bool> {
    store::component_used_by_user(conn, user_id, component_id, chats).await
}
/// All versions. Whoever knows the id was shown the component.
pub async fn about(app: &App, id: &str, chats: &[String]) -> Res<Value> {
    let mut about = store::about(&app.db, id).await?.ok_or_else(not_found)?;
    about["chats"] = store::used_in(&app.db, id, chats).await?.into();
    Ok(about)
}
pub async fn library(app: &App, user_id: &str, chats: &[String]) -> Res<Vec<Value>> {
    let mut rows = store::library(&app.db, user_id, chats).await?;
    let mut conn = app.db.acquire().await?;
    for row in &mut rows {
        let id = row["id"].as_str().unwrap_or_default().to_owned();
        let ver = row["version"].as_i64().unwrap_or(1);
        let latest = row["latest"].as_i64().unwrap_or(ver);
        let has_update = latest > ver;
        row["has_update"] = json!(has_update);
        if has_update
            && let (Ok(old_m), Ok(new_m)) = (version_manifest(&mut conn, &id, ver).await, version_manifest(&mut conn, &id, latest).await)
        {
            let (perms, hosts) = market::added_permits(&old_m, &new_m);
            row["permissions_changed"] = json!(!perms.is_empty() || !hosts.is_empty());
            row["added_permissions"] = json!(perms);
            row["added_hosts"] = json!(hosts);
        } else {
            row["permissions_changed"] = json!(false);
            row["added_permissions"] = json!([]);
            row["added_hosts"] = json!([]);
        }
        if let Some(placed_list) = row["chats"].as_array_mut() {
            for item in placed_list {
                let pv = item["version"].as_i64().unwrap_or(ver);
                item["latest"] = json!(latest);
                item["has_update"] = json!(latest > pv);
                if latest > pv
                    && let (Ok(old_m), Ok(new_m)) =
                        (version_manifest(&mut conn, &id, pv).await, version_manifest(&mut conn, &id, latest).await)
                {
                    let (perms, hosts) = market::added_permits(&old_m, &new_m);
                    item["permissions_changed"] = json!(!perms.is_empty() || !hosts.is_empty());
                    item["added_permissions"] = json!(perms);
                    item["added_hosts"] = json!(hosts);
                } else {
                    item["permissions_changed"] = json!(false);
                }
            }
        }
    }
    Ok(rows)
}
/// Those everybody has.
pub fn with_fan() -> Vec<Value> {
    own()
        .into_iter()
        .map(|(id, m, _)| json!({"id": id, "name": m.name, "icon": m.icon, "color": m.color, "about": m.about, "native": m.native}))
        .collect()
}
/// The card that is sent when somebody shows a component. It carries nothing of what is in it.
pub async fn card(app: &App, id: &str, version: Option<i64>) -> Res<Value> {
    let about = store::about(&app.db, id).await?.filter(|a| a["versions"][0]["manifest"]["native"] != true).ok_or_else(not_found)?;
    let versions = about["versions"].as_array().map_or(&[][..], Vec::as_slice);
    let shown = versions.iter().find(|v| version.is_none_or(|wanted| v["version"] == wanted)).ok_or_else(not_found)?;
    let m = &shown["manifest"];
    Ok(
        json!({"kind": "card", "type": "component", "id": id, "version": shown["version"], "name": m["name"], "icon": m["icon"], "color": m["color"], "text": m["about"]}),
    )
}
/// Take a component, or another version of it, into one's own. When updating to a version that asks for more permissions,
/// `confirm_permissions` must be true.
pub async fn keep(
    tx: &mut Tx,
    user_id: &str,
    id: &str,
    version: Option<i64>,
    from_id: Option<&str>,
    confirm_permissions: bool,
) -> Res<i64> {
    ensure_enabled(tx, id).await?;
    let version = version_or_newest(tx, id, version).await?;
    if let Some(old_ver) = store::library_version(tx, user_id, id).await?
        && old_ver != version
    {
        let old_m = version_manifest(tx, id, old_ver).await?;
        let new_m = version_manifest(tx, id, version).await?;
        let (perms, hosts) = market::added_permits(&old_m, &new_m);
        if (!perms.is_empty() || !hosts.is_empty()) && !confirm_permissions {
            return Err(market::permissions_changed(perms, hosts));
        }
    }
    store::keep(tx, user_id, id, version, from_id).await?;
    Ok(version)
}
pub async fn unkeep(app: &App, user_id: &str, id: &str) -> Res<()> {
    store::unkeep(&app.db, user_id, id).await
}
async fn version_or_newest(tx: &mut Tx, id: &str, version: Option<i64>) -> Res<i64> {
    match version {
        Some(version) => store::version(tx, id, version).await?.map(|_| version),
        None => store::newest(tx, id).await?.map(|(version, _)| version),
    }
    .ok_or_else(not_found)
}
/// A copy of one's own to go on with. Where it came from is remembered.
pub async fn copy(tx: &mut Tx, user_id: &str, id: &str, version: Option<i64>) -> Res<String> {
    let meta = ensure_enabled(tx, id).await?;
    let version = version_or_newest(tx, id, version).await?;
    let hash = store::version(tx, id, version).await?.ok_or_else(not_found)?;
    let copied =
        store::add_component_with_origin(tx, user_id, Some(id), meta.origin_author.as_deref(), meta.origin_source.as_deref(), &hash)
            .await?;
    store::keep(tx, user_id, &copied, 1, None).await?;
    Ok(copied)
}

pub struct Made<'a> {
    pub chat_id: &'a str,
    pub user_id: &'a str,
    pub bot_id: &'a str,
    pub run_id: &'a str,
    /// The component this is to be a new version of.
    pub component_id: Option<String>,
}
/// Something a Bot wrote: everybody in the chat may look at it, whoever asked for it can take it.
pub async fn draft(tx: &mut Tx, made: &Made<'_>, manifest: Manifest, html: &str) -> Res<String> {
    manifest::check_code(html)?;
    let manifest = manifest.check()?;
    if let Some(id) = &made.component_id {
        store::newest(tx, id).await?.ok_or_else(|| Fail::new(404, "not_found", "没有这个插件"))?;
    }
    let hash = keep_code(tx, &manifest, html).await?;
    let id = new_id("d");
    let draft = Draft {
        id: id.clone(),
        chat_id: made.chat_id.into(),
        user_id: made.user_id.into(),
        bot_id: made.bot_id.into(),
        component_id: made.component_id.clone(),
        hash,
    };
    store::add_draft(tx, &draft, made.run_id).await?;
    Ok(id)
}
/// Take what the Bot made: a new version of one's own component, or a new component. Returns the component and its version.
pub async fn take_draft(tx: &mut Tx, user_id: &str, draft_id: &str) -> Res<(Draft, String, i64)> {
    let draft = store::draft(tx, draft_id).await?.filter(|d| d.user_id == user_id).ok_or_else(not_found)?;
    let (id, version) = publish(tx, user_id, draft.component_id.as_deref(), &draft.hash).await?;
    store::settle_drafts(tx, &draft, &id).await?;
    Ok((draft, id, version))
}
/// A component of somebody else is not changed: what is made from it is a new one.
async fn publish(tx: &mut Tx, user_id: &str, onto: Option<&str>, hash: &str) -> Res<(String, i64)> {
    let author = match onto {
        Some(id) => store::component(tx, id).await?.ok_or_else(not_found)?.0,
        None => None,
    };
    let (id, version) = match onto {
        Some(id) if author.as_deref() == Some(user_id) => {
            let (newest, old) = store::newest(tx, id).await?.ok_or_else(not_found)?;
            if old != hash {
                store::add_version(tx, id, newest + 1, hash).await?;
            }
            (id.to_owned(), newest + i64::from(old != hash))
        }
        _ => (store::add_component(tx, user_id, onto, hash).await?, 1),
    };
    store::keep(tx, user_id, &id, version, None).await?;
    Ok((id, version))
}
/// From a file or external repository: its own component, preserving external author and license when provided.
pub async fn import(tx: &mut Tx, user_id: &str, manifest: Manifest, html: &str) -> Res<String> {
    import_with_origin(tx, user_id, manifest, html, None, None).await
}
pub async fn import_with_origin(
    tx: &mut Tx,
    user_id: &str,
    mut manifest: Manifest,
    html: &str,
    origin_author: Option<&str>,
    origin_source: Option<&str>,
) -> Res<String> {
    manifest::check_code(html)?;
    manifest = manifest.check()?;
    let hash = keep_code(tx, &manifest, html).await?;
    let origin_author = origin_author.map(str::trim).filter(|s| !s.is_empty()).map(|s| s.chars().take(100).collect::<String>());
    let origin_source = origin_source.map(str::trim).filter(|s| !s.is_empty()).map(|s| s.chars().take(300).collect::<String>());
    let id = store::add_component_with_origin(tx, user_id, None, origin_author.as_deref(), origin_source.as_deref(), &hash).await?;
    store::keep(tx, user_id, &id, 1, None).await?;
    Ok(id)
}

// ---- in a chat. The chat is locked, and whoever asks may do it: `collab` has seen to that.

/// What a new chat begins with.
pub async fn begin(tx: &mut Tx, chat_id: &str, ids: &[&str]) -> Res<()> {
    if !store::ever_placed(tx, chat_id).await? {
        for id in ids {
            let version = version_or_newest(tx, id, None).await?;
            store::place(tx, chat_id, id, version, None).await?;
        }
    }
    Ok(())
}
pub async fn placed(conn: &mut Conn, id: &str) -> Res<Placed> {
    store::placed(conn, id).await?.ok_or_else(not_found)
}
pub async fn placed_in(conn: &mut Conn, chat_id: &str) -> Res<Vec<Placed>> {
    store::placed_in(conn, chat_id).await
}
pub async fn place(tx: &mut Tx, chat_id: &str, id: &str, version: Option<i64>, by: &str) -> Res<Placed> {
    ensure_enabled(tx, id).await?;
    let version = version_or_newest(tx, id, version).await?;
    if store::placed_in(tx, chat_id).await?.len() >= MAX_PLACED {
        return Err(Fail::new(409, "panel_full", format!("一个聊天最多放 {MAX_PLACED} 个插件")));
    }
    let placement = store::place(tx, chat_id, id, version, Some(by)).await?;
    placed(tx, &placement).await
}
/// Its contents stay for a while; putting it back brings them back.
pub async fn set_removed(tx: &mut Tx, placed: &Placed, removed: bool) -> Res<()> {
    if placed.removed_at.is_some_and(|at| at < now() - KEPT) {
        return Err(not_found());
    }
    if placed.removed_at.is_some() != removed { store::set_removed(tx, placed, removed).await } else { Ok(()) }
}

#[derive(Deserialize)]
pub struct Converted {
    collection: String,
    id: String,
    body: Fields,
}
/// Use another version. When permissions grow, `confirm_permissions` must be true. When its contents have another form the
/// page has converted them, in the component itself; either all of it is taken or nothing changes. Going back restores what was there before.
pub async fn set_version(
    tx: &mut Tx,
    old: &Placed,
    version: i64,
    converted: Option<Vec<Converted>>,
    confirm_permissions: bool,
    by: (&str, &str),
) -> Res<()> {
    if old.disabled_at.is_some() {
        return Err(disabled_error(old.disabled_reason.as_deref()));
    }
    let hash = store::version(tx, &old.component_id, version).await?.ok_or_else(not_found)?;
    if hash == old.hash {
        return Ok(());
    }
    let new_manifest = version_manifest(tx, &old.component_id, version).await?;
    let (perms, hosts) = market::added_permits(&old.manifest, &new_manifest);
    if (!perms.is_empty() || !hosts.is_empty()) && !confirm_permissions {
        return Err(market::permissions_changed(perms, hosts));
    }
    let items = store::all(tx, &old.id).await?;
    store::set_version(tx, old, version, None).await?;
    let new = placed(tx, &old.id).await?;
    if new.manifest.format == old.manifest.format {
        return store::apply(tx, &new, &store::Change { id: &new_id("e"), run_id: None, chat_id: None, by }, &[]).await.map(drop); // counts what this version counts
    }
    let missing = || Fail::new(409, "needs_conversion", "新版本的内容格式已变更，转换失败，已保留原版本");
    let wanted: Vec<Converted> = match converted {
        Some(converted) => converted,
        None => {
            let kept = store::snapshot(tx, &old.id).await?.filter(|s| s["version"] == version).ok_or_else(missing)?;
            serde_json::from_value(kept["items"].clone())?
        }
    };
    let snapshot = json!({"version": old.version, "items": items.iter().map(|i| json!({"collection": i.collection, "id": i.id, "body": i.body})).collect::<Vec<_>>()});
    store::set_version(tx, old, version, Some(&snapshot)).await?;
    let mut before: HashMap<(String, String), Fields> = items.into_iter().map(|i| ((i.collection, i.id), i.body.0)).collect();
    let mut steps = Vec::new();
    for item in wanted {
        let collection = new.collection(&item.collection).ok_or_else(missing)?;
        let body = collection.merge(None, item.body, true)?;
        steps.push(step(collection, item.collection.clone(), item.id.clone(), before.remove(&(item.collection, item.id)), Some(body)));
    }
    steps.extend(before.into_iter().map(|((collection, id), body)| store::Step {
        collection,
        id,
        before: Some(body),
        after: None,
        remind_at: None,
    }));
    store::apply(tx, &new, &store::Change { id: &new_id("e"), run_id: None, chat_id: None, by }, &steps).await?;
    store::forget_history(tx, &new.id).await
}

/// The rows of a chat, with the line below each name.
pub async fn news(conn: &mut Conn, chat_id: &str, since: i64) -> Res<Vec<Value>> {
    let rows = store::news(conn, chat_id, since).await?;
    Ok(rows
        .into_iter()
        .map(|(p, mut row)| {
            let m = &p.manifest;
            let counts: Vec<i64> = row["counts"].as_array().into_iter().flatten().filter_map(Value::as_i64).collect();
            let lines: Vec<String> = m.summary.iter().zip(&counts).filter(|(_, n)| **n > 0).map(|(s, n)| s.text.replace("{n}", &n.to_string())).take(2).collect();
            let more = json!({
                "id": p.id, "component_id": p.component_id, "version": p.version, "hash": p.hash, "removed_at": p.removed_at, "native": m.native,
                "disabled": p.disabled_at.is_some(), "disabled_reason": p.disabled_reason,
                "listed_state": p.listed_state, "latest_version": p.latest_version, "has_update": p.latest_version > p.version,
                "name": m.name, "icon": m.icon, "color": m.color, "card": m.card.is_some(), "sub": if lines.is_empty() { m.empty.clone() } else { lines.join("，") }
            });
            if let (Some(row), Value::Object(more)) = (row.as_object_mut(), more) {
                row.remove("counts");
                row.extend(more);
            }
            row
        })
        .collect())
}
/// The components with contents in one line, if anything changed after `since`.
pub async fn line(tx: &mut Tx, chat_id: &str, since: i64) -> Res<Option<String>> {
    let rows = news(tx, chat_id, 0).await?;
    let there: Vec<&Value> = rows.iter().filter(|r| r["native"] != true && r["removed_at"].is_null()).collect();
    // Every chat begins with the same empty ones: a Bot knows of them already.
    let usual = since == 0 && there.iter().all(|r| r["component_id"] == TODO || r["component_id"] == ALBUM);
    if there.is_empty() || !store::changed_since(tx, chat_id, since).await? || (usual && !store::has_items(tx, chat_id).await?) {
        return Ok(None);
    }
    let one = |r: &&Value| {
        format!("{}（{}）", r["name"].as_str().unwrap_or_default(), r["sub"].as_str().filter(|s| !s.is_empty()).unwrap_or("空的"))
    };
    Ok(Some(there.iter().map(one).collect::<Vec<_>>().join("、")))
}
/// What Bots did to contents, and what they made, in these runs or in all.
pub async fn of_runs(conn: &mut Conn, chat_id: &str, since: i64, runs: Option<&[String]>) -> Res<(Vec<Value>, Vec<Value>)> {
    Ok((store::changes_of_runs(conn, chat_id, since, runs).await?, store::drafts_of_runs(conn, chat_id, since, runs).await?))
}

// ---- contents

pub async fn items(conn: &mut Conn, placement_id: &str, since: i64) -> Res<Vec<Value>> {
    store::items_since(conn, placement_id, since).await
}
pub async fn page(conn: &mut Conn, placed: &Placed, collection: &str, with: &Fields, skip: i64, most: i64) -> Res<Vec<Value>> {
    store::items_page(conn, &placed.id, collection, with, skip.max(0), most.clamp(1, 200)).await
}
/// Its kind and what is in it.
pub async fn item(tx: &mut Tx, placement_id: &str, id: &str) -> Res<Option<(String, Fields)>> {
    Ok(store::existing(tx, placement_id, &[id.to_owned()]).await?.into_iter().next().map(|i| (i.collection, i.body.0)))
}
pub async fn count(conn: &mut Conn, placement_id: &str, collection: &str, with: &Fields) -> Res<i64> {
    store::count(conn, placement_id, collection, with).await
}
pub async fn how_many(conn: &mut Conn, placement_id: &str) -> Res<Vec<(String, i64)>> {
    store::how_many(conn, placement_id).await
}

#[derive(Debug, Clone, Deserialize)]
pub struct Edit {
    pub collection: String,
    /// Without one it is new. A page chooses the id itself, so sending it again adds nothing twice.
    #[serde(default)]
    pub id: Option<String>,
    /// The fields to change; null takes one away. Without any the item is deleted.
    #[serde(default)]
    pub fields: Option<Fields>,
}
/// Who does it: a user or a Bot, and in which run.
#[derive(Debug, Clone, Copy)]
pub struct By<'a> {
    pub kind: &'a str,
    pub id: &'a str,
    pub run_id: Option<&'a str>,
    /// The chat this is shown in, when that is not the one the component is in.
    pub chat_id: Option<&'a str>,
}
/// One item before and after a change.
#[derive(Debug, Clone)]
pub struct Edited {
    pub collection: String,
    pub id: String,
    pub before: Option<Fields>,
    pub after: Option<Fields>,
}
pub struct Written {
    pub change_id: String,
    pub items: Vec<Edited>,
}

fn step(collection: &Collection, name: String, id: String, before: Option<Fields>, after: Option<Fields>) -> store::Step {
    let remind_at = after.as_ref().and_then(|body| collection.remind_at(body)).filter(|at| *at > now());
    store::Step { collection: name, id, before, after, remind_at }
}
fn good_id(id: &str) -> bool {
    (1..=60).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// Every item is changed by itself and field by field, so two people writing at once keep what both wrote.
pub async fn write(tx: &mut Tx, placed: &Placed, by: By<'_>, edits: Vec<Edit>) -> Res<Written> {
    if edits.is_empty() || edits.len() > MAX_STEPS {
        return Err(Fail::new(422, "invalid", format!("一次改 1 到 {MAX_STEPS} 项")));
    }
    let ids: Vec<String> = edits.iter().filter_map(|e| e.id.clone()).collect();
    let mut now_there: HashMap<(String, String), Fields> =
        store::existing(tx, &placed.id, &ids).await?.into_iter().map(|i| ((i.collection, i.id), i.body.0)).collect();
    let mut steps: Vec<store::Step> = Vec::new();
    for edit in edits {
        let collection =
            placed.collection(&edit.collection).ok_or_else(|| Fail::new(422, "bad_item", format!("没有 {} 这种内容", edit.collection)))?;
        let id = edit.id.unwrap_or_else(|| new_id("i"));
        if !good_id(&id) {
            return Err(Fail::new(422, "bad_item", "编号无效"));
        }
        let key = (edit.collection, id);
        let old = now_there.get(&key).cloned();
        let new = match edit.fields {
            Some(fields) => Some(collection.merge(old.as_ref(), fields, false)?),
            None => None,
        };
        if old == new {
            continue;
        }
        match &new {
            Some(body) => drop(now_there.insert(key.clone(), body.clone())),
            None => drop(now_there.remove(&key)),
        }
        // The same item twice in one request is one step.
        let first = steps.iter().position(|s| s.collection == key.0 && s.id == key.1).map(|i| steps.remove(i));
        let before = first.map_or(old, |s| s.before);
        steps.push(step(collection, key.0, key.1, before, new));
    }
    carry_out(tx, placed, by, steps).await
}
async fn carry_out(tx: &mut Tx, placed: &Placed, by: By<'_>, steps: Vec<store::Step>) -> Res<Written> {
    let change_id = new_id("e");
    if !steps.is_empty() {
        let bytes = store::apply(
            tx,
            placed,
            &store::Change { id: &change_id, run_id: by.run_id, chat_id: by.chat_id, by: (by.kind, by.id) },
            &steps,
        )
        .await?;
        if bytes > MAX_BYTES && bytes > placed.bytes {
            return Err(Fail::new(413, "component_full", "该插件内容已达 20 MB 上限，请先删除部分内容"));
        }
    }
    let items = steps.into_iter().map(|s| Edited { collection: s.collection, id: s.id, before: s.before, after: s.after }).collect();
    Ok(Written { change_id, items })
}

pub async fn place_of_change(app: &App, change_id: &str) -> Res<String> {
    store::change_place(&app.db, change_id).await?.ok_or_else(not_found)
}
pub async fn newest_change_of(tx: &mut Tx, run_id: &str) -> Res<Option<(String, String)>> {
    store::newest_change_of(tx, run_id).await
}
/// Take changes back. What somebody has changed since stays as it is; how many of those there were is returned.
pub async fn undo(tx: &mut Tx, placed: &Placed, changes: &[String], by: By<'_>) -> Res<(Written, usize)> {
    let before = store::before(tx, &placed.id, changes).await?;
    let ids: Vec<String> = before.iter().map(|(_, id, _)| id.clone()).collect();
    let last: HashMap<(String, String), store::Item> =
        store::last_changes(tx, &placed.id, &ids).await?.into_iter().map(|i| ((i.collection.clone(), i.id.clone()), i)).collect();
    let there: HashSet<(String, String)> = store::existing(tx, &placed.id, &ids).await?.into_iter().map(|i| (i.collection, i.id)).collect();
    let (mut steps, mut left) = (Vec::new(), 0);
    for (collection, id, old) in before {
        let key = (collection, id);
        let (Some(item), Some(form)) = (last.get(&key), placed.collection(&key.0)) else { continue };
        if !changes.contains(&item.change_id) {
            left += 1;
            continue;
        }
        let now = there.contains(&key).then(|| item.body.0.clone());
        let old = old.map(|o| o.0);
        if now != old {
            steps.push(step(form, key.0, key.1, now, old));
        }
    }
    let written = carry_out(tx, placed, by, steps).await?;
    store::set_undone(tx, changes).await?;
    Ok((written, left))
}
pub async fn chats_of_changes(tx: &mut Tx, changes: &[String]) -> Res<Vec<String>> {
    store::chats_of_changes(tx, changes).await
}
pub async fn chat_of_draft(tx: &mut Tx, id: &str) -> Res<Option<String>> {
    Ok(store::draft(tx, id).await?.map(|d| d.chat_id))
}
pub async fn history(app: &App, placement_id: &str, before: i64) -> Res<Vec<Value>> {
    store::history(&app.db, placement_id, before).await
}

pub async fn due(tx: &mut Tx) -> Res<Vec<Reminder>> {
    store::due(tx).await
}
/// Returns the pictures nothing uses any more.
pub async fn tidy(tx: &mut Tx) -> Res<Vec<String>> {
    let mut gone = Vec::new();
    for body in store::purge(tx, now() - KEPT).await? {
        let texts = body.values().flat_map(|v| v.as_array().map_or(std::slice::from_ref(v), Vec::as_slice)).filter_map(Value::as_str);
        for id in texts.filter(|v| v.starts_with("f_") && v.len() == 28) {
            if !store::mentions(tx, id).await? {
                gone.push(id.to_owned());
            }
        }
    }
    Ok(gone)
}
/// Nobody is left who could read this chat.
pub async fn erase(tx: &mut Tx, chat_id: &str) -> Res<()> {
    store::erase(tx, chat_id).await
}

// ---- market, disabling, indexes and reports

pub async fn chats_with_component(conn: &mut Conn, component_id: &str) -> Res<Vec<String>> {
    store::chats_with_component(conn, component_id).await
}
pub async fn touch_placements_in_chat(tx: &mut Tx, chat_id: &str, component_id: &str) -> Res<()> {
    store::touch_placements_in_chat(tx, chat_id, component_id).await
}
pub async fn upsert_listing(tx: &mut Tx, component_id: &str, version: i64, category: &str, summary: &str, search_text: &str) -> Res<()> {
    store::upsert_listing(tx, component_id, version, category, summary, search_text).await
}
pub async fn unlist(tx: &mut Tx, component_id: &str) -> Res<bool> {
    store::unlist(tx, component_id).await
}
pub async fn set_disabled(tx: &mut Tx, component_id: &str, by: Option<&str>, reason: Option<&str>) -> Res<()> {
    store::set_disabled(tx, component_id, by, reason).await
}
pub async fn browse_listings(app: &App, q: &ListingQuery<'_>) -> Res<(Vec<Value>, i64)> {
    store::browse_listings(&app.db, q).await
}
pub async fn listing(app: &App, user_id: &str, component_id: &str) -> Res<Option<Value>> {
    store::listing(&app.db, user_id, component_id).await
}
pub async fn public_index(app: &App) -> Res<Vec<Value>> {
    store::public_index(&app.db).await
}
pub async fn shot_count(tx: &mut Tx, component_id: &str) -> Res<i64> {
    store::shot_count(tx, component_id).await
}
pub async fn add_shot(tx: &mut Tx, component_id: &str, blob: &str, mime: &str, size: i64) -> Res<String> {
    store::add_shot(tx, component_id, blob, mime, size).await
}
pub async fn shot(app: &App, id: &str) -> Res<Option<(String, String, String)>> {
    store::shot(&app.db, id).await
}
pub async fn remove_shot(tx: &mut Tx, component_id: &str, shot_id: &str) -> Res<Option<String>> {
    store::remove_shot(tx, component_id, shot_id).await
}
pub async fn add_index(app: &App, url: &str, name: &str, by: &str) -> Res<Option<String>> {
    store::add_index(&app.db, url, name, by).await
}
pub async fn list_indexes(app: &App) -> Res<Vec<Value>> {
    store::list_indexes(&app.db).await
}
pub async fn get_index(app: &App, id: &str) -> Res<(String, String)> {
    store::get_index(&app.db, id).await?.ok_or_else(not_found)
}
pub async fn remove_index(app: &App, id: &str) -> Res<bool> {
    store::remove_index(&app.db, id).await
}
pub async fn has_open_report(app: &App, component_id: &str, reporter_id: &str) -> Res<bool> {
    store::has_open_report(&app.db, component_id, reporter_id).await
}
pub async fn add_report(app: &App, component_id: &str, reporter_id: &str, reason: &str, detail: &str) -> Res<String> {
    store::add_report(&app.db, component_id, reporter_id, reason, detail).await
}
pub async fn reports(app: &App, state: Option<&str>, limit: i64, offset: i64) -> Res<(Vec<Value>, i64)> {
    store::reports(&app.db, state, limit, offset).await
}
pub async fn report(tx: &mut Tx, id: &str) -> Res<ReportRow> {
    store::report(tx, id).await?.ok_or_else(not_found)
}
pub async fn handle_report(tx: &mut Tx, id: &str, state: &str, by: &str, resolution: &str) -> Res<()> {
    store::handle_report(tx, id, state, by, resolution).await
}

#[cfg(test)]
mod tests {
    #[test]
    fn own_components_are_right() {
        let examples = super::examples().map(|(id, _, m, html)| (id, m, html));
        for (id, read, html) in super::own().into_iter().chain(examples) {
            if !read.native {
                super::manifest::check_code(html).unwrap();
                read.check().unwrap_or_else(|f| panic!("{id}: {}", f.message));
            }
        }
    }
}
