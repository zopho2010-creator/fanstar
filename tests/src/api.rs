use std::{
    collections::VecDeque,
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering::SeqCst},
    },
    time::Duration,
};

use serde_json::{Value, json};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    sync::Notify,
    task::JoinHandle,
};

use crate::{locked, random, until};

/// What the next request gets. Without one it hears its own question again: "答：" and what the person said last.
#[derive(Debug, Clone)]
pub enum Reply {
    Say(String),
    /// Begins like this and goes on with "完" when the test lets it.
    Hold(String),
    /// Begins like this, then the connection breaks.
    Break(String),
    Refuse(u16, Value),
    /// Refuses once and says how many seconds to wait.
    Wait(u64),
    Redirect(String),
    /// Calls a tool with these arguments, as text.
    Use(&'static str, String),
}

#[derive(Debug, Clone)]
pub struct Asked {
    pub path: String,
    pub key: String,
    pub body: Value,
}
impl Asked {
    /// All messages as text, one per line.
    pub fn text(&self) -> String {
        self.body["messages"].to_string()
    }
}

#[derive(Default)]
struct Held {
    next: Mutex<VecDeque<Reply>>,
    asked: Mutex<Vec<Asked>>,
    heard: Mutex<Vec<bool>>,
    go: Notify,
    /// So many answers were given up by whoever asked.
    left: AtomicUsize,
}

/// A model service that speaks both protocols. Its models: "big"; "tiny" with little room; "short", which refuses long
/// conversations without saying so before; and "blind", which takes no pictures. As some real ones it refuses
/// a tool that says nothing where the names of what it requires belong.
pub struct FakeApi {
    pub key: String,
    pub port: u16,
    held: Arc<Held>,
    serving: JoinHandle<()>,
}
impl Drop for FakeApi {
    fn drop(&mut self) {
        self.serving.abort();
    }
}

impl FakeApi {
    pub async fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("a port");
        let (key, port) = (format!("fake-{:x}{:x}", random(), random()), listener.local_addr().expect("address").port());
        let held = Arc::<Held>::default();
        let serving = tokio::spawn({
            let (held, key) = (held.clone(), key.clone());
            async move {
                while let Ok((socket, _)) = listener.accept().await {
                    let (held, key) = (held.clone(), key.clone());
                    tokio::spawn(async move { drop(serve(socket, &held, &key).await) });
                }
            }
        });
        Self { key, port, held, serving }
    }
    pub fn url(&self) -> String {
        format!("http://127.0.0.1:{}", self.port)
    }
    /// What an owner enters.
    pub fn draft(&self, protocol: &str) -> Value {
        json!({"name": "测试服务", "protocol": protocol, "base_url": self.url(), "key": self.key})
    }
    pub fn next(&self, replies: impl IntoIterator<Item = Reply>) {
        locked(&self.held.next).extend(replies);
    }
    pub fn go(&self) {
        self.held.go.notify_waiters();
    }
    /// The requests for an answer, oldest first.
    pub fn asked(&self) -> Vec<Asked> {
        locked(&self.held.asked).clone()
    }
    /// The recordings it wrote down: whether each came as it should. What is said is always the same, except in "silence".
    pub fn heard(&self) -> Vec<bool> {
        locked(&self.held.heard).clone()
    }
    pub async fn is_asked(&self, times: usize) -> Asked {
        until("a request to the model", 15, || locked(&self.held.asked).get(times - 1).cloned()).await
    }
    pub async fn is_left(&self, times: usize) {
        until("the request to be given up", 10, || (self.held.left.load(SeqCst) >= times).then_some(())).await;
    }
}

async fn read(socket: &mut TcpStream) -> std::io::Result<Option<(String, String, Vec<u8>)>> {
    let mut all = Vec::new();
    let mut some = [0; 8192];
    loop {
        let n = socket.read(&mut some).await?;
        if n == 0 {
            return Ok(None);
        }
        all.extend_from_slice(&some[..n]);
        let Some(end) = all.windows(4).position(|w| w == b"\r\n\r\n") else { continue };
        let head = String::from_utf8_lossy(&all[..end]).into_owned();
        let value = |name: &str| {
            head.lines().filter_map(|l| l.split_once(": ")).find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.to_owned())
        };
        let length: usize = value("content-length").and_then(|v| v.parse().ok()).unwrap_or(0);
        while all.len() < end + 4 + length {
            let n = socket.read(&mut some).await?;
            if n == 0 {
                return Ok(None);
            }
            all.extend_from_slice(&some[..n]);
        }
        let path = head.split(' ').nth(1).unwrap_or_default().to_owned();
        let key = value("x-api-key").or(value("authorization").map(|v| v.trim_start_matches("Bearer ").to_owned())).unwrap_or_default();
        return Ok(Some((path, key, all[end + 4..].to_vec())));
    }
}
async fn give(socket: &mut TcpStream, status: u16, more: &str, body: &Value) -> std::io::Result<()> {
    let body = body.to_string();
    let head = format!(
        "HTTP/1.1 {status} X\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n{more}\r\n",
        body.len()
    );
    socket.write_all(format!("{head}{body}").as_bytes()).await?;
    socket.shutdown().await
}
/// One piece of a chunked answer.
async fn piece(socket: &mut TcpStream, data: &str) -> std::io::Result<()> {
    socket.write_all(format!("{:x}\r\n{data}\r\n", data.len()).as_bytes()).await?;
    socket.flush().await
}

async fn serve(mut socket: TcpStream, held: &Held, right: &str) -> std::io::Result<()> {
    let Some((path, key, body)) = read(&mut socket).await? else { return Ok(()) };
    if key != right {
        return give(&mut socket, 401, "", &json!({"error": {"message": format!("Incorrect API key provided: {key}")}})).await;
    }
    if path == "/v1/audio/transcriptions" {
        let has = |what: &str| body.windows(what.len()).any(|w| w == what.as_bytes());
        if has("filename=\"voice.wav\"") {
            // Tried out with silence: "whisper" writes down nothing, "picky" wants to hear something, others are not there.
            return match (has("whisper"), has("picky")) {
                (true, _) => give(&mut socket, 200, "", &json!({"text": ""})).await,
                (_, true) => give(&mut socket, 400, "", &json!({"message": "no speech found"})).await,
                _ => give(&mut socket, 400, "", &json!({"message": "Model does not exist"})).await,
            };
        }
        locked(&held.heard).push(has("filename=\"voice.webm\"") && has("audio/webm") && has("whisper"));
        let said = if has("silence") { "" } else { " 帮我看看登录页 " };
        return give(&mut socket, 200, "", &json!({"text": said})).await;
    }
    let answers = path.ends_with("/chat/completions") || path.ends_with("/messages");
    if !path.starts_with("/v1/") || !answers {
        let found = match path.split('?').next().unwrap_or_default() {
            "/v1/models" => json!({"data": [{"id": "big"}, {"id": "tiny", "context_length": 4000}, {"id": "short"}, {"id": "blind"}]}),
            "/user/balance" => json!({"is_available": true, "balance_infos": [{"currency": "CNY", "total_balance": "12.50"}]}),
            "/my/money" => json!({"data": {"rest": [7.25]}}),
            _ => return give(&mut socket, 404, "", &json!({"error": {"message": "not found"}})).await,
        };
        return give(&mut socket, 200, "", &found).await;
    }
    let body: Value = serde_json::from_slice(&body).unwrap_or_default();
    locked(&held.asked).push(Asked { path: path.clone(), key, body: body.clone() });
    let (model, text) = (body["model"].as_str().unwrap_or_default(), body["messages"].to_string());
    if model == "blind" && (text.contains("image_url") || text.contains("\"image\"")) {
        return give(&mut socket, 400, "", &json!({"error": {"message": "this model does not support image input"}})).await;
    }
    if body["tools"].to_string().contains("\"required\":null") {
        let why = "Invalid schema for function 'x': at '/required': null is not of type \"array\"";
        return give(&mut socket, 400, "", &json!({"error": {"message": why}})).await;
    }
    if model == "short" && text.chars().count() > 3000 {
        return give(&mut socket, 400, "", &json!({"error": {"message": "This model's maximum context length is 3000 letters"}})).await;
    }
    let last = body["messages"].as_array().and_then(|m| m.iter().rfind(|m| m["role"] == "user")).cloned().unwrap_or_default();
    let said = last["content"]
        .as_str()
        .or(last["content"].as_array().and_then(|c| c.iter().find_map(|p| p["text"].as_str())))
        .unwrap_or_default()
        .to_owned();
    let echo = Reply::Say(format!("答：{}", said.split_once("）\n").map_or(said.as_str(), |(_, rest)| rest)));
    let next = locked(&held.next).pop_front().unwrap_or(echo);
    match &next {
        Reply::Refuse(status, body) => return give(&mut socket, *status, "", body).await,
        Reply::Wait(seconds) => {
            return give(&mut socket, 429, &format!("retry-after: {seconds}\r\n"), &json!({"error": {"message": "slow down"}})).await;
        }
        Reply::Redirect(to) => return give(&mut socket, 307, &format!("location: {to}\r\n"), &json!({})).await,
        _ => {}
    }
    let head = "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\ntransfer-encoding: chunked\r\nconnection: close\r\n\r\n";
    socket.write_all(head.as_bytes()).await?;
    let openai = path.ends_with("/chat/completions");
    let event = |v: Value| {
        if openai { format!("data: {v}\n\n") } else { format!("event: {}\ndata: {v}\n\n", v["type"].as_str().unwrap_or_default()) }
    };
    let word = |text: &str| {
        event(if openai {
            json!({"choices": [{"index": 0, "delta": {"content": text}}]})
        } else {
            json!({"type": "content_block_delta", "index": 0, "delta": {"type": "text_delta", "text": text}})
        })
    };
    if !openai {
        let usage = json!({"input_tokens": 10, "cache_read_input_tokens": 90, "output_tokens": 1});
        piece(&mut socket, &event(json!({"type": "message_start", "message": {"usage": usage}}))).await?;
        if !matches!(next, Reply::Use(..)) {
            piece(&mut socket, &event(json!({"type": "content_block_start", "index": 0, "content_block": {"type": "text", "text": ""}})))
                .await?;
        }
    }
    let mut why = if openai { "stop" } else { "end_turn" };
    match &next {
        Reply::Say(text) => {
            // In two pieces, cut anywhere.
            let half = text.floor_char_boundary(text.len() / 2);
            piece(&mut socket, &word(&text[..half])).await?;
            piece(&mut socket, &word(&text[half..])).await?;
        }
        Reply::Break(text) => {
            piece(&mut socket, &word(text)).await?;
            tokio::time::sleep(Duration::from_millis(50)).await;
            return Ok(());
        }
        Reply::Hold(text) => {
            piece(&mut socket, &word(text)).await?;
            let mut none = [0; 1];
            tokio::select! {
                () = held.go.notified() => piece(&mut socket, &word("完")).await?,
                _ = socket.read(&mut none) => {
                    held.left.fetch_add(1, SeqCst);
                    return Ok(());
                }
            }
        }
        Reply::Use(name, args) if openai => {
            why = "tool_calls";
            let half = args.floor_char_boundary(args.len() / 2);
            for call in [
                json!({"index": 0, "id": "call_a", "type": "function", "function": {"name": name, "arguments": ""}}),
                json!({"index": 0, "function": {"arguments": &args[..half]}}),
                json!({"index": 0, "function": {"arguments": &args[half..]}}),
            ] {
                piece(&mut socket, &event(json!({"choices": [{"index": 0, "delta": {"tool_calls": [call]}}]}))).await?;
            }
        }
        Reply::Use(name, args) => {
            why = "tool_use";
            piece(&mut socket, &event(json!({"type": "content_block_start", "index": 0, "content_block": {"type": "tool_use", "id": "call_a", "name": name, "input": {}}}))).await?;
            piece(
                &mut socket,
                &event(json!({"type": "content_block_delta", "index": 0, "delta": {"type": "input_json_delta", "partial_json": args}})),
            )
            .await?;
        }
        _ => {}
    }
    let end = if openai {
        event(json!({"choices": [{"index": 0, "delta": {}, "finish_reason": why}]}))
            + &event(
                json!({"choices": [], "usage": {"prompt_tokens": 100, "completion_tokens": 5, "prompt_tokens_details": {"cached_tokens": 90}}}),
            )
            + "data: [DONE]\n\n"
    } else {
        event(json!({"type": "message_delta", "delta": {"stop_reason": why}, "usage": {"output_tokens": 5}}))
            + &event(json!({"type": "message_stop"}))
    };
    piece(&mut socket, &end).await?;
    socket.write_all(b"0\r\n\r\n").await?;
    socket.shutdown().await
}
