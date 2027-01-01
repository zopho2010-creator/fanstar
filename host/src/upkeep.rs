//! What the owner sets about the Harnesses here, bringing them up to date, and bringing this program itself up to date.
//!
//! The new version of this program is put beside the old one (`new/`, complete once `new/ready` is there). When nothing is under
//! way this program ends with `RESTART`; `fan-watch` exchanges the files, starts the new one, and takes the old one back if the
//! new one does not reach the gateway (`good`).
use std::{
    collections::{BTreeMap, BTreeSet},
    env, fs,
    path::{Path, PathBuf},
    process::{Stdio, exit},
    sync::{Arc, MutexGuard, PoisonError},
    time::Duration,
};

use fan_protocol::{Account, Choice, Harness, HostError, Update};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::{
    io::{AsyncRead, AsyncReadExt},
    sync::{RwLock, mpsc},
    time::{Instant, timeout},
};

use crate::{
    accounts::SignIn,
    git::fail,
    harness::{self, Adapter},
    proc,
    runs::Host,
    setup::{sha256, text, write_whole},
};

type Res<T> = Result<T, HostError>;

/// "Exchange the files and start me again", said to `fan-watch`.
const RESTART: i32 = 75;
/// The client for Windows, its name until 2027 (it renames itself when it is started), and what makes such a computer the server.
const WINDOW: [&str; 4] = ["fanstar.exe", "fanxing.exe", "WebView2Loader.dll", "fan-server.exe"];
const UPDATE: Duration = Duration::from_secs(15 * 60);

/// Live state of a Harness update, kept after completion so leaving and re-entering the page still shows the outcome.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HarnessUpdate {
    pub running: bool,
    pub note: String,
}

/// What is set here and not on the gateway, because it is about this computer.
#[derive(Default, Serialize, Deserialize)]
pub struct Kept {
    #[serde(default)]
    pub hidden: BTreeSet<String>,
    /// The copy to use, where there are several.
    #[serde(default)]
    pub programs: BTreeMap<String, String>,
    #[serde(default)]
    pub accounts: BTreeMap<String, Vec<Account>>,
}

fn locked<T>(mutex: &std::sync::Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The folder this program was installed in, if `fan-watch` looks after it.
fn installed() -> Option<PathBuf> {
    env::var_os("FAN_WATCH")?;
    env::current_exe().ok()?.parent().map(Path::to_owned)
}
fn exe(name: &str) -> String {
    format!("{name}{}", env::consts::EXE_SUFFIX)
}

/// The SHA-256 of this program, to compare with the one the gateway hands out.
pub fn build() -> String {
    env::current_exe().and_then(fs::read).map(|program| sha256(&program)).unwrap_or_default()
}
/// What lies in the folder it was installed in and is handed out by the gateway as well, with the sums.
pub fn files() -> BTreeMap<String, String> {
    let Some(folder) = installed() else { return BTreeMap::new() };
    let names = [exe("fan-host"), exe("fan-watch")].into_iter().chain(WINDOW.map(Into::into));
    let there = names.map(|name| (folder.join(&name), name));
    let lock = (folder.join("adapters/package-lock.json"), "package-lock.json".to_owned());
    there.chain([lock]).filter_map(|(path, name)| Some((name, sha256(&fs::read(path).ok()?)))).collect()
}
/// Said by the version before this one: the last update did not work.
pub fn taken_back() -> Option<Update> {
    let there = installed()?.join("taken_back").exists();
    there.then(|| Update { state: "failed".into(), note: "新版本启动或连接失败，已恢复原版本".into() })
}
/// It works: `fan-watch` does not take this version back any more.
pub fn is_good() {
    if let Some(folder) = installed().filter(|f| f.join("trial").exists()) {
        let _ = fs::write(folder.join("good"), b"");
    }
}

impl Host {
    pub fn kept<T>(&self, read: impl FnOnce(&Kept) -> T) -> T {
        read(&locked(&self.kept))
    }
    pub fn change_kept(&self, change: impl FnOnce(&mut Kept)) {
        let mut kept = locked(&self.kept);
        change(&mut kept);
        if let Err(error) = self.journal.set_note("kept", &*kept) {
            tracing::warn!("{error}");
        }
        drop(kept);
        self.news.notify_one();
    }
    pub fn sign_ins(&self) -> MutexGuard<'_, BTreeMap<String, SignIn>> {
        locked(&self.sign_ins)
    }

    /// Whoever works with a Harness (or one account of it) reads; whoever replaces or removes it writes.
    pub fn gate(&self, what: &str) -> Arc<RwLock<()>> {
        locked(&self.gates).entry(what.to_owned()).or_default().clone()
    }
    pub fn locate(&self, adapter: &dyn Adapter) -> harness::Place {
        let chosen = self.kept(|k| k.programs.get(adapter.id()).cloned());
        harness::locate(adapter, chosen.as_deref())
    }

    /// The Harnesses with everything that is set about them.
    pub fn found(&self) -> Vec<Harness> {
        let mut list = locked(&self.harnesses).clone();
        let updating = locked(&self.updating).clone();
        let at =
            i64::try_from(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_millis()).unwrap_or(0);
        self.kept(|kept| {
            for h in &mut list {
                h.hidden = kept.hidden.contains(&h.id);
                h.accounts = kept.accounts.get(&h.id).cloned().unwrap_or_default();
                for quota in h.accounts.iter_mut().flat_map(|a| &mut a.quotas) {
                    normalize_quota(quota, at);
                    quota.models = models_of(&quota.group, &h.models);
                }
                if let Some(state) = updating.get(&h.id) {
                    (h.updating, h.update_note) = (state.running, state.note.clone());
                }
            }
        });
        list
    }

    /// `hidden` and which copy of its program is used.
    pub async fn set_harness(self: &Arc<Self>, id: &str, args: &Value) -> Res<Value> {
        let adapter = harness::by_id(id).ok_or_else(|| fail("not_found", "电脑上未安装", id))?;
        let mut look = false;
        if let Some(path) = args["program"].as_str() {
            if !harness::copies(&*adapter).iter().any(|p| p.to_string_lossy() == path) {
                return Err(fail("not_found", "该程序副本已不存在", path));
            }
            self.change_kept(|k| drop(k.programs.insert(id.into(), path.into())));
            look = true;
        }
        if let Some(hidden) = args["hidden"].as_bool() {
            self.change_kept(|k| drop(if hidden { k.hidden.replace(id.into()) } else { k.hidden.take(id) }));
            look |= !hidden;
        }
        if look {
            let (host, id) = (self.clone(), id.to_owned());
            tokio::spawn(async move { host.scan(Some(&id)).await });
        }
        Ok(json!({}))
    }

    /// With the command its maker has for this. It is not done while the Harness is used, and new work waits until it is over.
    pub async fn update_harness(self: &Arc<Self>, id: &str) -> Res<Value> {
        let adapter = harness::by_id(id).ok_or_else(|| fail("not_found", "电脑上未安装", id))?;
        let args = adapter.update().ok_or_else(|| fail("invalid", "该程序不支持自动更新，请在电脑上更新", id))?;
        let harness::Place::At(program) = self.program_to_update(&*adapter) else {
            return Err(fail("not_found", "电脑上未安装", id));
        };
        if locked(&self.updating).get(id).is_some_and(|u| u.running) {
            return Ok(json!({"already": true}));
        }
        let busy = || fail("busy", "程序正在使用，请在任务完成后更新", "");
        if !self.end_idle(|l| l.harness == id) {
            return Err(busy());
        }
        let Ok(alone) = timeout(Duration::from_secs(5), self.gate(id).write_owned()).await else { return Err(busy()) };
        let before = locked(&self.harnesses).iter().find(|h| h.id == id).map(|h| h.version.clone()).unwrap_or_default();
        locked(&self.updating).insert(id.into(), HarnessUpdate { running: true, note: "正在检查并下载更新…".into() });
        self.news.notify_one();
        let host = self.clone();
        tokio::spawn(async move {
            let by_npm = adapter.package().and_then(|package| Some((npm()?, harness::prefix(&program, package)?, package)));
            let mut command = if let Some((mut npm, prefix, package)) = by_npm {
                npm.args(["install", "--global", "--no-audit", "--no-fund", "--loglevel=error", "--prefix"]).arg(prefix);
                npm.arg(format!("{package}@latest"));
                npm
            } else {
                let mut own = harness::run(&*adapter, &program, None);
                own.args(args);
                own
            };
            command.current_dir(&host.setup.data);
            let last_push = std::sync::Mutex::new(None::<Instant>);
            let end = finish_with_progress(command, UPDATE, |line| {
                let mut at = locked(&last_push);
                if at.is_some_and(|at| at.elapsed() < Duration::from_millis(600)) {
                    return;
                }
                *at = Some(Instant::now());
                drop(at);
                locked(&host.updating).insert(adapter.id().into(), HarnessUpdate { running: true, note: line.to_owned() });
                host.news.notify_one();
            })
            .await;
            if let Err(why) = &end {
                tracing::warn!("{} is not updated: {why}", adapter.id());
            }
            drop(alone);
            locked(&host.updating).insert(adapter.id().into(), HarnessUpdate { running: true, note: "正在重新检测版本…".into() });
            host.news.notify_one();
            host.scan(Some(adapter.id())).await;
            let after = locked(&host.harnesses).iter().find(|h| h.id == adapter.id()).map(|h| h.version.clone()).unwrap_or_default();
            let result = match end {
                Ok(summary) => {
                    let note = if !after.is_empty() && after != before {
                        if before.is_empty() { format!("已更新到 {after}") } else { format!("已更新：{before} → {after}") }
                    } else if !summary.is_empty() {
                        format!("已完成：{summary}")
                    } else if !after.is_empty() {
                        format!("已是最新版本（{after}）")
                    } else {
                        "已是最新版本".into()
                    };
                    HarnessUpdate { running: false, note }
                }
                Err(why) => HarnessUpdate { running: false, note: format!("更新失败：{why}") },
            };
            locked(&host.updating).insert(adapter.id().into(), result);
            host.news.notify_one();
        });
        Ok(json!({}))
    }
    /// A version that is too old for this program can still be brought up to date.
    fn program_to_update(&self, adapter: &dyn Adapter) -> harness::Place {
        match self.locate(adapter) {
            harness::Place::Incomplete(_) => {
                harness::copies(adapter).into_iter().next().map_or(harness::Place::Missing, harness::Place::At)
            }
            place => place,
        }
    }

    // ---- this program itself

    /// `state.json` is for the window on this computer: which computer it is, whether it is connected, and how many tasks are under way.
    pub fn show_state(&self, connected: bool) {
        let state = json!({"id": *locked(&self.me), "connected": connected, "tasks": self.at_work()}).to_string();
        let mut shown = locked(&self.shown);
        if *shown != state && write_whole(&self.setup.data.join("state.json"), state.as_bytes()).is_ok() {
            *shown = state;
        }
    }

    /// The translators lie beside this program as a list only; npm fetches them, now or as soon as there is a network.
    pub async fn fetch_translators(self: Arc<Self>) {
        let Some(folder) = installed().map(|f| f.join("adapters")) else { return };
        while folder.join("package-lock.json").exists() && !folder.join("ready").exists() {
            let Some(npm) = npm() else { return };
            match install(npm, &folder).await {
                Ok(()) => self.scan(None).await,
                Err(why) => {
                    tracing::warn!("the translators are not there: {why}");
                    tokio::time::sleep(Duration::from_secs(10 * 60)).await;
                }
            }
        }
    }

    pub fn own_update(&self) -> Option<Update> {
        locked(&self.update).clone()
    }
    fn say_update(&self, state: &str, note: &str) {
        *locked(&self.update) = Some(Update { state: state.into(), note: note.into() });
        self.news.notify_one();
    }

    /// `files`: the names and SHA-256 sums of the version the gateway hands out.
    pub fn update_self(self: &Arc<Self>, files: Value) -> Res<Value> {
        let folder = installed().ok_or_else(|| fail("not_installed", "这个电脑端不是用安装脚本装的，请重新运行安装脚本来更新", ""))?;
        let files: BTreeMap<String, String> =
            serde_json::from_value(files).map_err(|e| fail("invalid", "没有写明新程序", e.to_string()))?;
        if self.own_update().is_some_and(|u| u.state != "failed") {
            return Ok(json!({})); // it is on its way
        }
        self.say_update("fetching", "");
        let host = self.clone();
        tokio::spawn(async move {
            if let Err(why) = host.fetch(&folder, &files).await {
                tracing::warn!("the new version is not there: {why}");
                return host.say_update("failed", &why);
            }
            host.say_update("waiting", "");
            while !host.close_if_quiet() {
                tokio::time::sleep(Duration::from_secs(2)).await;
            }
            tracing::info!("ending for the new version");
            // Whoever looks at the page sees that it restarts, not that it is gone.
            tokio::time::sleep(Duration::from_millis(500)).await;
            exit(RESTART);
        });
        Ok(json!({}))
    }

    async fn fetch(&self, folder: &Path, files: &BTreeMap<String, String>) -> Result<(), String> {
        let new = folder.join("new");
        if new.exists() {
            fs::remove_dir_all(&new).map_err(text)?;
        }
        fs::create_dir_all(new.join("adapters")).map_err(text)?;
        let programs = [exe("fan-host"), exe("fan-watch")];
        // The window, where it was installed and the server has it.
        let window = WINDOW.into_iter().filter(|n| folder.join(n).exists() && files.contains_key(*n));
        let beside: Vec<&str> = programs.iter().map(String::as_str).chain(window).collect();
        for name in beside.iter().copied().chain(["package.json", "package-lock.json"]) {
            let sum = files.get(name).ok_or("服务器上的程序不完整")?.to_lowercase();
            let program = beside.contains(&name);
            let (old, to) = if program {
                (folder.join(name), new.join(name))
            } else {
                (folder.join("adapters").join(name), new.join("adapters").join(name))
            };
            let same = fs::read(old).ok().filter(|data| sha256(data) == sum);
            let data = match same {
                Some(data) => data,
                None => {
                    let answer =
                        self.http.get(format!("{}/install/{name}", self.setup.server)).timeout(Duration::from_secs(600)).send().await;
                    let answer =
                        answer.and_then(reqwest::Response::error_for_status).map_err(|e| format!("下载失败：{}", e.without_url()))?;
                    answer.bytes().await.map_err(|e| format!("下载失败：{}", e.without_url()))?.to_vec()
                }
            };
            if sha256(&data) != sum {
                return Err(format!("{name} 下载不完整"));
            }
            write_whole(&to, &data).map_err(text)?;
            #[cfg(unix)]
            if program {
                fs::set_permissions(&to, std::os::unix::fs::PermissionsExt::from_mode(0o755)).map_err(text)?;
            }
        }
        // The translators stay if nothing about them changed.
        let (now, then) = (new.join("adapters"), folder.join("adapters"));
        let lock = |f: &Path| fs::read(f.join("package-lock.json")).ok();
        if then.join("ready").exists() && lock(&now) == lock(&then) {
            fs::remove_dir_all(&now).map_err(text)?;
        } else if let Some(npm) = npm() {
            install(npm, &now).await.map_err(|e| format!("转换程序安装不完整：{e}"))?;
        } else if then.join("ready").exists() {
            tracing::warn!("未找到 npm，保留原有转换程序");
            fs::remove_dir_all(&now).map_err(text)?;
        }
        let _ = fs::remove_file(folder.join("taken_back"));
        fs::write(new.join("ready"), b"").map_err(text)
    }

    /// Nothing is under way: from now on nothing new is begun. An order that comes now is sent again after the restart.
    fn close_if_quiet(&self) -> bool {
        let quiet = || self.sign_ins().is_empty() && !locked(&self.updating).values().any(|u| u.running) && self.end_idle(|_| true);
        quiet() && self.close()
    }
}

/// An already-passed reset window reports 100% left until the provider starts a new window.
fn normalize_quota(quota: &mut fan_protocol::Quota, at: i64) {
    if quota.resets_at.is_some_and(|r| r <= at) {
        quota.left = 100.0;
    }
}

/// The models that share a quota are named in its title.
fn models_of(group: &str, models: &[Choice]) -> Vec<String> {
    let words = |text: &str| -> BTreeSet<String> {
        text.to_lowercase()
            .split(|c: char| !c.is_alphanumeric())
            .filter(|w| !w.is_empty() && !matches!(*w, "model" | "models" | "and"))
            .map(str::to_owned)
            .collect()
    };
    let named = words(group);
    models.iter().filter(|m| !named.is_disjoint(&words(&format!("{} {}", m.id, m.name)))).map(|m| m.id.clone()).collect()
}

fn npm() -> Option<tokio::process::Command> {
    let name = if cfg!(windows) { "npm.cmd" } else { "npm" };
    let there = env::split_paths(&env::var_os("PATH")?).map(|f| f.join(name)).find(|p| p.is_file())?;
    Some(tokio::process::Command::new(there))
}

async fn install(mut npm: tokio::process::Command, folder: &Path) -> Result<(), String> {
    npm.args(["ci", "--omit=dev", "--omit=optional", "--ignore-scripts", "--no-audit", "--no-fund", "--loglevel=error"])
        .current_dir(folder);
    finish(npm, UPDATE).await?;
    fs::write(folder.join("ready"), b"").map_err(text)
}

/// Strip ANSI escape codes and collapse whitespace into one concise status line.
fn clean_status_line(raw: &str) -> Option<String> {
    let mut plain = String::with_capacity(raw.len());
    let mut chars = raw.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            match chars.next() {
                Some('[') => while chars.next().is_some_and(|ch| !('@'..='~').contains(&ch)) {},
                Some(']') => while chars.next().is_some_and(|ch| ch != '\u{7}' && ch != '\u{1b}') {},
                _ => {}
            }
            continue;
        }
        if !c.is_control() || c == ' ' || c == '\t' {
            plain.push(c);
        }
    }
    let trimmed = plain.split_whitespace().collect::<Vec<_>>().join(" ");
    if trimmed.is_empty() {
        return None;
    }
    Some(trimmed.chars().take(120).collect())
}

async fn pump_lines<R: AsyncRead + Unpin>(mut reader: R, tx: mpsc::UnboundedSender<(bool, String)>, is_err: bool) {
    let mut buf = [0u8; 4096];
    let mut pending = Vec::new();
    while let Ok(n) = reader.read(&mut buf).await {
        if n == 0 {
            break;
        }
        pending.extend_from_slice(&buf[..n]);
        while let Some(pos) = pending.iter().position(|&b| b == b'\n' || b == b'\r') {
            let chunk: Vec<u8> = pending.drain(..=pos).collect();
            let text = String::from_utf8_lossy(&chunk);
            if let Some(line) = clean_status_line(&text) {
                let _ = tx.send((is_err, line));
            }
        }
        if pending.len() > 8192 {
            let text = String::from_utf8_lossy(&pending);
            if let Some(line) = clean_status_line(&text) {
                let _ = tx.send((is_err, line));
            }
            pending.clear();
        }
    }
    if !pending.is_empty() {
        let text = String::from_utf8_lossy(&pending);
        if let Some(line) = clean_status_line(&text) {
            let _ = tx.send((is_err, line));
        }
    }
}

/// Runs a command to completion while streaming status lines to `on_line`; returns the last output line on success.
async fn finish_with_progress(mut command: tokio::process::Command, within: Duration, on_line: impl Fn(&str)) -> Result<String, String> {
    proc::hidden(&mut command).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = proc::start(command).await.map_err(text)?;
    let _tree = child.id().filter(|&id| id > 0).map(proc::Tree);
    let (Some(out), Some(err)) = (child.stdout.take(), child.stderr.take()) else { return Err("no pipes".into()) };
    let (tx, mut rx) = mpsc::unbounded_channel();
    let out_task = tokio::spawn(pump_lines(out, tx.clone(), false));
    let err_task = tokio::spawn(pump_lines(err, tx, true));
    let working = async {
        let (mut said, mut wrong) = (Vec::new(), Vec::new());
        let status = loop {
            tokio::select! {
                msg = rx.recv() => match msg {
                    Some((is_err, line)) => {
                        on_line(&line);
                        if is_err { wrong.push(line) } else { said.push(line) }
                    }
                    None => break child.wait().await.map_err(text)?,
                },
                done = child.wait() => break done.map_err(text)?,
            }
        };
        // Something it started may hold the pipes open.
        let _ = timeout(Duration::from_secs(2), async { tokio::join!(out_task, err_task) }).await;
        while let Ok((is_err, line)) = rx.try_recv() {
            if is_err { wrong.push(line) } else { said.push(line) }
        }
        if status.success() {
            return Ok(said.pop().or(wrong.pop()).unwrap_or_default());
        }
        // The last line alone often only says where the log is.
        let words = if wrong.is_empty() { said } else { wrong }.join(" ");
        let words = words[words.ceil_char_boundary(words.len().saturating_sub(300))..].to_owned();
        Err(if words.is_empty() { format!("退出码 {}", status.code().unwrap_or(-1)) } else { words })
    };
    timeout(within, working).await.unwrap_or_else(|_| Err("执行超时".into()))
}

/// Runs it to its end; the last words when it did not work.
async fn finish(command: tokio::process::Command, within: Duration) -> Result<(), String> {
    finish_with_progress(command, within, |_| {}).await.map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_quota_knows_its_models() {
        let choice = |id: &str, name: &str| Choice { id: id.into(), name: name.into(), group: String::new() };
        let all = [
            choice("gemini-3-pro", "Gemini 3 Pro"),
            choice("sonnet", "Claude Sonnet"),
            choice("gpt-oss", "GPT-OSS 120B"),
            choice("other-model", "Other Model"),
        ];
        assert_eq!(models_of("Gemini Models", &all), ["gemini-3-pro"]);
        for name in ["Claude/GPT", "Claude 与 GPT"] {
            assert_eq!(models_of(name, &all), ["sonnet", "gpt-oss"]);
        }
        assert!(models_of("", &all).is_empty());

        let mut expired = fan_protocol::Quota { group: String::new(), models: vec![], minutes: 300, left: 5.0, resets_at: Some(1_000) };
        normalize_quota(&mut expired, 2_000);
        assert_eq!(expired.left, 100.0);
        let mut active = fan_protocol::Quota { group: String::new(), models: vec![], minutes: 300, left: 5.0, resets_at: Some(3_000) };
        normalize_quota(&mut active, 2_000);
        assert_eq!(active.left, 5.0);
    }

    #[test]
    fn status_line_strips_ansi_and_blank_lines() {
        assert_eq!(clean_status_line("   \r\n"), None);
        assert_eq!(clean_status_line("\u{1b}[32mDownloading\u{1b}[0m   42% \n").as_deref(), Some("Downloading 42%"));
    }
}
