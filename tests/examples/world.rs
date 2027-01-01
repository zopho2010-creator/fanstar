//! A whole fan for the page tests (`npm run real --prefix web`): two gateways on a fresh database, a computer with a Harness
//! without a model, two friends, a Bot and a group. Says in one line of JSON where it is, then does what it is told on stdin:
//! `gateway off|on`, `computer off|on`. It ends, and leaves nothing behind, when stdin closes.
use fan_tests::{Pc, World, json};
use tokio::io::{AsyncBufReadExt, BufReader, stdin};

#[tokio::main]
async fn main() {
    let world = World::start().await;
    let boss = world.boss().await;
    let ann = world.newcomer(&boss, "ann", 1).await;
    let pc = Pc::plug_in(&boss, 0).await;
    let mut bots = vec![];
    for (name, shape) in [("小星", 1), ("小月", 2)] {
        let bot = json!({"name": name, "shape": shape, "color": shape, "machine_id": pc.id, "harness": "mock", "permission": "ask", "directory": pc.project()});
        let made = boss.post("/bots", bot).await;
        bots.push(json!({"id": made["id"], "chat": made["chat_id"], "name": name}));
    }
    let group = json!({"title": "周末出游", "users": [ann.id()], "bots": [bots[0]["id"], bots[1]["id"]]});
    let group = boss.post("/groups", group).await["id"].clone();
    println!("{}", json!({"url": world.url(0), "password": world.password, "users": ["boss", "ann"], "bots": bots, "group": group}));

    let mut lines = BufReader::new(stdin()).lines();
    while let Ok(Some(line)) = lines.next_line().await {
        match line.trim() {
            "gateway off" => world.kill(0),
            "gateway on" => world.run(0).await,
            "computer off" => pc.kill(),
            "computer on" => pc.run(&world.url(0)),
            other => eprintln!("unknown: {other}"),
        }
        println!("ok");
    }
}
