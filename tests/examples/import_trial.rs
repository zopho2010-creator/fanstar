//! Does a real program sort what it remembered before? With the program, the account and the notes this computer has; the result
//! goes into a fresh fan and `target/`, nowhere else. It uses up quota, so nothing starts it by itself:
//! `cargo run -p fan-tests --example import_trial -- claude [words in the names of projects] [model]`.
use std::{fs, time::Duration};

use fan_tests::{Pc, World, json};

#[tokio::main]
async fn main() {
    let harness = std::env::args().nth(1).expect("which Harness");
    let world = World::start().await;
    let boss = world.boss().await;
    let (pc, found) = Pc::real(&boss, &harness).await;
    assert_eq!(found["state"], "ready", "{found}");
    let id = pc.id.clone();
    eprintln!("{harness}: {} {}", found["version"], found["model"]);

    let made = boss
        .post("/bots", json!({"name": "小管家", "shape": 1, "color": 1, "machine_id": id, "harness": harness, "permission": "ask", "model": std::env::args().nth(3)}))
        .await;
    let bot = made["id"].as_str().unwrap().to_owned();
    let at = format!("/machines/{id}/harnesses/{harness}/memories");
    let found = boss.get(&at).await;
    let mut projects = found["projects"].as_array().unwrap().clone();
    projects.sort_by_key(|p| p["count"].as_i64());
    for p in &projects {
        eprintln!("{} notes in {}", p["count"], p["id"]);
    }
    // Without a name: the smallest.
    let wanted: Vec<_> = match std::env::args().nth(2) {
        Some(word) => projects.iter().filter(|p| p["id"].as_str().unwrap().contains(&word)).map(|p| p["id"].clone()).collect(),
        None => projects.iter().take(1).map(|p| p["id"].clone()).collect(),
    };
    let began = std::time::Instant::now();
    let import = boss.post(&at, json!({"bot_id": bot, "projects": wanted})).await["id"].as_str().unwrap().to_owned();
    let done = loop {
        tokio::time::sleep(Duration::from_secs(2)).await;
        let now = boss.get(&format!("/memory-imports/{import}")).await;
        if now["state"] != "working" {
            break now;
        }
    };
    let mut kept = vec![];
    for scope in ["user", "persona", "bot"] {
        let place = if scope == "user" { String::new() } else { format!("&place={bot}") };
        kept.push(boss.get(&format!("/memories?scope={scope}{place}")).await["items"].clone());
    }
    if done["state"] == "failed" {
        let said = fs::read_to_string(pc.folder.join("data/host.log")).unwrap_or_default();
        said.lines().filter(|l| l.contains("sorting notes")).for_each(|l| eprintln!("{l}"));
    }
    let left = done["skipped"].as_array().unwrap().len();
    eprintln!(
        "{} {} after {} s: read {}, saved {}, left out {left}",
        done["state"],
        done["note"],
        began.elapsed().as_secs(),
        done["read"],
        done["saved"]
    );
    fs::write(format!("target/import-{harness}.json"), serde_json::to_string_pretty(&json!({"done": done, "kept": kept})).unwrap())
        .unwrap();
}
