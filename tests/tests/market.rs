//! Component market (X9 X10 X11 X12, V7 reports): dual-gateway integration tests.
use std::{io::Write, sync::Arc};

use fan_tests::{Value, World, json, sqlx};
use flate2::{Compression, write::GzEncoder};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
};

fn manifest(name: &str, format: i64, perms: &[&str], hosts: &[&str], license: &str, about: &str) -> Value {
    json!({
        "name": name, "icon": "wallet", "color": 152, "format": format, "about": about, "license": license,
        "permissions": perms, "hosts": hosts,
        "collections": {"rows": {"title": "title", "fields": {"title": {"type": "text", "required": true}}}},
        "summary": [{"collection": "rows", "text": "{n} 笔"}]
    })
}

fn make_tar_gz(entries: &[(&str, u8, &[u8])]) -> Vec<u8> {
    let mut tar = Vec::new();
    for &(name, typeflag, data) in entries {
        let mut h = [0u8; 512];
        let nb = name.as_bytes();
        h[..nb.len()].copy_from_slice(nb);
        let sz = format!("{:011o}\0", data.len());
        h[124..136].copy_from_slice(sz.as_bytes());
        h[156] = typeflag;
        h[257..263].copy_from_slice(b"ustar\0");
        tar.extend_from_slice(&h);
        tar.extend_from_slice(data);
        let pad = (512 - (data.len() % 512)) % 512;
        tar.extend(std::iter::repeat_n(0u8, pad));
    }
    tar.extend([0u8; 1024]);
    let mut enc = GzEncoder::new(Vec::new(), Compression::default());
    enc.write_all(&tar).unwrap();
    enc.finish().unwrap()
}

const VALID_PNG: &[u8] = b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR\x00\x00\x00\x01\x00\x00\x00\x01\x08\x02\x00\x00\x00\x90wS\xde";

async fn spawn_mock_http(routes: Vec<(String, String, Vec<u8>, Option<String>)>) -> (u16, tokio::task::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let routes = Arc::new(routes);
    let task = tokio::spawn(async move {
        loop {
            let Ok((mut sock, _)) = listener.accept().await else { break };
            let routes = routes.clone();
            tokio::spawn(async move {
                let mut buf = [0u8; 4096];
                let Ok(n) = sock.read(&mut buf).await else { return };
                let req = String::from_utf8_lossy(&buf[..n]);
                let path = req.lines().next().and_then(|l| l.split_whitespace().nth(1)).unwrap_or("/");
                if let Some((_, mime, body, location)) = routes.iter().find(|(p, _, _, _)| p == path) {
                    let head = if let Some(loc) = location {
                        format!("HTTP/1.1 302 Found\r\nLocation: {loc}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                    } else {
                        format!("HTTP/1.1 200 OK\r\nContent-Type: {mime}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len())
                    };
                    let _ = sock.write_all(head.as_bytes()).await;
                    if location.is_none() {
                        let _ = sock.write_all(body).await;
                    }
                } else {
                    let _ = sock.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").await;
                }
            });
        }
    });
    (port, task)
}

#[tokio::test]
async fn publish_browse_shots_keep_and_updates() {
    let world = World::start().await;
    let boss = world.boss().await;
    let alice = world.newcomer(&boss, "alice", 0).await;
    let bob = world.newcomer(&alice, "bob", 1).await;
    let chat = alice.chat_with(&bob.id()).await;
    bob.chat_with(&alice.id()).await;

    // Alice creates and publishes v1
    let id = alice
        .post("/components", json!({"fan": 1, "html": "<div>v1</div>", "manifest": manifest("记账本", 1, &[], &[], "MIT", "日常记账工具")}))
        .await["id"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(bob.refused("POST", "/market/listings", json!({"component_id": id, "category": "life"}), 403).await, "author_only");
    let pub_body = json!({"component_id": id, "category": "life", "summary": "记录开销"});
    alice.post("/market/listings", pub_body.clone()).await;
    alice.post("/market/listings", pub_body).await; // idempotent

    // Bob browses on gateway 1: category, search, LIKE escaping, pagination
    let list = bob.get("/market?category=life&q=记账").await;
    assert_eq!(list["total"], 1);
    assert_eq!(list["items"][0]["component_id"], id);
    assert_eq!(list["items"][0]["author_name"], "alice");
    assert_eq!(list["items"][0]["license"], "MIT");
    assert_eq!(bob.get("/market?q=%").await["total"], 0);
    assert_eq!(bob.get("/market?category=life&q=记账&limit=1&offset=1").await["items"].as_array().unwrap().len(), 0);

    // Screenshot: non-author refused, fake image refused, valid PNG accepted, delete works
    let shot_url = format!("{}/api/market/listings/{id}/shots", world.url(0));
    assert_eq!(bob.http.post(&shot_url).header("content-type", "image/png").body(VALID_PNG).send().await.unwrap().status(), 403);
    assert_eq!(
        alice.http.post(&shot_url).header("content-type", "image/png").body(b"<html>fake</html>".to_vec()).send().await.unwrap().status(),
        400
    );
    let shot_id =
        alice.http.post(&shot_url).header("content-type", "image/png").body(VALID_PNG).send().await.unwrap().json::<Value>().await.unwrap()
            ["id"]
            .as_str()
            .unwrap()
            .to_owned();
    assert_eq!(bob.http.get(format!("{}/api/market/shots/{shot_id}", world.url(1))).send().await.unwrap().status(), 200);
    alice.delete(&format!("/market/listings/{id}/shots/{shot_id}")).await;
    assert_eq!(bob.http.get(format!("{}/api/market/shots/{shot_id}", world.url(1))).send().await.unwrap().status(), 404);

    // Bob keeps from market via the EXISTING /components/{id}/keep route and places into chat
    bob.call("PUT", &format!("/components/{id}/keep"), json!({"version": 1})).await;
    let place =
        bob.post(&format!("/chats/{chat}/components"), json!({"component_id": id, "version": 1})).await["id"].as_str().unwrap().to_owned();
    assert_eq!(alice.get("/market?q=记账").await["items"][0]["user_count"], 2);

    // Add v2 with MORE permissions: gateway MUST reject update without confirm_permissions: true
    let v2_m = manifest("记账本", 1, &["members"], &["api.example.com"], "MIT", "日常记账工具");
    let v2_hash = "v2_perm_grow_hash";
    sqlx::query("INSERT INTO bundles (hash, manifest, html, created_at) VALUES ($1, $2, '<div>v2</div>', 0)")
        .bind(v2_hash)
        .bind(sqlx::types::Json(&v2_m))
        .execute(&world.db)
        .await
        .unwrap();
    sqlx::query("INSERT INTO component_versions (component_id, version, hash, created_at) VALUES ($1, 2, $2, 0)")
        .bind(&id)
        .bind(v2_hash)
        .execute(&world.db)
        .await
        .unwrap();
    alice.post("/market/listings", json!({"component_id": id, "version": 2, "category": "life"})).await;

    let lib = bob.get("/components").await["items"].as_array().unwrap().clone();
    let entry = lib.iter().find(|x| x["id"] == id).unwrap();
    assert_eq!(entry["has_update"], true);
    assert_eq!(entry["permissions_changed"], true);

    assert_eq!(bob.refused("PUT", &format!("/components/{id}/keep"), json!({"version": 2}), 409).await, "permissions_changed");
    assert_eq!(bob.refused("PATCH", &format!("/placements/{place}"), json!({"version": 2}), 409).await, "permissions_changed");

    bob.patch(&format!("/placements/{place}"), json!({"version": 2, "confirm_permissions": true})).await;
    bob.call("PUT", &format!("/components/{id}/keep"), json!({"version": 2, "confirm_permissions": true})).await;
    let lib_after = bob.get("/components").await["items"].as_array().unwrap().clone();
    assert_eq!(lib_after.iter().find(|x| x["id"] == id).unwrap()["has_update"], false);
}

#[tokio::test]
async fn unlist_disable_restore_and_reports() {
    let world = World::start().await;
    let boss = world.boss().await;
    let alice = world.newcomer(&boss, "alice", 0).await;
    let bob = world.newcomer(&alice, "bob", 1).await;
    let chat = alice.chat_with(&bob.id()).await;
    bob.chat_with(&alice.id()).await;

    let id = alice
        .post("/components", json!({"fan": 1, "html": "<div>ok</div>", "manifest": manifest("小工具", 1, &[], &[], "MIT", "好用")}))
        .await["id"]
        .as_str()
        .unwrap()
        .to_owned();
    alice.post("/market/listings", json!({"component_id": id, "category": "productivity"})).await;
    bob.call("PUT", &format!("/components/{id}/keep"), json!({"version": 1})).await;
    let place =
        bob.post(&format!("/chats/{chat}/components"), json!({"component_id": id, "version": 1})).await["id"].as_str().unwrap().to_owned();
    bob.post(
        &format!("/placements/{place}/items"),
        json!({"edits": [{"collection": "rows", "id": "i1", "fields": {"title": "保留的数据"}}]}),
    )
    .await;

    // Author unlists: gone from market browse, STILL usable in chat
    assert_eq!(bob.refused("DELETE", &format!("/market/listings/{id}"), json!({}), 403).await, "author_only");
    alice.delete(&format!("/market/listings/{id}")).await;
    alice.delete(&format!("/market/listings/{id}")).await; // idempotent
    assert!(bob.get("/market").await["items"].as_array().unwrap().iter().all(|i| i["component_id"] != id.as_str()));
    assert_eq!(bob.get(&format!("/placements/{place}/items")).await["items"][0]["body"]["title"], "保留的数据");
    let row = bob.until_chat(&chat, "unlisted", |c| c.placements.get(&place).filter(|p| p["listed_state"] == "unlisted").cloned()).await;
    assert_eq!(row["listed_state"], "unlisted");

    // Report permissions & dedup
    let report_id = bob.post("/market/reports", json!({"component_id": id, "reason": "malicious", "detail": "可疑"})).await["id"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(bob.refused("POST", "/market/reports", json!({"component_id": id, "reason": "spam"}), 409).await, "already_reported");
    bob.refused("GET", "/market/reports", json!({}), 404).await;
    bob.refused("POST", &format!("/market/reports/{report_id}/handle"), json!({"action": "disable"}), 404).await;
    alice.refused("POST", &format!("/market/components/{id}/disable"), json!({"reason": "越权"}), 404).await;

    // Admin handles report by disabling: stops EVERYWHERE, preserves contents
    boss.post(&format!("/market/reports/{report_id}/handle"), json!({"action": "disable", "note": "包含恶意脚本"})).await;
    assert_eq!(
        boss.refused("POST", &format!("/market/reports/{report_id}/handle"), json!({"action": "dismiss"}), 409).await,
        "already_handled"
    );

    let disabled_row = bob.until_chat(&chat, "disabled", |c| c.placements.get(&place).filter(|p| p["disabled"] == true).cloned()).await;
    assert_eq!(disabled_row["disabled_reason"], "包含恶意脚本");
    let hash = disabled_row["hash"].as_str().unwrap().to_owned();
    assert_eq!(reqwest::get(format!("{}/component/{hash}?c={id}", world.url(1))).await.unwrap().status(), 403);
    assert_eq!(bob.refused("GET", &format!("/placements/{place}/items"), json!({}), 403).await, "component_disabled");
    assert_eq!(
        bob.refused(
            "POST",
            &format!("/placements/{place}/items"),
            json!({"edits": [{"collection": "rows", "id": "i2", "fields": {"title": "x"}}]}),
            403
        )
        .await,
        "component_disabled"
    );
    assert_eq!(bob.refused("GET", &format!("/components/{id}/export"), json!({}), 403).await, "component_disabled");
    assert_eq!(
        alice.refused("POST", "/market/listings", json!({"component_id": id, "category": "other"}), 403).await,
        "component_disabled"
    );

    // Admin restores: works again, data intact
    boss.delete(&format!("/market/components/{id}/disable")).await;
    bob.until_chat(&chat, "restored", |c| c.placements.get(&place).filter(|p| p["disabled"] == false).cloned()).await;
    assert_eq!(bob.get(&format!("/placements/{place}/items")).await["items"][0]["body"]["title"], "保留的数据");
}

#[tokio::test]
async fn ssrf_protection_blocks_private_and_http_by_default() {
    let world = World::start().await;
    let boss = world.boss().await;
    for bad in [
        "http://example.com/index.json",
        "https://127.0.0.1/index.json",
        "https://10.0.0.1/index.json",
        "https://169.254.169.254/latest/meta-data/",
        "https://[::1]/index.json",
        "https://user:pass@example.com/index.json",
    ] {
        assert_eq!(boss.refused("POST", "/market/indexes", json!({"url": bad}), 400).await, "bad_url", "{bad}");
        assert_eq!(boss.refused("POST", "/market/import/url", json!({"url": bad}), 400).await, "bad_url", "{bad}");
    }
}

#[tokio::test]
async fn export_import_index_and_github_mock() {
    let ok_manifest = manifest("仓库组件", 1, &[], &[], "Apache-2.0", "来自仓库");
    let ok_tar = make_tar_gz(&[
        ("demo-main/manifest.json", b'0', ok_manifest.to_string().as_bytes()),
        ("demo-main/index.html", b'0', b"<div>from git</div>"),
        ("demo-main/LICENSE", b'0', b"Apache-2.0"),
    ]);
    let bad_tar = make_tar_gz(&[("demo-main/../evil", b'0', b"bad")]);
    let index_json = json!({
        "fan": 1, "name": "模拟外部市场", "updated_at": 1,
        "items": [{
            "id": "ext_1", "version": 1, "name": "外部组件", "icon": "wallet", "color": 90,
            "category": "dev", "about": "外部说明", "author": "ext_author", "license": "BSD-3-Clause",
            "permissions": [], "hosts": [], "users": 5, "url": "https://placeholder"
        }]
    })
    .to_string()
    .into_bytes();
    let bundle_json = json!({
        "fan": 1,
        "origin": {"author_name": "ext_author", "license": "BSD-3-Clause", "source": "https://other.fan"},
        "manifest": manifest("外部组件", 1, &[], &[], "BSD-3-Clause", "外部说明"),
        "html": "<div>from index</div>"
    })
    .to_string()
    .into_bytes();

    let (mock_port, server) = spawn_mock_http(vec![
        ("/index.json".into(), "application/json".into(), index_json, None),
        ("/bundle.json".into(), "application/json".into(), bundle_json, None),
        ("/owner/good/tar.gz/main".into(), "application/gzip".into(), ok_tar, None),
        ("/owner/bad/tar.gz/main".into(), "application/gzip".into(), bad_tar, None),
        ("/redir".into(), "text/plain".into(), vec![], Some("https://10.0.0.1/secret".into())),
    ])
    .await;
    let mock_url = format!("http://127.0.0.1:{mock_port}");

    let world = World::start_with(&[("FAN_TEST_ALLOW_PRIVATE_FETCH", "1"), ("FAN_TEST_MARKET_GITHUB_BASE", &mock_url)]).await;
    let boss = world.boss().await;
    let alice = world.newcomer(&boss, "alice", 0).await;

    // Local public index without login
    let local_id = alice
        .post("/components", json!({"fan": 1, "html": "<div>mine</div>", "manifest": manifest("本地", 1, &[], &[], "MIT", "本地说明")}))
        .await["id"]
        .as_str()
        .unwrap()
        .to_owned();
    alice.post("/market/listings", json!({"component_id": local_id, "category": "dev"})).await;
    let public_idx: Value = reqwest::get(format!("{}/api/market/index", world.url(1))).await.unwrap().json().await.unwrap();
    assert_eq!(public_idx["fan"], 1);
    assert_eq!(public_idx["items"][0]["id"], local_id);
    assert_eq!(public_idx["items"][0]["license"], "MIT");

    // Export & re-import preserves author and license
    let exported: Value =
        alice.http.get(format!("{}/api/components/{local_id}/export", world.url(1))).send().await.unwrap().json().await.unwrap();
    assert_eq!(exported["origin"]["author_name"], "alice");
    assert_eq!(exported["origin"]["license"], "MIT");
    let reimported = alice.post("/components", exported).await["id"].as_str().unwrap().to_owned();
    let re_about = alice.get(&format!("/components/{reimported}")).await;
    assert_eq!(re_about["origin_author"], "alice");
    assert_eq!(re_about["versions"][0]["manifest"]["license"], "MIT");

    // External index: admin only; redirect to private IP still blocked!
    alice.refused("POST", "/market/indexes", json!({"url": format!("{mock_url}/index.json")}), 404).await;
    assert_eq!(boss.refused("POST", "/market/indexes", json!({"url": format!("{mock_url}/redir")}), 400).await, "bad_url");
    let idx_id = boss.post("/market/indexes", json!({"url": format!("{mock_url}/index.json")})).await["id"].as_str().unwrap().to_owned();
    assert_eq!(boss.refused("POST", "/market/indexes", json!({"url": format!("{mock_url}/index.json")}), 409).await, "duplicate_index");
    let fetched = alice.get(&format!("/market/indexes/{idx_id}?category=dev")).await;
    assert_eq!(fetched["items"][0]["name"], "外部组件");

    // Import from URL
    let url_id =
        alice.post("/market/import/url", json!({"url": format!("{mock_url}/bundle.json")})).await["id"].as_str().unwrap().to_owned();
    let url_about = alice.get(&format!("/components/{url_id}")).await;
    assert_eq!(url_about["origin_author"], "ext_author");
    assert_eq!(url_about["versions"][0]["manifest"]["license"], "BSD-3-Clause");

    // Import from mocked GitHub tarball (valid & traversal rejected)
    let gh = alice.post("/market/import/github", json!({"url": "https://github.com/owner/good", "ref": "main"})).await;
    assert_eq!(gh["origin_author"], "owner");
    let gh_about = alice.get(&format!("/components/{}", gh["id"].as_str().unwrap())).await;
    assert_eq!(gh_about["versions"][0]["manifest"]["license"], "Apache-2.0");
    assert_eq!(
        alice.refused("POST", "/market/import/github", json!({"url": "https://github.com/owner/bad", "ref": "main"}), 422).await,
        "bad_archive"
    );

    server.abort();
}

/// fan's own examples are ordinary components from the market; what shows the server is only for administrators.
#[tokio::test]
async fn examples_and_the_server() {
    let world = World::start().await;
    let boss = world.boss().await;
    let bob = world.newcomer(&boss, "bob", 1).await;
    let chat = bob.chat_with(&boss.id()).await;
    let list = bob.get("/market").await;
    let mut names: Vec<&str> = list["items"].as_array().unwrap().iter().map(|i| i["name"].as_str().unwrap()).collect();
    names.sort_unstable();
    assert_eq!(names, ["收藏", "笔记", "计划"]);
    assert!(list["items"].as_array().unwrap().iter().all(|i| i["author_name"] == "繁星"));
    for (id, kind, fields, line) in [
        ("c_plan", "plans", json!({"what": "去杭州", "day": "2026-05-01"}), "1 项安排"),
        ("c_saved", "things", json!({"title": "番茄牛腩"}), "1 项收藏"),
        ("c_notes", "notes", json!({"title": "周会"}), "1 篇"),
    ] {
        bob.put(&format!("/components/{id}/keep"), json!({})).await;
        let place = bob.post(&format!("/chats/{chat}/components"), json!({"component_id": id})).await["id"].as_str().unwrap().to_owned();
        boss.until_chat(&chat, "the component", |c| c.placements.contains_key(&place).then_some(())).await;
        boss.post(&format!("/placements/{place}/items"), json!({"edits": [{"collection": kind, "id": "one", "fields": fields}]})).await;
        bob.until_chat(&chat, line, |c| c.placements.get(&place).is_some_and(|p| p["sub"] == line).then_some(())).await;
    }
    // Shown to others like any other; taken down by an administrator it stays down when a gateway starts again.
    bob.post("/components/c_plan/share", json!({"chats": [chat], "client_id": "s"})).await;
    boss.delete("/market/listings/c_plan").await;
    world.kill(1);
    world.run(1).await;
    assert_eq!(bob.get("/market").await["total"], 2);

    let has = |own: &Value| own["own"].as_array().unwrap().iter().any(|c| c["id"] == "c_server");
    assert!(has(&boss.get("/components").await) && !has(&bob.get("/components").await));
    let body = json!({"component_id": "c_server"});
    assert_eq!(bob.refused("POST", &format!("/chats/{chat}/components"), body.clone(), 404).await, "not_found");
    boss.post(&format!("/chats/{chat}/components"), body).await;
    assert_eq!(bob.refused("GET", "/server", Value::Null, 404).await, "not_found");
    let load = boss.get("/server").await["gateways"][0]["load"].clone();
    assert!(load["memory"][1].as_u64() > load["memory"][0].as_u64() && load["disk"][1].as_u64() > Some(0), "{load}");
}
