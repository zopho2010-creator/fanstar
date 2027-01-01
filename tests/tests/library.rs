//! The library: one skill and one MCP server for several Bots, what each may do with them, and who gets to see what.
use std::{collections::BTreeSet, fs};

use fan_tests::{Chat, Computer, Page, Pc, Value, World, json, program, random, sqlx};

const GREET: &str = "---\nname: greet\ndescription: 怎么打招呼\nlicense: MIT\n---\n\n先说你好";

async fn bot(owner: &Page, pc: &str, more: Value) -> (String, String) {
    let mut body = json!({"name": format!("助手{:x}", random() as u16), "shape": 1, "color": 2, "machine_id": pc, "harness": "mock", "permission": "full"});
    body.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    let made = owner.post("/bots", body).await;
    let chat = made["chat_id"].as_str().unwrap().to_owned();
    owner.until_chat(&chat, "the chat", |_| Some(())).await;
    (made["id"].as_str().unwrap().to_owned(), chat)
}
/// Say something and wait for the end of the run.
async fn turn(page: &Page, chat: &str, bot: &str, text: &str) -> Chat {
    let before = page.state().chats[chat].states(bot).len();
    page.say(chat, text).await;
    page.until_chat(chat, &format!("an answer to {text}"), |c| {
        (c.states(bot).len() > before && c.states(bot).last()? == "done").then(|| c.clone())
    })
    .await
}
fn last(chat: &Chat) -> String {
    chat.texts().pop().unwrap_or_default()
}
fn step(chat: &Chat) -> &Value {
    chat.parts.values().rfind(|p| p["kind"] == "step").unwrap()
}
/// `kind name source state` of everything in it.
fn lines(inventory: &Value) -> BTreeSet<String> {
    let word = |i: &Value, name: &str| i[name].as_str().unwrap().to_owned();
    let line = |i: &Value| ["kind", "name", "source", "state"].map(|n| word(i, n)).join(" ");
    inventory["inventory"]["items"].as_array().unwrap_or_else(|| panic!("{inventory}")).iter().map(line).collect()
}
fn id(answer: &Value) -> String {
    answer["id"].as_str().unwrap().to_owned()
}

#[tokio::test]
async fn two_bots_share_a_skill_and_a_server() {
    let world = World::start().await;
    let boss = world.boss().await;
    let ann = world.newcomer(&boss, "ann", 0).await;
    let pc = Pc::plug_in(&boss, 1).await;
    let secret = format!("hush-{:x}", random());
    let mock = program("fan-mock").to_string_lossy().into_owned();
    let settings = json!({"mcpServers": {"notes": {"command": mock, "args": ["mcp"], "env": {"NOTES_TOKEN": secret}}}}).to_string();
    pc.home("skills/greet/SKILL.md", GREET);
    pc.home("mcp.json", &settings);
    pc.home("apps.json", r#"["邮件"]"#);

    // Found and taken in. The value of the secret stays on the computer, and the originals stay as they are.
    let ask = format!("/machines/{}/ask", pc.id);
    let found = boss.post(&ask, json!({"op": "library.scan"})).await;
    let items = found["items"].as_array().unwrap();
    assert!(items.len() == 2 && !found.to_string().contains(&secret), "{found}");
    let skill = items.iter().find(|i| i["kind"] == "skill").unwrap();
    assert_eq!((&skill["name"], &skill["license"], &skill["wrong"]), (&json!("greet"), &json!("MIT"), &Value::Null));
    assert_eq!(items.iter().find(|i| i["kind"] == "mcp").unwrap()["needs"], json!(["NOTES_TOKEN"]));
    let ids: Vec<&Value> = items.iter().map(|i| &i["id"]).collect();
    // In one step into the pack of a Bot that has none yet: it gets one with its name.
    let folder = pc.project();
    let (worker, first) = bot(&boss, &pc.id, json!({"directory": folder, "persona": "写"})).await;
    let taken = boss.post(&format!("/machines/{}/abilities", pc.id), json!({"ids": ids, "bot_id": worker})).await;
    let work = taken["pack_id"].as_str().unwrap().to_owned();
    let name = boss
        .until("the pack", |s| (s.bots[&worker]["pack_id"] == work).then(|| s.packs.get(&work)?["name"].as_str().map(str::to_owned))?)
        .await;
    assert_eq!(boss.state().bots[&worker]["name"], name);
    assert_eq!(fs::read_to_string(pc.folder.join("home/mcp.json")).unwrap(), settings);
    let notes = boss
        .until("both", |s| {
            s.abilities.values().find(|a| a["name"] == "notes" && s.abilities.values().any(|a| a["name"] == "greet")).cloned()
        })
        .await;
    assert_eq!((&notes["secrets"], &notes["version"]), (&json!([{"name": "NOTES_TOKEN", "set": false}]), &json!(1)));
    let notes = id(&notes);
    boss.call("PUT", &format!("/abilities/{notes}/secrets/NOTES_TOKEN"), json!({"value": secret})).await;

    let (viewer, second) = bot(&boss, &pc.id, json!({"directory": folder, "persona": "审查", "pack_id": work, "permission": "read"})).await;
    assert!(boss.post(&format!("/bots/{viewer}/abilities"), json!({"ids": ["ab_testing"]})).await["pack_id"] == work);
    boss.until("one more", |s| (s.packs[&work]["items"].as_array()?.len() == 3).then_some(())).await;
    boss.patch(&format!("/packs/{work}"), json!({"name": name, "items": taken["ids"]})).await;

    // The writable Bot gets all servers; the read-only one does not launch write-capable pack MCP servers (nor receive their secrets).
    let mut both = Vec::new();
    for (bot, chat, given) in
        [(&worker, &first, "skill：greet、greet；MCP：fan、fan-notes、notes"), (&viewer, &second, "skill：greet、greet；MCP：fan、notes")]
    {
        assert_eq!(last(&turn(&boss, chat, bot, "!got").await), given);
        assert!(last(&turn(&boss, chat, bot, "!skill greet").await).ends_with("先说你好"));
        assert_eq!(step(&boss.state().chats[chat.as_str()])["source"], json!({"kind": "skill", "name": "greet", "source": "pack"}));
        both.push(boss.get(&format!("/bots/{bot}/inventory")).await);
    }
    let mut expected = BTreeSet::from(
        [
            "skill greet pack ready",
            "skill greet machine ready",
            "mcp fan fan ready",
            "mcp notes pack ready",
            "mcp notes machine ready",
            "app 邮件 account ready",
            "tool read builtin ready",
            "tool write builtin ready",
            "tool run builtin ready",
        ]
        .map(str::to_owned),
    );
    assert_eq!(lines(&both[0]), expected);
    expected.remove("mcp notes pack ready");
    expected.insert("mcp notes pack refused".into());
    assert_eq!(lines(&both[1]), expected);
    let tools = both[0]["inventory"]["items"].as_array().unwrap().iter().find(|i| i["name"] == "notes").unwrap()["tools"].clone();
    assert_eq!((tools, &both[0]["inventory"]["unread"]), (json!(["echo", "knows", "write"]), &json!([])));

    // One may do everything, also with the secret; the other changes nothing, whatever its own setting says.
    let knows = format!(r#"!mcp fan-notes knows {{"name":"NOTES_TOKEN","value":"{secret}"}}"#);
    let c = turn(&boss, &first, &worker, &knows).await;
    assert_eq!((last(&c), &step(&c)["source"]["source"]), ("knows：对".into(), &json!("pack")));
    let write = |name: &str| format!("!mcp fan-notes write {}", json!({"path": pc.folder.join("project").join(name), "text": "x"}));
    turn(&boss, &first, &worker, &format!("!write a.txt 1\n{}", write("b.txt"))).await;
    assert!(pc.folder.join("project/a.txt").exists() && pc.folder.join("project/b.txt").exists());
    let c = turn(
        &boss,
        &second,
        &viewer,
        &format!("!write c.txt 1\n!run echo x > d.txt\n{}\n!mcp notes write {{}}\n!read a.txt", write("e.txt")),
    )
    .await;
    let states: Vec<&Value> = c.parts.values().filter(|p| p["kind"] == "step").rev().take(5).map(|p| &p["status"]).collect();
    assert_eq!(states, ["done", "failed", "failed", "failed", "failed"]);
    assert!(!["c.txt", "d.txt", "e.txt"].iter().any(|f| pc.folder.join("project").join(f).exists()));
    assert!(!c.parts.values().any(|p| p["kind"] == "ask"));

    // The owner says that the server only looks things up: now the viewer can use it as well.
    boss.patch(&format!("/abilities/{notes}"), json!({"looks": true})).await;
    assert_eq!(last(&turn(&boss, &second, &viewer, &knows).await), "knows：对");
    assert!(lines(&boss.get(&format!("/bots/{viewer}/inventory")).await).contains("mcp notes pack ready"));

    // A skill that was only on the computer, and used in a run: looked at, and then taken in as it was seen.
    pc.home("skills/wave/SKILL.md", "---\nname: wave\ndescription: 挥手\n---\n\n挥一挥");
    pc.home("skills/wave/scripts/go.py", "1");
    boss.post(&format!("/chats/{first}/bots/{worker}/sessions"), json!({})).await;
    let c = turn(&boss, &first, &worker, "!skill wave").await;
    assert_eq!(step(&c)["source"], json!({"kind": "skill", "name": "wave", "source": "machine"}));
    let run = c.parts.iter().rfind(|(_, p)| p["kind"] == "step").unwrap().0.0.clone();
    let path = format!("/runs/{run}/skills/wave");
    let seen = boss.get(&path).await;
    assert_eq!((&seen["scripts"], seen["names"].as_array().unwrap().len(), &seen["wrong"]), (&json!(1), 2, &Value::Null));
    assert!(seen["text"].as_str().unwrap().contains("挥一挥") && seen["body"].is_null() && seen["source"].as_str().unwrap().len() > 1);
    boss.refused("GET", &format!("/runs/{run}/skills/greet"), Value::Null, 404).await;
    let keep = |id: &Value| json!({"id": id, "unlicensed": true, "pack_id": work});
    boss.refused("POST", &path, json!({"id": seen["id"], "pack_id": work}), 409).await;
    boss.refused("POST", &path, keep(&json!("别的")), 409).await;
    assert_eq!(boss.post(&path, keep(&seen["id"])).await["pack_id"], work);
    turn(&boss, &first, &worker, "!skill wave").await;
    assert!(lines(&boss.get(&format!("/bots/{worker}/inventory")).await).contains("skill wave pack ready"));

    // Nobody else sees any of it, uses it, or learns more about the Bots than the name of the pack.
    boss.has_assistant(&worker).await;
    let shared = ann.post(&format!("/bots/{worker}/visit"), json!({})).await["chat_id"].as_str().unwrap().to_owned();
    let c = ann.until_chat(&shared, "the Bot", |c| c.bots.contains_key(&worker).then(|| c.clone())).await;
    assert_eq!(c.bots[&worker]["pack"], json!({"id": work, "name": name}));
    assert!(!ann.state().abilities.values().any(|a| a["builtin"] != true) && ann.state().packs.is_empty());
    for (method, path, body) in [
        ("GET", format!("/abilities/{notes}"), Value::Null),
        ("PATCH", format!("/abilities/{notes}"), json!({"about": "x"})),
        ("DELETE", format!("/abilities/{notes}"), Value::Null),
        ("PUT", format!("/abilities/{notes}/secrets/NOTES_TOKEN"), json!({"value": "x"})),
        ("POST", "/packs".into(), json!({"name": "偷", "items": [notes]})),
        ("PATCH", format!("/packs/{work}"), json!({"name": "x"})),
        ("DELETE", format!("/packs/{work}"), Value::Null),
        ("GET", format!("/bots/{worker}/inventory"), Value::Null),
        ("GET", format!("/machines/{}/abilities", pc.id), Value::Null),
        ("POST", format!("/machines/{}/abilities", pc.id), json!({"ids": ids})),
        ("POST", format!("/bots/{worker}/abilities"), json!({"ids": ["ab_testing"]})),
        ("GET", format!("/runs/{run}/skills/greet"), Value::Null),
    ] {
        ann.refused(method, &path, body, 404).await;
    }
    let hers = Computer::plug_in(&ann, 0).await;
    let greet = boss.state().abilities.values().find(|a| a["name"] == "greet").map(id).unwrap();
    let hash: String =
        sqlx::query_scalar("SELECT hash FROM ability_versions WHERE ability_id = $1").bind(&greet).fetch_one(&world.db).await.unwrap();
    assert_eq!(hers.fetch(&format!("skills/{hash}")).await, 404);

    // The secret itself is in no answer, not readable in the database, and in no log or journal.
    let detail = boss.get(&format!("/abilities/{notes}")).await;
    assert!(detail["body"]["env"]["NOTES_TOKEN"] == "${NOTES_TOKEN}" && !format!("{detail}{:?}", boss.state().abilities).contains(&secret));
    for table in ["runs", "run_parts", "abilities", "ability_versions", "ability_secrets", "machine_asks", "messages"] {
        // The messages above name it on purpose.
        let sql =
            format!("SELECT count(*) FROM {table} t WHERE to_jsonb(t)::text LIKE '%' || $1 || '%' AND to_jsonb(t)::text NOT LIKE '%!mcp%'");
        let there: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(sql)).bind(&secret).fetch_one(&world.db).await.unwrap();
        assert_eq!(there, 0, "{table}");
    }
    let log = fs::read_to_string(pc.folder.join("data/host.log")).unwrap();
    assert!(!log.contains(&secret));
}

#[tokio::test]
async fn versions_gaps_and_proposals() {
    let world = World::start().await;
    let boss = world.boss().await;
    let pc = Pc::plug_in(&boss, 0).await;

    // Three skills come with fan, and no pack.
    let there = boss.until("the skills", |s| (s.abilities.len() == 3).then(|| s.abilities.clone())).await;
    assert!(there.values().all(|a| a["builtin"] == true) && boss.state().packs.is_empty());

    // Versions: the same content is none, and an old one can be used again.
    let text = |end: &str| json!({"body": {"text": format!("---\nname: tone\ndescription: 语气\n---\n{end}")}});
    let tone = id(&boss.post("/abilities", text("一")).await);
    let version = async |wanted: i64| boss.until("the version", |s| (s.abilities.get(&tone)?["version"] == wanted).then_some(())).await;
    boss.patch(&format!("/abilities/{tone}"), text("二")).await;
    version(2).await;
    assert_eq!(id(&boss.post("/abilities", text("二")).await), tone);
    assert_eq!(boss.get(&format!("/abilities/{tone}")).await["versions"].as_array().unwrap().len(), 2);
    let pack = id(&boss.post("/packs", json!({"name": "语气", "items": [tone]})).await);
    let (bot, chat) = bot(&boss, &pc.id, json!({"pack_id": pack})).await;
    assert_eq!(last(&turn(&boss, &chat, &bot, "!skill tone").await), "tone：二");
    boss.patch(&format!("/abilities/{tone}"), json!({"version": 1})).await;
    version(1).await;
    assert_eq!(last(&turn(&boss, &chat, &bot, "!skill tone").await), "tone：一");
    boss.refused("PATCH", &format!("/abilities/{tone}"), json!({"version": 9}), 404).await;

    // Somebody changed the files of a skill on the computer: they are fetched again.
    let kits = fs::read_dir(pc.folder.join("data/kits")).unwrap().flatten().map(|f| f.path().join("skills/tone/SKILL.md"));
    kits.filter(|f| f.exists()).for_each(|f| fs::write(f, "别的").unwrap());
    assert_eq!(last(&turn(&boss, &chat, &bot, "!skill tone").await), "tone：一");

    // A secret in the open is not accepted. What misses one, or its program, says so, and the work goes on.
    let mock = program("fan-mock").to_string_lossy().into_owned();
    let server = |env: &str| json!({"name": "notes", "body": {"launch": {"command": mock, "args": ["mcp"], "env": {"API_TOKEN": env}}}});
    let (status, answer) = boss.send("POST", "/abilities", server("abc")).await.unwrap();
    assert!(status == 422 && answer["message"].as_str().unwrap().contains("API_TOKEN"), "{answer}");
    let notes = id(&boss.post("/abilities", server("${API_TOKEN}")).await);
    let gone = id(&boss.post("/abilities", json!({"name": "gone", "body": {"launch": {"command": "no-such-program-here"}}})).await);
    boss.patch(&format!("/packs/{pack}"), json!({"name": "语气", "items": [tone, notes, gone]})).await;
    let c = turn(&boss, &chat, &bot, "你好").await;
    assert_eq!(last(&c), "收到：你好");
    let notices: Vec<&str> = c.parts.values().filter(|p| p["code"] == "ability").map(|p| p["text"].as_str().unwrap()).collect();
    assert!(notices.len() == 2 && notices.iter().any(|n| n.contains("notes") && n.contains("API_TOKEN")), "{notices:?}");
    let have = lines(&boss.get(&format!("/bots/{bot}/inventory")).await);
    assert!(["skill tone pack ready", "mcp notes pack missing", "mcp gone pack missing"].iter().all(|l| have.contains(*l)), "{have:?}");
    let missing = boss.get(&format!("/machines/{}/abilities", pc.id)).await["missing"].clone();
    let why = |id: &str| missing.as_array().unwrap().iter().find(|m| m["id"] == *id).map(|m| m["reason"].clone());
    assert_eq!((why(&notes), why(&gone), why(&tone)), (Some(json!("secret")), Some(json!("program")), None));
    let card = boss.get(&format!("/bots/{bot}/inventory")).await;
    assert!(card["problems"].as_array().unwrap().iter().filter(|p| p["code"] == "missing").count() == 2, "{card}");

    // A Harness that tells nothing: not the same as having nothing.
    pc.home("silent.json", "true");
    boss.patch(&format!("/packs/{pack}"), json!({"name": "语气", "items": [tone]})).await;
    turn(&boss, &chat, &bot, "你好").await;
    let silent = boss.get(&format!("/bots/{bot}/inventory")).await;
    assert_eq!(
        (lines(&silent), silent["inventory"]["unread"].as_array().unwrap().len()),
        (BTreeSet::from(["skill tone pack unknown".into()]), 5)
    );

    // A Bot can only propose. The owner takes it in, here as a new version of what there is.
    let propose = |end: &str| {
        format!("!tool ability_propose {}", json!({"why": "更好", "skill": format!("---\nname: tone\ndescription: 语气\n---\n{end}")}))
    };
    let c = turn(&boss, &chat, &bot, &propose("三")).await;
    assert!(last(&c).contains("已经提议"), "{}", last(&c));
    let offered = boss.until("the proposal", |s| s.abilities.values().find(|a| a["proposed_by"] == bot).cloned()).await;
    assert_eq!((&offered["why"], boss.state().abilities[&tone]["version"].as_i64()), (&json!("更好"), Some(1)));
    boss.refused("POST", "/packs", json!({"name": "急", "items": [offered["id"]]}), 404).await;
    // The same words once more are the same proposal.
    turn(&boss, &chat, &bot, &propose("三")).await;
    assert_eq!(world.number("SELECT count(*) FROM abilities WHERE proposed_by = $1", &bot).await, 1);
    assert_eq!(id(&boss.post(&format!("/abilities/{}/accept", id(&offered)), json!({})).await), tone);
    assert_eq!(id(&boss.post(&format!("/abilities/{}/accept", id(&offered)), json!({})).await), tone);
    version(3).await;
    // A server that a Bot rewrote does not get the secret the owner gave to the old one.
    boss.refused("PUT", &format!("/abilities/{notes}/secrets/OTHER"), json!({"value": "x"}), 404).await;
    boss.call("PUT", &format!("/abilities/{notes}/secrets/API_TOKEN"), json!({"value": "x"})).await;
    let elsewhere = json!({"name": "notes", "why": "换地址", "launch": {"url": "https://example.com/mcp", "headers": {"Authorization": "Bearer ${API_TOKEN}"}}});
    turn(&boss, &chat, &bot, &format!("!tool ability_propose {elsewhere}")).await;
    let offered =
        boss.until("the proposal", |s| s.abilities.values().find(|a| a["proposed_by"] == bot && a["name"] == "notes").cloned()).await;
    assert_eq!(id(&boss.post(&format!("/abilities/{}/accept", id(&offered)), json!({})).await), notes);
    boss.until("no secret", |s| {
        (s.abilities[&notes]["secrets"] == json!([{"name": "API_TOKEN", "set": false}]) && s.abilities[&notes]["version"] == 2)
            .then_some(())
    })
    .await;
    assert_eq!(last(&turn(&boss, &chat, &bot, "!skill tone").await), "tone：三");

    // A pack somebody uses stays.
    boss.refused("DELETE", &format!("/packs/{pack}"), Value::Null, 409).await;
    boss.patch(&format!("/bots/{bot}"), json!({"pack_id": null, "permission": "read"})).await;
    assert!(last(&turn(&boss, &chat, &bot, "!about").await).contains("权限 read"));
    let card = boss.get(&format!("/bots/{bot}/inventory")).await;
    assert_eq!((&card["pack"], &card["permission"], &card["problems"]), (&Value::Null, &json!("read"), &json!([])));
    boss.delete(&format!("/packs/{pack}")).await;
    boss.delete(&format!("/abilities/{notes}")).await;
    boss.until("the end of it", |s| (s.packs[&pack]["removed"] == true && s.abilities[&notes]["removed"] == true).then_some(())).await;
    boss.refused("PATCH", &format!("/bots/{bot}"), json!({"pack_id": pack}), 404).await;
}

/// Two gateways, requests that arrive twice or at once, and a connection that breaks in the middle.
#[tokio::test]
async fn nothing_is_made_twice_or_lost() {
    let world = World::start().await;
    world.noisy.store(true, std::sync::atomic::Ordering::SeqCst);
    let boss = world.boss().await;
    let other = Page::open(world.clone(), 1, boss.secret.clone()).await;
    let pc = Pc::plug_in(&boss, 1).await;

    // At once on both gateways: one ability, one pack, and each version once.
    let text = |end: &str| json!({"body": {"text": format!("---\nname: tone\ndescription: 语气\n---\n{end}")}});
    let (a, b) = tokio::join!(boss.post("/abilities", text("一")), other.post("/abilities", text("一")));
    assert_eq!(a, b);
    let tone = id(&a);
    tokio::join!(boss.post("/abilities", text("二")), other.post("/abilities", text("三")), boss.post("/abilities", text("二")));
    assert_eq!(world.number("SELECT count(*) FROM ability_versions WHERE ability_id = $1", &tone).await, 3);
    let plan = json!({"name": "语气", "items": [tone]});
    let (a, b) = tokio::join!(boss.post("/packs", plan.clone()), other.post("/packs", plan.clone()));
    assert_eq!(a, b);
    let pack = id(&a);
    assert_eq!(boss.refused("POST", "/packs", json!({"name": "语气"}), 409).await, "name_taken");
    let (one, two) =
        (boss.until("the pack", |s| s.packs.get(&pack).cloned()).await, other.until("the pack", |s| s.packs.get(&pack).cloned()).await);
    assert_eq!(one, two);

    // Removing it while a Bot is made with it: either it stays, or there is no such Bot.
    let body = json!({"name": "甲", "shape": 1, "color": 2, "machine_id": pc.id, "harness": "mock", "permission": "ask", "pack_id": pack});
    let gone = format!("/packs/{pack}");
    let (removed, made) = tokio::join!(boss.send("DELETE", &gone, Value::Null), other.send("POST", "/bots", body));
    let (removed, made) = (removed.unwrap().0, made.unwrap().0);
    assert!((removed, made) == (200, 404) || (removed, made) == (409, 200), "{removed} {made}");

    // A skill that does not say who may copy it is only taken in when the owner says so.
    pc.home("skills/bare/SKILL.md", "---\nname: bare\ndescription: 没有许可证\n---\n");
    let found = boss.post(&format!("/machines/{}/ask", pc.id), json!({"op": "library.scan"})).await;
    let ids = json!([found["items"][0]["id"]]);
    let path = format!("/machines/{}/abilities", pc.id);
    assert_eq!(boss.refused("POST", &path, json!({"ids": ids}), 409).await, "no_license");
    let taken = boss.post(&path, json!({"ids": ids, "unlicensed": true})).await;
    assert_eq!(boss.post(&path, json!({"ids": ids, "unlicensed": true})).await, taken);
    boss.refused("POST", &path, json!({"ids": ["no-such-thing"]}), 409).await;

    // The gateway of the computer dies in the middle of a run: what the Harness had is told all the same.
    let bare = taken["ids"][0].as_str().unwrap().to_owned();
    let pack = id(&boss.post("/packs", json!({"name": "断线", "items": [bare]})).await);
    let (bot, chat) = bot(&boss, &pc.id, json!({"pack_id": pack})).await;
    boss.say(&chat, "!say 一\n!wait 2\n!say 二").await;
    boss.until_chat(&chat, "the first word", |c| c.parts.values().any(|p| p["text"] == "一").then_some(())).await;
    world.kill(1);
    tokio::time::sleep(std::time::Duration::from_millis(800)).await;
    world.run(1).await;
    boss.sees(&chat, "一二").await;
    boss.runs(&chat, &bot, &["done"]).await;
    assert!(lines(&boss.get(&format!("/bots/{bot}/inventory")).await).contains("skill bare pack ready"));
    let run = boss.state().chats[&chat].runs.keys().next().unwrap().clone();
    assert!(lines(&boss.get(&format!("/runs/{run}/inventory")).await).contains("skill bare pack ready"));
}

/// What a Bot knows and what it can do belong to the Bot: given another Harness, and another computer, it still has both.
#[tokio::test]
async fn another_harness_keeps_the_memory_and_the_pack() {
    let world = World::start().await;
    let boss = world.boss().await;
    let (pc, laptop) = (Computer::plug_in(&boss, 0).await, Computer::plug_in(&boss, 1).await);
    let skill = id(&boss.post("/abilities", json!({"body": {"text": "---\nname: tone\ndescription: 语气\n---\n一"}})).await);
    let server = id(&boss.post("/abilities", json!({"name": "notes", "body": {"launch": {"command": "notes"}}})).await);
    let pack = id(&boss.post("/packs", json!({"name": "日常", "items": [skill, server]})).await);
    let (bot, chat) = bot(&boss, &pc.id, json!({"pack_id": pack})).await;
    boss.post("/memories", json!({"scope": "bot", "place": bot, "text": "部署在周五", "always": true})).await;

    let mut seen = Vec::new();
    for (on, harness) in [(&pc, "mock"), (&pc, "steers"), (&laptop, "mock")] {
        boss.patch(&format!("/bots/{bot}"), json!({"machine_id": on.id, "harness": harness})).await;
        boss.say(&chat, &format!("用 {harness} 继续")).await;
        let order = on.answer(&bot, "好").await;
        let kit = &order.spec.kit;
        let names = [kit.skills.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), kit.servers.iter().map(|s| s.name.as_str()).collect()];
        assert_eq!((order.spec.harness.as_str(), names), (harness, [vec!["tone"], vec!["notes"]]));
        assert!(order.text().contains("部署在周五"), "{}", order.text());
        seen.push(order.spec.session_id.clone());
    }
    assert_eq!(seen.iter().collect::<BTreeSet<_>>().len(), 3, "each of them starts anew: {seen:?}");
}
