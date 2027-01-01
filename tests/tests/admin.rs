//! What administrators see of everybody, and what people tell them.
use fan_protocol::RunState;
use fan_tests::{Computer, Page, World, json};

async fn bot(owner: &Page, computer: &Computer, name: &str) -> (String, String) {
    let body = json!({"name": name, "shape": 1, "color": 2, "machine_id": computer.id, "harness": "mock", "permission": "edits"});
    let made = owner.post("/bots", body).await;
    let chat = made["chat_id"].as_str().unwrap().to_owned();
    owner.until_chat(&chat, "the chat with the Bot", |_| Some(())).await;
    (made["id"].as_str().unwrap().to_owned(), chat)
}

#[tokio::test]
async fn an_administrator_sees_every_chat_and_nobody_else_does() {
    let world = World::start().await;
    let boss = world.boss().await;
    let (ann, bob) = (world.newcomer(&boss, "ann", 1).await, world.newcomer(&boss, "bob", 0).await);
    let pc = Computer::plug_in(&ann, 1).await;
    let (id, chat) = bot(&ann, &pc, "小管家").await;
    ann.say(&chat, "整理一下账单").await;
    let (run, _) = pc.work_for(&id).await;
    pc.accept(&run, 0);
    pc.say(&run, 0, "整理好了");
    assert_eq!(boss.get("/admin/overview?from=0").await["active"], 1);
    pc.end(&run, RunState::Done);
    ann.sees(&chat, "整理好了").await;

    // Their chats, what was said, and what the Bot did for it: the administrator is in none of them.
    let users = boss.get("/admin/users").await;
    let row = users["items"].as_array().unwrap().iter().find(|u| u["id"] == ann.id().as_str()).cloned().unwrap();
    assert!(row["bots"] == 1 && row["machines"] == 1 && row["runs"] == 1 && row["messages"] == 1 && row["logins"] == 1, "{row}");
    assert!(row["invited_by"].is_string() && row["database"].as_i64().unwrap() > 0 && row.get("password").is_none(), "{row}");
    let chats = boss.get(&format!("/admin/users/{}/chats", ann.id())).await;
    let found = chats["items"].as_array().unwrap().iter().find(|c| c["id"] == chat.as_str()).cloned().unwrap();
    assert!(found["count"] == 2 && chats["bots"][0]["name"] == "小管家", "{chats}");
    let said = boss.get(&format!("/admin/chats/{chat}/messages")).await;
    assert!(said["messages"].as_array().unwrap().iter().any(|m| m.to_string().contains("整理一下账单")), "{said}");
    assert!(said["runs"][0]["id"] == run.as_str() && said["more"] == false, "{said}");
    let hits = boss.post(&format!("/admin/users/{}/search", ann.id()), json!({"text": "账单"})).await;
    assert_eq!(hits["items"][0]["chat_id"], chat.as_str());
    let whole = boss.get(&format!("/admin/runs/{run}")).await;
    assert!(whole["run"]["state"] == "done" && whole["parts"].as_array().unwrap().len() == 1, "{whole}");
    assert!(whole["record"]["inputs"][0].as_str().unwrap().contains("整理一下账单") && whole["people"][0]["id"] == ann.id().as_str());
    assert_eq!(boss.get("/admin/runs").await["items"][0]["id"], run.as_str());
    assert_eq!(boss.get("/admin/runs?state=failed").await["items"], json!([]));
    assert_eq!(boss.get(&format!("/admin/runs?user={}", bob.id())).await["items"], json!([]));

    // The usual ways stay closed for the administrator, and these for everybody else.
    boss.refused("GET", &format!("/runs/{run}/record"), json!(null), 404).await;
    boss.refused("GET", &format!("/chats/{chat}/messages?before=9"), json!(null), 404).await;
    for path in [
        "/admin/overview?from=0".to_owned(),
        "/admin/users".into(),
        format!("/admin/users/{}/chats", ann.id()),
        format!("/admin/chats/{chat}/messages"),
        "/admin/runs".into(),
        format!("/admin/runs/{run}"),
        format!("/admin/runs/{run}/steps/0"),
        "/admin/files/f_x".into(),
        "/admin/feedback".into(),
    ] {
        bob.refused("GET", &path, json!(null), 404).await;
    }
    bob.refused("POST", &format!("/admin/users/{}/search", ann.id()), json!({"text": "账单"}), 404).await;
    bob.refused("GET", "/admin/feedback/fb_x", json!(null), 404).await;
    bob.refused("PATCH", "/admin/feedback/fb_x", json!({"done": true}), 404).await;
}

#[tokio::test]
async fn feedback_reaches_the_administrator_and_gets_an_answer() {
    let world = World::start().await;
    let boss = world.boss().await;
    let (ann, bob) = (world.newcomer(&boss, "ann", 1).await, world.newcomer(&boss, "bob", 0).await);
    let pc = Computer::plug_in(&ann, 1).await;
    let (id, chat) = bot(&ann, &pc, "开发助手").await;
    ann.say(&chat, "登录修好了吗").await;
    let (run, _) = pc.work_for(&id).await;
    pc.accept(&run, 0);
    pc.say(&run, 0, "测试全部通过");
    pc.end(&run, RunState::Done);
    ann.sees(&chat, "测试全部通过").await;
    let message = ann.state().chats[&chat].messages.values().find(|m| m["sender_id"] == id.as_str()).unwrap()["id"].clone();

    let body = json!({"client_id": "one", "kind": "problem", "text": "其实没有通过", "message_id": message, "version": "abc"});
    let sent = ann.post("/feedback", body.clone()).await["id"].as_str().unwrap().to_owned();
    assert_eq!(ann.post("/feedback", body.clone()).await["id"], sent.as_str()); // tapped twice
    // Nobody attaches what they cannot see.
    bob.refused("POST", "/feedback", json!({"client_id": "x", "kind": "problem", "text": "x", "message_id": message}), 404).await;
    bob.refused("POST", "/feedback", json!({"client_id": "x", "kind": "other", "text": "x"}), 400).await;

    let path = format!("/feedback/{sent}/pictures");
    let url = format!("{}/api{path}", world.url(1));
    let png = b"\x89PNG\r\n\x1a\nxxxx".to_vec();
    let put = async |page: &Page, kind: &str| {
        page.http.put(&url).header("content-type", kind).body(png.clone()).send().await.unwrap().status().as_u16()
    };
    assert_eq!((put(&ann, "image/png").await, put(&ann, "text/html").await, put(&bob, "image/png").await), (200, 400, 404));
    assert_eq!(ann.download(&format!("{path}/0")).await, (200, png.clone()));
    assert_eq!(boss.download(&format!("{path}/0")).await.0, 200);
    assert_eq!((bob.download(&format!("{path}/0")).await.0, ann.download(&format!("{path}/1")).await.0), (404, 404));

    let all = boss.get("/admin/feedback").await;
    let row = &all["items"][0];
    assert!(row["run_id"] == run.as_str() && row["chat_id"] == chat.as_str() && row["pictures"] == 1 && row["user"].is_string(), "{all}");
    assert_eq!(boss.get("/admin/overview?from=0").await["feedback"], 1);
    let one = boss.get(&format!("/admin/feedback/{sent}")).await;
    assert!(one["message"]["parts"].to_string().contains("测试全部通过") && one["text"] == "其实没有通过", "{one}");
    boss.patch(&format!("/admin/feedback/{sent}"), json!({"reply": "已修复", "done": true})).await;
    let mine = ann.get("/feedback").await;
    assert!(mine["items"][0]["state"] == "done" && mine["items"][0]["reply"] == "已修复", "{mine}");
    assert_eq!(boss.get("/admin/feedback").await["items"], json!([]));
    assert_eq!(boss.get("/admin/feedback?state=done").await["items"].as_array().unwrap().len(), 1);
    assert_eq!(bob.get("/feedback").await["items"], json!([]));

    // With the account goes what they sent.
    boss.delete(&format!("/users/{}", ann.id())).await;
    assert_eq!(world.number("SELECT count(*) FROM feedback WHERE user_id = $1", &ann.id()).await, 0);
}
