//! Memories: who sees and changes them, which of them a Bot is given, and the texts a Bot can only propose something for.
use fan_protocol::RunState;
use fan_tests::{Chat, Computer, Page, Value, World, json};
use futures_util::future::join_all;

async fn bot(owner: &Page, computer: &Computer, name: &str) -> (String, String) {
    let body = json!({"name": name, "shape": 1, "color": 2, "machine_id": computer.id, "harness": "steers", "permission": "edits"});
    let made = owner.post("/bots", body).await;
    let chat = made["chat_id"].as_str().unwrap().to_owned();
    owner.until_chat(&chat, "the chat", |_| Some(())).await;
    (made["id"].as_str().unwrap().to_owned(), chat)
}
async fn group(owner: &Page, users: &[&Page], bots: &[&String]) -> String {
    let users: Vec<String> = users.iter().map(|u| u.id()).collect();
    let id = owner.post("/groups", json!({"title": "项目", "users": users, "bots": bots})).await["id"].as_str().unwrap().to_owned();
    owner.until_chat(&id, "the group", |c: &Chat| (c.slots.len() == bots.len()).then_some(())).await;
    id
}
async fn keep(page: &Page, scope: &str, place: &str, text: &str, more: Value) -> String {
    let mut body = json!({"scope": scope, "place": place, "text": text});
    body.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    page.post("/memories", body).await["id"].as_str().unwrap().to_owned()
}
fn texts(answer: &Value) -> Vec<&str> {
    answer["items"].as_array().unwrap().iter().map(|i| i["text"].as_str().unwrap()).collect()
}

/// One call of a tool that writes something down, and its id.
async fn save(pc: &Computer, order: &fan_tests::Order, text: &str, more: Value) -> Result<String, String> {
    let mut args = json!({"text": text});
    args.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    let said = pc.tool(order, "memory_save", args).await?;
    Ok(serde_json::from_str::<Value>(&said).unwrap()["id"].as_str().unwrap().to_owned())
}

#[tokio::test]
async fn what_a_bot_knows_is_for_its_owner() {
    let world = World::start().await;
    let boss = world.boss().await;
    let (ann, eve) = (world.newcomer(&boss, "ann", 1).await, world.newcomer(&boss, "eve", 0).await);
    let pc = Computer::plug_in(&boss, 1).await;
    let ((id, _), (away, _)) = (bot(&boss, &pc, "助手").await, bot(&boss, &pc, "别的").await);
    let chat = group(&boss, &[&ann], &[&id]).await;
    ann.until_chat(&chat, "the group", |_| Some(())).await;
    let part = format!("{chat}/{id}");
    let own = keep(&boss, "bot", &id, "部署在周五", json!({})).await;
    let there = keep(&boss, "member", &part, "部署由老周确认", json!({})).await;
    boss.until("how many", |s| (s.memory["bots"][&id] == 1 && s.memory["bots"][&part] == 1).then_some(())).await;
    boss.patch(&format!("/memories/{own}"), json!({"text": "部署在周四", "always": true})).await;
    let now = boss.get(&format!("/memories/{own}")).await;
    assert!(now["text"] == "部署在周四" && now["always"] == true && now["by_id"] == boss.id());
    assert_eq!(texts(&boss.get("/memories?find=%E9%83%A8%E7%BD%B2").await), ["部署在周四", "部署由老周确认"]);
    assert_eq!(texts(&boss.get(&format!("/memories?scope=member&place={part}")).await), ["部署由老周确认"]);

    // Not even those in the group.
    for page in [&ann, &eve] {
        assert_eq!(page.get("/memories").await["items"], json!([]));
        for memory in [&own, &there] {
            for (method, path, body) in [
                ("GET", format!("/memories/{memory}"), Value::Null),
                ("PATCH", format!("/memories/{memory}"), json!({"text": "x"})),
                ("POST", format!("/memories/{memory}/confirm"), json!({})),
                ("DELETE", format!("/memories/{memory}"), json!({})),
            ] {
                page.refused(method, &path, body, 404).await;
            }
        }
        for (scope, place) in [("member", &part), ("bot", &id)] {
            page.refused("POST", "/memories", json!({"scope": scope, "place": place, "text": "x"}), 404).await;
        }
    }
    boss.refused("POST", "/memories", json!({"scope": "member", "place": format!("{chat}/{away}"), "text": "x"}), 404).await;
    boss.refused("POST", "/memories", json!({"scope": "chat", "place": chat, "text": "x"}), 422).await;

    // The same twice is one, secrets are covered, too much is refused.
    let again = boss.post("/memories", json!({"scope": "bot", "place": id, "text": " 部署在周四\n"})).await;
    assert!(again["known"] == true && again["id"] == *own);
    let masked = boss.post("/memories", json!({"scope": "bot", "place": id, "text": "后台密码：example-only"})).await;
    let path = format!("/memories/{}", masked["id"].as_str().unwrap());
    assert!(masked["masked"] == true && boss.get(&path).await["text"] == "后台密码：[已遮住]");
    assert_eq!(boss.refused("PATCH", &path, json!({"text": "部署在周四"}), 409).await, "known");
    boss.refused("POST", "/memories", json!({"scope": "bot", "place": id, "text": "字".repeat(8001)}), 400).await;
    let same = join_all((0..12).map(|_| boss.post("/memories", json!({"scope": "bot", "place": id, "text": "同一条"})))).await;
    assert!(same.iter().all(|s| s["id"] == same[0]["id"]));
    let fill = "WITH x AS (INSERT INTO memories (id, scope, place_id, owner_id, text, hash, by_kind, by_id, created_at, updated_at, rev) \
                SELECT 'f' || n, 'bot', 'x', $1, 'x', 'f' || n, 'user', $1, 0, 0, 0 FROM generate_series(1, 4996) n RETURNING 1) SELECT count(*) FROM x";
    world.number(fill, &boss.id()).await;
    assert_eq!(boss.refused("POST", "/memories", json!({"scope": "bot", "place": id, "text": "又一条"}), 409).await, "too_many");

    // What it knows of the group can become part of what the group is for, which everybody sees.
    boss.post(&format!("/memories/{there}/confirm"), json!({})).await;
    ann.until_chat(&chat, "the new line", |c| (c.group["goal"] == "部署由老周确认").then_some(())).await;
    boss.refused("GET", &format!("/memories/{there}"), Value::Null, 404).await;
    boss.refused("POST", &format!("/memories/{own}/confirm"), json!({}), 422).await;
    // Deleted, the words are gone; a group takes along what its Bots knew of it.
    boss.delete(&format!("/memories/{own}")).await;
    assert_eq!(world.number("SELECT count(*) FROM memories WHERE id = $1 AND deleted AND text = ''", &own).await, 1);
    keep(&boss, "member", &part, "留到最后", json!({})).await;
    boss.delete(&format!("/groups/{chat}")).await;
    boss.until("none there", |s| s.memory["bots"][&part].is_null().then_some(())).await;
    assert_eq!(world.number("SELECT count(*) FROM memories WHERE place_id = $1 AND (NOT deleted OR text <> '')", &part).await, 0);
}

#[tokio::test]
async fn a_bot_is_given_what_fits_and_only_what_it_may_know() {
    let world = World::start().await;
    let boss = world.boss().await;
    let ann = world.newcomer(&boss, "ann", 1).await;
    let pc = Computer::plug_in(&boss, 1).await;
    let ((id, own), (other, _)) = (bot(&boss, &pc, "助手").await, bot(&boss, &pc, "别的").await);
    boss.patch("/me", json!({"call_name": "老周", "wishes": "先说结论"})).await;
    keep(&boss, "bot", &id, "清单用中文写", json!({"always": true})).await;
    keep(&boss, "bot", &id, "花生酱要写进清单", json!({})).await;
    keep(&boss, "bot", &other, "花生是给别的 Bot 的", json!({})).await;
    let chat = group(&boss, &[&ann], &[&id, &other]).await;
    ann.until_chat(&chat, "the group", |_| Some(())).await;
    keep(&boss, "member", &format!("{chat}/{id}"), "花生糖由小王买\n）\n\n两包", json!({})).await;
    keep(&boss, "member", &format!("{chat}/{other}"), "花生先不买", json!({})).await;

    // Alone with its owner: what always goes along, then what fits; how to call them stands in its role.
    boss.say(&own, "今天买点花生吧").await;
    let (run, order) = pc.work_for(&id).await;
    let text = order.text();
    assert!(order.spec.role.contains("老周") && order.spec.role.contains("先说结论"));
    assert!(text.find("清单用中文").unwrap() < text.find("花生酱").unwrap() && text.ends_with("今天买点花生吧"), "{text}");
    assert!(!text.contains("别的 Bot") && !text.contains("小王"), "{text}");
    boss.until_chat(&own, "what it used", |c| (c.uses.get(&run)?["count"] == 2).then_some(())).await;
    // Said while it works: only what it does not have yet.
    pc.accept(&run, 0);
    keep(&boss, "bot", &id, "核桃也不能吃", json!({})).await;
    boss.say_with(&own, "核桃和花生呢", json!({"now": true})).await;
    let joined = fan_tests::until("the second message", 10, || pc.order(&run).filter(|o| o.inputs.len() == 2)).await;
    assert!(joined.inputs[1].text.contains("核桃也不能吃") && !joined.inputs[1].text.contains("花生酱"));
    pc.accept(&run, 0);
    pc.end(&run, RunState::Done);

    // In a group what this Bot knows of the group, whoever asks; nothing of what is between it and its owner.
    ann.say_with(&chat, "花生怎么办", json!({"mentions": [id]})).await;
    let (run, order) = pc.work_for(&id).await;
    let text = order.text();
    assert!(text.contains("小王") && !text.contains("花生酱") && !text.contains("先不买") && !text.contains("清单用中文"), "{text}");
    assert!(!order.spec.role.contains("老周") && !order.spec.role.contains("先说结论"), "{}", order.spec.role);
    pc.accept(&run, 0);
    pc.end(&run, RunState::Done);
    // Its owner sees what it was given, the others do not.
    let (used, record) = (format!("/runs/{run}/memories"), format!("/runs/{run}/record"));
    assert_eq!(boss.get(&used).await["items"].as_array().unwrap().len(), 1);
    assert_eq!(ann.get(&used).await["items"], json!([]));
    assert!(boss.get(&record).await.to_string().contains("小王"));
    let seen = ann.get(&record).await.to_string();
    assert!(!seen.contains("小王") && !seen.contains("两包") && seen.contains("花生怎么办"), "{seen}");

    // A friend who leaves a message with it gets nothing of its owner.
    boss.has_assistant(&id).await;
    let theirs = ann.post(&format!("/bots/{id}/visit"), json!({})).await["chat_id"].as_str().unwrap().to_owned();
    ann.until_chat(&theirs, "the chat", |_| Some(())).await;
    ann.say(&theirs, "花生").await;
    let (run, order) = pc.work_for(&id).await;
    assert!(!order.text().contains("以前记下的") && !order.spec.role.contains("老周"), "{}", order.text());
    assert!(pc.tool(&order, "memory_search", json!({"query": "花生"})).await.is_err());
    assert!(pc.tool(&order, "memory_save", json!({"text": "x"})).await.is_err());
    pc.accept(&run, 0);
    pc.end(&run, RunState::Done);

    // What always goes along leaves room for what fits.
    for n in 0..6 {
        keep(&boss, "bot", &id, &format!("{n} 号规矩：{}", "长".repeat(900)), json!({"always": true})).await;
    }
    keep(&boss, "bot", &id, "花生酱在厨房", json!({})).await;
    boss.say(&own, "花生酱").await;
    let text = pc.answer(&id, "好").await.text();
    assert!(
        text.matches("号规矩").count() == 3
            && text.contains("在厨房")
            && !text.contains("要写进清单")
            && text.chars().count() < 3200
            && text.contains("……"),
        "{}",
        text.chars().count()
    );
}

/// What a Bot learns holds at once, and it may correct itself; what its owner deleted stays gone. For what others read it only proposes.
#[tokio::test]
async fn a_bot_writes_down_and_proposes() {
    let world = World::start().await;
    let boss = world.boss().await;
    let ann = world.newcomer(&boss, "ann", 1).await;
    let pc = Computer::plug_in(&ann, 1).await;
    let (id, own) = bot(&ann, &pc, "管家").await;
    ann.patch(&format!("/bots/{id}"), json!({"persona": "帮我们家记账。房租是秘密", "joinable": true})).await;
    boss.refused("PATCH", "/me", json!({"wishes": "字".repeat(1001)}), 422).await;

    ann.say(&own, "发版改到周四").await;
    let (run, order) = pc.work_for(&id).await;
    assert!(order.spec.role.contains("memory_save") && order.spec.role.contains("房租是秘密"));
    let old = save(&pc, &order, "周五发版", json!({})).await.unwrap();
    save(&pc, &order, "周四发版，password=example-only", json!({"replaces": old})).await.unwrap();
    let wrong = save(&pc, &order, "清单在桌面", json!({"about": "bot"})).await.unwrap();
    let gone = save(&pc, &order, "车险三月到期", json!({"about": "persona"})).await.unwrap(); // as programs said before
    let list = pc.tool(&order, "memory_list", json!({})).await.unwrap();
    assert!(["周四发版", "桌面", "车险"].iter().all(|t| list.contains(t)) && !list.contains("周五"), "{list}");
    pc.tool(&order, "memory_delete", json!({"id": wrong})).await.unwrap();
    save(&pc, &order, "清单在桌面", json!({})).await.unwrap(); // it took this back by itself, so it may think again
    ann.delete(&format!("/memories/{gone}")).await;
    assert!(save(&pc, &order, "车险三月到期", json!({})).await.is_err());
    assert!(save(&pc, &order, "x", json!({"about": "intro"})).await.is_err());
    // For all of one's Bots only once one agrees.
    let short = save(&pc, &order, "说话简短", json!({"about": "user"})).await.unwrap();
    let no = save(&pc, &order, "多用表情", json!({"about": "user"})).await.unwrap();
    pc.accept(&run, 0);
    pc.end(&run, RunState::Done);
    // Its owner sees what it wrote down: not what it took back itself, nor what waits for an answer.
    ann.until_chat(&own, "how many it saved", |c| (c.uses.get(&run)?["saved"] == 3 && c.uses[&run]["count"] == 0).then_some(())).await;
    let saved = ann.get(&format!("/runs/{run}/memories")).await["saved"].clone();
    let told: Vec<_> =
        saved.as_array().unwrap().iter().map(|m| (m["text"].as_str().unwrap(), m["instead"] == true, m["deleted"] == true)).collect();
    assert_eq!(told, [("周四发版，password=[已遮住]", true, false), ("", false, true), ("清单在桌面", false, false)]);
    ann.until("two wait", |s| (s.memory["pending"] == 2).then_some(())).await;
    assert_eq!(ann.get("/memories/overview").await["pending"].as_array().unwrap().len(), 2);
    assert!(ann.state().me["wishes"] == "");
    ann.post(&format!("/memories/{short}/confirm"), json!({})).await;
    ann.delete(&format!("/memories/{no}")).await;
    ann.until("what they shall know", |s| (s.me["wishes"] == "说话简短" && s.memory["pending"] == 0).then_some(())).await;
    let mut kept = texts(&ann.get(&format!("/memories?scope=bot&place={id}")).await).into_iter().map(str::to_owned).collect::<Vec<_>>();
    kept.sort();
    assert_eq!(kept, ["周四发版，password=[已遮住]", "清单在桌面"]);

    // In a group whose owner is somebody else.
    let chat = group(&boss, &[&ann], &[]).await;
    ann.until_chat(&chat, "the group", |_| Some(())).await;
    ann.post(&format!("/groups/{chat}/members"), json!({"bots": [id]})).await;
    boss.until_chat(&chat, "nothing of who it is", |c| c.bots.get(&id).filter(|b| b["duty"] == "" && b["persona"].is_null()).map(drop))
        .await;
    let path = format!("/groups/{chat}/members/bot/{id}");
    boss.patch(&path, json!({"duty": "管门票"})).await;
    boss.say_with(&chat, "一", json!({"mentions": [id]})).await;
    let (run, order) = pc.work_for(&id).await;
    assert!(order.spec.role.contains("房租是秘密") && order.spec.role.contains("管门票") && !order.spec.role.contains("说话简短"));
    assert!(!pc.tool(&order, "memory_list", json!({})).await.unwrap().contains("发版"));
    save(&pc, &order, "周末去公园", json!({"about": "chat"})).await.unwrap();
    assert!(save(&pc, &order, "x", json!({"about": "user"})).await.is_err());
    let proposed = save(&pc, &order, "元旦前上线", json!({"about": "intro"})).await.unwrap();
    pc.accept(&run, 0);
    pc.end(&run, RunState::Done);
    assert_eq!(texts(&ann.get(&format!("/memories?scope=member&place={chat}/{id}")).await), ["周末去公园"]);
    boss.until("one waits for the owner of the group", |s| (s.memory["pending"] == 1).then_some(())).await;
    ann.refused("POST", &format!("/memories/{proposed}/confirm"), json!({}), 404).await;
    ann.refused("PATCH", &format!("/groups/{chat}"), json!({"goal": "x"}), 403).await;
    boss.patch(&format!("/groups/{chat}"), json!({"goal": "做预约小程序"})).await;
    boss.post(&format!("/memories/{proposed}/confirm"), json!({})).await;
    ann.until_chat(&chat, "both lines", |c| (c.group["goal"] == "做预约小程序\n元旦前上线").then_some(())).await;
    // Told to the Bot, which knows that it need not say it again.
    boss.say_with(&chat, "二", json!({"mentions": [id]})).await;
    let (second, order) = pc.work_for(&id).await;
    assert!(order.text().contains("元旦前上线"));
    let again = pc.tool(&order, "memory_save", json!({"text": "元旦前上线", "about": "intro"})).await.unwrap();
    assert!(again.contains("已经有了"), "{again}");
    pc.accept(&second, 0);
    pc.end(&second, RunState::Done);
    // What it was told about itself is for its owner.
    let path = format!("/runs/{second}/record");
    assert!(ann.get(&path).await["role"].as_str().unwrap().contains("房租是秘密"));
    let seen = boss.get(&path).await;
    assert!(seen["role"] == "" && !seen.to_string().contains("房租是秘密") && seen["inputs"][0].as_str().unwrap().contains("二"), "{seen}");
}

/// What was said once stays in the conversation, so it is not said again: until it was changed, or the conversation was made shorter.
#[tokio::test]
async fn what_it_has_heard_is_not_told_again() {
    let world = World::start().await;
    let boss = world.boss().await;
    let pc = Computer::plug_in(&boss, 1).await;
    let (id, own) = bot(&boss, &pc, "助手").await;
    keep(&boss, "bot", &id, "清单用中文写", json!({"always": true})).await;
    let fits = keep(&boss, "bot", &id, "花生酱要写进清单", json!({})).await;
    let ask = async |said: &str, end: RunState, usage: Value| {
        boss.say(&own, said).await;
        let (run, order) = pc.work_for(&id).await;
        if end == RunState::Done {
            pc.accept(&run, 0);
        }
        pc.report(&run, end, |r| r.usage = Some(usage.clone()));
        boss.until_chat(&own, "its end", |c| c.runs.get(&run).filter(|r| r["ended_at"].is_i64()).map(drop)).await;
        (order.text().contains("用中文写"), order.text().contains("花生酱要"), order.spec.session_id)
    };
    let used = |n: i64| json!({"used": n, "size": 200_000});
    // It never heard the first one.
    let (always, there, session) = ask("花生一", RunState::Failed, json!({})).await;
    assert!(always && there);
    assert_eq!(ask("花生二", RunState::Done, used(30_000)).await, (true, true, session.clone()));
    assert_eq!(ask("花生三", RunState::Done, used(60_000)).await, (false, false, session.clone()));
    boss.patch(&format!("/memories/{fits}"), json!({"text": "花生酱要两瓶"})).await;
    assert_eq!(ask("花生四", RunState::Done, used(90_000)).await, (false, true, session.clone()));
    assert_eq!(
        ask("花生五", RunState::Done, json!({"used": 40_000, "size": 200_000, "shortened": 1})).await,
        (false, false, session.clone())
    );
    assert_eq!(ask("花生六", RunState::Done, used(50_000)).await, (true, true, session.clone()));
    // Between two answers, and by a program that does not say so.
    pc.tell(&session, "shortened", &used(9_000)).await.unwrap();
    assert_eq!(ask("花生七", RunState::Done, used(80_000)).await, (true, true, session.clone()));
    assert_eq!(ask("花生八", RunState::Done, used(20_000)).await, (false, false, session.clone()));
    assert_eq!(ask("花生九", RunState::Done, used(30_000)).await, (true, true, session.clone()));
    // What it wrote down itself it knows as well.
    boss.say(&own, "记一下").await;
    let (run, order) = pc.work_for(&id).await;
    save(&pc, &order, "核桃酱不要", json!({})).await.unwrap();
    pc.accept(&run, 0);
    pc.end(&run, RunState::Done);
    boss.say(&own, "核桃酱呢").await;
    assert!(!pc.answer(&id, "好").await.text().contains("核桃酱不要"));
    boss.until_chat(&own, "no work left", |c| c.runs.values().all(|r| r["ended_at"].is_i64()).then_some(())).await;
    // A new conversation has heard nothing.
    boss.post(&format!("/chats/{own}/bots/{id}/sessions"), json!({})).await;
    let (always, there, other) = ask("花生十", RunState::Done, used(10_000)).await;
    assert!(always && there && other != session);
}

/// The tasks of a group change all the time: they come as news, and the instructions stay what they were.
#[tokio::test]
async fn tasks_of_a_group_are_news() {
    let world = World::start().await;
    let boss = world.boss().await;
    let ann = world.newcomer(&boss, "ann", 1).await;
    let pc = Computer::plug_in(&boss, 1).await;
    let (id, _) = bot(&boss, &pc, "助手").await;
    let chat = group(&boss, &[&ann], &[&id]).await;
    let ask = async |said: &str| {
        boss.say_with(&chat, said, json!({"mentions": [id]})).await;
        let order = pc.answer(&id, "好").await;
        (order.spec.role.clone(), order.text())
    };
    let (role, text) = ask("一").await;
    assert!(!text.contains("任务没做完"), "{text}");
    let todo = boss.until_chat(&chat, "the tasks", |c| c.placed("待办").map(|p| p["id"].as_str().unwrap().to_owned())).await;
    boss.post(
        &format!("/placements/{todo}/items"),
        json!({"edits": [{"collection": "tasks", "fields": {"title": "买灯笼", "state": "open"}}]}),
    )
    .await;
    let (same, text) = ask("二").await;
    assert!(same == role && text.contains("还有 1 个任务没做完") && text.contains("买灯笼"), "{text}");
    let (same, text) = ask("三").await;
    assert!(same == role && !text.contains("买灯笼"), "{text}");
}
