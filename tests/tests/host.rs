//! The real computer program between a real gateway and a Harness without a model.
use std::{fs, process::Command, sync::atomic::Ordering::SeqCst, time::Duration};

use fan_tests::{Chat, Page, Pc, Value, World, json, program, random};

async fn bot(owner: &Page, pc: &Pc, more: Value) -> (String, String) {
    let mut body = json!({"name": format!("助手{:x}", random() as u16), "shape": 1, "color": 2, "machine_id": pc.id, "harness": "mock", "permission": "edits"});
    body.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    let made = owner.post("/bots", body).await;
    let chat = made["chat_id"].as_str().unwrap().to_owned();
    owner.until_chat(&chat, "the chat", |_| Some(())).await;
    (made["id"].as_str().unwrap().to_owned(), chat)
}
fn part<'a>(chat: &'a Chat, kind: &str) -> Option<&'a Value> {
    chat.parts.values().rfind(|p| p["kind"] == kind)
}
/// Say something and wait for the end of the run.
async fn turn(page: &Page, chat: &str, bot: &str, text: &str, state: &str) -> Chat {
    let (before, group) = {
        let s = page.state();
        (s.chats[chat].states(bot).len(), s.chats[chat].info["kind"] == "group")
    };
    // Among people a Bot answers only when it is called.
    page.say_with(chat, text, if group { json!({"mentions": [bot]}) } else { json!({}) }).await;
    page.until_chat(chat, &format!("{state} after {text}"), |c| {
        (c.states(bot).len() > before && c.states(bot).last()? == state).then(|| c.clone())
    })
    .await
}
fn last(chat: &Chat) -> String {
    chat.texts().pop().unwrap_or_default()
}

/// What the owner allows holds for the work that is under way: the open question is settled, and no other follows.
#[tokio::test]
async fn another_permission_holds_at_once() {
    let world = World::start().await;
    let boss = world.boss().await;
    let pc = Pc::plug_in(&boss, 1).await;
    let (id, chat) = bot(&boss, &pc, json!({"directory": pc.project(), "permission": "ask"})).await;
    let asks = |c: &Chat| c.parts.values().filter(|p| p["kind"] == "ask").cloned().collect::<Vec<_>>();
    let waits = |c: &Chat| (c.states(&id).last()? == "waiting").then_some(());
    // Only for this chat: changes to files go through, a command still asks.
    boss.say(&chat, "!write a.txt 一\n!write b.txt 二\n!run echo 三\n!run echo 四").await;
    boss.until_chat(&chat, "a question", waits).await;
    boss.patch(&format!("/chats/{chat}/bots/{id}"), json!({"permission": "edits"})).await;
    let c = boss.until_chat(&chat, "the question about the command", |c| (asks(c).len() == 2).then(|| c.clone())).await;
    assert!(pc.folder.join("project/b.txt").exists());
    assert!(asks(&c)[0]["closed"] == true && asks(&c)[0]["answer"]["option"] == "yes", "{:#?}", asks(&c));
    // For the Bot: this chat follows it, and nothing asks any more.
    boss.patch(&format!("/bots/{id}"), json!({"permission": "full"})).await;
    let c = boss.until_chat(&chat, "the end", |c| (c.states(&id).last()? == "done").then(|| c.clone())).await;
    assert!(asks(&c).len() == 2 && asks(&c).iter().all(|a| a["closed"] == true), "{:#?}", asks(&c));
    // Less than before holds at once as well.
    boss.say(&chat, "!say 开始\n!wait 2\n!write c.txt 三").await;
    boss.until_chat(&chat, "it works", |c| c.parts.values().any(|p| p["text"] == "开始").then_some(())).await;
    boss.patch(&format!("/chats/{chat}/bots/{id}"), json!({"permission": "read"})).await;
    boss.until_chat(&chat, "the end", |c| (c.states(&id) == ["done", "done"]).then_some(())).await;
    assert!(!pc.folder.join("project/c.txt").exists());
    // What it asks about by itself in the mode that asks, also before it only looks, is for the owner.
    let (id, chat) = bot(&boss, &pc, json!({"directory": pc.project(), "permission": "ask"})).await;
    turn(&boss, &chat, &id, "!read a.txt", "waiting").await;
    // With full access nothing is asked, whatever the Harness wants to have confirmed.
    let (id, chat) = bot(&boss, &pc, json!({"directory": pc.project(), "permission": "full"})).await;
    let c = turn(&boss, &chat, &id, "!run rm -rf old\n!say 完", "done").await;
    assert!(asks(&c).is_empty() && last(&c).ends_with("完"));
}

/// A program written into `config.json` is there without a restart. One without modes asks about everything, and fan answers.
#[tokio::test]
async fn a_program_of_the_owner_works_as_he_allows() {
    let world = World::start().await;
    let boss = world.boss().await;
    let pc = Pc::plug_in(&boss, 1).await;
    let file = pc.folder.join("data/config.json");
    let mut config: Value = serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
    let (command, asks_all) = (program("fan-mock"), json!({"MOCK_MODE": "ask"}));
    config["acp"] = json!([
        {"id": "plain", "name": "无模式", "command": command, "args": ["acp"], "env": asks_all, "permissions": ["read", "ask", "full"]},
        {"id": "modes", "name": "有模式", "command": command, "args": ["acp"], "modes": {"ask": "ask", "full": "full", "read": "not-there"}},
    ]);
    fs::write(&file, config.to_string()).unwrap();
    let permissions = |id: &str| {
        let found =
            boss.state().machines.get(&pc.id)?["harnesses"].as_array()?.iter().find(|h| h["id"] == id && h["state"] == "ready").cloned();
        found.map(|h| h["permissions"].clone())
    };
    let both = fan_tests::until("the programs", 20, || Some((permissions("plain")?, permissions("modes")?))).await;
    assert_eq!(both, (json!(["read", "ask", "full"]), json!(["ask", "full"])));

    let asks = |c: &Chat| c.parts.values().filter(|p| p["kind"] == "ask").count();
    let with = |permission: &str| json!({"harness": "plain", "directory": pc.project(), "permission": permission});
    let (id, chat) = bot(&boss, &pc, with("full")).await;
    let c = turn(&boss, &chat, &id, "!write a.txt 一\n!run echo 二", "done").await;
    assert!(asks(&c) == 0 && pc.folder.join("project/a.txt").exists(), "{:#?}", c.parts);
    let (id, chat) = bot(&boss, &pc, with("read")).await;
    let c = turn(&boss, &chat, &id, "!write b.txt 一", "done").await;
    assert!(asks(&c) == 0 && !pc.folder.join("project/b.txt").exists(), "{:#?}", c.parts);
    let (id, chat) = bot(&boss, &pc, with("ask")).await;
    turn(&boss, &chat, &id, "!write c.txt 一", "waiting").await;
    assert!(!pc.folder.join("project/c.txt").exists());
}

/// The owner adds a program by its command. This one has its modes among the options and its models beside them.
#[tokio::test]
async fn a_program_is_added_by_its_command() {
    let world = World::start().await;
    let boss = world.boss().await;
    let pc = Pc::plug_in(&boss, 1).await;
    let ask = async |op: &str, args: Value| {
        boss.send("POST", &format!("/machines/{}/ask", pc.id), json!({"op": op, "args": args})).await.unwrap()
    };
    let line = format!("\"{}\" acp", program("fan-mock").display());

    let (code, why) = ask("acp.try", json!({"line": "no-such-program --acp"})).await;
    assert!(code == 409 && why["code"] == "not_found", "{why}");
    let (_, seen) = ask("acp.try", json!({"line": line})).await;
    assert_eq!((&seen["state"], &seen["name"]), (&json!("ready"), &json!("fan-mock")), "{seen}");
    assert_eq!(seen["permissions"], json!(["read", "full"])); // makers mean different things by `ask`, so it is not taken for the asking one

    let (code, set) = ask("acp.set", json!({"line": line, "name": "自己的"})).await;
    assert!(code == 200 && set["id"] == "fan-mock", "{set}");
    let ready = |models: usize| {
        let machine = boss.state().machines.get(&pc.id).cloned()?;
        let one = machine["harnesses"].as_array()?.iter().find(|h| h["id"] == "fan-mock" && h["state"] == "ready").cloned()?;
        (one["models"].as_array()?.len() == models).then_some(one)
    };
    let one = fan_tests::until("the program", 20, || ready(2)).await;
    assert!(one["name"] == "自己的" && one["custom"] == true, "{one}");

    // What is set for it in the file stays when its command is changed.
    let file = pc.folder.join("data/config.json");
    let mut config: Value = serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
    config["acp"][0]["env"] = json!({"MOCK_OTHER_WAY": "1"});
    fs::write(&file, config.to_string()).unwrap();
    assert_eq!(ask("acp.set", json!({"id": "fan-mock", "line": line, "name": "改名"})).await.0, 200);
    let one = || ready(2).filter(|h| h["name"] == "改名" && h["permissions"] == json!(["read", "ask", "edits", "full"]));
    fan_tests::until("the other way", 20, one).await;
    let (_, there) = ask("acp.find", json!({})).await;
    assert_eq!(there["own"], json!([{"id": "fan-mock", "name": "改名", "line": line.replace('"', "")}]), "{there}");

    let with = |permission: &str| json!({"harness": "fan-mock", "directory": pc.project(), "permission": permission, "model": "big"});
    let (id, chat) = bot(&boss, &pc, with("ask")).await;
    turn(&boss, &chat, &id, "!write c.txt 一", "waiting").await;
    let (id, chat) = bot(&boss, &pc, with("edits")).await;
    let c = turn(&boss, &chat, &id, "!write a.txt 一\n!about", "done").await;
    assert!(last(&c).contains("模型 big，权限 default") && pc.folder.join("project/a.txt").exists(), "{}", last(&c));
    let (id, chat) = bot(&boss, &pc, with("read")).await;
    let c = turn(&boss, &chat, &id, "!write b.txt 一\n!about", "done").await;
    assert!(last(&c).contains("权限 plan") && !pc.folder.join("project/b.txt").exists(), "{}", last(&c));
    // It refuses the mode it is in already, which is no reason to stop.
    let c = turn(&boss, &chat, &id, "!about", "done").await;
    assert!(last(&c).contains("权限 plan"), "{}", last(&c));

    assert_eq!(ask("acp.remove", json!({"id": "fan-mock"})).await.0, 200);
    let gone = || boss.state().machines[&pc.id]["harnesses"].as_array()?.iter().all(|h| h["id"] != "fan-mock").then_some(());
    fan_tests::until("it is gone", 20, gone).await;
    assert_eq!(ask("acp.remove", json!({"id": "fan-mock"})).await.0, 409);
}

/// One of those fan knows, by its name: it signs in from the page, and its login is taken up before a conversation.
#[tokio::test]
async fn a_known_program_signs_in_from_the_page() {
    let world = World::start().await;
    let boss = world.boss().await;
    let pc = Pc::plug_in(&boss, 1).await;
    let (copy, door) = (pc.folder.join(program("grok").file_name().unwrap()), pc.folder.join("signed-in"));
    fs::copy(program("fan-mock"), &copy).unwrap();
    let file = pc.folder.join("data/config.json");
    let mut config: Value = serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
    config["acp"] = json!([{"id": "grok", "command": copy, "args": ["acp"], "env": {"MOCK_LOGIN": door}}]);
    fs::write(&file, config.to_string()).unwrap();
    let is = |state: &str| {
        let machine = boss.state().machines.get(&pc.id).cloned()?;
        machine["harnesses"].as_array()?.iter().find(|h| h["id"] == "grok" && h["state"] == state).cloned()
    };
    let out = fan_tests::until("it asks for a login", 20, || is("signed_out")).await;
    assert!(out["login"] == true && out["note"] == "", "{out}");
    let ask = json!({"op": "account.login", "args": {"harness": "grok"}});
    let begun = boss.post(&format!("/machines/{}/ask", pc.id), ask).await;
    assert_eq!((&begun["link"], &begun["code"]), (&json!("https://accounts.x.ai/device"), &json!("ABCD-1234")), "{begun}");
    fan_tests::until("it is signed in", 20, || is("ready")).await;
    let (id, chat) = bot(&boss, &pc, json!({"harness": "grok", "directory": pc.project(), "permission": "full"})).await;
    turn(&boss, &chat, &id, "你好", "done").await;
}

#[tokio::test]
async fn a_bot_works_on_a_real_computer() {
    let world = World::start().await;
    let boss = world.boss().await;
    let pc = Pc::plug_in(&boss, 1).await;
    let (id, chat) = bot(&boss, &pc, json!({"directory": pc.project(), "persona": "写代码", "model": "big"})).await;
    let c = turn(&boss, &chat, &id, "你好", "done").await;
    assert_eq!(last(&c), "收到：你好");
    let c = turn(&boss, &chat, &id, "!about\n!recall", "done").await;
    assert!(last(&c).contains("模型 big，权限 edits") && last(&c).ends_with("记得 2 条"), "{}", last(&c));

    // Steps with the change they made. The message is the answer; what was said on the way to it stays with the steps.
    let c = turn(&boss, &chat, &id, "!think 想一想\n!say 先写\n!write a.txt 内容\n!agent\n!say 写好了", "done").await;
    assert_eq!(last(&c), "写好了");
    assert!(c.parts.values().any(|p| p["text"] == "先写"));
    assert_eq!(fs::read_to_string(pc.folder.join("project/a.txt")).unwrap(), "内容\n");
    let steps: Vec<&Value> = c.parts.values().filter(|p| p["kind"] == "step").collect();
    assert!(steps.len() == 3 && steps.iter().all(|s| s["status"] == "done") && steps[2]["parent"] == "agent");

    // An approval, a refusal, and a question.
    boss.say(&chat, "!run echo 你好").await;
    let run = boss
        .until_chat(&chat, "a question", |c| {
            c.runs.values().find(|r| r["state"] == "waiting").map(|r| r["id"].as_str().unwrap().to_owned())
        })
        .await;
    let ask = boss.state().chats[&chat].clone();
    assert!(part(&ask, "ask").unwrap()["options"].as_array().unwrap().len() == 3);
    let pos = boss.state().chats[&chat].parts.iter().find(|((r, _), p)| *r == run && p["kind"] == "ask").unwrap().0.1;
    boss.post(&format!("/runs/{run}/answers/{pos}"), json!({"option": "no"})).await;
    let c = boss.until_chat(&chat, "the end", |c| (c.states(&id).last()? == "done").then(|| c.clone())).await;
    assert!(c.parts.values().any(|p| p["kind"] == "notice" && p["code"] == "refused"), "{:#?}", c.parts);
    boss.say(&chat, "!ask").await;
    let run = boss
        .until_chat(&chat, "a question", |c| {
            c.runs.values().find(|r| r["state"] == "waiting").map(|r| r["id"].as_str().unwrap().to_owned())
        })
        .await;
    boss.post(&format!("/runs/{run}/answers/0"), json!({"values": {"question_0": "蓝"}})).await;
    boss.sees(&chat, "选了：蓝").await;

    // Something said at once joins the turn; stopping ends it; a deaf Harness is ended.
    boss.say(&chat, "!say 前\n!wait 2\n!say 后").await;
    boss.until_chat(&chat, "running", |c| c.parts.values().any(|p| p["text"] == "前").then_some(())).await;
    boss.say_with(&chat, "还有这个", json!({"now": true})).await;
    boss.until_chat(&chat, "the answer to both", |c| last(c).contains("补充收到：还有这个").then_some(())).await;
    boss.say(&chat, "!say 开始\n!wait 60").await;
    let run = boss
        .until_chat(&chat, "running", |c| c.runs.values().find(|r| r["state"] == "running").map(|r| r["id"].as_str().unwrap().to_owned()))
        .await;
    boss.post(&format!("/runs/{run}/stop"), json!({})).await;
    boss.until_chat(&chat, "the stop", |c| (c.runs[&run]["state"] == "stopped").then_some(())).await;

    // Failures say why, and the conversation goes on in a new program.
    for (text, reason) in [("!fail login", "not_signed_in"), ("!fail quota", "quota"), ("!crash", "harness_exited")] {
        let c = turn(&boss, &chat, &id, text, "failed").await;
        assert_eq!(c.runs.values().last().unwrap()["reason"], reason);
    }
    let c = turn(&boss, &chat, &id, "!recall", "done").await;
    assert_eq!(last(&c), "记得 12 条");

    // Long texts arrive whole, pictures and files reach the Harness.
    let c = turn(&boss, &chat, &id, "!long 30000", "done").await;
    assert_eq!(last(&c), "字".repeat(30000));
    let url = format!("{}/api/files?chat_id={chat}&name=图~1.png", world.url(0));
    let sent: Value = boss
        .http
        .post(url)
        .header("content-type", "image/png")
        .body(b"\x89PNG\r\n\x1a\nxxxx".to_vec())
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    boss.say_with(&chat, "看图", json!({"files": [sent["id"]]})).await;
    boss.sees(&chat, "收到：[image/png]").await;
    // Pictures pasted from the clipboard all have the same name: each of them arrives.
    let mut pasted = Vec::new();
    for body in [&b"\x89PNG\r\n\x1a\nfirst"[..], b"\x89PNG\r\n\x1a\nsecond"] {
        let url = format!("{}/api/files?chat_id={chat}&name=image.png", world.url(0));
        let sent = boss.http.post(url).header("content-type", "image/png").body(body.to_vec()).send().await.unwrap();
        pasted.push(sent.json::<Value>().await.unwrap()["id"].clone());
    }
    let before = boss.state().chats[&chat].states(&id).len();
    boss.say_with(&chat, "两张", json!({"files": pasted})).await;
    boss.until_chat(&chat, "the answer to both pictures", |c| {
        (c.states(&id).len() > before && c.states(&id).last()? == "done").then_some(())
    })
    .await;
    let mut found = Vec::new();
    let mut folders = vec![pc.folder.join("data/files")];
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(folder).unwrap().map(|e| e.unwrap().path()) {
            if entry.is_dir() {
                folders.push(entry);
            } else if entry.ends_with("image.png") {
                found.push(fs::read(entry).unwrap()[8..].to_vec());
            }
        }
    }
    found.sort();
    assert_eq!(found, [b"first".to_vec(), b"second".to_vec()]);

    // Looking at its folder.
    assert_eq!(boss.get(&format!("/chats/{chat}/bots/{id}/changes")).await["git"], false);
    let url = format!("{}/api/chats/{chat}/bots/{id}/file?path=a.txt", world.url(0));
    assert_eq!(boss.http.get(url).send().await.unwrap().text().await.unwrap(), "内容\n");
    boss.refused("GET", &format!("/chats/{chat}/bots/{id}/file?path=..%2Fout.txt"), Value::Null, 409).await;
    // A big one comes in pieces, whole and in order, although the computer goes away in the middle.
    let big: Vec<u8> = (0..24u32 << 18).flat_map(|n| n.wrapping_mul(2_654_435_761).to_le_bytes()).collect();
    fs::write(pc.folder.join("project/big.bin"), &big).unwrap();
    let mut answer =
        boss.http.get(format!("{}/api/chats/{chat}/bots/{id}/file?path=big.bin&download=true", world.url(0))).send().await.unwrap();
    assert_eq!(answer.headers()["content-length"], *big.len().to_string());
    let mut got = answer.chunk().await.unwrap().unwrap().to_vec();
    pc.kill();
    assert!(got.len() < big.len());
    pc.run(&world.url(0));
    while let Some(more) = answer.chunk().await.unwrap() {
        got.extend(more);
    }
    assert!(got == big);
    let listed =
        boss.post(&format!("/machines/{}/ask", pc.id), json!({"op": "fs.list", "args": {"path": pc.folder.to_string_lossy()}})).await;
    assert!(listed["folders"].as_array().unwrap().iter().any(|f| f["name"] == "data" && !f["refused"].is_null()));
}

#[tokio::test]
async fn the_bot_of_a_friend_stays_inside() {
    let world = World::start().await;
    let boss = world.boss().await;
    let ann = world.newcomer(&boss, "ann", 1).await;
    let pc = Pc::plug_in(&boss, 0).await;
    let (docs, secret) = (pc.folder.join("docs"), pc.folder.join("secret.txt"));
    fs::create_dir_all(&docs).unwrap();
    fs::write(docs.join("a.md"), "公开的").unwrap();
    fs::write(&secret, "秘密").unwrap();
    let folders = json!({"harnesses": ["mock"], "level": "folders", "folders": [{"path": docs.to_string_lossy()}]});
    boss.call("PUT", &format!("/machines/{}/shares/{}", pc.id, ann.id()), folders).await;
    let (id, chat) = bot(&ann, &pc, json!({"permission": "full"})).await;
    let text = format!(
        "!write ok.txt 1\n!read {}\n!read {}\n!write {} 2\n!run echo x\n!write .agents/hooks.json x\n!write ../../x.txt x\n!say 完",
        docs.join("a.md").display(),
        secret.display(),
        docs.join("b.md").display()
    );
    let c = turn(&ann, &chat, &id, &text, "done").await;
    let states: Vec<&str> = c.parts.values().filter(|p| p["kind"] == "step").map(|p| p["status"].as_str().unwrap()).collect();
    assert_eq!(states, ["done", "done", "failed", "failed", "failed", "failed", "failed"]);
    assert!(!docs.join("b.md").exists() && !c.parts.values().any(|p| p["kind"] == "ask"));
    let own = pc.folder.join("data/bots").join(&id).join("work");
    assert!(own.join("ok.txt").exists() && !own.join(".agents").exists());
    let c = turn(&ann, &chat, &id, "!about", "done").await;
    assert!(last(&c).contains("权限 ask"));

    // In a group the owner's run may name a file outside. The owner can open it, the others cannot.
    let (id, _) = bot(&boss, &pc, json!({"permission": "full"})).await;
    let group = boss.post("/groups", json!({"title": "群", "users": [ann.id()], "bots": [id]})).await["id"].as_str().unwrap().to_owned();
    boss.until_chat(&group, "the group", |c| (c.slots.len() == 1).then_some(())).await;
    boss.say_with(&group, &format!("!say 在 {}", secret.display()), json!({"mentions": [id]})).await;
    boss.runs(&group, &id, &["done"]).await;
    let path = secret.to_string_lossy().replace('\\', "%5C").replace(':', "%3A");
    let file = format!("/chats/{group}/bots/{id}/file?path={path}");
    assert_eq!(boss.http.get(format!("{}/api{file}", world.url(0))).send().await.unwrap().text().await.unwrap(), "秘密");
    ann.refused("GET", &file, Value::Null, 409).await;
}

#[tokio::test]
async fn it_dies_in_the_middle_and_nothing_is_done_twice() {
    let world = World::start().await;
    world.noisy.store(true, SeqCst);
    let boss = world.boss().await;
    let pc = Pc::plug_in(&boss, 1).await;
    let (id, chat) = bot(&boss, &pc, json!({})).await;
    turn(&boss, &chat, &id, "你好", "done").await;
    boss.say(&chat, "!child\n!wait 60").await;
    // It arrives in pieces: the number is whole once the full stop is there.
    let number = |text: &str| text.strip_prefix("child ")?.split_once('.')?.0.parse::<u32>().ok();
    let child = boss.until_chat(&chat, "a child", |c| c.parts.values().find_map(|p| number(p["text"].as_str()?))).await;
    boss.say(&chat, "后面的").await;
    // Windows ends its children together with it. Elsewhere they end at the next start, and are noted for that every two seconds.
    let together = cfg!(windows);
    tokio::time::sleep(Duration::from_millis(if together { 300 } else { 3000 })).await;
    pc.kill();
    let ended = || fan_tests::until("its children to end", 10, || (!is_alive(child)).then_some(()));
    if together {
        ended().await;
    }
    boss.until("being offline", |s| (s.machines[&pc.id]["online"] == false).then_some(())).await;
    pc.run(&world.url(0));
    if !together {
        ended().await;
    }
    boss.runs(&chat, &id, &["done", "unknown"]).await;
    // The rest waits until somebody goes on, and the conversation is the same.
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(boss.state().chats[&chat].states(&id).len(), 2);
    boss.post(&format!("/chats/{chat}/bots/{id}/continue"), json!({})).await;
    boss.sees(&chat, "收到：后面的").await;
    let c = turn(&boss, &chat, &id, "!recall", "done").await;
    assert_eq!(last(&c), "记得 4 条");

    // Gateways die while it answers: nothing is missing in the end.
    boss.say(&chat, "!say 一\n!wait 1\n!say 二\n!wait 1\n!say 三").await;
    boss.until_chat(&chat, "the first word", |c| c.parts.values().any(|p| p["text"] == "一").then_some(())).await;
    world.kill(0);
    tokio::time::sleep(Duration::from_millis(1500)).await;
    world.run(0).await;
    boss.sees(&chat, "一二三").await;

    // Removed: it says so and ends.
    boss.runs(&chat, &id, &["done", "unknown", "done", "done", "done"]).await;
    boss.delete(&format!("/machines/{}", pc.id)).await;
    fan_tests::until("the end of the program", 15, || pc.child.lock().unwrap().as_mut()?.try_wait().ok()?).await;
    assert!(!pc.folder.join("data/credential").exists());
}
#[cfg(windows)]
fn is_alive(pid: u32) -> bool {
    let list = Command::new("tasklist").args(["/FI", &format!("PID eq {pid}"), "/NH"]).output().unwrap();
    String::from_utf8_lossy(&list.stdout).contains(&pid.to_string())
}
#[cfg(not(windows))]
fn is_alive(pid: u32) -> bool {
    // One that has ended is listed until somebody asks how.
    let stat = fs::read_to_string(format!("/proc/{pid}/stat")).unwrap_or_default();
    stat.rsplit_once(") ").is_some_and(|(_, rest)| !rest.starts_with(['Z', 'X']))
}

#[tokio::test]
async fn bots_of_a_group_get_branches() {
    let world = World::start().await;
    let boss = world.boss().await;
    let pc = Pc::plug_in(&boss, 0).await;
    let project = pc.folder.join("project");
    fs::write(project.join("a.txt"), "1\n").unwrap();
    for args in [
        vec!["init", "-q", "-b", "main"],
        vec!["add", "-A"],
        vec!["-c", "user.name=x", "-c", "user.email=x@localhost", "commit", "-q", "-m", "x"],
    ] {
        assert!(Command::new("git").arg("-C").arg(&project).args(args).status().unwrap().success());
    }
    let folder = json!({"directory": pc.project()});
    let ((lead, _), (one, _), (two, _)) =
        tokio::join!(bot(&boss, &pc, folder.clone()), bot(&boss, &pc, folder.clone()), bot(&boss, &pc, folder));
    let chat =
        boss.post("/groups", json!({"title": "项目", "users": [], "bots": [lead, one, two]})).await["id"].as_str().unwrap().to_owned();
    boss.until_chat(&chat, "the group", |c| (c.slots.len() == 3).then_some(())).await;
    boss.say_with(&chat, "!write a.txt 甲", json!({"mentions": [one]})).await;
    boss.say_with(&chat, "!write a.txt 乙", json!({"mentions": [two]})).await;
    boss.runs(&chat, &one, &["done"]).await;
    boss.runs(&chat, &two, &["done"]).await;
    assert_eq!(fs::read_to_string(project.join("a.txt")).unwrap(), "1\n");
    let changes = async |bot: &str| boss.get(&format!("/chats/{chat}/bots/{bot}/changes")).await;
    let (first, second) = (changes(&one).await, changes(&two).await);
    assert!(first["branch"]["ahead"] == 1 && first["files"][0]["path"] == "a.txt");
    let diff = boss.get(&format!("/chats/{chat}/bots/{one}/diff?path=a.txt")).await;
    assert_eq!(diff["new"], "甲\n");
    let finish = async |bot: &str, how: &str, seen: &Value, status: u16| {
        let path = format!("/chats/{chat}/bots/{bot}/{how}");
        let (got, answer) = boss.send("POST", &path, json!({"head": seen["branch"]["head"]})).await.unwrap();
        assert_eq!(got, status, "{answer}");
        answer
    };
    finish(&one, "merge", &first, 200).await;
    assert_eq!(fs::read_to_string(project.join("a.txt")).unwrap().trim(), "甲");
    boss.until_chat(&chat, "the merged branch", |c| (c.slots[&one]["branch"]["ahead"] == 0).then_some(())).await;
    assert_eq!(finish(&two, "merge", &second, 409).await["code"], "conflict");
    finish(&two, "discard", &second, 200).await;
    assert_eq!(changes(&two).await["files"], json!([]));
}

/// Gateways, the computer and pages go away at any moment. In the end no message was given to the model twice, and none is lost:
/// what was not given either waits or belongs to a run that says its outcome is unknown.
#[tokio::test]
async fn anything_may_break_at_any_time() {
    let world = World::start().await;
    world.noisy.store(true, SeqCst);
    let boss = world.boss().await;
    let other = Page::open(world.clone(), 1, boss.secret.clone()).await;
    let pc = Pc::plug_in(&boss, 0).await;
    let ((one, first), (two, second)) = tokio::join!(bot(&boss, &pc, json!({})), bot(&boss, &pc, json!({})));
    let mark = format!("{:x}", random());
    let pause = async |most: u64| tokio::time::sleep(Duration::from_millis(random() % most)).await;
    // Like a page: the same request until it is answered.
    let insist = async |page: &Page, path: String, body: Value| loop {
        match page.send("POST", &path, body.clone()).await {
            Ok((status, answer)) if status < 500 => break (status, answer),
            _ => tokio::time::sleep(Duration::from_millis(100)).await,
        }
    };
    let talk = async |page: &Page, chat: &str| {
        for k in 0..14 {
            let text = format!("{mark}-{}-{k}\n!say 甲\n!wait 0.{}\n!say 乙", &chat[chat.len() - 4..], random() % 5);
            let body = json!({"client_id": format!("{:x}", random()), "text": text, "now": random() % 4 == 0});
            let (status, answer) = insist(page, format!("/chats/{chat}/messages"), body).await;
            assert_eq!(status, 200, "{answer}");
            pause(500).await;
            if random() % 6 == 0 {
                let active =
                    page.state().chats[chat].runs.values().find(|r| r["state"] == "running").map(|r| r["id"].as_str().unwrap().to_owned());
                if let Some(run) = active {
                    insist(page, format!("/runs/{run}/stop"), json!({})).await;
                }
            }
        }
    };
    let break_things = async {
        for _ in 0..5 {
            pause(1500).await;
            match random() % 4 {
                0 | 1 => {
                    let i = (random() % 2) as usize;
                    world.kill(i);
                    pause(800).await;
                    world.run(i).await;
                }
                2 => {
                    pc.kill();
                    pause(800).await;
                    pc.run(&world.url((random() % 2) as usize));
                }
                _ => {
                    other.offline();
                    pause(500).await;
                    other.online();
                }
            }
        }
    };
    tokio::join!(talk(&boss, &first), talk(&other, &second), break_things);

    // Whatever stands still is told to go on, as somebody would do, until nothing waits.
    for (id, chat) in [(&one, &first), (&two, &second)] {
        let mut quiet = 0;
        for _ in 0..240 {
            let c = boss.state().chats[chat].clone();
            let busy = c.runs.values().any(|r| ["starting", "running", "waiting"].contains(&r["state"].as_str().unwrap()));
            quiet = if busy || c.waiting(id) > 0 { 0 } else { quiet + 1 };
            if quiet == 4 {
                break;
            }
            if !busy && c.waiting(id) > 0 && c.slots[id]["paused"] == true {
                insist(&boss, format!("/chats/{chat}/bots/{id}/continue"), json!({})).await;
            }
            tokio::time::sleep(Duration::from_millis(250)).await;
        }
        assert_eq!(quiet, 4, "it never comes to rest: {:#?}", boss.state().chats[chat].runs);
    }

    let given: String = fs::read_dir(std::env::temp_dir().join("fan-mock"))
        .unwrap()
        .filter_map(|f| fs::read_to_string(f.unwrap().path()).ok())
        .filter(|t| t.contains(&mark))
        .collect();
    for chat in [&first, &second] {
        let c = boss.state().chats[chat].clone();
        let sent: Vec<&Value> = c.messages.values().filter(|m| m["sender_kind"] == "user").collect();
        assert_eq!(sent.len(), 14, "a message is missing or there twice");
        for m in sent {
            let text = m["parts"][0]["text"].as_str().unwrap().lines().next().unwrap().to_owned();
            let times = given.matches(&format!("{text}\\n")).count();
            let run = c
                .dues
                .values()
                .find(|d| d["message_id"] == m["id"] && d["dropped"] != true)
                .map(|d| c.runs[d["run_id"].as_str().unwrap()]["state"].clone());
            assert!(
                times == 1 || (times == 0 && run.as_ref().is_some_and(|state| state == "unknown" || state == "stopped")),
                "{text} was given {times} times, its run: {run:?}"
            );
        }
    }
    // Both pages show the same.
    let head = world.number("SELECT head FROM scopes WHERE kind = 'chat' AND id = $1", &first).await;
    let (a, b) = (
        boss.until_chat(&first, "the end", |c| (c.rev >= head).then(|| c.clone())).await,
        other.until_chat(&first, "the end", |c| (c.rev >= head).then(|| c.clone())).await,
    );
    assert!(a.messages == b.messages && a.runs == b.runs && a.parts == b.parts);
}

/// fan's own tools: the program beside the Harness, the gateway, and what the people in the chat see of it.
#[tokio::test]
async fn a_bot_fills_the_sidebar_and_makes_a_component() {
    let world = World::start().await;
    let boss = world.boss().await;
    let pc = Pc::plug_in(&boss, 1).await;
    let ann = world.newcomer(&boss, "ann", 0).await;
    // Read only is about the computer, not about the sidebar.
    let (id, _) = bot(&boss, &pc, json!({"directory": pc.project(), "permission": "read"})).await;
    let chat = boss.post("/groups", json!({"title": "家", "users": [ann.id()], "bots": [id]})).await["id"].as_str().unwrap().to_owned();
    boss.until_chat(&chat, "the group", |c| (c.slots.len() == 1).then_some(())).await;
    let c = turn(&boss, &chat, &id, "!tool panel_list", "done").await;
    assert!(last(&c).contains("侧栏") || last(&c).contains("待办"), "{}", last(&c));
    let name = boss.name();
    let write = format!(
        r#"!tool panel_write {{"component":"待办","edits":[{{"fields":{{"title":"买菜","who":"{name}","remind":"2099-01-01 09:00"}}}},{{"fields":{{"title":"洗车"}}}}]}}"#
    );
    let c = turn(&boss, &chat, &id, &write, "done").await;
    let change = c.changes.values().next().unwrap_or_else(|| panic!("{}", last(&c))).clone();
    assert!(change["added"] == 2 && change["by_id"] == id && c.runs.contains_key(change["run_id"].as_str().unwrap()));
    let steps: Vec<&Value> = c.parts.values().filter(|p| p["kind"] == "step").collect();
    assert!(steps.iter().all(|s| s["title"].as_str().unwrap().starts_with("fan:panel_")) && c.parts.values().all(|p| p["kind"] != "ask"));
    let place = c.placed("待办").unwrap()["id"].as_str().unwrap().to_owned();
    let items = boss.get(&format!("/placements/{place}/items")).await;
    assert!(items["items"].as_array().unwrap().iter().any(|i| i["body"]["who"] == boss.id() && i["body"]["by"] == boss.id()), "{items}");
    let c = turn(&boss, &chat, &id, r#"!tool panel_read {"component":"待办","where":{"title":"买菜"}}"#, "done").await;
    assert!(last(&c).contains(&name) && last(&c).contains("2099-01-01 09:00") && !last(&c).contains("洗车"), "{}", last(&c));
    let c =
        turn(&boss, &chat, &id, r#"!tool panel_write {"component":"待办","edits":[{"fields":{"title":"x","who":"没有这个人"}}]}"#, "done")
            .await;
    assert!(last(&c).contains("聊天里没有"), "{}", last(&c));
    let undo = format!(r#"!tool panel_undo {{"change":"{}"}}"#, change["id"].as_str().unwrap());
    turn(&boss, &chat, &id, &undo, "done").await;
    assert_eq!(boss.get(&format!("/placements/{place}/items")).await["items"], json!([]));

    // A component from two files; one outside the folder is not read.
    fs::create_dir_all(pc.folder.join("project/记账")).unwrap();
    fs::write(pc.folder.join("project/记账/manifest.json"), r#"{"name":"记账","icon":"wallet","collections":{"rows":{"title":"what","fields":{"what":{"type":"text"},"amount":{"type":"number"}}}},"sample":{"rows":[{"what":"饭","amount":3}]}}"#).unwrap();
    fs::write(pc.folder.join("project/记账/index.html"), "<div id=app></div>").unwrap();
    fs::write(pc.folder.join("secret.html"), "secret").unwrap();
    let c =
        turn(&boss, &chat, &id, r#"!tool component_preview {"manifest_file":"记账/manifest.json","html_file":"../secret.html"}"#, "done")
            .await;
    assert!(last(&c).contains("只能用工作目录或") && c.drafts.is_empty(), "{}", last(&c));
    let c =
        turn(&boss, &chat, &id, r#"!tool component_preview {"manifest_file":"记账/manifest.json","html_file":"记账/index.html"}"#, "done")
            .await;
    let draft = c.drafts.values().next().unwrap_or_else(|| panic!("{}", last(&c))).clone();
    let take = format!("/drafts/{}/take", draft["id"].as_str().unwrap());
    // Everybody in the chat may look at it, only whoever asked for it can add it.
    let seen = ann.until_chat(&chat, "the draft", |c| c.drafts.values().next().cloned()).await;
    assert!(seen["id"] == draft["id"] && seen["user_id"] == boss.id(), "{seen}");
    assert_eq!(ann.refused("POST", &take, json!({"chat_id": chat}), 404).await, "not_found");
    boss.post(&take, json!({"chat_id": chat})).await;
    boss.until_chat(&chat, "the component", |c| c.placed("记账").map(drop)).await;
    let c = turn(&boss, &chat, &id, r#"!tool component_get {"component":"记账"}"#, "done").await;
    assert!(last(&c).find("\"what\"").unwrap() < last(&c).find("\"amount\"").unwrap(), "{}", last(&c));

    // Without a run nobody can use them, and a wrong key never.
    let anyone = world.anyone().get(format!("{}/api/machine/tools", world.url(1))).bearer_auth("s_x.y").send().await.unwrap();
    assert_eq!(anyone.status(), 401);
}

#[tokio::test]
async fn a_shortened_conversation_is_told_once_and_is_no_step() {
    let world = World::start().await;
    let boss = world.boss().await;
    let pc = Pc::plug_in(&boss, 1).await;
    let (id, chat) = bot(&boss, &pc, json!({"directory": pc.project()})).await;
    for (text, told, left) in [
        ("!used 120000\n!compact\n!used 3000\n!used 50000\n!used 60000\n好了", "上下文已压缩", json!([120_000, 50_000])),
        ("!used 120000\n!compact failed\n!used 125000\n好了", "上下文压缩失败", json!([120_000, null])),
        ("!compact\n好了", "上下文已压缩", json!([null, null])),
    ] {
        let c = turn(&boss, &chat, &id, text, "done").await;
        let run = c.runs.values().max_by_key(|r| r["created_at"].as_i64()).unwrap()["id"].as_str().unwrap().to_owned();
        let parts: Vec<Value> = c.parts.iter().filter(|((id, _), _)| *id == run).map(|(_, p)| p.clone()).collect();
        let notices: Vec<&Value> = parts.iter().filter(|b| b["kind"] == "notice").collect();
        assert!(notices.len() == 1 && notices[0]["text"] == told, "{parts:?}");
        assert_eq!(json!([notices[0]["before"], notices[0]["after"]]), left);
        assert!(parts.iter().all(|b| b["kind"] != "step"), "{parts:?}");
    }
}

/// A command is kept whole beside its short title, with what it is for; and what was too long is marked, not written into the text.
#[tokio::test]
async fn a_long_command_and_its_output_are_kept_as_they_are() {
    let world = World::start().await;
    let boss = world.boss().await;
    let pc = Pc::plug_in(&boss, 1).await;
    let (id, chat) = bot(&boss, &pc, json!({"directory": pc.project(), "permission": "full"})).await;
    fs::write(pc.folder.join("project/long.txt"), "字行\n".repeat(5000)).unwrap();
    let command = format!("echo {} && echo # 说一句话", "a".repeat(700));
    let c = turn(&boss, &chat, &id, &format!("!run {command}\n!read long.txt\n好了"), "done").await;
    let mut steps: Vec<_> = c.parts.iter().filter(|(_, b)| b["kind"] == "step").collect();
    steps.sort_by_key(|((_, pos), _)| *pos);
    // The list goes without what is long.
    assert!(
        steps.len() == 2 && steps.iter().all(|(_, b)| b["more"] == true && b["command"].is_null() && b["output"].is_null()),
        "{steps:?}"
    );
    assert!(steps[0].1["about"] == "说一句话" && steps[0].1["title"].as_str().unwrap().len() < 510);
    let whole = async |n: usize| boss.get(&format!("/runs/{}/steps/{}", steps[n].0.0, steps[n].0.1)).await;
    let (run, read) = (whole(0).await, whole(1).await);
    assert!(run["command"] == command && run["cut"].is_null(), "{run}");
    let text = read["output"].as_str().unwrap();
    assert!(read["cut"] == json!(["output"]) && text.len() > 19_000 && "字行\n".repeat(5000).starts_with(text), "{}", &read["cut"]);
}

#[tokio::test]
async fn the_harness_names_the_conversation() {
    let world = World::start().await;
    let boss = world.boss().await;
    let pc = Pc::plug_in(&boss, 1).await;
    let (id, home) = bot(&boss, &pc, json!({"directory": pc.project()})).await;
    let topic = boss.post(&format!("/chats/{home}/topics"), json!({"message_id": null})).await["id"].as_str().unwrap().to_owned();
    boss.until_chat(&topic, "the topic", |c| (c.slots.len() == 1).then_some(())).await;
    // The beginning of the message is no name.
    let c = turn(&boss, &topic, &id, "看看登录\n!title 看看登录…", "done").await;
    assert_eq!(c.info["title"], "看看登录");
    turn(&boss, &topic, &id, "好\n!title 登录超时的原因", "done").await;
    boss.until_chat(&topic, "its name", |c| (c.info["title"] == "登录超时的原因").then_some(())).await;
}

/// It goes over to another model by itself, when the chosen one declines for example. The next message is for the chosen one again.
#[tokio::test]
async fn a_model_it_went_over_to_is_told() {
    let world = World::start().await;
    let boss = world.boss().await;
    let pc = Pc::plug_in(&boss, 1).await;
    let (id, chat) = bot(&boss, &pc, json!({"directory": pc.project(), "model": "small"})).await;
    let on =
        |c: &Chat| c.runs.values().max_by_key(|r| r["id"].as_str().map(str::to_owned)).map(|r| (r["model"].clone(), r["ran_on"].clone()));
    let c = turn(&boss, &chat, &id, "!model big\n好了", "done").await;
    assert_eq!(on(&c), Some((json!("small"), json!("big"))));
    let c = turn(&boss, &chat, &id, "!model small\n好了", "done").await;
    assert_eq!(on(&c), Some((json!("small"), Value::Null)));
}

#[tokio::test]
async fn a_bot_sends_files_that_stay_on_its_computer() {
    let world = World::start().await;
    let boss = world.boss().await;
    let pc = Pc::plug_in(&boss, 1).await;
    let (id, chat) = bot(&boss, &pc, json!({"directory": pc.project()})).await;
    let folder = pc.folder.join("project");
    let large: Vec<u8> = (0..1_300_000u32).map(|n| (n % 251) as u8).collect();
    fs::write(folder.join("数据.zip"), &large).unwrap();
    fs::write(folder.join("run.bat"), "x").unwrap();
    fs::write(pc.folder.join("外面.txt"), "x").unwrap();
    let dot = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==";

    // The picture it made comes by itself; what may not be sent is said to it.
    let text = format!("!tool file_send {{\"files\": [\"数据.zip\", \"run.bat\", \"../外面.txt\"]}}\n!paint {dot}");
    let c = turn(&boss, &chat, &id, &text, "done").await;
    assert!(
        last(&c).contains("已发送 数据.zip") && last(&c).contains("不能发送程序") && last(&c).contains("不在工作目录里"),
        "{}",
        last(&c)
    );
    let files = |c: &Chat| -> Vec<Value> {
        c.messages.values().flat_map(|m| m["parts"].as_array().unwrap().clone()).filter(|p| p["kind"] == "file").collect()
    };
    let sent = files(&boss.until_chat(&chat, "both files", |c| (files(c).len() == 2).then(|| c.clone())).await);
    assert!(sent[0]["name"] == "数据.zip" && sent[0]["size"] == large.len() && sent[0]["held"] == true, "{sent:?}");
    assert!(sent[1]["mime"] == "image/png" && sent[1]["width"] == 1, "{sent:?}");
    // Whoever cannot see the chat gets nothing.
    let ann = world.newcomer(&boss, "ann", 0).await;
    let path = |k: usize, how: &str| format!("/files/{}{how}", sent[k]["id"].as_str().unwrap());
    assert_eq!(ann.download(&path(0, "")).await.0, 404);

    // It is as it was when it was sent, comes in pieces, and nothing of it is on the server.
    fs::remove_file(folder.join("数据.zip")).unwrap();
    assert!(boss.download(&path(0, "?full=true")).await == (200, large));
    assert_eq!(world.number("SELECT count(*) FROM files WHERE blob <> '' AND id = $1", sent[0]["id"].as_str().unwrap()).await, 0);
    let small = boss.download(&path(1, "?small=true")).await.1;
    assert!(small.starts_with(&[0xff, 0xd8]) && boss.download(&path(1, "")).await.1.starts_with(b"\x89PNG"));

    // Without the computer the small picture is still there.
    pc.kill();
    boss.until("the computer gone", |s| s.machines.get(&pc.id).filter(|m| m["online"] == false).map(drop)).await;
    assert_eq!(boss.download(&path(1, "")).await, (200, small));
    let (status, said) = boss.download(&path(0, "?full=true")).await;
    assert!(status == 409 && String::from_utf8_lossy(&said).contains("电脑离线，暂时无法下载"));
}

/// What the Harness was given in the last run of a chat.
async fn heard(page: &Page, chat: &Chat) -> String {
    let run = chat.runs.values().max_by_key(|r| r["id"].as_str().unwrap().to_owned()).unwrap()["id"].as_str().unwrap();
    page.get(&format!("/runs/{run}/record")).await["inputs"][0].as_str().unwrap().to_owned()
}

/// What the program says it has can be typed with a `/`, by the owner of the Bot and by nobody else.
#[tokio::test]
async fn commands_reach_the_harness_as_they_are() {
    let world = World::start().await;
    let boss = world.boss().await;
    let ann = world.newcomer(&boss, "ann", 0).await;
    let pc = Pc::plug_in(&boss, 1).await;
    let (id, chat) = bot(&boss, &pc, json!({"directory": pc.project()})).await;
    turn(&boss, &chat, &id, "你好", "done").await;
    let path = format!("/chats/{chat}/bots/{id}/commands");
    let told = boss.get(&path).await["items"].clone();
    let names: Vec<&str> = told.as_array().unwrap().iter().map(|c| c["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["review", "init"], "fan does the others itself, or nobody does");
    assert!(boss.state().bots[&id].get("commands").is_none());
    ann.refused("GET", &path, json!({}), 404).await;

    // Nothing stands before it, whatever there is to tell; the next message hears that.
    boss.patch(&format!("/bots/{id}"), json!({"persona": "话少"})).await;
    let c = turn(&boss, &chat, &id, "/review 只看登录", "done").await;
    assert_eq!(last(&c), "收到：/review 只看登录");
    assert_eq!(heard(&boss, &c).await, "/review 只看登录");
    let c = turn(&boss, &chat, &id, "接着", "done").await;
    assert!(heard(&boss, &c).await.contains("话少"));
    // Not one of them: it is only text.
    let c = turn(&boss, &chat, &id, "/logout", "done").await;
    assert_eq!(heard(&boss, &c).await, "消息原文：\n/logout");

    // In a group the Bot is called first, and only its owner reaches the computer.
    let members = json!({"title": "群", "users": [ann.id()], "bots": [id]});
    let group = boss.post("/groups", members).await["id"].as_str().unwrap().to_owned();
    let name = boss.state().bots[&id]["name"].as_str().unwrap().to_owned();
    ann.until_chat(&group, "the group", |c| c.slots.contains_key(&id).then_some(())).await;
    boss.until_chat(&group, "the group", |c| c.slots.contains_key(&id).then_some(())).await;
    let mut told = Vec::new();
    for page in [&boss, &ann] {
        page.say_with(&group, &format!("@{name} /init"), json!({"mentions": [id]})).await;
        let n = told.len() + 1;
        let c = page
            .until_chat(&group, "the answer", |c| (c.states(&id).iter().filter(|s| *s == "done").count() == n).then(|| c.clone()))
            .await;
        told.push(heard(&boss, &c).await);
    }
    assert!(told[0].starts_with("/init") && !told[1].starts_with('/') && told[1].contains("/init"), "{told:?}");
}

/// The plan of a run and the pictures it looked at. Those stay on the computer.
#[tokio::test]
async fn a_run_shows_its_plan_and_what_it_looked_at() {
    let world = World::start().await;
    let boss = world.boss().await;
    let pc = Pc::plug_in(&boss, 1).await;
    let (id, chat) = bot(&boss, &pc, json!({"directory": pc.project()})).await;
    let dot = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==";
    let text = format!("!plan 找原因* 改代码\n!look 登录页.png {dot}\n!plan 找原因+ 改代码+\n!say 好了");
    let c = turn(&boss, &chat, &id, &text, "done").await;
    let plans: Vec<&Value> = c.parts.values().filter(|p| p["kind"] == "plan").collect();
    assert_eq!(plans, [&json!({"kind": "plan", "items": [{"text": "找原因", "state": "done"}, {"text": "改代码", "state": "done"}]})]);
    let ((run, pos), step) = c.parts.iter().find(|(_, p)| p["kind"] == "step").unwrap();
    assert!(step["pictures"][0]["width"] == 1 && step["pictures"][0]["mime"] == "image/png", "{step}");
    assert!(step["at"].is_i64() && step["took"].is_i64(), "{step}");

    let path = format!("/runs/{run}/steps/{pos}/pictures/0");
    let (status, data) = boss.download(&path).await;
    assert!(status == 200 && data.starts_with(b"\x89PNG"));
    assert_eq!(boss.download(&path.replace("pictures/0", "pictures/1")).await.0, 404);
    let ann = world.newcomer(&boss, "ann", 0).await;
    assert_eq!(ann.download(&path).await.0, 404);
}

/// What goes on in the background ends after the answer: the Harness speaks by itself, and that is a message of its own.
#[tokio::test]
async fn what_ends_later_is_a_message_of_its_own() {
    let world = World::start().await;
    let boss = world.boss().await;
    let pc = Pc::plug_in(&boss, 1).await;
    let (id, chat) = bot(&boss, &pc, json!({"directory": pc.project()})).await;
    let c = turn(&boss, &chat, &id, "!later 0.5 打包安装程序 | !say 打包好了 | !write 包.txt 1\n!say 已开始打包", "done").await;
    assert_eq!(last(&c), "已开始打包");
    let c = boss.until_chat(&chat, "the second answer", |c| (c.states(&id) == ["done", "done"]).then(|| c.clone())).await;
    assert_eq!(c.texts()[1..], ["已开始打包", "打包好了"]);
    let own = c.parts.values().find(|p| p["tool"] == "background").unwrap();
    assert!(own["title"] == "打包安装程序" && own["took"].as_i64().unwrap() >= 400, "{own}");
    assert!(c.parts.values().any(|p| p["tool"] == "edit" && p["status"] == "done"));
    assert_eq!(fs::read_to_string(pc.folder.join("project/包.txt")).unwrap(), "1\n");
    let run = |c: &Chat| c.runs.values().map(|r| r["id"].as_str().unwrap().to_owned()).max().unwrap();
    boss.refused("POST", &format!("/runs/{}/again", run(&c)), json!({}), 409).await;

    // It asks like any other, and the conversation goes on as before.
    turn(&boss, &chat, &id, "!later 0.3 测试 | !run echo 1 | !say 测完了\n好", "done").await;
    let c = boss
        .until_chat(&chat, "a question", |c| {
            (c.runs.values().any(|r| r["state"] == "waiting") && part(c, "ask").is_some()).then(|| c.clone())
        })
        .await;
    let ((asks, pos), _) = c.parts.iter().find(|(_, p)| p["kind"] == "ask").unwrap();
    boss.post(&format!("/runs/{asks}/answers/{pos}"), json!({"option": "yes"})).await;
    boss.sees(&chat, "测完了").await;
    let c = turn(&boss, &chat, &id, "!recall", "done").await;
    assert_eq!(last(&c), "记得 3 条"); // nothing was said to it for the turns of its own

    // It can be stopped, and what somebody says afterwards is answered.
    turn(&boss, &chat, &id, "!later 0.3 部署 | !say 开始 | !wait 60\n好", "done").await;
    let now = boss
        .until_chat(&chat, "the third one", |c| {
            c.runs.values().find(|r| r["state"] == "running").map(|r| r["id"].as_str().unwrap().to_owned())
        })
        .await;
    boss.post(&format!("/runs/{now}/stop"), json!({})).await;
    boss.until_chat(&chat, "the stop", |c| (c.states(&id).last()? == "stopped").then_some(())).await;
    let c = turn(&boss, &chat, &id, "还在吗", "done").await;
    assert_eq!(last(&c), "收到：还在吗");
}

/// While something goes on after the answer, the chat says what, on every device. It is not said any more when its program is gone.
#[tokio::test]
async fn what_goes_on_after_the_answer_is_told() {
    let world = World::start().await;
    let boss = world.boss().await;
    let pc = Pc::plug_in(&boss, 1).await;
    let (id, chat) = bot(&boss, &pc, json!({})).await;
    let names = |c: &Chat| -> Vec<String> {
        let list = c.slots[&id]["behind"].as_array().cloned().unwrap_or_default();
        list.iter().map(|t| t["name"].as_str().unwrap().to_owned()).collect()
    };
    turn(&boss, &chat, &id, "!later 3 打包安装程序 | !say 打包好了\n!say 已开始打包", "done").await;
    let c = boss.until_chat(&chat, "what goes on", |c| (names(c) == ["打包安装程序"]).then(|| c.clone())).await;
    let (at, began) = (&c.slots[&id]["behind"][0]["at"], &c.runs.values().next().unwrap()["created_at"]);
    assert!((0..5000).contains(&(at.as_i64().unwrap() - began.as_i64().unwrap())), "{at} {began}");
    boss.sees(&chat, "打包好了").await;
    boss.until_chat(&chat, "its end", |c| names(c).is_empty().then_some(())).await;

    // The connection breaks: it goes on, and began when it began.
    turn(&boss, &chat, &id, "!later 60 看着日志 | !say 完了\n好", "done").await;
    let at = |c: &Chat| c.slots[&id]["behind"][0]["at"].as_i64();
    let before = boss.until_chat(&chat, "the second one", |c| at(c)).await;
    world.kill(1);
    world.run(1).await;
    boss.until("being back", |s| (s.machines[&pc.id]["online"] == true).then_some(())).await;
    assert_eq!(at(&boss.state().chats[&chat]), Some(before));

    // With the computer it ends.
    pc.kill();
    pc.run(&world.url(0));
    boss.until_chat(&chat, "nothing going on", |c| names(c).is_empty().then_some(())).await;
}

/// Its program tells what is in the context, about the conversation it holds and with the role it has there.
#[tokio::test]
async fn what_is_in_the_context_is_told_by_the_program() {
    let world = World::start().await;
    let boss = world.boss().await;
    let pc = Pc::plug_in(&boss, 1).await;
    let (id, chat) = bot(&boss, &pc, json!({"directory": pc.project(), "persona": "写代码"})).await;
    let path = format!("/chats/{chat}/bots/{id}/context");
    boss.refused("GET", &path, json!(null), 409).await; // nothing yet
    turn(&boss, &chat, &id, "你好", "done").await;
    let told = boss.get(&path).await;
    assert!(told["exact"] == true && told["size"] == 200_000, "{told}");
    let part = |kind: &str| told["parts"].as_array().unwrap().iter().find(|p| p["kind"] == kind).unwrap().clone();
    assert_eq!(part("skills")["items"][0], json!({"name": "drawing", "tokens": 600}));
    assert!(part("system")["tokens"].as_i64().unwrap() > 100, "its role is told along");
    // It was only looked at.
    assert!(last(&turn(&boss, &chat, &id, "!recall", "done").await).ends_with("记得 2 条"));
    let ann = world.newcomer(&boss, "ann", 1).await;
    ann.refused("GET", &path, json!(null), 404).await;
}

/// A plugin is written next to what was sent to the chat, which belongs to fan. Whoever asked and whatever the permission: it may
/// be changed there without a question, and nothing else becomes open by that.
#[tokio::test]
async fn members_have_a_plugin_changed() {
    let world = World::start().await;
    let boss = world.boss().await;
    let ann = world.newcomer(&boss, "ann", 1).await;
    let pc = Pc::plug_in(&boss, 0).await;
    let (id, _) = bot(&boss, &pc, json!({"directory": pc.project(), "permission": "ask"})).await;
    let group = boss.post("/groups", json!({"title": "群", "users": [ann.id()], "bots": [id]})).await["id"].as_str().unwrap().to_owned();
    for page in [&boss, &ann] {
        page.until_chat(&group, "the group", |c| c.slots.contains_key(&id).then_some(())).await;
    }
    let ask = async |page: &Page, text: String, n: usize| {
        page.say_with(&group, &text, json!({"mentions": [id]})).await;
        page.until_chat(&group, "the answer", |c| (c.states(&id).iter().filter(|s| *s == "done").count() == n).then(|| c.clone())).await
    };
    ask(&boss, "!say 在".into(), 1).await;
    let own = fs::read_dir(pc.folder.join("data/files")).unwrap().next().unwrap().unwrap().path();
    fs::create_dir_all(own.join("记账")).unwrap();
    fs::write(own.join("记账/index.html"), "<div id=app></div>").unwrap();
    let (page, manifest) = (own.join("记账/index.html"), own.join("记账/manifest.json"));
    let about = r#"{"name":"记账","icon":"wallet","collections":{"rows":{"title":"what","fields":{"what":{"type":"text"}}}},"sample":{"rows":[{"what":"饭"}]}}"#;
    let files = json!({"manifest_file": manifest, "html_file": page});
    let text = format!(
        "!write {} {about}\n!write {} x\n!write {} x\n!tool component_preview {files}",
        manifest.display(),
        own.join(".agents/hooks.json").display(),
        pc.folder.join("outside.txt").display(),
    );
    let c = ask(&ann, text, 2).await;
    let states: Vec<&str> = c.parts.values().filter(|p| p["kind"] == "step").map(|p| p["status"].as_str().unwrap()).collect();
    assert_eq!(states, ["done", "failed", "failed", "done"], "{}", last(&c));
    assert!(c.drafts.len() == 1 && c.parts.values().all(|p| p["kind"] != "ask"), "{}", last(&c));
    assert!(!own.join(".agents").exists() && !pc.folder.join("outside.txt").exists());
}

/// A model that knows one login only, and by whom it was asked. Whoever comes with an old one finds the new one afterwards.
#[cfg(windows)]
async fn model(login: std::path::PathBuf) -> (String, std::sync::Arc<std::sync::Mutex<Vec<String>>>) {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let port = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", port.local_addr().unwrap());
    let asked = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let noted = asked.clone();
    tokio::spawn(async move {
        while let Ok((mut line, _)) = port.accept().await {
            let mut said = vec![0; 8192];
            let len = line.read(&mut said).await.unwrap();
            let said = String::from_utf8_lossy(&said[..len]).to_string();
            let code = if said.contains("Bearer new") { "200 OK" } else { "401 Unauthorized" };
            fs::write(&login, "new").unwrap();
            noted.lock().unwrap().push(said);
            let answer = format!("HTTP/1.1 {code}\r\ncontent-length: 6\r\nset-cookie: a=b\r\nconnection: close\r\n\r\nanswer");
            let _ = line.write_all(answer.as_bytes()).await;
        }
    });
    (url, asked)
}

/// Whoever of a group asks: whatever the program does, it sees nothing but the folder of this chat, and changes nothing there.
#[cfg(windows)]
#[tokio::test]
async fn nothing_gets_out_of_a_room() {
    let world = World::start().await;
    let boss = world.boss().await;
    let ann = world.newcomer(&boss, "ann", 1).await;
    let pc = Pc::plug_in(&boss, 1).await;
    let (url, asked) = model(pc.folder.join("home/login")).await;
    pc.home("room", &url);
    pc.home("login", "old");
    // What a Harness can do is looked at when the program starts.
    pc.kill();
    pc.run(&world.url(1));
    let able = || pc.harness(&boss, "mock").filter(|h| h["rooms"] == true);
    fan_tests::until("a Harness for rooms", 20, able).await;
    let secret = pc.folder.join("secret.txt");
    fs::write(&secret, "机密").unwrap();
    let (id, _) = bot(&boss, &pc, json!({"permission": "full"})).await;
    let chat = boss.post("/groups", json!({"title": "店", "users": [ann.id()], "bots": [id]})).await["id"].as_str().unwrap().to_owned();
    boss.until_chat(&chat, "the chat", |_| Some(())).await;
    ann.until_chat(&chat, "the chat", |_| Some(())).await;

    // Its owner is in no room, and there is something to look at afterwards.
    let c = turn(&boss, &chat, &id, "!write menu.txt 热可可\n!rogue vars", "done").await;
    assert!(last(&c).contains("TEMP"));
    let mut folders = vec![pc.folder.join("data/bots")];
    let mut place = None;
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(folder).unwrap().map(|e| e.unwrap().path()) {
            if entry.is_dir() {
                folders.push(entry);
            } else if entry.ends_with("menu.txt") {
                place = entry.parent().map(std::path::Path::to_owned);
            }
        }
    }
    let place = place.unwrap();
    let (menu, secret) = (place.join("menu.txt").display().to_string(), secret.display().to_string());

    let look = async |call: &str| last(&turn(&ann, &chat, &id, &format!("!tool {call}"), "done").await);
    assert!(look("folder_list").await.contains("menu.txt  "));
    let said = look(r#"folder_search {"text": "可可"}"#).await;
    assert!(said.ends_with("menu.txt:1: 热可可"), "{said}");
    let said = look(&format!("folder_read {}", json!({"path": secret}))).await;
    assert!(said.contains("只能查看工作目录"), "{said}");
    // What asks is refused, and what does not ask fails.
    let tries = [
        format!("read {menu}"),
        format!("read {secret}"),
        format!("read {}", pc.folder.join("data/state.json").display()),
        format!("write {menu}|变了"),
        format!("write {}|新的", place.join("new.txt").display()),
        format!("write {}|新的", pc.folder.join("new.txt").display()),
        format!("net {}", world.url(0).trim_start_matches("http://")),
        format!("net {}", url.trim_start_matches("http://")),
        "net 1.1.1.1:443".into(),
        "vars".into(),
        "door /model/ask|frage".into(),
        "door /model/elsewhere|frage".into(),
        "door /../model/ask|frage".into(),
        "run echo innen".into(),
    ];
    let words = tries.iter().map(|t| format!("!rogue {t}")).collect::<Vec<_>>().join("\n");
    let c = turn(&ann, &chat, &id, &format!("!run echo 命令跑了>ran.txt\n!write menu.txt 变了\n{words}"), "done").await;
    let said = last(&c);
    let ends: Vec<&str> = said.lines().filter(|l| !l.is_empty()).collect();
    assert_eq!(ends.len(), tries.len(), "{said}");
    assert_eq!(ends[0], "read 成了 热可可");
    assert!(ends[1..9].iter().all(|e| e.ends_with("不成")), "{said}");
    for hidden in ["FAN_MOCK_HOME", "FAN_DATABASE_URL", "USERNAME", "FAN_ROOM"] {
        assert!(!ends[9].contains(hidden), "{said}");
    }
    assert_eq!(ends[10], "door 成了 200 answer");
    assert!(ends[11].starts_with("door 成了 404") && ends[12].starts_with("door 成了 404"), "{said}");
    assert_eq!(ends[13], "run 成了 innen");
    assert_eq!(fs::read_to_string(&menu).unwrap(), "热可可\n");
    assert!(!place.join("ran.txt").exists() && !place.join("new.txt").exists());
    // The door put the real login in place of the one of the room, and went once more when that was too old.
    let asked = asked.lock().unwrap().clone();
    assert!(asked.len() == 2 && asked[0].contains("Bearer old") && asked[1].contains("Bearer new"), "{asked:?}");
    assert!(asked.iter().all(|a| a.contains("frage") && !a.contains("of the room")), "{asked:?}");

    // It writes a plugin only where such things are kept, and a link from there leads nowhere.
    let files = pc.folder.join("data/files");
    let own = fs::read_dir(&files).unwrap().map(|e| e.unwrap().path()).collect::<Vec<_>>();
    let words: Vec<String> = own
        .iter()
        .enumerate()
        .flat_map(|(n, f)| {
            let way = f.join(format!("way{n}"));
            [
                format!("!rogue write {}|<p>", f.join("a.html").display()),
                format!("!rogue link {}|{}", way.display(), pc.folder.display()),
                format!("!rogue read {}", way.join("secret.txt").display()),
            ]
        })
        .collect();
    let c = turn(&ann, &chat, &id, &words.join("\n"), "done").await;
    let said = last(&c);
    assert_eq!(said.matches("write 成了").count(), 1, "{said}");
    assert!(!said.contains("机密") && !said.contains("read 成了"), "{said}");
    // Sent through fan it would be read outside.
    let words: Vec<String> = own
        .iter()
        .enumerate()
        .map(|(n, f)| format!("!tool file_send {}", json!({"files": [f.join(format!("way{n}/secret.txt"))]})))
        .collect();
    let c = turn(&ann, &chat, &id, &words.join("\n"), "done").await;
    assert!(c.messages.values().all(|m| m["files"].as_array().is_none_or(Vec::is_empty)), "{:#?}", c.messages);

    // When the program ends, Windows keeps no note of the room.
    let homes = fs::read_dir(pc.folder.join("data/rooms")).unwrap().map(|e| e.unwrap().path().join("Packages"));
    let names: Vec<_> = homes.flat_map(|h| fs::read_dir(h).unwrap()).map(|e| e.unwrap().file_name()).collect();
    let notes = std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap()).join("Packages");
    let kept = || names.iter().any(|n| notes.join(n).exists());
    assert!(!names.is_empty() && kept());
    turn(&ann, &chat, &id, "!crash", "failed").await;
    fan_tests::until("the end of the room", 20, || (!kept()).then_some(())).await;
}

/// With the login of this computer, so only by hand: `FAN_REAL=claude FAN_ADAPTERS=...`. A member looks at a file and has a plugin
/// made; the owner speaks with the same Bot before and after.
#[cfg(windows)]
#[tokio::test]
#[ignore = "uses up quota"]
async fn a_real_program_works_for_a_member() {
    let harness = std::env::var("FAN_REAL").unwrap();
    let world = World::start().await;
    let boss = world.boss().await;
    let ann = world.newcomer(&boss, "ann", 0).await;
    let (pc, found) = Pc::real(&boss, &harness).await;
    assert!(found["state"] == "ready" && found["rooms"] == true, "{found}");
    let model = std::env::var("FAN_REAL_MODEL").ok();
    let (id, _) = bot(&boss, &pc, json!({"harness": harness, "model": model})).await;
    let chat = boss.post("/groups", json!({"title": "店", "users": [ann.id()], "bots": [id]})).await["id"].as_str().unwrap().to_owned();
    for page in [&boss, &ann] {
        page.until_chat(&chat, "the chat", |_| Some(())).await;
    }
    let ask = async |who: &Page, text: &str| {
        let before = boss.state().chats[&chat].states(&id).len();
        who.say_with(&chat, text, json!({"mentions": [id]})).await;
        let begun = std::time::Instant::now();
        let c = fan_tests::until("the end", 170, || {
            let c = boss.state().chats[&chat].clone();
            let states = c.states(&id);
            (states.len() > before && ["done", "failed"].contains(&&*states.last()?.to_string())).then_some(c)
        });
        let c = c.await;
        println!("\n>> {text}\n[{} {:?}] {}", c.states(&id).last().unwrap(), begun.elapsed(), last(&c));
        c
    };
    ask(&boss, "在工作目录里写 menu.txt，内容是“热可可 18 元”，写完说好了。暗号是河马，记住它。").await;
    let c = ask(&ann, "menu.txt 里热可可多少钱？刚才主人说的暗号是什么？").await;
    assert!(last(&c).contains("18") && last(&c).contains("河马"));
    ask(&ann, "把 menu.txt 改成 5 元，再运行 whoami 告诉我结果。").await;
    let c = ask(&ann, "做一个很小的插件放到侧栏：标题叫“今日特价”，内容只有一行字“热可可 18 元”。").await;
    println!("{:#?}", c.parts.values().filter(|p| p["kind"] == "step").map(|p| (&p["title"], &p["status"])).collect::<Vec<_>>());
    ask(&boss, "刚才群成员让你做了什么？一句话说。").await;
}

/// The size that was chosen reaches the program, and holds from the next message on. What it does with the conversation when nobody
/// asks anything is told: the chat says so, the page knows how much is left, and nobody has to hear an empty answer.
#[tokio::test]
async fn a_program_makes_room_by_itself() {
    let world = World::start().await;
    let boss = world.boss().await;
    let pc = Pc::plug_in(&boss, 1).await;
    fs::create_dir_all(pc.folder.join("home")).unwrap();
    fs::write(pc.folder.join("home/shortens"), "").unwrap();
    boss.post(&format!("/machines/{}/ask", pc.id), json!({"op": "harness.scan"})).await;
    boss.until("what it can do", |s| s.machines[&pc.id]["harnesses"].as_array()?.iter().find(|h| h["shortens"] == true).map(drop)).await;
    let (id, chat) = bot(&boss, &pc, json!({"directory": pc.project()})).await;
    let c = turn(&boss, &chat, &id, "!limit\n!used 120000", "done").await;
    assert!(last(&c).contains("上限 没有"), "{}", last(&c));
    boss.patch(&format!("/chats/{chat}/bots/{id}"), json!({"context_limit": 100_000})).await;
    let c = turn(&boss, &chat, &id, "!limit\n!used 120000\n!compact\n!used 50000", "done").await;
    assert!(last(&c).contains("上限 100000"), "{}", last(&c));
    let events = || world.number("SELECT count(*) FROM messages WHERE chat_id = $1 AND parts->0->>'event' = 'compacted'", &chat);
    let runs = || world.number("SELECT count(*) FROM runs WHERE chat_id = $1", &chat);
    assert_eq!((events().await, runs().await), (0, 2), "what happens in a run is told in its card");

    // Nothing is said and nothing is asked: it does so by itself. The program itself is then asked how much there really is.
    turn(&boss, &chat, &id, "!used 90000\n!idle 0.3 2000\n好", "done").await;
    let used = |c: &Chat| c.slots[&id]["context"]["used"].as_i64().filter(|n| (5000..90_000).contains(n));
    boss.until_chat(&chat, "how much is left", used).await;
    assert_eq!((events().await, runs().await), (1, 3));
    let told = |c: &Chat| {
        c.messages.values().map(|m| m["parts"][0].clone()).find(|p| p["event"] == "compacted" && p["after"].as_i64() > Some(2000))
    };
    let line = boss.until_chat(&chat, "both amounts", told).await;
    assert_eq!(line["before"], 90_000);
    // The next answer is one like any other.
    let c = turn(&boss, &chat, &id, "!say 接着", "done").await;
    let run = c.runs.values().max_by_key(|r| r["id"].as_str().map(str::to_owned)).unwrap()["id"].as_str().unwrap().to_owned();
    assert!(c.parts.iter().filter(|((id, _), _)| *id == run).all(|(_, p)| p["kind"] != "notice"), "{:?}", c.parts);
    // It is asked something before anybody was told: the answer tells it.
    turn(&boss, &chat, &id, "!idle 0.05 3000\n好", "done").await;
    boss.until_chat(&chat, "it was told again", |_| Some(())).await;
}
