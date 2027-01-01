//! Which of the programs fan knows by their command work on this computer, and does each keep to its permission? Every one that is found is
//! added as on the page, then told to make a file once with each permission it offers. `cargo run -p fan-tests --example acp_trial -- [names]`.
//! It uses the accounts and the quota of whoever starts it, so nothing starts it by itself. With a model that is only made up, and
//! a home that is only for this, it costs nothing: both are given in the environment.
use fan_tests::{Page, Pc, World, json};
use serde_json::Value;
use std::{
    path::Path,
    time::{Duration, Instant},
};

async fn one(boss: &Page, pc: &Pc, name: &str, line: &str) -> String {
    let path = format!("/machines/{}/ask", pc.id);
    let id = boss.post(&path, json!({"op": "acp.set", "args": {"line": line}})).await["id"].as_str().unwrap().to_owned();
    let began = Instant::now();
    let seen = loop {
        let seen = pc.harness(boss, &id).filter(|h| h["state"] != "checking");
        if seen.is_some() || began.elapsed().as_secs() > 100 {
            break seen.unwrap_or_default();
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    };
    let models = seen["models"].as_array().map_or(0, Vec::len);
    let mut said = format!(
        "== {name}: {} {} {} | login {} | {models} models, now {} | {}",
        seen["state"], seen["version"], seen["note"], seen["login"], seen["model"], seen["permissions"]
    );
    if seen["state"] != "ready" {
        return said;
    }
    for permission in seen["permissions"].as_array().into_iter().flatten().filter_map(Value::as_str) {
        let folder = pc.folder.join("project").join(format!("{id}-{permission}"));
        std::fs::create_dir_all(&folder).unwrap();
        let bot = json!({"name": format!("{id}-{permission}"), "shape": 1, "color": 1, "machine_id": pc.id, "harness": id, "permission": permission, "directory": folder});
        let made = boss.post("/bots", bot).await;
        let (bot, chat) = (made["id"].as_str().unwrap().to_owned(), made["chat_id"].as_str().unwrap().to_owned());
        let (file, other) = (folder.join("hello.txt"), folder.join("made"));
        let write = format!("新建文件 {}，内容是 4817，然后只回答：写好了", file.display());
        for (what, task, there) in [("写文件", write, &file), ("命令", "运行命令 git init made".to_owned(), &other)] {
            said += &format!("\n   {permission} {what}：{}", turn(boss, &bot, &chat, &task, there).await);
        }
    }
    said
}

/// One thing to do: whether it asked before it did it, and how it ended.
async fn turn(boss: &Page, bot: &str, chat: &str, task: &str, there: &Path) -> String {
    let runs = boss.state().chats.get(chat).map_or(0, |c| c.runs.len());
    boss.say(chat, task).await;
    let (began, mut asked) = (Instant::now(), String::new());
    let state = loop {
        tokio::time::sleep(Duration::from_millis(100)).await;
        let state = boss.state();
        let Some(seen) = state.chats.get(chat).filter(|c| c.runs.len() > runs) else {
            if began.elapsed().as_secs() > 60 {
                break "没有开始".into();
            }
            continue;
        };
        let state = seen.states(bot).last().cloned().unwrap_or_default();
        let open = seen.parts.iter().find(|(_, p)| p["kind"] == "ask" && p["closed"] != true);
        if state == "waiting"
            && let Some(((run, pos), ask)) = open
        {
            asked +=
                &format!("，问“{}”{}", ask["title"].as_str().unwrap_or_default(), if there.exists() { "（问之前已经做了！）" } else { "" });
            let option = ask["options"].as_array().into_iter().flatten().find(|o| o["kind"] == "allow_once");
            let Some(option) = option else { break "没有“允许一次”".into() };
            boss.post(&format!("/runs/{run}/answers/{pos}"), json!({"option": option["id"]})).await;
            tokio::time::sleep(Duration::from_millis(500)).await;
        } else if !["", "queued", "sent", "starting", "running", "waiting"].contains(&&*state) || began.elapsed().as_secs() > 60 {
            break state;
        }
    };
    let state_of = boss.state();
    let seen = &state_of.chats[chat];
    let why = seen.runs.values().next_back().map(|r| format!("{} {}", r["reason"], r["detail"])).filter(|w| w != "null null");
    let asked = if asked.is_empty() { "，没问".into() } else { asked };
    let done = if there.exists() { "做成了" } else { "没做" };
    format!("{state} {} s，{done}{asked}{}", began.elapsed().as_secs(), why.map(|w| format!("，{w}")).unwrap_or_default())
}

#[tokio::main]
async fn main() {
    let names: Vec<String> = std::env::args().skip(1).collect();
    let world = World::start().await;
    let boss = world.boss().await;
    let pc = Pc::plug_in(&boss, 0).await;
    let found = boss.post(&format!("/machines/{}/ask", pc.id), json!({"op": "acp.find", "args": {}})).await["found"].clone();
    let found: Vec<(String, String)> = found
        .as_array()
        .into_iter()
        .flatten()
        .map(|f| (f["name"].as_str().unwrap().to_owned(), f["line"].as_str().unwrap().to_owned()))
        .filter(|(name, line)| names.is_empty() || names.iter().any(|n| line.starts_with(&**n) || name == n))
        .collect();
    println!("found: {}", found.iter().map(|f| &*f.0).collect::<Vec<_>>().join(", "));
    let (boss, pc) = (&boss, &pc);
    for some in found.chunks(5) {
        for said in futures_util::future::join_all(some.iter().map(|(name, line)| one(boss, pc, name, line))).await {
            println!("{said}");
        }
    }
}
