//! A chat app without Bots. People are on different gateways throughout.
use std::sync::{Arc, atomic::Ordering::SeqCst};

use fan_tests::{Page, Value, World, json, random};
use futures_util::future::join_all;

async fn friends(ann: &Page, bob: &Page) -> String {
    let (a, b) = (json!({"username": ann.name()}), json!({"username": bob.name()}));
    let answers = tokio::join!(ann.post("/friend-requests", b), bob.post("/friend-requests", a));
    // Whoever asks each other at the same moment are friends at once.
    assert!((answers.0["friends"] == true) != (answers.1["friends"] == true));
    ann.chat_with(&bob.id()).await
}
fn find(chat: &fan_tests::Chat, check: impl Fn(&Value) -> bool) -> Option<Value> {
    chat.messages.values().find(|m| check(m)).cloned()
}

#[tokio::test]
async fn joining_makes_friends_and_a_chat() {
    let world = World::start().await;
    let boss = world.boss().await;
    let ann = world.newcomer(&boss, "ann", 1).await;
    let chat = ann.chat_with(&boss.id()).await;
    assert_eq!(boss.chat_with(&ann.id()).await, chat);
    boss.until("a new friend", |s| s.contacts.get(&ann.id()).filter(|c| c["state"] == "friend").map(drop)).await;
    ann.say(&chat, "你好").await;
    boss.sees(&chat, "你好").await;
    let last = boss.state().chats[&chat].info["last_seq"].clone();
    assert!(boss.state().prefs[&chat]["read_seq"].as_i64() < last.as_i64());
    boss.patch(&format!("/chats/{chat}"), json!({"read_seq": last})).await;
    boss.until("everything read", |s| (s.prefs[&chat]["read_seq"] == last).then_some(())).await;
}

#[tokio::test]
async fn an_invitation_works_once() {
    let world = World::start().await;
    let boss = world.boss().await;
    let code = boss.post("/invites", json!({})).await["code"].as_str().unwrap().to_owned();
    let join = async |i: usize| {
        let body = json!({"username": format!("race{i}"), "display_name": "抢", "password": world.password});
        world.anyone().post(format!("{}/api/join/{code}", world.url(i % 2))).json(&body).send().await.unwrap().status().as_u16()
    };
    let mut codes = join_all((0..6).map(join)).await;
    codes.sort_unstable();
    assert_eq!(codes, [200, 404, 404, 404, 404, 404]);
    let other = boss.post("/invites", json!({})).await;
    boss.delete(&format!("/invites/{}", other["id"].as_str().unwrap())).await;
    let look = world.anyone().get(format!("{}/api/join/{}", world.url(0), other["code"].as_str().unwrap())).send().await.unwrap();
    assert_eq!(look.status(), 404);
}

#[tokio::test]
async fn requests_and_friendship_have_rules() {
    let world = World::start().await;
    let boss = world.boss().await;
    let (ann, bob) = (world.newcomer(&boss, "ann", 0).await, world.newcomer(&boss, "bob", 1).await);
    ann.refused("POST", "/chats", json!({"user_id": bob.id()}), 403).await;
    let ask = json!({"username": "bob", "note": "我是安"});
    assert_eq!(ann.post("/friend-requests", ask.clone()).await["friends"], false);
    ann.refused("POST", "/friend-requests", ask, 429).await;
    let request = bob.until("a request", |s| s.requests.values().find(|r| r["from_id"] == ann.id()).cloned()).await;
    assert_eq!(request["note"], "我是安");
    let request = request["id"].as_str().unwrap();
    bob.post(&format!("/friend-requests/{request}/accept"), json!({})).await;
    let chat = ann.chat_with(&bob.id()).await;
    bob.until("the request done", |s| (s.requests[request]["state"] == "accepted").then_some(())).await;
    assert_eq!(bob.post("/chats", json!({"user_id": ann.id()})).await["id"], *chat);

    // Blocked: the other one is not told why.
    let contact = format!("/contacts/user/{}", ann.id());
    bob.patch(&contact, json!({"blocked": true})).await;
    assert_eq!(ann.cannot_say(&chat, 403).await, "send_failed");
    bob.patch(&contact, json!({"blocked": false})).await;
    ann.say(&chat, "在吗").await;
    // A remark is only for oneself.
    bob.patch(&contact, json!({"remark": "小安"})).await;
    bob.until("the remark", |s| (s.contacts[&ann.id()]["remark"] == "小安").then_some(())).await;
    assert_eq!(ann.state().contacts[&bob.id()]["remark"], Value::Null);
    // What somebody says about themself is for friends only.
    bob.patch("/me", json!({"about": " 喜欢徒步 "})).await;
    bob.refused("PATCH", "/me", json!({"about": "字".repeat(201)}), 422).await;
    let card = format!("/contacts/user/{}", bob.id());
    assert_eq!(ann.get(&card).await["about"], "喜欢徒步");
    // No longer friends: the chat stays, writing does not work.
    ann.delete(&format!("/contacts/user/{}", bob.id())).await;
    bob.until("the end", |s| (s.contacts[&ann.id()]["state"] == "removed").then_some(())).await;
    assert_eq!(bob.cannot_say(&chat, 403).await, "not_friends");
    ann.refused("GET", &card, json!({}), 404).await;
    assert!(bob.state().chats[&chat].says("在吗"));
}

#[tokio::test]
async fn sending_twice_quoting_and_recalling() {
    let world = World::start().await;
    let boss = world.boss().await;
    let ann = world.newcomer(&boss, "ann", 1).await;
    let chat = friends_chat(&ann, &boss).await;
    let (path, same) = (format!("/chats/{chat}/messages"), json!({"client_id": "same", "text": "只发一次"}));
    let sent = join_all((0..5).map(|_| ann.post(&path, same.clone()))).await;
    let id = sent[0]["id"].as_str().unwrap();
    assert!(sent.iter().all(|s| s["id"] == id));
    boss.sees(&chat, "只发一次").await;
    boss.say_with(&chat, "看到了", json!({"reply_to": id})).await;
    let reply = ann.until_chat(&chat, "a quote", |c| find(c, |m| !m["quote"].is_null())).await;
    assert_eq!(reply["quote"]["part"]["text"], "只发一次");
    boss.refused("DELETE", &format!("/messages/{id}"), json!({}), 404).await; // not yours
    ann.delete(&format!("/messages/{id}")).await;
    let gone = boss.until_chat(&chat, "the recall", |c| find(c, |m| m["recalled"] == true)).await;
    assert_eq!(gone["parts"], json!([]));
    let quote = |c: &fan_tests::Chat| find(c, |m| m["seq"] == reply["seq"] && m["quote"]["recalled"] == true);
    assert!(boss.until_chat(&chat, "the quote gone", quote).await["quote"]["part"].is_null());
    assert_eq!(boss.state().chats[&chat].texts(), ["看到了"]);
}

async fn friends_chat(a: &Page, b: &Page) -> String {
    a.chat_with(&b.id()).await
}

#[tokio::test]
async fn groups() {
    let world = World::start().await;
    let boss = world.boss().await;
    let (ann, bob, eve) =
        (world.newcomer(&boss, "ann", 0).await, world.newcomer(&boss, "bob", 1).await, world.newcomer(&boss, "eve", 0).await);
    ann.refused("POST", "/groups", json!({"title": "x", "users": [bob.id()]}), 403).await; // not friends
    let group = boss.post("/groups", json!({"title": "周末", "users": [ann.id(), bob.id()]})).await["id"].as_str().unwrap().to_owned();
    let of_group = format!("/groups/{group}");
    bob.until_chat(&group, "the group", |_| Some(())).await;
    ann.until_chat(&group, "the group", |_| Some(())).await;
    ann.say_with(&group, "@所有人 周六见", json!({"mentions": ["all"]})).await;
    bob.sees(&group, "@所有人 周六见").await;
    bob.until("being called", |s| (s.prefs[&group]["mention_seq"].as_i64() > s.prefs[&group]["read_seq"].as_i64()).then_some(())).await;
    ann.refused("PATCH", &of_group, json!({"title": "改名"}), 403).await;
    boss.patch(&of_group, json!({"title": "周末出游"})).await;
    ann.until_chat(&group, "the new name", |c| (c.info["title"] == "周末出游").then_some(())).await;
    // Someone added later does not see what was said before.
    boss.post(&format!("{of_group}/members"), json!({"users": [eve.id()]})).await;
    eve.until_chat(&group, "the group", |_| Some(())).await;
    assert!(eve.state().chats[&group].texts().is_empty());
    eve.say(&group, "我来了").await;
    ann.sees(&group, "我来了").await;
    // Someone from the group can be asked to become a friend; a removed one is out at once.
    assert_eq!(eve.post("/friend-requests", json!({"user_id": ann.id()})).await["friends"], false);
    boss.delete(&format!("{of_group}/members/user/{}", eve.id())).await;
    eve.until("being out", |s| (!s.chats.contains_key(&group)).then_some(())).await;
    eve.cannot_say(&group, 404).await;
    boss.refused("DELETE", &format!("{of_group}/members/user/{}", boss.id()), json!({}), 400).await;
    bob.delete(&format!("{of_group}/members/user/{}", bob.id())).await;
    boss.delete(&of_group).await;
    ann.until("the group gone", |s| (!s.chats.contains_key(&group)).then_some(())).await;
}

async fn upload(who: &Page, chat: &str, name: &str, mime: &str, data: Vec<u8>, status: u16) -> Value {
    let url = format!("{}/api/files?chat_id={chat}&name={name}", who.world.url(who.i));
    let r = who.http.post(url).header("content-type", mime).body(data).send().await.unwrap();
    assert_eq!(r.status(), status, "{name}");
    r.json().await.unwrap()
}
async fn fetch(who: &Page, id: &str) -> reqwest::Response {
    who.http.get(format!("{}/api/files/{id}", who.world.url(who.i))).send().await.unwrap()
}

#[tokio::test]
async fn files_and_forwarding() {
    let world = World::start().await;
    let boss = world.boss().await;
    let (ann, bob) = (world.newcomer(&boss, "ann", 0).await, world.newcomer(&boss, "bob", 1).await);
    let (a, b) = (ann.chat_with(&boss.id()).await, bob.chat_with(&boss.id()).await);
    assert_eq!(upload(&ann, &a, "x.html", "text/html", b"<script>".into(), 400).await["code"], "file_refused");
    upload(&ann, &a, "x.png", "image/png", vec![0; (10 << 20) + 1], 413).await;
    upload(&ann, &b, "x.txt", "text/plain", b"hi".into(), 404).await; // not in that chat
    let file = upload(&ann, &a, "合同 1.txt", "text/plain", "内容".into(), 200).await["id"].as_str().unwrap().to_owned();
    assert_eq!(fetch(&boss, &file).await.status(), 404); // not sent yet
    let sent = ann.say_with(&a, "", json!({"files": [file]})).await;
    ann.refused("POST", &format!("/chats/{a}/messages"), json!({"client_id": "y", "files": [file]}), 400).await; // a file is sent once
    let got = fetch(&boss, &file).await;
    assert!(got.headers()["content-disposition"].to_str().unwrap().starts_with("attachment"));
    assert!(got.headers()["content-security-policy"].to_str().unwrap().contains("sandbox"));
    assert_eq!(got.text().await.unwrap(), "内容");
    assert_eq!(fetch(&bob, &file).await.status(), 404);

    let forward = json!({"client_id": "f1", "messages": [sent], "chats": [b]});
    bob.refused("POST", "/messages/forward", forward.clone(), 404).await; // cannot pass on what one cannot see
    join_all((0..3).map(|_| boss.post("/messages/forward", forward.clone()))).await;
    let copies = |c: &fan_tests::Chat| {
        let parts = c.messages.values().flat_map(|m| m["parts"].as_array().unwrap().clone());
        Some(parts.filter(|p| p["kind"] == "file").collect::<Vec<Value>>()).filter(|p| !p.is_empty())
    };
    let copies = bob.until_chat(&b, "the copy", copies).await;
    assert!(copies.len() == 1 && copies[0]["id"] != file);
    ann.delete(&format!("/messages/{sent}")).await; // recalling takes the file along, not the copy
    assert_eq!(fetch(&boss, &file).await.status(), 404);
    assert_eq!(fetch(&bob, copies[0]["id"].as_str().unwrap()).await.text().await.unwrap(), "内容");
}

#[tokio::test]
async fn deleting_a_chat_is_only_for_oneself() {
    let world = World::start().await;
    let boss = world.boss().await;
    let ann = world.newcomer(&boss, "ann", 0).await;
    let chat = ann.chat_with(&boss.id()).await;
    ann.say(&chat, "旧的").await;
    ann.delete(&format!("/chats/{chat}")).await;
    assert_eq!(ann.get(&format!("/chats/{chat}/messages?before=99")).await["messages"], json!([]));
    boss.sees(&chat, "旧的").await;
    let fresh = Page::open(world.clone(), 1, ann.secret.clone()).await;
    boss.say(&chat, "新的").await;
    fresh.sees(&chat, "新的").await;
    assert_eq!(fresh.state().chats[&chat].texts(), ["新的"]);
}

#[tokio::test]
async fn strangers_see_nothing() {
    let world = World::start().await;
    let boss = world.boss().await;
    let (ann, bob) = (world.newcomer(&boss, "ann", 0).await, world.newcomer(&boss, "bob", 1).await);
    let chat = ann.chat_with(&boss.id()).await;
    let sent = ann.say(&chat, "私密").await;
    let none = json!({});
    for (method, path, body) in [
        ("GET", format!("/chats/{chat}/messages?before=9"), none.clone()),
        ("POST", format!("/chats/{chat}/messages"), json!({"client_id": "x", "text": "x"})),
        ("PATCH", format!("/chats/{chat}"), json!({"pinned": true})),
        ("DELETE", format!("/chats/{chat}"), none.clone()),
        ("DELETE", format!("/messages/{sent}"), none.clone()),
        ("DELETE", format!("/groups/{chat}"), none.clone()),
        ("GET", "/users".into(), none.clone()),
        ("DELETE", format!("/users/{}", ann.id()), none.clone()),
        ("PATCH", format!("/users/{}", ann.id()), json!({"enabled": false})),
        ("GET", "/nothing".into(), none.clone()),
        ("GET", "/files/f%00".into(), none.clone()),
    ] {
        bob.refused(method, &path, body, 404).await;
    }
    // The administrator manages accounts and still cannot read a chat they are not in.
    let private = friends(&ann, &bob).await;
    boss.refused("GET", &format!("/chats/{private}/messages?before=9"), none, 404).await;
    // What the database cannot store does no harm.
    bob.say(&private, "a\0b").await;
    ann.sees(&private, "ab").await;
}

#[tokio::test]
async fn other_websites_cannot_act_for_the_user() {
    let world = World::start().await;
    let boss = world.boss().await;
    let own = world.url(0);
    let change = async |headers: &[(&str, &str)], body: Value| {
        let mut request =
            reqwest::Client::new().patch(format!("{own}/api/me")).header("cookie", format!("__Host-fan={}", boss.secret)).json(&body);
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        request.send().await.unwrap().status().as_u16()
    };
    let body = json!({"display_name": "被改了"});
    assert_eq!(change(&[], body.clone()).await, 403);
    assert_eq!(change(&[("x-fan", "1"), ("origin", "https://evil.example")], body.clone()).await, 403);
    assert_eq!(change(&[("x-fan", "1"), ("origin", &own)], json!({})).await, 200);
    assert_eq!(change(&[("x-fan", "1"), ("origin", &own), ("x-fan-client", "web/0.9")], json!({})).await, 426);
    let page = reqwest::get(&own).await.unwrap();
    assert!(page.headers()["content-security-policy"].to_str().unwrap().contains("frame-ancestors 'none'"));
}

#[tokio::test]
async fn sessions_end_everywhere() {
    let world = World::start().await;
    let boss = world.boss().await;
    let ann = world.newcomer(&boss, "ann", 0).await;
    let phone = world.sign_in("ann", 1).await;
    ann.post("/me/password", json!({"old": world.password, "new": "another-one-9"})).await;
    phone.until("being signed out", |s| s.signed_out.then_some(())).await;
    assert!(!ann.state().signed_out);
    boss.patch(&format!("/users/{}", ann.id()), json!({"enabled": false})).await;
    ann.until("being signed out", |s| s.signed_out.then_some(())).await;
}

#[tokio::test]
async fn guessing_passwords_is_slowed_down_across_gateways() {
    let world = World::start().await;
    let boss = world.boss().await;
    drop(world.newcomer(&boss, "ann", 0).await);
    let attempt = async |i: usize, password: &str, from: &str| {
        let request = world.anyone().post(format!("{}/api/login", world.url(i % 2))).header("x-forwarded-for", from);
        request.json(&json!({"username": "ann", "password": password})).send().await.unwrap().status().as_u16()
    };
    for i in 0..6 {
        assert_eq!(attempt(i, "wrong-one", "10.9.9.9").await, if i < 5 { 401 } else { 429 });
    }
    assert_eq!(attempt(0, &world.password, "10.9.9.9").await, 429);
    assert_eq!(attempt(1, &world.password, "10.9.9.8").await, 200); // the real user, elsewhere, is not locked out
}

#[tokio::test]
async fn a_deleted_account_leaves_quietly() {
    let world = World::start().await;
    let boss = world.boss().await;
    let ann = world.newcomer(&boss, "ann", 1).await;
    let (id, chat) = (ann.id(), ann.chat_with(&boss.id()).await);
    ann.say(&chat, "再见").await;
    boss.delete(&format!("/users/{id}")).await;
    boss.until_chat(&chat, "the new name", |c| c.people.get(&id).filter(|p| p["name"] == "已注销用户").map(drop)).await;
    assert_eq!(boss.cannot_say(&chat, 403).await, "not_friends");
    world.newcomer(&boss, "ann", 0).await; // the name is free again
}

/// Everyone writes, renames and recalls at once; pages drop off, a gateway dies and returns. In the end all see the same.
#[tokio::test]
async fn nothing_is_lost_or_doubled_when_everything_breaks() {
    let world = World::start().await;
    world.noisy.store(true, SeqCst);
    let boss = Arc::new(world.boss().await);
    let mut people = vec![boss.clone()];
    for i in 0..4 {
        people.push(Arc::new(world.newcomer(&boss, &format!("pal{i}"), i % 2).await));
    }
    let users: Vec<String> = people[1..].iter().map(|p| p.id()).collect();
    let group = boss.post("/groups", json!({"title": "混乱", "users": users})).await["id"].as_str().unwrap().to_owned();
    for p in &people {
        p.until_chat(&group, "the group", |_| Some(())).await;
    }

    let talk = async |p: &Page| {
        let mut said = Vec::new();
        for k in 0..40 {
            let text = format!("{}-{k}", p.name());
            let body = json!({"client_id": text, "text": text});
            // Like the page: the same client_id until it is answered.
            let id = loop {
                match p.send("POST", &format!("/chats/{group}/messages"), body.clone()).await {
                    Ok((200, sent)) => break sent["id"].as_str().unwrap().to_owned(),
                    Ok((status, answer)) => assert!(status >= 409, "{status} {answer}"),
                    Err(_) => tokio::time::sleep(std::time::Duration::from_millis(100)).await,
                }
            };
            said.push(text);
            if random() % 10 == 0 {
                let _ = p.send("DELETE", &format!("/messages/{id}"), json!({})).await;
                // It may or may not have happened: look.
                if world.number("SELECT count(*) FROM messages WHERE id = $1 AND recalled_at IS NOT NULL", &id).await == 1 {
                    said.pop();
                }
            }
            tokio::time::sleep(std::time::Duration::from_millis(random() % 20)).await;
        }
        said
    };
    let flicker = async |p: &Page| {
        for _ in 0..6 {
            tokio::time::sleep(std::time::Duration::from_millis(random() % 300)).await;
            p.offline();
            tokio::time::sleep(std::time::Duration::from_millis(random() % 100)).await;
            p.online();
        }
    };
    let crash = async {
        tokio::time::sleep(std::time::Duration::from_millis(400)).await;
        world.kill(1);
        tokio::time::sleep(std::time::Duration::from_millis(300)).await;
        world.run(1).await;
    };
    let rename = async {
        for i in 0..5 {
            boss.patch(&format!("/groups/{group}"), json!({"title": format!("名称{i}")})).await;
        }
    };
    let (said, ..) =
        tokio::join!(join_all(people.iter().map(|p| talk(p))), join_all(people[1..3].iter().map(|p| flicker(p))), crash, rename);
    let mut said = said.concat();
    said.sort();
    let last = world.number("SELECT last_seq FROM chats WHERE id = $1", &group).await;
    let head = world.number("SELECT head FROM scopes WHERE kind = 'chat' AND id = $1", &group).await;
    let mut shown: Option<Vec<(i64, Value, Value)>> = None;
    for p in &people {
        let chat = p.until_chat(&group, "the last version", |c| (c.rev == head).then(|| c.clone())).await;
        assert!(chat.messages.keys().copied().eq(1..=last), "messages are missing");
        let mut texts = chat.texts();
        texts.sort();
        assert_eq!(texts, said);
        let all: Vec<_> = chat.messages.iter().map(|(seq, m)| (*seq, m["id"].clone(), m["recalled"].clone())).collect();
        assert_eq!(*shown.get_or_insert_with(|| all.clone()), all);
    }
}

#[tokio::test]
async fn several_passed_on_are_one_message() {
    let world = World::start().await;
    let boss = world.boss().await;
    let (ann, bob) = (world.newcomer(&boss, "ann", 0).await, world.newcomer(&boss, "bob", 1).await);
    let (a, b) = (ann.chat_with(&boss.id()).await, bob.chat_with(&boss.id()).await);
    let file = upload(&ann, &a, "合同.txt", "text/plain", "内容".into(), 200).await["id"].as_str().unwrap().to_owned();
    let first = ann.say(&a, "登录页折成两行").await;
    let second = ann.say_with(&a, "", json!({"files": [file]})).await;
    boss.until_chat(&a, "the file", |c| find(c, |m| m["parts"][0]["kind"] == "file").map(drop)).await;
    let third = boss.say(&a, "已经改好了").await;

    // One message with who said what, whatever order they were chosen in, and the word behind it.
    let forward = json!({"client_id": "f1", "messages": [third, first, second], "chats": [b], "note": "看这个"});
    bob.refused("POST", "/messages/forward", forward.clone(), 404).await;
    join_all((0..3).map(|_| boss.post("/messages/forward", forward.clone()))).await;
    bob.sees(&b, "看这个").await;
    let record = |c: &fan_tests::Chat| find(c, |m| m["parts"][0]["kind"] == "record");
    let came = bob.until_chat(&b, "the record", record).await;
    let all = &bob.state().chats[&b].messages;
    assert_eq!(all.values().filter(|m| m["sender_kind"] == "user").count(), 2);
    let part = &came["parts"][0];
    let said: Vec<_> = part["items"].as_array().unwrap().iter().map(|i| (&i["from"]["name"], &i["parts"][0])).collect();
    assert_eq!(said.iter().map(|(name, _)| (*name).clone()).collect::<Vec<_>>(), [json!("ann"), json!("ann"), json!(boss.name())]);
    assert_eq!(part["title"], format!("ann和{}的聊天记录", boss.name()));
    assert!(said[0].1["text"] == "登录页折成两行" && said[2].1["text"] == "已经改好了" && part["items"][0]["at"].is_i64());
    assert!(!came.to_string().contains(&ann.id()), "whoever gets it learns no ids: {came}");
    // What is said in it is found, and the file in it is a copy that stays.
    let hits = bob.post("/search", json!({"text": "折成两行"})).await;
    assert!(hits.to_string().contains(came["id"].as_str().unwrap()), "{hits}");
    let copy = said[1].1["id"].as_str().unwrap().to_owned();
    ann.delete(&format!("/messages/{second}")).await;
    assert_eq!(fetch(&bob, &copy).await.text().await.unwrap(), "内容");

    // Quoted it is only its title. Passed on with others it is taken apart; one of it goes alone.
    bob.say_with(&b, "收到", json!({"reply_to": came["id"]})).await;
    let quote = boss.until_chat(&b, "the quote", |c| find(c, |m| m["quote"].is_object())).await["quote"]["part"].clone();
    assert_eq!(quote, json!({"kind": "record", "title": part["title"], "items": []}));
    let carl = world.newcomer(&bob, "carl", 0).await;
    let c = carl.chat_with(&bob.id()).await;
    let own = bob.say(&b, "我的话").await;
    bob.post("/messages/forward", json!({"client_id": "f2", "messages": [came["id"], own], "chats": [c]})).await;
    let again = carl.until_chat(&c, "a flat record", record).await["parts"][0].clone();
    assert!(again["items"].as_array().unwrap().len() == 4 && again["title"] == "群聊的聊天记录", "{again}");
    let inner = again["items"][1]["parts"][0]["id"].as_str().unwrap();
    assert!(inner != copy && fetch(&carl, inner).await.status() == 200);
    bob.post("/messages/forward", json!({"client_id": "f3", "messages": [came["id"]], "item": 2, "chats": [c]})).await;
    carl.sees(&c, "已经改好了").await;
    bob.refused("POST", "/messages/forward", json!({"client_id": "f4", "messages": [came["id"]], "item": 9, "chats": [c]}), 400).await;
    // Taken back it takes its files along.
    boss.delete(&format!("/messages/{}", came["id"].as_str().unwrap())).await;
    assert_eq!(fetch(&bob, &copy).await.status(), 404);
}
