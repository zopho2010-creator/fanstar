//! What a Bot looks up by itself: files of its chat, what is left, other chats of its owner; and topics it begins.
use fan_protocol::RunState;
use fan_tests::{Chat, Computer, Order, Page, Value, World, json, sqlx};

async fn bot(owner: &Page, pc: &Computer, name: &str) -> (String, String) {
    let body = json!({"name": name, "shape": 1, "color": 2, "machine_id": pc.id, "harness": "mock", "permission": "edits"});
    let made = owner.post("/bots", body).await;
    let chat = made["chat_id"].as_str().unwrap().to_owned();
    owner.until_chat(&chat, "the chat with the Bot", |_| Some(())).await;
    (made["id"].as_str().unwrap().to_owned(), chat)
}
async fn group(owner: &Page, users: &[String], bots: &[&String]) -> String {
    let id = owner.post("/groups", json!({"title": "装修", "users": users, "bots": bots})).await["id"].as_str().unwrap().to_owned();
    owner.until_chat(&id, "the group", |c| (c.slots.len() == bots.len()).then_some(())).await;
    id
}
async fn send(page: &Page, chat: &str, name: &str, bytes: Vec<u8>) -> String {
    let url = format!("{}/api/files?chat_id={chat}&name={name}", page.world.url(page.i));
    let sent = page.http.post(url).header("content-type", "application/octet-stream").body(bytes).send().await.unwrap();
    let id = sent.json::<Value>().await.unwrap()["id"].as_str().unwrap().to_owned();
    page.say_with(chat, "", json!({"files": [id]})).await;
    id
}
async fn told(pc: &Computer, order: &Order, tool: &str, args: Value) -> Value {
    serde_json::from_str(&pc.tool(order, tool, args).await.unwrap()).unwrap()
}
fn done(pc: &Computer, run: &str) {
    pc.accept(run, 0);
    pc.say(run, 0, "好了");
    pc.end(run, RunState::Done);
}
fn names(files: &Value) -> Vec<&str> {
    files["files"].as_array().unwrap().iter().map(|f| f["name"].as_str().unwrap()).collect()
}

#[tokio::test]
async fn a_bot_reads_the_files_of_its_chat() {
    let world = World::start().await;
    let boss = world.boss().await;
    let ann = world.newcomer(&boss, "ann", 1).await;
    let pc = Computer::plug_in(&boss, 1).await;
    let (id, private) = bot(&boss, &pc, "助手").await;
    let chat = group(&boss, &[], &[&id]).await;
    let early = send(&boss, &chat, "early.txt", "加入之前的".into()).await;
    boss.post(&format!("/groups/{chat}/members"), json!({"users": [ann.id()], "bots": []})).await;
    ann.until_chat(&chat, "the group", |_| Some(())).await;
    let long = send(&ann, &chat, "Plan.md", format!("开头{}结尾", "长".repeat(40_000)).into()).await;
    let strange = send(&ann, &chat, "strange.pdf", b"%PDF-1.7 broken".to_vec()).await;
    let elsewhere = send(&boss, &private, "secret.txt", "私聊里的".into()).await;
    for run in pc.new_work(&id).into_iter() {
        done(&pc, &run.0);
    }

    ann.say_with(&chat, "@助手 看看计划", json!({"mentions": [id]})).await;
    let order = loop {
        let (run, order) = pc.work_for(&id).await;
        if order.spec.chat_id == chat {
            break order;
        }
        done(&pc, &run);
    };
    // Whoever asks came later: what was sent before is not told, nor what was sent elsewhere.
    let all = told(&pc, &order, "file_list", json!({})).await;
    assert_eq!(names(&all), ["strange.pdf", "Plan.md"], "{all}");
    assert_eq!(names(&told(&pc, &order, "file_list", json!({"query": "plan"})).await), ["Plan.md"]);
    let first = told(&pc, &order, "file_list", json!({"limit": 1})).await;
    assert!(first["earlier"] == true && names(&first) == ["strange.pdf"]);
    let before = json!({"before": first["files"][0]["message"]});
    assert_eq!(names(&told(&pc, &order, "file_list", before).await), ["Plan.md"]);
    let read = told(&pc, &order, "file_read", json!({"id": long})).await;
    assert!(read["text"].as_str().unwrap().starts_with("开头长") && read["more"].as_str().unwrap().contains("40000"), "{}", read["more"]);
    let rest = told(&pc, &order, "file_read", json!({"id": long, "skip": 40_000})).await;
    assert!(rest["text"].as_str().unwrap().ends_with("结尾") && rest["more"].is_null());
    assert!(pc.tool(&order, "file_read", json!({"id": strange})).await.unwrap_err().contains("无法读取"));
    for other in [&early, &elsewhere] {
        assert!(pc.tool(&order, "file_read", json!({"id": other})).await.unwrap_err().contains("没有这个文件"));
    }
}

#[tokio::test]
async fn other_chats_are_only_searched_alone_with_the_owner() {
    let world = World::start().await;
    let boss = world.boss().await;
    let ann = world.newcomer(&boss, "ann", 1).await;
    let pc = Computer::plug_in(&boss, 1).await;
    let (id, private) = bot(&boss, &pc, "助手").await;
    let chat = group(&boss, &[ann.id()], &[&id]).await;
    ann.until_chat(&chat, "the group", |_| Some(())).await;
    ann.say(&chat, "瓷砖报价 八千").await;
    boss.sees(&chat, "瓷砖报价 八千").await;
    let hers = world.newcomer(&boss, "eve", 0).await;
    let (_, not_his) = bot(&hers, &Computer::plug_in(&hers, 0).await, "别人的").await;
    hers.say(&not_his, "瓷砖报价 别人的").await;

    boss.say(&private, "上次瓷砖报价是多少").await;
    let (run, order) = pc.work_for(&id).await;
    let found = told(&pc, &order, "chat_search", json!({"query": "瓷砖报价"})).await;
    let all = found["found"].as_array().unwrap();
    assert_eq!(all.len(), 2, "{found}"); // the question itself is one
    let hit = all.iter().find(|f| f["in"] == "装修").unwrap();
    assert!(hit["from"] == "ann" && hit["text"].as_str().unwrap().contains("八千"), "{hit}");
    let whole = told(&pc, &order, "chat_search", json!({"chat": hit["chat"], "id": hit["id"]})).await;
    assert!(whole["chat"] == "装修" && whole["messages"].to_string().contains("瓷砖报价 八千"), "{whole}");
    let stranger = pc.tool(&order, "chat_search", json!({"chat": not_his, "id": 1})).await.unwrap_err();
    assert!(stranger.contains("找不到这个聊天"), "{stranger}");
    done(&pc, &run);

    for who in [&boss, &ann] {
        who.say_with(&chat, "@助手 找一下", json!({"mentions": [id]})).await;
        let (run, order) = pc.work_for(&id).await;
        for args in [json!({"query": "瓷砖"}), json!({"chat": private, "id": 1})] {
            assert!(pc.tool(&order, "chat_search", args).await.unwrap_err().contains("私聊"));
        }
        done(&pc, &run);
    }
}

#[tokio::test]
async fn what_is_left_is_told_where_everybody_may_know_it() {
    let world = World::start().await;
    let boss = world.boss().await;
    let ann = world.newcomer(&boss, "ann", 1).await;
    let pc = Computer::plug_in(&boss, 1).await;
    let ((one, private), (two, _)) = (bot(&boss, &pc, "甲").await, bot(&boss, &pc, "乙").await);
    let chat = group(&boss, &[ann.id()], &[&one, &two]).await;
    let accounts =
        json!([{"id": "", "name": "b***s@example.com", "state": "ready", "quota_at": 5, "quotas": [{"group": "", "left": 62.0}]}]);
    let sql = "UPDATE machines SET harnesses = (SELECT jsonb_agg(CASE WHEN h->>'id' = 'mock' THEN h || jsonb_build_object('accounts', $1::jsonb) ELSE h END) \
               FROM jsonb_array_elements(harnesses) h)";
    sqlx::query(sql).bind(accounts).execute(&world.db).await.unwrap();

    boss.say(&private, "还剩多少").await;
    let (run, order) = pc.work_for(&one).await;
    let left = told(&pc, &order, "quota_read", json!({})).await;
    assert!(left["left"][0]["quotas"][0]["left_percent"] == 62.0 && !left.to_string().contains("example.com"), "{left}");
    assert_eq!(left["left"][0]["bots"].as_array().unwrap().len(), 2, "one account: {left}");
    done(&pc, &run);

    // In the group not even for the owner, unless it is open to everybody there.
    boss.patch(&format!("/chats/{chat}/bots/{two}"), json!({"show_quota": true})).await;
    boss.say_with(&chat, "@甲 还剩多少", json!({"mentions": [one]})).await;
    let (_, order) = pc.work_for(&one).await;
    let left = told(&pc, &order, "quota_read", json!({})).await;
    let of = |name: &str| left["left"].as_array().unwrap().iter().find(|l| l["bots"] == json!([name])).unwrap().clone();
    assert!(of("甲")["quotas"].is_null() && of("乙")["quotas"][0]["left_percent"] == 62.0, "{left}");
}

#[tokio::test]
async fn a_bot_begins_a_topic() {
    let world = World::start().await;
    let boss = world.boss().await;
    let pc = Computer::plug_in(&boss, 1).await;
    let (id, home) = bot(&boss, &pc, "助手").await;
    boss.say(&home, "修登录，另外单独整理一下接口文档").await;
    let (run, order) = pc.work_for(&id).await;
    let new = json!({"title": "整理接口文档", "note": "把 api.md 里过时的删掉"});
    for _ in 0..2 {
        pc.tool(&order, "topic_create", new.clone()).await.unwrap();
    }
    let line = |c: &Chat| c.messages.values().find_map(|m| m["parts"][0]["topic"].as_str().map(str::to_owned));
    let topic = boss.until_chat(&home, "the line about it", line).await;
    boss.until_chat(&topic, "its name", |c| (c.info["title"] == "整理接口文档" && c.info["parent_id"] == *home).then_some(())).await;
    let (there, second) = pc.work_for(&id).await;
    assert!(second.spec.chat_id == topic && second.text().contains("把 api.md 里过时的删掉"), "{}", second.text());
    assert!(!second.text().contains("修登录"));
    // It does not go on and on.
    let again = pc.tool(&second, "topic_create", new.clone()).await.unwrap_err();
    assert!(again.contains("直接在这里做"), "{again}");
    done(&pc, &there);
    boss.sees(&topic, "好了").await;
    for (i, fine) in [(2, true), (3, true), (4, false)] {
        let made = pc.tool(&order, "topic_create", json!({"title": format!("第 {i} 件"), "note": "做"})).await;
        assert_eq!(made.is_ok(), fine, "{made:?}");
    }
    done(&pc, &run);

    let chat = group(&boss, &[], &[&id]).await;
    boss.say_with(&chat, "@助手 另开一个", json!({"mentions": [id]})).await;
    let order = loop {
        let (_, order) = pc.work_for(&id).await;
        if order.spec.chat_id == chat {
            break order;
        }
    };
    assert!(pc.tool(&order, "topic_create", new).await.unwrap_err().contains("私聊"));
}
