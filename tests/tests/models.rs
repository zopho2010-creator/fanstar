//! Model APIs and the Bots that need no computer. The model service is a fake one inside the test.
use std::{collections::BTreeSet, time::Duration};

use fan_protocol::RunState;
use fan_tests::{Chat, Computer, FakeApi, Page, Reply, Value, World, json, now, until};
use futures_util::future::join_all;

fn text(v: &Value) -> String {
    v.as_str().unwrap_or_default().to_owned()
}
async fn add(owner: &Page, api: &FakeApi, protocol: &str) -> String {
    let id = text(&owner.post("/apis", api.draft(protocol)).await["id"]);
    owner.until("the API", |s| s.apis.contains_key(&id).then_some(())).await;
    id
}
async fn bot(owner: &Page, name: &str, api: &str, model: &str) -> (String, String) {
    let made =
        owner.post("/bots", json!({"name": name, "shape": 1, "color": 2, "api_id": api, "model": model, "permission": "read"})).await;
    let chat = text(&made["chat_id"]);
    owner.until_chat(&chat, "the chat with the Bot", |_| Some(())).await;
    (text(&made["id"]), chat)
}
/// Wait until the newest of `count` runs has ended like this.
async fn ends(page: &Page, chat: &str, bot: &str, count: usize, state: &str) -> Value {
    let what = format!("run {count} is {state}");
    let last =
        |c: &Chat| c.runs.values().rfind(|r| r["bot_id"] == bot).filter(|r| r["state"] == state && c.states(bot).len() == count).cloned();
    page.until_chat(chat, &what, last).await
}
/// Something in a run says exactly this.
async fn shows(page: &Page, chat: &str, said: &str) {
    page.until_chat(chat, said, |c| c.parts.values().any(|p| p["text"] == said).then_some(())).await;
}
async fn upload(page: &Page, chat: &str, name: &str, mime: &str, bytes: &[u8]) -> Value {
    let url = format!("{}/api/files?chat_id={chat}&name={name}", page.world.url(page.i));
    page.http.post(url).header("content-type", mime).body(bytes.to_vec()).send().await.unwrap().json::<Value>().await.unwrap()["id"].clone()
}

#[tokio::test]
async fn an_api_belongs_to_its_owner() {
    let world = World::start().await;
    let boss = world.boss().await;
    let (ann, eve) = tokio::join!(world.newcomer(&boss, "ann", 1), world.newcomer(&boss, "eve", 1));
    let api = FakeApi::start().await;
    let draft = |more: Value| {
        let mut d = api.draft("openai");
        d.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        d
    };

    // Trying it first; a wrong key says so and nothing is stored.
    let found = boss.post("/apis/test", json!({"draft": draft(json!({}))})).await;
    assert!(
        found["base_url"] == format!("{}/v1", api.url()) && found["open"] == false && found["models"].as_array().unwrap().len() == 4,
        "{found}"
    );
    assert_eq!(boss.refused("POST", "/apis/test", json!({"draft": draft(json!({"key": "fake-wrong"}))}), 409).await, "bad_key");
    assert_eq!(boss.refused("POST", "/apis", draft(json!({"key": "fake-wrong"})), 409).await, "bad_key");
    assert_eq!(boss.refused("POST", "/apis", draft(json!({"name": " "})), 400).await, "bad_name");
    // Sent three times, also at once, it is added once.
    let same = draft(json!({"client_id": "same"}));
    let ids = join_all((0..3).map(|_| boss.post("/apis", same.clone()))).await;
    let ids: BTreeSet<String> = ids.iter().map(|r| text(&r["id"])).collect();
    assert_eq!((ids.len(), world.number("SELECT count(*) FROM apis WHERE id <> $1", "").await), (1, 1));
    let id = ids.into_iter().next().unwrap();
    let row = boss.until("the API", |s| s.apis.get(&id).cloned()).await;
    assert!(
        row["mine"] == true
            && row["enabled"] == true
            && row["models"].as_array().unwrap().len() == 4
            && !row.to_string().contains(&api.key)
    );

    // Nobody else sees it, changes it or works with it, not even its number is confirmed.
    assert!(ann.state().apis.is_empty());
    for (method, path, body) in [
        ("GET", format!("/apis/{id}"), json!({})),
        ("PATCH", format!("/apis/{id}"), json!({"enabled": false})),
        ("PATCH", format!("/apis/{id}"), json!({"draft": draft(json!({}))})),
        ("DELETE", format!("/apis/{id}"), json!({})),
        ("POST", format!("/apis/{id}/refresh"), json!({})),
        ("POST", format!("/apis/{id}/balance"), json!({})),
        ("POST", "/apis/test".into(), json!({"id": id, "draft": draft(json!({"key": null}))})),
    ] {
        assert_eq!(ann.refused(method, &path, body, 404).await, "not_found");
    }
    let hers = json!({"name": "她的", "shape": 1, "color": 2, "api_id": id, "model": "big", "permission": "read"});
    assert_eq!(ann.refused("POST", "/bots", hers.clone(), 409).await, "api_deleted");
    // The key goes only to the host it was given for.
    let moved = draft(json!({"key": null, "base_url": "http://127.0.0.1:1"}));
    assert_eq!(boss.refused("PATCH", &format!("/apis/{id}"), json!({"draft": moved}), 422).await, "key_needed");

    // Nor can an administrator share it.
    let there = |status: u16| status == 404 || status == 405;
    assert!(there(boss.send("PUT", &format!("/apis/{id}/grants/{}", ann.id()), json!({})).await.unwrap().0));
    assert!(eve.state().apis.is_empty());

    // Each sees what their own cost.
    let own = add(&ann, &api, "openai").await;
    let (hers, chat) = bot(&ann, "她的", &own, "big").await;
    ann.say(&chat, "你好").await;
    ann.sees(&chat, "答：你好").await;
    let rows = ann.get("/usage").await["rows"].clone();
    let r = &rows[0];
    assert_eq!(json!([r["user_id"], r["bot_id"], r["input"], r["output"], r["cached"], r["runs"]]), json!([ann.id(), hers, 100, 5, 90, 1]));
    assert_eq!(
        (boss.get("/usage").await["rows"].clone(), ann.get(&format!("/usage?since={}", now() + 60_000)).await["rows"].clone()),
        (json!([]), json!([]))
    );

    // Once an administrator could let others use one. When a gateway starts, such a one becomes a copy of their own, and their Bots go on.
    let sql = "INSERT INTO api_grants (api_id, user_id, models, created_at, rev) VALUES ($1, $2, '[\"big\"]', 1, 1)";
    fan_tests::sqlx::query(sql).bind(&id).bind(ann.id()).execute(&world.db).await.unwrap();
    fan_tests::sqlx::query("UPDATE bots SET api_id = $1 WHERE id = $2").bind(&id).bind(&hers).execute(&world.db).await.unwrap();
    world.kill(0);
    world.kill(1);
    tokio::join!(world.run(0), world.run(1));
    let copy = ann.until("a copy of her own", |s| s.apis.values().find(|a| a["mine"] == true && a["id"] != *own).cloned()).await;
    assert!(copy["base_url"] == row["base_url"] && copy["chosen"] == json!(["big"]) && !copy.to_string().contains(&api.key), "{copy}");
    ann.until("her Bot on it", |s| (s.bots[&hers]["api_id"] == copy["id"]).then_some(())).await;
    assert_eq!(world.number("SELECT count(*) FROM apis WHERE owner_id = $1", &ann.id()).await, 2);
    boss.delete(&format!("/apis/{id}")).await;
    ann.say(&chat, "还在吗").await;
    ann.sees(&chat, "答：还在吗").await;
}

#[tokio::test]
async fn it_answers_without_a_computer() {
    let world = World::start().await;
    let boss = world.boss().await;
    let phone = world.sign_in("boss", 1).await;
    let api = FakeApi::start().await;
    for (n, protocol) in ["openai", "anthropic"].into_iter().enumerate() {
        let (id, begun) = (add(&boss, &api, protocol).await, api.asked().len());
        let (bot, chat) = bot(&boss, &format!("助手{n}"), &id, "big").await;
        let profile = boss.state().chats[&chat].bots[&bot].clone();
        assert!(profile["computer"] == false && profile["online"] == true && profile["off"].is_null(), "{profile}");
        assert_eq!(profile["harness"]["models"].as_array().unwrap().len(), 4);

        // Words come while it is still speaking, on every page; the end does not take them away.
        api.next([Reply::Hold("你好，".into())]);
        boss.say(&chat, "一").await;
        tokio::join!(shows(&boss, &chat, "你好，"), shows(&phone, &chat, "你好，"));
        // What is said meanwhile waits for the next answer.
        boss.say(&chat, "二").await;
        boss.until_chat(&chat, "one waiting", |c| (c.waiting(&bot) == 1).then_some(())).await;
        api.go();
        phone.sees(&chat, "你好，完").await;
        phone.sees(&chat, "答：二").await;
        let second = api.is_asked(begun + 2).await;
        let messages = second.body["messages"].as_array().unwrap().clone();
        let said = |m: &Value| m["content"].as_str().or(m["content"][0]["text"].as_str()).unwrap_or_default().to_owned();
        let kept: Vec<String> = messages.iter().filter(|m| m["role"] != "system").map(said).collect();
        assert!(kept[0] == "一" && kept[1] == "你好，完" && kept[2].starts_with("（现在是 ") && kept[2].ends_with("\n二"), "{kept:?}");
        let system = if protocol == "openai" { said(&messages[0]) } else { text(&second.body["system"]) };
        let tools = second.body["tools"].to_string();
        assert!(system.contains("没有电脑") && tools.contains("panel_list") && !tools.contains("html_file"));

        // Stopped, it keeps what it said, the connection ends, and the next message goes on from there.
        api.next([Reply::Hold("说到一半".into())]);
        boss.say(&chat, "三").await;
        shows(&boss, &chat, "说到一半").await;
        phone.until_chat(&chat, "the third run", |c| (c.runs.len() == 3).then_some(())).await;
        let run = phone.state().chats[&chat].runs.values().last().unwrap()["id"].clone();
        phone.post(&format!("/runs/{}/stop", text(&run)), json!({})).await;
        ends(&boss, &chat, &bot, 3, "stopped").await;
        api.is_left(n + 1).await;
        boss.sees(&chat, "说到一半").await;
        boss.say(&chat, "四").await;
        boss.sees(&chat, "答：四").await;
        assert!(api.is_asked(begun + 4).await.text().contains("说到一半"));
        let run = ends(&boss, &chat, &bot, 4, "done").await;
        assert_eq!(json!([run["usage"]["input"], run["usage"]["output"], run["usage"]["cached"]]), json!([100, 5, 90]));

        // A new conversation knows nothing of the old one.
        boss.post(&format!("/chats/{chat}/bots/{bot}/sessions"), json!({})).await;
        boss.say(&chat, "五").await;
        assert!(!api.is_asked(begun + 5).await.text().contains("说到一半"));
        boss.sees(&chat, "答：五").await;
        // It has no files to look at, and cannot be told to use some.
        assert_eq!(boss.refused("GET", &format!("/chats/{chat}/bots/{bot}/changes"), Value::Null, 409).await, "no_computer");
        assert_eq!(boss.refused("PATCH", &format!("/chats/{chat}/bots/{bot}"), json!({"directory": "D:\\code"}), 409).await, "no_computer");
    }
    // The key is nowhere: not in the database, not in the log, not on a page.
    let all = "SELECT to_jsonb(a)::text FROM apis a UNION ALL SELECT to_jsonb(r)::text FROM runs r UNION ALL SELECT to_jsonb(p)::text FROM run_parts p \
               UNION ALL SELECT to_jsonb(s)::text FROM sessions s";
    let dump: Vec<String> = fan_tests::sqlx::query_scalar(all).fetch_all(&world.db).await.unwrap();
    let hex: String = api.key.bytes().map(|b| format!("{b:02x}")).collect();
    assert!(!dump.is_empty() && !dump.iter().any(|row| row.contains(&api.key) || row.contains(&hex)));
    assert!(!world.log().contains(&api.key) && !format!("{:?}", boss.state()).contains(&api.key));
}

#[tokio::test]
async fn trouble_has_a_reason() {
    let world = World::start().await;
    let boss = world.boss().await;
    let api = FakeApi::start().await;
    let id = add(&boss, &api, "openai").await;
    let (bot, chat) = bot(&boss, "助手", &id, "big").await;
    let reason = async |count: usize| text(&ends(&boss, &chat, &bot, count, "failed").await["reason"]);

    // Breaking off in the middle: what came stays, and it is not asked again by itself.
    api.next([Reply::Break("说了一半".into())]);
    boss.say(&chat, "一").await;
    assert_eq!((reason(1).await, api.asked().len()), ("api_broken".into(), 1));
    boss.sees(&chat, "说了一半").await;
    // Too often: it waits as long as it is told and tries again. Longer than people wait, it says so.
    api.next([Reply::Wait(1)]);
    boss.say(&chat, "二").await;
    boss.sees(&chat, "答：二").await;
    assert_eq!(api.asked().len(), 3);
    api.next([Reply::Wait(600)]);
    boss.say(&chat, "三").await;
    assert_eq!(reason(3).await, "rate_limited");
    // The key does not work any more: only the owner learns it from the API, and nobody what the service says about the account.
    api.next([Reply::Refuse(401, json!({"error": {"message": "key fake-123 of somebody@example.com is off"}}))]);
    boss.say(&chat, "四").await;
    assert_eq!(reason(4).await, "bad_key");
    boss.until("the problem", |s| (s.apis[&id]["problem"] == "bad_key").then_some(())).await;
    assert!(!format!("{:?}", boss.state()).contains("somebody"));
    // As soon as it works again there is no problem any more, and messages refused before acceptance are sent again together.
    boss.say(&chat, "五").await;
    boss.sees(&chat, "答：三\n\n四\n\n五").await;
    boss.until("no problem", |s| s.apis[&id]["problem"].is_null().then_some(())).await;
    api.next([Reply::Refuse(429, json!({"error": {"code": "insufficient_quota", "message": "You exceeded your current quota"}}))]);
    boss.say(&chat, "六").await;
    assert_eq!(reason(6).await, "quota");

    // Off: what it does stops, new messages wait; on again, it goes on.
    api.next([Reply::Hold("等".into())]);
    boss.say(&chat, "七").await;
    shows(&boss, &chat, "等").await;
    let begun = api.asked().len();
    boss.patch(&format!("/apis/{id}"), json!({"enabled": false})).await;
    api.is_left(1).await;
    boss.until_chat(&chat, "off", |c| (c.bots[&bot]["off"] == "api_off").then_some(())).await;
    boss.say(&chat, "八").await;
    tokio::time::sleep(Duration::from_millis(400)).await;
    assert_eq!(api.asked().len(), begun);
    boss.patch(&format!("/apis/{id}"), json!({"enabled": true})).await;
    boss.sees(&chat, "答：八").await;

    // The server is no way into its own network: neither by number, nor by a name that leads there, nor by being sent there.
    let entered = |url: &str| json!({"name": "x", "protocol": "openai", "base_url": url, "key": api.key});
    let named = format!("http://localhost:{}", api.port);
    for url in [named.as_str(), "http://192.168.1.1", "http://169.254.169.254/latest", "http://[::1]:5433", "http://10.0.0.1:80/v1"] {
        assert_eq!(boss.refused("POST", "/apis", entered(url), 409).await, "api_blocked", "{url}");
    }
    assert_eq!(boss.refused("POST", "/apis", entered("file:///etc/passwd"), 409).await, "bad_address");
    let secret = FakeApi::start().await;
    api.next([Reply::Redirect(format!("{}/v1/chat/completions", secret.url()))]);
    boss.say(&chat, "九").await;
    assert_eq!(reason(9).await, "api_moved");
    assert!(secret.asked().is_empty());
}

#[tokio::test]
async fn it_is_done_once_and_a_restart_has_an_end() {
    let world = World::start().await;
    let boss = world.boss().await;
    let api = FakeApi::start().await;
    let id = add(&boss, &api, "openai").await;
    let mut bots = Vec::new();
    for n in 0..8 {
        bots.push(bot(&boss, &format!("助手{n}"), &id, "big").await);
    }
    // Two gateways look for work at the same moment. Every message is asked once and answered once.
    let texts: Vec<String> = (0..bots.len()).map(|n| format!("第{n}个")).collect();
    join_all(bots.iter().zip(&texts).map(|((_, chat), text)| boss.say(chat, text))).await;
    let answers: Vec<String> = texts.iter().map(|t| format!("答：{t}")).collect();
    join_all(bots.iter().zip(&answers).map(|((_, chat), answer)| boss.sees(chat, answer))).await;
    assert_eq!(api.asked().len(), bots.len());
    assert_eq!(world.number("SELECT count(*) FROM runs WHERE state = $1", "done").await, bots.len() as i64);

    // Both gateways die in the middle of an answer.
    let (bot, chat) = &bots[0];
    api.next([Reply::Hold("做到一半".into())]);
    boss.say(chat, "长的").await;
    shows(&boss, chat, "做到一半").await;
    let asked = api.asked().len();
    world.kill(0);
    world.kill(1);
    tokio::join!(world.run(0), world.run(1));
    let failed = |c: &Chat| c.runs.values().rfind(|r| r["bot_id"] == **bot).filter(|r| r["state"] == "failed").cloned();
    let run = until("the end of what was lost", 45, || boss.state().chats.get(chat).and_then(failed)).await;
    assert_eq!((text(&run["reason"]), api.asked().len()), ("gateway_restarted".into(), asked));
    boss.sees(chat, "做到一半").await;
    // Nothing is done again by itself; asked, it knows what it had said.
    boss.say(chat, "接着").await;
    boss.sees(chat, "答：接着").await;
    assert!(api.asked().last().unwrap().text().contains("做到一半"));

    // A gateway that was away too long has lost its run: what it says about it later is not taken.
    api.next([Reply::Hold("卡住".into())]);
    boss.say(chat, "再来").await;
    shows(&boss, chat, "卡住").await;
    fan_tests::sqlx::query("UPDATE runs SET worker = 'gw_other', lease_until = 1 WHERE state = 'running'")
        .execute(&world.db)
        .await
        .unwrap();
    api.is_left(1).await;
    until("the end", 15, || boss.state().chats.get(chat).and_then(failed).filter(|r| r["id"] != run["id"])).await;
}

#[tokio::test]
async fn tools_and_files() {
    let world = World::start().await;
    let boss = world.boss().await;
    let api = FakeApi::start().await;
    let ids = [add(&boss, &api, "openai").await, add(&boss, &api, "anthropic").await];
    let picture = b"\x89PNG\r\n\x1a\nxxxx";
    for (n, id) in ids.iter().enumerate() {
        let (bot, chat) = bot(&boss, &format!("助手{n}"), id, "big").await;
        let begun = api.asked().len();
        // It looks, tries something that does not exist, says something wrong, and answers in the end.
        api.next([
            Reply::Use("panel_list", "{}".into()),
            Reply::Use("no_such_tool", String::new()),
            Reply::Use("panel_read", "{\"compo".into()),
            Reply::Say("看完了".into()),
        ]);
        boss.say(&chat, "侧栏里有什么").await;
        boss.sees(&chat, "看完了").await;
        let c = boss.state().chats[&chat].clone();
        let steps: Vec<(String, String)> =
            c.parts.values().filter(|p| p["kind"] == "step").map(|p| (text(&p["title"]), text(&p["status"]))).collect();
        let step = |name: &str, status: &str| (format!("fan:{name}"), status.to_owned());
        assert_eq!(steps, [step("panel_list", "done"), step("no_such_tool", "failed"), step("panel_read", "failed")]);
        let last = api.is_asked(begun + 4).await.text();
        assert!(
            last.contains("components") && last.contains("没有 no_such_tool 这个工具") && last.contains("参数不是正确的 JSON"),
            "{last}"
        );
        // Every request is counted.
        assert_eq!(ends(&boss, &chat, &bot, 1, "done").await["usage"]["input"], 400);

        // A picture and a text go along; what it cannot open is named.
        let png = upload(&boss, &chat, "a.png", "image/png", picture).await;
        let md = upload(&boss, &chat, "b.md", "text/markdown", "暗号是芝麻".as_bytes()).await;
        let zip = upload(&boss, &chat, "c.zip", "application/zip", b"PK\x03\x04\x00\x00").await;
        boss.say_with(&chat, "看看", json!({"files": [png, md, zip]})).await;
        ends(&boss, &chat, &bot, 2, "done").await;
        let asked = api.is_asked(begun + 5).await.text();
        assert!(asked.contains("iVBORw0KGgp4eHh4") && asked.contains("暗号是芝麻") && asked.contains("c.zip"), "{asked}");
    }
    // A tool described in a way it cannot read says nothing about the model: this time it only talks, next time it has them again.
    let (helper, chat) = bot(&boss, "工具", &ids[0], "big").await;
    let refused = |why: &str| Reply::Refuse(400, json!({"error": {"message": why}}));
    let has_tools = |n: usize| api.asked()[n].body["tools"].is_array();
    let begun = api.asked().len();
    api.next([refused("Invalid schema for function 'x': at '/required'")]);
    for (n, words) in ["一", "二"].into_iter().enumerate() {
        boss.say(&chat, words).await;
        ends(&boss, &chat, &helper, n + 1, "done").await;
    }
    assert_eq!([begun, begun + 1, begun + 2].map(has_tools), [true, false, true]);
    boss.until_chat(&chat, "a word about it", |c| c.parts.values().any(|p| p["code"] == "no_tools").then_some(())).await;
    // One that says it takes none is not asked with them again.
    api.next([refused("this model does not support tools")]);
    for (n, words) in ["三", "四"].into_iter().enumerate() {
        boss.say(&chat, words).await;
        ends(&boss, &chat, &helper, n + 3, "done").await;
    }
    assert_eq!([begun + 3, begun + 4, begun + 5].map(has_tools), [true, false, false]);

    // One that takes no pictures: it is told once, and known from then on.
    let (bot, chat) = bot(&boss, "看不见", &ids[0], "blind").await;
    let begun = api.asked().len();
    let png = upload(&boss, &chat, "a.png", "image/png", picture).await;
    boss.say_with(&chat, "看图", json!({"files": [png]})).await;
    ends(&boss, &chat, &bot, 1, "done").await;
    boss.until_chat(&chat, "a word about it", |c| c.parts.values().any(|p| p["code"] == "no_images").then_some(())).await;
    let blind =
        |s: &fan_tests::State| s.apis[&ids[0]]["models"].as_array().unwrap().iter().any(|m| m["id"] == "blind" && m["images"] == false);
    boss.until("it is known", |s| blind(s).then_some(())).await;
    let tried = api.asked().len();
    assert!(tried > begun + 1);
    boss.say(&chat, "还有").await;
    ends(&boss, &chat, &bot, 2, "done").await;
    assert_eq!(api.asked().len(), tried + 1);
}

#[tokio::test]
async fn a_long_conversation_is_summed_up() {
    let world = World::start().await;
    let boss = world.boss().await;
    let api = FakeApi::start().await;
    let id = add(&boss, &api, "openai").await;
    // "tiny" says how much it takes; "short" only refuses.
    for model in ["tiny", "short"] {
        let (bot, chat) = bot(&boss, model, &id, model).await;
        let mut count = 0;
        loop {
            count += 1;
            assert!(count < 12, "never summed up");
            let before = api.asked().len();
            boss.say(&chat, &format!("第{count}句{}", "很长".repeat(200))).await;
            ends(&boss, &chat, &bot, count, "done").await;
            let new = api.asked().split_off(before);
            assert!(model != "tiny" || new.iter().all(|a| a.body["tools"].is_null())); // they would fill it
            let Some(at) = new.iter().position(|a| a.text().contains("整理成要点")) else { continue };
            // The older part became short and came first; the newest is still there word by word.
            assert!(count > 1 && new[at].text().contains("第1句"));
            let last = new.last().unwrap().text();
            assert!(last.contains("你们之前聊过的内容") && last.contains(&format!("第{count}句")), "{last}");
            break;
        }
        let said = |c: &Chat| c.parts.values().any(|p| p["title"] == "整理较早的内容" && p["status"] == "done");
        boss.until_chat(&chat, "a step that says so", |c| said(c).then_some(())).await;
        // It is kept: the next answer does not begin with everything again.
        assert_eq!(world.number("SELECT count(*) FROM sessions WHERE summary IS NOT NULL AND bot_id = $1", &bot).await, 1);
        boss.say(&chat, "短的").await;
        ends(&boss, &chat, &bot, count + 1, "done").await;
        assert!(api.asked().last().unwrap().text().contains("你们之前聊过的内容"));
    }
}

#[tokio::test]
async fn in_a_group_they_pass_on_to_each_other() {
    let world = World::start().await;
    let boss = world.boss().await;
    let ann = world.newcomer(&boss, "ann", 1).await;
    let (api, pc) = (FakeApi::start().await, Computer::plug_in(&boss, 1).await);
    let id = add(&boss, &api, "openai").await;
    let (lead, direct) = bot(&boss, "队长", &id, "big").await;
    let made = boss
        .post("/bots", json!({"name": "写手", "shape": 1, "color": 2, "machine_id": pc.id, "harness": "mock", "permission": "edits"}))
        .await;
    let writer = text(&made["id"]);
    let chat = text(&boss.post("/groups", json!({"title": "项目", "users": [ann.id()], "bots": [lead, writer]})).await["id"]);
    ann.until_chat(&chat, "the group", |c| (c.slots.len() == 2).then_some(())).await;
    api.next([Reply::Say("@写手 写页面".into()), Reply::Say("总结：都好了".into())]);
    ann.say_with(&chat, "@队长 做个登录页", json!({"mentions": [lead]})).await;
    let order = pc.answer(&writer, "页面写好了").await;
    assert!(order.text().contains("做个登录页") && order.text().contains("队长：@写手 写页面"));
    ann.sees(&chat, "总结：都好了").await;
    assert!(api.asked().len() == 2 && api.asked()[1].text().contains("页面写好了"));
    // A member asked, the owner of the Bot pays.
    let rows = boss.get("/usage").await["rows"].clone();
    assert!(rows.as_array().unwrap().iter().all(|r| r["user_id"] == *ann.id() && r["bot_id"] == *lead && r["runs"] == 2), "{rows}");
    assert_eq!(ann.get("/usage").await["rows"], json!([]));

    // As the assistant it talks to a friend too, without any tools, and that chat is not one of the owner's.
    boss.has_assistant(&lead).await;
    let hers = text(&ann.post(&format!("/bots/{lead}/visit"), json!({})).await["chat_id"]);
    ann.until_chat(&hers, "the chat", |_| Some(())).await;
    ann.say(&hers, "在吗").await;
    ann.sees(&hers, "答：在吗").await;
    assert!(!boss.state().chats.contains_key(&hers) && !boss.state().chats[&direct].says("答：在吗"));
    assert!(api.asked().last().unwrap().body["tools"].as_array().is_none_or(Vec::is_empty));
}

#[tokio::test]
async fn a_program_on_the_owners_computer_uses_an_api() {
    let world = World::start().await;
    let boss = world.boss().await;
    let ann = world.newcomer(&boss, "ann", 1).await;
    let (api, pc, hers) = (FakeApi::start().await, Computer::plug_in(&boss, 1).await, Computer::plug_in(&ann, 0).await);
    let (id, other) = (add(&boss, &api, "openai").await, add(&boss, &api, "anthropic").await);
    let body = |pc: &Computer, harness: &str, api: &str| json!({"name": "助手", "shape": 1, "color": 2, "machine_id": pc.id, "harness": harness, "api_id": api, "model": "big", "permission": "full"});
    // One that cannot, a protocol it does not speak, and the API of somebody else.
    assert_eq!(boss.refused("POST", "/bots", body(&pc, "open", &id), 409).await, "api_unfit");
    assert_eq!(boss.refused("POST", "/bots", body(&pc, "mock", &other), 409).await, "api_unfit");
    assert_eq!(ann.refused("POST", "/bots", body(&hers, "mock", &id), 409).await, "api_deleted");
    let made = boss.post("/bots", body(&pc, "mock", &id)).await;
    let (bot, chat) = (text(&made["id"]), text(&made["chat_id"]));

    // The key comes with the order to begin, and never again.
    boss.say(&chat, "你好").await;
    let (run, order) = pc.work_for(&bot).await;
    let access = order.api.expect("the API");
    assert_eq!((access.base_url, access.key, access.protocol), (format!("{}/v1", api.url()), api.key.clone(), "openai".to_owned()));
    assert!(order.spec.model.as_deref() == Some("big") && order.spec.api.is_some_and(|a| a.starts_with(&id)));
    pc.accept(&run, 0);
    pc.say(&run, 0, "说到这");
    shows(&boss, &chat, "说到这").await;
    // Turned off, it stops, and the order to stop has no key.
    boss.patch(&format!("/apis/{id}"), json!({"enabled": false})).await;
    pc.stopped(&run).await;
    assert!(pc.order(&run).is_some_and(|o| o.api.is_none()));
    pc.report(&run, RunState::Stopped, |r| r.usage = Some(json!({"input": 7, "output": 3})));
    ends(&boss, &chat, &bot, 1, "stopped").await;
    let rows = boss.get("/usage").await["rows"].clone();
    assert!(rows[0]["input"] == 7 && rows[0]["bot_id"] == *bot, "{rows}");
    assert_eq!(world.number("SELECT count(*) FROM runs WHERE spec::text LIKE '%' || $1 || '%'", &api.key).await, 0);
    assert!(!world.log().contains(&api.key));
}

#[tokio::test]
async fn the_balance_is_read() {
    let world = World::start().await;
    let boss = world.boss().await;
    let api = FakeApi::start().await;
    let id = add(&boss, &api, "openai").await;
    let path = format!("/apis/{id}/balance");
    boss.post(&path, json!({})).await;
    let left = |amount: f64, unit: &'static str| {
        move |s: &fan_tests::State| s.apis.values().any(|a| a["balance"]["left"] == amount && a["balance"]["unit"] == unit).then_some(())
    };
    boss.until("the balance", left(12.5, "CNY")).await;
    // Another place, entered by hand; only on the same host.
    let mut draft = api.draft("openai");
    draft["key"] = Value::Null;
    draft["base_url"] = json!(format!("{}/v1", api.url()));
    draft["balance_from"] = json!({"path": "//evil.example/x", "field": "a"});
    assert_eq!(boss.refused("PATCH", &format!("/apis/{id}"), json!({"draft": draft}), 422).await, "bad_balance");
    draft["balance_from"] = json!({"path": "/my/money", "field": "data.rest.0", "unit": "点"});
    boss.patch(&format!("/apis/{id}"), json!({"draft": draft})).await;
    tokio::time::sleep(Duration::from_millis(2100)).await;
    boss.post(&path, json!({"now": true})).await;
    boss.until("the other balance", left(7.25, "点")).await;
}
