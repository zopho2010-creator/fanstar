//! Several topics with one Bot: each a chat of its own, with the plugins and the settings of the first one.
use fan_protocol::{Place, RunState};
use fan_tests::{Computer, Page, Value, World, json};

async fn bot(owner: &Page, computer: &Computer, more: Value) -> (String, String) {
    let mut body = json!({"name": "开发助手", "shape": 1, "color": 2, "machine_id": computer.id, "harness": "mock", "permission": "edits"});
    body.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    let made = owner.post("/bots", body).await;
    let chat = made["chat_id"].as_str().unwrap().to_owned();
    owner.until_chat(&chat, "the chat with the Bot", |_| Some(())).await;
    (made["id"].as_str().unwrap().to_owned(), chat)
}
async fn topic(page: &Page, chat: &str, from: Option<&str>) -> String {
    let id = page.post(&format!("/chats/{chat}/topics"), json!({"message_id": from})).await["id"].as_str().unwrap().to_owned();
    page.until_chat(&id, "the topic", |c| (c.slots.len() == 1).then_some(())).await;
    id
}
async fn message(page: &Page, chat: &str, said: &str) -> String {
    let find =
        |c: &fan_tests::Chat| c.messages.values().find(|m| m["parts"][0]["text"] == said).map(|m| m["id"].as_str().unwrap().to_owned());
    page.until_chat(chat, said, find).await
}
async fn title(page: &Page, chat: &str, title: &str) {
    page.until_chat(chat, title, |c| (c.info["title"] == title).then_some(())).await;
}

#[tokio::test]
async fn topics_go_on_at_the_same_time() {
    let world = World::start().await;
    let boss = world.boss().await;
    let pc = Computer::plug_in(&boss, 1).await;
    let (id, home) = bot(&boss, &pc, json!({"directory": "D:\\code"})).await;
    let first = topic(&boss, &home, None).await;
    assert_eq!(boss.until_chat(&first, "its parent", |c| Some(c.info["parent_id"].clone())).await, json!(home));
    // Nothing was said in it, so it is still the new one, and goes on as in the one it is opened from now.
    boss.patch(&format!("/chats/{home}/bots/{id}"), json!({"model": "big"})).await;
    assert_eq!(topic(&boss, &home, None).await, first);
    boss.until_chat(&first, "the model", |c| (c.slots[&id]["model"] == "big").then_some(())).await;
    boss.say(&home, "主聊天的事").await;
    boss.say(&first, "修复登录超时。改成 10 秒").await;
    title(&boss, &first, "修复登录超时").await;
    boss.say(&first, "后来说的不改名字").await;
    let second = topic(&boss, &first, None).await; // out of a topic it is one of the same Bot
    boss.say(&second, "整理接口文档").await;
    let mut seen = Vec::new();
    for _ in 0..3 {
        let (run, order) = pc.work_for(&id).await;
        seen.push((order.spec.chat_id.clone(), run, order));
    }
    let of = |chat: &str| seen.iter().find(|(c, ..)| c == chat).unwrap();
    let (_, main_run, main) = of(&home);
    assert!(main.spec.worktree.is_none() && main.text() == "主聊天的事");
    let branches: Vec<_> = [&first, &second].iter().map(|c| of(c).2.spec.worktree.clone().unwrap().branch).collect();
    assert_ne!(branches[0], branches[1]);
    assert!(seen.iter().all(|(_, _, o)| o.spec.place == Place::Directory("D:\\code".into())));
    assert!(!of(&second).2.text().contains("登录"));
    pc.accept(main_run, 0);
    pc.say(main_run, 0, "主聊天做完了");
    pc.end(main_run, RunState::Done);
    boss.sees(&home, "主聊天做完了").await;
    // A person who starts the same chat again gets the first one, and search finds topics by their name.
    assert_eq!(boss.post("/chats", json!({"bot_id": id})).await["id"], json!(home));
    let found = boss.post("/search", json!({"kind": "names", "text": "接口"})).await;
    assert_eq!((&found["items"][0]["kind"], &found["items"][0]["chat_id"]), (&json!("topic"), &json!(second)));
    assert_eq!(boss.post("/search", json!({"kind": "names", "text": "开发"})).await["items"].as_array().unwrap().len(), 1);
    // What was said is found in all topics of a Bot at once, or in one of them.
    let said = async |topics: bool| {
        let found = boss.post("/search", json!({"text": "登录超时", "chat_id": home, "topics": topics})).await;
        found["items"].as_array().unwrap().iter().map(|hit| hit["chat_id"].as_str().unwrap().to_owned()).collect::<Vec<_>>()
    };
    assert!(said(false).await.is_empty());
    assert_eq!(said(true).await, std::slice::from_ref(&first));
    // What is chosen for the Bot holds in all of them.
    boss.patch(&format!("/chats/{home}/bots/{id}"), json!({"permission": "read"})).await;
    for chat in [&home, &first, &second] {
        boss.until_chat(chat, "the permission", |c| (c.slots[&id]["permission"] == "read").then_some(())).await;
    }
    // Deleting one stops it and leaves the others alone.
    boss.patch(&format!("/chats/{second}"), json!({"title": "  接口  文档 "})).await;
    title(&boss, &second, "接口 文档").await;
    // The first chat is one among them: it can have a name, and is deleted like the others while the Bot stays where it is.
    boss.patch(&format!("/chats/{home}"), json!({"title": "以前聊的", "pinned": true})).await;
    title(&boss, &home, "以前聊的").await;
    boss.delete(&format!("/chats/{home}")).await;
    boss.until_chat(&home, "no name", |c| c.info["title"].is_null().then_some(())).await;
    boss.until("it is empty and pinned", |s| {
        let pref = &s.prefs[&home];
        (pref["hidden_before_seq"].as_i64() > Some(0) && pref["pinned"] == true && pref["gone"] == false).then_some(())
    })
    .await;
    assert_eq!(boss.post("/chats", json!({"bot_id": id})).await["id"], json!(home));
    boss.say(&home, "重新来过").await;
    let (_, anew) = pc.work_for(&id).await;
    assert!(anew.spec.chat_id == home && !anew.text().contains("主聊天的事"));
    title(&boss, &home, "重新来过").await;
    boss.delete(&format!("/chats/{first}")).await;
    let gone = &of(&first).1;
    pc.stopped(gone).await;
    pc.end(gone, RunState::Stopped);
    pc.forgets(gone).await;
    boss.cannot_say(&first, 404).await;
    boss.until("it is gone", |s| (s.prefs[&first]["gone"] == true).then_some(())).await;
    boss.say(&second, "接着做").await;
}

/// What was brought from the computer stays in its folder. A topic begun from there is a new one, and is where the Bot works.
#[tokio::test]
async fn a_new_topic_is_in_the_folder_of_the_bot() {
    let world = World::start().await;
    let boss = world.boss().await;
    let pc = Computer::plug_in(&boss, 1).await;
    let (id, home) = bot(&boss, &pc, json!({"directory": "D:\\code"})).await;
    let body = json!({"harness": "mock", "account": null, "id": "native-1", "directory": "D:\\old", "title": "以前的", "topic": true});
    let brought = boss.post(&format!("/chats/{home}/bots/{id}/sessions/import"), body).await["chat_id"].as_str().unwrap().to_owned();
    boss.until_chat(&brought, "its folder", |c| (c.slots[&id]["directory"] == "D:\\old").then_some(())).await;

    let fresh = topic(&boss, &brought, None).await;
    boss.say(&fresh, "新的事").await;
    let order = pc.answer(&id, "好").await;
    assert_eq!((order.spec.chat_id.as_str(), &order.spec.place), (fresh.as_str(), &Place::Directory("D:\\code".into())));

    // A branch goes on with what was said there, so it stays there.
    boss.say(&brought, "接着做").await;
    assert_eq!(pc.answer(&id, "好").await.spec.place, Place::Directory("D:\\old".into()));
    let said = message(&boss, &brought, "接着做").await;
    let branch = topic(&boss, &brought, Some(&said)).await;
    boss.say(&branch, "换个做法").await;
    assert_eq!(pc.answer(&id, "好").await.spec.place, Place::Directory("D:\\old".into()));
}

#[tokio::test]
async fn what_is_passed_on_arrives_with_the_word_behind_it() {
    let world = World::start().await;
    let boss = world.boss().await;
    let pc = Computer::plug_in(&boss, 1).await;
    let ((id, home), (_, other)) = (bot(&boss, &pc, json!({})).await, bot(&boss, &pc, json!({"name": "审查员"})).await);
    boss.say(&other, "周六去植物园。带上水").await;
    let said = message(&boss, &other, "周六去植物园。带上水").await;
    boss.say(&home, "先聊两句").await;
    pc.answer(&id, "好").await;
    boss.sees(&home, "好").await;
    // One turn with both, however often it is sent, and the topic is called after what is to be done.
    let new = topic(&boss, &home, None).await;
    let forward = json!({"client_id": "f1", "messages": [said], "chats": [new], "note": "帮我列个清单"});
    for _ in 0..2 {
        boss.post("/messages/forward", forward.clone()).await;
    }
    title(&boss, &new, "帮我列个清单").await;
    let order = pc.answer(&id, "列好了").await;
    assert_eq!(order.text(), "周六去植物园。带上水\n---\n帮我列个清单");
    boss.sees(&new, "列好了").await;
    pc.nothing_for(&id).await;
    // Without a word it is called after what was passed on.
    let bare = topic(&boss, &home, None).await;
    boss.post("/messages/forward", json!({"client_id": "f2", "messages": [said], "chats": [bare]})).await;
    title(&boss, &bare, "周六去植物园").await;
    pc.answer(&id, "好的").await;
    // Several are one message here too; the Bot reads all of it and who said what.
    let (mine, its) = (message(&boss, &home, "先聊两句").await, message(&boss, &home, "好").await);
    let many = topic(&boss, &home, None).await;
    boss.post("/messages/forward", json!({"client_id": "f4", "messages": [its, mine], "chats": [many]})).await;
    let order = pc.answer(&id, "看到了").await;
    let (me, about) = (boss.name(), format!("{}和开发助手的聊天记录", boss.name()));
    assert_eq!(order.text(), format!("[聊天记录] {about}，共 2 条：\n{me}：先聊两句\n开发助手：好\n（聊天记录到这里为止）"));
    title(&boss, &many, &about).await;
    boss.refused(
        "POST",
        "/messages/forward",
        json!({"client_id": "f3", "messages": [said], "chats": [bare], "note": "长".repeat(8001)}),
        422,
    )
    .await;
}
#[tokio::test]
async fn the_model_names_a_topic_once() {
    let world = World::start().await;
    let boss = world.boss().await;
    let pc = Computer::plug_in(&boss, 1).await;
    let (id, home) = bot(&boss, &pc, json!({})).await;
    let names = async |chat: &str, said: &str, name: &str| {
        boss.say(chat, said).await;
        let (run, _) = pc.work_for(&id).await;
        pc.accept(&run, 0);
        pc.report(&run, RunState::Running, |r| r.title = Some(name.into()));
        pc.say(&run, 0, &format!("答：{said}"));
        pc.end(&run, RunState::Done);
        boss.sees(chat, &format!("答：{said}")).await;
    };
    let first = topic(&boss, &home, None).await;
    names(&first, "帮我看看登录为什么总是超时", "修复 登录超时").await;
    title(&boss, &first, "修复 登录超时").await;
    names(&first, "再写个说明", "别的名字").await;
    title(&boss, &first, "修复 登录超时").await;
    // What somebody wrote stays.
    let second = topic(&boss, &home, None).await;
    boss.say(&second, "整理文档").await;
    boss.patch(&format!("/chats/{second}"), json!({"title": "我起的"})).await;
    let (run, _) = pc.work_for(&id).await;
    pc.report(&run, RunState::Running, |r| r.title = Some("模型起的".into()));
    pc.end(&run, RunState::Done);
    names(&second, "继续", "模型起的").await;
    title(&boss, &second, "我起的").await;
    // The first chat is a topic like the others.
    boss.say(&home, "旧手机换新的，买哪款好。预算三千").await;
    title(&boss, &home, "旧手机换新的，买哪款好").await;
    pc.answer(&id, "看看这几款").await;
    boss.sees(&home, "看看这几款").await;
    names(&home, "拍照好一点的", "三千元手机选购").await;
    title(&boss, &home, "三千元手机选购").await;
}

#[tokio::test]
async fn a_branch_knows_what_was_said_before() {
    let world = World::start().await;
    let boss = world.boss().await;
    let pc = Computer::plug_in(&boss, 1).await;
    let (id, home) = bot(&boss, &pc, json!({})).await;
    boss.refused("POST", &format!("/chats/{home}/topics"), json!({"message_id": "m_nothing"}), 404).await;
    boss.say(&home, "两种做法有什么好处").await;
    pc.answer(&id, "方案一改动小").await;
    let answer = message(&boss, &home, "方案一改动小").await;
    boss.say(&home, "之后说的").await;
    pc.answer(&id, "之后答的").await;
    boss.sees(&home, "之后答的").await;
    let branch = topic(&boss, &home, Some(&answer)).await;
    let event = boss.until_chat(&branch, "where it came from", |c| c.messages.values().next().map(|m| m["parts"][0].clone())).await;
    assert_eq!((&event["event"], &event["text"]), (&json!("branched"), &json!("两种做法有什么好处")));
    boss.until("nothing is unread", |s| (s.prefs[&branch]["read_seq"] == 1).then_some(())).await;
    boss.say(&branch, "那就按方案一做").await;
    let order = pc.answer(&id, "好的，照做").await;
    let text = order.text();
    assert!(
        text.contains("我：两种做法有什么好处\n你：方案一改动小") && text.ends_with("那就按方案一做") && !text.contains("之后"),
        "{text}"
    );
    assert!(order.spec.native_id.is_none());
    boss.say(&branch, "继续").await;
    assert_eq!(pc.answer(&id, "继续了").await.text(), "继续"); // told once
    // A branch of a branch knows both.
    let last = message(&boss, &branch, "好的，照做").await;
    let deeper = topic(&boss, &branch, Some(&last)).await;
    let from = boss.until_chat(&deeper, "its first line", |c| c.messages.values().next().map(|m| m["parts"][0]["text"].clone())).await;
    assert_eq!(from, "那就按方案一做");
    boss.say(&deeper, "换个颜色").await;
    let text = pc.answer(&id, "换了").await.text();
    assert!(text.contains("你：方案一改动小\n我：那就按方案一做\n你：好的，照做"), "{text}");
    // The first chat goes on where it was.
    boss.say(&home, "还在吗").await;
    assert_eq!(pc.answer(&id, "在").await.text(), "还在吗");
}

#[tokio::test]
async fn topics_share_the_plugins() {
    let world = World::start().await;
    let boss = world.boss().await;
    let pc = Computer::plug_in(&boss, 1).await;
    let (id, home) = bot(&boss, &pc, json!({})).await;
    let todo = boss.until_chat(&home, "待办", |c| c.placed("待办").map(|p| p["id"].as_str().unwrap().to_owned())).await;
    let topic = topic(&boss, &home, None).await;
    boss.say(&topic, "记一下买菜").await;
    let (run, order) = pc.work_for(&id).await;
    pc.accept(&run, 0);
    assert!(order.text().contains("待办") || order.text().ends_with("记一下买菜"));
    pc.tool(&order, "panel_write", json!({"component": "待办", "edits": [{"fields": {"title": "买菜"}}]})).await.unwrap();
    pc.say(&run, 0, "记下了");
    pc.end(&run, RunState::Done);
    let items = boss.get(&format!("/placements/{todo}/items")).await;
    assert_eq!(items["items"][0]["body"]["title"], "买菜");
    // What was changed is shown below the answer in the topic, and can be taken back there.
    let change = boss.until_chat(&topic, "the change", |c| c.changes.keys().next().cloned()).await;
    assert!(boss.until_chat(&home, "none here", |c| Some(c.changes.is_empty())).await);
    boss.post("/changes/undo", json!({"changes": [change]})).await;
    boss.until_chat(&topic, "taken back", |c| (c.changes[&change]["undone"] == true).then_some(())).await;
    // Put in from a topic it is there for all of them.
    boss.post(&format!("/chats/{topic}/components"), json!({"component_id": "c_plan"})).await;
    boss.until_chat(&home, "the new one", |c| c.placements.values().any(|p| p["component_id"] == "c_plan").then_some(())).await;
    // A task given to the Bot in a topic ends as it does elsewhere.
    boss.say(&topic, "你自己做这件事").await;
    let (run, order) = pc.work_for(&id).await;
    pc.accept(&run, 0);
    let edit = json!({"component": "待办", "edits": [{"fields": {"title": "写周报", "who": "开发助手", "state": "doing"}}]});
    pc.tool(&order, "panel_write", edit).await.unwrap();
    pc.say(&run, 0, "写好了");
    pc.end(&run, RunState::Done);
    boss.sees(&topic, "写好了").await;
    let items = boss.get(&format!("/placements/{todo}/items")).await;
    let done = items["items"].as_array().unwrap().iter().find(|i| i["body"]["title"] == "写周报").unwrap();
    assert_eq!(done["body"]["state"], "done");
    // What was said in a deleted topic is gone, not only hidden.
    boss.delete(&format!("/chats/{topic}")).await;
    assert_eq!(world.number("SELECT count(*) FROM messages WHERE chat_id = $1 AND parts <> '[]'", &topic).await, 0);
    // Everything also goes when the Bot does.
    let other = self::topic(&boss, &home, None).await;
    boss.delete(&format!("/bots/{id}")).await;
    boss.cannot_say(&other, 409).await;
}

/// Model, effort and when to compact belong to one topic; what was not chosen there follows the Bot.
#[tokio::test]
async fn each_topic_has_its_own_model() {
    let world = World::start().await;
    let boss = world.boss().await;
    let pc = Computer::plug_in(&boss, 1).await;
    let (id, home) = bot(&boss, &pc, json!({"model": "small"})).await;
    let first = topic(&boss, &home, None).await;
    let asked = async |chat: &str, said: &str| {
        boss.say(chat, said).await;
        let order = pc.answer(&id, &format!("答：{said}")).await;
        boss.sees(chat, &format!("答：{said}")).await;
        (order.spec.model.unwrap(), order.spec.effort.unwrap_or_default())
    };
    boss.patch(&format!("/chats/{first}/bots/{id}"), json!({"model": "big", "effort": "high", "context_limit": 60_000})).await;
    assert_eq!(asked(&first, "一").await, ("big".into(), "high".into()));
    assert_eq!(asked(&home, "二").await.0, "small");
    // One opened from it goes on like that, one opened elsewhere does not.
    let second = topic(&boss, &first, None).await;
    boss.until_chat(&second, "when to compact", |c| (c.slots[&id]["context_limit"] == 60_000).then_some(())).await;
    assert_eq!(asked(&second, "三").await, ("big".into(), "high".into()));
    // The Bot itself: only those without a choice of their own change, also in the middle of a context.
    boss.patch(&format!("/chats/{home}/bots/{id}"), json!({"effort": "high"})).await;
    boss.patch(&format!("/chats/{second}/bots/{id}"), json!({"model": null, "effort": null})).await;
    boss.patch(&format!("/bots/{id}"), json!({"effort": "low"})).await;
    assert_eq!(asked(&first, "四").await, ("big".into(), "high".into()));
    assert_eq!(asked(&second, "五").await, ("small".into(), "low".into()));
    assert_eq!(asked(&home, "六").await, ("small".into(), "high".into()));
    for wrong in [json!({"context_limit": 10_000}), json!({"context_limit": -1}), json!({"compact_at": 99})] {
        boss.refused("PATCH", &format!("/chats/{home}/bots/{id}"), wrong.clone(), 422).await;
        boss.refused("PATCH", &format!("/bots/{id}"), wrong, 422).await;
    }
}

/// It is made shorter where it was chosen, the chat says so, and what somebody did by hand can be taken back.
#[tokio::test]
async fn a_context_is_compacted_when_chosen() {
    let world = World::start().await;
    let boss = world.boss().await;
    let pc = Computer::plug_in(&boss, 1).await;
    let (id, home) = bot(&boss, &pc, json!({"context_limit": 80_000})).await;
    let first = topic(&boss, &home, None).await;
    boss.patch(&format!("/chats/{first}/bots/{id}"), json!({"context_limit": 60_000})).await;
    let filled = async |chat: &str, said: &str, used: i64| {
        boss.say(chat, said).await;
        let (run, order) = pc.work_for(&id).await;
        pc.accept(&run, 0);
        pc.say(&run, 0, &format!("答：{said}"));
        pc.report(&run, RunState::Done, |r| r.usage = Some(json!({"used": used, "size": 100_000})));
        boss.sees(chat, &format!("答：{said}")).await;
        order.spec.session_id
    };
    let events = |chat: &str| {
        let messages = boss.state().chats[chat].messages.clone();
        messages.values().filter_map(|m| m["parts"][0]["event"].as_str().map(str::to_owned)).collect::<Vec<_>>()
    };
    for (chat, below, above) in [(&home, 79_000, 80_000), (&first, 59_000, 60_000)] {
        let one = filled(chat, "一", below).await;
        assert_eq!(filled(chat, "二", above).await, one);
        assert_ne!(filled(chat, "三", 10_000).await, one);
        assert_eq!(events(chat), ["compacted"]);
    }
    let path = format!("/chats/{home}/bots/{id}");
    let before = boss.state().chats[&home].slots[&id]["session_id"].clone();
    boss.post(&format!("{path}/compact"), json!({})).await;
    boss.until_chat(&home, "the way back", |c| (c.slots[&id]["previous_id"] == before).then_some(())).await;
    boss.call("PUT", &format!("{path}/session"), json!({"id": before})).await;
    assert_eq!(json!(filled(&home, "四", 10_000).await), before);
    assert_eq!(events(&home), ["compacted", "compacted", "compact_undone"]);
}

/// The limit is the one of the model used next, not of the one before; a number that does not fit there waits for a model it fits.
#[tokio::test]
async fn a_smaller_model_has_a_smaller_limit() {
    let world = World::start().await;
    let boss = world.boss().await;
    let pc = Computer::plug_in(&boss, 1).await;
    let (id, home) = bot(&boss, &pc, json!({"model": "big", "context_limit": 60_000})).await;
    let slot = format!("/chats/{home}/bots/{id}");
    let filled = async |said: &str, used: i64, size: i64| {
        boss.say(&home, said).await;
        let (run, order) = pc.work_for(&id).await;
        pc.accept(&run, 0);
        pc.say(&run, 0, &format!("答：{said}"));
        pc.report(&run, RunState::Done, |r| r.usage = Some(json!({"used": used, "size": size})));
        boss.sees(&home, &format!("答：{said}")).await;
        order.spec.session_id
    };
    // As full as can be, whatever the Bot has.
    boss.patch(&slot, json!({"context_limit": 0})).await;
    let one = filled("一", 70_000, 1_000_000).await;
    assert_eq!(filled("二", 70_000, 1_000_000).await, one);
    // The small one has told its limit once, in another topic.
    let other = topic(&boss, &home, None).await;
    boss.patch(&format!("/chats/{other}/bots/{id}"), json!({"model": "small"})).await;
    boss.say(&other, "小").await;
    let (run, _) = pc.work_for(&id).await;
    pc.accept(&run, 0);
    pc.say(&run, 0, "答：小");
    pc.report(&run, RunState::Done, |r| r.usage = Some(json!({"used": 10, "size": 64_000})));
    boss.sees(&other, "答：小").await;
    boss.patch(&slot, json!({"model": "small", "context_limit": 500_000})).await;
    let two = filled("三", 60_000, 64_000).await;
    assert_ne!(two, one);
    boss.until_chat(&home, "what it says", |c| (c.slots[&id]["context"]["model"] == "small").then_some(())).await;
    // Back at the big one the number holds, and then the one of the Bot.
    boss.patch(&slot, json!({"model": "big"})).await;
    assert_eq!(filled("四", 60_000, 1_000_000).await, two);
    boss.patch(&slot, json!({"context_limit": null})).await;
    assert_ne!(filled("五", 10, 1_000_000).await, two);
}

/// A program that only gives the total: the parts are estimated from what was said and done, and make up that total.
#[tokio::test]
async fn what_is_in_the_context_is_estimated_where_nobody_tells() {
    let world = World::start().await;
    let boss = world.boss().await;
    let pc = Computer::plug_in(&boss, 1).await;
    let (id, home) = bot(&boss, &pc, json!({"persona": "写代码"})).await;
    boss.say(&home, &"字".repeat(3000)).await;
    let (run, _) = pc.work_for(&id).await;
    pc.accept(&run, 0);
    pc.say(&run, 0, &"abcd".repeat(1000));
    pc.report(&run, RunState::Done, |r| r.usage = Some(json!({"used": 30_000, "size": 200_000})));
    boss.sees(&home, &"abcd".repeat(1000)).await;
    pc.unplug();
    let told = boss.get(&format!("/chats/{home}/bots/{id}/context")).await;
    let parts = told["parts"].as_array().unwrap();
    let of = |kind: &str| parts.iter().find(|p| p["kind"] == kind).map_or(0, |p| p["tokens"].as_i64().unwrap());
    assert!(told["exact"] == false && told["used"] == 30_000 && parts.iter().map(|p| p["tokens"].as_i64().unwrap()).sum::<i64>() == 30_000);
    assert!((4000..4400).contains(&of("talk")) && of("role") > 100 && of("other") > 20_000, "{told}");
}

/// A program that makes room by itself is told the size and left to do it. When it does so between two answers, the chat says so and
/// the page knows how much is left.
#[tokio::test]
async fn a_program_that_shortens_is_told_the_size() {
    let world = World::start().await;
    let boss = world.boss().await;
    let pc = Computer::plug_in(&boss, 1).await;
    let (id, home) = bot(&boss, &pc, json!({"harness": "shortens"})).await;
    let slot = format!("/chats/{home}/bots/{id}");
    let filled = async |said: &str, usage: Value| {
        boss.say(&home, said).await;
        let (run, order) = pc.work_for(&id).await;
        pc.accept(&run, 0);
        pc.say(&run, 0, &format!("答：{said}"));
        pc.report(&run, RunState::Done, |r| r.usage = Some(usage.clone()));
        boss.sees(&home, &format!("答：{said}")).await;
        order.spec
    };
    let events = || world.number("SELECT count(*) FROM messages WHERE chat_id = $1 AND parts->0->>'event' = 'compacted'", &home);
    let used = async |n: i64| boss.until_chat(&home, "how full it is", |c| (c.slots[&id]["context"]["used"] == n).then_some(())).await;
    let one = filled("一", json!({"used": 70_000, "size": 200_000})).await;
    assert_eq!(one.context_limit, None);
    boss.patch(&slot, json!({"context_limit": 60_000})).await;
    let two = filled("二", json!({"used": 40_000, "size": 200_000, "shortened": 1})).await;
    assert!(two.context_limit == Some(60_000) && two.session_id == one.session_id, "it makes room itself");
    used(40_000).await;
    assert_eq!(events().await, 0);

    // Between two answers. Told twice it is said once.
    let left = json!({"used": 9_000, "size": 200_000});
    for _ in 0..2 {
        pc.tell(&one.session_id, "shortened", &left).await.unwrap();
    }
    used(9_000).await;
    assert_eq!(events().await, 1);
    let line = boss.state().chats[&home].messages.values().map(|m| m["parts"][0].clone()).find(|p| p["event"] == "compacted");
    assert_eq!(line.map(|p| (p["before"].clone(), p["after"].clone())), Some((json!(40_000), json!(9_000))));
    boss.refused("POST", "/machine/shortened", left, 401).await;

    // An old version that does not keep to it.
    assert_eq!(filled("三", json!({"used": 95_000, "size": 200_000})).await.session_id, one.session_id);
    assert_ne!(filled("四", json!({"used": 10_000, "size": 200_000})).await.session_id, one.session_id);
    assert_eq!(events().await, 2);
    // Nothing chosen: only before the end of what the model can hold.
    boss.patch(&slot, json!({"context_limit": null})).await;
    let five = filled("五", json!({"used": 189_000, "size": 200_000})).await;
    let six = filled("六", json!({"used": 191_000, "size": 200_000})).await;
    let seven = filled("七", json!({"used": 1_000, "size": 200_000})).await;
    assert!(five.session_id == six.session_id && six.session_id != seven.session_id && six.context_limit.is_none());
}
