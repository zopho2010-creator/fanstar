//! Computers, Harnesses, multiple accounts, quotas, conversation import, and updates (requirements H3, H7–H9, H12–H14, H17).
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::Mutex,
};

use fan_protocol::Awake;
use fan_tests::{Chat, Computer, Page, Value, World, json, program, random};
use sha2::{Digest, Sha256};

struct Pc {
    id: String,
    folder: PathBuf,
    child: Mutex<Option<Child>>,
}

impl Drop for Pc {
    fn drop(&mut self) {
        self.kill();
        if std::thread::panicking() {
            eprintln!("---- the computer said\n{}", fs::read_to_string(self.folder.join("data/host.log")).unwrap_or_default());
        }
    }
}

impl Pc {
    async fn plug_in(owner: &Page, i: usize, mocks: Vec<PathBuf>) -> Self {
        let folder = owner.world.folder.join(format!("pc-{:x}", random() as u32));
        fs::create_dir_all(folder.join("project")).unwrap();
        let mock = mocks.first().cloned().unwrap_or_else(|| program("fan-mock"));
        let mocks = if mocks.is_empty() { vec![mock] } else { mocks };
        let pc = Self { id: String::new(), folder, child: Mutex::default() };
        pc.run(&owner.world.url(i), &mocks);
        let said = pc.folder.join("out.txt");
        let code = fan_tests::until("a code", 20, || {
            let text = fs::read_to_string(&said).ok()?;
            text.lines()
                .map(|l| l.replace(' ', ""))
                .find(|l| l.len() == 8 && l.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit()))
        });
        let code = code.await;
        let id = owner.post(&format!("/pairings/{code}"), json!({})).await["id"].as_str().unwrap().to_owned();
        owner
            .until("its Harness", |s| {
                s.machines.get(&id)?["harnesses"].as_array()?.iter().find(|h| h["id"] == "mock" && h["state"] == "ready").map(drop)
            })
            .await;
        let only_mock = owner.state().machines[&id]["harnesses"].as_array().unwrap().len() == 1;
        assert!(only_mock, "a test must not start a real Harness");
        let (folder, child) = (pc.folder.clone(), pc.child.lock().unwrap().take());
        Self { id, folder, child: Mutex::new(child) }
    }

    fn run(&self, server: &str, mocks: &[PathBuf]) {
        let out = fs::File::options().create(true).append(true).open(self.folder.join("out.txt")).unwrap();
        let joined = std::env::join_paths(mocks).unwrap();
        let mut command = Command::new(program("fan-host"));
        command.args(["--server", server, "--name", "测试电脑", "--data"]).arg(self.folder.join("data"));
        command.env("FAN_MOCK", joined).env("FAN_ONLY_MOCK", "1").stdin(Stdio::null()).stdout(out).stderr(Stdio::inherit());
        *self.child.lock().unwrap() = Some(command.spawn().unwrap());
    }

    fn kill(&self) {
        if let Some(mut child) = self.child.lock().unwrap().take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }

    fn project(&self) -> PathBuf {
        self.folder.join("project")
    }
}

fn copy_mock(dir: &Path) -> PathBuf {
    fs::create_dir_all(dir).unwrap();
    let name = format!("fan-mock{}", std::env::consts::EXE_SUFFIX);
    let to = dir.join(name);
    fs::copy(program("fan-mock"), &to).unwrap();
    to
}

async fn bot(owner: &Page, pc: &Pc, more: Value) -> (String, String) {
    let mut body = json!({"name": format!("助手{:x}", random() as u16), "shape": 1, "color": 2, "machine_id": pc.id, "harness": "mock", "permission": "edits"});
    body.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    let made = owner.post("/bots", body).await;
    let chat = made["chat_id"].as_str().unwrap().to_owned();
    owner.until_chat(&chat, "the chat", |_| Some(())).await;
    (made["id"].as_str().unwrap().to_owned(), chat)
}

async fn turn(page: &Page, chat: &str, bot: &str, text: &str, state: &str) -> Chat {
    let before = page.state().chats[chat].states(bot).len();
    page.say(chat, text).await;
    page.until_chat(chat, &format!("{state} after {text}"), |c| {
        (c.states(bot).len() > before && c.states(bot).last()? == state).then(|| c.clone())
    })
    .await
}

fn last(chat: &Chat) -> String {
    chat.texts().pop().unwrap_or_default()
}

fn mock_of(page: &Page, pc: &Pc) -> Option<Value> {
    page.state().machines.get(&pc.id)?["harnesses"].as_array()?.iter().find(|h| h["id"] == "mock").cloned()
}

#[tokio::test]
async fn multiple_copies_hide_and_update_harness() {
    let world = World::start().await;
    let boss = world.boss().await;
    let ann = world.newcomer(&boss, "ann", 1).await;
    let mock_a = copy_mock(&world.folder.join("mock-a"));
    let mock_b = copy_mock(&world.folder.join("mock-b"));
    let pc = Pc::plug_in(&boss, 0, vec![mock_a.clone(), mock_b.clone()]).await;

    let h = mock_of(&boss, &pc).unwrap();
    assert_eq!(h["programs"].as_array().unwrap().len(), 2);
    assert_eq!(h["program"].as_str().unwrap(), mock_a.to_string_lossy());
    assert_eq!(h["version"], "1.0.0");
    assert_eq!(h["updates"], true);

    // Non-owner cannot touch the computer or ask ops reserved for gateway decisions.
    let ask_url = format!("/machines/{}/ask", pc.id);
    ann.refused("POST", &ask_url, json!({"op": "harness.set", "args": {"harness": "mock", "hidden": true}}), 404).await;
    ann.refused("POST", &format!("/machines/{}/update", pc.id), json!({}), 404).await;
    for op in ["host.update", "account.code", "account.remove", "history.list", "history.read"] {
        boss.refused("POST", &ask_url, json!({"op": op, "args": {}}), 404).await;
    }

    // Cannot pick an arbitrary executable outside discovered copies.
    let bogus = world.folder.join("evil.exe").to_string_lossy().to_string();
    let (status, _) =
        boss.send("POST", &ask_url, json!({"op": "harness.set", "args": {"harness": "mock", "program": bogus}})).await.unwrap();
    assert!(status >= 400);

    // Switch to copy B from the other gateway.
    let other_boss = Page::open(world.clone(), 1, boss.secret.clone()).await;
    other_boss.post(&ask_url, json!({"op": "harness.set", "args": {"harness": "mock", "program": mock_b.to_string_lossy()}})).await;
    boss.until("copy B active", |s| {
        let h = s.machines.get(&pc.id)?["harnesses"].as_array()?.iter().find(|h| h["id"] == "mock")?;
        (h["program"] == mock_b.to_string_lossy().as_ref()).then_some(())
    })
    .await;

    // An existing bot continues to work even when its Harness is hidden; new bots are blocked.
    let (id, chat) = bot(&boss, &pc, json!({})).await;
    boss.post(&ask_url, json!({"op": "harness.set", "args": {"harness": "mock", "hidden": true}})).await;
    boss.until("hidden", |s| (s.machines.get(&pc.id)?["harnesses"][0]["hidden"] == true).then_some(())).await;
    let body = json!({"name": "不能建", "shape": 1, "color": 1, "machine_id": pc.id, "harness": "mock", "permission": "edits"});
    assert_eq!(boss.refused("POST", "/bots", body.clone(), 409).await, "harness_hidden");
    let c = turn(&boss, &chat, &id, "还在吗", "done").await;
    assert_eq!(last(&c), "收到：还在吗");

    // Unhide restores bot creation.
    boss.post(&ask_url, json!({"op": "harness.set", "args": {"harness": "mock", "hidden": false}})).await;
    boss.until("unhidden", |s| (s.machines.get(&pc.id)?["harnesses"][0]["hidden"] == false).then_some(())).await;
    boss.post("/bots", body).await;

    // Update succeeds on copy B (mock-a stays 1.0.0).
    other_boss.post(&ask_url, json!({"op": "harness.update", "args": {"harness": "mock"}})).await;
    boss.until("updated to 1.1.0", |s| {
        let h = s.machines.get(&pc.id)?["harnesses"].as_array()?.iter().find(|h| h["id"] == "mock")?;
        (h["version"] == "1.1.0" && h["updating"] == false).then_some(())
    })
    .await;
    assert!(mock_b.with_file_name("updated").exists() && !mock_a.with_file_name("updated").exists());

    // Failed update records update_note without clearing updating permanently.
    fs::write(mock_b.with_file_name("no-update"), b"").unwrap();
    boss.post(&ask_url, json!({"op": "harness.update", "args": {"harness": "mock"}})).await;
    boss.until("update failure noted", |s| {
        let h = s.machines.get(&pc.id)?["harnesses"].as_array()?.iter().find(|h| h["id"] == "mock")?;
        (h["updating"] == false && !h["update_note"].as_str().unwrap_or_default().is_empty()).then_some(())
    })
    .await;

    // Unpacked host update returns 503 not_packed (or false when build is empty).
    let (status, answer) = boss.send("POST", &format!("/machines/{}/update", pc.id), json!({})).await.unwrap();
    assert_eq!(status, 503, "{answer}");
    assert_eq!(answer["code"], "not_packed");
}

#[tokio::test]
async fn accounts_login_quota_and_move_bots() {
    let world = World::start().await;
    let boss = world.boss().await;
    let ann = world.newcomer(&boss, "ann", 1).await;
    let mock = copy_mock(&world.folder.join("mock-acc"));
    let pc = Pc::plug_in(&boss, 0, vec![mock]).await;

    // Own account is probed with masked name, quotas, and matching model ids.
    let own = boss
        .until("own account ready", |s| {
            let h = s.machines.get(&pc.id)?["harnesses"].as_array()?.iter().find(|h| h["id"] == "mock")?;
            let a = h["accounts"].as_array()?.iter().find(|a| a["id"] == "" && a["state"] == "ready")?;
            (!a["quotas"].as_array()?.is_empty()).then(|| a.clone())
        })
        .await;
    assert_eq!(own["name"], "m***@example.com");
    assert!(own["quota_at"].is_i64());
    let small_quota = own["quotas"].as_array().unwrap().iter().find(|q| q["group"] == "小模型" && q["minutes"] == 300).unwrap();
    assert_eq!(small_quota["left"], 94.0);
    assert_eq!(small_quota["models"], json!(["small"]));

    // Non-owner cannot send codes or remove accounts.
    let ask_url = format!("/machines/{}/ask", pc.id);
    let started = boss.post(&ask_url, json!({"op": "account.login", "args": {"harness": "mock"}})).await;
    let bad_login = started["login"].as_str().unwrap().to_owned();
    let bad_acc = started["account"].as_str().unwrap().to_owned();
    assert!(started["link"].as_str().unwrap().starts_with("https://login.example.com/"));
    assert_eq!(started["paste"], true);
    ann.refused("POST", &format!("/machines/{}/logins/{bad_login}/code", pc.id), json!({"code": "x@example.com"}), 404).await;
    ann.refused("DELETE", &format!("/machines/{}/harnesses/mock/accounts/{bad_acc}", pc.id), json!({}), 404).await;

    // Invalid code cleans up the unfinished new account.
    boss.post(&format!("/machines/{}/logins/{bad_login}/code", pc.id), json!({"code": "nope"})).await;
    boss.until("bad account dropped", |s| {
        let h = s.machines.get(&pc.id)?["harnesses"].as_array()?.iter().find(|h| h["id"] == "mock")?;
        h["accounts"].as_array()?.iter().all(|a| a["id"] != bad_acc).then_some(())
    })
    .await;

    // Valid login submitted through gateway 1 while host is on gateway 0.
    let started = boss.post(&ask_url, json!({"op": "account.login", "args": {"harness": "mock"}})).await;
    let login = started["login"].as_str().unwrap().to_owned();
    let acc_id = started["account"].as_str().unwrap().to_owned();
    let other_boss = Page::open(world.clone(), 1, boss.secret.clone()).await;
    other_boss.post(&format!("/machines/{}/logins/{login}/code", pc.id), json!({"code": "low@example.com"})).await;
    let acc = boss
        .until("second account ready", |s| {
            let h = s.machines.get(&pc.id)?["harnesses"].as_array()?.iter().find(|h| h["id"] == "mock")?;
            let a = h["accounts"].as_array()?.iter().find(|a| a["id"] == acc_id && a["state"] == "ready")?;
            (!a["quotas"].as_array()?.is_empty()).then(|| a.clone())
        })
        .await;
    assert_eq!(acc["name"], "l***w@example.com");
    assert_eq!(acc["quotas"][0]["left"], 8.0);

    // The secret code must not be left in machine_asks in plain text.
    let leaks: i64 = sqlx::query_scalar("SELECT count(*) FROM machine_asks WHERE args::text LIKE '%low@example.com%'")
        .fetch_one(&world.db)
        .await
        .unwrap();
    assert_eq!(leaks, 0);

    // Create a bot using the second account; confirm others in a group do not see owner accounts or programs.
    let (id, chat) = bot(&boss, &pc, json!({"account": acc_id})).await;
    let group = boss.post("/groups", json!({"title": "群", "users": [ann.id()], "bots": [id]})).await["id"].as_str().unwrap().to_owned();
    let other_harness = ann.until_chat(&group, "bot profile", |c| Some(c.bots.get(&id)?["harness"].clone())).await;
    assert!(other_harness["accounts"].as_array().unwrap().is_empty());
    assert!(other_harness["programs"].as_array().unwrap().is_empty());
    assert!(other_harness["program"].is_null());

    let c = turn(&boss, &chat, &id, "!about", "done").await;
    assert!(last(&c).contains("账户 low@example.com"), "{}", last(&c));

    // Deleting an account that is still used requires `?to=`.
    let del_url = format!("/machines/{}/harnesses/mock/accounts/{acc_id}", pc.id);
    assert_eq!(boss.refused("DELETE", &del_url, json!({}), 409).await, "account_used");
    assert_eq!(boss.refused("DELETE", &format!("{del_url}?to=missing"), json!({}), 400).await, "bad_account");
    assert_eq!(boss.refused("DELETE", &format!("{del_url}?to={acc_id}"), json!({}), 400).await, "bad_account");
    // Cannot delete the computer's own login.
    boss.refused("DELETE", &format!("/machines/{}/harnesses/mock/accounts/", pc.id), json!({}), 404).await;

    // Moving bots to the computer's own login (`to=`) removes the account.
    other_boss.delete(&format!("{del_url}?to=")).await;
    boss.until("account removed", |s| {
        let h = s.machines.get(&pc.id)?["harnesses"].as_array()?.iter().find(|h| h["id"] == "mock")?;
        h["accounts"].as_array()?.iter().all(|a| a["id"] != acc_id).then_some(())
    })
    .await;
    boss.until("bot moved to own login", |s| s.bots.get(&id)?["account"].is_null().then_some(())).await;

    // Deleting again is harmless (idempotent).
    boss.delete(&del_url).await;

    let c = turn(&boss, &chat, &id, "!about", "done").await;
    assert!(last(&c).contains("账户 me@example.com"), "{}", last(&c));
}

#[tokio::test]
async fn import_existing_conversations() {
    let world = World::start().await;
    let boss = world.boss().await;
    let ann = world.newcomer(&boss, "ann", 1).await;
    let mock = copy_mock(&world.folder.join("mock-hist"));
    let pc = Pc::plug_in(&boss, 0, vec![mock.clone()]).await;
    let project = pc.project();
    let old1 = format!("old-1-{:x}", random() as u32);
    let old2 = format!("old-2-{:x}", random() as u32);
    let history = json!([
        {
            "id": old1,
            "title": "旧对话一",
            "cwd": project.to_string_lossy(),
            "updatedAt": "2026-12-25T00:00:00Z",
            "said": [["user", "你好"], ["agent", "你好，我是旧对话"]]
        },
        {
            "id": old2,
            "title": "旧对话二",
            "cwd": project.to_string_lossy(),
            "updatedAt": "2026-12-24T00:00:00Z",
            "said": [["user", "在吗"], ["agent", "在"]]
        }
    ]);
    fs::write(mock.with_file_name("history.json"), serde_json::to_vec(&history).unwrap()).unwrap();

    // Wait for history capability to be detected.
    boss.until("history capability", |s| {
        let h = s.machines.get(&pc.id)?["harnesses"].as_array()?.iter().find(|h| h["id"] == "mock")?;
        (h["history"] == true).then_some(())
    })
    .await;

    // What the desktop app of the same maker keeps, one about a folder and one about none.
    let of_app = |id: &str, cwd: String| json!({"id": id, "title": id, "cwd": cwd, "updatedAt": "2026-12-20T00:00:00Z", "said": [["user", "桌面版里问的"], ["agent", "桌面版里答的"]]});
    let probe = pc.folder.join("data/probe/mock").to_string_lossy().into_owned();
    let apps = json!([of_app("app-1", project.to_string_lossy().into()), of_app("app-2", probe)]);

    // Other users cannot list or read conversations on the computer.
    let list_url = format!("/machines/{}/harnesses/mock/sessions", pc.id);
    ann.refused("GET", &list_url, Value::Null, 404).await;
    let enc_dir = project.to_string_lossy().replace('\\', "%5C").replace(':', "%3A");
    let read_url = format!("/machines/{}/harnesses/mock/sessions/said?id={old1}&directory={enc_dir}", pc.id);
    ann.refused("GET", &read_url, Value::Null, 404).await;

    // Owner lists and reads from gateway 1 while host is connected to gateway 0.
    let other_boss = Page::open(world.clone(), 1, boss.secret.clone()).await;
    let listed = other_boss.get(&list_url).await;
    assert_eq!(listed["sessions"].as_array().unwrap().len(), 2);
    let read = other_boss.get(&read_url).await;
    assert_eq!(read["items"].as_array().unwrap().len(), 2);
    assert_eq!(read["items"][1]["text"], "你好，我是旧对话");

    let (bot1, chat1) = bot(&boss, &pc, json!({})).await;
    let (bot2, chat2) = bot(&boss, &pc, json!({})).await;
    let group = boss.post("/groups", json!({"title": "群", "users": [], "bots": [bot1]})).await["id"].as_str().unwrap().to_owned();

    let import_body = json!({"harness": "mock", "id": old1, "directory": project.to_string_lossy(), "title": "旧对话一"});
    // Group chats cannot import directly.
    assert_eq!(boss.refused("POST", &format!("/chats/{group}/bots/{bot1}/sessions/import"), import_body.clone(), 409).await, "direct_only");
    ann.refused("POST", &format!("/chats/{chat1}/bots/{bot1}/sessions/import"), import_body.clone(), 404).await;

    // Importing twice into the same chat returns the same session id.
    let first =
        boss.post(&format!("/chats/{chat1}/bots/{bot1}/sessions/import"), import_body.clone()).await["id"].as_str().unwrap().to_owned();
    let second = other_boss.post(&format!("/chats/{chat1}/bots/{bot1}/sessions/import"), import_body.clone()).await["id"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(first, second);

    // Another chat cannot import the same native session.
    assert_eq!(boss.refused("POST", &format!("/chats/{chat2}/bots/{bot2}/sessions/import"), import_body, 409).await, "already_imported");

    // Imported session disappears from the list of unimported conversations.
    let listed = boss.get(&list_url).await;
    assert_eq!(listed["sessions"].as_array().unwrap().len(), 1);
    assert_eq!(listed["sessions"][0]["id"], old2);

    // Sessions list in chat shows the imported title, and continuing the chat resumes old-1.
    let sessions = boss.get(&format!("/chats/{chat1}/bots/{bot1}/sessions")).await;
    assert!(sessions["items"].as_array().unwrap().iter().any(|s| s["id"] == first && s["title"] == "旧对话一"), "{sessions}");
    let c = turn(&boss, &chat1, &bot1, "接着说", "done").await;
    assert_eq!(last(&c), "收到：接着说");
    let c = turn(&boss, &chat1, &bot1, "!recall", "done").await;
    assert_eq!(last(&c), "记得 2 条");

    // As a topic it leaves the chat with the Bot as it is, has the old name and goes on in the folder itself.
    let as_topic = json!({"harness": "mock", "id": old2, "directory": project.to_string_lossy(), "title": "旧对话二", "topic": true});
    let url = format!("/chats/{chat1}/bots/{bot1}/sessions/import");
    let made = boss.post(&url, as_topic.clone()).await;
    let topic = made["chat_id"].as_str().unwrap().to_owned();
    assert_ne!(topic, chat1);
    boss.until_chat(&topic, "its name", |c| (c.info["title"] == "旧对话二" && c.info["parent_id"] == chat1.as_str()).then_some(())).await;
    // What was said before stands there, and nothing of it is new or asks for an answer.
    let said = "SELECT count(*) FROM messages WHERE chat_id = $1 AND (parts->0->>'text', sender_kind) IN (('在吗', 'user'), ('在', 'bot'), ('从 模拟 导入', 'system'))";
    assert_eq!(world.number(said, &topic).await, 3);
    assert_eq!(world.number("SELECT count(*) FROM runs WHERE chat_id = $1", &topic).await, 0);
    assert_eq!(boss.post(&url, as_topic).await, made, "a second time it is only opened");
    assert_eq!(world.number("SELECT last_seq FROM chats WHERE id = $1", &topic).await, 3);
    for said in ["!recall", "!recall"] {
        let c = turn(&boss, &topic, &bot1, said, "done").await;
        assert!(last(&c).starts_with("记得 ") && !last(&c).starts_with("记得 0"), "{}", last(&c));
    }
    let places = "SELECT count(*) FROM sessions WHERE chat_id = $1 AND native_id LIKE 'old-2-%' AND place->'worktree' = 'null'";
    assert_eq!(world.number(places, &topic).await, 1);
    let c = turn(&boss, &chat1, &bot1, "!recall", "done").await;
    assert!(last(&c).starts_with("记得 "), "{}", last(&c));

    // Those of the app are read there; the Bot goes on in a conversation of its own that knows what was said.
    fs::write(mock.with_file_name("history-app.json"), serde_json::to_vec(&apps).unwrap()).unwrap();
    let listed = boss.get(&list_url).await["sessions"].as_array().unwrap().clone();
    let seen: Vec<_> = listed.iter().map(|s| (s["id"].as_str().unwrap(), s["directory"] == "", s["foreign"] == true)).collect();
    assert!(seen.len() == 2 && seen.contains(&("app-1", false, true)) && seen.contains(&("app-2", true, true)), "{seen:?}");
    let read = boss.get(&format!("/machines/{}/harnesses/mock/sessions/said?id=app-2&directory=&foreign=true", pc.id)).await;
    assert_eq!(read["items"][1]["text"], "桌面版里答的");
    let body = json!({"harness": "mock", "id": "app-2", "directory": "", "title": "桌面版的", "foreign": true, "topic": true});
    let topic = boss.post(&url, body).await["chat_id"].as_str().unwrap().to_owned();
    boss.until_chat(&topic, "its name", |c| (c.info["title"] == "桌面版的").then_some(())).await;
    let given = "SELECT count(*) FROM sessions WHERE chat_id = $1 AND native_id IS NULL AND carry LIKE '%桌面版里答的%'";
    assert_eq!(world.number(given, &topic).await, 1);
    assert_eq!(last(&turn(&boss, &topic, &bot1, "接着说", "done").await), "收到：接着说");
}

#[tokio::test]
async fn install_endpoint_serves_windows_and_linux_files() {
    let world = World::start().await;
    let dist = world.folder.join("data");
    fs::create_dir_all(&dist).unwrap();
    let client = world.anyone();
    // Disallowed names return 404, missing allowed files return 404.
    let url = |name: &str| format!("{}/install/{name}", world.url(0));
    assert_eq!(client.get(url("..%2Fsecret")).send().await.unwrap().status(), 404);
    assert_eq!(client.get(url("fan-host")).send().await.unwrap().status(), 404);

    // When host_dist contains a file (default is <folder>/host/dist), both platforms can be served.
    let host_dist = world.folder.join("host/dist");
    fs::create_dir_all(&host_dist).unwrap();
    for name in ["fan-host.exe", "fan-watch.exe", "fan-host", "fan-watch", "package.json", "package-lock.json"] {
        fs::write(host_dist.join(name), format!("bytes-{name}")).unwrap();
        let res = client.get(url(name)).send().await.unwrap();
        assert_eq!(res.status(), 200, "{name}");
        assert_eq!(res.text().await.unwrap(), format!("bytes-{name}"));
    }
    assert_eq!(client.get(url("other.exe")).send().await.unwrap().status(), 404);
}

/// The container brings the programs for Linux itself; what else is handed out lies in a folder of whoever runs it.
#[tokio::test]
async fn what_is_handed_out_may_lie_in_several_folders() {
    let world = World::start_with(&[("FAN_HOST_DIST", "linux,clients")]).await;
    let (client, folder) = (world.anyone(), &world.folder);
    let get = async |path: &str| client.get(format!("{}{path}", world.url(0))).send().await.unwrap();
    assert_eq!(get("/install.sh").await.status(), 503);
    for (place, names) in [
        ("linux", &["fan-host", "fan-watch", "package.json", "package-lock.json"][..]),
        ("clients", &["package.json", "fan-host.exe", "fan-watch.exe", "fanstar-setup.exe", "fanstar.exe", "fanxing-1.2.apk"][..]),
    ] {
        fs::create_dir_all(folder.join(place)).unwrap();
        for name in names {
            fs::write(folder.join(place).join(name), format!("{name} of {place}")).unwrap();
        }
    }
    assert_eq!(get("/install.sh").await.status(), 200);
    let script = get("/install").await.text().await.unwrap();
    for (name, place) in [("fan-host.exe", "clients"), ("package-lock.json", "linux")] {
        let sum = format!("{:X}", Sha256::digest(format!("{name} of {place}")));
        assert!(script.contains(&format!("'{name}' = '{sum}'")), "{name}");
    }
    assert_eq!(get("/install/package.json").await.text().await.unwrap(), "package.json of linux");
    assert_eq!(get("/install/fan-host.exe").await.text().await.unwrap(), "fan-host.exe of clients");
    // A computer from before the new name asks for the old one.
    for name in ["fanstar.exe", "fanxing.exe"] {
        assert_eq!(get(&format!("/install/{name}")).await.text().await.unwrap(), "fanstar.exe of clients");
    }
    let said = get("/api/version").await.json::<Value>().await.unwrap();
    assert_eq!((said["clients"]["android"]["version"].as_str(), said["clients"]["windows"].is_object()), (Some("1.2"), true));
    assert_eq!(said["clients"]["linux"]["size"], "fan-host of linux".len());
}

/// The download page is open to everybody: it says what there is, and the newest app is handed out.
#[tokio::test]
async fn the_clients_are_there_for_everybody() {
    let world = World::start().await;
    let (client, dist) = (world.anyone(), world.folder.join("host/dist"));
    let get = |path: &str| client.get(format!("{}{path}", world.url(0))).send();
    let said = get("/api/version").await.unwrap().json::<Value>().await.unwrap();
    assert_eq!((&said["clients"], &said["download"]["android"]), (&json!({"windows": null, "linux": null, "android": null}), &Value::Null));
    assert_eq!(get("/install/android").await.unwrap().status(), 404);

    fs::create_dir_all(&dist).unwrap();
    for name in ["fanstar-setup.exe", "fanxing-1.9.apk", "fanstar-1.10.apk", "fanstar-old.apk"] {
        fs::write(dist.join(name), name).unwrap();
    }
    let said = get("/api/version").await.unwrap().json::<Value>().await.unwrap();
    assert_eq!(said["clients"]["android"], json!({"version": "1.10", "size": 16}));
    assert_eq!(said["clients"]["windows"]["size"], 17);
    assert_eq!(said["download"]["android"], format!("{}/install/android", world.url(0)));
    let app = get("/install/android").await.unwrap();
    assert_eq!(app.headers()["content-type"], "application/vnd.android.package-archive");
    assert_eq!(app.headers()["content-disposition"], "attachment; filename=\"fanstar-1.10.apk\"");
    assert_eq!(app.text().await.unwrap(), "fanstar-1.10.apk");
}

/// The client asks for a code by itself; whoever is signed in there hands it over, so nobody has to type or compare anything.
#[tokio::test]
async fn a_window_gets_its_code_in_a_form_it_can_read() {
    let world = World::start().await;
    let boss = world.boss().await;
    let folder = world.folder.join("window");
    fs::create_dir_all(&folder).unwrap();
    let file = folder.join("out.txt");
    let mut command = Command::new(program("fan-host"));
    command.args(["pair", "--window", "--server", &world.url(0), "--name", "HOME", "--data"]).arg(folder.join("data"));
    let mut child = command.stdin(Stdio::null()).stdout(fs::File::create(&file).unwrap()).spawn().unwrap();
    let line = |key: &'static str| {
        let file = file.clone();
        async move {
            fan_tests::until(key, 20, || {
                let said = fs::read_to_string(&file).ok()?;
                said.lines().filter_map(|l| serde_json::from_str::<Value>(l).ok()).find(|v| !v[key].is_null())
            })
            .await
        }
    };
    let said = line("code").await;
    let id = boss.post(&format!("/pairings/{}", said["code"].as_str().unwrap()), json!({})).await["id"].as_str().unwrap().to_owned();
    line("paired").await;
    assert!(child.wait().unwrap().success());
    boss.until("the computer", |s| (s.machines.get(&id)?["name"] == "HOME").then_some(())).await;
    assert_eq!(boss.state().machines[&id]["known"], true);
}

/// Installed again it has lost everything it knew, and the computer has another name by now: it is the same one all the same.
#[tokio::test]
async fn a_computer_is_known_again_by_itself_and_not_by_its_name() {
    let world = World::start().await;
    let boss = world.boss().await;
    let home = world.folder.join("home");
    let first = add_real(&world, &boss, &home, "HOME").await;
    assert_eq!(first.0, Value::Null, "nobody knows it yet");
    boss.patch(&format!("/machines/{}", first.1), json!({"name": "家里"})).await;

    fs::remove_dir_all(&home).unwrap();
    let again = add_real(&world, &boss, &home, "LAPTOP-1").await;
    assert_eq!((again.0.as_str(), &again.1), (Some(first.1.as_str()), &first.1));
    let named = |s: &fan_tests::State, id: &str| s.machines.get(id).map(|m| m["name"].clone());
    assert_eq!(named(&boss.state(), &first.1), Some(json!("家里")), "it keeps the name its owner gave it");

    // Another one of the same name is another one.
    let other = add_real(&world, &boss, &world.folder.join("other"), "HOME").await;
    assert_eq!(other.0, Value::Null);
    assert_ne!(other.1, first.1);
    boss.until("both", |s| (s.machines.values().filter(|m| m["removed"] == false).count() == 2).then_some(())).await;
}
/// Each computer has its own settings, and hears at once when it is to stay awake (H19).
#[tokio::test]
async fn each_computer_is_set_up_by_itself() {
    let world = World::start().await;
    let boss = world.boss().await;
    let (first, second) = (Computer::plug_in(&boss, 0).await, Computer::plug_in(&boss, 1).await);
    first.is_told(Awake::Work).await;
    // Changed at one gateway, connected to the other.
    let path = format!("/machines/{}", second.id);
    boss.patch(&path, json!({"awake": "always", "auto_update": false})).await;
    second.is_told(Awake::Always).await;
    let of = |s: &fan_tests::State, id: &str| s.machines.get(id).map(|m| (m["awake"].clone(), m["auto_update"].clone(), m["name"].clone()));
    boss.until("the settings", |s| of(s, &second.id).filter(|m| m.0 == "always" && m.1 == false)).await;
    let other = of(&boss.state(), &first.id).unwrap();
    assert!(other.0 == "work" && other.1 == true, "the other one stays as it is");
    boss.patch(&path, json!({"awake": "off"})).await;
    second.is_told(Awake::Off).await;
    assert_eq!(of(&boss.state(), &second.id).unwrap().1, false, "what is not named stays");
    // Changed while it is away: it hears of it when it is back.
    second.unplug();
    boss.patch(&path, json!({"awake": "work"})).await;
    second.connect(0).await;
    second.is_told(Awake::Work).await;

    // Nobody says that it changed: it is found out all the same, although the computer is heard all the time.
    sqlx::query("UPDATE machines SET awake = 'always' WHERE id = $1").bind(&second.id).execute(&world.db).await.unwrap();
    fan_tests::until("it to be told", 45, || (second.awake() == Some(Awake::Always)).then_some(())).await;

    boss.refused("PATCH", &path, json!({"awake": "sometimes"}), 422).await;
    let friend = world.newcomer(&boss, "ben", 0).await;
    friend.refused("PATCH", &path, json!({"awake": "off"}), 404).await;
    friend.refused("POST", &format!("{path}/ask"), json!({"op": "screen.off"}), 404).await;
}

/// The real program: awake as long as a Bot works, or always.
#[cfg(windows)]
#[tokio::test]
async fn the_program_keeps_the_computer_awake() {
    let world = World::start().await;
    let boss = world.boss().await;
    let pc = Pc::plug_in(&boss, 0, vec![]).await;
    let log = || fs::read_to_string(pc.folder.join("data/host.log")).unwrap_or_default();
    let count = |what: &str| log().matches(what).count();
    let (awake, sleep) = ("the computer is kept awake", "the computer may sleep");
    assert_eq!(count(awake), 0);
    let (_, chat) = bot(&boss, &pc, json!({})).await;
    boss.say(&chat, "!wait 5\n!say 好了").await;
    fan_tests::until("it to stay awake", 10, || (count(awake) == 1).then_some(())).await;
    boss.sees(&chat, "好了").await;
    fan_tests::until("it to be let go", 10, || (count(sleep) == 1).then_some(())).await;
    boss.patch(&format!("/machines/{}", pc.id), json!({"awake": "off"})).await;
    boss.say(&chat, "!wait 5\n!say 又好了").await;
    boss.sees(&chat, "又好了").await;
    assert_eq!(count(awake), 1, "switched off");
}

/// Adds the computer like the client does. What the server knew about it before, and which one it is now.
async fn add_real(world: &World, boss: &fan_tests::Page, data: &std::path::Path, name: &str) -> (Value, String) {
    fs::create_dir_all(data).unwrap();
    let file = data.with_extension("txt");
    let mut command = Command::new(program("fan-host"));
    command.args(["pair", "--window", "--server", &world.url(0), "--name", name, "--data"]).arg(data);
    let mut child = command.stdin(Stdio::null()).stdout(fs::File::create(&file).unwrap()).spawn().unwrap();
    let code = fan_tests::until("a code", 20, || {
        let said = fs::read_to_string(&file).ok()?;
        said.lines().filter_map(|l| serde_json::from_str::<Value>(l).ok()).find_map(|v| Some(v["code"].as_str()?.to_owned()))
    })
    .await;
    let known = boss.get(&format!("/pairings/{code}")).await["machine_id"].clone();
    let id = boss.post(&format!("/pairings/{code}"), json!({"name": name})).await["id"].as_str().unwrap().to_owned();
    assert!(child.wait().unwrap().success());
    (known, id)
}
