//! What a Bot would do outside its chat: it proposes, its owner agrees, and only then something happens.
use fan_tests::{Chat, Computer, Order, Page, Value, World, json, sqlx};

async fn bot(owner: &Page, pc: &Computer, name: &str) -> (String, String) {
    let body = json!({"name": name, "shape": 1, "color": 2, "machine_id": pc.id, "harness": "mock", "permission": "edits"});
    let made = owner.post("/bots", body).await;
    let chat = made["chat_id"].as_str().unwrap().to_owned();
    owner.until_chat(&chat, "the chat with the Bot", |_| Some(())).await;
    (made["id"].as_str().unwrap().to_owned(), chat)
}
async fn group(owner: &Page, title: &str, users: &[String], bots: &[&String]) -> String {
    let id = owner.post("/groups", json!({"title": title, "users": users, "bots": bots})).await["id"].as_str().unwrap().to_owned();
    owner.until_chat(&id, "the group", |c| (c.slots.len() == bots.len()).then_some(())).await;
    id
}
async fn asked(owner: &Page, pc: &Computer, chat: &str, bot: &str, what: &str) -> Order {
    owner.say(chat, what).await;
    pc.work_for(bot).await.1
}
async fn offer(page: &Page, chat: &str, kind: &str) -> Value {
    page.until_chat(chat, "what it proposes", |c| c.offers.values().find(|o| o["kind"] == kind && o["state"] == "open").cloned()).await
}
fn path(offer: &Value, what: &str) -> String {
    format!("/proposals/{}/{what}", offer["id"].as_str().unwrap())
}
fn line(chat: &Chat, text: &str) -> Option<Value> {
    chat.messages.values().map(|m| m["parts"][0].clone()).find(|p| p["event"] == "note" && p["text"] == text)
}

#[tokio::test]
async fn a_message_goes_to_another_chat_once_its_owner_agrees() {
    let world = World::start().await;
    let boss = world.boss().await;
    let ann = world.newcomer(&boss, "ann", 1).await;
    let pc = Computer::plug_in(&boss, 1).await;
    let (id, home) = bot(&boss, &pc, "助手").await;
    let family = group(&boss, "相亲相爱一家人", &[ann.id()], &[]).await;
    let _other = group(&boss, "家庭采购", &[], &[]).await;
    let order = asked(&boss, &pc, &home, &id, "把周六的安排发到家人群").await;

    let none = pc.tool(&order, "message_propose", json!({"to": "公司群", "text": "x"})).await.unwrap_err();
    assert!(none.contains("相亲相爱一家人") && none.contains("家庭采购"), "{none}");
    pc.tool(&order, "message_propose", json!({"to": "一家人", "text": "旧的"})).await.unwrap();
    pc.tool(&order, "message_propose", json!({"to": "相亲相爱一家人", "text": "周六九点出发"})).await.unwrap();
    let last = |c: &Chat| c.offers.values().find(|o| o["what"]["text"] == "周六九点出发").cloned();
    let first = boss.until_chat(&home, "the last words about it", last).await;
    assert!(first["what"]["chat"] == *family && boss.state().chats[&home].offers.len() == 1, "{first}");
    // Older pages do not know of it, and nobody else can decide it.
    assert!(boss.state().chats[&home].proposals.is_empty());
    ann.until_chat(&family, "the group", |_| Some(())).await;
    ann.refused("POST", &path(&first, "accept"), json!({}), 404).await;
    assert!(!ann.state().chats[&family].says("周六九点出发"));

    boss.refused("POST", &path(&first, "accept"), json!({"what": {"text": " "}}), 422).await;
    offer(&boss, &home, "message").await; // it can still be decided
    let done = boss.post(&path(&first, "accept"), json!({"what": {"text": "周六十点出发", "chat": home}})).await;
    assert_eq!(done["chat_id"], *family, "where it goes stays as it was shown");
    ann.sees(&family, "周六十点出发").await;
    let said = boss.until_chat(&home, "the line", |c| line(c, "已发送到“相亲相爱一家人”")).await;
    assert_eq!(said["topic"], *family);
    boss.refused("POST", &path(&first, "accept"), json!({}), 409).await;

    // Again about the same chat, this time with something that was said here.
    let seq = boss.until_chat(&home, "what was asked", |c| c.messages.values().find(|m| m["sender_kind"] == "user").cloned()).await["seq"]
        .clone();
    assert!(pc.tool(&order, "message_propose", json!({"to": family, "messages": [9999]})).await.unwrap_err().contains("9999"));
    pc.tool(&order, "message_propose", json!({"to": family, "text": "看这条", "messages": [seq]})).await.unwrap();
    boss.post(&path(&offer(&boss, &home, "message").await, "accept"), json!({})).await;
    ann.sees(&family, "看这条").await;
    ann.sees(&family, "把周六的安排发到家人群").await;
}

#[tokio::test]
async fn a_group_is_made_of_friends_and_own_bots() {
    let world = World::start().await;
    let boss = world.boss().await;
    let ann = world.newcomer(&boss, "ann", 1).await;
    let pc = Computer::plug_in(&boss, 1).await;
    let (id, home) = bot(&boss, &pc, "助手").await;
    let (dev, _) = bot(&boss, &pc, "开发").await;
    let order = asked(&boss, &pc, &home, &id, "拉个群商量装修").await;
    assert!(pc.tool(&order, "group_propose", json!({"title": "装修", "people": ["tom"]})).await.unwrap_err().contains("ann"));
    assert!(pc.tool(&order, "group_propose", json!({"title": "装修"})).await.is_err());
    pc.tool(&order, "group_propose", json!({"title": "装修", "people": ["ann"], "bots": ["开发", "助手"]})).await.unwrap();
    let new = offer(&boss, &home, "group").await;
    assert!(new["what"]["users"] == json!([ann.id()]) && new["what"]["bots"] == json!([dev, id]), "{new}");
    assert_eq!(boss.state().chats.values().filter(|c| c.info["kind"] == "group").count(), 0);
    let made = boss.post(&path(&new, "accept"), json!({"what": {"title": "新家装修", "bots": [dev]}})).await;
    let made = made["chat_id"].as_str().unwrap().to_owned();
    ann.until_chat(&made, "the group", |c| (c.info["title"] == "新家装修" && c.members.len() == 3).then_some(())).await;
    boss.until_chat(&home, "the line", |c| line(c, "已创建群聊“新家装修”").filter(|l| l["topic"] == *made)).await;

    // Names of friends and other chats are nothing for a group to read.
    boss.say_with(&made, "@开发 再建一个", json!({"mentions": [dev]})).await;
    let (_, there) = pc.work_for(&dev).await;
    for (tool, args) in [
        ("message_propose", json!({"to": "ann", "text": "x"})),
        ("group_propose", json!({"title": "x", "people": ["没有"]})),
        ("bot_propose", json!({"bot": "助手"})),
    ] {
        let no = pc.tool(&there, tool, args).await.unwrap_err();
        assert!(no.contains("私聊") && !no.contains("ann") && !no.contains("新家装修"), "{no}");
    }
}

#[tokio::test]
async fn a_bot_gets_other_settings() {
    let world = World::start().await;
    let boss = world.boss().await;
    let pc = Computer::plug_in(&boss, 1).await;
    let accounts = json!([{"id": "", "name": "b***s@example.com", "state": "ready"}, {"id": "a2", "name": "工作", "state": "ready"}]);
    let sql = "UPDATE machines SET harnesses = (SELECT jsonb_agg(CASE WHEN h->>'id' = 'mock' THEN h || jsonb_build_object('accounts', $1::jsonb) ELSE h END) \
               FROM jsonb_array_elements(harnesses) h)";
    sqlx::query(sql).bind(accounts).execute(&world.db).await.unwrap();
    let (id, home) = bot(&boss, &pc, "助手").await;
    let (dev, _) = bot(&boss, &pc, "开发").await;
    let order = asked(&boss, &pc, &home, &id, "开发的额度快用完了，换个省的").await;
    let now: Value = serde_json::from_str(&pc.tool(&order, "bot_propose", json!({"bot": "开发"})).await.unwrap()).unwrap();
    assert!(now["models"] == json!(["SMALL", "BIG"]) && now["accounts"] == json!(["b***s@example.com", "工作"]), "{now}");
    assert!(now["account"] == "b***s@example.com" && now["model"] == "SMALL", "{now}");
    let wrong = pc.tool(&order, "bot_propose", json!({"bot": "开发", "model": "huge"})).await.unwrap_err();
    assert!(wrong.contains("SMALL"), "{wrong}");
    assert!(boss.state().chats[&home].offers.is_empty());

    let new = json!({"bot": "@开发", "model": "big", "account": "工作", "persona": "只做页面。说话简短", "name": "开发"});
    pc.tool(&order, "bot_propose", new).await.unwrap();
    let change = offer(&boss, &home, "bot").await;
    assert_eq!(change["what"], json!({"id": dev, "model": "big", "account": "a2", "persona": "只做页面。说话简短"}));
    boss.refused("POST", &path(&change, "accept"), json!({"what": {"model": "gone"}}), 400).await;
    boss.refused("POST", &path(&change, "accept"), json!({"what": {"model": null, "account": null, "persona": null}}), 422).await;
    boss.post(&path(&change, "accept"), json!({"what": {"id": id}})).await;
    let is = |s: &fan_tests::State, key: &str, value: &str| s.bots.get(&dev).is_some_and(|b| b[key] == value);
    boss.until("the new settings", |s| (is(s, "model", "big") && is(s, "account", "a2") && is(s, "duty", "只做页面")).then_some(())).await;
    boss.until_chat(&home, "the line", |c| line(c, "已修改“开发”的人设、模型、账户")).await;

    // Said no to, nothing of it happens, and one answer does not ask for everything.
    pc.tool(&order, "bot_propose", json!({"bot": "助手", "name": "管家"})).await.unwrap();
    let no = offer(&boss, &home, "bot").await;
    boss.post(&path(&no, "ignore"), json!({})).await;
    boss.refused("POST", &path(&no, "accept"), json!({}), 409).await;
    for (i, fine) in [(3, true), (4, true), (5, true), (6, false)] {
        let made = pc.tool(&order, "group_propose", json!({"title": format!("群 {i}"), "bots": ["开发"]})).await;
        assert_eq!(made.is_ok(), fine, "{made:?}");
    }
}
