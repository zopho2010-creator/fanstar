//! The program on a computer brings itself up to date, looked after by `fan-watch` (requirement H3).
use std::fs;

use fan_tests::{Pc, State, Value, World, json, program, until};

/// From the page to the new files and back again, with the programs themselves (H3).
#[tokio::test]
async fn the_program_exchanges_itself_and_comes_back() {
    let dist = std::env::temp_dir().join(format!("fan-dist-{}", std::process::id()));
    fs::create_dir_all(&dist).unwrap();
    let name = |n: &str| format!("{n}{}", std::env::consts::EXE_SUFFIX);
    let hand_out = |file: &str, from: &str, more: &[u8]| {
        fs::write(dist.join(name(file)), [&fs::read(program(from)).unwrap()[..], more].concat()).unwrap()
    };
    hand_out("fan-host", "fan-host", b"");
    hand_out("fan-watch", "fan-watch", b"");
    fs::write(dist.join("package.json"), "{}").and_then(|()| fs::write(dist.join("package-lock.json"), "{}")).unwrap();

    let world = World::start_with(&[("FAN_HOST_DIST", dist.to_str().unwrap())]).await;
    let boss = world.boss().await;
    let pc = Pc::plug_in(&boss, 1).await;
    let by_itself = async |on: bool| drop(boss.patch(&format!("/machines/{}", pc.id), json!({"auto_update": on})).await);
    by_itself(false).await;
    let folder = pc.install(&world.url(1), 60);
    let is = |update: &'static str, wanted: Value| {
        let id = pc.id.clone();
        move |s: &State| s.machines.get(&id).filter(|m| m["online"] == true && m[update] == wanted).map(drop)
    };
    boss.until("an old version", is("update_available", json!(true))).await;

    // Something is under way: it waits, and what is under way comes to its end.
    let made = boss.post("/bots", json!({"name": "助手", "shape": 1, "color": 2, "machine_id": pc.id, "harness": "mock", "permission": "full", "directory": pc.project()})).await;
    let chat = made["chat_id"].as_str().unwrap().to_owned();
    boss.until_chat(&chat, "the chat with the Bot", |_| Some(())).await;
    // The Harness has begun a helper of its own meanwhile: that does not hold it up.
    boss.say(&chat, "!helper\n!wait 4\n!say 做完了").await;
    boss.until_chat(&chat, "the run", |c| c.runs.values().any(|r| r["state"] == "running").then_some(())).await;
    boss.post(&format!("/machines/{}/update", pc.id), json!({})).await;
    boss.until("waiting", |s| (s.machines[&pc.id]["update"]["state"] == "waiting").then_some(())).await;
    boss.sees(&chat, "做完了").await;
    boss.until("the new version", is("update_available", json!(false))).await;
    for file in ["fan-host", "fan-watch"] {
        assert!(fs::read(folder.join(name(file))).unwrap() == fs::read(dist.join(name(file))).unwrap(), "{file} was exchanged");
    }
    until("the trial to end", 10, || (!folder.join("trial").exists()).then_some(())).await;
    boss.say(&chat, "!say 还在").await;
    boss.sees(&chat, "还在").await;

    // By itself, as soon as that is switched on, also when only a file beside the program is another one. What a command left
    // running is still wanted, until it ends.
    let pause = if cfg!(windows) { "ping -n 40 127.0.0.1" } else { "sleep 40; true" };
    boss.say(&chat, &format!("!leave {pause}\n!say 开着")).await;
    boss.sees(&chat, "开着").await;
    hand_out("fan-watch", "fan-watch", b"newer");
    let newer = fs::read(dist.join(name("fan-watch"))).unwrap();
    tokio::time::sleep(std::time::Duration::from_secs(12)).await;
    assert!(fs::read(folder.join(name("fan-watch"))).unwrap() != newer, "nothing happens while it is switched off");
    by_itself(true).await;
    boss.until("it to wait", |s| (s.machines[&pc.id]["update"]["state"] == "waiting").then_some(())).await;
    tokio::time::sleep(std::time::Duration::from_secs(5)).await;
    assert!(fs::read(folder.join(name("fan-watch"))).unwrap() != newer, "the program is still wanted");
    until("the new version, without anybody asking", 60, || (fs::read(folder.join(name("fan-watch"))).ok()? == newer).then_some(())).await;
    until("the trial to end", 20, || (!folder.join("trial").exists() && !folder.join("new").exists()).then_some(())).await;
    boss.until("no newer one", is("update_available", json!(false))).await;

    // A version that ends at once: the one before comes back and goes on working. Nobody tries that version again by itself.
    let good = fs::read(folder.join(name("fan-host"))).unwrap();
    hand_out("fan-host", "fan-mock", b"");
    until("it to be tried", 40, || folder.join("taken_back").exists().then_some(())).await;
    boss.until("it to be taken back", |s| {
        (s.machines[&pc.id]["update"]["state"] == "failed" && s.machines[&pc.id]["online"] == true).then_some(())
    })
    .await;
    assert!(fs::read(folder.join(name("fan-host"))).unwrap() == good);
    tokio::time::sleep(std::time::Duration::from_secs(12)).await;
    let tries: i32 = sqlx::query_scalar("SELECT update_tries FROM machines WHERE id = $1").bind(&pc.id).fetch_one(&world.db).await.unwrap();
    assert!(tries == 1 && folder.join("taken_back").exists(), "it was tried {tries} times");
    boss.say(&chat, "!say 照常").await;
    boss.sees(&chat, "照常").await;
    // Removed in the page: both programs end by themselves.
    boss.delete(&format!("/machines/{}", pc.id)).await;
    let ended = || pc.child.lock().unwrap().as_mut().and_then(|c| c.try_wait().ok()).flatten();
    until("the programs to end", 20, ended).await;
    drop(fs::remove_dir_all(dist));
}
