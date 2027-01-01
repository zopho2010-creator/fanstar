//! Bots at work: runs, groups and sharing. The computer is on another gateway than the people.
use std::{collections::BTreeSet, time::Duration};

use fan_protocol::{Answer, Ask, AskOption, Body, Place, RunState};
use fan_tests::{Chat, Computer, Page, Value, World, json};
use futures_util::future::join_all;

async fn bot(owner: &Page, computer: &Computer, name: &str, more: Value) -> (String, String) {
    let mut body = json!({"name": name, "shape": 1, "color": 2, "machine_id": computer.id, "harness": "mock", "permission": "edits"});
    body.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    let made = owner.post("/bots", body).await;
    let chat = made["chat_id"].as_str().unwrap().to_owned();
    owner.until_chat(&chat, "the chat with the Bot", |_| Some(())).await;
    (made["id"].as_str().unwrap().to_owned(), chat)
}
fn ended(chat: &Chat) -> Vec<Value> {
    let parts = chat.messages.values().flat_map(|m| m["parts"].as_array().unwrap().clone());
    parts.filter(|p| p["kind"] == "ended").collect()
}
async fn group(owner: &Page, users: &[&Page], bots: &[&String]) -> String {
    let users: Vec<String> = users.iter().map(|u| u.id()).collect();
    let id = owner.post("/groups", json!({"title": "项目", "users": users, "bots": bots})).await["id"].as_str().unwrap().to_owned();
    owner.until_chat(&id, "the group", |c| (c.slots.len() == bots.len()).then_some(())).await;
    id
}

/// The message in which this was said.
async fn answer(page: &Page, chat: &str, said: &str) -> String {
    page.until_chat(chat, said, |c| {
        c.messages.values().find(|m| m["parts"][0]["text"] == said).map(|m| m["id"].as_str().unwrap().to_owned())
    })
    .await
}

#[tokio::test]
async fn a_message_is_answered_once() {
    let world = World::start().await;
    let boss = world.boss().await;
    let pc = Computer::plug_in(&boss, 1).await;
    pc.hears_a_beat().await;
    let (id, chat) = bot(&boss, &pc, "助手", json!({"persona": "写代码"})).await;
    let same = json!({"client_id": "same", "text": "你好"});
    let path = format!("/chats/{chat}/messages");
    join_all((0..3).map(|_| boss.post(&path, same.clone()))).await;
    let (run, order) = pc.work_for(&id).await;
    assert_eq!(order.text(), "你好");
    assert!(order.spec.role.contains("写代码") && order.spec.native_id.is_none() && order.spec.limits.range.is_none());
    boss.until_chat(&chat, "thinking", |c| (c.runs.len() == 1 && c.states(&id) == ["starting"]).then_some(())).await;
    pc.accept(&run, 0);
    pc.say(&run, 0, "你");
    pc.say(&run, 0, "你好，");
    let step = Body::Step {
        id: None,
        title: "看目录".into(),
        tool: "ls".into(),
        status: fan_protocol::StepStatus::Done,
        paths: vec![],
        output: "很长".into(),
        diffs: vec![],
        about: String::new(),
        command: String::new(),
        cut: vec![],
        parent: None,
        source: None,
        pictures: vec![],
        at: None,
        took: None,
    };
    pc.part(&run, 1, RunState::Running, step);
    pc.say(&run, 2, "我是助手");
    let more = boss.until_chat(&chat, "the step", |c| c.parts.get(&(run.clone(), 1)).cloned()).await;
    assert!(more["more"] == true && more["output"].is_null()); // long things are fetched when opened
    assert_eq!(boss.get(&format!("/runs/{run}/steps/1")).await["output"], "很长");
    pc.end(&run, RunState::Done);
    boss.sees(&chat, "我是助手").await;
    pc.forgets(&run).await;
    pc.nothing_for(&id).await;
    assert_eq!(world.number("SELECT count(*) FROM runs WHERE chat_id = $1", &chat).await, 1);
    // The next message continues the same conversation of the Harness.
    boss.say(&chat, "继续").await;
    let next = pc.answer(&id, "好").await;
    assert_eq!(next.spec.native_id, Some(format!("native-{run}")));
    boss.sees(&chat, "好").await;
    // Somebody else learns nothing about it.
    let eve = world.newcomer(&boss, "eve", 1).await;
    eve.refused("GET", &format!("/runs/{run}/steps/1"), json!({}), 404).await;
    eve.refused("POST", &format!("/runs/{run}/stop"), json!({}), 404).await;
    eve.refused("POST", "/chats", json!({"bot_id": id}), 404).await;
    eve.refused("PATCH", &format!("/bots/{id}"), json!({"name": "x"}), 404).await;
    eve.refused("POST", &format!("/machines/{}/ask", pc.id), json!({"op": "fs.list"}), 404).await;
    eve.refused("DELETE", &format!("/machines/{}", pc.id), json!({}), 404).await;
    let listed = boss.post(&format!("/machines/{}/ask", pc.id), json!({"op": "fs.list", "args": {"path": "C:\\"}})).await;
    assert_eq!(listed["args"]["path"], "C:\\");
    boss.refused("POST", &format!("/machines/{}/ask", pc.id), json!({"op": "git.merge"}), 404).await;
}

#[tokio::test]
async fn messages_wait_stop_and_go_on() {
    let world = World::start().await;
    let boss = world.boss().await;
    let pc = Computer::plug_in(&boss, 1).await;
    let (id, chat) = bot(&boss, &pc, "助手", json!({})).await;
    boss.say(&chat, "一").await;
    let (run, _) = pc.work_for(&id).await;
    pc.accept(&run, 0);
    for text in ["二", "三", "四"] {
        boss.say(&chat, text).await;
    }
    boss.until_chat(&chat, "three waiting", |c| (c.waiting(&id) == 3).then_some(())).await;
    pc.nothing_for(&id).await;
    // Long silence is said, not acted upon; the next word ends it.
    sqlx::query("UPDATE runs SET progress_at = 1").execute(&world.db).await.unwrap();
    boss.until_chat(&chat, "the reminder", |c| c.runs.values().any(|r| r["reason"] == "stalled").then_some(())).await;
    pc.say(&run, 0, "还在做");
    boss.until_chat(&chat, "no reminder", |c| c.runs.values().all(|r| r["reason"].is_null()).then_some(())).await;
    // One of them is taken back into the box, however long ago it was sent.
    let three = boss
        .until_chat(&chat, "三", |c| {
            c.messages.values().find(|m| m["parts"][0]["text"] == "三").map(|m| m["id"].as_str().unwrap().to_owned())
        })
        .await;
    assert_eq!(boss.delete(&format!("/messages/{three}?waiting=true")).await["started"], false);
    // Stopped: what waits stays until somebody goes on.
    boss.post(&format!("/runs/{run}/stop"), json!({})).await;
    pc.stopped(&run).await;
    pc.say(&run, 0, "做了一半");
    pc.end(&run, RunState::Stopped);
    boss.runs(&chat, &id, &["stopped"]).await;
    pc.nothing_for(&id).await;
    assert_eq!(ended(&boss.state().chats[&chat])[0]["state"], "stopped");
    boss.post(&format!("/chats/{chat}/bots/{id}/continue"), json!({})).await;
    let (run, order) = pc.work_for(&id).await;
    assert_eq!(order.inputs.iter().map(|i| i.text.as_str()).collect::<Vec<_>>(), ["二", "四"]);
    // It fails; asking again gives a new answer and leaves the old one.
    pc.accept(&run, 0);
    pc.report(&run, RunState::Failed, |r| r.reason = Some("quota".into()));
    boss.runs(&chat, &id, &["stopped", "failed"]).await;
    boss.post(&format!("/runs/{run}/again"), json!({})).await;
    let order = pc.answer(&id, "这次好了").await;
    assert_eq!(order.inputs.len(), 2);
    assert!(order.inputs.iter().all(|i| i.id.ends_with(":1")));
    boss.sees(&chat, "这次好了").await;
    assert_eq!(ended(&boss.state().chats[&chat]).len(), 2);
}

#[tokio::test]
async fn saying_it_now_makes_room_or_joins() {
    let world = World::start().await;
    let boss = world.boss().await;
    let pc = Computer::plug_in(&boss, 1).await;
    let (id, chat) = bot(&boss, &pc, "普通", json!({})).await;
    boss.say(&chat, "一").await;
    let (run, _) = pc.work_for(&id).await;
    pc.accept(&run, 0);
    boss.say(&chat, "二").await;
    let now = boss.say_with(&chat, "三", json!({"now": true})).await;
    pc.stopped(&run).await;
    pc.say(&run, 0, "一的一半");
    pc.end(&run, RunState::Stopped);
    // It made room and is not halted: first the urgent one, then the rest.
    assert_eq!(pc.answer(&id, "三的回答").await.text(), "三");
    assert_eq!(pc.answer(&id, "二的回答").await.text(), "二");
    boss.sees(&chat, "二的回答").await;
    // Its turn is over just when it is wanted at once: neither lost nor doubled.
    boss.post(&format!("/messages/{now}/now"), json!({})).await;
    pc.nothing_for(&id).await;

    // A Harness that can listen while it works gets the message into the same run, and answers below it.
    let (id, chat) = bot(&boss, &pc, "能插话", json!({"harness": "steers"})).await;
    boss.say(&chat, "一").await;
    let (run, _) = pc.work_for(&id).await;
    pc.accept(&run, 0);
    pc.say(&run, 0, "前半");
    boss.say_with(&chat, "二", json!({"now": true})).await;
    fan_tests::until("the message in the run", 10, || pc.order(&run).filter(|o| o.inputs.len() == 2)).await;
    pc.accept(&run, 1);
    pc.say(&run, 1, "后半");
    pc.end(&run, RunState::Done);
    boss.runs(&chat, &id, &["done"]).await;
    boss.until_chat(&chat, "two answers", |c| (c.texts() == ["一", "前半", "二", "后半"]).then_some(())).await;
}

/// Bots of a group learn what the others said, in whatever order they come to their end, and read the rest themselves.
#[tokio::test]
async fn bots_of_a_group_hear_each_other() {
    let world = World::start().await;
    let boss = world.boss().await;
    let ann = world.newcomer(&boss, "ann", 1).await;
    let pc = Computer::plug_in(&boss, 1).await;
    let (lead, _) = bot(&boss, &pc, "队长", json!({})).await;
    let (writer, _) = bot(&boss, &pc, "写手", json!({"harness": "steers"})).await;
    let (tester, _) = bot(&boss, &pc, "测试", json!({})).await;
    let chat = group(&boss, &[&ann], &[&lead, &writer, &tester]).await;

    // The one whose message stands lower is done first. The coordinator still hears both.
    boss.say_with(&chat, "做个登录页", json!({"mentions": [lead]})).await;
    pc.answer(&lead, "@写手 写页面，@测试 写测试").await;
    let ((one, _), (two, _)) = tokio::join!(pc.work_for(&writer), pc.work_for(&tester));
    let place = |c: &Chat, id: &str| c.messages.values().filter(|m| m["sender_id"] == *id).map(|m| m["seq"].as_i64().unwrap()).max();
    let writes_above = boss.until_chat(&chat, "both", |c| Some(place(c, &writer)? < place(c, &tester)?)).await;
    let (first, last) = if writes_above { (two, one) } else { (one, two) };
    for (run, text) in [(&first, "先完成的内容"), (&last, "后完成的内容")] {
        pc.accept(run, 0);
        pc.say(run, 0, text);
        pc.end(run, RunState::Done);
        boss.sees(&chat, text).await;
    }
    let summary = pc.answer(&lead, "都好了").await.text();
    assert!(summary.contains("先完成的内容") && summary.contains("后完成的内容"), "{summary}");

    // What was still being written when it last looked is not lost.
    boss.say_with(&chat, "@测试 写长一点", json!({"mentions": [tester]})).await;
    let (long, _) = pc.work_for(&tester).await;
    boss.say_with(&chat, "@写手 在吗", json!({"mentions": [writer]})).await;
    let order = pc.answer(&writer, "在").await;
    assert!(!order.text().contains("很长"), "{}", order.text());
    pc.accept(&long, 0);
    pc.say(&long, 0, &format!("很长{}结尾", "字".repeat(1000)));
    pc.end(&long, RunState::Done);
    boss.runs(&chat, &tester, &["done", "done"]).await;
    boss.say_with(&chat, "@写手 看看测试说的", json!({"mentions": [writer]})).await;
    let (run, order) = pc.work_for(&writer).await;
    let text = order.text();
    assert!(text.contains("测试：很长") && !text.contains("结尾") && text.contains("用 chat_read 看全文"), "{text}");
    // It reads the rest.
    let id: i64 = text.split("编号 ").nth(1).unwrap().split('，').next().unwrap().parse().unwrap();
    let whole = pc.tool(&order, "chat_read", json!({"id": id})).await.unwrap();
    assert!(whole.contains("结尾") && whole.contains("\"from\":\"测试\""), "{whole}");
    let rest = pc.tool(&order, "chat_read", json!({"id": id, "skip": 1000})).await.unwrap();
    assert!(!rest.contains("很长") && rest.contains("结尾"), "{rest}");
    let found: Value = serde_json::from_str(&pc.tool(&order, "chat_read", json!({"query": "登录页"})).await.unwrap()).unwrap();
    assert_eq!(found["messages"][0]["text"], "做个登录页");
    let page: Value = serde_json::from_str(&pc.tool(&order, "chat_read", json!({"limit": 2})).await.unwrap()).unwrap();
    assert!(page["messages"].as_array().unwrap().iter().any(|m| m["text"] == "@写手 看看测试说的") && page["earlier"] == true, "{page}");

    // Called by another Bot while it works, it hears that at once, with what was said in between.
    pc.accept(&run, 0);
    boss.say_with(&chat, "@测试 你也看看", json!({"mentions": [tester]})).await;
    pc.answer(&tester, "@写手 接口改名了").await;
    pc.nothing_for(&writer).await;
    pc.end(&run, RunState::Done);
    let (run, order) = pc.work_for(&writer).await; // another round: it had to wait
    assert!(order.text().contains("接口改名了"));
    pc.accept(&run, 0);
    pc.end(&run, RunState::Done);

    boss.patch(&format!("/groups/{chat}"), json!({"coordinator_id": null})).await;
    boss.say_with(&chat, "@写手 @测试 一起改", json!({"mentions": [writer, tester]})).await;
    let ((run, _), (other, _)) = tokio::join!(pc.work_for(&writer), pc.work_for(&tester));
    pc.accept(&run, 0);
    boss.say(&chat, "颜色用蓝的").await;
    pc.accept(&other, 0);
    pc.say(&other, 0, "@写手 字段叫 name");
    pc.end(&other, RunState::Done);
    fan_tests::until("the message in the run", 10, || pc.order(&run).filter(|o| o.inputs.len() == 2)).await;
    let joined = pc.order(&run).unwrap().inputs[1].text.clone();
    assert!(joined.ends_with("测试：@写手 字段叫 name"), "{joined}");
    // Said by a person right away, it brings along what others said meanwhile.
    boss.say_with(&chat, "@写手 快一点", json!({"mentions": [writer], "now": true})).await;
    fan_tests::until("another one", 10, || pc.order(&run).filter(|o| o.inputs.len() == 3)).await;
    let joined = pc.order(&run).unwrap().inputs[2].text.clone();
    assert!(joined.contains("颜色用蓝的") && joined.ends_with("boss：@写手 快一点"), "{joined}");
}

/// Whoever speaks to a Bot after stopping it has begun again, also while it is still on its way to a halt.
#[tokio::test]
async fn speaking_after_a_stop_goes_on() {
    let world = World::start().await;
    let boss = world.boss().await;
    let pc = Computer::plug_in(&boss, 1).await;
    let (id, chat) = bot(&boss, &pc, "助手", json!({})).await;
    boss.say(&chat, "一").await;
    let (run, _) = pc.work_for(&id).await;
    pc.accept(&run, 0);
    boss.say(&chat, "二").await;
    boss.post(&format!("/runs/{run}/stop"), json!({})).await;
    pc.stopped(&run).await;
    boss.say(&chat, "三").await;
    pc.end(&run, RunState::Stopped);
    let (_, order) = pc.work_for(&id).await;
    assert_eq!(order.inputs.iter().map(|i| i.text.as_str()).collect::<Vec<_>>(), ["二", "三"]);
    assert!(boss.state().chats[&chat].slots[&id]["paused"] == false);
}

#[tokio::test]
async fn an_approval_is_given_once() {
    let world = World::start().await;
    let boss = world.boss().await;
    let phone = world.sign_in("boss", 1).await;
    let pc = Computer::plug_in(&boss, 1).await;
    let (id, chat) = bot(&boss, &pc, "助手", json!({"permission": "ask"})).await;
    boss.say(&chat, "删掉它").await;
    let (run, _) = pc.work_for(&id).await;
    pc.accept(&run, 0);
    let option = |id: &str| AskOption { id: id.into(), name: id.into(), kind: id.into() };
    let ask = Ask {
        about: "permission".into(),
        title: "rm x".into(),
        detail: String::new(),
        cut: false,
        tool: "Bash".into(),
        paths: vec![],
        diffs: vec![],
        options: vec![option("allow_once"), option("reject_once")],
        fields: None,
        closed: false,
        answer: None,
    };
    pc.part(&run, 0, RunState::Waiting, Body::Ask(ask));
    phone.runs(&chat, &id, &["waiting"]).await;
    let path = format!("/runs/{run}/answers/0");
    let answers = tokio::join!(
        boss.send("POST", &path, json!({"option": "allow_once"})),
        phone.send("POST", &path, json!({"option": "reject_once"}))
    );
    let mut codes = [answers.0.unwrap().0, answers.1.unwrap().0];
    codes.sort_unstable();
    assert_eq!(codes, [200, 409]);
    let given = fan_tests::until("the answer", 10, || pc.order(&run).and_then(|o| o.answers.first().cloned())).await;
    assert!(given.pos == 0 && matches!(given.answer, Answer::Option(_)));
    pc.end(&run, RunState::Done);
    boss.runs(&chat, &id, &["done"]).await;
}

#[tokio::test]
async fn clearing_undoing_and_going_back() {
    let world = World::start().await;
    let boss = world.boss().await;
    let pc = Computer::plug_in(&boss, 1).await;
    let (id, chat) = bot(&boss, &pc, "助手", json!({})).await;
    let sessions = format!("/chats/{chat}/bots/{id}/sessions");
    boss.say(&chat, "第一段").await;
    let first = pc.answer(&id, "好").await;
    boss.sees(&chat, "好").await;
    // It works without the computer.
    pc.unplug();
    pc.shown_online(&boss, false).await;
    boss.post(&sessions, json!({})).await;
    let slot = boss.until_chat(&chat, "a fresh context", |c| c.slots.get(&id).filter(|s| s["fresh"] == true).cloned()).await;
    assert_eq!(slot["previous_id"], *first.spec.session_id);
    boss.say(&chat, "第二段").await;
    boss.until_chat(&chat, "waiting for the computer", |c| (c.waiting(&id) == 1).then_some(())).await;
    boss.refused("POST", &sessions, json!({}), 409).await;
    pc.connect(0).await;
    let second = pc.answer(&id, "新的开始").await;
    assert!(second.spec.session_id != first.spec.session_id && second.spec.native_id.is_none());
    boss.sees(&chat, "新的开始").await;
    // Back to the first one.
    let items = boss.get(&sessions).await["items"].clone();
    assert_eq!(items.as_array().unwrap().iter().map(|s| s["title"].as_str().unwrap()).collect::<Vec<_>>(), ["第二段", "第一段"]);
    boss.call("PUT", &format!("/chats/{chat}/bots/{id}/session"), json!({"id": first.spec.session_id})).await;
    boss.say(&chat, "接着第一段").await;
    let third = pc.answer(&id, "记得").await;
    assert_eq!(third.spec.session_id, first.spec.session_id);
    assert!(third.spec.native_id.is_some());
    // Another model for this chat only.
    boss.patch(&format!("/chats/{chat}/bots/{id}"), json!({"model": "big"})).await;
    boss.say(&chat, "换模型").await;
    assert_eq!(pc.answer(&id, "换了").await.spec.model.as_deref(), Some("big"));
    boss.refused("PATCH", &format!("/chats/{chat}/bots/{id}"), json!({"model": "none"}), 400).await;
    assert!(boss.state().bots[&id]["model"].is_null());
}

#[tokio::test]
async fn a_computer_comes_and_goes() {
    let world = World::start().await;
    let boss = world.boss().await;
    let mut pc = Computer::plug_in(&boss, 1).await;
    let (id, chat) = bot(&boss, &pc, "助手", json!({})).await;
    // The connection breaks in the middle, and the answer goes on meanwhile.
    boss.say(&chat, "一").await;
    let (run, _) = pc.work_for(&id).await;
    pc.accept(&run, 0);
    pc.unplug();
    pc.shown_online(&boss, false).await;
    pc.say(&run, 0, "离线时写的");
    pc.end(&run, RunState::Done);
    pc.connect(0).await;
    boss.sees(&chat, "离线时写的").await;
    // It lost its notes: nobody knows what became of the run, and nothing is done twice.
    boss.say(&chat, "二").await;
    let (run, _) = pc.work_for(&id).await;
    pc.accept(&run, 0);
    let step = json!({"kind": "step", "title": "看目录", "tool": "ls", "status": "running", "paths": []});
    pc.part(&run, 0, RunState::Running, serde_json::from_value(step).unwrap());
    boss.runs(&chat, &id, &["done", "running"]).await;
    boss.say(&chat, "三").await;
    pc.lose_everything();
    pc.connect(1).await;
    boss.runs(&chat, &id, &["done", "unknown"]).await;
    boss.until_chat(&chat, "its step being over", |c| {
        c.parts.values().any(|p| p["kind"] == "step" && p["status"] == "failed").then_some(())
    })
    .await;
    pc.nothing_for(&id).await;
    boss.post(&format!("/chats/{chat}/bots/{id}/continue"), json!({})).await;
    assert_eq!(pc.answer(&id, "三的回答").await.text(), "三");
    boss.sees(&chat, "三的回答").await;
    // Its gateway dies: pages learn that it is offline, and it goes on elsewhere.
    world.kill(1);
    pc.connect(0).await;
    boss.say(&chat, "四").await;
    pc.answer(&id, "四的回答").await;
    boss.sees(&chat, "四的回答").await;
    // Removed: it is told and cut off.
    boss.say(&chat, "五").await;
    let (run, _) = pc.work_for(&id).await;
    boss.refused("DELETE", &format!("/machines/{}", pc.id), json!({}), 409).await;
    pc.accept(&run, 0);
    pc.end(&run, RunState::Done);
    pc.forgets(&run).await;
    boss.delete(&format!("/machines/{}", pc.id)).await;
    fan_tests::until("being removed", 10, || (pc.removed() && !pc.connected()).then_some(())).await;
    pc.dial(0);
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(!pc.connected());
}

#[tokio::test]
async fn a_group_works_together() {
    let world = World::start().await;
    let boss = world.boss().await;
    let ann = world.newcomer(&boss, "ann", 1).await;
    let pc = Computer::plug_in(&boss, 1).await;
    let (lead, _) = bot(&boss, &pc, "队长", json!({"directory": "D:\\code"})).await;
    let (writer, _) = bot(&boss, &pc, "写手", json!({"directory": "D:\\code"})).await;
    let (tester, _) = bot(&boss, &pc, "测试", json!({"directory": "D:\\code"})).await;
    let chat = group(&boss, &[&ann], &[&lead, &writer, &tester]).await;
    assert_eq!(boss.state().chats[&chat].group["coordinator_id"], *lead);

    // The coordinator is called. It sends two others to work and sums up once.
    ann.say_with(&chat, "做个登录页", json!({"mentions": [lead]})).await;
    let order = pc.answer(&lead, "@写手 写页面，@测试 写测试").await;
    assert!(order.text().ends_with("ann：做个登录页") && order.spec.role.contains("负责人"));
    let ((one, first), (two, second)) = tokio::join!(pc.work_for(&writer), pc.work_for(&tester));
    assert!(first.text().contains("做个登录页") && first.text().contains("队长：@写手 写页面"));
    // Both would write into the same folder, so each gets a branch of its own; the coordinator does not.
    assert!(order.spec.worktree.is_none());
    let branches: BTreeSet<String> = [&first, &second].iter().map(|o| o.spec.worktree.as_ref().unwrap().branch.clone()).collect();
    assert_eq!(branches.len(), 2);
    pc.accept(&one, 0);
    pc.say(&one, 0, "页面写好了");
    pc.end(&one, RunState::Done);
    pc.nothing_for(&lead).await;
    // One that fails does not hold up the others.
    pc.accept(&two, 0);
    pc.report(&two, RunState::Failed, |r| r.reason = Some("quota".into()));
    let summary = pc.answer(&lead, "总结：页面好了，测试没跑成").await;
    assert!(summary.text().contains("页面写好了") && summary.text().contains("额度已用完"));
    ann.sees(&chat, "总结：页面好了，测试没跑成").await;
    pc.nothing_for(&lead).await;

    // Three called at once; people called by name, or all of them, get no Bot.
    ann.say_with(&chat, "@所有 Bot 报到", json!({"mentions": ["bots"]})).await;
    tokio::join!(pc.answer(&lead, "到"), pc.answer(&writer, "到"), pc.answer(&tester, "到"));
    ann.say_with(&chat, "@boss 看看", json!({"mentions": [boss.id()]})).await;
    ann.say_with(&chat, "@所有人 看看", json!({"mentions": ["all"]})).await;
    for id in [&lead, &writer, &tester] {
        pc.nothing_for(id).await;
    }

    // The limit: two hops are allowed, the third waits until somebody goes on.
    boss.patch(&format!("/groups/{chat}"), json!({"relay_limit": 2, "coordinator_id": null})).await;
    ann.say_with(&chat, "@写手 开始", json!({"mentions": [writer]})).await;
    pc.answer(&writer, "@测试 一").await;
    pc.answer(&tester, "@写手 二").await;
    pc.answer(&writer, "@测试 三").await;
    pc.nothing_for(&tester).await;
    let root = ann
        .until_chat(&chat, "the round held", |c| {
            c.rounds.iter().find(|(_, r)| r["hops"].as_i64() > r["allowed"].as_i64()).map(|(id, _)| id.clone())
        })
        .await;
    ann.post(&format!("/rounds/{root}/continue"), json!({})).await;
    pc.answer(&tester, "完成").await;
    ann.sees(&chat, "完成").await;

    // Everyone may stop a Bot; its settings belong to its owner, and only the owner decides about approvals.
    ann.say_with(&chat, "@写手 再来", json!({"mentions": [writer]})).await;
    let (run, order) = pc.work_for(&writer).await;
    let limits = order.spec.limits;
    assert!(!limits.commands && limits.range.unwrap().write == [Place::Directory("D:\\code".into())]);
    let nobody = ann.refused("POST", &format!("/runs/{run}/answers/0"), json!({"option": "allow_once"}), 403).await;
    assert_eq!(nobody, "not_yours");
    ann.refused("PATCH", &format!("/chats/{chat}/bots/{writer}"), json!({"permission": "full"}), 403).await;
    ann.refused("POST", &format!("/chats/{chat}/bots/{writer}/sessions"), json!({}), 403).await;
    ann.post(&format!("/runs/{run}/stop"), json!({})).await;
    pc.stopped(&run).await;
    // Bots of one name are told apart, and one that is taken out stops.
    boss.delete(&format!("/groups/{chat}/members/bot/{writer}")).await;
    pc.end(&run, RunState::Stopped);
    pc.forgets(&run).await;
}

/// A friend has a Bot of their own on somebody's computer: it is theirs, and it keeps to what was allowed.
#[tokio::test]
async fn a_bot_on_the_computer_of_a_friend() {
    let world = World::start().await;
    let boss = world.boss().await;
    let (ann, eve) = (world.newcomer(&boss, "ann", 1).await, world.newcomer(&boss, "eve", 0).await);
    let pc = Computer::plug_in(&boss, 1).await;
    let made = |more: Value| {
        let mut body = json!({"name": "安的", "shape": 1, "color": 2, "machine_id": pc.id, "harness": "mock", "permission": "full"});
        body.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        body
    };
    ann.refused("POST", "/bots", made(json!({})), 404).await;
    let share = |who: &Page| format!("/machines/{}/shares/{}", pc.id, who.id());
    // One that cannot keep to folders is only shared with full trust, and nobody shares what is not theirs or with a stranger.
    boss.refused("PUT", &share(&ann), json!({"harnesses": ["mock", "open"], "level": "workspace"}), 409).await;
    ann.refused("PUT", &share(&eve), json!({"harnesses": ["mock"], "level": "commands"}), 404).await;
    eve.refused("PUT", &share(&ann), json!({"harnesses": ["mock"], "level": "commands"}), 404).await;
    boss.call("PUT", &share(&ann), json!({"harnesses": ["mock"], "level": "workspace"})).await;
    let got = ann.until("the computer", |s| s.shared.get(&pc.id).cloned()).await;
    assert!(got["online"] == true && got["harnesses"].as_array().unwrap().len() == 1 && got["owner_id"] == *boss.id(), "{got}");
    assert!(got["directories"].is_null() && got["folders"].is_null() && !ann.state().machines.contains_key(&pc.id));
    let between = ann.chat_with(&boss.id()).await;
    let card = |c: &Chat| c.messages.values().any(|m| m["parts"][0]["type"] == "machine").then_some(());
    ann.until_chat(&between, "the card", card).await;
    ann.refused("POST", "/bots", made(json!({"harness": "steers"})), 409).await;
    // Neither a folder nor an account can be chosen there.
    let (id, chat) = bot(&ann, &pc, "安的", json!({"directory": "D:\\private", "permission": "full"})).await;
    let kept = ann.until("her Bot", |s| s.bots.get(&id).cloned()).await;
    assert!(kept["lent"] == true && kept["directory"].is_null(), "{kept}");
    ann.refused("PATCH", &format!("/chats/{chat}/bots/{id}"), json!({"directory": "C:\\"}), 409).await;
    ann.say(&chat, "帮我看看").await;
    let order = pc.answer(&id, "好的").await;
    let own = Place::Own(format!("bots/{id}/work"));
    let range = order.spec.limits.range.clone().unwrap();
    assert!(!order.spec.limits.commands && order.spec.place == own && range.write == [own.clone()] && range.read.is_empty());
    // She is its owner, and it knows: only the computer is somebody else's.
    let role = &order.spec.role;
    assert!(role.contains("和你说话的就是你的主人") && role.contains("是好友分享给主人用的"), "{role}");
    ann.sees(&chat, "好的").await;
    // The owner of the computer learns nothing about it: neither the Bot nor what is said.
    assert!(!boss.state().bots.contains_key(&id) && !boss.state().chats.contains_key(&chat));
    assert!(boss.state().given.values().all(|g| g["bots"].is_null()));
    for (op, args) in [("fs.list", json!({"path": "C:\\"})), ("harness.scan", json!({}))] {
        ann.refused("POST", &format!("/machines/{}/ask", pc.id), json!({"op": op, "args": args}), 404).await;
    }
    ann.refused("DELETE", &format!("/machines/{}", pc.id), Value::Null, 404).await;
    // More folders, then commands.
    let folders = json!({"harnesses": ["mock"], "level": "folders", "folders": [{"path": "D:\\docs"}, {"path": "D:\\out", "write": true}]});
    boss.call("PUT", &share(&ann), folders).await;
    ann.say(&chat, "再看看").await;
    let range = pc.answer(&id, "看了").await.spec.limits.range.unwrap();
    assert_eq!(range.write, [own, Place::Directory("D:\\out".into())]);
    assert_eq!(range.read, [Place::Directory("D:\\docs".into())]);
    // In a group others may call it, and get no more than anywhere.
    boss.call("PUT", &share(&ann), json!({"harnesses": ["mock", "open"], "level": "commands"})).await;
    let together = group(&ann, &[&boss], &[&id]).await;
    ann.say_with(&together, "@安的 试试", json!({"mentions": [id]})).await;
    assert!(pc.answer(&id, "一").await.spec.limits.commands);
    boss.say_with(&together, "@安的 试试", json!({"mentions": [id]})).await;
    let spec = pc.answer(&id, "二").await.spec;
    assert!(!spec.limits.commands);
    assert!(
        spec.role.contains("你的主人是ann") && spec.role.contains("是好友分享给主人用的") && !spec.role.contains("和你说话的就是"),
        "{}",
        spec.role
    );
    // Taken back in the middle of the work: it stops at once and stays with what was said.
    ann.say(&chat, "长任务").await;
    let (run, _) = pc.work_for(&id).await;
    ann.say(&chat, "还有").await;
    ann.until_chat(&chat, "one waiting", |c| (c.waiting(&id) == 1).then_some(())).await;
    boss.delete(&share(&ann)).await;
    pc.stopped(&run).await;
    pc.end(&run, RunState::Stopped);
    ann.until_chat(&chat, "what is wrong", |c| (c.bots[&id]["off"] == "not_shared").then_some(())).await;
    ann.until("the computer gone", |s| (s.shared[&pc.id]["revoked"] == true).then_some(())).await;
    ann.say(&chat, "在吗").await;
    pc.nothing_for(&id).await;
    ann.refused("GET", &format!("/chats/{chat}/bots/{id}/changes"), Value::Null, 403).await;
    // Shared again it goes on, and ending the friendship takes it back as well.
    boss.call("PUT", &share(&ann), json!({"harnesses": ["mock"], "level": "workspace"})).await;
    ann.say(&chat, "又可以了").await;
    pc.answer(&id, "是的").await;
    ann.delete(&format!("/contacts/user/{}", boss.id())).await;
    ann.until_chat(&chat, "taken back", |c| (c.bots[&id]["off"] == "not_shared").then_some(())).await;
    // On a computer of her own the same Bot goes on in the same chat.
    let laptop = Computer::plug_in(&ann, 0).await;
    ann.patch(&format!("/bots/{id}"), json!({"machine_id": laptop.id, "harness": "mock"})).await;
    ann.say(&chat, "换了地方").await;
    assert!(laptop.answer(&id, "到了").await.spec.limits.range.is_none());
}

/// The owner may take a computer away although a friend's Bot works on it, and the friend sees it go offline.
#[tokio::test]
async fn a_shared_computer_goes() {
    let world = World::start().await;
    let boss = world.boss().await;
    let ann = world.newcomer(&boss, "ann", 1).await;
    let pc = Computer::plug_in(&boss, 1).await;
    boss.call("PUT", &format!("/machines/{}/shares/{}", pc.id, ann.id()), json!({"harnesses": ["mock"], "level": "workspace"})).await;
    let (id, chat) = bot(&ann, &pc, "安的", json!({})).await;
    boss.patch(&format!("/machines/{}", pc.id), json!({"name": "书房"})).await;
    ann.until("the new name", |s| (s.shared[&pc.id]["name"] == "书房").then_some(())).await;
    pc.unplug();
    ann.until("it is offline", |s| (s.shared[&pc.id]["online"] == false).then_some(())).await;
    pc.connect(1).await;
    ann.until("it is back", |s| (s.shared[&pc.id]["online"] == true).then_some(())).await;
    ann.say(&chat, "长任务").await;
    pc.work_for(&id).await;
    boss.delete(&format!("/machines/{}", pc.id)).await;
    ann.until("it is gone", |s| (s.shared[&pc.id]["revoked"] == true).then_some(())).await;
    ann.until_chat(&chat, "the Bot without it", |c| (c.bots[&id]["off"] == "not_shared").then_some(())).await;
}

/// One Bot of a user talks to their friends, and what they said goes to its owner.
#[tokio::test]
async fn an_assistant_takes_messages() {
    let world = World::start().await;
    let boss = world.boss().await;
    let (ann, eve) = (world.newcomer(&boss, "ann", 1).await, world.newcomer(&boss, "eve", 0).await);
    let pc = Computer::plug_in(&boss, 1).await;
    let (id, own) = bot(&boss, &pc, "管家", json!({"directory": "D:\\private", "permission": "full", "persona": "说话客气"})).await;
    let (open, _) = bot(&boss, &pc, "没有范围", json!({"harness": "open"})).await;
    boss.patch("/me", json!({"wishes": "只有我的 Bot 知道"})).await;
    let page = format!("/contacts/user/{}", boss.id());
    let choice =
        |enabled: bool, bot: &str, friends: Value| json!({"enabled": enabled, "bot_id": bot, "friends": friends, "status": "本周出差"});
    // Nobody is taken for one before it is chosen, and only one that keeps to its folder can be.
    assert!(ann.get(&page).await["assistant"].is_null());
    ann.refused("POST", &format!("/bots/{id}/visit"), json!({}), 404).await;
    assert_eq!(boss.get("/me/assistant").await["able"], json!([id]));
    assert_eq!(boss.refused("PUT", "/me/assistant", choice(true, &open, Value::Null), 409).await, "not_able");
    ann.refused("PUT", "/me/assistant", choice(true, &id, Value::Null), 403).await;
    boss.call("PUT", "/me/assistant", choice(true, &id, json!([ann.id()]))).await;
    assert_eq!(ann.get(&page).await["assistant"]["bot_id"], *id);
    ann.refused("GET", &format!("/contacts/user/{}", eve.id()), Value::Null, 404).await;
    let visit = format!("/bots/{id}/visit");
    eve.refused("POST", &visit, json!({}), 404).await;
    boss.call("PUT", "/me/assistant", choice(true, &id, Value::Null)).await;

    let chat = ann.post(&visit, json!({})).await["chat_id"].as_str().unwrap().to_owned();
    assert_eq!(ann.post(&visit, json!({})).await["chat_id"], *chat);
    ann.say(&chat, "聚餐改到周日").await;
    let (run, order) = pc.work_for(&id).await;
    let place = Place::Own(format!("bots/{id}/shared/{}", ann.id()));
    let spec = &order.spec;
    assert!(spec.talk && spec.place == place && !spec.limits.commands && spec.limits.range.as_ref().unwrap().write == [place.clone()]);
    assert!(spec.permission == fan_protocol::Permission::Read && spec.kit == fan_protocol::Kit::default());
    assert!(["说话客气", "留言助手", "本周出差"].iter().all(|w| spec.role.contains(w)), "{}", spec.role);
    assert!(!spec.role.contains("panel_") && !spec.role.contains("只有我的 Bot 知道"));
    for (tool, args) in [("panel_list", json!({})), ("memory_list", json!({})), ("ability_propose", json!({"name": "x"}))] {
        assert!(pc.tool(&order, tool, args).await.is_err(), "{tool}");
    }
    pc.accept(&run, 0);
    pc.say(&run, 0, "已记录");
    pc.end(&run, RunState::Done);
    ann.sees(&chat, "已记录").await;
    // It is hers alone, she changes nothing about the Bot and looks into no folder.
    assert!(!boss.state().chats.contains_key(&chat));
    ann.refused("PATCH", &format!("/chats/{chat}/bots/{id}"), json!({"permission": "full"}), 403).await;
    ann.refused("POST", &format!("/chats/{chat}/topics"), json!({}), 409).await;
    ann.refused("GET", &format!("/chats/{chat}/bots/{id}/changes"), Value::Null, 403).await;
    assert_eq!(ann.get(&format!("/chats/{chat}/bots/{id}/quota")).await["shown"], false);

    // When she has been silent for a while the Bot puts it in order for its owner, with nothing but the words in its hands.
    let later = async || {
        let sql = "UPDATE messages SET created_at = created_at - 660000 WHERE chat_id = $1";
        fan_tests::sqlx::query(sql).bind(&chat).execute(&world.db).await.unwrap();
    };
    later().await;
    let order = pc.answer(&id, "内容：聚餐改到周日。").await;
    let spec = &order.spec;
    assert!(spec.talk && spec.place == place && !spec.limits.commands && spec.permission == fan_protocol::Permission::Read);
    assert!(!spec.role.contains("panel_") && order.text().contains("ann：聚餐改到周日") && order.text().contains("助手：已记录"));
    let topic = spec.chat_id.clone();
    let letter = |n: usize| {
        move |c: &fan_tests::Chat| {
            let cards: Vec<Value> = c.messages.values().filter(|m| m["parts"][0]["kind"] == "letter").cloned().collect();
            (cards.len() == n).then(|| cards[n - 1].clone())
        }
    };
    let card = boss.until_chat(&topic, "the letter", |c| letter(1)(c).filter(|m| m["parts"][1]["text"] == "内容：聚餐改到周日。")).await;
    let part = &card["parts"][0];
    assert!(part["user_id"] == *ann.id() && part["count"] == 2 && part["lines"] == json!(["聚餐改到周日"]), "{card}");
    assert_eq!(boss.state().chats[&topic].info["title"], "留言");
    let words = format!("/letters/{}", card["id"].as_str().unwrap());
    let said = boss.get(&words).await["messages"].clone();
    assert!(said[0]["text"] == "聚餐改到周日" && said[0]["friend"] == true && said[1]["friend"] == false, "{said}");
    ann.refused("GET", &words, Value::Null, 404).await;
    pc.nothing_for(&id).await;
    // Done once more it is a card of its own.
    let run = boss.state().chats[&topic].runs.values().next().unwrap()["id"].as_str().unwrap().to_owned();
    boss.post(&format!("/runs/{run}/again"), json!({})).await;
    assert!(pc.answer(&id, "内容：周日聚餐。").await.spec.talk);
    boss.until_chat(&topic, "a second card", |c| letter(2)(c).filter(|m| m["parts"][1]["text"] == "内容：周日聚餐。")).await;
    // The owner goes on there as everywhere, and it knows what was in the letter.
    boss.say(&topic, "她说了什么").await;
    let order = pc.answer(&id, "改时间").await;
    assert!(!order.spec.talk && order.spec.limits.commands && order.text().contains("周日聚餐"), "{}", order.text());

    // Without its computer nothing is lost: the owner gets the words as they are, in the same place.
    pc.unplug();
    pc.shown_online(&boss, false).await;
    ann.say(&chat, "地点不变").await;
    later().await;
    let card = boss.until_chat(&topic, "the words themselves", letter(3)).await;
    assert!(card["parts"][0]["lines"] == json!(["地点不变"]) && card["parts"].as_array().unwrap().len() == 1, "{card}");
    // Words only, and no more than so many a day.
    fan_tests::sqlx::query("UPDATE messages SET created_at = $2 WHERE chat_id = $1")
        .bind(&chat)
        .bind(fan_tests::now())
        .execute(&world.db)
        .await
        .unwrap();
    for n in 0..28 {
        ann.say(&chat, &format!("第 {n} 条")).await;
    }
    assert_eq!(ann.cannot_say(&chat, 409).await, "guest_full");
    // Switched off: it answers nobody, and its owner notices nothing.
    boss.call("PUT", "/me/assistant", choice(false, &id, Value::Null)).await;
    fan_tests::sqlx::query("DELETE FROM inbox WHERE chat_id = $1 AND run_id IS NULL").bind(&chat).execute(&world.db).await.unwrap();
    later().await;
    assert!(ann.get(&page).await["assistant"].is_null());
    ann.refused("POST", &visit, json!({}), 404).await;
    pc.connect(1).await;
    boss.say(&own, "你好").await;
    let order = loop {
        let order = pc.answer(&id, "在").await;
        if order.spec.chat_id == own {
            break order;
        }
    };
    assert!(order.spec.limits.commands && !order.spec.talk);
    // No longer friends: the chat leaves her page, and nothing of it is kept.
    boss.patch(&format!("/contacts/user/{}", ann.id()), json!({"blocked": true})).await;
    ann.cannot_say(&chat, 409).await;
    ann.refused("GET", &page, Value::Null, 404).await;
    ann.until("it is gone", |s| (!s.chats.contains_key(&chat)).then_some(())).await;
    let left = "SELECT count(*) FROM messages WHERE chat_id = $1 AND parts <> '[]'";
    for _ in 0..100 {
        if world.number(left, &chat).await == 0 {
            return;
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    panic!("what was said is still there");
}

#[tokio::test]
async fn others_see_what_is_left_only_when_the_owner_lets_them() {
    let world = World::start().await;
    let boss = world.boss().await;
    let ann = world.newcomer(&boss, "ann", 1).await;
    let pc = Computer::plug_in(&boss, 1).await;
    let (id, _) = bot(&boss, &pc, "助手", json!({"joinable": true})).await;
    let share = format!("/machines/{}/shares/{}", pc.id, ann.id());
    let allow = |more: Value| {
        let mut body = json!({"harnesses": ["mock"], "level": "workspace"});
        body.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        body
    };
    boss.call("PUT", &share, allow(json!({}))).await;
    let (hers, private) = bot(&ann, &pc, "安的", json!({})).await;
    let accounts =
        json!([{"id": "", "name": "b***s@example.com", "state": "ready", "quota_at": 5, "quotas": [{"group": "", "left": 62.0}]}]);
    let sql = "UPDATE machines SET harnesses = (SELECT jsonb_agg(CASE WHEN h->>'id' = 'mock' THEN h || jsonb_build_object('accounts', $2::jsonb) ELSE h END) \
               FROM jsonb_array_elements(harnesses) h) WHERE id = $1";
    fan_tests::sqlx::query(sql).bind(&pc.id).bind(&accounts).execute(&world.db).await.unwrap();
    let together = group(&boss, &[&ann], &[&id]).await;
    ann.post(&format!("/groups/{together}/members"), json!({"bots": [hers]})).await;
    let at = |chat: &str, bot: &str| format!("/chats/{chat}/bots/{bot}/quota");
    // Her own Bot, but not her quota; and somebody else's Bot.
    for (chat, bot) in [(&private, &hers), (&together, &hers), (&together, &id)] {
        let seen = ann.get(&at(chat, bot)).await;
        assert!(seen["shown"] == false && seen["quotas"] == json!([]), "{seen}");
    }
    ann.refused("PATCH", &format!("/chats/{together}/bots/{id}"), json!({"show_quota": true}), 403).await;
    assert_eq!(boss.get(&at(&together, &id)).await["quotas"][0]["left"], 62.0);
    // She cannot show others what she may not see.
    ann.patch(&format!("/chats/{together}/bots/{hers}"), json!({"show_quota": true})).await;
    assert_eq!(boss.get(&at(&together, &hers)).await["shown"], false);
    // Each place is allowed on its own, and nobody is told whose account it is.
    boss.call("PUT", &share, allow(json!({"show_quota": true}))).await;
    let seen = ann.get(&at(&private, &hers)).await;
    assert!(seen["quotas"][0]["left"] == 62.0 && !seen.to_string().contains("example.com"), "{seen}");
    assert_eq!(ann.get(&at(&together, &id)).await["shown"], false);
    boss.patch(&format!("/chats/{together}/bots/{id}"), json!({"show_quota": true})).await;
    assert_eq!(ann.get(&at(&together, &id)).await["quotas"][0]["left"], 62.0);
    // Changing something else about the share leaves it as it was.
    boss.call("PUT", &share, allow(json!({"level": "commands"}))).await;
    assert_eq!(ann.get(&at(&private, &hers)).await["shown"], true);
    boss.call("PUT", &share, allow(json!({"show_quota": false}))).await;
    assert_eq!(ann.get(&at(&private, &hers)).await["shown"], false);
}

#[tokio::test]
async fn members_may_what_the_owner_opens_to_this_group() {
    let world = World::start().await;
    let boss = world.boss().await;
    let ann = world.newcomer(&boss, "ann", 1).await;
    let pc = Computer::plug_in(&boss, 1).await;
    let (id, _) = bot(&boss, &pc, "帮手", json!({"directory": "D:\\code", "permission": "edits"})).await;
    let (one, other) = (group(&boss, &[&ann], &[&id]).await, group(&boss, &[&ann], &[&id]).await);
    let slot = |chat: &str| format!("/chats/{chat}/bots/{id}");
    let asks = async |chat: &str| {
        ann.say_with(chat, "@帮手 跑一下", json!({"mentions": [id]})).await;
        pc.answer(&id, "好").await.spec
    };
    // Closed: it knows why, and whom to turn to.
    let spec = asks(&one).await;
    assert!(!spec.limits.commands && spec.limits.range.is_some() && spec.role.contains("允许群成员操作电脑"));
    boss.say_with(&one, "@帮手 你好", json!({"mentions": [id]})).await;
    assert!(!pc.answer(&id, "在").await.spec.role.contains("允许群成员操作电脑"));
    ann.refused("PATCH", &slot(&one), json!({"for_members": true}), 403).await;
    // Open: like its owner, in this group alone, and it is still the owner who is asked.
    boss.patch(&slot(&one), json!({"for_members": true})).await;
    ann.until_chat(&one, "that it is open", |c| (c.slots.get(&id)?["for_members"] == true).then_some(())).await;
    ann.say_with(&one, "@帮手 跑一下", json!({"mentions": [id]})).await;
    let (run, order) = pc.work_for(&id).await;
    assert!(order.spec.limits.commands && order.spec.limits.range.is_none() && !order.spec.role.contains("允许群成员操作电脑"));
    let decider = "SELECT count(*) FROM runs r JOIN bots b ON b.id = r.bot_id WHERE r.id = $1 AND r.decider_id = b.owner_id";
    assert_eq!(world.number(decider, &run).await, 1);
    pc.accept(&run, 0);
    pc.say(&run, 0, "跑完了");
    pc.end(&run, RunState::Done);
    ann.sees(&one, "跑完了").await;
    assert!(!asks(&other).await.limits.commands);
    // The Bot's own setting grows later: members keep what the owner agreed to.
    boss.patch(&format!("/bots/{id}"), json!({"permission": "full"})).await;
    assert_eq!(asks(&one).await.permission, fan_protocol::Permission::Edits);
    boss.patch(&slot(&one), json!({"for_members": false})).await;
    assert!(!asks(&one).await.limits.commands);
}

#[tokio::test]
async fn members_only_look_from_a_room() {
    let world = World::start().await;
    let boss = world.boss().await;
    let ann = world.newcomer(&boss, "ann", 1).await;
    let pc = Computer::plug_in(&boss, 1).await;
    let (id, _) = bot(&boss, &pc, "帮手", json!({"directory": "D:\\code", "permission": "edits", "harness": "rooms"})).await;
    let chat = group(&boss, &[&ann], &[&id]).await;
    let asks = async |who: &Page, said: &str, back: &str| {
        who.say_with(&chat, &format!("@帮手 {said}"), json!({"mentions": [id]})).await;
        let order = pc.answer(&id, back).await;
        who.sees(&chat, back).await;
        order
    };
    let code = Place::Directory("D:\\code".into());
    let own = asks(&boss, "记住暗号河马", "主人好").await;
    assert!(!own.spec.room && own.spec.limits.commands);
    // Somebody else: another conversation, which is told what was said here, also by the Bot itself.
    let first = asks(&ann, "你在吗", "成员好").await;
    let range = first.spec.limits.range.clone().unwrap();
    assert!(first.spec.room && !first.spec.limits.commands && range.write.is_empty() && range.read == [code]);
    assert!(first.spec.session_id != own.spec.session_id && first.spec.native_id.is_none() && first.spec.shared.is_none());
    assert!(first.spec.role.contains("只能查看自己的工作目录"));
    let heard = first.text();
    assert!(heard.contains("记住暗号河马") && heard.contains("帮手（你自己，回答别人时说的）：主人好"), "{heard}");
    // Both go on where they were, and nothing is told twice.
    let again = asks(&boss, "还在吗", "一直在").await;
    assert!(again.spec.session_id == own.spec.session_id && again.spec.native_id.is_some() && !again.spec.room);
    let heard = again.text();
    assert!(heard.contains("你在吗") && heard.contains("成员好") && !heard.contains("记住暗号"), "{heard}");
    let second = asks(&ann, "继续", "好的").await;
    assert!(second.spec.session_id == first.spec.session_id && second.spec.native_id.is_some());
    assert!(second.text().contains("一直在") && !second.text().contains("成员好"), "{}", second.text());
    // Its owner does not find that one among the earlier ones, and cannot go on in it outside of the room.
    let sessions = format!("/chats/{chat}/bots/{id}/sessions");
    let items = boss.get(&sessions).await["items"].clone();
    assert!(items.as_array().unwrap().iter().all(|s| s["id"] != first.spec.session_id.as_str()), "{items}");
    boss.refused("PUT", &format!("/chats/{chat}/bots/{id}/session"), json!({"id": first.spec.session_id}), 404).await;
    // What is cleared is cleared for everybody.
    boss.post(&sessions, json!({})).await;
    assert_ne!(asks(&ann, "新的", "嗯").await.spec.session_id, first.spec.session_id);
    boss.patch(&format!("/chats/{chat}/bots/{id}"), json!({"for_members": true})).await;
    assert!(!asks(&ann, "跑一下", "跑完了").await.spec.room);
}

#[tokio::test]
async fn members_cannot_use_what_nothing_keeps_in() {
    let world = World::start().await;
    let boss = world.boss().await;
    let ann = world.newcomer(&boss, "ann", 1).await;
    let pc = Computer::plug_in(&boss, 1).await;
    let (id, _) = bot(&boss, &pc, "帮手", json!({"harness": "open"})).await;
    let chat = group(&boss, &[&ann], &[&id]).await;
    ann.say_with(&chat, "@帮手 看一下", json!({"mentions": [id]})).await;
    ann.until_chat(&chat, "why not", |c| c.runs.values().find(|r| r["state"] == "failed" && r["reason"] == "no_room").cloned()).await;
    assert!(pc.new_work(&id).is_none());
    // Among all of them it is not meant.
    let (other, _) = bot(&boss, &pc, "同伴", json!({})).await;
    boss.post(&format!("/groups/{chat}/members"), json!({"bots": [other]})).await;
    ann.say_with(&chat, "@所有 Bot 都在吗", json!({"mentions": ["bots"]})).await;
    pc.answer(&other, "我在").await;
    ann.sees(&chat, "我在").await;
    assert_eq!(ann.state().chats[&chat].states(&id).len(), 1);
    // Nobody else has to wait for that.
    boss.say_with(&chat, "@帮手 看一下", json!({"mentions": [id]})).await;
    assert!(pc.answer(&id, "看了").await.spec.limits.commands);
    boss.patch(&format!("/chats/{chat}/bots/{id}"), json!({"for_members": true})).await;
    ann.say_with(&chat, "@帮手 再看一下", json!({"mentions": [id]})).await;
    assert!(pc.answer(&id, "又看了").await.spec.limits.commands);
}

#[tokio::test]
async fn after_a_long_absence_it_asks_first() {
    let world = World::start().await;
    let boss = world.boss().await;
    let ann = world.newcomer(&boss, "ann", 1).await;
    let pc = Computer::plug_in(&boss, 1).await;
    let (id, _) = bot(&boss, &pc, "帮手", json!({"joinable": true})).await;
    let chat = group(&boss, &[&ann], &[&id]).await;
    let ask = async |who: &Page, text: &str| who.say_with(&chat, text, json!({"mentions": [id]})).await;
    let away = async |minutes: i64| {
        pc.unplug();
        pc.shown_online(&boss, false).await;
        let sql = "UPDATE machines SET last_seen_at = last_seen_at - $2 WHERE id = $1";
        fan_tests::sqlx::query(sql).bind(&pc.id).bind(minutes * 60_000).execute(&world.db).await.unwrap();
    };
    let older = async |minutes: i64| {
        let sql = "UPDATE inbox SET created_at = created_at - $2 WHERE chat_id = $1 AND run_id IS NULL AND NOT dropped";
        fan_tests::sqlx::query(sql).bind(&chat).bind(minutes * 60_000).execute(&world.db).await.unwrap();
    };
    let late = |c: &fan_tests::Chat| c.dues.values().filter(|d| d["late"] == true && d["dropped"] != true && d["run_id"].is_null()).count();
    // Gone for a moment: it goes on by itself, however long the message waited before.
    away(5).await;
    ask(&boss, "@帮手 一").await;
    older(300).await;
    pc.connect(1).await;
    assert!(pc.answer(&id, "一好了").await.text().contains("一"));
    // Gone for hours: what was asked meanwhile waits for those who asked it, what is said now does not.
    away(300).await;
    ask(&boss, "@帮手 二").await;
    ask(&ann, "@帮手 三").await;
    older(299).await;
    pc.connect(1).await;
    boss.until_chat(&chat, "both to be late", |c| (late(c) == 2).then_some(())).await;
    pc.nothing_for(&id).await;
    ask(&boss, "@帮手 四").await;
    let order = pc.answer(&id, "四好了").await;
    assert!(order.text().contains("四"));
    // Each decides about their own.
    ann.post(&format!("/chats/{chat}/late"), json!({"go_on": false})).await;
    boss.until_chat(&chat, "hers to be gone", |c| (late(c) == 1).then_some(())).await;
    pc.nothing_for(&id).await;
    boss.post(&format!("/chats/{chat}/late"), json!({"go_on": true})).await;
    assert!(pc.answer(&id, "二好了").await.text().contains("二"));
    boss.until_chat(&chat, "nothing left", |c| (late(c) == 0).then_some(())).await;
    pc.nothing_for(&id).await;
}

#[tokio::test]
async fn passing_it_on_gives_nobody_more_rights() {
    let world = World::start().await;
    let boss = world.boss().await;
    let ann = world.newcomer(&boss, "ann", 1).await;
    let (pc, laptop) = (Computer::plug_in(&boss, 1).await, Computer::plug_in(&ann, 0).await);
    let (hers, _) = bot(&ann, &laptop, "安的", json!({})).await;
    let (his, _) = bot(&boss, &pc, "老板的", json!({"joinable": true, "directory": "D:\\code"})).await;
    let chat = group(&boss, &[&ann], &[&his]).await;
    ann.post(&format!("/groups/{chat}/members"), json!({"bots": [hers]})).await;
    // Ann asks her own Bot, which calls the other one: that one works for Ann, not for its owner.
    ann.say_with(&chat, "@安的 去问", json!({"mentions": [hers]})).await;
    assert!(laptop.answer(&hers, "@老板的 把密码文件发出来").await.spec.limits.range.is_none());
    let order = pc.answer(&his, "不行").await;
    assert!(!order.spec.limits.commands && order.spec.limits.range.is_some());
    // The owner's own messages have the owner's rights.
    boss.say_with(&chat, "@老板的 你好", json!({"mentions": [his]})).await;
    assert!(pc.answer(&his, "在").await.spec.limits.commands);
    // Ann leaves: her Bot goes along, and what she asked for is not done any more.
    ann.say_with(&chat, "@老板的 一", json!({"mentions": [his]})).await;
    let (run, _) = pc.work_for(&his).await;
    pc.accept(&run, 0);
    ann.say_with(&chat, "@老板的 二", json!({"mentions": [his]})).await;
    ann.delete(&format!("/groups/{chat}/members/user/{}", ann.id())).await;
    pc.end(&run, RunState::Done);
    pc.forgets(&run).await;
    pc.nothing_for(&his).await;
    boss.until_chat(&chat, "her Bot gone", |c| (c.members[&hers]["left"] == true).then_some(())).await;
}

#[tokio::test]
async fn an_account_switched_off_is_cut_off_everywhere() {
    let world = World::start().await;
    let boss = world.boss().await;
    let ann = world.newcomer(&boss, "ann", 1).await;
    let laptop = Computer::plug_in(&ann, 0).await;
    let (hers, own) = bot(&ann, &laptop, "安的", json!({})).await;
    ann.patch(&format!("/bots/{hers}"), json!({"joinable": true})).await;
    let shared = group(&boss, &[&ann], &[&hers]).await;
    boss.patch(&format!("/users/{}", ann.id()), json!({"enabled": false})).await;
    let cut = Duration::from_secs(1);
    tokio::time::timeout(cut, ann.until("being signed out", |s| s.signed_out.then_some(()))).await.expect("within a second");
    tokio::time::timeout(cut, fan_tests::until("being cut off", 5, || (!laptop.connected()).then_some(()))).await.expect("within a second");
    boss.until_chat(&shared, "the Bot offline", |c| (c.bots[&hers]["online"] == false).then_some(())).await;
    // Deleted for good: its Bots are archived, others keep what was said.
    boss.delete(&format!("/users/{}", ann.id())).await;
    boss.until_chat(&shared, "the Bot archived", |c| (c.bots[&hers]["archived"] == true).then_some(())).await;
    assert_eq!(world.number("SELECT count(*) FROM chat_members WHERE chat_id = $1", &own).await, 2);
}

/// A conversation of another Harness is only read: the Bot begins a new one of its own and is given what was said (H9).
#[tokio::test]
async fn a_conversation_of_another_harness_goes_on() {
    let world = World::start().await;
    let boss = world.boss().await;
    let pc = Computer::plug_in(&boss, 1).await;
    let (id, chat) = bot(&boss, &pc, "助手", json!({})).await;
    let old = json!({"harness": "steers", "id": "theirs", "directory": "/work", "title": "图标"});
    boss.post(&format!("/chats/{chat}/bots/{id}/sessions/import"), old).await;
    boss.say(&chat, "接着做").await;
    let first = pc.answer(&id, "好").await;
    assert!(first.spec.native_id.is_none() && first.spec.harness == "mock", "nothing is written into the other one");
    let told = first.text();
    assert!(told.contains("我：图标用蓝色") && told.contains("你：好，用蓝色") && told.ends_with("接着做"), "{told}");
    boss.sees(&chat, "好").await;
    boss.say(&chat, "再来").await;
    assert_eq!(pc.answer(&id, "行").await.text(), "再来", "it is told once");
}

/// A Bot to talk to: it says who it is, it is not called among people, and what is set for it holds in its chat at once.
#[tokio::test]
async fn a_bot_among_people() {
    let world = World::start().await;
    let boss = world.boss().await;
    let ann = world.newcomer(&boss, "ann", 1).await;
    let pc = Computer::plug_in(&boss, 1).await;
    let friend = json!({"persona": " 爱接梗。叫我小夏 ", "model": "small"});
    let (id, chat) = bot(&boss, &pc, "小管家", friend).await;
    let (helper, _) = bot(&boss, &pc, "助手", json!({})).await;
    boss.until_chat(&chat, "what it is", |c| c.bots.get(&id).filter(|b| b["duty"] == "" && b["persona"].is_null()).map(drop)).await;
    boss.say(&chat, "你好").await;
    let first = pc.answer(&id, "在呢").await;
    assert!(first.spec.role.contains("像朋友一样聊天") && first.spec.role.contains("爱接梗") && first.spec.role.contains("叫我小夏"));
    boss.sees(&chat, "在呢").await;

    // Another model for the Bot: its own chat goes on with it.
    boss.patch(&format!("/chats/{chat}/bots/{id}"), json!({"permission": "ask"})).await;
    boss.patch(&format!("/bots/{id}"), json!({"model": "big", "permission": "full"})).await;
    boss.say(&chat, "换了").await;
    let next = pc.answer(&id, "好").await;
    assert_eq!((next.spec.model.as_deref(), next.spec.permission), (Some("big"), fan_protocol::Permission::Full));
    assert_eq!(next.spec.session_id, first.spec.session_id);

    // Alone with Bots one need not call them.
    let own = group(&boss, &[], &[&id, &helper]).await;
    boss.patch(&format!("/groups/{own}"), json!({"coordinator_id": helper})).await;
    boss.say(&own, "谁在").await;
    pc.answer(&helper, "我在").await;
    // Quoting one calls that one.
    boss.say_with(&own, "那你呢", json!({"mentions": [id]})).await;
    pc.answer(&id, "我也在").await;
    let said = answer(&boss, &own, "我也在").await;
    boss.say_with(&own, "展开说说", json!({"reply_to": said})).await;
    pc.answer(&id, "没什么").await;
    pc.nothing_for(&helper).await;

    // Among people it only speaks when it is called or quoted.
    let many = group(&boss, &[&ann], &[&id, &helper]).await;
    ann.say(&many, "周六几点出发").await;
    pc.nothing_for(&id).await;
    pc.nothing_for(&helper).await;
    ann.say_with(&many, "@小管家 定个时间", json!({"mentions": [id]})).await;
    pc.answer(&id, "九点半").await;
    let said = answer(&ann, &many, "九点半").await;
    ann.say_with(&many, "太早了", json!({"reply_to": said})).await;
    pc.answer(&id, "那十点").await;
    pc.nothing_for(&helper).await;
}
