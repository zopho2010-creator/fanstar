//! M2 backend gaps: G18 (rejoin restores settings), G20 (group brief + join delivery + privacy),
//! G21 (offline owner waiting status + transfer without touching offline computer),
//! B12 (account / computer / directory switch carries context up to 60k chars without duplicating).
use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
    time::Duration,
};

use fan_protocol::{
    Accepted, Account, Answer, Ask, AskOption, Body, Choice, Harness, PROTOCOL, Part, Permission, Report, RunState, ToGateway, ToHost,
};
use fan_tests::{Computer, Page, Value, World, json, random, until};
use futures_util::{SinkExt, StreamExt};
use sha2::{Digest, Sha256};
use tokio::{sync::mpsc, task::JoinHandle};
use tokio_tungstenite::{
    connect_async,
    tungstenite::{Message, client::IntoClientRequest},
};

/// A minimal mock computer whose harness advertises multiple accounts and reasoning efforts,
/// so we can exercise real `PATCH /bots/{id}` account switching and `PATCH /chats/{id}/bots/{bot}` effort settings.
struct RichComputer {
    id: String,
    held: Arc<Mutex<RichHeld>>,
    out: Mutex<Option<mpsc::UnboundedSender<ToGateway>>>,
    link: Mutex<Option<JoinHandle<()>>>,
}

#[derive(Default)]
struct RichHeld {
    orders: BTreeMap<String, fan_protocol::Spec>,
    inputs: BTreeMap<String, Vec<fan_protocol::Input>>,
    reports: BTreeMap<String, Report>,
    forgotten: Vec<String>,
    connected: bool,
}

impl Drop for RichComputer {
    fn drop(&mut self) {
        if let Some(t) = self.link.lock().unwrap().take() {
            t.abort();
        }
    }
}

impl RichComputer {
    async fn plug_in(owner: &Page, gw: usize, name: &str) -> Self {
        let world = owner.world.clone();
        let secret = format!("rich-{:x}{:x}", random(), random());
        let hash: String = Sha256::digest(secret.as_bytes()).iter().map(|b| format!("{b:02x}")).collect();
        let body = json!({"credential_hash": hash, "name": name, "platform": "test"});
        let r = reqwest::Client::new()
            .post(format!("{}/api/machine/pair", world.url(gw)))
            .header("x-fan-client", "host/1")
            .json(&body)
            .send()
            .await
            .expect("pair");
        let code = r.json::<Value>().await.expect("json")["code"].as_str().expect("code").to_owned();
        let id = owner.post(&format!("/pairings/{code}"), json!({})).await["id"].as_str().expect("id").to_owned();
        let journal = format!("{:x}", random());
        let held = Arc::new(Mutex::new(RichHeld::default()));
        let choice = |id: &str| Choice { id: id.into(), name: id.to_uppercase(), group: String::new() };
        let harness = Harness {
            id: "acctmock".into(),
            name: "acctmock".into(),
            version: "1".into(),
            state: "ready".into(),
            note: String::new(),
            models: vec![choice("small"), choice("big")],
            model: Some("small".into()),
            efforts: vec![choice("low"), choice("high")],
            effort: Some("low".into()),
            permissions: vec![Permission::Read, Permission::Ask, Permission::Edits, Permission::Full],
            steer: false,
            ranges: true,
            rooms: false,
            apis: vec![],
            accounts: vec![
                Account {
                    id: "acct-a".into(),
                    name: "甲".into(),
                    state: "ready".into(),
                    note: String::new(),
                    link: None,
                    quotas: vec![],
                    quota_at: None,
                },
                Account {
                    id: "acct-b".into(),
                    name: "乙".into(),
                    state: "ready".into(),
                    note: String::new(),
                    link: None,
                    quotas: vec![],
                    quota_at: None,
                },
            ],
            hidden: false,
            ..Harness::default()
        };
        let hello = ToGateway::Hello {
            protocol: PROTOCOL,
            version: "1".into(),
            journal_id: journal,
            platform: "test".into(),
            harnesses: vec![harness],
            runs: vec![],
            build: String::new(),
            files: Default::default(),
            update: None,
            device: None,
            screen: false,
        };
        let url = format!("ws://127.0.0.1:{}/api/machine/link", world.ports[gw]);
        let (out, mut rx) = mpsc::unbounded_channel();
        let held_bg = held.clone();
        let task = tokio::spawn(async move {
            let mut req = url.into_client_request().expect("url");
            req.headers_mut().insert("authorization", format!("Bearer {secret}").parse().expect("header"));
            let Ok((mut socket, _)) = connect_async(req).await else { return };
            let send = |m: &ToGateway| Message::text(serde_json::to_string(m).unwrap());
            if socket.send(send(&hello)).await.is_err() {
                return;
            }
            held_bg.lock().unwrap().connected = true;
            let mut beat = tokio::time::interval(Duration::from_secs(5));
            loop {
                let outgoing = tokio::select! {
                    _ = beat.tick() => ToGateway::Beat,
                    Some(msg) = rx.recv() => msg,
                    frame = socket.next() => {
                        let Some(Ok(Message::Text(text))) = frame else { break };
                        let order: ToHost = serde_json::from_str(&text).expect("order");
                        let mut h = held_bg.lock().unwrap();
                        match order {
                            ToHost::Run { run_id, spec, inputs, .. } => {
                                h.orders.insert(run_id.clone(), *spec);
                                h.inputs.insert(run_id, inputs);
                            }
                            ToHost::Forget { run_id } => {
                                h.orders.remove(&run_id);
                                h.inputs.remove(&run_id);
                                h.reports.remove(&run_id);
                                h.forgotten.push(run_id);
                            }
                            _ => {}
                        }
                        continue;
                    }
                };
                if socket.send(send(&outgoing)).await.is_err() {
                    break;
                }
            }
            held_bg.lock().unwrap().connected = false;
        });
        until("rich computer online", 10, || held.lock().unwrap().connected.then_some(())).await;
        let pc = Self { id, held, out: Mutex::new(Some(out)), link: Mutex::new(Some(task)) };
        owner.until("rich computer visible", |s| s.machines.get(&pc.id).filter(|m| m["online"] == true).map(drop)).await;
        pc
    }

    async fn answer(&self, bot_id: &str, text: &str) -> (String, fan_protocol::Spec, String) {
        let (run_id, spec, input_text) = until("work on rich computer", 10, || {
            let h = self.held.lock().unwrap();
            let (id, spec) = h.orders.iter().find(|(id, s)| s.bot_id == bot_id && !h.reports.contains_key(*id))?;
            let joined =
                h.inputs.get(id).map(|v| v.iter().map(|i| i.text.as_str()).collect::<Vec<_>>().join("\n---\n")).unwrap_or_default();
            Some((id.clone(), spec.clone(), joined))
        })
        .await;
        let input_ids: Vec<String> =
            self.held.lock().unwrap().inputs.get(&run_id).map(|v| v.iter().map(|i| i.id.clone()).collect()).unwrap_or_default();
        let report = Report {
            run_id: run_id.clone(),
            ver: 1,
            state: RunState::Running,
            reason: None,
            detail: None,
            native_id: Some(format!("native-{run_id}")),
            accepted: input_ids.into_iter().map(|id| Accepted { id, pos: 0 }).collect(),
            parts: vec![Part { pos: 0, ver: 1, body: Body::Text { text: text.into() } }],
            usage: None,
            branch: None,
            shared: None,
            inventory: None,
            title: None,
            model: None,
            made: None,
        };
        self.held.lock().unwrap().reports.insert(run_id.clone(), report.clone());
        if let Some(out) = &*self.out.lock().unwrap() {
            let _ = out.send(ToGateway::Report(report.clone()));
            let done = Report { ver: 2, state: RunState::Done, ..report };
            let _ = out.send(ToGateway::Report(done));
        }
        until("rich computer forgets", 10, || self.held.lock().unwrap().forgotten.iter().any(|r| r == &run_id).then_some(())).await;
        (run_id, spec, input_text)
    }
}

async fn make_bot(owner: &Page, machine_id: &str, harness: &str, name: &str, more: Value) -> (String, String) {
    let mut body = json!({
        "name": name,
        "shape": 1,
        "color": 2,
        "machine_id": machine_id,
        "harness": harness,
        "permission": "edits"
    });
    body.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    let made = owner.post("/bots", body).await;
    let chat = made["chat_id"].as_str().unwrap().to_owned();
    owner.until_chat(&chat, "bot direct chat", |_| Some(())).await;
    (made["id"].as_str().unwrap().to_owned(), chat)
}

async fn befriend(a: &Page, b: &Page) {
    a.until("friends", |s| s.contacts.get(&b.id()).filter(|c| c["state"] == "friend").map(drop)).await;
}

#[tokio::test]
async fn g18_rejoin_restores_bot_group_settings() {
    let world = World::start().await;
    let boss = world.boss().await;
    let eve = world.newcomer(&boss, "eve", 1).await;
    befriend(&boss, &eve).await;

    let pc_boss = RichComputer::plug_in(&boss, 0, "boss-pc").await;
    let pc_eve = Computer::plug_in(&eve, 1).await;
    let (bot_a, _) = make_bot(&boss, &pc_boss.id, "acctmock", "甲助", json!({"account": "acct-a"})).await;
    let (bot_e, _) = make_bot(&eve, &pc_eve.id, "mock", "乙助", json!({"joinable": true})).await;
    let (bot_dup, _) = make_bot(&boss, &pc_boss.id, "acctmock", "客助", json!({})).await;

    let group_id = boss.post("/groups", json!({"title": "设置恢复群", "users": [eve.id()], "bots": [bot_a, bot_e]})).await["id"]
        .as_str()
        .unwrap()
        .to_owned();
    boss.until_chat(&group_id, "group ready", |c| (c.slots.len() == 2).then_some(())).await;

    let repo = "https://github.com/example/g18.git";
    boss.patch(&format!("/groups/{group_id}"), json!({"repo": repo})).await;
    boss.patch(&format!("/groups/{group_id}/members/bot/{bot_a}"), json!({"nickname": "主助", "duty": "负责架构", "context_limit": 80000}))
        .await;
    boss.patch(
        &format!("/chats/{group_id}/bots/{bot_a}"),
        json!({"model": "big", "effort": "high", "permission": "full", "directory": "/repo/a", "repo": repo}),
    )
    .await;
    boss.patch(&format!("/groups/{group_id}/members/bot/{bot_e}"), json!({"nickname": "客助", "duty": "写测试"})).await;

    // Permission: Eve cannot remove Boss's Bot.
    eve.refused("DELETE", &format!("/groups/{group_id}/members/bot/{bot_a}"), json!({}), 403).await;

    // Remove bot_a; editing it while removed returns 404.
    boss.delete(&format!("/groups/{group_id}/members/bot/{bot_a}")).await;
    boss.until_chat(&group_id, "bot_a removed", |c| c.members.get(&bot_a).filter(|m| m["left"] == true).map(drop)).await;
    boss.refused("PATCH", &format!("/groups/{group_id}/members/bot/{bot_a}"), json!({"duty": "x"}), 404).await;
    boss.refused("PATCH", &format!("/chats/{group_id}/bots/{bot_a}"), json!({"model": "small"}), 404).await;

    // Re-add bot_a twice (idempotent).
    boss.post(&format!("/groups/{group_id}/members"), json!({"bots": [bot_a]})).await;
    boss.post(&format!("/groups/{group_id}/members"), json!({"bots": [bot_a]})).await;

    // Verify all group settings restored cleanly.
    eve.until_chat(&group_id, "bot_a restored on gw2", |c| {
        let m = c.members.get(&bot_a)?;
        let s = c.slots.get(&bot_a)?;
        (m["left"] == false
            && m["nickname"] == "主助"
            && m["duty"] == "负责架构"
            && s["context_limit"] == 80000
            && s["repo"] == repo
            && s["model"] == "big"
            && s["effort"] == "high"
            && s["permission"] == "full"
            && s["directory"] == "/repo/a"
            && s["paused"] == false)
            .then_some(())
    })
    .await;

    // Nickname collision on rejoin: remove bot_e, add bot_dup named "客助", re-add bot_e -> "客助2", duty kept.
    boss.delete(&format!("/groups/{group_id}/members/bot/{bot_e}")).await;
    boss.post(&format!("/groups/{group_id}/members"), json!({"bots": [bot_dup]})).await;
    eve.post(&format!("/groups/{group_id}/members"), json!({"bots": [bot_e]})).await;
    boss.until_chat(&group_id, "bot_e disambiguated and duty kept", |c| {
        let m = c.members.get(&bot_e)?;
        (m["left"] == false && m["nickname"] == "客助2" && m["duty"] == "写测试").then_some(())
    })
    .await;
}

#[tokio::test]
async fn g20_group_brief_and_join_delivery_respects_hidden_before_seq() {
    let world = World::start().await;
    let boss = world.boss().await;
    let eve = world.newcomer(&boss, "eve", 1).await;
    let outsider = world.newcomer(&boss, "bob", 1).await;
    befriend(&boss, &eve).await;

    let pc = Computer::plug_in(&boss, 0).await;
    let (bot_a, direct_chat) = make_bot(&boss, &pc.id, "mock", "后端", json!({})).await;
    let (bot_b, _) = make_bot(&boss, &pc.id, "mock", "新来", json!({})).await;

    // Direct chat has no group brief.
    boss.refused("GET", &format!("/chats/{direct_chat}/brief"), json!({}), 404).await;

    let group_id =
        boss.post("/groups", json!({"title": "繁星研发", "users": [], "bots": [bot_a]})).await["id"].as_str().unwrap().to_owned();
    boss.until_chat(&group_id, "group ready", |c| (c.slots.len() == 1).then_some(())).await;

    let repo = "https://github.com/example/g20.git";
    boss.patch(&format!("/groups/{group_id}"), json!({"goal": "做出好用的协作软件", "repo": repo})).await;
    boss.patch(&format!("/groups/{group_id}/members/bot/{bot_a}"), json!({"duty": "后端架构"})).await;

    // Pre-join secret message that Eve must NOT see.
    let secret_msg = boss.say_with(&group_id, "SECRET-PREJOIN-TEXT-999", json!({})).await;
    // Add a doing task in the sidebar Todo component.
    let todo_id = boss.until_chat(&group_id, "todo placed", |c| c.placed("待办").map(|p| p["id"].as_str().unwrap().to_owned())).await;
    boss.post(
        &format!("/placements/{todo_id}/items"),
        json!({"edits": [{"collection": "tasks", "fields": {"title": "实现登录接口", "state": "doing"}}]}),
    )
    .await;

    // Outsider cannot read brief.
    outsider.refused("GET", &format!("/chats/{group_id}/brief"), json!({}), 404).await;

    // Invite Eve twice (idempotent -> exactly one brief event).
    boss.post(&format!("/groups/{group_id}/members"), json!({"users": [eve.id()]})).await;
    boss.post(&format!("/groups/{group_id}/members"), json!({"users": [eve.id()]})).await;

    let brief_events = eve
        .until_chat(&group_id, "brief event delivered to eve", |c| {
            let found: Vec<Value> =
                c.messages.values().filter(|m| m["sender_kind"] == "system" && m["parts"][0]["event"] == "brief").cloned().collect();
            (!found.is_empty()).then_some(found)
        })
        .await;
    assert_eq!(brief_events.len(), 1, "idempotent add should produce exactly one brief event");
    let event_text = brief_events[0]["parts"][0]["text"].as_str().unwrap();
    assert!(event_text.contains("做出好用的协作软件"));
    assert!(event_text.contains("实现登录接口"));
    assert!(event_text.contains("后端架构"));
    assert!(event_text.contains(repo));
    assert!(!event_text.contains("SECRET-PREJOIN-TEXT-999"));

    // Eve fetches GET /chats/{id}/brief.
    let eve_brief = eve.get(&format!("/chats/{group_id}/brief")).await;
    assert_eq!(eve_brief["goal"], "做出好用的协作软件");
    assert_eq!(eve_brief["repo"], repo);
    assert_eq!(eve_brief["unfinished"], 1);
    assert_eq!(eve_brief["tasks"][0]["title"], "实现登录接口");
    assert!(!eve_brief.to_string().contains(&secret_msg));
    assert!(!eve_brief.to_string().contains("SECRET-PREJOIN-TEXT-999"));

    // Add a new Bot: its first context has the goal in the role, and the task with what it is asked.
    boss.post(&format!("/groups/{group_id}/members"), json!({"bots": [bot_b]})).await;
    boss.say_with(&group_id, "@新来 报个到", json!({"mentions": [bot_b]})).await;
    let order = pc.answer(&bot_b, "收到").await;
    assert!(order.spec.role.contains("做出好用的协作软件"));
    assert!(!order.spec.role.contains("实现登录接口") && order.text().contains("实现登录接口"));
}

#[tokio::test]
async fn g21_offline_owner_waiting_and_transfer() {
    let world = World::start().await;
    let boss = world.boss().await;
    let eve = world.newcomer(&boss, "eve", 1).await;
    let bob = world.newcomer(&boss, "bob", 1).await;
    befriend(&boss, &eve).await;

    let pc_boss = Computer::plug_in(&boss, 0).await;
    let pc_eve = Computer::plug_in(&eve, 1).await;
    let (bot_a, _) = make_bot(&boss, &pc_boss.id, "mock", "甲机", json!({})).await;
    let (bot_b, _) = make_bot(&eve, &pc_eve.id, "mock", "乙机", json!({"joinable": true})).await;

    let group_id =
        boss.post("/groups", json!({"title": "值班群", "users": [eve.id()], "bots": [bot_a]})).await["id"].as_str().unwrap().to_owned();
    eve.until_chat(&group_id, "eve sees group", |_| Some(())).await;
    eve.post(&format!("/groups/{group_id}/members"), json!({"bots": [bot_b]})).await;
    boss.until_chat(&group_id, "both bots", |c| (c.slots.len() == 2).then_some(())).await;

    // Boss is online.
    boss.post("/presence", json!({"page": "boss-tab", "visible": true})).await;
    eve.say_with(&group_id, "@甲机 请部署", json!({"mentions": [bot_a]})).await;
    let (run_id, _) = pc_boss.work_for(&bot_a).await;
    pc_boss.accept(&run_id, 0);
    let ask = Ask {
        about: "permission".into(),
        title: "确认执行危险命令？".into(),
        detail: "SECRET-PATH-/root/key".into(),
        cut: false,
        tool: "bash".into(),
        paths: vec!["/root/key".into()],
        diffs: vec![],
        options: vec![AskOption { id: "yes".into(), name: "允许".into(), kind: "allow_once".into() }],
        fields: None,
        closed: false,
        answer: None,
    };
    pc_boss.part(&run_id, 1, RunState::Waiting, Body::Ask(ask));

    // While Boss is online, waiting list reflects online=true and refuses transfer by Eve.
    eve.until_chat(&group_id, "waiting visible on gw2", |c| {
        c.runs.get(&run_id).filter(|r| r["state"] == "waiting" && r["decider_online"] == true).map(drop)
    })
    .await;
    let w_on = eve.get(&format!("/chats/{group_id}/waiting")).await;
    assert_eq!(w_on["items"][0]["decider_online"], true);
    assert_eq!(w_on["items"][0]["can_transfer"], false);
    assert_eq!(w_on["items"][0]["waiting_label"], "等boss确认");
    eve.refused("POST", &format!("/runs/{run_id}/transfer"), json!({"to": bot_b, "note": "我来接手", "client_id": "early"}), 409).await;

    // Boss goes offline and Boss's computer disconnects.
    boss.post("/presence", json!({"page": "boss-tab", "visible": false})).await;
    pc_boss.unplug();

    // Eve's sync immediately gets decider_online: false and waiting_hint: "等boss确认".
    eve.until_chat(&group_id, "offline hint on gw2", |c| {
        c.runs
            .get(&run_id)
            .filter(|r| r["state"] == "waiting" && r["decider_online"] == false && r["waiting_hint"] == "等boss确认")
            .map(drop)
    })
    .await;
    let w_off = eve.get(&format!("/chats/{group_id}/waiting")).await;
    assert_eq!(w_off["items"][0]["decider_online"], false);
    assert_eq!(w_off["items"][0]["can_transfer"], true);

    // Non-member cannot read waiting list or transfer.
    bob.refused("GET", &format!("/chats/{group_id}/waiting"), json!({}), 404).await;
    bob.refused("POST", &format!("/runs/{run_id}/transfer"), json!({"to": bot_b, "client_id": "x"}), 404).await;
    // Cannot transfer to self.
    eve.refused("POST", &format!("/runs/{run_id}/transfer"), json!({"to": bot_a, "client_id": "self"}), 422).await;

    // Eve transfers the stalled waiting run to bot_b (idempotent on client_id).
    let first = eve.post(&format!("/runs/{run_id}/transfer"), json!({"to": bot_b, "note": "老板不在，你接手", "client_id": "tr-1"})).await;
    assert_eq!(first["repeated"], false);
    let again = eve.post(&format!("/runs/{run_id}/transfer"), json!({"to": bot_b, "note": "老板不在，你接手", "client_id": "tr-1"})).await;
    assert_eq!(again["repeated"], true);
    assert_eq!(again["message_id"], first["message_id"]);

    // Second transfer with a different client_id fails with 409 not_waiting.
    eve.refused("POST", &format!("/runs/{run_id}/transfer"), json!({"to": bot_b, "client_id": "tr-2"}), 409).await;

    // Bot_b receives the handover with the safe ask title and WITHOUT secret detail/path.
    let order = pc_eve.answer(&bot_b, "已接手处理").await;
    assert!(order.text().contains("确认执行危险命令？"));
    assert!(!order.text().contains("SECRET-PATH-/root/key"));
    assert!(!order.text().contains("/root/key"));

    // Old run is stopped with reason=transferred and old Bot's slot is paused.
    let (state, reason): (String, Option<String>) =
        sqlx::query_as("SELECT state, reason FROM runs WHERE id = $1").bind(&run_id).fetch_one(&world.db).await.unwrap();
    assert_eq!(state, "stopped");
    assert_eq!(reason.as_deref(), Some("transferred"));
    let paused: bool = sqlx::query_scalar("SELECT paused FROM chat_bots WHERE chat_id = $1 AND bot_id = $2")
        .bind(&group_id)
        .bind(&bot_a)
        .fetch_one(&world.db)
        .await
        .unwrap();
    assert!(paused);

    // Late answer by Boss fails cleanly with 409.
    boss.refused("POST", &format!("/runs/{run_id}/answers/1"), json!(Answer::Option("yes".into())), 409).await;

    // When Boss's computer reconnects and reports about the old run, gateway tells it to forget.
    pc_boss.connect(0).await;
    pc_boss.say(&run_id, 0, "迟到的输出");
    pc_boss.forgets(&run_id).await;
}

#[tokio::test]
async fn b12_switch_account_computer_or_directory_carries_context() {
    let world = World::start().await;
    let boss = world.boss().await;
    let pc1 = RichComputer::plug_in(&boss, 0, "pc-one").await;
    let pc2 = RichComputer::plug_in(&boss, 1, "pc-two").await;

    let (bot_id, chat_id) = make_bot(&boss, &pc1.id, "acctmock", "迁移", json!({"account": "acct-a", "directory": "/proj/one"})).await;

    // Turn 1 on pc1 / acct-a / /proj/one.
    boss.say(&chat_id, "第一条对话").await;
    let (_, s1, t1) = pc1.answer(&bot_id, "好的，已记住甲").await;
    assert_eq!(t1, "第一条对话");
    assert_eq!(s1.account.as_deref(), Some("acct-a"));

    // Switch ACCOUNT -> acct-b (must renew session, clear native_id, carry previous conversation).
    boss.patch(&format!("/bots/{bot_id}"), json!({"account": "acct-b"})).await;
    boss.say(&chat_id, "切账户后继续").await;
    let (_, s2, t2) = pc1.answer(&bot_id, "收到，在乙账户继续").await;
    assert_ne!(s2.session_id, s1.session_id);
    assert!(s2.native_id.is_none());
    assert_eq!(s2.account.as_deref(), Some("acct-b"));
    assert!(t2.contains("第一条对话") && t2.contains("好的，已记住甲"));
    assert_eq!(t2.matches("切账户后继续").count(), 1, "current message must not be duplicated");

    // Next turn in s2 does NOT duplicate the carried history.
    boss.say(&chat_id, "第三条").await;
    let (_, s2_next, t3) = pc1.answer(&bot_id, "明白").await;
    assert_eq!(s2_next.session_id, s2.session_id);
    assert_eq!(t3, "第三条");

    // Switch DIRECTORY -> /proj/two.
    boss.patch(&format!("/bots/{bot_id}"), json!({"directory": "/proj/two"})).await;
    boss.say(&chat_id, "切目录后继续").await;
    let (_, s3, t4) = pc1.answer(&bot_id, "已在新目录继续").await;
    assert_ne!(s3.session_id, s2.session_id);
    assert!(s3.native_id.is_none());
    assert!(t4.contains("好的，已记住甲") && t4.contains("切账户后继续"));

    // Switch COMPUTER -> pc2.
    boss.patch(&format!("/bots/{bot_id}"), json!({"machine_id": pc2.id, "directory": "/proj/two", "account": "acct-a"})).await;
    boss.say(&chat_id, "切电脑后继续").await;
    let (_, s4, t5) = pc2.answer(&bot_id, "已在pc2继续").await;
    assert_ne!(s4.session_id, s3.session_id);
    assert!(s4.native_id.is_none());
    assert!(t5.contains("切目录后继续"));

    // Three new contexts that go on from the one before; the chat says nothing about it.
    let on: i64 = sqlx::query_scalar("SELECT count(*) FROM sessions WHERE chat_id = $1 AND carry_from IS NOT NULL")
        .bind(&chat_id)
        .fetch_one(&world.db)
        .await
        .unwrap();
    let lines: i64 = sqlx::query_scalar("SELECT count(*) FROM messages WHERE chat_id = $1 AND sender_kind = 'system'")
        .bind(&chat_id)
        .fetch_one(&world.db)
        .await
        .unwrap();
    assert_eq!((on, lines), (3, 0));

    // 60,000 char cap on carried context.
    let big_a = "甲".repeat(35_000);
    let big_b = "乙".repeat(35_000);
    boss.say(&chat_id, &big_a).await;
    pc2.answer(&bot_id, "收到了甲").await;
    boss.say(&chat_id, &big_b).await;
    pc2.answer(&bot_id, "收到了乙").await;
    boss.patch(&format!("/bots/{bot_id}"), json!({"directory": "/proj/three"})).await;
    boss.say(&chat_id, "总结一下").await;
    let (_, s5, t_big) = pc2.answer(&bot_id, "好的").await;
    assert_ne!(s5.session_id, s4.session_id);
    assert!(t_big.chars().count() <= 60_500, "carried context exceeded 60k cap: {}", t_big.chars().count());
    assert!(t_big.contains("收到了乙"), "most recent tail must be preserved");
    assert!(!t_big.contains(&big_a), "older overflowing message should be dropped");

    // Chat history itself stays completely intact.
    let stored_len: i32 =
        sqlx::query_scalar("SELECT char_length(parts->0->>'text') FROM messages WHERE chat_id = $1 AND parts->0->>'text' LIKE '甲甲甲%'")
            .bind(&chat_id)
            .fetch_one(&world.db)
            .await
            .unwrap();
    assert_eq!(stored_len, 35_000);

    // Unaccepted imported sessions.carry is preserved across elsewhere renewal without duplication.
    let (bot_imp, chat_imp) = make_bot(&boss, &pc1.id, "acctmock", "导入", json!({"directory": "/imp/a"})).await;
    let old_sid: String = sqlx::query_scalar("SELECT session_id FROM chat_bots WHERE chat_id = $1 AND bot_id = $2")
        .bind(&chat_imp)
        .bind(&bot_imp)
        .fetch_one(&world.db)
        .await
        .unwrap();
    sqlx::query("UPDATE sessions SET place = $2, carry = $3 WHERE id = $1")
        .bind(&old_sid)
        .bind(json!({"place": {"kind": "directory", "path": "/imp/old"}, "worktree": null}))
        .bind("（导入的历史：暗号7788）\n")
        .execute(&world.db)
        .await
        .unwrap();
    boss.say(&chat_imp, "继续导入").await;
    let (_, s_imp, t_imp) = pc1.answer(&bot_imp, "已收到暗号").await;
    assert_ne!(s_imp.session_id, old_sid);
    assert_eq!(t_imp.matches("暗号7788").count(), 1);
    boss.say(&chat_imp, "下一句").await;
    let (_, _, t_imp2) = pc1.answer(&bot_imp, "好").await;
    assert!(!t_imp2.contains("暗号7788"));
}
