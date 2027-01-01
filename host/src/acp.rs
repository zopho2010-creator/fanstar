//! The Agent Client Protocol over the standard input and output of a Harness: one JSON message a line, in both directions.
use std::{
    collections::HashMap,
    sync::{
        Arc, Mutex,
        atomic::{AtomicI64, Ordering::Relaxed},
    },
    time::Duration,
};

use serde_json::{Value, json};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    process::Command,
    sync::{mpsc, oneshot},
};

use crate::proc;

#[derive(Debug, Clone)]
pub struct RpcError {
    pub code: i64,
    pub message: String,
}
impl RpcError {
    pub fn local(message: impl Into<String>) -> Self {
        Self { code: 0, message: message.into() }
    }
    fn from(error: &Value) -> Self {
        let data = &error["data"];
        let detail = [&data["details"], &data["message"], &data["error"], data].into_iter().find_map(Value::as_str).unwrap_or_default();
        let message = error["message"].as_str().unwrap_or("unknown error");
        let message = if detail.is_empty() || message.contains(detail) { message.to_owned() } else { format!("{message}: {detail}") };
        Self { code: error["code"].as_i64().unwrap_or(0), message }
    }
}
type Answer = Result<Value, RpcError>;

/// Everything a Harness says, in the order it said it. The answer to a prompt comes this way as well: read separately, it could
/// overtake the last words of the reply.
#[derive(Debug)]
pub enum Event {
    Update(Value),
    /// Something of its own, outside the protocol.
    Note {
        method: String,
        params: Value,
    },
    Answer(i64, Answer),
    /// It wants something and waits: `respond` with this id.
    Ask {
        id: Value,
        method: String,
        params: Value,
    },
    Exit(String),
}

/// Why it ended, as far as the last thing it wrote says it.
fn last_line(words: &str) -> String {
    let words = crate::accounts::plain(words);
    words.lines().map(str::trim).rfind(|l| !l.is_empty()).unwrap_or_default().chars().take(200).collect()
}

#[derive(Default)]
struct Waiting {
    asked: HashMap<i64, oneshot::Sender<Answer>>,
    gone: bool,
    /// Its last words, once it is gone.
    said: String,
    /// What must never be read in an error, which may be shown to everyone in a group: some repeat the whole command that failed.
    secrets: Vec<String>,
}
impl Waiting {
    fn masked(&self, text: String) -> String {
        self.secrets.iter().fold(text, |text, secret| text.replace(secret, "***"))
    }
}

pub struct Acp {
    pub pid: u32,
    _tree: proc::Tree,
    out: mpsc::UnboundedSender<String>,
    waiting: Arc<Mutex<Waiting>>,
    next: AtomicI64,
}

impl Acp {
    pub async fn start(mut command: Command) -> Result<(Self, mpsc::UnboundedReceiver<Event>), RpcError> {
        proc::hidden(&mut command);
        command.stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped());
        let mut child = proc::start(command).await.map_err(|e| RpcError::local(format!("启动失败：{e}")))?;
        let (Some(mut stdin), Some(stdout), Some(mut stderr)) = (child.stdin.take(), child.stdout.take(), child.stderr.take()) else {
            return Err(RpcError::local("no pipes"));
        };
        let pid = child.id().ok_or_else(|| RpcError::local("启动后立即退出了"))?;
        let (out, mut lines) = mpsc::unbounded_channel::<String>();
        let (events, receive) = mpsc::unbounded_channel();
        let waiting: Arc<Mutex<Waiting>> = Arc::default();

        tokio::spawn(async move {
            while let Some(line) = lines.recv().await {
                if stdin.write_all(line.as_bytes()).await.is_err() || stdin.flush().await.is_err() {
                    break;
                }
            }
        });
        // The last words on the error output say why it ended.
        let last_words: Arc<Mutex<Vec<u8>>> = Arc::default();
        let words = last_words.clone();
        tokio::spawn(async move {
            let mut buffer = [0; 4096];
            while let Ok(n @ 1..) = stderr.read(&mut buffer).await {
                let mut words = words.lock().expect("lock");
                words.extend_from_slice(&buffer[..n]);
                let extra = words.len().saturating_sub(2000);
                words.drain(..extra);
            }
        });
        let waits = waiting.clone();
        tokio::spawn(async move {
            let mut reader = BufReader::new(stdout);
            let mut line = Vec::new();
            while let Ok(1..) = reader.read_until(b'\n', &mut line).await {
                if let Ok(message) = serde_json::from_slice::<Value>(&line)
                    && let Some(event) = sort(message, &waits)
                    && events.send(event).is_err()
                {
                    break;
                }
                line.clear();
            }
            let code = tokio::time::timeout(Duration::from_secs(5), child.wait()).await;
            let code = code.ok().and_then(Result::ok).and_then(|s| s.code()).map_or("?".into(), |c| c.to_string());
            let words = String::from_utf8_lossy(&last_words.lock().expect("lock")).trim().to_owned();
            let words = {
                let mut waits = waits.lock().expect("lock");
                let words = waits.masked(words);
                waits.gone = true;
                waits.said = last_line(&words);
                waits.asked.clear();
                words
            };
            let _ = events.send(Event::Exit(format!("程序退出了（{code}）{words}")));
        });
        Ok((Self { pid, _tree: proc::Tree(pid), out, waiting, next: AtomicI64::new(1) }, receive))
    }

    /// The keys in the MCP servers it is given.
    pub fn keep_secret(&self, servers: &Value) {
        let given = servers.as_array().into_iter().flatten().flat_map(|s| [&s["env"], &s["headers"]]);
        let values = given.filter_map(Value::as_array).flatten().filter_map(|pair| pair["value"].as_str());
        let long = values.filter(|v| v.len() >= 8).map(str::to_owned);
        self.waiting.lock().expect("lock").secrets.extend(long);
    }
    fn send(&self, message: &Value) {
        let _ = self.out.send(format!("{message}\n"));
    }
    /// The answer comes as an event with this id.
    pub fn begin(&self, method: &str, params: Value) -> i64 {
        let id = self.next.fetch_add(1, Relaxed);
        self.send(&json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}));
        id
    }
    pub async fn request(&self, method: &str, params: Value, within: Duration) -> Answer {
        let id = self.next.fetch_add(1, Relaxed);
        let (tell, told) = oneshot::channel();
        {
            let mut waiting = self.waiting.lock().expect("lock");
            if waiting.gone {
                return Err(RpcError::local("程序已经退出"));
            }
            waiting.asked.insert(id, tell);
        }
        self.send(&json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}));
        match tokio::time::timeout(within, told).await {
            Ok(Ok(answer)) => answer,
            Ok(Err(_)) => {
                let said = self.waiting.lock().expect("lock").said.clone();
                Err(RpcError::local(if said.is_empty() {
                    "程序在启动时退出了".into()
                } else {
                    format!("程序在启动时退出了：{said}")
                }))
            }
            Err(_) => {
                self.waiting.lock().expect("lock").asked.remove(&id);
                Err(RpcError::local(format!("{method}：{} 秒无响应", within.as_secs())))
            }
        }
    }
    pub fn notify(&self, method: &str, params: Value) {
        self.send(&json!({"jsonrpc": "2.0", "method": method, "params": params}));
    }
    pub fn respond(&self, id: &Value, result: Value) {
        self.send(&json!({"jsonrpc": "2.0", "id": id, "result": result}));
    }
    pub fn respond_unknown(&self, id: &Value) {
        self.send(&json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32601, "message": "Method not found"}}));
    }
}

fn sort(mut message: Value, waiting: &Mutex<Waiting>) -> Option<Event> {
    let params = message["params"].take();
    match (message["method"].as_str(), message.get("id").filter(|id| !id.is_null())) {
        (Some("session/update"), None) => Some(Event::Update(params)),
        (Some(method), None) => Some(Event::Note { method: method.to_owned(), params }),
        (Some(method), Some(id)) => Some(Event::Ask { id: id.clone(), method: method.to_owned(), params }),
        (None, Some(id)) => {
            let id = id.as_i64()?;
            let answer = match message.get("error").filter(|e| !e.is_null()) {
                Some(error) => {
                    let RpcError { code, message } = RpcError::from(error);
                    Err(RpcError { code, message: waiting.lock().expect("lock").masked(message) })
                }
                None => Ok(message["result"].take()),
            };
            match waiting.lock().expect("lock").asked.remove(&id) {
                Some(tell) => {
                    let _ = tell.send(answer);
                    None
                }
                None => Some(Event::Answer(id, answer)),
            }
        }
        (None, None) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One maker answers with the whole command that failed, and the keys of the MCP servers are in it.
    #[test]
    fn an_error_shows_no_key() {
        let waiting = Mutex::new(Waiting { secrets: vec!["s_1.secret-key".into()], ..Waiting::default() });
        let error = json!({"id": 7, "error": {"code": 1, "message": "Internal error", "data": "bad argument KEY=s_1.secret-key"}});
        let Some(Event::Answer(7, Err(error))) = sort(error, &waiting) else { panic!() };
        assert_eq!(error.message, "Internal error: bad argument KEY=***");
    }
    #[test]
    fn why_it_ended() {
        assert_eq!(last_line("loading\n\u{1b}[31mno gateway\u{1b}[0m\n\n"), "no gateway");
        assert_eq!(last_line(""), "");
    }
}
