//! Does a real program work in fan at all? With the program and the account this computer has: updates it first if asked to, then talks,
//! writes a file and goes on with the same conversation. It uses up quota, so nothing starts it by itself:
//! `cargo run -p fan-tests --example harness_trial -- codex [update] [a model]`. Or one that is added by its command, as on the page:
//! `… -- "add:opencode acp" [a model]`. `may:ask` gives it another permission than `edits`, `say:…` has it do something else.
use fan_tests::{Pc, World, json, until};

#[tokio::main]
async fn main() {
    let harness = std::env::args().nth(1).expect("which Harness");
    let world = World::start().await;
    let boss = world.boss().await;
    let (harness, pc, found) = if let Some(line) = harness.strip_prefix("add:") {
        let pc = Pc::plug_in(&boss, 1).await;
        let path = format!("/machines/{}/ask", pc.id);
        let seen = boss.post(&path, json!({"op": "acp.try", "args": {"line": line}})).await;
        println!("tried: {} {} {} {}", seen["name"], seen["version"], seen["state"], seen["note"]);
        let id = boss.post(&path, json!({"op": "acp.set", "args": {"line": line}})).await["id"].as_str().unwrap().to_owned();
        let found = until("the program", 90, || pc.harness(&boss, &id).filter(|h| h["state"] != "checking")).await;
        (id, pc, found)
    } else {
        let (pc, found) = Pc::real(&boss, &harness).await;
        (harness, pc, found)
    };
    println!("found: {} {} {}", found["version"], found["state"], found["note"]);
    if std::env::args().any(|a| a == "update") {
        boss.post(&format!("/machines/{}/ask", pc.id), json!({"op": "harness.update", "args": {"harness": harness}})).await;
        let done = until("the update", 600, || {
            pc.harness(&boss, &harness).filter(|h| h["updating"] == false && !h["update_note"].as_str().unwrap_or_default().is_empty())
        });
        let done = done.await;
        println!("updated: {} {} {}", done["update_note"], done["state"], done["note"]);
    }
    let ready = until("it to be ready", 120, || pc.harness(&boss, &harness).filter(|h| h["state"] == "ready")).await;
    println!("ready: {} {} {}", ready["version"], ready["model"], ready["permissions"]);

    let models = ready["models"].as_array().into_iter().flatten().filter_map(|m| m["id"].as_str());
    println!("models: {}", models.take(12).collect::<Vec<_>>().join(", "));
    let permission = std::env::args().find_map(|a| Some(a.strip_prefix("may:")?.to_owned())).unwrap_or("edits".into());
    let bot = json!({"name": "试验", "shape": 1, "color": 1, "machine_id": pc.id, "harness": harness, "permission": permission, "directory": pc.project(),
        "model": std::env::args().skip(2).find(|a| a != "update" && !a.starts_with("may:") && !a.starts_with("say:"))});
    let made = boss.post("/bots", bot).await;
    let (bot, chat) = (made["id"].as_str().unwrap().to_owned(), made["chat_id"].as_str().unwrap().to_owned());
    let mut texts =
        vec!["记住数字 4817。只回答：好".to_owned(), "在当前目录新建 hello.txt，内容是我刚才让你记住的数字，然后只回答：写好了".into()];
    let other: Vec<String> = std::env::args().filter_map(|a| Some(a.strip_prefix("say:")?.to_owned())).collect();
    if !other.is_empty() {
        texts = other;
    }
    'talk: for text in &texts {
        let before = boss.state().chats.get(&chat).map_or(0, |c| c.states(&bot).len());
        let began = std::time::Instant::now();
        boss.say(&chat, text).await;
        let state = until("an answer", 240, || {
            let states = boss.state().chats.get(&chat)?.states(&bot);
            states.get(before).cloned().filter(|s| !["queued", "sent", "starting", "running"].contains(&s.as_str()))
        });
        let state = state.await;
        tokio::time::sleep(std::time::Duration::from_millis(800)).await;
        println!(
            "{state} after {} s: {}",
            began.elapsed().as_secs(),
            boss.state().chats[&chat].texts().last().cloned().unwrap_or_default()
        );
        if state == "waiting" {
            break 'talk; // the parts below tell for what
        }
    }
    for part in boss.state().chats[&chat].parts.values().filter(|p| p["kind"] != "text") {
        println!("  {} {} {} {} {}", part["kind"], part["title"], part["tool"], part["status"], part["detail"]);
    }
    println!("hello.txt: {:?}", std::fs::read_to_string(std::path::Path::new(&pc.project()).join("hello.txt")));
}
