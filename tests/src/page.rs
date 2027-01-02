use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
    time::Duration,
};

use futures_util::StreamExt;
use serde_json::{Value, json};
use tokio::task::JoinHandle;

use crate::{World, locked, random, until};

type Rows = BTreeMap<String, Value>;

#[derive(Debug, Clone, Default)]
pub struct Chat {
    pub rev: i64,
    /// Title, owner, kind and last number.
    pub info: Value,
    pub members: Rows,
    pub people: Rows,
    pub bots: Rows,
    pub messages: BTreeMap<i64, Value>,
    pub group: Value,
    pub rounds: Rows,
    pub slots: Rows,
    pub runs: Rows,
    pub parts: BTreeMap<(String, i64), Value>,
    pub dues: Rows,
    pub placements: Rows,
    pub changes: Rows,
    pub drafts: Rows,
    pub proposals: Rows,
    pub offers: Rows,
    /// How many memories there are, and how many each run was given.
    pub memory: Value,
    pub uses: Rows,
}

impl Chat {
    /// Where a component is in the sidebar.
    pub fn placed(&self, name: &str) -> Option<&Value> {
        self.placements.values().find(|p| p["name"] == name && p["removed_at"].is_null())
    }
    pub fn texts(&self) -> Vec<String> {
        let parts = self.messages.values().flat_map(|m| m["parts"].as_array().into_iter().flatten());
        parts.filter(|p| p["kind"] == "text").map(|p| text(p, "text")).collect()
    }
    pub fn says(&self, what: &str) -> bool {
        self.texts().iter().any(|t| t == what)
    }
    /// The states of the runs of a Bot, oldest first.
    pub fn states(&self, bot: &str) -> Vec<String> {
        self.runs.values().filter(|r| r["bot_id"] == bot).map(|r| text(r, "state")).collect()
    }
    /// What must be true at every moment, not only in the end: the answer never vanishes when a run turns from working to done.
    fn check(&self) {
        for run in self.runs.values().filter(|r| r["state"] == "done") {
            let replies: Vec<&Value> = run["replies"].as_array().into_iter().flatten().collect();
            let shown: Vec<&Value> = self.messages.values().filter(|m| replies.iter().any(|r| r["message_id"] == m["id"])).collect();
            let first = replies.iter().filter_map(|r| r["from_pos"].as_i64()).min().unwrap_or(0);
            let said = self
                .parts
                .iter()
                .any(|((id, pos), p)| run["id"] == **id && *pos >= first && !text(p, "text").trim().is_empty() && p["kind"] == "text");
            let there = shown.iter().any(|m| m["recalled"] == true || m["parts"].as_array().is_some_and(|p| !p.is_empty()));
            assert!(!said || shown.len() < replies.len() || there, "run {} is done, but its answer is missing", run["id"]);
        }
    }
    /// Messages no run has taken, oldest first.
    pub fn waiting(&self, bot: &str) -> usize {
        self.dues.values().filter(|d| d["bot_id"] == bot && d["run_id"].is_null() && d["dropped"] != true).count()
    }
}

#[derive(Debug, Clone, Default)]
pub struct State {
    pub rev: i64,
    pub me: Value,
    pub contacts: Rows,
    pub requests: Rows,
    pub prefs: Rows,
    pub machines: Rows,
    pub bots: Rows,
    /// Computers of friends, and whom one's own are shared with.
    pub shared: Rows,
    pub given: Rows,
    pub memory: Value,
    pub abilities: Rows,
    pub packs: Rows,
    pub apis: Rows,
    pub chats: BTreeMap<String, Chat>,
    pub ready: bool,
    pub signed_out: bool,
}

fn text(row: &Value, name: &str) -> String {
    row[name].as_str().unwrap_or_default().to_owned()
}
fn put(into: &mut Rows, rows: &Value, key: impl Fn(&Value) -> String) {
    for row in rows.as_array().into_iter().flatten() {
        into.insert(key(row), row.clone());
    }
}

impl State {
    fn take(&mut self, news: Value) {
        let id = |r: &Value| text(r, "id");
        match news["type"].as_str().unwrap_or_default() {
            "user" => {
                if news["reset"] == true {
                    *self = Self { chats: std::mem::take(&mut self.chats), ready: self.ready, ..Self::default() };
                }
                self.rev = news["rev"].as_i64().expect("rev");
                if !news["me"].is_null() {
                    self.me = news["me"].clone();
                }
                put(&mut self.contacts, &news["contacts"], id);
                put(&mut self.requests, &news["requests"], id);
                put(&mut self.prefs, &news["prefs"], |r| text(r, "chat_id"));
                put(&mut self.machines, &news["machines"], id);
                put(&mut self.bots, &news["bots"], id);
                if !news["memory"].is_null() {
                    self.memory = news["memory"].clone();
                }
                put(&mut self.apis, &news["apis"], id);
                put(&mut self.shared, &news["shared_machines"], id);
                put(&mut self.given, &news["machine_shares"], |r| text(r, "machine_id") + &text(r, "user_id"));
                put(&mut self.abilities, &news["abilities"], id);
                put(&mut self.packs, &news["packs"], id);
                let prefs = &self.prefs;
                self.chats.retain(|id, _| prefs.get(id).is_none_or(|p| p["gone"] != true));
            }
            "chat" => {
                let chat = self.chats.entry(id(&news)).or_default();
                if news["reset"] == true {
                    *chat = Chat::default();
                }
                chat.rev = news["rev"].as_i64().expect("rev");
                chat.info = json!({"kind": news["kind"], "title": news["title"], "parent_id": news["parent_id"], "guest_until": news["guest_until"], "owner_id": news["owner_id"], "last_seq": news["last_seq"]});
                put(&mut chat.members, &news["members"], id);
                put(&mut chat.people, &news["people"], id);
                put(&mut chat.bots, &news["bots"], id);
                for m in news["messages"].as_array().into_iter().flatten() {
                    chat.messages.insert(m["seq"].as_i64().expect("seq"), m.clone());
                }
                if !news["group"].is_null() {
                    chat.group = news["group"].clone();
                }
                put(&mut chat.rounds, &news["rounds"], |r| text(r, "root_id"));
                put(&mut chat.slots, &news["slots"], |r| text(r, "bot_id"));
                put(&mut chat.runs, &news["runs"], id);
                for p in news["parts"].as_array().into_iter().flatten() {
                    chat.parts.insert((text(p, "run_id"), p["pos"].as_i64().expect("pos")), p["body"].clone());
                }
                put(&mut chat.dues, &news["dues"], |r| format!("{}:{}:{}", text(r, "message_id"), text(r, "bot_id"), r["turn"]));
                put(&mut chat.placements, &news["placements"], id);
                put(&mut chat.changes, &news["changes"], id);
                put(&mut chat.drafts, &news["drafts"], id);
                put(&mut chat.proposals, &news["proposals"], id);
                put(&mut chat.offers, &news["offers"], id);
                if !news["memory"].is_null() {
                    chat.memory = news["memory"].clone();
                }
                put(&mut chat.uses, &news["uses"], |r| text(r, "run_id"));
                chat.check();
            }
            "ready" => self.ready = true,
            "signed_out" => self.signed_out = true,
            other => panic!("unknown news {other}"),
        }
    }
}

/// A signed-in client. Dropping it closes the page.
pub struct Page {
    pub world: Arc<World>,
    pub i: usize,
    pub secret: String,
    pub http: reqwest::Client,
    state: Arc<Mutex<State>>,
    listening: Mutex<Option<JoinHandle<()>>>,
}

impl Drop for Page {
    fn drop(&mut self) {
        self.offline();
    }
}

async fn listen(http: reqwest::Client, url: String, state: Arc<Mutex<State>>) {
    while !locked(&state).signed_out {
        let have = {
            let s = locked(&state);
            let chats: serde_json::Map<String, Value> = s.chats.iter().map(|(id, c)| (id.clone(), json!(c.rev))).collect();
            json!({"user": s.rev, "chats": chats})
        };
        if let Ok(response) = http.post(&url).json(&have).send().await {
            if response.status() == 401 {
                locked(&state).signed_out = true;
            }
            let (mut body, mut rest) = (response.bytes_stream(), Vec::new());
            while let Some(Ok(bytes)) = body.next().await {
                rest.extend_from_slice(&bytes);
                while let Some(end) = rest.windows(2).position(|w| w == b"\n\n") {
                    let line: Vec<u8> = rest.drain(..end + 2).collect();
                    if let Some(data) = line.strip_prefix(b"data: ") {
                        locked(&state).take(serde_json::from_slice(data).expect("json"));
                    }
                }
            }
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

impl Page {
    pub async fn open(world: Arc<World>, i: usize, secret: String) -> Self {
        let headers = [("authorization", format!("Bearer {secret}")), ("x-fan-client", "ios/1".into())];
        let headers = headers.into_iter().map(|(k, v)| (k.parse().expect("name"), v.parse().expect("value"))).collect();
        let http = reqwest::Client::builder().default_headers(headers).build().expect("client");
        let page = Self { world, i, secret, http, state: Arc::default(), listening: Mutex::default() };
        page.online();
        page.until("the first news", |s| s.ready.then_some(())).await;
        page
    }
    pub fn online(&self) {
        let url = format!("{}/api/stream", self.world.url(self.i));
        *locked(&self.listening) = Some(tokio::spawn(listen(self.http.clone(), url, self.state.clone())));
    }
    pub fn offline(&self) {
        if let Some(task) = locked(&self.listening).take() {
            task.abort();
        }
    }

    pub fn state(&self) -> State {
        locked(&self.state).clone()
    }
    pub fn id(&self) -> String {
        text(&locked(&self.state).me, "id")
    }
    pub fn name(&self) -> String {
        text(&locked(&self.state).me, "username")
    }

    /// Wait until this page shows something.
    pub async fn until<T>(&self, what: &str, check: impl Fn(&State) -> Option<T>) -> T {
        let what = format!("{what} (page of {})", self.name());
        until(&what, 15, || check(&locked(&self.state))).await
    }
    pub async fn until_chat<T>(&self, chat: &str, what: &str, check: impl Fn(&Chat) -> Option<T>) -> T {
        self.until(what, |s| s.chats.get(chat).and_then(&check)).await
    }
    pub async fn sees(&self, chat: &str, said: &str) {
        self.until_chat(chat, said, |c| c.says(said).then_some(())).await;
    }
    /// The states of all runs of a Bot in a chat, oldest first.
    pub async fn runs(&self, chat: &str, bot: &str, states: &[&str]) {
        self.until_chat(chat, &format!("runs {states:?}"), |c| (c.states(bot) == states).then_some(())).await;
    }
    /// The private chat with this person or Bot.
    pub async fn chat_with(&self, other: &str) -> String {
        let of = |s: &State| {
            s.chats
                .iter()
                .find(|(_, c)| c.info["kind"] == "direct" && c.info["parent_id"].is_null() && c.members.contains_key(other))
                .map(|(id, _)| id.clone())
        };
        self.until("a chat", of).await
    }

    pub async fn send(&self, method: &str, path: &str, body: Value) -> Result<(u16, Value), reqwest::Error> {
        let url = format!("{}/api{path}", self.world.url(self.i));
        let request = self.http.request(method.parse().expect("method"), url).timeout(Duration::from_secs(40));
        let request = if method == "GET" { request } else { request.json(&body) };
        let response = request.send().await?;
        Ok((response.status().as_u16(), response.json().await.unwrap_or_default()))
    }
    pub async fn call(&self, method: &str, path: &str, body: Value) -> Value {
        let (status, answer) = self.send(method, path, body).await.expect(path);
        assert_eq!(status, 200, "{method} {path}: {answer}");
        answer
    }
    /// It is refused; returns the code.
    pub async fn refused(&self, method: &str, path: &str, body: Value, status: u16) -> String {
        let (got, answer) = self.send(method, path, body).await.expect(path);
        assert_eq!(got, status, "{method} {path}: {answer}");
        text(&answer, "code")
    }
    pub async fn get(&self, path: &str) -> Value {
        self.call("GET", path, Value::Null).await
    }
    /// What comes, whatever it is.
    pub async fn download(&self, path: &str) -> (u16, Vec<u8>) {
        let url = format!("{}/api{path}", self.world.url(self.i));
        let response = self.http.get(url).timeout(Duration::from_secs(60)).send().await.expect(path);
        (response.status().as_u16(), response.bytes().await.expect(path).to_vec())
    }
    pub async fn post(&self, path: &str, body: Value) -> Value {
        self.call("POST", path, body).await
    }
    pub async fn put(&self, path: &str, body: Value) -> Value {
        self.call("PUT", path, body).await
    }
    pub async fn patch(&self, path: &str, body: Value) -> Value {
        self.call("PATCH", path, body).await
    }
    pub async fn delete(&self, path: &str) -> Value {
        self.call("DELETE", path, json!({})).await
    }

    /// Returns the id of the message.
    pub async fn say(&self, chat: &str, what: &str) -> String {
        self.say_with(chat, what, json!({})).await
    }
    pub async fn say_with(&self, chat: &str, what: &str, more: Value) -> String {
        text(&self.post(&format!("/chats/{chat}/messages"), words(what, more)).await, "id")
    }
    /// From now on this Bot of mine talks to my friends in my place.
    pub async fn has_assistant(&self, bot: &str) {
        self.call("PUT", "/me/assistant", json!({"enabled": true, "bot_id": bot, "friends": null, "status": ""})).await;
    }
    pub async fn cannot_say(&self, chat: &str, status: u16) -> String {
        self.refused("POST", &format!("/chats/{chat}/messages"), words("?", json!({})), status).await
    }
}

fn words(what: &str, more: Value) -> Value {
    let mut body = json!({"client_id": format!("{:x}", random()), "text": what});
    body.as_object_mut().expect("object").extend(more.as_object().expect("object").clone());
    body
}
