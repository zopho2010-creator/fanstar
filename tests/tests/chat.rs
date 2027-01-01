//! Finding messages again, voice, reactions, stickers, the order of the list, read-only users, and numbers for administrators.
use std::{sync::Arc, time::Duration};

use fan_protocol::RunState;
use fan_tests::{Computer, FakeApi, Page, Value, World, json};

async fn friends(ann: &Page, bob: &Page) -> String {
    ann.post("/friend-requests", json!({"username": bob.name()})).await;
    bob.post("/friend-requests", json!({"username": ann.name()})).await;
    ann.chat_with(&bob.id()).await
}
/// Where it was found: the texts, or names of files, newest first.
async fn found(page: &Page, text: &str, more: Value) -> Vec<String> {
    let mut body = json!({"text": text});
    body.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    let answer = page.post("/search", body).await;
    let name = if more.get("kind").is_some() { "name" } else { "text" };
    answer["items"].as_array().unwrap().iter().map(|i| i[name].as_str().unwrap().to_owned()).collect()
}
async fn upload(page: &Page, chat: &str, name: &str, mime: &str, more: &str) -> Value {
    let url = format!("{}/api/files?chat_id={chat}&name={name}{more}", page.world.url(page.i));
    let answer = page.http.post(url).header("content-type", mime).body(format!("content of {name}")).send().await.unwrap();
    assert_eq!(answer.status(), 200);
    answer.json().await.unwrap()
}
fn reactions(message: &Value) -> Vec<(String, Vec<String>)> {
    let users = |r: &Value| r["users"].as_array().unwrap().iter().map(|u| u.as_str().unwrap().to_owned()).collect();
    message["reactions"].as_array().into_iter().flatten().map(|r| (r["emoji"].as_str().unwrap().to_owned(), users(r))).collect()
}
async fn bot(owner: &Page, pc: &Computer) -> (String, String) {
    let body = json!({"name": "助手", "shape": 1, "color": 2, "machine_id": pc.id, "harness": "mock", "permission": "full"});
    let made = owner.post("/bots", body).await;
    let chat = made["chat_id"].as_str().unwrap().to_owned();
    owner.until_chat(&chat, "the chat with the Bot", |_| Some(())).await;
    (made["id"].as_str().unwrap().to_owned(), chat)
}

#[tokio::test]
async fn search_finds_only_what_one_can_see() {
    let world = World::start().await;
    let boss = world.boss().await;
    let (ann, bob, eve) =
        (world.newcomer(&boss, "ann", 0).await, world.newcomer(&boss, "bob", 1).await, world.newcomer(&boss, "eve", 1).await);
    let chat = friends(&ann, &bob).await;
    for text in ["今天把登录页面改好了", "Fan 的 Login page 也好了", "登录之后的页面还没做", "it's a \\ 'quote'"] {
        ann.say(&chat, text).await;
    }
    bob.sees(&chat, "登录之后的页面还没做").await;
    // In the middle of a word, one letter, several words, any case, and signs that mean something to the database.
    assert_eq!(found(&bob, "录页", json!({})).await, ["今天把登录页面改好了"]);
    assert_eq!(found(&bob, "登录", json!({})).await, ["登录之后的页面还没做", "今天把登录页面改好了"]);
    assert_eq!(found(&bob, "做", json!({})).await, ["登录之后的页面还没做"]);
    assert_eq!(found(&bob, "页面 登录 改好", json!({})).await, ["今天把登录页面改好了"]);
    assert_eq!(found(&bob, "lOGIN", json!({})).await, ["Fan 的 Login page 也好了"]);
    assert_eq!(found(&bob, "\\ 'quote'", json!({})).await, ["it's a \\ 'quote'"]);
    for nothing in ["录登", "登录页面还没做", " ", "%", "' | 'a"] {
        assert!(found(&bob, nothing, json!({})).await.is_empty(), "{nothing}");
    }
    // Nobody else's.
    assert!(found(&eve, "登录", json!({})).await.is_empty());
    assert!(found(&eve, "登录", json!({"chat_id": chat})).await.is_empty());
    assert!(found(&boss, "登录", json!({})).await.is_empty(), "an administrator sees no chats either");

    let file = upload(&ann, &chat, "%E7%99%BB%E5%BD%95%E6%B5%81%E7%A8%8B.pdf", "application/pdf", "").await;
    assert!(found(&bob, "流程", json!({"kind": "files"})).await.is_empty(), "not sent yet");
    let sent = ann.say_with(&chat, "", json!({"files": [file["id"]]})).await;
    assert_eq!(found(&bob, "录流", json!({"kind": "files"})).await, ["登录流程.pdf"]);
    ann.delete(&format!("/messages/{}", sent)).await;
    assert!(found(&bob, "流程", json!({"kind": "files"})).await.is_empty(), "taken back");

    // Cleared: gone for the one who did it, still there for the other.
    bob.delete(&format!("/chats/{chat}")).await;
    assert!(found(&bob, "登录", json!({})).await.is_empty());
    assert_eq!(found(&ann, "登录", json!({})).await.len(), 2);

    // Who joins a group finds what was said from then on; who left finds nothing.
    friends(&ann, &eve).await;
    let group = ann.post("/groups", json!({"title": "项目", "users": [bob.id()], "bots": []})).await["id"].as_str().unwrap().to_owned();
    ann.say(&group, "登录以前说的").await;
    ann.post(&format!("/groups/{group}/members"), json!({"users": [eve.id()], "bots": []})).await;
    ann.say(&group, "登录以后说的").await;
    eve.sees(&group, "登录以后说的").await;
    assert_eq!(found(&eve, "登录", json!({"chat_id": group})).await, ["登录以后说的"]);
    assert_eq!(found(&bob, "登录", json!({"chat_id": group})).await.len(), 2);
    ann.delete(&format!("/groups/{group}/members/user/{}", eve.id())).await;
    assert!(found(&eve, "登录", json!({})).await.is_empty());
}

#[tokio::test]
async fn names_are_found_as_one_knows_them() {
    let world = World::start().await;
    let boss = world.boss().await;
    let (ann, bob, eve) =
        (world.newcomer(&boss, "ann", 0).await, world.newcomer(&boss, "bob", 1).await, world.newcomer(&boss, "eve", 1).await);
    let pc = Computer::plug_in(&ann, 1).await;
    let (id, chat) = bot(&ann, &pc).await;
    let direct = friends(&ann, &bob).await;
    let group =
        ann.post("/groups", json!({"title": "登录页改版", "users": [bob.id()], "bots": []})).await["id"].as_str().unwrap().to_owned();
    let names = async |page: &Page, text: &str| page.post("/search", json!({"kind": "names", "text": text})).await["items"].clone();

    let shown = names(&ann, "录页").await;
    assert_eq!(shown, json!([{"kind": "group", "id": group, "chat_id": group, "name": "登录页改版"}]));
    assert_eq!(names(&bob, "改版 登录").await[0]["id"], *group);
    assert_eq!(names(&ann, "助").await, json!([{"kind": "bot", "id": id, "chat_id": chat, "name": "助手", "username": null}]));
    // The name I gave, what they call themselves, and the name they sign in with.
    ann.patch(&format!("/contacts/user/{}", bob.id()), json!({"remark": "老周"})).await;
    for text in ["老周", &bob.name().to_uppercase()] {
        let shown = names(&ann, text).await;
        assert_eq!((shown[0]["name"].as_str(), shown[0]["chat_id"].as_str()), (Some("老周"), Some(direct.as_str())), "{text}: {shown}");
    }
    // Nobody finds strangers this way, nor groups they are not in, nor other people's Bots.
    for text in ["老周", "登录", "助手", &bob.name(), &ann.name()] {
        assert_eq!(names(&eve, text).await, json!([]), "{text}");
    }
    assert_eq!(names(&bob, "助手").await, json!([]));
    assert_eq!(names(&ann, " ").await, json!([]));
}

#[tokio::test]
async fn a_long_list_of_results_comes_in_pages() {
    let world = World::start().await;
    let boss = world.boss().await;
    let ann = world.newcomer(&boss, "ann", 1).await;
    let chat = ann.chat_with(&boss.id()).await;
    for i in 0..45 {
        ann.say(&chat, &format!("第 {i} 次周报")).await;
    }
    let first = boss.post("/search", json!({"text": "周报"})).await;
    assert_eq!((first["items"].as_array().unwrap().len(), first["items"][0]["text"].as_str().unwrap()), (30, "第 44 次周报"));
    let second = boss.post("/search", json!({"text": "周报", "before": first["next"]})).await;
    assert_eq!((second["items"].as_array().unwrap().len(), second["items"][0]["text"].as_str().unwrap()), (15, "第 14 次周报"));
    assert!(second["next"].is_null());
    assert!(second["items"][14]["seq"].is_number() && second["items"][14]["chat_id"] == *chat);
}

#[tokio::test]
async fn reactions_belong_to_the_message() {
    let world = World::start().await;
    let boss = world.boss().await;
    let (ann, bob, eve) =
        (world.newcomer(&boss, "ann", 0).await, world.newcomer(&boss, "bob", 1).await, world.newcomer(&boss, "eve", 1).await);
    let chat = friends(&ann, &bob).await;
    let id = ann.say(&chat, "票买好了").await;
    bob.sees(&chat, "票买好了").await;
    let path = format!("/messages/{id}/reactions");
    let before = bob.state();
    let shows = async |page: &Page, wanted: Vec<(&str, Vec<String>)>| {
        let wanted: Vec<(String, Vec<String>)> = wanted.into_iter().map(|(e, u)| (e.to_owned(), u)).collect();
        page.until_chat(&chat, &format!("reactions {wanted:?}"), |c| {
            c.messages.values().any(|m| m["id"] == *id && reactions(m) == wanted).then_some(())
        })
        .await;
    };
    ann.post(&path, json!({"emoji": "👍", "on": true})).await;
    bob.post(&path, json!({"emoji": "👍", "on": true})).await;
    bob.post(&path, json!({"emoji": "👍", "on": true})).await; // sent twice counts once
    bob.post(&path, json!({"emoji": "❤️", "on": true})).await;
    shows(&ann, vec![("👍", vec![ann.id(), bob.id()]), ("❤️", vec![bob.id()])]).await;
    bob.post(&path, json!({"emoji": "👍", "on": false})).await;
    ann.post(&path, json!({"emoji": "👍", "on": false})).await;
    shows(&bob, vec![("❤️", vec![bob.id()])]).await;
    // It is no message: nothing is unread, and the list of chats does not move.
    let after = bob.state();
    assert_eq!(after.chats[&chat].info["last_seq"], before.chats[&chat].info["last_seq"]);
    assert_eq!(after.prefs[&chat], before.prefs[&chat]);
    // Both at once on different gateways, and one of them hears of it only after being away.
    bob.offline();
    let both =
        async |on: bool| tokio::join!(ann.post(&path, json!({"emoji": "🎉", "on": on})), bob.post(&path, json!({"emoji": "🎉", "on": on})));
    for on in [true, false, true] {
        both(on).await;
    }
    ann.post(&path, json!({"emoji": "❤️", "on": true})).await;
    bob.online();
    for page in [&ann, &bob] {
        page.until_chat(&chat, "both", |c| {
            let all = c.messages.values().find(|m| m["id"] == *id).map(reactions)?;
            (all.len() == 2 && all.iter().all(|(_, users)| users.len() == 2)).then_some(())
        })
        .await;
    }
    for emoji in ["❤️", "🎉"] {
        ann.post(&path, json!({"emoji": emoji, "on": false})).await;
        bob.post(&path, json!({"emoji": emoji, "on": false})).await;
    }
    bob.post(&path, json!({"emoji": "❤️", "on": true})).await;
    shows(&bob, vec![("❤️", vec![bob.id()])]).await;
    eve.refused("POST", &path, json!({"emoji": "👍", "on": true}), 404).await;
    bob.refused("POST", &path, json!({"emoji": "好", "on": true}), 422).await;
    ann.patch(&format!("/contacts/user/{}", bob.id()), json!({"blocked": true})).await;
    bob.refused("POST", &path, json!({"emoji": "👍", "on": true}), 403).await;
    ann.patch(&format!("/contacts/user/{}", bob.id()), json!({"blocked": false})).await;
    ann.delete(&format!("/messages/{id}")).await;
    shows(&bob, vec![]).await;
}

#[tokio::test]
async fn a_bot_hears_of_voice_and_not_of_reactions() {
    let world = World::start().await;
    let boss = world.boss().await;
    let pc = Computer::plug_in(&boss, 1).await;
    let (id, chat) = bot(&boss, &pc).await;
    let voice = upload(&boss, &chat, "voice.webm", "audio/webm;codecs=opus", "&seconds=12").await;
    assert!(voice["seconds"] == 12 && voice["mime"] == "audio/webm");
    let long = boss
        .http
        .post(format!("{}/api/files?chat_id={chat}&name=v.webm&seconds=301", world.url(1)))
        .header("content-type", "audio/webm")
        .body("x")
        .send()
        .await
        .unwrap();
    assert_eq!((long.status().as_u16(), long.json::<Value>().await.unwrap()["code"].as_str()), (400, Some("voice_too_long")));
    // A length alone makes no recording.
    let other = upload(&boss, &chat, "a.zip", "application/zip", "&seconds=12").await;
    assert!(other["seconds"].is_null() && other["mime"] == "application/octet-stream");
    let sent = boss.say_with(&chat, "", json!({"files": [voice["id"]]})).await;
    let order = pc.answer(&id, "听到了").await;
    assert_eq!(order.text(), "[语音 12 秒]");
    assert_eq!((order.inputs[0].files.len(), order.inputs[0].files[0].mime.as_str()), (1, "audio/webm"));
    boss.sees(&chat, "听到了").await;
    boss.post(&format!("/messages/{}/reactions", sent), json!({"emoji": "🎉", "on": true})).await;
    pc.nothing_for(&id).await;
    boss.say(&chat, "继续").await;
    let next = pc.answer(&id, "好").await;
    assert_eq!(next.text(), "继续");
    assert!(found(&boss, "voice", json!({"kind": "files"})).await.is_empty(), "a recording is not a file one looks for");
}

/// Between people only when asked, for a Bot on the way; the first words stay and go along.
#[tokio::test]
async fn voice_is_written_down() {
    let world = World::start().await;
    let boss = world.boss().await;
    let (ann, bob) = (world.newcomer(&boss, "ann", 0).await, world.newcomer(&boss, "bob", 1).await);
    let pc = Computer::plug_in(&boss, 1).await;
    let (id, with_bot) = bot(&boss, &pc).await;
    let chat = friends(&ann, &bob).await;
    let record = async |page: &Page, chat: &str, body: &'static str| {
        let url = format!("{}/api/files?chat_id={chat}&name=v.webm&seconds=3", page.world.url(page.i));
        page.http.post(url).header("content-type", "audio/webm").body(body).send().await.unwrap().json::<Value>().await.unwrap()["id"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    let words = |page: &Page, chat: &str| page.state().chats[chat].messages.values().last().unwrap()["parts"][0]["text"].clone();

    let first = record(&ann, &chat, "talk").await;
    let sent = ann.say_with(&chat, "", json!({"files": [first]})).await;
    bob.until_chat(&chat, "the recording", |c| c.messages.values().any(|m| m["parts"][0]["seconds"] == 3).then_some(())).await;
    assert_eq!(bob.refused("POST", &format!("/files/{first}/text"), json!({}), 409).await, "no_speech");

    // Only an administrator sets it, it is tried first, and the key never comes back.
    let api = FakeApi::start().await;
    let set = |key: Option<&str>, model: &str| {
        let mut service = json!({"base_url": format!("{}/audio/transcriptions", api.url()), "model": model});
        key.inspect(|key| service["key"] = json!(key));
        json!({ "service": service })
    };
    let there = |model: &str| json!({"base_url": format!("{}/v1", api.url()), "model": model, "key": true});
    assert_eq!(ann.refused("PUT", "/settings/speech", set(Some(&api.key), "whisper"), 404).await, "not_found");
    assert_eq!(boss.refused("PUT", "/settings/speech", set(Some("sk-wrong"), "whisper"), 409).await, "bad_key");
    assert_eq!(boss.refused("PUT", "/settings/speech", set(Some(&api.key), "nothing"), 409).await, "no_model");
    assert_eq!(boss.get("/server").await["speech"], Value::Null);
    assert_eq!(boss.put("/settings/speech", set(Some(&api.key), "picky")).await["unsure"], "no speech found");
    assert_eq!(boss.get("/server").await["speech"], there("picky"));
    // The key stays as long as the host does, and it belongs to nobody's own APIs.
    assert_eq!(boss.put("/settings/speech", set(None, "whisper")).await["unsure"], Value::Null);
    assert_eq!(boss.get("/server").await["speech"], there("whisper"));
    boss.refused("PUT", "/settings/speech", json!({"api_id": null}), 422).await;
    assert_eq!(boss.get("/server").await["speech"], there("whisper"), "a page from before turns nothing off");
    let elsewhere = json!({"service": {"base_url": "https://elsewhere.example/v1", "model": "whisper"}});
    assert_eq!(boss.refused("PUT", "/settings/speech", elsewhere, 422).await, "key_needed");
    assert!(boss.state().apis.is_empty());

    // Who is not in the chat cannot; both people see the words, asked for by either, also twice at once.
    assert_eq!(boss.refused("POST", &format!("/files/{first}/text"), json!({}), 404).await, "not_found");
    assert!(api.heard().is_empty(), "nothing is written down unasked between people");
    let path = format!("/files/{first}/text");
    let both = tokio::join!(ann.post(&path, json!({})), bob.post(&path, json!({})));
    assert!(both.0["text"] == "帮我看看登录页" && both.0 == both.1);
    let times = api.heard().len();
    ann.post(&path, json!({})).await;
    assert_eq!(api.heard(), vec![true; times], "written down once and kept");
    for page in [&ann, &bob] {
        page.until_chat(&chat, "the words", |c| c.messages.values().any(|m| m["parts"][0]["text"] == "帮我看看登录页").then_some(())).await;
    }
    assert_eq!(found(&bob, "登录页", json!({})).await.len(), 1);
    let quiet = record(&ann, &chat, "silence").await;
    assert_eq!(ann.refused("POST", &format!("/files/{quiet}/text"), json!({}), 409).await, "nothing_said");

    // Said instead of typed: the words come back to whoever spoke, and nothing is kept.
    let dictate = async |kind: &str, body: &'static str| {
        let sent = ann.http.post(format!("{}/api/speech", world.url(ann.i))).header("content-type", kind).body(body).send().await.unwrap();
        (sent.status().as_u16(), sent.json::<Value>().await.unwrap())
    };
    let before: i64 = fan_tests::sqlx::query_scalar("SELECT count(*) FROM files").fetch_one(&world.db).await.unwrap();
    assert_eq!(dictate("audio/webm;codecs=opus", "talk").await, (200, json!({"text": "帮我看看登录页"})));
    for (kind, body, status, code) in [("audio/webm", "silence", 409, "nothing_said"), ("text/plain", "talk", 400, "invalid")] {
        let (got, fail) = dictate(kind, body).await;
        assert_eq!((got, &fail["code"]), (status, &json!(code)));
    }
    let after: i64 = fan_tests::sqlx::query_scalar("SELECT count(*) FROM files").fetch_one(&world.db).await.unwrap();
    assert_eq!(after, before);

    // A Bot reads the words. When it cannot be done the message goes anyway.
    let voice = record(&boss, &with_bot, "talk").await;
    boss.say_with(&with_bot, "", json!({"files": [voice]})).await;
    assert_eq!(pc.answer(&id, "好").await.text(), "[语音 3 秒] 帮我看看登录页");
    boss.sees(&with_bot, "好").await;
    let voice = record(&boss, &with_bot, "silence").await;
    boss.say_with(&with_bot, "", json!({"files": [voice]})).await;
    assert_eq!(pc.answer(&id, "没声音").await.text(), "[语音 3 秒]");
    boss.sees(&with_bot, "没声音").await;

    // So it is with one among several that are passed on together. Between people it stays as it is until somebody asks.
    let with_ann = ann.chat_with(&boss.id()).await;
    let voice = record(&ann, &with_ann, "talk").await;
    let (spoken, typed) = (ann.say_with(&with_ann, "", json!({"files": [voice]})).await, ann.say(&with_ann, "听一下").await);
    boss.sees(&with_ann, "听一下").await;
    let with_bob = bob.chat_with(&boss.id()).await;
    boss.post("/messages/forward", json!({"messages": [spoken, typed], "chats": [with_bob], "client_id": "fp"})).await;
    let inside =
        |c: &fan_tests::Chat| c.messages.values().map(|m| m["parts"][0]["items"][0]["parts"][0].clone()).find(|p| p["seconds"] == 3);
    let copy = bob.until_chat(&with_bob, "the recording in it", inside).await;
    assert_eq!(copy["text"], Value::Null);
    bob.post(&format!("/files/{}/text", copy["id"].as_str().unwrap()), json!({})).await;
    bob.until_chat(&with_bob, "its words", |c| inside(c).filter(|p| p["text"] == "帮我看看登录页").map(drop)).await;
    boss.post("/messages/forward", json!({"messages": [spoken, typed], "chats": [with_bot], "client_id": "fb"})).await;
    let read = pc.answer(&id, "听了").await.text();
    assert!(read.contains("ann：[语音 3 秒] 帮我看看登录页\nann：听一下"), "{read}");

    // Words go along when it is passed on; turned off, nothing is offered.
    let (carl, times) = (world.newcomer(&ann, "carl", 1).await, api.heard().len());
    let other = carl.chat_with(&ann.id()).await;
    ann.post("/messages/forward", json!({"messages": [sent], "chats": [other], "client_id": "fw"})).await;
    carl.until_chat(&other, "the forwarded words", |c| {
        c.messages.values().any(|m| m["parts"][0]["text"] == "帮我看看登录页").then_some(())
    })
    .await;
    assert_eq!((api.heard().len(), words(&carl, &other)), (times, json!("帮我看看登录页")));
    boss.put("/settings/speech", json!({"service": null})).await;
    assert_eq!(boss.get("/server").await["speech"], Value::Null);
    assert_eq!(ann.refused("POST", &format!("/files/{quiet}/text"), json!({}), 409).await, "no_speech");
}

#[tokio::test]
async fn stickers_are_kept_and_sent_again() {
    let world = World::start().await;
    let boss = world.boss().await;
    let (ann, bob) = (world.newcomer(&boss, "ann", 0).await, world.newcomer(&boss, "bob", 1).await);
    let chat = friends(&ann, &bob).await;
    let picture = upload(&ann, &chat, "cat.png", "image/png", "&width=100&height=80").await;
    let sent = ann.say_with(&chat, "", json!({"files": [picture["id"]]})).await;
    bob.until_chat(&chat, "the picture", |c| (c.messages.values().any(|m| m["id"] == *sent)).then_some(())).await;
    for _ in 0..2 {
        bob.post("/stickers", json!({"file_id": picture["id"]})).await;
    }
    ann.delete(&format!("/messages/{}", sent)).await; // the sticker stays
    let mine = bob.get("/stickers").await["items"].as_array().unwrap().clone();
    assert_eq!((mine.len(), mine[0]["width"].as_i64()), (1, Some(100)));
    let id = mine[0]["id"].as_str().unwrap();
    let bytes = bob.http.get(format!("{}/api/stickers/{id}", world.url(0))).send().await.unwrap();
    assert_eq!((bytes.status().as_u16(), bytes.bytes().await.unwrap().as_ref()), (200, b"content of cat.png".as_slice()));
    ann.refused("GET", &format!("/stickers/{id}"), json!({}), 404).await;
    ann.refused("POST", &format!("/stickers/{id}/use"), json!({"chat_id": chat}), 404).await;
    ann.refused("POST", "/stickers", json!({"file_id": picture["id"]}), 404).await;
    let part = bob.post(&format!("/stickers/{id}/use"), json!({"chat_id": chat})).await;
    bob.say_with(&chat, "", json!({"files": [part["id"]]})).await;
    ann.until_chat(&chat, "the sticker", |c| c.messages.values().any(|m| m["parts"][0]["name"] == "cat.png").then_some(())).await;
    bob.delete(&format!("/stickers/{id}")).await;
    assert!(bob.get("/stickers").await["items"].as_array().unwrap().is_empty());
    let file = ann.http.get(format!("{}/api/files/{}", world.url(1), part["id"].as_str().unwrap())).send().await.unwrap();
    assert_eq!(file.status(), 200);
}

#[tokio::test]
async fn pinned_chats_keep_their_order() {
    let world = World::start().await;
    let boss = world.boss().await;
    let others = [world.newcomer(&boss, "ann", 0).await, world.newcomer(&boss, "bob", 1).await, world.newcomer(&boss, "eve", 1).await];
    let mut chats = Vec::new();
    for other in &others {
        chats.push(boss.chat_with(&other.id()).await);
    }
    let order = |s: &fan_tests::State| -> Vec<(bool, Option<i64>)> {
        chats.iter().map(|c| (s.prefs[c]["pinned"] == true, s.prefs[c]["sort"].as_i64())).collect()
    };
    boss.put("/chats/pinned", json!({"ids": [chats[2], chats[0]]})).await;
    boss.until("the order", |s| (order(s) == [(true, Some(2)), (false, None), (true, Some(1))]).then_some(())).await;
    // Reading and muting leave it; unpinned and pinned again, it is new.
    boss.patch(&format!("/chats/{}", chats[0]), json!({"muted": true})).await;
    boss.patch(&format!("/chats/{}", chats[2]), json!({"pinned": false})).await;
    boss.patch(&format!("/chats/{}", chats[2]), json!({"pinned": true})).await;
    boss.until("the order", |s| (order(s) == [(true, Some(2)), (false, None), (true, None)]).then_some(())).await;
    // Only one's own list.
    others[0].put("/chats/pinned", json!({"ids": [chats[1]]})).await;
    assert_eq!(world.number("SELECT count(*) FROM chat_prefs WHERE chat_id = $1 AND pinned", &chats[1]).await, 0);
}

#[tokio::test]
async fn every_request_can_be_followed_and_is_counted() {
    let world = World::start().await;
    let boss = world.boss().await;
    let ann = world.newcomer(&boss, "ann", 1).await;
    let pc = Computer::plug_in(&boss, 1).await;
    let (id, chat) = bot(&boss, &pc).await;
    let url = format!("{}/api/chats/{chat}/messages", world.url(0));
    let sent = boss
        .http
        .post(url)
        .header("x-request-id", "follow-me-1234")
        .json(&json!({"client_id": "x", "text": "机密内容"}))
        .send()
        .await
        .unwrap();
    assert_eq!(sent.headers()["x-request-id"], "follow-me-1234");
    let (run, _) = pc.work_for(&id).await;
    assert_eq!(world.number("SELECT count(*) FROM runs WHERE id = $1 AND trace = 'follow-me-1234'", &run).await, 1);
    pc.accept(&run, 0);
    pc.report(&run, RunState::Failed, |r| r.reason = Some("quota".into()));
    boss.runs(&chat, &id, &["failed"]).await;
    // One that nobody could write into a log as it likes.
    let odd = boss.http.get(format!("{}/api/health", world.url(0))).header("x-request-id", "a b\u{22}c d e f g").send().await.unwrap();
    assert!(odd.headers()["x-request-id"].to_str().unwrap().starts_with("q_"));

    ann.refused("GET", "/server", json!({}), 404).await;
    ann.refused("PUT", "/settings/lines", json!({"lines": ["x"]}), 404).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    let report = boss.get("/server?days=1").await;
    assert!(report["counts"]["requests"]["ok"].as_i64() > Some(0) && report["counts"]["answers"].is_object(), "{report}");
    assert!(report["counts"]["messages"].is_object() && report["machines"] == json!({"online": 1, "all": 1}));
    assert_eq!(report["runs"], json!([{"state": "failed", "reason": "quota", "count": 1}]));
    let log = std::fs::read_to_string(world.folder.join("log.txt")).unwrap();
    assert!(log.contains("follow-me-1234") && log.contains(&run));
    assert!(!log.contains("机密内容") && !report.to_string().contains("机密内容"));
}

#[tokio::test]
async fn lines_are_ones_own_or_those_of_the_administrator() {
    let world: Arc<World> = World::start().await;
    let boss = world.boss().await;
    let own = json!(["正在给花浇水", "马上"]);
    boss.patch("/me", json!({"preferences": {"lines": own}})).await;
    boss.until("my lines", |s| (s.me["preferences"]["lines"] == own).then_some(())).await;
    assert!(boss.get("/server").await["lines"].as_array().unwrap().len() > 3);
    boss.put("/settings/lines", json!({"lines": [" 在路上 ", ""]})).await;
    assert_eq!(boss.get("/server").await["lines"], json!(["在路上"]));
    boss.put("/settings/lines", json!({"lines": []})).await;
    assert!(boss.get("/server").await["lines"].as_array().unwrap().len() > 3);
}

#[tokio::test]
async fn how_a_bot_moves_while_one_waits_is_set_by_the_administrator() {
    let world: Arc<World> = World::start().await;
    let boss = world.boss().await;
    let ann = world.newcomer(&boss, "ann", 0).await;
    assert_eq!(boss.get("/server").await["motion"], "hop");
    ann.refused("PUT", "/settings/motion", json!({"motion": "roll"}), 404).await;
    boss.refused("PUT", "/settings/motion", json!({"motion": "fly"}), 422).await;
    boss.put("/settings/motion", json!({"motion": "any"})).await;
    assert_eq!(boss.get("/server").await["motion"], "any");
}

#[tokio::test]
async fn file_search_pages_keep_all_files_of_one_message() {
    let world = World::start().await;
    let boss = world.boss().await;
    let ann = world.newcomer(&boss, "ann", 1).await;
    let chat = boss.chat_with(&ann.id()).await;
    let mut ids = Vec::new();
    for i in 0..35 {
        let f = upload(&boss, &chat, &format!("report-{i:02}.txt"), "text/plain", "").await;
        ids.push(f["id"].as_str().unwrap().to_owned());
    }
    for chunk in ids.chunks(10) {
        boss.say_with(&chat, "", json!({"files": chunk})).await;
    }
    let first = ann.post("/search", json!({"kind": "files", "text": "report"})).await;
    let first_items = first["items"].as_array().unwrap();
    assert_eq!(first_items.len(), 30);
    let second = ann.post("/search", json!({"kind": "files", "text": "report", "before": first["next"]})).await;
    let second_items = second["items"].as_array().unwrap();
    assert_eq!(second_items.len(), 5);
    assert!(second["next"].is_null());
    let mut names: Vec<String> = first_items.iter().chain(second_items).map(|i| i["name"].as_str().unwrap().to_owned()).collect();
    names.sort();
    names.dedup();
    assert_eq!(names.len(), 35, "pagination must not skip files in the same message");
}

#[tokio::test]
async fn reaction_limit_sticker_type_and_voice_length_are_checked() {
    let world = World::start().await;
    let boss = world.boss().await;
    let ann = world.newcomer(&boss, "ann", 1).await;
    let chat = boss.chat_with(&ann.id()).await;
    let msg = boss.say(&chat, "hello").await;
    let path = format!("/messages/{msg}/reactions");
    let emojis = ["😀", "😁", "😂", "🤣", "😃", "😄", "😅", "😆", "😉", "😊", "😋", "😎", "😍", "😘", "🥰", "😗", "😙", "😚", "🙂", "🤗"];
    for emoji in emojis {
        boss.post(&path, json!({"emoji": emoji, "on": true})).await;
    }
    boss.post(&path, json!({"emoji": emojis[0], "on": true})).await; // still allowed when already on the message
    let too_many = boss.refused("POST", &path, json!({"emoji": "🤩", "on": true}), 400).await;
    assert_eq!(too_many, "too_many");

    let doc = upload(&boss, &chat, "notes.txt", "text/plain", "").await;
    let bad = boss.refused("POST", "/stickers", json!({"file_id": doc["id"]}), 400).await;
    assert_eq!(bad, "bad_image");

    let zero = boss
        .http
        .post(format!("{}/api/files?chat_id={chat}&name=v.webm&seconds=0", world.url(0)))
        .header("content-type", "audio/webm")
        .body("x")
        .send()
        .await
        .unwrap();
    assert_eq!((zero.status().as_u16(), zero.json::<Value>().await.unwrap()["code"].as_str()), (400, Some("invalid")));
}
