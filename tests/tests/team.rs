//! Bots in a team: passing work on, what a group sets for them, and contexts that go on in a new one.
use fan_protocol::{Body, RunState};
use fan_tests::{Chat, Computer, Page, Value, World, json};

async fn bot(owner: &Page, computer: &Computer, name: &str) -> String {
    let body = json!({"name": name, "shape": 1, "color": 2, "machine_id": computer.id, "harness": "mock", "permission": "edits", "persona": format!("{name}的事")});
    owner.post("/bots", body).await["id"].as_str().unwrap().to_owned()
}
async fn group(owner: &Page, users: &[String], bots: &[&String]) -> String {
    let id = owner.post("/groups", json!({"title": "项目", "users": users, "bots": bots})).await["id"].as_str().unwrap().to_owned();
    owner.until_chat(&id, "the group", |c| (c.slots.len() == bots.len()).then_some(())).await;
    id
}
fn events(chat: &Chat, name: &str) -> Vec<String> {
    let parts = chat.messages.values().flat_map(|m| m["parts"].as_array().unwrap());
    parts.filter(|p| p["event"] == name).map(|p| p["text"].as_str().unwrap_or_default().to_owned()).collect()
}
fn card(chat: &Chat) -> Option<Value> {
    chat.messages.values().flat_map(|m| m["parts"].as_array().unwrap()).find(|p| p["type"] == "handover").cloned()
}
async fn edits(pc: &Computer, bot: &str, path: &str) {
    let (run, _) = pc.work_for(bot).await;
    pc.accept(&run, 0);
    let step = json!({"kind": "step", "tool": "edit", "title": path, "status": "done", "paths": [path]});
    pc.part(&run, 0, RunState::Running, serde_json::from_value::<Body>(step).unwrap());
    pc.say(&run, 1, "先改到这里");
    pc.end(&run, RunState::Done);
}

#[tokio::test]
async fn work_goes_to_another_bot() {
    let world = World::start().await;
    let boss = world.boss().await;
    let anna = world.newcomer(&boss, "anna", 1).await;
    let pc = Computer::plug_in(&boss, 1).await;
    let (lead, writer, checker, own) =
        (bot(&boss, &pc, "负责人").await, bot(&boss, &pc, "写手").await, bot(&boss, &pc, "检查员").await, bot(&boss, &pc, "外援").await);
    let chat = group(&boss, &[anna.id()], &[&lead, &writer, &checker]).await;
    boss.say_with(&chat, "@写手 改首页", json!({"mentions": [writer]})).await;
    edits(&pc, &writer, "src/home.rs").await;
    boss.sees(&chat, "先改到这里").await;

    // What goes along is shown before; the other one gets just that.
    let path = format!("/chats/{chat}/bots/{writer}/handover");
    let seen = boss.get(&format!("{path}?messages=20&changes=true")).await;
    let text = seen["text"].as_str().unwrap();
    assert!(text.contains("src/home.rs") && text.contains("先改到这里") && text.contains("改首页") && seen["files"] == 1, "{seen}");
    let new = json!({"to": checker, "note": "把首页做完", "messages": 20, "changes": true, "stop": true, "client_id": "h1"});
    for _ in 0..2 {
        assert_eq!(boss.post(&path, new.clone()).await["chat_id"], *chat);
    }
    let order = pc.answer(&checker, "做完了").await;
    assert!(
        order.text().contains("把首页做完") && order.text().contains("来自 写手") && order.text().contains("src/home.rs"),
        "{}",
        order.text()
    );
    boss.sees(&chat, "做完了").await;
    pc.nothing_for(&checker).await;
    assert_eq!(boss.state().chats[&chat].messages.values().filter(|m| m["parts"][1]["type"] == "handover").count(), 1);
    let shown = boss.until_chat(&chat, "the card", card).await;
    assert!(shown["name"] == "写手" && shown["files"] == 1, "{shown}");

    // Not in the group: it goes on in the private chat. Others cannot reach a Bot that is not theirs.
    let mut there = new.clone();
    (there["to"], there["client_id"], there["stop"]) = (json!(own), json!("h2"), json!(false));
    let private = boss.post(&path, there.clone()).await["chat_id"].as_str().unwrap().to_owned();
    assert!(private != chat && pc.answer(&own, "接手了").await.text().contains("src/home.rs"));
    boss.sees(&private, "接手了").await;
    anna.until_chat(&chat, "the group", |_| Some(())).await;
    there["client_id"] = json!("h3");
    let (status, _) = anna.send("POST", &path, there).await.unwrap();
    assert!((400..500).contains(&status), "{status}");
    assert!(anna.get(&format!("{path}?messages=20&changes=true")).await["text"].as_str().unwrap().contains("src/home.rs"));
    let stranger = world.newcomer(&boss, "tom", 0).await;
    stranger.refused("GET", &format!("{path}?messages=20&changes=true"), json!(null), 404).await;
    boss.refused("POST", &path, json!({"to": writer, "messages": 1, "changes": false, "client_id": "h4"}), 422).await;
}

#[tokio::test]
async fn a_bot_proposes_and_a_person_decides() {
    let world = World::start().await;
    let boss = world.boss().await;
    let pc = Computer::plug_in(&boss, 1).await;
    let (writer, checker) = (bot(&boss, &pc, "写手").await, bot(&boss, &pc, "检查员").await);
    let chat = group(&boss, &[], &[&writer, &checker]).await;
    for round in 1..=2 {
        boss.say_with(&chat, "@写手 查一下", json!({"mentions": [writer]})).await;
        let (run, order) = pc.work_for(&writer).await;
        let wrong = pc.tool(&order, "handover_propose", json!({"to": "没有这个", "note": "x"})).await.unwrap_err();
        assert!(wrong.contains("检查员"), "{wrong}");
        pc.tool(&order, "handover_propose", json!({"to": "检查员", "note": "旧的"})).await.unwrap();
        pc.tool(&order, "handover_propose", json!({"to": "@检查员", "note": "你来查"})).await.unwrap();
        pc.accept(&run, 0);
        pc.say(&run, 0, &format!("让它来 {round}"));
        pc.end(&run, RunState::Done);
        boss.sees(&chat, &format!("让它来 {round}")).await;
        let found = boss.until_chat(&chat, "the proposal", |c| c.proposals.values().find(|p| p["run_id"] == *run).cloned()).await;
        assert!(found["state"] == "open" && found["to_bot"] == *checker && found["note"] == "你来查", "{found}");
        pc.nothing_for(&checker).await;
        let id = found["id"].as_str().unwrap().to_owned();
        let state = if round == 1 {
            boss.post(&format!("/proposals/{id}/ignore"), json!({})).await;
            "ignored"
        } else {
            boss.post(
                &format!("/chats/{chat}/bots/{writer}/handover"),
                json!({"to": checker, "note": "你来查", "messages": 5, "changes": false, "proposal": id, "client_id": "p"}),
            )
            .await;
            assert!(pc.answer(&checker, "查好了").await.text().contains("你来查"));
            "done"
        };
        boss.until_chat(&chat, "the decision", |c| (c.proposals[&id]["state"] == state).then_some(())).await;
    }
}

#[tokio::test]
async fn a_group_has_its_own_names_and_duties() {
    let world = World::start().await;
    let boss = world.boss().await;
    let anna = world.newcomer(&boss, "anna", 1).await;
    let pc = Computer::plug_in(&boss, 1).await;
    let (writer, checker) = (bot(&boss, &pc, "写手").await, bot(&boss, &pc, "检查员").await);
    let chat = group(&boss, &[anna.id()], &[&writer, &checker]).await;
    boss.say_with(&chat, "@写手 一", json!({"mentions": [writer]})).await;
    let first = pc.answer(&writer, "一好了").await;
    assert!(first.spec.role.contains("写手的事"));
    boss.sees(&chat, "一好了").await;

    let part = format!("/groups/{chat}/members/bot/{writer}");
    anna.until_chat(&chat, "the group", |_| Some(())).await;
    anna.refused("PATCH", &part, json!({"duty": "我说了算"}), 403).await;
    boss.refused("PATCH", &part, json!({"nickname": "检查员"}), 409).await;
    boss.patch(&part, json!({"nickname": "前端", "duty": "只做页面", "context_limit": 50_000})).await;
    boss.until_chat(&chat, "the new name", |c| c.members.values().find(|m| m["nickname"] == "前端" && m["duty"] == "只做页面").map(drop))
        .await;
    boss.until_chat(&chat, "the limit", |c| (c.slots[&writer]["context_limit"] == 50_000).then_some(())).await;
    // In the same context it hears of it once.
    boss.say_with(&chat, "@前端 二", json!({"mentions": [writer]})).await;
    let second = pc.answer(&writer, "二好了").await;
    assert!(
        second.spec.session_id == first.spec.session_id && second.text().contains("只做页面") && second.spec.role.contains("写手的事"),
        "{}",
        second.text()
    );
    boss.sees(&chat, "二好了").await;
    boss.say_with(&chat, "@前端 三", json!({"mentions": [writer]})).await;
    assert!(!pc.answer(&writer, "三好了").await.text().contains("只做页面"));
    boss.sees(&chat, "三好了").await;

    // It leaves and comes back as it was, and only here it is called so.
    boss.delete(&part).await;
    boss.until_chat(&chat, "it left", |c| {
        c.members.values().find(|m| m["nickname"] == "前端" && !m["left"].is_null() && m["left"] != false).map(drop)
    })
    .await;
    boss.post(&format!("/groups/{chat}/members"), json!({"users": [], "bots": [writer]})).await;
    boss.say_with(&chat, "@前端 四", json!({"mentions": [writer]})).await;
    assert!(pc.answer(&writer, "四好了").await.spec.role.contains("只做页面"));
    assert_eq!(boss.state().bots[&writer]["name"], "写手");
    boss.patch(&part, json!({"nickname": null, "duty": null})).await;
    boss.until_chat(&chat, "its own name", |c| c.members.values().all(|m| m["nickname"].is_null() && m["duty"].is_null()).then_some(()))
        .await;
}

#[tokio::test]
async fn a_context_goes_on_in_a_new_one() {
    let world = World::start().await;
    let boss = world.boss().await;
    let anna = world.newcomer(&boss, "anna", 1).await;
    let (pc, other) = (Computer::plug_in(&boss, 1).await, Computer::plug_in(&boss, 0).await);
    let id = bot(&boss, &pc, "助手").await;
    let chat = boss
        .until("the direct chat", |s| s.prefs.keys().find(|c| s.chats.get(*c).is_some_and(|c| c.slots.contains_key(&id))).cloned())
        .await;
    let path = format!("/chats/{chat}/bots/{id}");
    boss.refused("POST", &format!("{path}/compact"), json!({}), 409).await;
    boss.say(&chat, "记住蓝色").await;
    let first = pc.answer(&id, "记住了蓝色").await;
    boss.sees(&chat, "记住了蓝色").await;

    // On demand, with a way back.
    boss.post(&format!("{path}/compact"), json!({})).await;
    boss.until_chat(&chat, "a context that goes on", |c| (c.slots[&id]["goes_on"] == true).then_some(())).await;
    boss.say(&chat, "什么颜色").await;
    let second = pc.answer(&id, "蓝色").await;
    assert!(
        second.spec.session_id != first.spec.session_id && second.text().contains("记住蓝色") && second.text().contains("记住了蓝色"),
        "{}",
        second.text()
    );
    boss.sees(&chat, "蓝色").await;
    boss.say(&chat, "再问").await;
    let third = pc.answer(&id, "还是蓝色").await;
    assert!(!third.text().contains("记住蓝色"), "it is told once");
    boss.sees(&chat, "还是蓝色").await;

    // Full by itself: the next message begins a new one.
    boss.say(&chat, "很长的事").await;
    let (run, _) = pc.work_for(&id).await;
    pc.accept(&run, 0);
    pc.say(&run, 0, "长的做完了");
    pc.report(&run, RunState::Done, |r| r.usage = Some(json!({"used": 97_000, "size": 100_000})));
    boss.sees(&chat, "长的做完了").await;
    boss.until_chat(&chat, "how full it is", |c| (c.slots[&id]["context"]["used"] == 97_000).then_some(())).await;
    boss.say(&chat, "接着").await;
    let fourth = pc.answer(&id, "接着了").await;
    assert!(fourth.spec.session_id != third.spec.session_id && fourth.text().contains("记住蓝色") && fourth.text().contains("长的做完了"));
    boss.sees(&chat, "接着了").await;

    // The Harness says that it is too long: the same message is done in a new one, and nobody has to do anything.
    boss.say(&chat, "再来").await;
    let (run, _) = pc.work_for(&id).await;
    pc.report(&run, RunState::Failed, |r| r.reason = Some("context_full".into()));
    let fifth = pc.answer(&id, "来了").await;
    assert!(fifth.text().contains("再来") && fifth.text().contains("接着了"), "{}", fifth.text());
    boss.sees(&chat, "来了").await;
    // Still too long in a new one: that is a failure like any other.
    boss.post(&format!("{path}/compact"), json!({})).await;
    boss.say(&chat, "太长").await;
    let (run, _) = pc.work_for(&id).await;
    pc.report(&run, RunState::Failed, |r| r.reason = Some("context_full".into()));
    boss.runs(&chat, &id, &["done", "done", "done", "done", "done", "failed", "done", "failed"]).await;
    pc.nothing_for(&id).await;

    // Another computer: it does not begin from nothing.
    boss.patch(&format!("/bots/{id}"), json!({"machine_id": other.id})).await;
    boss.say(&chat, "换电脑了").await;
    let moved = other.answer(&id, "都知道").await;
    assert!(moved.spec.native_id.is_none() && moved.text().contains("记住蓝色") && moved.text().contains("来了"), "{}", moved.text());
    assert_eq!(world.number("SELECT count(*) FROM sessions WHERE chat_id = $1 AND carry_from IS NOT NULL", &chat).await, 5);
    // Each time it was made shorter the chat says so; another computer is no such case.
    assert_eq!(world.number("SELECT count(*) FROM messages WHERE chat_id = $1 AND parts->0->>'event' = 'compacted'", &chat).await, 4);

    // What it was told, for whoever may know.
    boss.runs(&chat, &id, &["done", "done", "done", "done", "done", "failed", "done", "failed", "done"]).await;
    let done = boss
        .until_chat(&chat, "the last run", |c| {
            c.runs.values().rfind(|r| r["state"] == "done").map(|r| r["id"].as_str().unwrap().to_owned())
        })
        .await;
    let record = boss.get(&format!("/runs/{done}/record")).await;
    assert!(
        record["inputs"].as_array().is_some_and(|a| a.iter().any(|v| v.as_str().is_some_and(|s| s.contains("换电脑了"))))
            && record["machine"] == "书房电脑"
            && !record["place"].is_null(),
        "{record}"
    );
    anna.refused("GET", &format!("/runs/{done}/record"), json!(null), 404).await;
}

#[tokio::test]
async fn computers_share_a_repository() {
    let world = World::start().await;
    let boss = world.boss().await;
    let anna = world.newcomer(&boss, "anna", 1).await;
    let (pc, hers) = (Computer::plug_in(&boss, 1).await, Computer::plug_in(&anna, 0).await);
    let (lead, guest) = (bot(&boss, &pc, "负责人").await, bot(&anna, &hers, "客人").await);
    boss.patch(&format!("/bots/{lead}"), json!({"directory": "D:/code/shop"})).await;
    anna.patch(&format!("/bots/{guest}"), json!({"directory": "E:/shop", "joinable": true})).await;
    let chat = group(&boss, &[anna.id()], &[&lead]).await;
    boss.post(&format!("/groups/{chat}/members"), json!({"users": [], "bots": [guest]})).await;
    let (settings, part) = (format!("/groups/{chat}"), format!("/chats/{chat}/bots/{guest}"));
    boss.patch(&settings, json!({"coordinator_id": lead})).await;
    anna.until_chat(&chat, "the group", |c| c.slots.contains_key(&guest).then_some(())).await;

    let url = "https://git.example.com/shop.git";
    anna.refused("PATCH", &settings, json!({"repo": url}), 403).await;
    for bad in ["https://me:secret@git.example.com/shop.git", "ext::sh -c x", "file:///c:/x", "git@-oProxyCommand=x:y", "../x"] {
        boss.refused("PATCH", &settings, json!({"repo": bad}), 422).await;
    }
    boss.patch(&settings, json!({"repo": url})).await;
    anna.until_chat(&chat, "the address", |c| (c.group["repo"] == url).then_some(())).await;
    let ask = async |n: &str| {
        boss.say_with(&chat, &format!("@客人 {n}"), json!({"mentions": [guest]})).await;
    };
    // Code of somebody else leaves their computer only when they say so, for this very address.
    ask("一").await;
    assert!(hers.answer(&guest, "一好了").await.spec.shared.is_none());
    boss.sees(&chat, "一好了").await;
    boss.refused("PATCH", &part, json!({"repo": url}), 403).await;
    anna.refused("PATCH", &part, json!({"repo": "https://git.example.com/other.git"}), 409).await;
    anna.patch(&part, json!({"repo": url})).await;
    ask("二").await;
    let order = hers.work_for(&guest).await;
    let shared = order.1.spec.shared.clone().expect("the repository");
    assert_eq!(Some(&shared.branch), order.1.spec.worktree.as_ref().map(|w| &w.branch));
    hers.accept(&order.0, 0);
    hers.say(&order.0, 0, "二好了");
    hers.report(&order.0, RunState::Done, |r| r.shared = Some(json!({"pushed": false, "trouble": "没有权限"})));
    boss.until_chat(&chat, "the trouble", |c| {
        (events(c, "not_shared") == ["没有权限"] && c.slots[&guest]["shared"]["pushed"] == false).then_some(())
    })
    .await;
    // Who leads works in the folder itself and pushes a branch as well; the others go on from it.
    boss.say_with(&chat, "大家好", json!({"mentions": [lead]})).await;
    let led = pc.answer(&lead, "好").await;
    let own = led.spec.shared.expect("the repository");
    assert!(led.spec.worktree.is_none() && own.follow.is_none() && shared.follow == Some(own.branch));
    assert!(led.spec.role.contains(&shared.branch) && led.spec.role.contains(url));
    boss.sees(&chat, "好").await;
    // Another address: asked again.
    boss.patch(&settings, json!({"repo": "git@git.example.com:shop.git"})).await;
    ask("三").await;
    assert!(hers.answer(&guest, "三好了").await.spec.shared.is_none());
}
