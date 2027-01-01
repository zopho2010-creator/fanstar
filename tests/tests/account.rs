//! Account lifecycle across two gateways: version & client checks, token renewal & devices, data export, closing an account, and push layering.
use std::{
    collections::BTreeMap,
    io::{Cursor, Read},
    time::Duration,
};

use fan_protocol::{Body, Diff, RunState, StepStatus};
use fan_tests::{Computer, Value, World, json};
use reqwest::StatusCode;
use zip::ZipArchive;

fn zip_entries(bytes: &[u8]) -> BTreeMap<String, Vec<u8>> {
    let mut archive = ZipArchive::new(Cursor::new(bytes)).expect("valid zip");
    let mut out = BTreeMap::new();
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).expect("entry");
        let mut buf = Vec::new();
        entry.read_to_end(&mut buf).expect("read");
        out.insert(entry.name().expect("name").into_owned(), buf);
    }
    out
}

async fn app_login(world: &World, i: usize, username: &str, password: &str, client: &str, device: Option<&str>) -> Value {
    let mut body = json!({"username": username, "password": password});
    if let Some(device) = device {
        body["device"] = json!(device);
    }
    let res =
        world.anyone().post(format!("{}/api/login", world.url(i))).header("x-fan-client", client).json(&body).send().await.expect("login");
    assert_eq!(res.status(), StatusCode::OK);
    assert!(res.headers().get("set-cookie").is_none(), "apps must not get cookies");
    res.json().await.expect("json")
}

#[tokio::test]
async fn version_cors_and_outdated_clients() {
    let world = World::start().await;
    // Public version endpoint works even for outdated clients.
    let res = world.anyone().get(format!("{}/api/version", world.url(0))).header("x-fan-client", "ios/0.9").send().await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body: Value = res.json().await.unwrap();
    assert_eq!(body["oldest"]["web"], 1);
    assert_eq!(body["oldest"]["ios"], 1);
    assert_eq!(body["oldest"]["android"], 1);

    // Other endpoints reject outdated clients with 426.
    let old = world.anyone().get(format!("{}/api/me/logins", world.url(1))).header("x-fan-client", "android/0.1").send().await.unwrap();
    assert_eq!(old.status(), StatusCode::UPGRADE_REQUIRED);
    assert_eq!(old.json::<Value>().await.unwrap()["code"], "client_outdated");

    // CORS preflight from app origin is allowed.
    let preflight = world
        .anyone()
        .request(reqwest::Method::OPTIONS, format!("{}/api/login", world.url(0)))
        .header("origin", "capacitor://localhost")
        .header("access-control-request-method", "POST")
        .header("access-control-request-headers", "authorization,content-type,x-fan-client")
        .send()
        .await
        .unwrap();
    assert_eq!(preflight.status(), StatusCode::OK);
    assert_eq!(preflight.headers().get("access-control-allow-origin").and_then(|v| v.to_str().ok()), Some("capacitor://localhost"));

    // Apps ignore cookies and require Bearer token.
    let cookie_only = world
        .anyone()
        .get(format!("{}/api/me/logins", world.url(0)))
        .header("x-fan-client", "ios/1")
        .header("cookie", "__Host-fan=whatever")
        .send()
        .await
        .unwrap();
    assert_eq!(cookie_only.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn login_renewal_is_idempotent_and_devices_are_managed() {
    let world = World::start().await;
    let first = app_login(&world, 0, "boss", &world.password, "ios/1", Some("我的手机")).await;
    let token_a = first["token"].as_str().unwrap().to_owned();
    let exp_a = first["expires_at"].as_i64().unwrap();
    assert!(exp_a > 0);

    let second = app_login(&world, 1, "boss", &world.password, "android/1", Some("平板")).await;
    let token_b = second["token"].as_str().unwrap().to_owned();

    // Empty or invalid token cannot renew.
    let bad = world.anyone().post(format!("{}/api/login/renew", world.url(0))).header("x-fan-client", "ios/1").send().await.unwrap();
    assert_eq!(bad.status(), StatusCode::UNAUTHORIZED);

    // Renew on gateway 0, then retry with the same old token on gateway 1: must return the exact same new token.
    let renew_1: Value = world
        .anyone()
        .post(format!("{}/api/login/renew", world.url(0)))
        .header("x-fan-client", "ios/1")
        .bearer_auth(&token_a)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let token_a2 = renew_1["token"].as_str().unwrap().to_owned();
    assert_ne!(token_a2, token_a);

    let renew_2: Value = world
        .anyone()
        .post(format!("{}/api/login/renew", world.url(1)))
        .header("x-fan-client", "ios/1")
        .bearer_auth(&token_a)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(renew_2["token"].as_str().unwrap(), token_a2);
    assert_eq!(renew_2["expires_at"], renew_1["expires_at"]);

    // List, rename own login, refuse renaming somebody else's login.
    let list: Value = world
        .anyone()
        .get(format!("{}/api/me/logins", world.url(1)))
        .header("x-fan-client", "ios/1")
        .bearer_auth(&token_a2)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let items = list["items"].as_array().unwrap();
    assert_eq!(items.len(), 2);
    let current = items.iter().find(|r| r["current"] == true).unwrap();
    let other = items.iter().find(|r| r["current"] == false).unwrap();
    assert_eq!(current["device"], "我的手机");
    assert_eq!(other["device"], "平板");

    let current_id = current["id"].as_str().unwrap();
    let other_id = other["id"].as_str().unwrap();
    let res = world
        .anyone()
        .patch(format!("{}/api/me/logins/{current_id}", world.url(0)))
        .header("x-fan-client", "ios/1")
        .bearer_auth(&token_a2)
        .json(&json!({"device": "主力手机"}))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    let ann = world.newcomer(&world.boss().await, "ann", 0).await;
    ann.refused("PATCH", &format!("/me/logins/{current_id}"), json!({"device": "偷改"}), 404).await;
    // Deleting another user's login id does not touch it.
    ann.delete(&format!("/me/logins/{other_id}")).await;

    // Drop all other logins from device A: device B immediately loses access on gateway 1.
    let drop_others = world
        .anyone()
        .delete(format!("{}/api/me/logins", world.url(0)))
        .header("x-fan-client", "ios/1")
        .bearer_auth(&token_a2)
        .send()
        .await
        .unwrap();
    assert_eq!(drop_others.status(), StatusCode::OK);

    let dead = world
        .anyone()
        .get(format!("{}/api/me/logins", world.url(1)))
        .header("x-fan-client", "android/1")
        .bearer_auth(&token_b)
        .send()
        .await
        .unwrap();
    assert_eq!(dead.status(), StatusCode::UNAUTHORIZED);

    let alive = world
        .anyone()
        .get(format!("{}/api/me/logins", world.url(1)))
        .header("x-fan-client", "ios/1")
        .bearer_auth(&token_a2)
        .send()
        .await
        .unwrap();
    assert_eq!(alive.status(), StatusCode::OK);
    let kept = alive.json::<Value>().await.unwrap()["items"].as_array().unwrap().clone();
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0]["device"], "主力手机");
}

#[tokio::test]
async fn export_is_complete_private_and_idempotent() {
    let world = World::start().await;
    let boss = world.boss().await;
    let ann = world.newcomer(&boss, "ann", 0).await;
    let bob = world.newcomer(&boss, "bob", 1).await;

    // Boss and ann chat with an attachment.
    let chat = ann.chat_with(&boss.id()).await;
    let upload = world
        .anyone()
        .post(format!("{}/api/files?chat_id={chat}&name=notes.txt", world.url(0)))
        .header("x-fan-client", "ios/1")
        .header("content-type", "text/plain")
        .bearer_auth(&ann.secret)
        .body("hello-export-file")
        .send()
        .await
        .unwrap();
    assert_eq!(upload.status(), StatusCode::OK);
    let file_id = upload.json::<Value>().await.unwrap()["id"].as_str().unwrap().to_owned();
    ann.post(&format!("/chats/{chat}/messages"), json!({"client_id": "m1", "text": "安的秘密消息", "files": [file_id]})).await;
    boss.sees(&chat, "安的秘密消息").await;
    let sent = |c: &fan_tests::Chat| c.messages.values().find(|m| m["parts"][0]["text"] == "安的秘密消息").map(|m| m["id"].clone());
    let (first, second) = (ann.until_chat(&chat, "it", sent).await, ann.say(&chat, "第二句").await);
    ann.post("/messages/forward", json!({"client_id": "fw", "messages": [first, second], "chats": [chat]})).await;

    // What a Bot did is hers too, with all that came out of it.
    let pc = Computer::plug_in(&ann, 1).await;
    let made = ann
        .post("/bots", json!({"name": "助手", "shape": 1, "color": 2, "machine_id": pc.id, "harness": "mock", "permission": "edits"}))
        .await;
    let (bot, with_bot) = (made["id"].as_str().unwrap(), made["chat_id"].as_str().unwrap());
    ann.until_chat(with_bot, "the chat with the Bot", |_| Some(())).await;
    ann.say(with_bot, "改一下").await;
    let (run, _) = pc.work_for(bot).await;
    pc.accept(&run, 0);
    let diffs = vec![Diff { path: "a.txt".into(), old: "旧的内容".into(), new: "新的内容".into() }];
    let step = Body::Step {
        id: None,
        title: "改文件".into(),
        tool: String::new(),
        status: StepStatus::Done,
        paths: vec![],
        output: "很长的输出</script>".into(),
        diffs,
        about: String::new(),
        command: String::new(),
        cut: vec![],
        parent: None,
        source: None,
        pictures: vec![],
        at: None,
        took: None,
    };
    pc.part(&run, 0, RunState::Running, step);
    pc.say(&run, 1, "改好了");
    pc.end(&run, RunState::Done);
    ann.sees(with_bot, "改好了").await;

    // Boss and bob have a separate chat that ann must never see in her export.
    let other_chat = bob.chat_with(&boss.id()).await;
    bob.say(&other_chat, "鲍勃的私密消息").await;
    boss.sees(&other_chat, "鲍勃的私密消息").await;

    // Initially none.
    assert_eq!(ann.get("/me/export").await["state"], "none");
    ann.refused("GET", "/me/export/file", Value::Null, 404).await;

    // Asking twice rapidly is idempotent (only one row).
    let (r1, r2) = tokio::join!(ann.post("/me/export", json!({})), ann.post("/me/export", json!({})));
    assert!(r1["state"] == "waiting" || r1["state"] == "ready");
    assert!(r2["state"] == "waiting" || r2["state"] == "ready");
    assert_eq!(world.number("SELECT count(*) FROM exports WHERE user_id = $1", &ann.id()).await, 1);

    // Wait until background worker on either gateway finishes packing.
    let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
    loop {
        let state = ann.get("/me/export").await;
        if state["state"] == "ready" {
            assert!(state["size"].as_i64().unwrap_or(0) > 0);
            break;
        }
        assert!(tokio::time::Instant::now() < deadline, "export did not finish: {state}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }

    // Bob cannot see or download ann's export.
    assert_eq!(bob.get("/me/export").await["state"], "none");
    bob.refused("GET", "/me/export/file", Value::Null, 404).await;

    // Download from the OTHER gateway (gateway 1).
    let res = world
        .anyone()
        .get(format!("{}/api/me/export/file", world.url(1)))
        .header("x-fan-client", "ios/1")
        .bearer_auth(&ann.secret)
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let zip_bytes = res.bytes().await.unwrap();
    let entries = zip_entries(&zip_bytes);

    assert!(entries.contains_key("说明.txt"));
    let profile_text = String::from_utf8(entries["资料.json"].clone()).unwrap();
    let profile: Value = serde_json::from_str(&profile_text).unwrap();
    assert_eq!(profile["me"]["username"], "ann");
    assert!(profile["me"].get("password").is_none());
    assert!(!profile_text.contains("scrypt$"));

    let pages = entries.iter().filter(|(k, _)| k.starts_with("聊天/") && k.ends_with("/聊天记录.html"));
    let html: String = pages.map(|(_, v)| String::from_utf8(v.clone()).unwrap()).collect();
    assert!(html.contains("旧的内容") && html.contains("新的内容") && html.contains("很长的输出\\u003c/script>"));
    assert!(html.contains("安的秘密消息"));
    assert!(!html.contains("鲍勃的私密消息"));

    let attached = entries.iter().find(|(k, _)| k.contains("/附件/") && k.ends_with("notes.txt")).expect("attachment");
    let copies = entries.keys().filter(|k| k.contains("/附件/") && k.ends_with("notes.txt")).count();
    assert!(copies == 2 && html.contains("ann的聊天记录"), "what is in messages passed on together is there too");
    assert_eq!(attached.1, b"hello-export-file");
}

#[tokio::test]
async fn closing_account_cleans_everything_and_keeps_last_admin() {
    let world = World::start().await;
    let boss = world.boss().await;
    let ann = world.newcomer(&boss, "ann", 0).await;

    // Last remaining admin cannot close themselves.
    boss.refused("POST", "/me/close", json!({"password": world.password}), 409).await;

    // Wrong password refused.
    ann.refused("POST", "/me/close", json!({"password": "wrong-password"}), 400).await;

    // Ann has a computer, a Bot, a private chat with her Bot, a direct chat with boss, an invite link, and an export.
    let pc = Computer::plug_in(&ann, 0).await;
    let made = ann
        .post("/bots", json!({"name": "helper", "shape": 0, "color": 0, "machine_id": pc.id, "harness": "mock", "permission": "edits"}))
        .await;
    let bot_chat = made["chat_id"].as_str().unwrap().to_owned();
    ann.say(&bot_chat, "和自己 Bot 的话").await;
    let direct = ann.chat_with(&boss.id()).await;
    ann.say(&direct, "给老板的消息").await;
    boss.sees(&direct, "给老板的消息").await;

    let invite = ann.post("/invites", json!({})).await["code"].as_str().unwrap().to_owned();
    ann.post("/me/export", json!({})).await;

    // Her group goes on without her. The repository she chose does not: Bots of a group's owner push there without being asked.
    let group = ann.post("/groups", json!({"title": "同事", "users": [boss.id()], "bots": []})).await["id"].as_str().unwrap().to_owned();
    ann.patch(&format!("/groups/{group}"), json!({"repo": "https://git.example.com/ann/x"})).await;
    let repo = async || boss.get(&format!("/chats/{group}/brief")).await["repo"].clone();
    assert_eq!(repo().await, "https://git.example.com/ann/x");

    // Close ann's account on gateway 0.
    let res = world
        .anyone()
        .post(format!("{}/api/me/close", world.url(0)))
        .header("x-fan-client", "ios/1")
        .bearer_auth(&ann.secret)
        .json(&json!({"password": world.password}))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    assert_eq!(repo().await, Value::Null);

    // Token no longer works on gateway 1.
    let check = world
        .anyone()
        .get(format!("{}/api/me/logins", world.url(1)))
        .header("x-fan-client", "ios/1")
        .bearer_auth(&ann.secret)
        .send()
        .await
        .unwrap();
    assert_eq!(check.status(), StatusCode::UNAUTHORIZED);

    // Invite link is revoked.
    let inv = world.anyone().get(format!("{}/api/join/{invite}", world.url(1))).send().await.unwrap();
    assert_eq!(inv.status(), StatusCode::NOT_FOUND);

    // Export row deleted, machine removed, alone bot chat erased.
    assert_eq!(world.number("SELECT count(*) FROM exports WHERE user_id = $1", &ann.id()).await, 0);
    assert_eq!(world.number("SELECT count(*) FROM machines WHERE owner_id = $1 AND removed_at IS NULL", &ann.id()).await, 0);
    assert_eq!(world.number("SELECT count(*) FROM messages WHERE chat_id = $1 AND parts <> '[]'::jsonb", &bot_chat).await, 0);

    // Boss still sees the direct chat with "已注销用户".
    boss.until_chat(&direct, "deleted name", |c| c.people.get(&ann.id()).filter(|p| p["name"] == "已注销用户").map(drop)).await;
    boss.sees(&direct, "给老板的消息").await;

    // Cannot log back in with old username/password.
    let login = world
        .anyone()
        .post(format!("{}/api/login", world.url(0)))
        .header("x-fan-client", "ios/1")
        .json(&json!({"username": "ann", "password": world.password}))
        .send()
        .await
        .unwrap();
    assert_eq!(login.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn push_subscription_checks_vendors_and_hosts() {
    let world = World::start().await;
    let boss = world.boss().await;

    let info = boss.get("/push").await;
    assert!(info["key"].as_str().is_some_and(|k| !k.is_empty()));
    assert_eq!(info["kinds"], json!({"web": true, "apple": false, "huawei": false, "xiaomi": false}));

    // Unconfigured phone vendor -> 409 push_off.
    boss.refused("POST", "/push", json!({"kind": "apple", "endpoint": "a".repeat(64)}), 409).await;
    // Unknown vendor -> 400 bad_push.
    boss.refused("POST", "/push", json!({"kind": "pigeon", "endpoint": "abc"}), 400).await;
    // Disallowed host for web push -> 400 bad_push.
    boss.refused(
        "POST",
        "/push",
        json!({"kind": "web", "endpoint": "https://evil.example/push", "keys": {"p256dh": "x", "auth": "y"}}),
        400,
    )
    .await;
}

/// A device nobody is signed in on shows a code; a phone that is signed in lets it in, once.
#[tokio::test]
async fn a_phone_lets_another_device_in() {
    let world = World::start().await;
    let boss = world.boss().await;
    let post = |i: usize, path: &str, body: Value| {
        let ask = world.anyone().post(format!("{}/api{path}", world.url(i))).header("x-fan-client", "android/1").json(&body);
        async move {
            let res = ask.send().await.unwrap();
            (res.status().as_u16(), res.json::<Value>().await.unwrap_or_default())
        }
    };
    let (status, asked) = post(0, "/login/requests", json!({"device": "HOME"})).await;
    assert_eq!(status, 200);
    let (path, ticket) = (format!("/login/requests/{}", asked["code"].as_str().unwrap()), json!({"ticket": asked["ticket"]}));
    // Asked often while nobody has answered, it is never taken for guessing. The other gateway knows of it as well.
    for i in 0..40 {
        assert_eq!(post(i % 2, "/login/ticket", ticket.clone()).await, (200, json!({"waiting": true})));
    }
    // Only somebody who is signed in sees who asks, and seeing is not allowing.
    assert_eq!(post(0, &path, json!({})).await.0, 401);
    assert_eq!(boss.get(&path).await["device"], "HOME");
    assert_eq!(post(0, "/login/ticket", ticket.clone()).await.1["waiting"], true);
    boss.post(&path, json!({})).await;
    boss.refused("POST", &path, json!({}), 404).await;

    let (status, entered) = post(1, "/login/ticket", ticket.clone()).await;
    assert_eq!(status, 200);
    let logins = world.anyone().get(format!("{}/api/me/logins", world.url(0))).header("x-fan-client", "android/1");
    let logins = logins.bearer_auth(entered["token"].as_str().unwrap()).send().await.unwrap().json::<Value>().await.unwrap();
    assert!(logins["items"].as_array().unwrap().iter().any(|l| l["device"] == "HOME" && l["current"] == true), "{logins}");
    assert_eq!(post(0, "/login/ticket", ticket).await.0, 401, "a ticket is good for one login");
    assert_eq!(post(0, "/login/ticket", json!({"ticket": asked["code"]})).await.0, 401, "the code itself lets nobody in");
}

/// On a new server the first account is made in the page, by whoever has the key it was started with.
#[tokio::test]
async fn the_first_account_is_made_once_and_only_with_the_key() {
    let key = &format!("{:020}", fan_tests::random());
    let world = World::start_with(&[("FAN_SETUP_KEY", key), ("FAN_ORIGINS", "http://10.0.0.2,https://fan.example.com")]).await;
    let ask = |i: usize, key: &str| {
        let body = json!({"key": key, "username": format!("first{i}"), "display_name": "小夏", "password": "secret-1"});
        world.anyone().post(format!("{}/api/setup", world.url(i))).json(&body).send()
    };
    let is_open = async || {
        world.anyone().get(format!("{}/api/setup", world.url(1))).send().await.unwrap().json::<Value>().await.unwrap()["open"] == true
    };
    assert!(!is_open().await, "there is an administrator already");
    assert_eq!(ask(0, key).await.unwrap().status(), 403);
    world.number("WITH gone AS (DELETE FROM users WHERE id <> $1 RETURNING 1) SELECT count(*) FROM gone", "").await;
    assert!(is_open().await);
    assert_eq!(ask(0, &format!("{key}0")).await.unwrap().status(), 403);
    let (one, two) = tokio::join!(ask(0, key), ask(1, key));
    let mut both = [one.unwrap().status().as_u16(), two.unwrap().status().as_u16()];
    both.sort();
    assert_eq!(both, [200, 403]);
    assert!(!is_open().await);

    // It is an administrator. Nobody looks after this server, so there is nothing to show of that.
    let second = world.number("SELECT count(*) FROM users WHERE username = $1", "first1").await;
    let admin = world.sign_in_with(&format!("first{second}"), "secret-1", 0).await;
    assert_eq!(admin.get("/admin/server").await, json!({"kept": null}));
    admin.refused("POST", "/admin/server", json!({"what": "back_up"}), 404).await;
    let other = world.newcomer(&admin, "bob", 1).await;
    other.refused("GET", "/admin/server", json!({}), 404).await;
    assert_eq!(admin.get("/site").await["address"], "https://fan.example.com");
}
