use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
    time::Duration,
};

use fan_protocol::{
    Accepted, ApiAccess, Awake, Body, Choice, Given, Harness, Held as Has, Input, PROTOCOL, Part, Permission, Report, RunState, Secrets,
    Spec, ToGateway, ToHost,
};
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tokio::{sync::mpsc, task::JoinHandle};
use tokio_tungstenite::{
    connect_async,
    tungstenite::{Message, client::IntoClientRequest},
};

use crate::{Page, World, locked, random, until};

#[derive(Debug, Clone)]
pub struct Order {
    pub spec: Spec,
    pub inputs: Vec<Input>,
    pub answers: Vec<Given>,
    pub stop: bool,
    pub secrets: Secrets,
    pub api: Option<ApiAccess>,
}
impl Order {
    pub fn text(&self) -> String {
        self.inputs.iter().map(|i| i.text.as_str()).collect::<Vec<_>>().join("\n---\n")
    }
}

#[derive(Default)]
struct Held {
    orders: BTreeMap<String, Order>,
    /// The last report of each run, sent again until it is confirmed.
    reports: BTreeMap<String, Report>,
    confirmed: BTreeMap<String, i64>,
    forgotten: Vec<String>,
    asked: Vec<(String, Value)>,
    removed: bool,
    /// Which computer the gateway says it is.
    me: Option<String>,
    /// When it is to be kept from going to sleep.
    awake: Option<Awake>,
    beats: usize,
    connected: bool,
}

/// A computer whose Bots do what the test says. Its Harnesses: "mock"; "steers", which takes messages while it works;
/// "open", which cannot be kept inside folders; and "rooms", which only a room can keep in.
pub struct Computer {
    pub id: String,
    world: Arc<World>,
    secret: String,
    journal: String,
    held: Arc<Mutex<Held>>,
    out: Mutex<Option<mpsc::UnboundedSender<ToGateway>>>,
    link: Mutex<Option<JoinHandle<()>>>,
}

impl Drop for Computer {
    fn drop(&mut self) {
        self.unplug();
    }
}

fn harness(id: &str) -> Harness {
    let choice = |id: &str| Choice { id: id.into(), name: id.to_uppercase(), group: String::new() };
    Harness {
        id: id.into(),
        name: id.into(),
        version: "1".into(),
        state: "ready".into(),
        note: String::new(),
        models: vec![choice("small"), choice("big")],
        model: Some("small".into()),
        efforts: vec![choice("low"), choice("high")],
        effort: None,
        permissions: vec![Permission::Read, Permission::Ask, Permission::Edits, Permission::Full],
        steer: id == "steers",
        ranges: id != "open" && id != "rooms",
        rooms: id == "rooms",
        shortens: id == "shortens",
        apis: if id == "open" { vec![] } else { vec!["openai".into()] },
        ..Harness::default()
    }
}

fn line(message: &ToGateway) -> Message {
    Message::text(serde_json::to_string(message).expect("json"))
}

async fn serve(url: String, secret: String, hello: ToGateway, held: Arc<Mutex<Held>>, mut out: mpsc::UnboundedReceiver<ToGateway>) {
    let mut request = url.into_client_request().expect("url");
    request.headers_mut().insert("authorization", format!("Bearer {secret}").parse().expect("header"));
    let Ok((mut socket, _)) = connect_async(request).await else { return };
    if socket.send(line(&hello)).await.is_err() {
        return;
    }
    let again: Vec<Report> = {
        let mut held = locked(&held);
        held.connected = true;
        held.reports.values().cloned().collect()
    };
    for report in again {
        let _ = socket.send(line(&ToGateway::Report(report))).await;
    }
    let mut beat = tokio::time::interval(Duration::from_secs(5));
    loop {
        let sending = tokio::select! {
            _ = beat.tick() => ToGateway::Beat,
            Some(message) = out.recv() => message,
            message = socket.next() => {
                let Some(Ok(Message::Text(text))) = message else { break };
                let order = serde_json::from_str(&text).expect("a known order");
                match take(&mut locked(&held), order) {
                    Some(reply) => reply,
                    None => continue,
                }
            }
        };
        if socket.send(line(&sending)).await.is_err() {
            break;
        }
    }
    locked(&held).connected = false;
}

fn take(held: &mut Held, order: ToHost) -> Option<ToGateway> {
    match order {
        ToHost::Run { run_id, spec, inputs, answers, stop, secrets, api, .. } => {
            held.orders.insert(run_id, Order { spec: *spec, inputs, answers, stop, secrets, api });
        }
        ToHost::Got { run_id, ver } => {
            held.confirmed.insert(run_id, ver);
        }
        ToHost::Forget { run_id } => {
            held.orders.remove(&run_id);
            held.reports.remove(&run_id);
            held.forgotten.push(run_id);
        }
        ToHost::Ask { id, op, args, .. } => {
            held.asked.push((op.clone(), args.clone()));
            let result = match op.as_str() {
                "history.read" => json!({"items": [{"who": "user", "text": "图标用蓝色"}, {"who": "agent", "text": "好，用蓝色"}]}),
                _ => json!({"op": op, "args": args, "branch": {"name": "x"}}),
            };
            return Some(ToGateway::Reply { id, result, error: None });
        }
        ToHost::Beat => held.beats += 1,
        ToHost::Removed => held.removed = true,
        ToHost::You { machine_id, awake } => (held.me, held.awake) = (Some(machine_id), Some(awake)),
    }
    None
}

impl Computer {
    /// Paired with `owner` and connected to gateway `i`.
    pub async fn plug_in(owner: &Page, i: usize) -> Self {
        Self::plug_in_as(owner, i, None).await
    }
    /// In the place of a computer that was paired before.
    pub async fn plug_in_as(owner: &Page, i: usize, machine_id: Option<&str>) -> Self {
        let world = owner.world.clone();
        let secret = format!("computer-{:x}{:x}", random(), random());
        let hash: String = Sha256::digest(secret.as_bytes()).iter().map(|b| format!("{b:02x}")).collect();
        let body = json!({"credential_hash": hash, "name": "书房电脑", "platform": "test"});
        let r = reqwest::Client::new()
            .post(format!("{}/api/machine/pair", world.url(i)))
            .header("x-fan-client", "host/1")
            .json(&body)
            .send()
            .await
            .expect("pair");
        let code = r.json::<Value>().await.expect("json")["code"].as_str().expect("code").to_owned();
        assert_eq!(owner.get(&format!("/pairings/{code}")).await["name"], "书房电脑");
        let id = owner.post(&format!("/pairings/{code}"), json!({"machine_id": machine_id})).await["id"].as_str().expect("id").to_owned();
        owner.refused("POST", &format!("/pairings/{code}"), json!({}), 404).await;
        let journal = format!("{:x}", random());
        let computer = Self { id, world, secret, journal, held: Arc::default(), out: Mutex::default(), link: Mutex::default() };
        computer.connect(i).await;
        computer.shown_online(owner, true).await;
        computer
    }
    /// Fetches something from the gateway, and says only whether it may.
    pub async fn fetch(&self, path: &str) -> u16 {
        let r = reqwest::Client::new()
            .get(format!("{}/api/machine/{path}", self.world.url(0)))
            .header("x-fan-client", "host/1")
            .bearer_auth(&self.secret);
        r.send().await.expect("an answer").status().as_u16()
    }
    /// A Bot uses one of fan's tools while it works on this.
    pub async fn tool(&self, order: &Order, name: &str, args: Value) -> Result<String, String> {
        self.tell(&order.spec.session_id, &format!("tools/{name}"), &args).await
    }
    /// The same for what the program on the computer says about one conversation.
    pub async fn tell(&self, session_id: &str, what: &str, args: &Value) -> Result<String, String> {
        let hash: String = Sha256::digest(self.secret.as_bytes()).iter().map(|b| format!("{b:02x}")).collect();
        let key = format!("{session_id}.{}", fan_protocol::tools_token(&hash, session_id));
        let r = reqwest::Client::new()
            .post(format!("{}/api/machine/{what}", self.world.url(0)))
            .header("x-fan-client", "host/1")
            .bearer_auth(key)
            .json(args);
        let r = r.send().await.expect("an answer");
        let (fine, said) = (r.status().is_success(), r.text().await.expect("text"));
        if fine { Ok(said) } else { Err(said) }
    }
    pub async fn shown_online(&self, page: &Page, online: bool) {
        page.until("the state of the computer", |s| s.machines.get(&self.id).filter(|m| m["online"] == online).map(drop)).await;
    }

    pub fn dial(&self, i: usize) {
        self.unplug();
        let runs = {
            let held = locked(&self.held);
            held.orders.keys().map(|id| Has { run_id: id.clone(), ver: held.reports.get(id).map_or(0, |r| r.ver) }).collect()
        };
        let harnesses = ["mock", "steers", "rooms", "open", "shortens"].map(harness).to_vec();
        let hello = ToGateway::Hello {
            protocol: PROTOCOL,
            version: "1".into(),
            journal_id: self.journal.clone(),
            platform: "test".into(),
            harnesses,
            runs,
            build: String::new(),
            files: Default::default(),
            update: None,
            device: None,
            screen: false,
        };
        let url = format!("ws://127.0.0.1:{}/api/machine/link", self.world.ports[i]);
        let (out, messages) = mpsc::unbounded_channel();
        *locked(&self.out) = Some(out);
        *locked(&self.link) = Some(tokio::spawn(serve(url, self.secret.clone(), hello, self.held.clone(), messages)));
    }
    pub async fn connect(&self, i: usize) {
        self.dial(i);
        until("the computer to connect", 10, || self.connected().then_some(())).await;
    }
    pub fn unplug(&self) {
        if let Some(task) = locked(&self.link).take() {
            task.abort();
        }
        locked(&self.held).connected = false;
    }
    /// The program starts over without its notes.
    pub fn lose_everything(&mut self) {
        self.unplug();
        self.journal = format!("{:x}", random());
        *locked(&self.held) = Held::default();
    }
    pub fn connected(&self) -> bool {
        locked(&self.held).connected
    }
    /// An idle computer still hears something, or it would take the line for dead.
    pub async fn hears_a_beat(&self) {
        until("an answer to a beat", 10, || (locked(&self.held).beats > 0).then_some(())).await;
    }
    pub fn awake(&self) -> Option<Awake> {
        locked(&self.held).awake
    }
    pub async fn is_told(&self, awake: Awake) {
        until("when to stay awake", 5, || (self.awake() == Some(awake)).then_some(())).await;
    }
    pub fn removed(&self) -> bool {
        locked(&self.held).removed
    }
    pub fn asked(&self) -> Vec<(String, Value)> {
        locked(&self.held).asked.clone()
    }
    pub fn order(&self, run: &str) -> Option<Order> {
        locked(&self.held).orders.get(run).cloned()
    }

    /// The next run of this Bot nothing was reported about yet.
    pub async fn work_for(&self, bot: &str) -> (String, Order) {
        let (id, order) = until("work for a Bot", 10, || self.new_work(bot)).await;
        self.report(&id, RunState::Starting, |_| {});
        (id, order)
    }
    pub fn new_work(&self, bot: &str) -> Option<(String, Order)> {
        let held = locked(&self.held);
        let new = |id: &String| !held.reports.contains_key(id);
        held.orders.iter().find(|(id, o)| o.spec.bot_id == bot && new(id)).map(|(id, o)| (id.clone(), o.clone()))
    }
    pub async fn nothing_for(&self, bot: &str) {
        tokio::time::sleep(Duration::from_millis(250)).await;
        assert!(self.new_work(bot).is_none(), "unexpected work: {:?}", self.new_work(bot));
    }

    /// Say how a run is.
    pub fn report(&self, run: &str, state: RunState, change: impl FnOnce(&mut Report)) {
        let mut held = locked(&self.held);
        let mut report = held.reports.get(run).cloned().unwrap_or_else(|| Report {
            run_id: run.into(),
            ver: 0,
            state,
            reason: None,
            detail: None,
            native_id: Some(format!("native-{run}")),
            accepted: vec![],
            parts: vec![],
            usage: None,
            branch: None,
            shared: None,
            inventory: None,
            title: None,
            model: None,
            made: None,
        });
        (report.ver, report.state) = (report.ver + 1, state);
        change(&mut report);
        held.reports.insert(run.into(), report.clone());
        if let Some(out) = &*locked(&self.out) {
            let _ = out.send(ToGateway::Report(report));
        }
    }
    pub fn part(&self, run: &str, pos: i64, state: RunState, body: Body) {
        self.report(run, state, |r| {
            let ver = r.ver;
            r.parts.retain(|p| p.pos != pos);
            r.parts.push(Part { pos, ver, body });
        });
    }
    /// The model has read everything it was given so far; what follows from `pos` on is the reply to what is new.
    pub fn accept(&self, run: &str, pos: i64) {
        let inputs = self.order(run).map(|o| o.inputs).unwrap_or_default();
        self.report(run, RunState::Running, |r| {
            for input in inputs {
                if !r.accepted.iter().any(|a| a.id == input.id) {
                    r.accepted.push(Accepted { id: input.id, pos });
                }
            }
        });
    }
    pub fn say(&self, run: &str, pos: i64, text: &str) {
        self.part(run, pos, RunState::Running, Body::Text { text: text.into() });
    }
    pub fn end(&self, run: &str, state: RunState) {
        self.report(run, state, |_| {});
    }
    /// The whole of an ordinary run.
    pub async fn answer(&self, bot: &str, text: &str) -> Order {
        let (run, order) = self.work_for(bot).await;
        self.accept(&run, 0);
        self.say(&run, 0, text);
        self.end(&run, RunState::Done);
        order
    }
    pub async fn stopped(&self, run: &str) {
        until("the order to stop", 10, || self.order(run).filter(|o| o.stop)).await;
    }
    pub async fn forgets(&self, run: &str) {
        until("the end to be stored", 10, || locked(&self.held).forgotten.iter().any(|r| r == run).then_some(())).await;
    }
}
