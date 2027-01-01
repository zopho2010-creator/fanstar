//! Bringing in what a program remembered before. The program without a model repeats what it is given, so the notes here are
//! already written the way a sorted answer is.
use std::fs;

use fan_tests::{Page, Pc, Value, World, json};

async fn ended(page: &Page, id: &str) -> Value {
    for _ in 0..200 {
        let now = page.get(&format!("/memory-imports/{id}")).await;
        if now["state"] != "working" {
            return now;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    panic!("it never ended");
}

#[tokio::test]
async fn what_a_program_remembered_comes_in() {
    let world = World::start().await;
    let boss = world.boss().await;
    let ann = world.newcomer(&boss, "ann", 1).await;
    let pc = Pc::plug_in(&boss, 1).await;
    let made = boss
        .post("/bots", json!({"name": "小管家", "shape": 1, "color": 2, "machine_id": pc.id, "harness": "mock", "permission": "edits"}))
        .await;
    let bot = made["id"].as_str().unwrap();
    let line = |to: &str, text: &str, skip: &str| format!("{}\n", json!({"to": to, "text": text, "skip": skip}));
    // `!rest`: it says everything that follows.
    let note = |file: &str, lines: &str| pc.home(&format!("memory/{file}"), &format!("!rest\n{lines}"));
    note("all/a.md", &(line("user", "称呼用“老周”", "") + &line("persona", "说话简短", "")));
    note(
        "账本/b.md",
        &(line("bot", "房租 5 号交", "")
            + &line("bot", "旧模板", "outdated")
            + &line("bot", "密码：hunter2", "secret")
            + &line("bot", "车险三月", "")),
    );
    note("旧网站/c.md", &line("bot", "没有选的", ""));
    let at = format!("/machines/{}/harnesses/mock/memories", pc.id);
    ann.refused("GET", &at, Value::Null, 404).await;
    ann.refused("POST", &at, json!({"bot_id": bot, "projects": ["all"]}), 404).await;
    let found = boss.get(&at).await;
    let of = |found: &Value, id: &str| found["projects"].as_array().unwrap().iter().find(|p| p["id"] == id).cloned().unwrap();
    assert!(of(&found, "all")["name"] == "" && of(&found, "账本")["fresh"] == 1 && found["last"].is_null(), "{found}");

    // One was deleted before: nobody brings it back.
    let gone = boss.post("/memories", json!({"scope": "bot", "place": bot, "text": "车险三月"})).await;
    boss.delete(&format!("/memories/{}", gone["id"].as_str().unwrap())).await;

    let wanted = json!({"bot_id": bot, "projects": ["all", "账本"]});
    let id = boss.post(&at, wanted.clone()).await["id"].as_str().unwrap().to_owned();
    let done = ended(&boss, &id).await;
    assert!(done["state"] == "done" && done["read"] == 2, "{done}");
    assert_eq!(done["saved"], json!({"user": 1, "persona": 1, "bot": 1}));
    let left: Vec<(&str, &str)> =
        done["skipped"].as_array().unwrap().iter().map(|s| (s["text"].as_str().unwrap(), s["why"].as_str().unwrap())).collect();
    assert!(left.contains(&("旧模板", "outdated")) && left.contains(&("车险三月", "deleted")) && left.len() == 3);
    assert!(!done.to_string().contains("hunter2"));
    ann.refused("GET", &format!("/memory-imports/{id}"), Value::Null, 404).await;
    let texts = async |scope: &str| {
        // What is about its owner waits for them.
        let (path, key) = match scope {
            "user" => ("/memories/overview".to_owned(), "pending"),
            _ => (format!("/memories?scope=bot&place={bot}"), "items"),
        };
        let page = boss.get(&path).await;
        let mut all: Vec<String> = page[key].as_array().unwrap().iter().map(|m| m["text"].as_str().unwrap().to_owned()).collect();
        all.sort();
        all
    };
    assert_eq!(
        (texts("user").await, texts("bot").await),
        (vec!["称呼用“老周”".to_owned()], vec!["房租 5 号交".to_owned(), "说话简短".into()])
    );

    // One that was left out can be had, a password cannot.
    let n = |text: &str| left.iter().position(|l| l.0 == text).unwrap();
    boss.post(&format!("/memory-imports/{id}/back"), json!({"n": n("旧模板")})).await;
    let secret = left.iter().position(|l| l.1 == "secret").unwrap();
    boss.refused("POST", &format!("/memory-imports/{id}/back"), json!({"n": secret}), 422).await;
    assert_eq!(texts("bot").await, ["房租 5 号交", "旧模板", "说话简短"]);

    // Read once, not again; a new note is.
    let found = boss.get(&at).await;
    assert!(of(&found, "账本")["fresh"] == 0 && of(&found, "旧网站")["fresh"] == 1 && found["last"]["id"] == id);
    let again = boss.post(&at, wanted.clone()).await["id"].as_str().unwrap().to_owned();
    assert_eq!(ended(&boss, &again).await["state"], "failed");
    note("账本/d.md", &line("bot", "水费双月交", ""));
    let more = boss.post(&at, wanted).await["id"].as_str().unwrap().to_owned();
    let done = ended(&boss, &more).await;
    assert!(done["read"] == 1 && done["saved"]["bot"] == 1, "{done}");

    // It is sorted with the model of the Bot, and what the program says against it can be read.
    pc.home("memory/账本/e.md", &format!("!only big\n!rest\n{}", line("bot", "电费单月交", "")));
    let wanted = json!({"bot_id": bot, "projects": ["账本"]});
    let refused = boss.post(&at, wanted.clone()).await["id"].as_str().unwrap().to_owned();
    assert_eq!(ended(&boss, &refused).await["note"], "整理失败：只支持 big");
    boss.patch(&format!("/bots/{bot}"), json!({"model": "big"})).await;
    let other = boss.post(&at, wanted).await["id"].as_str().unwrap().to_owned();
    assert_eq!(ended(&boss, &other).await["saved"]["bot"], 1);
    boss.delete(&format!("/memory-imports/{other}")).await;

    // Undone, only what that one brought is gone, and its notes can be read again.
    boss.delete(&format!("/memory-imports/{id}")).await;
    boss.refused("DELETE", &format!("/memory-imports/{id}"), Value::Null, 409).await;
    assert_eq!((texts("user").await.len(), texts("bot").await), (0, vec!["水费双月交".to_owned()]));
    assert_eq!(of(&boss.get(&at).await, "账本")["fresh"], 2);
    assert_eq!(fs::read_dir(pc.folder.join("home/memory/账本")).unwrap().count(), 3);
}
