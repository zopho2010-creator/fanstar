//! Component market coordination: publishing, browsing, screenshots, updates, export/import, disabling, and reports.
use std::collections::{HashMap, HashSet};

use axum::body::Bytes;
use futures_util::{Stream, StreamExt};
use serde_json::{Value, json};

use crate::{
    chat,
    identity::{self, User},
    panel::{
        self, ExportedFile, ListingQuery, MAX_FETCH_BUNDLE_BYTES, MAX_FETCH_INDEX_BYTES, MAX_FETCH_TAR_BYTES, MAX_SHOT_BYTES, MAX_SHOTS,
        MarketIndex, Origin,
        market::{self as rules},
    },
    platform::{App, DAY, Fail, MINUTE, Res, Tx, not_found},
};

fn is_admin(user: &User) -> bool {
    user.role == "admin"
}

fn require_admin(user: &User) -> Res<()> {
    if is_admin(user) { Ok(()) } else { Err(not_found()) }
}

/// Lock all chats containing `component_id` in sorted order and bump their placement rev so sync streams update everywhere.
async fn notify_chats(tx: &mut Tx, component_id: &str) -> Res<()> {
    let chats = panel::chats_with_component(tx, component_id).await?;
    for chat_id in &chats {
        panel::touch_placements_in_chat(tx, chat_id, component_id).await?;
    }
    Ok(())
}

async fn attach_author_names(app: &App, items: &mut [Value], key: &str, out_key: &str, fallback_origin: bool) -> Res<()> {
    let ids: Vec<String> = items.iter().filter_map(|v| v[key].as_str().map(str::to_owned)).collect::<HashSet<_>>().into_iter().collect();
    if ids.is_empty() && !fallback_origin {
        return Ok(());
    }
    let names: HashMap<String, String> = if ids.is_empty() {
        HashMap::new()
    } else {
        let mut conn = app.db.acquire().await?;
        identity::people(&mut conn, &ids).await?.into_iter().map(|p| (p.id, p.name)).collect()
    };
    for item in items {
        let name = item[key]
            .as_str()
            .and_then(|id| names.get(id))
            .cloned()
            .or_else(|| if fallback_origin { item["origin_author"].as_str().map(str::to_owned) } else { None });
        item[out_key] = json!(name);
    }
    Ok(())
}

// ---- publishing & unlisting (X9, X10, X12)

pub struct Publish<'a> {
    pub component_id: &'a str,
    pub version: Option<i64>,
    pub category: &'a str,
    pub summary: &'a str,
}

pub async fn publish(app: &App, user: &User, req: Publish<'_>) -> Res<Value> {
    let category = rules::check_category(req.category)?;
    let summary = rules::check_reason_text(req.summary, 200, false)?;
    let mut tx = Tx::begin(&app.db).await?;
    let meta = panel::component_meta(&mut tx, req.component_id).await?;
    if meta.author_id.as_deref() != Some(&user.id) {
        return Err(Fail::new(403, "author_only", "只有插件作者可以发布"));
    }
    if meta.disabled_at.is_some() {
        return Err(panel::disabled_error(meta.disabled_reason.as_deref()));
    }
    let (version, _) = panel::version_hash(&mut tx, req.component_id, req.version).await?;
    let manifest = panel::version_manifest(&mut tx, req.component_id, version).await?;
    let search = rules::search_text(&manifest.name, &manifest.about, &summary, category);
    panel::upsert_listing(&mut tx, req.component_id, version, category, &summary, &search).await?;
    notify_chats(&mut tx, req.component_id).await?;
    tx.commit().await?;
    Ok(json!({"component_id": req.component_id, "version": version, "category": category, "state": "listed"}))
}

pub async fn unlist(app: &App, user: &User, component_id: &str) -> Res<()> {
    let mut tx = Tx::begin(&app.db).await?;
    let meta = panel::component_meta(&mut tx, component_id).await?;
    if meta.author_id.as_deref() != Some(&user.id) && !is_admin(user) {
        return Err(Fail::new(403, "author_only", "只有作者或管理员可以下架"));
    }
    if panel::unlist(&mut tx, component_id).await? {
        notify_chats(&mut tx, component_id).await?;
    }
    tx.commit().await
}

// ---- browsing & details (X9)

pub struct Browse<'a> {
    pub category: Option<&'a str>,
    pub q: Option<&'a str>,
    pub include_unlisted: bool,
    pub include_disabled: bool,
    pub limit: i64,
    pub offset: i64,
}

pub async fn browse(app: &App, user: &User, req: Browse<'_>) -> Res<Value> {
    let category = match req.category.map(str::trim).filter(|s| !s.is_empty()) {
        Some(c) => Some(rules::check_category(c)?),
        None => None,
    };
    let pattern = req.q.map(rules::escape_like).filter(|s| !s.is_empty()).map(|s| format!("%{s}%"));
    let limit = req.limit.clamp(1, 100);
    let offset = req.offset.max(0);
    let admin = is_admin(user);
    let query = ListingQuery {
        user_id: &user.id,
        category,
        like_pattern: pattern.as_deref(),
        include_unlisted: admin && req.include_unlisted,
        include_disabled: admin && req.include_disabled,
        limit,
        offset,
    };
    let (mut items, total) = panel::browse_listings(app, &query).await?;
    attach_author_names(app, &mut items, "author_id", "author_name", true).await?;
    Ok(json!({
        "items": items,
        "total": total,
        "limit": limit,
        "offset": offset,
        "categories": rules::categories(),
    }))
}

pub async fn detail(app: &App, user: &User, component_id: &str) -> Res<Value> {
    let mut item = panel::listing(app, &user.id, component_id).await?.ok_or_else(not_found)?;
    let is_listed = item["state"] == "listed";
    let is_disabled = item["disabled"] == true;
    let is_author = item["author_id"].as_str() == Some(&user.id);
    if (!is_listed || is_disabled) && !is_author && !is_admin(user) {
        let chats = chat::of_user(app, &user.id).await?;
        let mut conn = app.db.acquire().await?;
        if !panel::used_by_user(&mut conn, &user.id, component_id, &chats).await? {
            return Err(not_found());
        }
    }
    attach_author_names(app, std::slice::from_mut(&mut item), "author_id", "author_name", true).await?;
    Ok(item)
}

// ---- screenshots (X9)

pub async fn add_shot<E>(
    app: &App,
    user: &User,
    component_id: &str,
    mime: &str,
    mut body: impl Stream<Item = Result<Bytes, E>> + Unpin,
) -> Res<Value> {
    if !chat::IMAGES.contains(&mime) {
        return Err(Fail::new(400, "bad_image", "截图只支持 PNG、JPEG、GIF、WebP 或 AVIF 图片"));
    }
    // Check ownership before reading the body.
    {
        let mut conn = app.db.acquire().await?;
        let meta = panel::component_meta(&mut conn, component_id).await?;
        if meta.author_id.as_deref() != Some(&user.id) {
            return Err(Fail::new(403, "author_only", "只有插件作者可以上传截图"));
        }
        if meta.disabled_at.is_some() {
            return Err(panel::disabled_error(meta.disabled_reason.as_deref()));
        }
    }
    // Buffer up to MAX_SHOT_BYTES so we can verify real image magic bytes before writing to Files.
    let mut data = Vec::new();
    while let Some(chunk) = body.next().await {
        let chunk = chunk.map_err(|_| Fail::new(400, "upload_broken", "上传中断，请重试"))?;
        if (data.len() + chunk.len()) as u64 > MAX_SHOT_BYTES {
            return Err(Fail::new(413, "file_too_large", "截图不能超过 5 MB"));
        }
        data.extend_from_slice(&chunk);
    }
    if data.is_empty() {
        return Err(Fail::new(400, "file_empty", "文件为空"));
    }
    if !rules::verify_image(mime, &data) {
        return Err(Fail::new(400, "bad_image", "文件内容不是有效的图片"));
    }
    let saved = app
        .files
        .save(futures_util::stream::iter(std::iter::once(Ok::<_, std::convert::Infallible>(Bytes::from(data)))), MAX_SHOT_BYTES)
        .await?;
    let mut tx = Tx::begin(&app.db).await?;
    let meta = panel::component_meta(&mut tx, component_id).await?;
    if meta.author_id.as_deref() != Some(&user.id) {
        app.files.delete(&[saved.key]).await;
        return Err(Fail::new(403, "author_only", "只有插件作者可以上传截图"));
    }
    if panel::shot_count(&mut tx, component_id).await? >= MAX_SHOTS {
        app.files.delete(&[saved.key]).await;
        return Err(Fail::new(409, "too_many_shots", format!("最多上传 {MAX_SHOTS} 张截图")));
    }
    let id = panel::add_shot(&mut tx, component_id, &saved.key, mime, saved.size).await?;
    tx.commit().await?;
    Ok(json!({"id": id, "mime": mime, "size": saved.size, "url": format!("/api/market/shots/{id}")}))
}

pub async fn remove_shot(app: &App, user: &User, component_id: &str, shot_id: &str) -> Res<()> {
    let mut tx = Tx::begin(&app.db).await?;
    let meta = panel::component_meta(&mut tx, component_id).await?;
    if meta.author_id.as_deref() != Some(&user.id) && !is_admin(user) {
        return Err(Fail::new(403, "author_only", "只有作者或管理员可以删除截图"));
    }
    let blob = panel::remove_shot(&mut tx, component_id, shot_id).await?.ok_or_else(not_found)?;
    tx.commit().await?;
    app.files.delete(&[blob]).await;
    Ok(())
}

pub async fn read_shot(app: &App, user: &User, shot_id: &str) -> Res<(String, String)> {
    let (component_id, blob, mime) = panel::shot(app, shot_id).await?.ok_or_else(not_found)?;
    // Verify the viewer is allowed to see this listing/component.
    let mut conn = app.db.acquire().await?;
    let meta = panel::component_meta(&mut conn, &component_id).await?;
    let public = meta.listed_state.as_deref() == Some("listed") && meta.disabled_at.is_none();
    if !public && meta.author_id.as_deref() != Some(&user.id) && !is_admin(user) {
        let chats = chat::of_user(app, &user.id).await?;
        if !panel::used_by_user(&mut conn, &user.id, &component_id, &chats).await? {
            return Err(not_found());
        }
    }
    Ok((blob, mime))
}

// ---- admin disable / enable (X12)

pub async fn disable(app: &App, user: &User, component_id: &str, reason: &str) -> Res<()> {
    require_admin(user)?;
    let reason = rules::check_reason_text(reason, 300, true)?;
    let mut tx = Tx::begin(&app.db).await?;
    let meta = panel::component_meta(&mut tx, component_id).await?;
    if meta.author_id.is_none() {
        return Err(Fail::new(400, "builtin_component", "内置插件不能停用"));
    }
    panel::set_disabled(&mut tx, component_id, Some(&user.id), Some(&reason)).await?;
    notify_chats(&mut tx, component_id).await?;
    tx.commit().await
}

pub async fn enable(app: &App, user: &User, component_id: &str) -> Res<()> {
    require_admin(user)?;
    let mut tx = Tx::begin(&app.db).await?;
    let _ = panel::component_meta(&mut tx, component_id).await?;
    panel::set_disabled(&mut tx, component_id, None, None).await?;
    notify_chats(&mut tx, component_id).await?;
    tx.commit().await
}

// ---- reports (V7, X12)

pub async fn report(app: &App, user: &User, component_id: &str, reason: &str, detail: &str) -> Res<Value> {
    identity::limit(app, &format!("market-report:{}", user.id), 20, DAY).await?;
    let reason = rules::check_report_reason(reason)?;
    let detail = rules::check_reason_text(detail, 500, false)?;
    {
        let mut conn = app.db.acquire().await?;
        let meta = panel::component_meta(&mut conn, component_id).await?;
        if meta.author_id.is_none() {
            return Err(Fail::new(400, "builtin_component", "内置插件无需举报"));
        }
        let public = meta.listed_state.as_deref() == Some("listed");
        if !public && meta.author_id.as_deref() != Some(&user.id) && !is_admin(user) {
            let chats = chat::of_user(app, &user.id).await?;
            if !panel::used_by_user(&mut conn, &user.id, component_id, &chats).await? {
                return Err(not_found());
            }
        }
    }
    if panel::has_open_report(app, component_id, &user.id).await? {
        return Err(Fail::new(409, "already_reported", "你已举报该插件，正在等待处理"));
    }
    let id = panel::add_report(app, component_id, &user.id, reason, &detail).await?;
    Ok(json!({"id": id}))
}

pub async fn list_reports(app: &App, user: &User, state: Option<&str>, limit: i64, offset: i64) -> Res<Value> {
    require_admin(user)?;
    let state = match state.map(str::trim).filter(|s| !s.is_empty()) {
        Some(s @ ("open" | "dismissed" | "actioned")) => Some(s),
        Some(_) => return Err(Fail::new(422, "invalid", "状态参数不对")),
        None => None,
    };
    let (mut items, total) = panel::reports(app, state, limit.clamp(1, 100), offset.max(0)).await?;
    attach_author_names(app, &mut items, "author_id", "author_name", true).await?;
    attach_author_names(app, &mut items, "reporter_id", "reporter_name", false).await?;
    Ok(
        json!({"items": items, "total": total, "reasons": rules::REPORT_REASONS.iter().map(|(id, name)| json!({"id": id, "name": name})).collect::<Vec<_>>()}),
    )
}

pub async fn handle_report(app: &App, user: &User, report_id: &str, action: &str, note: &str) -> Res<()> {
    require_admin(user)?;
    let note = rules::check_reason_text(note, 300, false)?;
    let mut tx = Tx::begin(&app.db).await?;
    let row = panel::report(&mut tx, report_id).await?;
    if row.state != "open" {
        return Err(Fail::new(409, "already_handled", "该举报已处理"));
    }
    let next_state = match action {
        "dismiss" => "dismissed",
        "unlist" => {
            if panel::unlist(&mut tx, &row.component_id).await? {
                notify_chats(&mut tx, &row.component_id).await?;
            }
            "actioned"
        }
        "disable" => {
            let reason = if note.is_empty() {
                rules::REPORT_REASONS.iter().find(|(id, _)| *id == row.reason).map_or("违反社区规则", |(_, name)| *name).to_owned()
            } else {
                note.clone()
            };
            panel::set_disabled(&mut tx, &row.component_id, Some(&user.id), Some(&reason)).await?;
            notify_chats(&mut tx, &row.component_id).await?;
            "actioned"
        }
        _ => return Err(Fail::new(422, "invalid", "不支持的处理方式")),
    };
    panel::handle_report(&mut tx, report_id, next_state, &user.id, &note).await?;
    tx.commit().await
}

// ---- export / import (X11)

pub async fn export(app: &App, user: Option<&User>, component_id: &str, version: Option<i64>, public_only: bool) -> Res<(String, Value)> {
    let mut conn = app.db.acquire().await?;
    let meta = panel::component_meta(&mut conn, component_id).await?;
    if meta.disabled_at.is_some() {
        return Err(panel::disabled_error(meta.disabled_reason.as_deref()));
    }
    let listed = meta.listed_state.as_deref() == Some("listed");
    if public_only && !listed {
        return Err(not_found());
    }
    if let Some(user) = user
        && !listed
        && meta.author_id.as_deref() != Some(&user.id)
        && !is_admin(user)
    {
        let chats = chat::of_user(app, &user.id).await?;
        if !panel::used_by_user(&mut conn, &user.id, component_id, &chats).await? {
            return Err(not_found());
        }
    }
    let chosen_ver = if public_only { meta.listed_version } else { version };
    let (ver, hash) = panel::version_hash(&mut conn, component_id, chosen_ver).await?;
    let (manifest, html) = panel::code(app, &hash).await?;
    let author_name = match (&meta.origin_author, &meta.author_id) {
        (Some(ext), _) if !ext.is_empty() => Some(ext.clone()),
        (_, Some(aid)) => identity::people(&mut conn, std::slice::from_ref(aid)).await?.into_iter().next().map(|p| p.name),
        _ => None,
    };
    let origin = Origin {
        id: Some(meta.id),
        author_id: meta.author_id,
        author_name,
        source: meta.origin_source,
        license: (!manifest.license.is_empty()).then(|| manifest.license.clone()),
        version: Some(ver),
    };
    let filename = format!("{}.fan.json", manifest.name.replace(['/', '\\', '"', '\r', '\n'], "_"));
    Ok((filename, json!({"fan": 1, "origin": origin, "manifest": manifest, "html": html})))
}

pub async fn import_exported(app: &App, user: &User, file: ExportedFile, fallback_source: Option<&str>) -> Res<String> {
    if file.fan != 1 {
        return Err(Fail::new(422, "bad_component", "这个文件来自更新的版本"));
    }
    let mut manifest = file.manifest;
    let origin_author = file.origin.as_ref().and_then(|o| o.author_name.as_deref());
    let origin_source = file.origin.as_ref().and_then(|o| o.source.as_deref()).or(fallback_source);
    if manifest.license.trim().is_empty()
        && let Some(lic) = file.origin.as_ref().and_then(|o| o.license.as_deref())
    {
        manifest.license = lic.chars().take(100).collect();
    }
    let mut tx = Tx::begin(&app.db).await?;
    let id = panel::import_with_origin(&mut tx, &user.id, manifest, &file.html, origin_author, origin_source).await?;
    tx.commit().await?;
    Ok(id)
}

/// The server asks another site for somebody, so nobody may let it ask without end.
async fn fetch(app: &App, user: &User, url: &str, most: usize) -> Res<(reqwest::Url, Vec<u8>)> {
    identity::limit(app, &format!("market-fetch:{}", user.id), 60, 10 * MINUTE).await?;
    rules::safe_fetch(&app.config, url, most).await
}

pub async fn import_from_url(app: &App, user: &User, url: &str) -> Res<String> {
    let (resolved, bytes) = fetch(app, user, url, MAX_FETCH_BUNDLE_BYTES).await?;
    let file: ExportedFile = serde_json::from_slice(&bytes).map_err(|_| Fail::new(422, "bad_component", "这个网址的内容不是插件文件"))?;
    import_exported(app, user, file, Some(resolved.as_str())).await
}

pub async fn import_from_github(app: &App, user: &User, repo_url: &str, git_ref: Option<&str>, subpath: Option<&str>) -> Res<Value> {
    let (owner, repo) = rules::parse_github_url(repo_url)?;
    let sub = rules::normalize_subpath(subpath)?;
    let download_url = rules::github_tarball_url(&app.config, &owner, &repo, git_ref)?;
    let (_, gz) = fetch(app, user, &download_url, MAX_FETCH_TAR_BYTES).await?;
    let (mut manifest, html, repo_license) = rules::unpack_component_tarball(&gz, &sub)?;
    if manifest.license.trim().is_empty()
        && let Some(lic) = repo_license
    {
        manifest.license = lic;
    }
    let source = format!("https://github.com/{owner}/{repo}");
    let mut tx = Tx::begin(&app.db).await?;
    let id = panel::import_with_origin(&mut tx, &user.id, manifest, &html, Some(&owner), Some(&source)).await?;
    tx.commit().await?;
    Ok(json!({"id": id, "origin_author": owner, "origin_source": source}))
}

// ---- market indexes (X11)

pub async fn local_index(app: &App, base_url: &str) -> Res<Value> {
    let mut rows = panel::public_index(app).await?;
    attach_author_names(app, &mut rows, "author_id", "author", true).await?;
    let base = base_url.trim_end_matches('/');
    let mut items = Vec::with_capacity(rows.len());
    for mut row in rows {
        let id = row["id"].as_str().unwrap_or_default().to_owned();
        if let Some(obj) = row.as_object_mut() {
            obj.remove("author_id");
            obj.remove("origin_author");
            obj.insert("url".into(), json!(format!("{base}/api/market/public/{id}")));
        }
        items.push(row);
    }
    Ok(json!({"fan": 1, "name": "繁星插件市场", "updated_at": crate::platform::now(), "items": items}))
}

pub async fn add_index(app: &App, user: &User, raw_url: &str, custom_name: Option<&str>) -> Res<Value> {
    require_admin(user)?;
    let (resolved, bytes) = fetch(app, user, raw_url, MAX_FETCH_INDEX_BYTES).await?;
    let index: MarketIndex = serde_json::from_slice(&bytes).map_err(|_| Fail::new(422, "bad_index", "市场索引 JSON 格式不对"))?;
    if index.fan != 1 {
        return Err(Fail::new(422, "bad_index", "不支持这个版本的市场索引"));
    }
    let name = custom_name
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| if index.name.trim().is_empty() { resolved.host_str().unwrap_or("外部市场") } else { index.name.trim() });
    let name: String = name.chars().take(60).collect();
    let id = panel::add_index(app, resolved.as_str(), &name, &user.id)
        .await?
        .ok_or_else(|| Fail::new(409, "duplicate_index", "这个市场索引已经添加过了"))?;
    Ok(json!({"id": id, "url": resolved.as_str(), "name": name, "count": index.items.len()}))
}

pub async fn list_indexes(app: &App, _user: &User) -> Res<Value> {
    Ok(json!({"items": panel::list_indexes(app).await?}))
}

pub async fn remove_index(app: &App, user: &User, id: &str) -> Res<()> {
    require_admin(user)?;
    if !panel::remove_index(app, id).await? {
        return Err(not_found());
    }
    Ok(())
}

pub async fn read_index(app: &App, user: &User, id: &str, category: Option<&str>, q: Option<&str>) -> Res<Value> {
    let (url, name) = panel::get_index(app, id).await?;
    let (_, bytes) = fetch(app, user, &url, MAX_FETCH_INDEX_BYTES).await?;
    let index: MarketIndex = serde_json::from_slice(&bytes).map_err(|_| Fail::new(422, "bad_index", "外部市场索引格式不对"))?;
    if index.fan != 1 {
        return Err(Fail::new(422, "bad_index", "不支持这个版本的市场索引"));
    }
    let cat = category.map(str::trim).filter(|s| !s.is_empty());
    let needle = q.map(|s| s.trim().to_lowercase()).filter(|s| !s.is_empty());
    let items: Vec<_> = index
        .items
        .into_iter()
        .filter(|item| cat.is_none_or(|c| item.category == c))
        .filter(|item| needle.as_ref().is_none_or(|n| format!("{} {} {}", item.name, item.about, item.summary).to_lowercase().contains(n)))
        .collect();
    Ok(
        json!({"id": id, "url": url, "name": if name.is_empty() { index.name } else { name }, "updated_at": index.updated_at, "items": items}),
    )
}
