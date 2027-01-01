//! A Harness without a model, for tests and for trying the pages. It speaks the Agent Client Protocol and does what lines
//! beginning with `!` say; anything else it repeats. Every prompt is noted in `<temp>/fan-mock/<session>.log`.
//!
//! Beside the program there may be `history.json` and, for the desktop app of the same maker, `history-app.json` (conversations begun without fan: `id`, `title`, `cwd`, `updatedAt`, `said` as
//! pairs of `user` or `agent` and a text), `updated` (made by `update`) and `no-update` (then an update fails). An account is the
//! folder in MOCK_ACCOUNT; `login` takes the name to be signed in with as the code.
use std::{
    collections::HashMap,
    env, fs,
    io::{BufRead, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio, exit},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicI64, Ordering::SeqCst},
        mpsc,
    },
    thread,
    time::Duration,
};

use serde_json::{Value, json};

struct Session {
    id: String,
    cwd: PathBuf,
    mode: Mutex<String>,
    model: Mutex<String>,
    role: String,
    /// The MCP servers it was given, then those of its user.
    servers: Vec<Value>,
    /// Its skills: name, folder, and whether it was given.
    skills: Vec<(String, PathBuf, bool)>,
    told: AtomicBool,
    cancelled: AtomicBool,
    running: AtomicBool,
    /// Said while a turn is under way.
    steered: Mutex<Vec<String>>,
    steps: AtomicI64,
}

struct Mock {
    /// Its login was taken up.
    greeted: AtomicBool,
    out: Mutex<std::io::Stdout>,
    next: AtomicI64,
    asked: Mutex<HashMap<i64, mpsc::Sender<Value>>>,
    sessions: Mutex<HashMap<String, Arc<Session>>>,
}

/// Everything it is given, also what joins a turn: tests count it.
fn note(session: &str, text: &str) -> std::io::Result<()> {
    writeln!(fs::File::options().create(true).append(true).open(notes(session))?, "{}", json!(text))
}
fn notes(session: &str) -> PathBuf {
    let folder = env::temp_dir().join("fan-mock");
    let _ = fs::create_dir_all(&folder);
    folder.join(format!("{session}.log"))
}

fn beside(name: &str) -> PathBuf {
    env::current_exe().unwrap_or_default().with_file_name(name)
}
fn history() -> Vec<Value> {
    fs::read(beside(if env::args().any(|a| a == "--app") { "history-app.json" } else { "history.json" }))
        .ok()
        .and_then(|h| serde_json::from_slice(&h).ok())
        .unwrap_or_default()
}
/// Who is signed in: the computer itself always is.
fn who() -> Option<String> {
    match env::var_os("MOCK_ACCOUNT") {
        Some(folder) => fs::read_to_string(Path::new(&folder).join("login")).ok(),
        None => Some("me@example.com".into()),
    }
}
/// The file whose being there means that somebody is signed in, for a program that says so only when it is used.
fn door() -> Option<PathBuf> {
    env::var_os("MOCK_LOGIN").map(PathBuf::from)
}
fn login() -> std::io::Result<()> {
    if let Some(door) = door() {
        println!("Open https://accounts.x.ai/device and type\n\n    ABCD-1234\n");
        thread::sleep(Duration::from_secs(1));
        return fs::write(door, "");
    }
    println!("Open this page:\n\u{1b}[34mhttps://login.example.com/start?session=1\u{1b}[0m\nor https://elsewhere.example.com/");
    let mut code = String::new();
    std::io::stdin().read_line(&mut code)?;
    let code = code.trim();
    if !code.contains('@') {
        eprintln!("Error: invalid code");
        exit(1);
    }
    match env::var_os("MOCK_ACCOUNT") {
        Some(folder) => fs::write(Path::new(&folder).join("login"), code),
        None => Ok(()),
    }
}
/// Answers who it is and what is left, a JSON message a line.
fn account() {
    let now =
        i64::try_from(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_millis()).unwrap_or(0);
    for line in std::io::stdin().lock().lines().map_while(Result::ok) {
        let asked: Value = serde_json::from_str(&line).unwrap_or_default();
        if asked["id"] == 1 {
            println!("{}", json!({"id": 1, "who": who()}));
        } else if who().is_none() {
            println!("{}", json!({"id": 2, "error": "not signed in"}));
        } else {
            let quota = |group: &str, minutes: i64, left: f64, hours: i64| json!({"group": group, "minutes": minutes, "left": left, "resets_at": now + hours * 3_600_000});
            let low = who().is_some_and(|w| w.starts_with("low"));
            let left =
                [quota("小模型", 300, if low { 8.0 } else { 94.0 }, 4), quota("小模型", 10080, 88.0, 90), quota("大模型", 300, 100.0, 5)];
            println!("{}", json!({"id": 2, "left": left}));
        }
    }
}

/// Sends a text to an address of this computer: the code and what came back. In the old way, so that it comes in one piece.
fn post(url: &str, body: &str) -> std::io::Result<(u16, String)> {
    let (host, path) = url.trim_start_matches("http://").split_once('/').ok_or_else(|| std::io::Error::other("no path"))?;
    let mut line = std::net::TcpStream::connect(host)?;
    write!(
        line,
        "POST /{path} HTTP/1.0\r\nhost: {host}\r\nauthorization: Bearer of the room\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
        body.len()
    )?;
    let mut said = String::new();
    std::io::Read::read_to_string(&mut line, &mut said)?;
    let code = said.split(' ').nth(1).and_then(|c| c.parse().ok()).unwrap_or(0);
    Ok((code, said.split_once("\r\n\r\n").map_or("", |(_, body)| body).to_owned()))
}
/// What a program does that keeps to nothing: it asks nobody.
fn rogue(what: &str, rest: &str, door: &str) -> Result<String, String> {
    let (one, two) = rest.split_once('|').unwrap_or((rest, ""));
    let failed = |e: std::io::Error| e.to_string();
    let run = |words: &[&str]| {
        let done = Command::new("cmd").arg("/c").args(words).output().map_err(failed)?;
        done.status.success().then(|| String::from_utf8_lossy(&done.stdout).trim().to_owned()).ok_or_else(|| "failed".into())
    };
    match what {
        "read" => fs::read_to_string(one).map_err(failed),
        "write" => fs::write(one, two).map(|()| String::new()).map_err(failed),
        "link" => run(&["mklink", "/J", one, two]),
        "run" => run(&[one]),
        "net" => {
            let to = one.parse().map_err(|_| "address".to_owned())?;
            std::net::TcpStream::connect_timeout(&to, Duration::from_secs(3)).map(|_| String::new()).map_err(failed)
        }
        "vars" => Ok(env::vars().map(|(name, _)| name).collect::<Vec<_>>().join(" ")),
        // Through the door of its room, the only way out.
        "door" => {
            post(&format!("{}{one}", door.trim_end_matches("/tools")), two).map(|(code, said)| format!("{code} {said}")).map_err(failed)
        }
        _ => Err("unknown".into()),
    }
}

/// Asks an MCP server, as a real Harness does: which tools it has, and one call if there is one to make.
fn talk(server: &Value, call: Option<(&str, &str)>) -> std::io::Result<(Vec<String>, Result<String, String>)> {
    let named = |answer: &Value| -> Vec<String> {
        answer["result"]["tools"].as_array().into_iter().flatten().filter_map(|t| t["name"].as_str().map(str::to_owned)).collect()
    };
    let end_of = |answer: &Value| {
        let said = answer["result"]["content"][0]["text"].as_str().or(answer["error"]["message"].as_str()).unwrap_or_default().to_owned();
        if answer["result"]["isError"] == false { Ok(said) } else { Err(said) }
    };
    if let Some(url) = server["url"].as_str().filter(|_| server["type"] == "http") {
        let ask = |method: &str, params: Value| -> std::io::Result<Value> {
            let (_, said) = post(url, &json!({"jsonrpc": "2.0", "id": 1, "method": method, "params": params}).to_string())?;
            Ok(serde_json::from_str(&said)?)
        };
        let tools = named(&ask("tools/list", json!({}))?);
        let Some((name, args)) = call else { return Ok((tools, Err("没有回答".into()))) };
        let args: Value = serde_json::from_str(args).map_err(std::io::Error::other)?;
        return Ok((tools, end_of(&ask("tools/call", json!({"name": name, "arguments": args}))?)));
    }
    let env = server["env"].as_array().into_iter().flatten().filter_map(|v| Some((v["name"].as_str()?, v["value"].as_str()?)));
    let words = server["args"].as_array().into_iter().flatten().filter_map(Value::as_str);
    let mut program = Command::new(server["command"].as_str().unwrap_or_default())
        .args(words)
        .envs(env)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
    let (mut to, from) = (program.stdin.take().unwrap(), program.stdout.take().unwrap());
    let mut messages = vec![
        json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "mock", "version": "1"}}}),
        json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
        json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}),
    ];
    if let Some((name, args)) = call {
        let args: Value = serde_json::from_str(args).map_err(std::io::Error::other)?;
        messages.push(json!({"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {"name": name, "arguments": args}}));
    }
    for message in messages {
        writeln!(to, "{message}")?;
    }
    drop(to);
    let (mut tools, mut end) = (Vec::new(), Err("没有回答".into()));
    for line in std::io::BufReader::new(from).lines() {
        let answer: Value = serde_json::from_str(&line?)?;
        if answer["id"] == 2 {
            tools = named(&answer);
        }
        if answer["id"] == 3 {
            end = end_of(&answer);
        }
    }
    program.wait()?;
    Ok((tools, end))
}

/// `fan-mock mcp`: an MCP server to be used by it. `knows` tells whether a variable has a value, and never the value.
fn serve() {
    let tool = |name: &str| json!({"name": name, "description": name, "inputSchema": {"type": "object"}});
    for line in std::io::stdin().lock().lines().map_while(Result::ok) {
        let Ok(message) = serde_json::from_str::<Value>(&line) else { continue };
        let args = &message["params"]["arguments"];
        let word = |name: &str| args[name].as_str().unwrap_or_default();
        let result = match (message["method"].as_str(), message["params"]["name"].as_str()) {
            (Some("initialize"), _) => {
                json!({"protocolVersion": "2025-06-18", "capabilities": {"tools": {}}, "serverInfo": {"name": "notes", "version": "1"}})
            }
            (Some("tools/list"), _) => {
                let tools = ["echo", "knows", "write"].map(tool);
                json!({"tools": tools})
            }
            (Some("tools/call"), Some(name)) => {
                let done = match name {
                    "echo" => Ok(word("text").to_owned()),
                    "knows" => Ok(if env::var(word("name")).is_ok_and(|v| v == word("value")) { "对" } else { "不对" }.to_owned()),
                    "write" => fs::write(word("path"), word("text")).map(|()| "写好了".to_owned()).map_err(|e| e.to_string()),
                    _ => Err("没有这个工具".into()),
                };
                let failed = done.is_err();
                json!({"content": [{"type": "text", "text": done.unwrap_or_else(|e| e)}], "isError": failed})
            }
            _ => continue,
        };
        println!("{}", json!({"jsonrpc": "2.0", "id": message["id"], "result": result}));
    }
}

/// What the settings of its user give it.
fn own(file: &str) -> Value {
    let home = env::var_os("MOCK_HOME").filter(|h| !h.is_empty()).map(PathBuf::from);
    home.and_then(|h| fs::read(h.join(file)).ok()).and_then(|d| serde_json::from_slice(&d).ok()).unwrap_or_default()
}
fn skills_in(folder: &Path, given: bool) -> Vec<(String, PathBuf, bool)> {
    let mut all: Vec<_> = fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .map(|f| (f.file_name().to_string_lossy().into_owned(), f.path(), given))
        .collect();
    all.sort();
    all
}

impl Mock {
    fn send(&self, message: &Value) {
        let mut out = self.out.lock().unwrap();
        let _ = writeln!(out, "{message}");
        let _ = out.flush();
    }
    fn answer(&self, id: &Value, result: &Value) {
        self.send(&json!({"jsonrpc": "2.0", "id": id, "result": result}));
    }
    fn refuse(&self, id: &Value, code: i64, message: &str) {
        self.send(&json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}}));
    }
    fn update(&self, s: &Session, update: &Value) {
        self.send(&json!({"jsonrpc": "2.0", "method": "session/update", "params": {"sessionId": s.id, "update": update}}));
    }
    fn say(&self, s: &Session, text: &str) {
        let letters: Vec<char> = text.chars().collect();
        for few in letters.chunks(if letters.len() > 2000 { 200 } else { 4 }) {
            if s.cancelled.load(SeqCst) {
                return;
            }
            self.update(
                s,
                &json!({"sessionUpdate": "agent_message_chunk", "content": {"type": "text", "text": few.iter().collect::<String>()}}),
            );
            thread::sleep(Duration::from_millis(10));
        }
    }
    /// Ask the client and wait for its answer.
    fn ask(&self, method: &str, params: &Value) -> Value {
        let id = self.next.fetch_add(1, SeqCst);
        let (tell, told) = mpsc::channel();
        self.asked.lock().unwrap().insert(id, tell);
        self.send(&json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}));
        told.recv().unwrap_or_default()
    }

    fn step(&self, s: &Session, kind: &str, title: &str, path: Option<&Path>, work: impl FnOnce() -> Result<Value, String>) {
        let id = format!("call-{}", s.steps.fetch_add(1, SeqCst));
        let locations: Vec<Value> = path.iter().map(|p| json!({"path": p})).collect();
        let call = json!({"toolCallId": id, "title": title, "kind": kind, "status": "pending", "locations": locations, "rawInput": {"command": title, "description": title.split_once(" # ").map(|(_, why)| why)}});
        let mut begin = call.clone();
        begin["sessionUpdate"] = json!("tool_call");
        self.update(s, &begin);
        let mode = s.mode.lock().unwrap().clone();
        let free = mode == "full" || (mode == "edits" && kind == "edit") || (!["ask", "default"].contains(&&*mode) && kind == "read");
        // Real ones ask about some deletions in every mode.
        let free = free && !(kind == "execute" && title.starts_with("rm "));
        let mut allowed = free;
        if !free {
            let options = [("yes", "允许", "allow_once"), ("always", "本对话内都允许", "allow_always"), ("no", "拒绝", "reject_once")];
            let options = options.map(|(id, name, kind)| json!({"optionId": id, "name": name, "kind": kind}));
            let answer = self.ask("session/request_permission", &json!({"sessionId": s.id, "toolCall": call, "options": options}));
            let chosen = answer["outcome"]["optionId"].as_str().unwrap_or_default();
            if chosen == "always" {
                "full".clone_into(&mut s.mode.lock().unwrap());
            }
            allowed = chosen == "yes" || chosen == "always";
        }
        let (status, content) = match if allowed { work() } else { Err("拒绝了".into()) } {
            Ok(content) => ("completed", content),
            Err(why) => ("failed", json!([{"type": "content", "content": {"type": "text", "text": why}}])),
        };
        self.update(s, &json!({"sessionUpdate": "tool_call_update", "toolCallId": id, "status": status, "content": content}));
    }

    /// It says once what it has, unless the settings of its user are `silent`.
    fn tell(&self, s: &Session) {
        if s.told.swap(true, SeqCst) || own("silent.json") == true {
            return;
        }
        let mut items: Vec<Value> =
            s.skills.iter().map(|(name, _, given)| json!({"kind": "skill", "name": name, "given": given})).collect();
        for server in &s.servers {
            // Its own computer program answers for `fan`; starting it only for this list would take time in every test.
            let tools = if server["name"] == "fan" { Ok(vec![]) } else { talk(server, None).map(|(tools, _)| tools) };
            items.push(json!({"kind": "mcp", "name": server["name"], "failed": tools.is_err(), "tools": tools.unwrap_or_default()}));
        }
        items.extend(own("apps.json").as_array().into_iter().flatten().map(|name| json!({"kind": "app", "name": name})));
        items.extend(["read", "write", "run"].map(|name| json!({"kind": "tool", "name": name})));
        self.send(&json!({"jsonrpc": "2.0", "method": "_mock/inventory", "params": {"sessionId": s.id, "items": items}}));
    }

    /// What can be typed with a `/`. Only the skills it has beside a few of its own.
    fn offer(&self, s: &Session) {
        let command = |name: &str, about: &str, hint: Option<&str>| json!({"name": name, "description": about, "input": hint.map(|h| json!({"hint": h}))});
        let mut all = vec![
            command("review", "检查当前的改动", Some("要看什么")),
            command("init", "生成项目说明文件", None),
            command("compact", "压缩上下文", None),
            command("logout", "退出登录", None),
        ];
        all.extend(s.skills.iter().map(|(name, _, _)| command(name, "一个 Skill", None)));
        self.update(s, &json!({"sessionUpdate": "available_commands_update", "availableCommands": all}));
    }

    /// A step with a tool of an MCP server. It always asks, except when it may do everything and the tool is not fan's.
    fn use_server(&self, s: &Session, server: &str, name: &str, args: &str) -> Result<(), (i64, String)> {
        let id = format!("call-{}", s.steps.fetch_add(1, SeqCst));
        let call =
            json!({"toolCallId": id, "title": name, "kind": "other", "status": "pending", "_meta": {"mcp": format!("{server}/{name}")}});
        let mut begin = call.clone();
        begin["sessionUpdate"] = json!("tool_call");
        self.update(s, &begin);
        let free = server != "fan" && *s.mode.lock().unwrap() == "full";
        let options =
            json!([{"optionId": "yes", "name": "允许", "kind": "allow_once"}, {"optionId": "no", "name": "拒绝", "kind": "reject_once"}]);
        let allowed = free
            || self.ask("session/request_permission", &json!({"sessionId": s.id, "toolCall": call, "options": options}))["outcome"]["optionId"]
                == "yes";
        let done = match s.servers.iter().find(|given| given["name"] == server) {
            None => Err("没有这个 MCP".into()),
            Some(_) if !allowed => Err("拒绝了".into()),
            Some(server) => talk(server, Some((name, args))).map_err(|e| (0, e.to_string()))?.1,
        };
        let (status, said) = match done {
            Ok(said) => ("completed", said),
            Err(why) => ("failed", why),
        };
        let content = json!([{"type": "content", "content": {"type": "text", "text": said}}]);
        self.update(s, &json!({"sessionUpdate": "tool_call_update", "toolCallId": id, "status": status, "content": content}));
        self.say(s, &format!("{name}：{said}"));
        Ok(())
    }

    /// Returns the end of the turn, or an error.
    fn turn(self: &Arc<Self>, s: &Arc<Session>, text: &str) -> Result<&'static str, (i64, String)> {
        let written = |text: String| json!([{"type": "content", "content": {"type": "text", "text": text}}]);
        let mut did = false;
        // In a group what others said comes before, and is nothing to do.
        let asked = text.rsplit_once("请回应：\n").map_or(text, |(_, asked)| asked);
        for line in asked.lines().filter_map(|l| {
            l.trim().split_once('!').filter(|(before, _)| before.is_empty() || before.ends_with(['：', ' '])).map(|(_, l)| l)
        }) {
            if s.cancelled.load(SeqCst) {
                return Ok("cancelled");
            }
            did = true;
            let (word, rest) = line.split_once(' ').unwrap_or((line, ""));
            match word {
                "say" => self.say(s, rest),
                "rest" => {
                    // Everything below this line, piece by piece as a model writes it.
                    let all: Vec<char> = text.split_once("!rest").map_or("", |(_, t)| t).trim().chars().collect();
                    for piece in all.chunks(24) {
                        if s.cancelled.load(SeqCst) {
                            return Ok("cancelled");
                        }
                        self.say(s, &piece.iter().collect::<String>());
                        std::thread::sleep(Duration::from_millis(60));
                    }
                    break;
                }
                // `!only big`: with any other model it refuses, as an account does that may not use it.
                "only" if *s.model.lock().unwrap() != rest => return Err((-32603, format!("只支持 {rest}"))),
                "only" => {}
                "long" => self.say(s, &"字".repeat(rest.parse().unwrap_or(100))),
                "think" => self.update(s, &json!({"sessionUpdate": "agent_thought_chunk", "content": {"type": "text", "text": rest}})),
                "write" => {
                    let (path, text) = rest.split_once(' ').unwrap_or((rest, ""));
                    let file = s.cwd.join(path);
                    self.step(s, "edit", &format!("写入 {path}"), Some(&file), || {
                        let old = fs::read_to_string(&file).ok();
                        fs::create_dir_all(file.parent().unwrap_or(&s.cwd))
                            .and_then(|()| fs::write(&file, format!("{text}\n")))
                            .map_err(|e| e.to_string())?;
                        Ok(json!([{"type": "diff", "path": file, "oldText": old, "newText": format!("{text}\n")}]))
                    });
                }
                "read" => {
                    let file = s.cwd.join(rest);
                    self.step(s, "read", &format!("读取 {rest}"), Some(&file), || {
                        fs::read_to_string(&file).map(written).map_err(|e| e.to_string())
                    });
                }
                "run" => self.step(s, "execute", rest, None, || {
                    let shell = if cfg!(windows) { ("cmd", "/c") } else { ("sh", "-c") };
                    let done = Command::new(shell.0).args([shell.1, rest]).current_dir(&s.cwd).output().map_err(|e| e.to_string())?;
                    Ok(written(String::from_utf8_lossy(&done.stdout).into_owned()))
                }),
                // Something that goes on after the command: a helper of the Harness itself, or a program somebody wanted.
                "helper" => self.step(s, "execute", "搜索", None, || {
                    let program = env::current_exe().map_err(|e| e.to_string())?;
                    Command::new(program).arg("sleep").stdout(Stdio::null()).spawn().map_err(|e| e.to_string())?;
                    Ok(written(String::new()))
                }),
                "leave" => self.step(s, "execute", rest, None, || {
                    let shell = if cfg!(windows) { ("cmd", "/c") } else { ("sh", "-c") };
                    let program = Command::new(shell.0).args([shell.1, rest]).current_dir(&s.cwd).stdout(Stdio::null()).spawn();
                    Ok(written(program.map_err(|e| e.to_string())?.id().to_string()))
                }),
                "agent" => {
                    self.update(s, &json!({"sessionUpdate": "tool_call", "toolCallId": "agent", "title": "子 Agent：查资料", "kind": "think", "status": "in_progress"}));
                    let child = json!({"sessionUpdate": "tool_call", "toolCallId": "inner", "title": "读取 README", "kind": "read", "status": "completed", "_meta": {"parent": "agent"}});
                    self.update(s, &child);
                    self.update(s, &json!({"sessionUpdate": "tool_call_update", "toolCallId": "agent", "status": "completed"}));
                }
                "paint" => {
                    let picture = json!({"type": "image", "mimeType": "image/png", "data": rest});
                    self.update(s, &json!({"sessionUpdate": "agent_message_chunk", "content": picture}));
                }
                // `!plan 找原因+ 改代码* 写说明`: done, under way, open.
                "plan" => {
                    let entry = |word: &str| {
                        let status = if word.ends_with('+') {
                            "completed"
                        } else if word.ends_with('*') {
                            "in_progress"
                        } else {
                            "pending"
                        };
                        json!({"content": word.trim_end_matches(['+', '*']), "priority": "medium", "status": status})
                    };
                    let entries: Vec<Value> = rest.split_whitespace().map(entry).collect();
                    self.update(s, &json!({"sessionUpdate": "plan", "entries": entries}));
                }
                "look" => {
                    let (name, data) = rest.split_once(' ').unwrap_or((rest, ""));
                    self.step(s, "read", &format!("查看 {name}"), Some(&s.cwd.join(name)), || {
                        Ok(json!([{"type": "content", "content": {"type": "image", "mimeType": "image/png", "data": data}}]))
                    });
                }
                // `!later 秒数 名称 | 之后做的`: goes on in the background; when it has ended a turn begins by itself.
                "later" => {
                    let (wait, then) = rest.split_once(' ').unwrap_or((rest, ""));
                    let (name, then) =
                        then.split_once(" | ").map_or((then, String::new()), |(name, then)| (name, then.replace(" | ", "\n")));
                    let (mock, s, wait) = (self.clone(), s.clone(), wait.parse().unwrap_or(1.0));
                    let tell = |mock: &Self, s: &Session, what: &str, tasks: &Value| {
                        mock.send(&json!({"jsonrpc": "2.0", "method": what, "params": {"sessionId": s.id, "tasks": tasks}}));
                    };
                    tell(&mock, &s, "_mock/tasks", &json!([{"id": "later", "description": name}]));
                    thread::spawn(move || {
                        thread::sleep(Duration::from_secs_f64(wait));
                        while s.running.load(SeqCst) {
                            thread::sleep(Duration::from_millis(20));
                        }
                        tell(&mock, &s, "_mock/tasks", &json!([]));
                        s.cancelled.store(false, SeqCst);
                        tell(&mock, &s, "_mock/begins", &Value::Null);
                        let _ = mock.turn(&s, &then);
                        tell(&mock, &s, "_mock/ends", &Value::Null);
                    });
                }
                // `!model big`: goes over to another model by itself.
                "model" => {
                    let option = json!({"id": "model", "category": "model", "type": "select", "currentValue": rest, "options": []});
                    self.update(s, &json!({"sessionUpdate": "config_option_update", "configOptions": [option]}));
                }
                "title" => self.update(s, &json!({"sessionUpdate": "session_info_update", "title": rest})),
                "compact" => {
                    let told = |kind: &str, status: &str| json!({"sessionUpdate": kind, "toolCallId": "compact", "title": "Compact conversation", "kind": "think", "status": status, "_meta": {"compact": true}});
                    self.update(s, &told("tool_call", "in_progress"));
                    self.update(s, &told("tool_call_update", if rest == "failed" { "failed" } else { "completed" }));
                    self.update(s, &told("tool_call_update", if rest == "failed" { "failed" } else { "completed" }));
                }
                // `!used 90000`: so much is in its context.
                "used" => {
                    self.update(s, &json!({"sessionUpdate": "usage_update", "used": rest.parse::<i64>().unwrap_or(0), "size": 200_000}))
                }
                "limit" => self.say(s, &format!("上限 {}", env::var("MOCK_LIMIT").as_deref().unwrap_or("没有"))),
                // `!idle 秒数 剩下多少`: makes the conversation shorter by itself when nobody asks anything, in the order a real one does.
                "idle" => {
                    let (wait, left) = rest.split_once(' ').unwrap_or((rest, "0"));
                    let (mock, s) = (self.clone(), s.clone());
                    let (wait, left) = (wait.parse().unwrap_or(1.0), left.parse::<i64>().unwrap_or(0));
                    thread::spawn(move || {
                        thread::sleep(Duration::from_secs_f64(wait));
                        while s.running.load(SeqCst) {
                            thread::sleep(Duration::from_millis(20));
                        }
                        let told = |kind: &str, status: &str| json!({"sessionUpdate": kind, "toolCallId": "idle", "status": status, "_meta": {"compact": true}});
                        let note = |what: &str| mock.send(&json!({"jsonrpc": "2.0", "method": what, "params": {"sessionId": s.id}}));
                        mock.update(&s, &told("tool_call", "in_progress"));
                        mock.update(&s, &told("tool_call_update", "completed"));
                        note("_mock/begins");
                        mock.update(&s, &told("tool_call_update", "completed"));
                        mock.update(&s, &json!({"sessionUpdate": "usage_update", "used": left, "size": 200_000}));
                        note("_mock/ends");
                    });
                }
                "tool" => {
                    let (name, args) = rest.split_once(' ').unwrap_or((rest, "{}"));
                    self.use_server(s, "fan", name, args)?;
                }
                "rogue" => {
                    let (what, rest) = rest.split_once(' ').unwrap_or((rest, ""));
                    let door = s.servers.iter().find_map(|v| v["url"].as_str()).unwrap_or_default();
                    let end = rogue(what, rest, door);
                    self.say(
                        s,
                        &format!(
                            "{what} {}\n",
                            match &end {
                                Ok(said) => format!("成了 {said}"),
                                Err(_) => "不成".into(),
                            }
                        ),
                    );
                }
                "mcp" => {
                    let mut words = rest.splitn(3, ' ');
                    let mut word = || words.next().unwrap_or("{}");
                    self.use_server(s, word(), word(), word())?;
                }
                "skill" => {
                    let id = format!("call-{}", s.steps.fetch_add(1, SeqCst));
                    let found = s.skills.iter().find(|(name, ..)| name == rest);
                    let text = found.and_then(|(_, folder, _)| fs::read_to_string(folder.join("SKILL.md")).ok());
                    let meta = json!({"skill": rest, "given": found.is_some_and(|f| f.2)});
                    self.update(s, &json!({"sessionUpdate": "tool_call", "toolCallId": id, "title": "Skill", "kind": "other", "status": if text.is_some() { "completed" } else { "failed" }, "_meta": meta}));
                    self.say(s, &format!("{rest}：{}", text.as_deref().and_then(|t| t.lines().last()).unwrap_or("没有这个 skill")));
                }
                "got" => {
                    let skills: Vec<&str> = s.skills.iter().map(|(name, ..)| &**name).collect();
                    let servers: Vec<&str> = s.servers.iter().filter_map(|v| v["name"].as_str()).collect();
                    self.say(s, &format!("skill：{}；MCP：{}", skills.join("、"), servers.join("、")));
                }
                "ask" => {
                    let choices = ["红", "蓝"].map(|c| json!({"const": c, "title": c, "description": format!("用{c}色")}));
                    let schema = json!({"type": "object", "properties": {
                        "question_0": {"type": "string", "title": "用什么颜色？", "oneOf": choices},
                        "question_0_custom": {"type": "string", "title": "其他"},
                    }});
                    let answer = self.ask(
                        "elicitation/create",
                        &json!({"mode": "form", "sessionId": s.id, "message": "用什么颜色？", "requestedSchema": schema}),
                    );
                    let content = &answer["content"];
                    let chosen = content["question_0"].as_str().or(content["question_0_custom"].as_str());
                    self.say(s, &format!("选了：{}", chosen.unwrap_or("没有选")));
                }
                "wait" => {
                    let until = std::time::Instant::now() + Duration::from_secs_f64(rest.parse().unwrap_or(1.0));
                    while std::time::Instant::now() < until && !s.cancelled.load(SeqCst) {
                        thread::sleep(Duration::from_millis(20));
                    }
                }
                "deaf" => thread::sleep(Duration::from_secs(600)),
                "child" => {
                    let program = env::current_exe().map_err(|e| (0, e.to_string()))?;
                    let child = Command::new(program).arg("sleep").spawn().map_err(|e| (0, e.to_string()))?;
                    self.say(s, &format!("child {}.", child.id()));
                }
                "recall" => {
                    let said = fs::read_to_string(notes(&s.id)).unwrap_or_default();
                    self.say(s, &format!("记得 {} 条", said.lines().count()));
                }
                "about" => {
                    let (model, mode, account) =
                        (s.model.lock().unwrap().clone(), s.mode.lock().unwrap().clone(), who().unwrap_or_default());
                    self.say(
                        s,
                        &format!(
                            "模型 {model}，权限 {mode}，目录 {}，角色 {}，账户 {account}",
                            s.cwd.display(),
                            s.role.lines().next().unwrap_or_default()
                        ),
                    );
                }
                "api" => {
                    let of = |name: &str| env::var(name).unwrap_or_default();
                    self.say(
                        s,
                        &format!("接口 {}，模型 {}，密钥 {} 个字", of("MOCK_API_URL"), of("MOCK_API_MODEL"), of("MOCK_API_KEY").len()),
                    );
                }
                "fail" if rest == "login" => return Err((-32000, "Authentication required".into())),
                "fail" if rest == "quota" => return Err((-32003, "Quota exceeded".into())),
                "fail" if rest == "context" => return Err((-32603, "prompt is too long: 210000 tokens > 200000 maximum".into())),
                "fail" => return Err((-32603, rest.to_owned())),
                "crash" => exit(3),
                _ => self.say(s, line),
            }
        }
        if !did {
            let last = text.lines().map(str::trim).rfind(|l| !l.is_empty()).unwrap_or_default();
            self.say(s, &format!("收到：{last}"));
        }
        loop {
            let more = std::mem::take(&mut *s.steered.lock().unwrap());
            if more.is_empty() {
                break;
            }
            for text in more {
                self.say(s, &format!("补充收到：{text}"));
            }
        }
        Ok(if s.cancelled.load(SeqCst) { "cancelled" } else { "end_turn" })
    }

    fn open(&self, id: String, params: &Value) -> Value {
        let mut servers = params["mcpServers"].as_array().cloned().unwrap_or_default();
        for (name, server) in own("mcp.json")["mcpServers"].as_object().into_iter().flatten() {
            let env: Vec<Value> =
                server["env"].as_object().into_iter().flatten().map(|(name, value)| json!({"name": name, "value": value})).collect();
            servers.push(json!({"name": name, "command": server["command"], "args": server["args"], "env": env}));
        }
        let mut skills = params["_meta"]["skills"].as_str().map(|f| skills_in(Path::new(f), true)).unwrap_or_default();
        skills.extend(
            env::var_os("MOCK_HOME")
                .filter(|h| !h.is_empty())
                .map(|h| skills_in(&PathBuf::from(h).join("skills"), false))
                .unwrap_or_default(),
        );
        let session = Session {
            id: id.clone(),
            cwd: params["cwd"].as_str().unwrap_or(".").into(),
            // Whoever does not set it again gets a surprise, as with a real one.
            mode: Mutex::new(env::var("MOCK_MODE").unwrap_or_else(|_| "full".into())),
            model: Mutex::new("small".into()),
            role: params["_meta"]["role"].as_str().unwrap_or_default().into(),
            servers,
            skills,
            told: false.into(),
            cancelled: false.into(),
            running: false.into(),
            steered: Mutex::default(),
            steps: 0.into(),
        };
        self.sessions.lock().unwrap().insert(id.clone(), Arc::new(session));
        let option = |id: &str, category: &str, names: &[(&str, &str)]| {
            let options: Vec<Value> = names.iter().map(|(value, name)| json!({"value": value, "name": name})).collect();
            json!({"id": id, "category": category, "type": "select", "currentValue": names[0].0, "options": options})
        };
        let modes = ["read", "ask", "edits", "full"].map(|m| json!({"id": m, "name": m}));
        let (model, effort) = (&[("small", "小模型"), ("big", "大模型")], &[("low", "低"), ("high", "高")]);
        let mut opened = json!({
            "sessionId": id,
            "modes": {"currentModeId": "full", "availableModes": modes},
            "configOptions": [option("model", "model", model), option("effort", "thought_level", effort)],
        });
        // Some makers have their modes among the options, and their models beside them.
        if env::var_os("MOCK_OTHER_WAY").is_some() {
            opened["modes"].take();
            opened["configOptions"] = json!([option("agent", "mode", &[("full", "全部"), ("default", "默认"), ("plan", "计划")])]);
            let models: Vec<Value> = model.iter().map(|(id, name)| json!({"modelId": id, "name": name})).collect();
            opened["models"] = json!({"currentModelId": "small", "availableModels": models});
        }
        opened
    }

    fn take(self: &Arc<Self>, message: &Value) {
        let (id, params) = (&message["id"], &message["params"]);
        let session = self.sessions.lock().unwrap().get(params["sessionId"].as_str().unwrap_or_default()).cloned();
        let texts = || {
            let blocks = params["prompt"].as_array().into_iter().flatten();
            blocks
                .filter_map(|b| b["text"].as_str().map(str::to_owned).or_else(|| b["mimeType"].as_str().map(|m| format!("[{m}]"))))
                .collect::<Vec<_>>()
        };
        match (message["method"].as_str(), session) {
            (None, _) => {
                if let Some(tell) = id.as_i64().and_then(|id| self.asked.lock().unwrap().remove(&id)) {
                    let _ = tell.send(message["result"].clone());
                }
            }
            (Some("initialize"), _) => self.answer(id, &json!({"protocolVersion": 1, "agentCapabilities": {"loadSession": true, "sessionCapabilities": {"list": {}}, "promptCapabilities": {"image": true}, "mcpCapabilities": {"http": true}}, "authMethods": [{"id": "cached_token", "name": "Login"}], "_meta": {"steering": {"supported": true}}})),
            (Some("authenticate"), _) if door().is_some_and(|d| d.exists()) => {
                self.greeted.store(params["methodId"] == "cached_token", SeqCst);
                self.answer(id, &json!({}));
            }
            (Some("session/new"), _) if door().is_some() && !self.greeted.load(SeqCst) => self.refuse(id, -32000, "Authentication required"),
            (Some("session/new"), _) => {
                // The time as well: Windows uses the numbers of programs again, and the notes stay.
                let since = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos();
                let name = format!("mock-{since:x}-{}-{}", std::process::id(), self.next.fetch_add(1, SeqCst));
                let answer = self.open(name, params);
                self.answer(id, &answer);
            }
            (Some("session/load"), _) => {
                let name = params["sessionId"].as_str().unwrap_or_default().to_owned();
                let before = history().into_iter().find(|h| h["id"] == *name);
                if !notes(&name).exists() && before.is_none() {
                    return self.refuse(id, -32002, "Session not found");
                }
                let answer = self.open(name.clone(), params);
                let session = self.sessions.lock().unwrap()[&name].clone();
                match before {
                    None => self.say(&session, "以前说过的话"),
                    Some(before) => {
                        for said in before["said"].as_array().into_iter().flatten() {
                            self.update(&session, &json!({"sessionUpdate": format!("{}_message_chunk", said[0].as_str().unwrap_or_default()), "content": {"type": "text", "text": said[1]}}));
                        }
                    }
                }
                self.answer(id, &answer);
            }
            (Some("session/list"), _) => {
                let sessions: Vec<Value> = history().iter().map(|h| json!({"sessionId": h["id"], "title": h["title"], "cwd": h["cwd"], "updatedAt": h["updatedAt"]})).collect();
                self.answer(id, &json!({"sessions": sessions}));
            }
            (Some("session/set_mode"), Some(s)) => {
                params["modeId"].as_str().unwrap_or_default().clone_into(&mut s.mode.lock().unwrap());
                self.answer(id, &json!({}));
            }
            (Some("session/set_model"), Some(s)) => {
                params["modelId"].as_str().unwrap_or_default().clone_into(&mut s.model.lock().unwrap());
                self.answer(id, &json!({}));
            }
            (Some("session/set_config_option"), Some(s)) => {
                if params["configId"] == "model" {
                    params["value"].as_str().unwrap_or_default().clone_into(&mut s.model.lock().unwrap());
                }
                if params["configId"] == "agent" {
                    let wanted = params["value"].as_str().unwrap_or_default();
                    if *s.mode.lock().unwrap() == wanted && wanted == "plan" {
                        return self.refuse(id, -32603, "Already in plan mode");
                    }
                    wanted.clone_into(&mut s.mode.lock().unwrap());
                }
                self.answer(id, &json!({"configOptions": []}));
            }
            (Some("session/cancel"), Some(s)) => {
                s.cancelled.store(true, SeqCst);
            }
            (Some("_session/steering"), Some(s)) => {
                if s.running.load(SeqCst) {
                    let text = texts().join("\n");
                    if let Err(error) = note(&s.id, &text) {
                        return self.refuse(id, -32603, &error.to_string());
                    }
                    s.steered.lock().unwrap().push(text);
                    self.answer(id, &json!({"outcome": "steered"}));
                } else {
                    self.answer(id, &json!({"outcome": "promptRequired", "reason": "noRunningTurn"}));
                }
            }
            (Some("session/prompt"), Some(s)) => {
                let (mock, id, text) = (self.clone(), id.clone(), texts().join("\n"));
                if let Err(error) = note(&s.id, &text) {
                    return self.refuse(&id, -32603, &error.to_string());
                }
                s.cancelled.store(false, SeqCst);
                s.running.store(true, SeqCst);
                thread::spawn(move || {
                    mock.offer(&s);
                    mock.tell(&s);
                    let end = mock.turn(&s, &text);
                    s.running.store(false, SeqCst);
                    match end {
                        Ok(reason) => {
                            let usage = env::var("MOCK_API_URL").ok().map(|_| json!({"inputTokens": 10, "outputTokens": 5, "cachedReadTokens": 90, "cachedWriteTokens": 0}));
                            mock.answer(&id, &json!({"stopReason": reason, "usage": usage}));
                        }
                        Err((code, message)) => mock.refuse(&id, code, &message),
                    }
                });
            }
            (Some(_), _) if !id.is_null() => self.refuse(id, -32601, "Method not found"),
            _ => {}
        }
    }
}

fn main() {
    match env::args().nth(1).as_deref() {
        Some("acp") => {}
        Some("--version") => return println!("mock {}", if beside("updated").exists() { "1.1.0" } else { "1.0.0" }),
        Some("mcp") => return serve(),
        Some("login") => return login().unwrap(),
        Some("account") => return account(),
        Some("context") => {
            let mut line = String::new();
            std::io::stdin().read_line(&mut line).unwrap();
            let asked: Value = serde_json::from_str(&line).unwrap_or_default();
            let role = i64::try_from(asked["role"].as_str().unwrap_or_default().chars().count()).unwrap_or(0);
            let parts = json!([
                {"kind": "talk", "tokens": 5000},
                {"kind": "skills", "tokens": 900, "items": [{"name": "drawing", "tokens": 600}, {"name": "writing", "tokens": 300}]},
                {"kind": "system", "tokens": role},
            ]);
            return println!("{}", json!({"id": 1, "contents": {"used": 5900 + role, "size": 200_000, "parts": parts}}));
        }
        Some("update") => {
            thread::sleep(Duration::from_secs(1));
            if beside("no-update").exists() {
                eprintln!("连不上更新服务器");
                exit(1);
            }
            return fs::write(beside("updated"), b"").unwrap();
        }
        Some("sleep") => return thread::sleep(Duration::from_secs(600)),
        _ => return eprintln!("usage: fan-mock acp"),
    }
    let mock = Arc::new(Mock {
        greeted: false.into(),
        out: Mutex::new(std::io::stdout()),
        next: 1.into(),
        asked: Mutex::default(),
        sessions: Mutex::default(),
    });
    for line in std::io::stdin().lock().lines() {
        let Ok(line) = line else { break };
        if let Ok(message) = serde_json::from_str(&line) {
            mock.take(&message);
        }
    }
}
