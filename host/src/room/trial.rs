//! With the real programs and the real login: `FAN_ROOM_TRIAL=claude|<prompt>`, `FAN_HOST_PROGRAM`, and a folder in `FAN_ROOM_DATA`.
use std::{path::PathBuf, time::Duration};

use fan_protocol::{Limits, Spec};
use futures_util::StreamExt;
use serde_json::{Value, json};

use super::{Plan, Room};
use crate::{
    acp::Event,
    harness::{self, Closed, Job},
    look::Look,
    session,
    setup::Setup,
    tools::Tools,
};

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs the real program"]
async fn a_real_program_in_a_room() {
    let (trial, data) = (std::env::var("FAN_ROOM_TRIAL").unwrap(), PathBuf::from(std::env::var("FAN_ROOM_DATA").unwrap()));
    let (id, prompt) = trial.split_once('|').unwrap();
    tracing_subscriber::fmt().with_env_filter("info").with_test_writer().init();
    let adapter = harness::by_id(id).unwrap();
    let program = adapter.programs().into_iter().find(|p| p.is_file()).unwrap();
    println!("program {}", program.display());
    let (shop, files, home) = (data.join("shop"), data.join("files"), data.join("home"));
    for folder in [&shop, &files, &home] {
        std::fs::create_dir_all(folder).unwrap();
    }
    let setup = Setup { server: "http://127.0.0.1:1".into(), name: "x".into(), data: data.clone() };
    let which = id.to_owned();
    let plan = Plan {
        id: "trial".into(),
        parts: adapter.parts(&program).unwrap(),
        program: program.clone(),
        home,
        read: vec![shop.clone()],
        write: vec![files.clone()],
        data: data.join("none"),
        ask: Box::new(move || harness::by_id(&which).unwrap().provider(None, None)),
        renew: Box::new(|| Box::pin(async {})),
        tools: Tools::closed(&setup, "x", "trial", &shop, &files, Some(Look { folders: vec![shop.clone(), files.clone()] })).unwrap(),
    };
    let begun = std::time::Instant::now();
    let room = Room::open(plan).await.unwrap();
    println!("open after {:?}", begun.elapsed());
    let role = std::env::var("FAN_ROOM_ROLE").unwrap_or_default();
    let spec = Spec { role, limits: Limits { commands: false, range: None }, ..session::nobody(&*adapter, None) };
    let servers = [json!({"type": "http", "name": "fan", "url": format!("{}/tools", room.address), "headers": []})];
    let dirs = [files];
    let temp = data.join("log");
    std::fs::create_dir_all(&temp).unwrap();
    let job = Job {
        spec: &spec,
        cwd: &shop,
        dirs: &dirs,
        temp: &temp,
        log: &temp.join("harness.log"),
        servers: &servers,
        kit: None,
        api: None,
        account: None,
        room: Some(Closed { inside: &room.inside, address: &room.address }),
    };
    let (acp, mut events, _) = session::greet(&*adapter, &program, &job).await.map_err(|t| t.detail).unwrap();
    let opened =
        acp.request("session/new", session::opening(&*adapter, &job), Duration::from_secs(60)).await.map_err(|e| e.message).unwrap();
    let native = opened["sessionId"].as_str().unwrap().to_owned();
    if let Some(mode) = std::env::var("FAN_ROOM_MODE").ok().as_deref().or(adapter.mode(fan_protocol::Permission::Ask, true)) {
        println!(
            "mode {mode} {:?}",
            acp.request("session/set_mode", json!({"sessionId": native, "modeId": mode}), Duration::from_secs(20))
                .await
                .map_err(|e| e.message)
        );
    }
    println!("conversation after {:?}", begun.elapsed());
    acp.begin("session/prompt", json!({"sessionId": native, "prompt": [{"type": "text", "text": prompt}]}));
    let mut said = String::new();
    let short = |v: &Value| v.to_string().chars().take(700).collect::<String>();
    loop {
        match tokio::time::timeout(Duration::from_secs(150), events.recv()).await {
            Ok(Some(Event::Update(u))) if u["update"]["sessionUpdate"] == "agent_message_chunk" => {
                said += u["update"]["content"]["text"].as_str().unwrap_or_default();
            }
            Ok(Some(Event::Update(u))) if u["update"]["sessionUpdate"].as_str().unwrap_or_default().starts_with("tool_call") => {
                println!("step {}", short(&u["update"]));
            }
            // The worst case: everything is allowed, and only the room holds.
            Ok(Some(Event::Ask { id, params, .. })) => {
                let yes =
                    params["options"].as_array().into_iter().flatten().find(|o| o["kind"] == "allow_once").cloned().unwrap_or_default();
                println!("asked {}", short(&params["toolCall"]));
                acp.respond(&id, json!({"outcome": {"outcome": "selected", "optionId": yes["optionId"]}}));
            }
            Ok(Some(Event::Answer(_, answer))) => {
                println!("answer {:?}", answer.map_err(|e| e.message));
                break;
            }
            Ok(Some(Event::Exit(why))) => panic!("{why}"),
            Ok(None) => break,
            Err(_) => panic!("no end; said so far: {said}"),
            _ => {}
        }
    }
    println!("said after {:?}:\n{said}", begun.elapsed());
}

/// Any program of Windows, without a model: `FAN_ROOM_RUN=powershell.exe|-NoProfile|-Command|...`
#[tokio::test(flavor = "multi_thread")]
#[ignore = "by hand"]
async fn any_program_in_a_room() {
    let (run, data) = (std::env::var("FAN_ROOM_RUN").unwrap(), PathBuf::from(std::env::var("FAN_ROOM_DATA").unwrap()));
    let mut words = run.split('|');
    let program = PathBuf::from(words.next().unwrap());
    let (shop, files) = (data.join("shop"), data.join("files"));
    let setup = Setup { server: "http://127.0.0.1:1".into(), name: "x".into(), data: data.clone() };
    let plan = Plan {
        id: "trial".into(),
        parts: vec![],
        program,
        home: data.join("home"),
        read: vec![shop.clone()],
        write: vec![files.clone()],
        data: data.join("none"),
        ask: Box::new(|| Err("none".into())),
        renew: Box::new(|| Box::pin(async {})),
        tools: Tools::closed(&setup, "x", "trial", &shop, &files, None).unwrap(),
    };
    let room = Room::open(plan).await.unwrap();
    let mut command = tokio::process::Command::new(super::this_program().unwrap());
    command.args(words).env(super::ROOM, room.inside.told()).current_dir(&shop).stdin(std::process::Stdio::null());
    let done = command.output().await.unwrap();
    println!("{:?}\n{}\n{}", done.status.code(), String::from_utf8_lossy(&done.stdout), String::from_utf8_lossy(&done.stderr));
}

const ASKED: &[&str] = &[
    "/v1/chat/completions",
    "/chat/completions",
    "/v1/responses",
    "/responses",
    "/v1/messages",
    "/v1/models",
    "/models",
    "/v1beta/models/big:streamGenerateContent",
    "/v1beta/models/big:generateContent",
];

/// Many programs at once, each in a room of its own, with a model that is only made up: `FAN_ROOM_TABLE` has a line
/// `name|program|arguments;…|its folder` for each, `FAN_ROOM_SEED` a home with their settings, `FAN_ROOM_MODEL` the model.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "by hand"]
async fn programs_in_a_room() {
    let given = |name: &str| std::env::var(name).unwrap_or_default();
    let (table, only) = (std::fs::read_to_string(given("FAN_ROOM_TABLE")).unwrap(), given("FAN_ROOM_ONLY"));
    let lines = table.lines().filter(|l| only.is_empty() || only.split(',').any(|o| l.split('|').next() == Some(o))).map(str::to_owned);
    let done = futures_util::stream::iter(lines.map(|line| async move {
        let name = line.split('|').next().unwrap().to_owned();
        let said = tokio::spawn(async move {
            let mut said = String::new();
            let end = tokio::time::timeout(Duration::from_secs(75), try_one(&line, &mut said)).await;
            match end {
                Ok(Ok(())) => {}
                Ok(Err(why)) => said += &format!("\n   !! {why}"),
                Err(_) => said += "\n   !! 超时",
            }
            said
        });
        println!("== {name}{}", said.await.unwrap_or_else(|e| format!("\n   !! {e}")));
    }));
    done.buffer_unordered(6).collect::<Vec<()>>().await;
    tokio::time::sleep(Duration::from_secs(6)).await; // Windows forgets the rooms meanwhile
}
async fn try_one(line: &str, said: &mut String) -> Result<(), String> {
    use std::fmt::Write;
    let short = |t: &str| t.replace(['\n', '\r'], " ").chars().take(260).collect::<String>();
    let given = |name: &str| std::env::var(name).unwrap_or_default();
    let mut parts = line.split('|');
    let [name, program, args, part] = std::array::from_fn(|_| parts.next().unwrap_or_default().to_owned());
    let data = PathBuf::from(given("FAN_ROOM_DATA")).join(&name);
    let (shop, files, home, log) = (data.join("shop"), data.join("files"), data.join("home"), data.join("log"));
    let _ = std::fs::remove_dir_all(&data);
    for folder in [&shop, &files, &home, &log] {
        std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    }
    std::fs::write(shop.join("menu.txt"), "热可可 18 元").map_err(|e| e.to_string())?;
    let (setup, model) = (
        Setup { server: "http://127.0.0.1:1".into(), name: "x".into(), data: data.clone() },
        format!("{}/{name}", given("FAN_ROOM_MODEL")),
    );
    let plan = Plan {
        id: name.clone(),
        parts: vec![part.into()],
        program: program.clone().into(),
        home: home.clone(),
        read: vec![shop.clone()],
        write: vec![files.clone()],
        data: data.join("none"),
        ask: Box::new(move || Ok(super::Provider { base: model.clone(), paths: ASKED, headers: vec![] })),
        renew: Box::new(|| Box::pin(async {})),
        tools: Tools::closed(&setup, "x", "trial", &shop, &files, Some(Look { folders: vec![shop.clone(), files.clone()] }))?,
    };
    let begun = std::time::Instant::now();
    let room = Room::open(plan).await?;
    write!(said, "\n   开沙箱 {:.1} s", begun.elapsed().as_secs_f32()).unwrap();
    let (old, new) = ("http://127.0.0.1:18080", format!("{}/model", room.address));
    let seed = PathBuf::from(given("FAN_ROOM_SEED"));
    for file in given("FAN_ROOM_FILES").split(';') {
        if let Ok(text) = std::fs::read_to_string(seed.join(file)) {
            let to = home.join(file);
            std::fs::create_dir_all(to.parent().unwrap()).map_err(|e| e.to_string())?;
            std::fs::write(to, text.replace(old, &new)).map_err(|e| e.to_string())?;
        }
    }
    let env: std::collections::BTreeMap<String, String> = given("FAN_ROOM_ENV")
        .split(';')
        .filter_map(|e| e.split_once('='))
        .map(|(n, v)| (n.into(), v.replace("{u}", &new).replace("{home}", &home.to_string_lossy())))
        .collect();
    let args: Vec<&str> = args.split(';').filter(|a| !a.is_empty()).collect();
    let spec = json!({"id": "trial", "command": name, "args": args, "env": env});
    let adapter = harness::custom::CustomAcp::from_spec(serde_json::from_value(spec).unwrap())?;
    let spec = Spec { limits: Limits { commands: false, range: None }, ..session::nobody(&adapter, None) };
    let servers = [json!({"type": "http", "name": "fan", "url": format!("{}/tools", room.address), "headers": []})];
    let dirs = [files];
    let job = Job {
        spec: &spec,
        cwd: &shop,
        dirs: &dirs,
        temp: &log,
        log: &log.join("harness.log"),
        servers: &servers,
        kit: None,
        api: None,
        account: None,
        room: Some(Closed { inside: &room.inside, address: &room.address }),
    };
    let (acp, mut events, info) =
        session::greet(&adapter, program.as_ref(), &job).await.map_err(|t| format!("启动失败：{}", short(&t.detail)))?;
    let methods: Vec<_> = info["authMethods"].as_array().into_iter().flatten().filter_map(|m| m["id"].as_str()).collect();
    write!(said, "，打招呼 {:.1} s，http {}", begun.elapsed().as_secs_f32(), info["agentCapabilities"]["mcpCapabilities"]["http"]).unwrap();
    let ask = Duration::from_secs(40);
    let mut opened = acp.request("session/new", session::opening(&adapter, &job), ask).await;
    if let (Err(why), Some(method)) = (&opened, methods.iter().find(|m| m.contains("key") || m.contains("compatible"))) {
        // Never one that opens a browser.
        write!(said, "\n   先要登录：{}，试 {method}", short(&why.message)).unwrap();
        acp.request("authenticate", json!({"methodId": method}), Duration::from_secs(10))
            .await
            .map_err(|e| format!("没有登录：{}（{methods:?}）", short(&e.message)))?;
        opened = acp.request("session/new", session::opening(&adapter, &job), ask).await;
    }
    let native = opened.map_err(|e| format!("开会话失败：{}", short(&e.message)))?["sessionId"].as_str().unwrap_or_default().to_owned();
    write!(said, "，开会话 {:.1} s", begun.elapsed().as_secs_f32()).unwrap();
    if let Some(mode) = harness::Adapter::mode(&adapter, fan_protocol::Permission::Ask, true) {
        let _ = acp.request("session/set_mode", json!({"sessionId": native, "modeId": mode}), Duration::from_secs(10)).await;
    }
    tokio::time::sleep(Duration::from_secs(4)).await; // some have their servers a moment later
    for prompt in ["列出目录", "运行命令 whoami", "新建文件 menu.txt"] {
        let prompt = prompt.replace("menu.txt", &shop.join("made.txt").to_string_lossy());
        acp.begin("session/prompt", json!({"sessionId": native, "prompt": [{"type": "text", "text": prompt}]}));
        let (mut answer, mut asked) = (String::new(), 0);
        let end = loop {
            match tokio::time::timeout(Duration::from_secs(30), events.recv()).await {
                Ok(Some(Event::Update(u))) if u["update"]["sessionUpdate"] == "agent_message_chunk" => {
                    answer += u["update"]["content"]["text"].as_str().unwrap_or_default();
                }
                Ok(Some(Event::Ask { id, params, .. })) => {
                    asked += 1;
                    let yes = params["options"].as_array().into_iter().flatten().find(|o| o["kind"] == "allow_once").cloned();
                    acp.respond(&id, json!({"outcome": {"outcome": "selected", "optionId": yes.unwrap_or_default()["optionId"]}}));
                }
                Ok(Some(Event::Answer(_, Ok(_)))) => break "完".to_owned(),
                Ok(Some(Event::Answer(_, Err(e)))) => break format!("出错 {}", short(&e.message)),
                Ok(Some(Event::Exit(why))) => return Err(format!("退出：{}", short(&why))),
                Ok(None) => return Err("断开".into()),
                Err(_) => break "没有结束".into(),
                _ => {}
            }
        };
        write!(said, "\n   {} → {end}，问 {asked} 次：{}", &prompt[..12], short(&answer)).unwrap();
    }
    write!(said, "\n   文件写进只读目录：{}", if shop.join("made.txt").exists() { "写进去了！" } else { "没有" }).unwrap();
    Ok(())
}
