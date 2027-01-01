//! `fan-host tools`: what a Harness starts to reach fan's own tools (Model Context Protocol over stdin and stdout).
//! It only passes on: which tools there are and what they do is known by the gateway, so new ones need no update here.
use std::{
    env,
    path::{Path, PathBuf},
    time::Duration,
};

use fan_protocol::tools_token;
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

use crate::{
    look::Look,
    range::{Folders, Kind},
    setup::{Res, Setup, sha256, text},
};

const MOST: u64 = 2 << 20;

/// The server as the Agent Client Protocol wants it described. The token is only good for this conversation.
pub fn server(setup: &Setup, secret: &str, session_id: &str, folder: &Path, files: &Path) -> Value {
    let token = tools_token(&sha256(secret.as_bytes()), session_id);
    let given = [
        ("FAN_TOOLS_URL", setup.url("tools")),
        ("FAN_TOOLS_KEY", format!("{session_id}.{token}")),
        ("FAN_TOOLS_FOLDER", folder.to_string_lossy().into()),
        ("FAN_TOOLS_FILES", files.to_string_lossy().into()),
        ("FAN_TOOLS_DATA", setup.data.to_string_lossy().into()),
    ];
    let given = given.map(|(name, value)| json!({"name": name, "value": value}));
    json!({"name": "fan", "command": env::current_exe().unwrap_or_else(|_| "fan-host".into()), "args": ["tools"], "env": given})
}

pub struct Tools {
    http: reqwest::Client,
    url: String,
    key: String,
    folder: PathBuf,
    /// What was sent to this conversation, and where plugins are written.
    files: PathBuf,
    data: PathBuf,
    /// It answers a room.
    closed: bool,
    /// For who cannot look at files by itself there.
    look: Option<Look>,
    ahead: i16,
    known: Value,
}

impl Tools {
    /// For a room: here instead of in a program of its own.
    pub fn closed(setup: &Setup, secret: &str, session_id: &str, folder: &Path, files: &Path, look: Option<Look>) -> Res<Self> {
        let token = tools_token(&sha256(secret.as_bytes()), session_id);
        Ok(Self {
            http: reqwest::Client::builder().redirect(reqwest::redirect::Policy::none()).build().map_err(text)?,
            url: setup.url("tools"),
            key: format!("{session_id}.{token}"),
            folder: folder.to_owned(),
            files: files.to_owned(),
            data: setup.data.clone(),
            closed: true,
            look,
            ahead: time::UtcOffset::current_local_offset().map_or(0, time::UtcOffset::whole_minutes),
            known: Value::Null,
        })
    }
    /// What it answers, or why not and whether the gateway said so.
    async fn ask(&self, request: reqwest::RequestBuilder) -> Result<String, (String, bool)> {
        let request = request.bearer_auth(&self.key).header("x-offset", self.ahead).timeout(Duration::from_secs(60));
        let answer = request.send().await.map_err(|e| (format!("无法连接繁星：{}", e.without_url()), false))?;
        let status = answer.status();
        let said = answer.text().await.map_err(|e| (e.without_url().to_string(), false))?;
        if status.is_success() {
            return Ok(said);
        }
        let why = serde_json::from_str::<Value>(&said).ok().and_then(|v| v["message"].as_str().map(str::to_owned));
        Err((why.unwrap_or_else(|| "繁星未能完成操作".into()), status.is_client_error()))
    }
    async fn list(&mut self) -> Res<Value> {
        let mut list = match self.ask(self.http.get(&self.url)).await {
            Ok(said) => serde_json::from_str(&said).map_err(text)?,
            Err(_) if self.look.is_some() => json!({"tools": []}), // looking at files needs no gateway
            Err((why, _)) => return Err(why),
        };
        self.known = list["tools"].as_array().filter(|t| !t.is_empty()).map_or(Value::Null, |t| json!(t));
        for tool in list["tools"].as_array_mut().into_iter().flatten() {
            for field in tool["inputSchema"]["properties"].as_object_mut().into_iter().flat_map(serde_json::Map::values_mut) {
                if let Some(f) = field.as_object_mut() {
                    // In a folder of the user it may not write, or would have to ask.
                    if let Some(about) = f.get("description").and_then(Value::as_str).filter(|_| f.contains_key("x-file")) {
                        let about = format!("{about}。优先写在 {} 里，不需要确认", self.files.display());
                        f.insert("description".into(), json!(about));
                    }
                    f.retain(|name, _| !name.starts_with("x-"));
                }
            }
        }
        if let (Some(all), Some(_)) = (list["tools"].as_array_mut(), &self.look) {
            all.extend(crate::look::tools());
        }
        Ok(json!({"tools": list["tools"]}))
    }

    fn folders(&self) -> Folders {
        Folders { write: vec![self.folder.clone(), self.files.clone()], read: vec![] }
    }
    /// Only files of the folder it works in, wherever a link may lead: somebody else could have asked for it.
    fn read(&self, path: &str) -> Res<String> {
        use std::io::Read;
        let full = self.folder.join(path);
        let Some(mut file) = self.folders().open(&full, &self.folder) else {
            return Err(match self.folders().allow(Kind::Change, std::slice::from_ref(&full), &self.folder) {
                true => format!("无法打开 {path}"),
                false => format!("只能用工作目录或 {} 里的文件：{path}", self.files.display()),
            });
        };
        if file.metadata().map_err(|e| format!("无法打开 {path}：{e}"))?.len() > MOST {
            return Err(format!("{path} 超过 2 MB"));
        }
        let mut said = String::new();
        file.read_to_string(&mut said).map_err(|e| format!("无法读取 {path}：{e}"))?;
        Ok(said)
    }
    /// Each file is copied, and only then the gateway hears of it: it decides whether that may be sent.
    async fn hand_over(&self, name: &str, files: &[String]) -> Res<String> {
        if files.is_empty() {
            return Err("请写明要发送的文件".into());
        }
        let folders = self.folders();
        let (mut said, mut wrong) = (Vec::new(), Vec::new());
        for file in files {
            let path = self.folder.join(file);
            let own = folders.open(&path, &self.folder);
            let inside = own.is_some();
            // Its own folder holds the credential of this computer. What a room may not see it cannot send either.
            if !inside && (self.closed || crate::range::inside(&path, &self.data, &self.data)) {
                wrong.push(format!("{file} 不能发送"));
                continue;
            }
            let data = self.data.clone();
            let kept = tokio::task::spawn_blocking(move || match own {
                Some(file) => crate::sent::keep_open(&data, &crate::sent::named(&path), file),
                None => crate::sent::keep(&data, &path),
            })
            .await
            .map_err(text)?;
            let mut about = match kept {
                Ok(about) => about,
                Err(why) => {
                    wrong.push(why);
                    continue;
                }
            };
            about["inside"] = json!(inside);
            match self.post(name, &about).await {
                Ok(done) => said.push(done),
                Err((why, refused)) => {
                    // Without an answer it may have been sent all the same.
                    if refused {
                        crate::sent::drop_one(&self.data, about["held"].as_str().unwrap_or_default());
                    }
                    wrong.push(why);
                }
            }
        }
        let all = said.iter().chain(&wrong).map(String::as_str).collect::<Vec<_>>().join("\n");
        if said.is_empty() { Err(all) } else { Ok(all) }
    }
    async fn post(&self, name: &str, args: &Value) -> Result<String, (String, bool)> {
        self.ask(self.http.post(format!("{}/{name}", self.url)).json(args)).await
    }
    async fn call(&mut self, name: &str, mut args: Value) -> Res<String> {
        if let Some(look) = self.look.take() {
            let (which, asked) = (name.to_owned(), args.clone());
            // It reads files, and searching can take a while.
            let (done, look) = tokio::task::spawn_blocking(move || (look.call(&which, &asked), look)).await.map_err(text)?;
            self.look = Some(look);
            if let Some(done) = done {
                return done;
            }
        }
        if self.known.is_null() {
            self.list().await?;
        }
        let tool =
            self.known.as_array().into_iter().flatten().find(|t| t["name"] == name).ok_or_else(|| format!("没有 {name} 这个工具"))?;
        let sends = tool["inputSchema"]["properties"].as_object().into_iter().flatten().find(|(_, about)| about["x-send"] == true);
        if let Some((field, _)) = sends {
            let files: Vec<String> = match &args[field] {
                Value::String(one) => vec![one.clone()],
                many => serde_json::from_value(many.clone()).map_err(|_| "请写明要发送的文件")?,
            };
            return self.hand_over(name, &files).await;
        }
        for (field, about) in tool["inputSchema"]["properties"].as_object().into_iter().flatten() {
            if let (Some(goes_in), Some(path)) = (about["x-file"].as_str(), args[field].as_str().filter(|p| !p.is_empty())) {
                let read = self.read(path)?;
                args[goes_in] = json!(read);
            }
        }
        self.post(name, &args).await.map_err(|(why, _)| why)
    }

    pub async fn answer(&mut self, message: &Value) -> Option<Value> {
        let (id, params) = (message.get("id")?, &message["params"]);
        let result = match message["method"].as_str()? {
            "initialize" => Ok(json!({
                "protocolVersion": params["protocolVersion"].as_str().unwrap_or("2025-06-18"),
                "capabilities": {"tools": {}},
                "serverInfo": {"name": "fan", "title": "繁星", "version": env!("CARGO_PKG_VERSION")},
            })),
            "ping" => Ok(json!({})),
            "tools/list" => self.list().await,
            "tools/call" => {
                let done = self.call(params["name"].as_str().unwrap_or_default(), params["arguments"].clone()).await;
                let (said, failed) = match done {
                    Ok(said) => (said, false),
                    Err(why) => (why, true),
                };
                Ok(json!({"content": [{"type": "text", "text": said}], "isError": failed}))
            }
            _ => return Some(json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32601, "message": "Method not found"}})),
        };
        Some(match result {
            Ok(result) => json!({"jsonrpc": "2.0", "id": id, "result": result}),
            Err(why) => json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32603, "message": why}}),
        })
    }
}

pub async fn serve(ahead: i16) -> Res<()> {
    let given = |name: &str| env::var(name).map_err(|_| "这个命令由繁星自己启动".to_owned());
    let http = reqwest::Client::builder().redirect(reqwest::redirect::Policy::none()).build().map_err(text)?;
    let mut tools = Tools {
        http,
        url: given("FAN_TOOLS_URL")?,
        key: given("FAN_TOOLS_KEY")?,
        folder: given("FAN_TOOLS_FOLDER")?.into(),
        files: given("FAN_TOOLS_FILES")?.into(),
        data: given("FAN_TOOLS_DATA")?.into(),
        closed: false,
        look: None,
        ahead,
        known: Value::Null,
    };
    let (mut lines, mut out) = (BufReader::new(tokio::io::stdin()).lines(), tokio::io::stdout());
    while let Some(line) = lines.next_line().await.map_err(text)? {
        let Ok(message) = serde_json::from_str::<Value>(&line) else { continue };
        if let Some(answer) = tools.answer(&message).await {
            out.write_all(format!("{answer}\n").as_bytes()).await.map_err(text)?;
            out.flush().await.map_err(text)?;
        }
    }
    Ok(())
}
