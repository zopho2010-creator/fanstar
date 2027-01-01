//! When does a real program make its context shorter? It talks to a model made up here, which says that the context grows with
//! every question: that costs nothing and touches no account. `cargo run -p fan-tests --example context_trial -- claude <program>
//! <model> [NAME=value …]`, or `codex <program> <model> [a.setting=value …]`. `idle <translator.js> <model> [NAME=value …]` shows
//! what a translator tells after an answer, when nobody has asked anything; with `acp` in its place it is asked until it makes room.
//! `FIRST=300000` before it all: so much is in the context from the beginning.
use std::{
    path::Path,
    process::Stdio,
    sync::{
        Arc,
        atomic::{AtomicI64, Ordering::SeqCst},
    },
    time::Duration,
};

use fan_tests::json;
use serde_json::Value;
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader, Lines},
    net::{TcpListener, TcpStream},
    process::{ChildStdin, ChildStdout, Command},
};

const FIRST: i64 = 30_000;
const STEP: i64 = 3_000;

struct Told(AtomicI64);

async fn answer(mut socket: TcpStream, told: Arc<Told>) -> std::io::Result<()> {
    let (mut all, mut some) = (Vec::new(), [0; 65536]);
    let (path, body) = loop {
        let n = socket.read(&mut some).await?;
        if n == 0 {
            return Ok(());
        }
        all.extend_from_slice(&some[..n]);
        let Some(end) = all.windows(4).position(|w| w == b"\r\n\r\n") else { continue };
        let head = String::from_utf8_lossy(&all[..end]).to_lowercase();
        let length: usize = head.lines().find_map(|l| l.strip_prefix("content-length: ")?.trim().parse().ok()).unwrap_or(0);
        if all.len() >= end + 4 + length {
            let path = head.split(' ').nth(1).unwrap_or_default().to_owned();
            break (path, serde_json::from_slice::<Value>(&all[end + 4..end + 4 + length]).unwrap_or_default());
        }
    };
    let streams = body["stream"] == true;
    let talks = streams && (path.contains("/responses") || body["tools"].as_array().is_some_and(|t| !t.is_empty()));
    let used = if talks { told.0.fetch_add(STEP, SeqCst) + STEP } else { 500 };
    let text = "<summary>\nok\n</summary>";
    let mut out = String::new();
    let mut event = |v: Value| out += &format!("event: {}\ndata: {v}\n\n", v["type"].as_str().unwrap_or_default());
    let kind = if path.contains("/responses") && streams {
        let item = json!({"type": "message", "id": "m", "role": "assistant", "status": "completed", "content": [{"type": "output_text", "text": "ok", "annotations": []}]});
        let usage = json!({"input_tokens": used, "input_tokens_details": {"cached_tokens": 0}, "output_tokens": 10, "output_tokens_details": {"reasoning_tokens": 0}, "total_tokens": used + 10});
        event(json!({"type": "response.created", "response": {"id": "r"}}));
        event(json!({"type": "response.output_item.done", "output_index": 0, "item": item}));
        event(json!({"type": "response.completed", "response": {"id": "r", "usage": usage}}));
        "text/event-stream"
    } else if path.contains("count_tokens") {
        out = json!({"input_tokens": used}).to_string();
        "application/json"
    } else if path.contains("/messages") {
        let kept = json!({"ephemeral_1h_input_tokens": 10, "ephemeral_5m_input_tokens": 0});
        let usage = json!({"input_tokens": used, "cache_creation_input_tokens": 10, "cache_read_input_tokens": 0, "output_tokens": 10, "cache_creation": kept});
        let mut message = json!({"id": format!("msg_{used}"), "type": "message", "role": "assistant", "model": body["model"], "content": [], "stop_reason": null, "stop_sequence": null, "usage": usage});
        if streams {
            event(json!({"type": "message_start", "message": message}));
            event(json!({"type": "content_block_start", "index": 0, "content_block": {"type": "text", "text": ""}}));
            event(json!({"type": "content_block_delta", "index": 0, "delta": {"type": "text_delta", "text": text}}));
            event(json!({"type": "content_block_stop", "index": 0}));
            event(
                json!({"type": "message_delta", "delta": {"stop_reason": "end_turn", "stop_sequence": null}, "usage": {"output_tokens": 10}}),
            );
            event(json!({"type": "message_stop"}));
            "text/event-stream"
        } else {
            message["content"] = json!([{"type": "text", "text": text}]);
            message["stop_reason"] = json!("end_turn");
            out = message.to_string();
            "application/json"
        }
    } else {
        out = json!({"data": [], "models": []}).to_string();
        "application/json"
    };
    let head = format!("HTTP/1.1 200 OK\r\ncontent-type: {kind}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n", out.len());
    socket.write_all((head + &out).as_bytes()).await?;
    socket.shutdown().await
}

struct Program(ChildStdin, Lines<BufReader<ChildStdout>>);
impl Program {
    async fn say(&mut self, message: Value) {
        self.0.write_all(format!("{message}\n").as_bytes()).await.expect("it listens");
    }
    async fn hear(&mut self) -> Value {
        let line = tokio::time::timeout(Duration::from_secs(60), self.1.next_line()).await;
        let line = line.expect("in time").expect("text").expect("it is still there");
        serde_json::from_str(&line).unwrap_or_default()
    }
}

#[tokio::main]
async fn main() {
    let mut args = std::env::args().skip(1);
    let (which, program, model) = (args.next().expect("which"), args.next().expect("the program"), args.next().expect("the model"));
    let settings: Vec<String> = args.collect();
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("a port");
    let address = format!("http://{}", listener.local_addr().expect("address"));
    let first = std::env::var("FIRST").ok().and_then(|n| n.parse().ok()).unwrap_or(FIRST);
    let told = Arc::new(Told(AtomicI64::new(first)));
    let serving = told.clone();
    tokio::spawn(async move {
        while let Ok((socket, _)) = listener.accept().await {
            tokio::spawn(answer(socket, serving.clone()));
        }
    });
    let home = std::env::temp_dir().join(format!("fan-context-{}", std::process::id()));
    std::fs::create_dir_all(&home).expect("a folder");
    let mut command = Command::new(&program);
    for (name, _) in
        std::env::vars().filter(|(n, _)| ["CLAUDE", "ANTHROPIC", "CODEX", "OPENAI", "DISABLE"].iter().any(|p| n.starts_with(p)))
    {
        command.env_remove(name);
    }
    command.current_dir(&home).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).kill_on_drop(true);
    let claude = which == "claude";
    if which == "idle" || which == "acp" {
        command = Command::new("node");
        command.arg(&program).current_dir(&home).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::inherit()).kill_on_drop(true);
        command.env("CODEX_HOME", &home);
        for (name, _) in
            std::env::vars().filter(|(n, _)| ["CLAUDE", "ANTHROPIC", "CODEX_CONFIG", "DISABLE"].iter().any(|p| n.starts_with(p)))
        {
            command.env_remove(name);
        }
        command.env("CLAUDE_CONFIG_DIR", &home).env("ANTHROPIC_BASE_URL", &address).env("ANTHROPIC_API_KEY", "none");
        command
            .env("ANTHROPIC_MODEL", &model)
            .envs(settings.iter().filter_map(|s| s.split_once('=')).map(|(name, value)| (name, value.replace("ADDRESS", &address))));
    } else if claude {
        command.args("--print --input-format stream-json --output-format stream-json --verbose --strict-mcp-config --model".split(' '));
        command.arg(&model).env("CLAUDE_CONFIG_DIR", &home).env("ANTHROPIC_BASE_URL", &address).env("ANTHROPIC_API_KEY", "none");
        command.envs(settings.iter().filter_map(|s| s.split_once('=')));
    } else {
        let provider =
            format!("model_providers.x={{name=\"x\",base_url=\"{address}/v1\",wire_api=\"responses\",supports_websockets=false}}");
        command.arg("app-server").args(["-c", "model_provider=x", "-c", &provider]).env("CODEX_HOME", &home);
        for one in &settings {
            command.args(["-c", one]);
        }
    }
    let mut child = command.spawn().expect("it starts");
    let mut it = Program(child.stdin.take().expect("in"), BufReader::new(child.stdout.take().expect("out")).lines());
    let end = tokio::time::timeout(Duration::from_secs(100), async {
        match &*which {
            "claude" => with_claude(&mut it, &told).await,
            "idle" => idle(&mut it, &told, &home, false).await,
            "acp" => idle(&mut it, &told, &home, true).await,
            _ => with_codex(&mut it, &told, &home, &model).await,
        }
    });
    println!("{which} {model} {settings:?}: {}", end.await.unwrap_or_else(|_| format!("not until {}", told.0.load(SeqCst))));
    let _ = child.kill().await;
    let _ = std::fs::remove_dir_all(home);
}

async fn with_claude(it: &mut Program, told: &Told) -> String {
    loop {
        it.say(json!({"type": "user", "message": {"role": "user", "content": "go on"}, "parent_tool_use_id": null, "session_id": ""}))
            .await;
        loop {
            let said = it.hear().await;
            if said["subtype"] == "compact_boundary" {
                return format!("shortened at {}", said["compact_metadata"]);
            }
            if said["type"] == "result" {
                if said["is_error"] == true {
                    return format!("failed at {}: {}", told.0.load(SeqCst), said["result"]);
                }
                break;
            }
        }
    }
}

/// One question, and then everything that is said until half a minute was quiet.
/// With `more` it is asked again and again, until it makes room.
async fn idle(it: &mut Program, told: &Told, home: &Path, more: bool) -> String {
    if !more {
        told.0.store(250_000, SeqCst);
    }
    let raw = json!([{"type": "system", "subtype": "init"}, {"type": "result"}, {"type": "system", "subtype": "compact_boundary"}]);
    it.say(json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": 1, "clientCapabilities": {}}})).await;
    let hello = it.hear().await;
    if hello["error"].is_object() {
        return format!("failed: {hello}");
    }
    it.say(json!({"jsonrpc": "2.0", "id": 2, "method": "session/new", "params": {"cwd": home, "mcpServers": [], "_meta": {"claudeCode": {"emitRawSDKMessages": raw}}}})).await;
    let (mut answered, mut session) = (false, Value::Null);
    loop {
        let Ok(said) = tokio::time::timeout(Duration::from_secs(30), it.hear()).await else { return "that was all".into() };
        if said["id"] == 2 {
            session = said["result"]["sessionId"].clone();
        }
        if said["id"] == 2 || more && said["id"] == 3 {
            if said["error"].is_object() {
                return format!("failed: {said}");
            }
            let prompt = json!({"sessionId": session, "prompt": [{"type": "text", "text": "hello"}]});
            it.say(json!({"jsonrpc": "2.0", "id": 3, "method": "session/prompt", "params": prompt})).await;
        }
        if more {
            if said.to_string().contains("Compact conversation") {
                return format!("makes room at {}", told.0.load(SeqCst));
            }
            continue;
        }
        answered |= said["id"] == 3;
        if answered {
            println!("{}", said.to_string().chars().take(900).collect::<String>());
        }
    }
}

async fn with_codex(it: &mut Program, told: &Told, home: &Path, model: &str) -> String {
    it.say(json!({"id": 1, "method": "initialize", "params": {"clientInfo": {"name": "fan", "title": "fan", "version": "1"}, "capabilities": null}})).await;
    it.say(json!({"method": "initialized"})).await;
    it.say(json!({"id": 2, "method": "thread/start", "params": {"model": model, "cwd": home, "approvalPolicy": "never", "sandbox": "read-only"}})).await;
    let mut thread = String::new();
    let mut last = Value::Null;
    loop {
        let said = it.hear().await;
        if said["id"] == 2 {
            thread = said["result"]["thread"]["id"].as_str().map(str::to_owned).unwrap_or_else(|| panic!("{said}"));
        } else if said["method"] == "thread/tokenUsage/updated" {
            last = said["params"]["tokenUsage"].clone();
            continue;
        } else if said["params"]["item"]["type"] == "contextCompaction" {
            return format!("shortened after {} of {}", last["last"]["totalTokens"], last["modelContextWindow"]);
        } else if said["method"] == "error" {
            return format!("failed at {}: {}", told.0.load(SeqCst), said["params"]);
        } else if said["method"] != "turn/completed" {
            continue;
        }
        it.say(json!({"id": 3, "method": "turn/start", "params": {"threadId": thread, "input": [{"type": "text", "text": "go on"}]}}))
            .await;
    }
}
