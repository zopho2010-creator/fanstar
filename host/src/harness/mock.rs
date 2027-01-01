//! A Harness for tests and for looking at pages without using up anybody's quota. Only there when FAN_MOCK names its program
//! (or several copies of it, separated as in PATH).
use std::{
    env,
    path::{Path, PathBuf},
};

use fan_protocol::{
    ApiAccess, Contents, Inventory, Permission, Quota, StepStatus,
    kit::{Item, ItemState, Source},
};
use reqwest::Url;
use serde_json::{Value, json};

use crate::room::Provider;

use super::{Adapter, Aside, Home, Job, Login, Note, Places, Question, Remembered, Seen, Shelf, Steer, Used, messages, server, status};

pub struct Mock(pub Vec<PathBuf>, pub bool);

/// The folder that stands for the settings of its user: `skills/`, `mcp.json` and `apps.json`.
fn own() -> PathBuf {
    env::var_os("FAN_MOCK_HOME").map(PathBuf::from).unwrap_or_default()
}

/// Beside those, `room` makes it a Harness that can work in a room: whom it asks there, and `login`, as whom.
fn in_room() -> Option<String> {
    std::fs::read_to_string(own().join("room")).ok()
}

impl Adapter for Mock {
    fn id(&self) -> &str {
        "mock"
    }
    fn name(&self) -> &str {
        "模拟"
    }
    fn programs(&self) -> Vec<PathBuf> {
        self.0.clone()
    }
    fn command(&self, program: &Path, _job: &Job) -> (PathBuf, Vec<String>) {
        (program.to_owned(), if self.1 { vec!["acp".into(), "--app".into()] } else { vec!["acp".into()] })
    }
    fn app(&self) -> Option<Box<dyn Adapter>> {
        let there = !self.1 && self.0.iter().any(|p| p.with_file_name("history-app.json").exists());
        there.then(|| Box::new(Self(self.0.clone(), true)) as Box<dyn Adapter>)
    }
    fn env(&self, _program: &Path, job: &Job) -> Vec<(&'static str, String)> {
        let mut out = vec![("MOCK_HOME", own().to_string_lossy().into())];
        out.extend(job.spec.context_limit.map(|limit| ("MOCK_LIMIT", limit.to_string())));
        if let Some(api) = job.api {
            out.extend([
                ("MOCK_API_URL", api.base_url.clone()),
                ("MOCK_API_KEY", api.key.clone()),
                ("MOCK_API_MODEL", job.spec.model.clone().unwrap_or_default()),
            ]);
        }
        out
    }
    fn hides(&self) -> &'static [&'static str] {
        &["MOCK_API", "MOCK_ACCOUNT", "MOCK_LIMIT"]
    }
    fn apis(&self) -> &'static [&'static str] {
        &["openai", "anthropic"]
    }
    fn mode(&self, permission: Permission, limited: bool) -> Option<&str> {
        Some(match permission {
            Permission::Read => "read",
            Permission::Edits if !limited => "edits",
            Permission::Full if !limited => "full",
            _ => "ask",
        })
    }
    fn opening(&self, job: &Job) -> Value {
        json!({"_meta": {"role": job.spec.role, "skills": job.kit.map(|k| k.join("skills"))}})
    }
    fn used(&self, call: &Value) -> Option<Used> {
        if let Some(name) = call["_meta"]["skill"].as_str() {
            return Some(Used { kind: "skill", name: name.into(), tool: String::new(), pack: call["_meta"]["given"] == true });
        }
        let (name, tool) = call["_meta"]["mcp"].as_str()?.split_once('/')?;
        Some(Used::server(name, tool))
    }
    fn parent<'a>(&self, update: &'a Value) -> Option<&'a str> {
        update["_meta"]["parent"].as_str()
    }
    fn compacting(&self, update: &Value) -> Option<StepStatus> {
        (update["_meta"]["compact"] == true).then(|| status(update))
    }
    fn shortens(&self) -> bool {
        own().join("shortens").exists()
    }
    fn aside(&self, method: &str, params: &Value) -> Option<Aside> {
        match method {
            "_mock/tasks" => Some(Aside::Tasks(super::tasks(&params["tasks"], "id"))),
            "_mock/begins" => Some(Aside::Begins),
            "_mock/ends" => Some(Aside::Ends),
            _ => None,
        }
    }
    fn parts(&self, program: &Path) -> Option<Vec<PathBuf>> {
        in_room().map(|_| vec![program.to_owned()])
    }
    fn looks_by_command(&self) -> bool {
        in_room().is_some()
    }
    fn provider(&self, _api: Option<&ApiAccess>, _account: Option<&Path>) -> Result<Provider, String> {
        let login = std::fs::read_to_string(own().join("login")).map_err(|_| "未登录")?;
        Ok(Provider { base: in_room().unwrap_or_default(), paths: &["/ask"], headers: vec![("authorization", format!("Bearer {login}"))] })
    }
    fn shelf(&self) -> Shelf {
        Shelf { skills: "skills", files: &[] }
    }
    fn inventory(&self, method: &str, params: &Value, _cwd: &Path) -> Option<Inventory> {
        if method != "_mock/inventory" {
            return None;
        }
        let item = |told: &Value| {
            let name = told["name"].as_str()?;
            let mut item = match told["kind"].as_str()? {
                "mcp" => server(name, Source::Machine),
                "app" => Item::new("app", name, Source::Account),
                "tool" => Item::new("tool", name, Source::Builtin),
                kind => Item::new(kind, name, if told["given"] == true { Source::Pack } else { Source::Machine }),
            };
            if told["failed"] == true {
                (item.state, item.note) = (ItemState::Failed, "无法连接".into());
            }
            item.tools = told["tools"].as_array().into_iter().flatten().filter_map(|t| t.as_str().map(str::to_owned)).collect();
            Some(item)
        };
        Some(Inventory { items: params["items"].as_array()?.iter().filter_map(item).collect(), unread: vec![], commands: vec![] })
    }
    fn places(&self) -> Places {
        Places { skills: vec![own().join("skills")], servers: vec![own().join("mcp.json")] }
    }
    /// `memory/<project>/*.md`, where `all` holds for all projects.
    fn remembered(&self) -> Vec<Remembered> {
        let list = |folder: PathBuf| std::fs::read_dir(folder).into_iter().flatten().flatten().map(|e| e.path()).collect::<Vec<_>>();
        let one = |folder: PathBuf| {
            let id = folder.file_name()?.to_string_lossy().to_string();
            Some(Remembered {
                project: (id != "all").then(|| folder.clone()),
                notes: list(folder).iter().filter_map(|f| Note::of(f)).collect(),
                id,
            })
        };
        list(own().join("memory")).into_iter().filter_map(one).collect()
    }
    fn words(&self) -> &'static [&'static str] {
        &["mock_only"]
    }
    fn steer(&self) -> Steer {
        Steer::Extension
    }
    fn ranges(&self) -> bool {
        true
    }

    fn account(&self, home: &Path) -> Option<Home> {
        Some(Home { env: vec![("MOCK_ACCOUNT", home.to_string_lossy().into())], ..Home::default() })
    }
    fn login(&self, _home: Option<&Path>) -> Option<Login> {
        Some(Login { args: vec!["login"], env: vec![], paste: true, code: false })
    }
    fn sign_in_page(&self, url: &Url) -> Option<Url> {
        (url.host_str() == Some("login.example.com")).then(|| url.clone())
    }
    fn questions(&self, _log: &Path) -> Vec<Question> {
        vec![Question { args: vec!["account".into()], talk: vec![json!({"id": 1, "method": "who"}), json!({"id": 2, "method": "left"})] }]
    }
    fn seen(&self, said: &str, _log: &str) -> Seen {
        let mut seen = Seen::default();
        for message in messages(said) {
            if message["id"] == 1 {
                (seen.signed_in, seen.who) = (Some(message["who"].is_string()), message["who"].as_str().map(str::to_owned));
            }
            if message["left"].is_array() {
                seen.quotas = serde_json::from_value::<Vec<Quota>>(message["left"].clone()).ok();
            }
        }
        seen
    }
    fn weigh(&self, job: &Job) -> Option<Question> {
        let told = json!({"id": 1, "talk": job.spec.native_id.as_ref()?, "role": job.spec.role});
        Some(Question { args: vec!["context".into()], talk: vec![told] })
    }
    fn weighed(&self, said: &str) -> Option<Contents> {
        serde_json::from_value(messages(said).find(|m| m["id"] == 1)?["contents"].clone()).ok()
    }
    fn update(&self) -> Option<&'static [&'static str]> {
        Some(&["update"])
    }
}
