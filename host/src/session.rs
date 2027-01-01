//! A Harness that is running with one conversation open.
use std::{
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

use fan_protocol::{Account, Choice, Command, Harness, Inventory, Kit, Limits, Permission, Place as Folder, Program, Spec};
use serde_json::{Value, json};
use tokio::{sync::mpsc, time::Instant};

use crate::{
    acp::{Acp, Event, RpcError},
    aside::Aloud,
    harness::{self, Adapter, Job, Steer},
    modes::Modes,
    proc,
    room::{self, Room},
    runs::Host,
};

const START: Duration = Duration::from_secs(90);
const QUICK: Duration = Duration::from_secs(30);
const SIGNED_OUT: i64 = -32000;
const USED_UP: i64 = -32003;

/// Why something did not work: a reason pages know, and the original words.
#[derive(Debug, Clone)]
pub struct Trouble {
    pub reason: &'static str,
    pub detail: String,
}
impl Trouble {
    pub fn new(reason: &'static str, detail: impl Into<String>) -> Self {
        Self { reason, detail: detail.into() }
    }
    pub fn from(adapter: &dyn Adapter, error: RpcError) -> Self {
        let reason = match error.code {
            SIGNED_OUT => "not_signed_in",
            USED_UP => "quota",
            _ => harness::reason(adapter, &error.message).unwrap_or("harness_failed"),
        };
        Self { reason, detail: error.message }
    }
}

pub struct Live {
    pub acp: Acp,
    pub events: mpsc::UnboundedReceiver<Event>,
    pub native_id: String,
    pub images: bool,
    pub steer: Steer,
    /// The conversation it was to continue is not there any more.
    pub lost: bool,
    /// What it was started for: only the same work goes on in it.
    pub key: String,
    pub used: Instant,
    /// It can reach MCP servers by an address.
    pub http: bool,
    /// What it said it has.
    pub inventory: Option<Inventory>,
    /// What can be typed there with a `/`.
    pub offers: Vec<Command>,
    /// What it said about the conversation itself when that was opened again, such as its name.
    pub told: Option<Value>,
    pub harness: String,
    pub cwd: PathBuf,
    /// What it does without having been asked just now.
    pub aloud: Aloud,
    /// Where it is closed in. It ends with this.
    pub room: Option<Room>,
    pub account: Option<String>,
    /// Nothing was said in it yet.
    pub fresh: bool,
    /// When commands ran, as `proc::now` counts: a program that began then and still runs was wanted by somebody.
    pub commands: Vec<(u64, u64)>,
    /// The Harness itself, and what was there before anything was said.
    program: PathBuf,
    with_it: Vec<proc::Proc>,
    lists: bool,
    options: Value,
    /// The models of one that tells them apart from the options.
    models: Value,
    modes: Modes,
    /// What it is called, and its version.
    about: Value,
}

fn option<'a>(options: &'a Value, category: &str) -> Option<&'a Value> {
    options.as_array()?.iter().find(|o| o["category"] == category)
}
/// The model that is set in these options.
pub fn model_in(options: &Value) -> Option<&str> {
    option(options, "model")?["currentValue"].as_str().filter(|m| !m.is_empty())
}
/// The choices of an option. In groups each keeps the name of its own.
fn choices(option: &Value) -> Vec<Choice> {
    let choice = |o: &Value, group: &str| {
        let id = o["value"].as_str()?.to_owned();
        Some(Choice { name: o["name"].as_str().unwrap_or(&id).to_owned(), group: group.chars().take(60).collect(), id })
    };
    let one = |o: &Value| match o["options"].as_array() {
        Some(inner) => inner.iter().filter_map(|i| choice(i, o["name"].as_str().unwrap_or_default().trim())).collect(),
        None => choice(o, "").into_iter().collect::<Vec<_>>(),
    };
    option["options"].as_array().into_iter().flatten().flat_map(one).collect()
}

/// Starts a Harness and greets it. Gives what it says about itself.
pub async fn greet(adapter: &dyn Adapter, program: &Path, job: &Job<'_>) -> Result<(Acp, mpsc::UnboundedReceiver<Event>, Value), Trouble> {
    let broken = |e| Trouble::from(adapter, e);
    let (acp, events) = Acp::start(harness::command(adapter, program, job)).await.map_err(broken)?;
    let hello = json!({
        "protocolVersion": 1,
        "clientInfo": {"name": "fan-host", "version": env!("CARGO_PKG_VERSION")},
        // What it does not have is said as well: some want to hear it.
        "clientCapabilities": {"elicitation": {"form": {}}, "fs": {"readTextFile": false, "writeTextFile": false}, "terminal": false},
    });
    let info = acp.request("initialize", hello, START).await.map_err(broken)?;
    Ok((acp, events, info))
}
/// What a conversation is begun or continued with.
pub fn opening(adapter: &dyn Adapter, job: &Job<'_>) -> Value {
    let mut base = json!({"cwd": job.cwd, "mcpServers": job.servers});
    if adapter.folders() {
        base["additionalDirectories"] = json!(job.dirs);
    }
    if let (Some(base), Value::Object(own)) = (base.as_object_mut(), adapter.opening(job)) {
        base.extend(own);
    }
    base
}

impl Live {
    pub async fn open(adapter: &dyn Adapter, program: &Path, job: &Job<'_>, key: String) -> Result<Self, Trouble> {
        let broken = |e| Trouble::from(adapter, e);
        let (acp, mut events, info) = greet(adapter, program, job).await?;
        let offered = |id: &&String| info["authMethods"].as_array().into_iter().flatten().any(|m| m["id"] == ***id);
        if job.api.is_none()
            && let Some(method) = adapter.takes_login().iter().find(offered)
        {
            let took = acp.request("authenticate", json!({"methodId": method}), QUICK).await;
            took.map_err(|e| Trouble::new("not_signed_in", e.message))?;
        }
        let can = &info["agentCapabilities"];
        let http = can["mcpCapabilities"]["http"] == true;
        let servers: Vec<&Value> = job.servers.iter().filter(|s| http || s["type"] != "http").collect();
        let mut base = opening(adapter, job);
        base["mcpServers"] = json!(servers);
        acp.keep_secret(&base["mcpServers"]);
        let mut lost = false;
        let mut opened = None;
        if let Some(id) = &job.spec.native_id {
            let mut load = base.clone();
            load["sessionId"] = json!(id);
            // Some can only go on, without saying again what was said.
            let method = if can["loadSession"] == true { "session/load" } else { "session/resume" };
            match acp.request(method, load, START).await {
                Ok(mut answer) => {
                    answer["sessionId"] = json!(id);
                    opened = Some(answer);
                }
                // It answered that it cannot. Without an answer nothing is known, and nothing is begun anew.
                Err(error) if error.code != 0 && error.code != SIGNED_OUT => {
                    tracing::warn!("conversation {id} cannot be continued: {}", error.message);
                    lost = true;
                }
                Err(error) => return Err(broken(error)),
            }
        }
        let fresh = opened.is_none();
        let opened = match opened {
            Some(opened) => opened,
            None => acp.request("session/new", base, START).await.map_err(broken)?,
        };
        let Some(native_id) = opened["sessionId"].as_str().map(str::to_owned) else {
            return Err(Trouble::new("harness_failed", "没有给出会话编号"));
        };
        // Everything said so far repeats the old conversation.
        let (mut inventory, mut told, mut offers) = (None, None, vec![]);
        while let Ok(event) = events.try_recv() {
            match event {
                Event::Note { method, params } => inventory = adapter.inventory(&method, &params, job.cwd).or(inventory),
                Event::Update(update) if update["update"]["sessionUpdate"] == "session_info_update" => told = Some(update),
                Event::Update(update) => offers = harness::commands(adapter, &update).unwrap_or(offers),
                _ => {}
            }
        }
        let steer = match adapter.steer() {
            Steer::Extension if info["_meta"]["steering"]["supported"] != true => Steer::No,
            steer => steer,
        };
        let images = can["promptCapabilities"]["image"] == true;
        let lists = can["sessionCapabilities"]["list"].is_object();
        let (options, models, modes) = (opened["configOptions"].clone(), opened["models"].clone(), Modes::of(&opened));
        let (harness, account) = (adapter.id().to_owned(), job.spec.account.clone());
        let with_it = proc::descendants(acp.pid);
        Ok(Self {
            acp,
            events,
            native_id,
            images,
            steer,
            lost,
            key,
            used: Instant::now(),
            http,
            inventory,
            offers,
            told,
            harness,
            cwd: job.cwd.to_owned(),
            aloud: Aloud::default(),
            room: None,
            account,
            fresh,
            commands: vec![],
            program: program.canonicalize().unwrap_or_else(|_| program.to_owned()),
            with_it,
            lists,
            options,
            models,
            modes,
            about: info["agentInfo"].clone(),
        })
    }

    /// A command left something running, such as a server the owner wanted to look at.
    pub fn background(&self) -> bool {
        if self.aloud.busy() {
            return true;
        }
        if self.commands.is_empty() {
            return false;
        }
        // A Harness runs itself once more as a helper, for searching for example. That was no command, and ends with it.
        let itself = |pid: u32| proc::image(pid).and_then(|i| i.canonicalize().ok()).is_some_and(|i| i == self.program);
        let then = |p: &proc::Proc| !self.with_it.contains(p) && self.commands.iter().any(|(from, to)| (*from..=*to).contains(&p.started));
        proc::family(self.acp.pid).iter().any(|(p, parent)| then(p) && !(itself(p.pid) && itself(*parent)))
    }

    /// The request that puts it into the mode for this permission, if it has one.
    pub fn change_mode(&self, adapter: &dyn Adapter, permission: Permission, limited: bool) -> Option<(&'static str, Value)> {
        self.mode_for(adapter, permission, limited).map(|mode| self.modes.change(&self.native_id, mode))
    }
    fn mode_for<'a>(&'a self, adapter: &'a dyn Adapter, permission: Permission, limited: bool) -> Option<&'a str> {
        let guess = || self.modes.guess(permission, limited).filter(|_| adapter.guesses());
        adapter.mode(permission, limited).or_else(guess)
    }
    fn permissions(&self, adapter: &dyn Adapter) -> Vec<Permission> {
        use Permission::{Ask, Edits, Full, Read};
        let told = adapter.permissions();
        let can = |p: Permission| match p {
            _ if !adapter.guesses() => told.contains(&p) || adapter.mode(p, false).is_some_and(|m| self.modes.has(m)),
            _ if !told.is_empty() => told.contains(&p),
            Read => self.modes.looks(),
            Full => true,
            // Without a mode in which it asks nobody knows whether it ever does, and what is chosen here has to be kept.
            Ask | Edits => self.modes.guess(p, false).is_some(),
        };
        [Read, Ask, Edits, Full].into_iter().filter(|p| can(*p)).collect()
    }

    /// Set for every run, also when a conversation is continued: what was left from last time is never trusted.
    pub async fn prepare(&self, adapter: &dyn Adapter, spec: &Spec, limited: bool) -> Result<(), Trouble> {
        if let Some(mode) = self.mode_for(adapter, spec.permission, limited) {
            let into = async |mode: &str| {
                let (method, set) = self.modes.change(&self.native_id, mode);
                self.acp.request(method, set, QUICK).await
            };
            let mut set = into(mode).await;
            // Some refuse the mode they are in already. Out of it and in again it is certain which one it is.
            if set.is_err()
                && let Some(other) = self.modes.other(mode)
                && into(other).await.is_ok()
            {
                set = into(mode).await;
            }
            set.map_err(|e| Trouble::from(adapter, e))?;
        }
        if let (Some(model), None, None) = (&spec.model, option(&self.options, "model"), &spec.api)
            && self.models["availableModels"].is_array()
        {
            let set = json!({"sessionId": self.native_id, "modelId": model});
            self.acp.request("session/set_model", set, QUICK).await.map_err(|e| Trouble::from(adapter, e))?;
        }
        for (category, wanted) in [("model", &spec.model), ("thought_level", &spec.effort)] {
            // The model of an API is none of those it offers: it was started for that one.
            if spec.api.is_some() && category == "model" {
                continue;
            }
            let (Some(value), Some(option)) = (wanted, option(&self.options, category)) else { continue };
            let set = json!({"sessionId": self.native_id, "configId": option["id"], "value": value});
            self.acp.request("session/set_config_option", set, QUICK).await.map_err(|e| Trouble::from(adapter, e))?;
        }
        Ok(())
    }

    fn describe(&self, harness: &mut Harness, adapter: &dyn Adapter) {
        let (model, effort) = (option(&self.options, "model"), option(&self.options, "thought_level"));
        let current = |o: Option<&Value>| o.and_then(|o| o["currentValue"].as_str()).filter(|v| !v.is_empty()).map(str::to_owned);
        harness.models = model.map(choices).unwrap_or_default();
        harness.model = current(model);
        if model.is_none() {
            let text = |v: &Value| v.as_str().map(str::to_owned);
            let one = |m: &Value| {
                Some(Choice { id: text(&m["modelId"])?, name: text(&m["name"]).or(text(&m["modelId"]))?, group: String::new() })
            };
            harness.models = self.models["availableModels"].as_array().into_iter().flatten().filter_map(one).collect();
            harness.model = text(&self.models["currentModelId"]);
        }
        harness.efforts = effort.map(choices).unwrap_or_default();
        harness.effort = current(effort);
        harness.permissions = self.permissions(adapter);
        if harness.custom {
            // The one it was given stands. `--version` may have been answered by whatever starts it, such as npx.
            let word =
                |name: &str| self.about[name].as_str().map(|w| w.trim().chars().take(60).collect::<String>()).filter(|w| !w.is_empty());
            if harness.name == harness.id {
                harness.name = word("title").or(word("name")).unwrap_or_else(|| harness.id.clone());
            }
            harness.version = word("version").unwrap_or_else(|| std::mem::take(&mut harness.version));
        }
        harness.history = self.lists;
        harness.steer = self.steer != Steer::No;
    }
}

/// Work for nobody: enough to start it and look.
pub fn nobody(adapter: &dyn Adapter, account: Option<String>) -> Spec {
    Spec {
        chat_id: String::new(),
        bot_id: String::new(),
        session_id: "probe".into(),
        native_id: None,
        harness: adapter.id().into(),
        model: None,
        effort: None,
        permission: Permission::Ask,
        role: String::new(),
        place: Folder::Own("bots/probe".into()),
        limits: Limits { commands: true, range: None },
        worktree: None,
        shared: None,
        kit: Kit::default(),
        api: None,
        account,
        talk: false,
        room: false,
        alone: false,
        context_limit: None,
    }
}

async fn version(adapter: &dyn Adapter, program: &Path) -> Option<String> {
    let mut command = harness::run(adapter, program, None);
    proc::hidden(command.arg("--version")).stdout(std::process::Stdio::piped());
    let child = proc::start(command).await.ok()?;
    let output = tokio::time::timeout(Duration::from_secs(20), child.wait_with_output()).await.ok()?.ok()?;
    let text = String::from_utf8_lossy(&output.stdout).into_owned();
    text.split_whitespace().find(|w| w.starts_with(|c: char| c.is_ascii_digit())).map(str::to_owned)
}

impl Host {
    /// One that will do for what does not depend on it. None: the login of the computer itself.
    pub fn any_account(&self, harness: &str) -> Option<String> {
        let accounts: Vec<Account> = self.kept(|k| k.accounts.get(harness).cloned()).unwrap_or_default();
        let one = accounts.iter().find(|a| a.id.is_empty() && a.state != "signed_out").or(accounts.iter().find(|a| a.state == "ready"));
        one.map(|a| a.id.clone()).filter(|id| !id.is_empty())
    }
}

/// What one Harness on this computer can do. What cannot be read now keeps what was read last time.
pub async fn look(host: &Arc<Host>, adapter: &dyn Adapter, old: Option<&Harness>) -> Option<Harness> {
    let copies = harness::copies(adapter);
    let mut now = Harness {
        id: adapter.id().into(),
        name: adapter.name().into(),
        state: "ready".into(),
        ranges: adapter.ranges(),
        shortens: adapter.shortens(),
        apis: adapter.apis().iter().map(|p| (*p).to_owned()).collect(),
        login: adapter.login(None).is_some(),
        many: adapter.account(Path::new("")).is_some(),
        updates: adapter.update().is_some(),
        remembered: adapter.remembered().iter().map(|r| r.notes.len()).sum(),
        custom: harness::custom::is_custom(adapter.id()),
        ..Harness::default()
    };
    for path in &copies {
        let path_text = path.to_string_lossy().to_string();
        let before = || old.and_then(|o| o.programs.iter().find(|p| p.path == path_text)).map(|p| p.version.clone());
        let version = version(adapter, path).await.or_else(before).unwrap_or_default();
        now.programs.push(Program { path: path_text, version });
    }
    let program = match host.locate(adapter) {
        harness::Place::Missing => return None,
        harness::Place::Incomplete(note) => {
            (now.state, now.note) = ("missing_part".into(), note);
            return Some(now);
        }
        harness::Place::At(program) => program,
    };
    now.program = Some(program.to_string_lossy().into());
    now.rooms = room::HERE && adapter.parts(&program).is_some();
    now.version = now.programs.iter().find(|p| Some(&p.path) == now.program.as_ref()).map(|p| p.version.clone()).unwrap_or_default();
    if let Some(note) = adapter.lacks(&now.version) {
        (now.state, now.note) = ("missing_part".into(), note);
        return Some(now);
    }
    let gate = host.gate(adapter.id());
    let _in_use = gate.read().await;
    let account = host.any_account(adapter.id());
    let folder = host.furnished(adapter, account.as_deref()).unwrap_or_default();
    let probe = host.setup.data.join("probe").join(adapter.id());
    let _ = std::fs::create_dir_all(&probe);
    let spec = nobody(adapter, account);
    let job = Job {
        spec: &spec,
        cwd: &probe,
        dirs: &[],
        temp: &probe,
        log: &probe.join("harness.log"),
        servers: &[],
        kit: None,
        api: None,
        account: folder.as_deref(),
        room: None,
    };
    match Live::open(adapter, &program, &job, String::new()).await {
        Ok(live) => live.describe(&mut now, adapter),
        Err(trouble) => {
            tracing::warn!("{}: {} {}", adapter.id(), trouble.reason, trouble.detail);
            if let Some(old) = old {
                now = Harness {
                    models: old.models.clone(),
                    model: old.model.clone(),
                    efforts: old.efforts.clone(),
                    effort: old.effort.clone(),
                    permissions: old.permissions.clone(),
                    steer: old.steer,
                    history: old.history,
                    ..now
                };
            }
            now.state = if trouble.reason == "not_signed_in" { "signed_out" } else { "failed" }.into();
            now.note = trouble.detail.chars().take(300).collect();
            if now.custom && trouble.reason == "not_signed_in" {
                now.note = if now.login { String::new() } else { "请在电脑上打开该程序并登录，然后重新检查".into() };
            }
        }
    }
    Some(now)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_model_in_a_group_keeps_whose_it_is() {
        let plain = json!({"value": "small", "name": "Small"});
        let groups = json!({"options": [plain, {"group": "ds", "name": "DeepSeek", "options": [{"value": "ds:flash", "name": "flash"}, {"value": "ds:pro"}]}]});
        let found: Vec<_> = choices(&groups).into_iter().map(|c| (c.id, c.name, c.group)).collect();
        let want = [("small", "Small", ""), ("ds:flash", "flash", "DeepSeek"), ("ds:pro", "ds:pro", "DeepSeek")];
        assert_eq!(found, want.map(|(id, name, group)| (id.into(), name.into(), group.into())));
        // Whose they are is told to the owner only.
        let harness = Harness { models: choices(&groups), ..Harness::default() };
        assert!(harness.for_others().models.iter().all(|m| m.group.is_empty() && !m.name.is_empty()));
    }
}
