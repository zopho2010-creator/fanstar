//! The folder of a topic and the branches around it, with the real program on a computer and real repositories.
use std::{fs, path::Path, process::Command};

use fan_tests::{Page, Pc, Value, World, json};

fn git(folder: &Path, args: &[&str]) {
    let me = ["-c", "user.name=x", "-c", "user.email=x@localhost"];
    assert!(Command::new("git").arg("-C").arg(folder).args(me).args(args).status().unwrap().success(), "{args:?}");
}
fn repository(folder: &Path) {
    fs::create_dir_all(folder).unwrap();
    fs::write(folder.join("a.txt"), "1\n").unwrap();
    for args in [&["init", "-q", "-b", "main"][..], &["add", "-A"], &["commit", "-q", "-m", "开始"]] {
        git(folder, args);
    }
}
async fn bot(owner: &Page, pc: &Pc, folder: &str) -> (String, String) {
    let body = json!({"name": "开发助手", "shape": 1, "color": 2, "machine_id": pc.id, "harness": "mock", "permission": "full", "directory": folder});
    let made = owner.post("/bots", body).await;
    let (id, chat) = (made["id"].as_str().unwrap().to_owned(), made["chat_id"].as_str().unwrap().to_owned());
    owner.until_chat(&chat, "the chat with the Bot", |_| Some(())).await;
    (id, chat)
}
async fn topic(page: &Page, chat: &str) -> String {
    let id = page.post(&format!("/chats/{chat}/topics"), json!({"message_id": null})).await["id"].as_str().unwrap().to_owned();
    page.until_chat(&id, "the topic", |c| (c.slots.len() == 1).then_some(())).await;
    id
}
fn named<'a>(seen: &'a Value, name: &str) -> Option<&'a Value> {
    seen["branches"].as_array()?.iter().find(|b| b["name"] == name)
}

#[tokio::test]
async fn a_branch_a_bot_makes_itself_belongs_to_its_chat() {
    let world = World::start().await;
    let boss = world.boss().await;
    let pc = Pc::plug_in(&boss, 0).await;
    let project = pc.folder.join("project");
    repository(&project);
    let (id, home) = bot(&boss, &pc, &pc.project()).await;
    let tree = async |chat: &str| boss.get(&format!("/chats/{chat}/bots/{id}/tree")).await;
    assert!(tree(&home).await["branches"] == json!([]));

    // In the first chat it works in the folder itself, and makes one when it is told to.
    boss.say(&home, "!run git worktree add -b feat/night ../night").await;
    boss.runs(&home, &id, &["done"]).await;
    git(&project, &["branch", "by-hand"]);
    fs::write(pc.folder.join("night/new.txt"), "1\n").unwrap();
    let seen = tree(&home).await;
    let night = named(&seen, "feat/night").expect("the branch");
    assert_eq!((&night["of"]["chat_id"], &night["of"]["made"], &night["files"]), (&json!(home), &json!(true), &json!(1)), "{seen}");
    assert_eq!(seen["merged"][0]["name"], "by-hand");

    // A topic has one of its own, and sees that the other is of another chat.
    let second = topic(&boss, &home).await;
    boss.say(&second, "!write b.txt 乙").await;
    boss.runs(&second, &id, &["done"]).await;
    let slot = boss.until_chat(&second, "its branch", |c| c.slots[&id]["branch"]["name"].as_str().map(str::to_owned)).await;
    let seen = tree(&second).await;
    assert_eq!(named(&seen, &slot).unwrap()["of"], json!({"chat_id": second, "bot_id": id, "title": "write b.txt 乙", "made": false}));
    assert_eq!(named(&seen, "feat/night").unwrap()["of"]["chat_id"], json!(home));

    // Looked at and finished from the first chat.
    let path = |what: &str| format!("/chats/{home}/bots/{id}/{what}");
    let changes = async |branch: &str| boss.get(&path(&format!("changes?branch={branch}"))).await;
    let night = changes("feat/night").await;
    assert!(night["files"][0]["path"] == "new.txt" && night["branch"]["unsaved"] == true, "{night}");
    let end = |seen: &Value, name: &str| json!({"head": seen["branch"]["head"], "branch": name});
    assert_eq!(boss.refused("POST", &path("merge"), end(&night, "feat/night"), 409).await, "branch_unsaved");
    git(&pc.folder.join("night"), &["add", "-A"]);
    git(&pc.folder.join("night"), &["commit", "-q", "-m", "夜间"]);
    let night = changes("feat/night").await;
    boss.post(&path("merge"), end(&night, "feat/night")).await;
    assert!(project.join("new.txt").exists());
    let done = tree(&home).await;
    let night = named(&done, "feat/night").unwrap();
    assert!(night["merged"] == true && night["into"].is_string() && night["from"].is_string(), "{night}");

    // Thrown away only when a Bot made it; that of a topic is known there at once.
    let by_hand = changes("by-hand").await;
    assert_eq!(boss.refused("POST", &path("discard"), end(&by_hand, "by-hand"), 409).await, "not_made_here");
    let theirs = changes(&slot).await;
    boss.post(&path("discard"), end(&theirs, &slot)).await;
    boss.until_chat(&second, "nothing left", |c| (c.slots[&id]["branch"]["files"] == 0).then_some(())).await;

    // The same name in another repository is not the one the Bot made.
    let other = pc.folder.join("other");
    repository(&other);
    git(&other, &["checkout", "-q", "-b", "feat/night"]);
    git(&other, &["commit", "-q", "--allow-empty", "-m", "手工"]);
    git(&other, &["checkout", "-q", "main"]);
    let third = topic(&boss, &home).await;
    boss.patch(&format!("/chats/{third}/bots/{id}"), json!({"directory": other.to_string_lossy()})).await;
    let path = |what: &str| format!("/chats/{third}/bots/{id}/{what}");
    let night = boss.get(&path("changes?branch=feat/night")).await;
    assert!(night["branch"]["ahead"] == 1 && night["branch"]["of"].is_null(), "{night}");
    assert_eq!(boss.refused("POST", &path("discard"), end(&night, "feat/night"), 409).await, "not_made_here");
}

#[tokio::test]
async fn a_topic_has_a_folder_of_its_own() {
    let world = World::start().await;
    let boss = world.boss().await;
    let pc = Pc::plug_in(&boss, 0).await;
    let (plain, repo) = (pc.folder.join("project"), pc.folder.join("other"));
    fs::write(plain.join("笔记.md"), "1").unwrap();
    repository(&plain.join("inside"));
    repository(&repo);
    let (id, home) = bot(&boss, &pc, &pc.project()).await;
    let first = topic(&boss, &home).await;
    boss.say(&first, "!write c.txt 丙").await;
    boss.runs(&first, &id, &["done"]).await;
    // Without Git it works in the folder, and nothing is said about it.
    assert!(plain.join("c.txt").exists());
    assert!(boss.state().chats[&first].parts.values().all(|p| p["body"]["kind"] != "notice"));
    let seen = boss.get(&format!("/chats/{first}/bots/{id}/tree")).await;
    let entries: Vec<_> = seen["entries"].as_array().unwrap().iter().map(|e| (e["name"].as_str().unwrap(), e["git"] == true)).collect();
    assert_eq!(entries, [("inside", true), ("c.txt", false), ("笔记.md", false)]);

    // What lies in there is opened from here: a folder is listed, a repository shows its branches. Nothing leads out.
    let (notes, inner) = (plain.join("notes/2026"), plain.join("inside"));
    fs::create_dir_all(&notes).unwrap();
    fs::write(notes.join("会议.md"), "记录").unwrap();
    git(&inner, &["checkout", "-q", "-b", "feat/x"]);
    fs::write(inner.join("x.txt"), "1\n").unwrap();
    git(&inner, &["add", "-A"]);
    git(&inner, &["commit", "-q", "-m", "新的"]);
    git(&inner, &["checkout", "-q", "main"]);
    let at = |what: &str| format!("/chats/{first}/bots/{id}/{what}");
    let seen = boss.get(&at("tree?inside=notes/2026")).await;
    assert!(seen["git"] == false && seen["entries"][0]["name"] == "会议.md", "{seen}");
    let seen = boss.get(&at("tree?inside=inside")).await;
    assert!(seen["own"].is_null() && named(&seen, "feat/x").unwrap()["files"] == 1, "{seen}");
    let changes = boss.get(&at("changes?inside=inside&branch=feat/x")).await;
    assert!(changes["files"][0]["path"] == "x.txt" && changes["total"] == 1, "{changes}");
    assert_eq!(boss.get(&at("diff?inside=inside&branch=feat/x&path=x.txt")).await["new"], "1\n");
    for out in ["..", "../other", "notes/../..", "nothing"] {
        assert_eq!(boss.refused("GET", &at(&format!("tree?inside={out}")), Value::Null, 409).await, "not_found", "{out}");
    }
    assert!(boss.state().chats[&first].slots[&id]["branch"].is_null(), "that is not the branch of this topic");

    // Only this topic goes to the other one.
    boss.patch(&format!("/chats/{first}/bots/{id}"), json!({"directory": repo.to_string_lossy()})).await;
    boss.until_chat(&first, "the folder", |c| c.slots[&id]["directory"].is_string().then_some(())).await;
    boss.say(&first, "!write a.txt 甲").await;
    boss.runs(&first, &id, &["done", "done"]).await;
    assert_eq!(fs::read_to_string(repo.join("a.txt")).unwrap(), "1\n", "in a branch");
    assert!(boss.state().chats[&home].slots.get(&id).is_none_or(|s| s["directory"].is_null()));
    let seen = boss.get(&format!("/chats/{first}/bots/{id}/tree")).await;
    assert_eq!(seen["branches"][0]["of"]["chat_id"], json!(first), "{seen}");
    // What was said before comes along, and the scripted program does that again too.
    let changes = boss.get(&format!("/chats/{first}/bots/{id}/changes")).await;
    let paths: Vec<_> = changes["files"].as_array().unwrap().iter().map(|f| f["path"].as_str().unwrap()).collect();
    assert_eq!(paths, ["a.txt", "c.txt"], "{changes}");
    boss.patch(&format!("/chats/{first}/bots/{id}"), json!({"directory": null})).await;
    boss.until_chat(&first, "the first folder", |c| {
        (c.slots[&id]["directory"].is_null() && c.slots[&id]["branch"].is_null()).then_some(())
    })
    .await;
}

/// The branches tell what the owner does in other topics.
#[tokio::test]
async fn only_the_owner_sees_the_branches() {
    let world = World::start().await;
    let boss = world.boss().await;
    let ann = world.newcomer(&boss, "ann", 0).await;
    let pc = Pc::plug_in(&boss, 0).await;
    repository(&pc.folder.join("project"));
    let (id, _) = bot(&boss, &pc, &pc.project()).await;
    let made = boss.post("/groups", json!({"title": "项目", "users": [ann.id()], "bots": [id]})).await;
    let chat = made["id"].as_str().unwrap();
    fs::create_dir_all(pc.folder.join("project/sub")).unwrap();
    ann.until_chat(chat, "the group", |_| Some(())).await;
    ann.refused("GET", &format!("/chats/{chat}/bots/{id}/tree"), Value::Null, 403).await;
    ann.refused("GET", &format!("/chats/{chat}/bots/{id}/changes?branch=main"), Value::Null, 403).await;
    ann.refused("GET", &format!("/chats/{chat}/bots/{id}/tree?inside=sub"), Value::Null, 403).await;
    ann.refused("GET", &format!("/chats/{chat}/bots/{id}/changes?inside=sub"), Value::Null, 403).await;
    ann.get(&format!("/chats/{chat}/bots/{id}/changes")).await;
}
