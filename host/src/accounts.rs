//! The accounts of a Harness: signing in through its own program, what is left of the subscription, and removing one. This program
//! never sees a password or a token. It passes on the link, and once the code the owner brings back.
use std::{
    path::{Path, PathBuf},
    process::Stdio,
    sync::Arc,
    time::Duration,
};

use fan_protocol::{Account, HostError, Quota};
use reqwest::Url;
use serde_json::{Value, json};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    process::Command,
    sync::{mpsc, watch},
    time::{Instant, timeout, timeout_at},
};

use crate::{
    git::fail,
    harness::{self, Adapter, Login, Question, Seen},
    proc,
    runs::Host,
    setup::{private, random_hex},
};

type Res<T> = Result<T, HostError>;

/// Quotas are read again after this time.
const EVERY: Duration = Duration::from_secs(15 * 60);
/// After a finished run, wait at least this long since the last quota read before reading again.
const AFTER_RUN: i64 = 60 * 1000;
/// When a provider still reports an already-expired window as non-full, retry sooner than `EVERY`.
const RETRY_AFTER_RESET: Duration = Duration::from_secs(60);
/// Only for so long after the reset; then `EVERY` will do.
const RETRY_FOR: i64 = 10 * 60 * 1000;
/// Wait slightly past a window reset so the provider reports the refreshed quota.
const RESET_SLACK: Duration = Duration::from_secs(5);
/// A program that has not answered by then says nothing any more.
const ANSWER: Duration = Duration::from_secs(60);
/// The gateway waits a little longer than this for the link.
const LINK: Duration = Duration::from_secs(25);
/// How long the owner has for the page of the provider.
const SIGN_IN: Duration = Duration::from_secs(10 * 60);
const LONGEST: usize = 4 << 20;

/// A login that is under way. Dropping it ends the program.
pub struct SignIn {
    pub id: String,
    account: String,
    paste: mpsc::Sender<String>,
}

fn now() -> i64 {
    i64::try_from(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_millis()).unwrap_or(0)
}

/// `a***n@example.com`: enough for the owner to tell accounts apart.
fn masked(name: &str) -> String {
    let (local, domain) = name.split_once('@').map_or((name, String::new()), |(l, d)| (l, format!("@{d}")));
    let letters: Vec<char> = local.chars().collect();
    match letters[..] {
        [first, .., last] if letters.len() > 2 => format!("{first}***{last}{domain}"),
        [first, ..] => format!("{first}***{domain}"),
        [] => String::new(),
    }
}

/// Without the colours a terminal would show.
pub fn plain(text: &str) -> String {
    let (mut out, mut letters) = (String::new(), text.chars().peekable());
    while let Some(c) = letters.next() {
        if c != '\u{1b}' {
            out.push(c);
            continue;
        }
        match letters.next() {
            Some('[') => while letters.next().is_some_and(|c| !('@'..='~').contains(&c)) {},
            Some(']') => while letters.next().is_some_and(|c| c != '\u{7}' && c != '\u{1b}') {},
            _ => {}
        }
    }
    out
}
/// The https addresses in a text, only those that hide nothing.
pub fn links(text: &str) -> Vec<Url> {
    let words = text.split(|c: char| c.is_whitespace() || "\"'<>`".contains(c)).filter_map(|w| w.find("https://").map(|at| &w[at..]));
    let urls = words.filter_map(|w| Url::parse(w.trim_end_matches(['.', ',', ';', ':', ')', ']', '}'])).ok());
    urls.filter(|u| u.username().is_empty() && u.password().is_none() && u.port().is_none() && u.fragment().is_none()).collect()
}

/// The folder of an account: links to what it shares with the computer, and copies of the settings. Safe to repeat.
fn furnish(adapter: &dyn Adapter, folder: &Path) -> std::io::Result<()> {
    private(folder)?;
    let Some(home) = adapter.account(folder) else { return Ok(()) };
    for folder in &home.folders {
        std::fs::create_dir_all(folder)?;
    }
    for (real, here) in &home.links {
        if real.is_dir() && std::fs::symlink_metadata(here).is_err() {
            std::fs::create_dir_all(here.parent().unwrap_or(folder))?;
            link(real, here)?;
        }
    }
    for (real, here) in &home.copies {
        if let Ok(data) = std::fs::read(real)
            && std::fs::read(here).ok().as_ref() != Some(&data)
        {
            crate::setup::write_whole(here, &data)?;
        }
    }
    Ok(())
}
#[cfg(windows)]
fn link(real: &Path, here: &Path) -> std::io::Result<()> {
    let made = junction::create(real, here); // unlike a symbolic link it needs no special rights
    if made.is_err() {
        let _ = std::fs::remove_dir(here);
    }
    made
}
#[cfg(not(windows))]
fn link(real: &Path, here: &Path) -> std::io::Result<()> {
    std::os::unix::fs::symlink(real, here)
}
/// The login goes; what is only linked stays where it is.
fn clear_away(adapter: &dyn Adapter, folder: &Path) -> std::io::Result<()> {
    for (_, here) in adapter.account(folder).map(|h| h.links).unwrap_or_default() {
        if std::fs::symlink_metadata(&here).is_ok_and(|m| m.file_type().is_symlink() || std::fs::read_link(&here).is_ok()) {
            #[cfg(windows)]
            std::fs::remove_dir(&here)?;
            #[cfg(not(windows))]
            std::fs::remove_file(&here)?;
        }
    }
    if folder.exists() { std::fs::remove_dir_all(folder) } else { Ok(()) }
}

/// What a program says to these messages, or until it ends. It is ended afterwards.
pub async fn talk(mut command: Command, messages: &[Value]) -> Result<String, String> {
    proc::hidden(&mut command).stdout(Stdio::piped()).stderr(Stdio::piped());
    if !messages.is_empty() {
        command.stdin(Stdio::piped());
    }
    let mut child = proc::start(command).await.map_err(|e| e.to_string())?;
    let _tree = proc::Tree(child.id().unwrap_or(0));
    let (Some(stdout), Some(mut stderr), mut stdin) = (child.stdout.take(), child.stderr.take(), child.stdin.take()) else {
        return Err("no pipes".into());
    };
    let (until, mut lines, mut said) = (Instant::now() + ANSWER, BufReader::new(stdout.take(LONGEST as u64)).lines(), String::new());
    let mut next = async |said: &mut String| -> Result<Option<Value>, String> {
        let line = timeout_at(until, lines.next_line()).await.map_err(|_| "没有回应".to_string())?.map_err(|e| e.to_string())?;
        Ok(line.map(|line| {
            *said += &line;
            said.push('\n');
            serde_json::from_str(&line).unwrap_or_default()
        }))
    };
    for message in messages {
        if let Some(stdin) = &mut stdin {
            stdin.write_all(format!("{message}\n").as_bytes()).await.map_err(|e| e.to_string())?;
            stdin.flush().await.map_err(|e| e.to_string())?;
        }
        let Some(id) = message.get("id").or(message.get("request_id")) else { continue };
        while let Some(answer) = next(&mut said).await? {
            if answer.get("id") == Some(id) || answer["response"]["request_id"] == *id {
                break;
            }
        }
    }
    if messages.is_empty() {
        while next(&mut said).await?.is_some() {}
        let mut rest = Vec::new();
        let _ = timeout_at(until, (&mut stderr).take(LONGEST as u64).read_to_end(&mut rest)).await;
        said += &String::from_utf8_lossy(&rest);
    }
    Ok(said)
}

impl Host {
    /// Where the login of an account is; none for that of the computer itself.
    pub fn account_folder(&self, harness: &str, account: Option<&str>) -> Option<PathBuf> {
        let account = account.filter(|a| !a.is_empty() && a.chars().all(|c| c.is_ascii_hexdigit()))?;
        Some(self.setup.data.join("accounts").join(harness).join(account))
    }
    /// The same, ready to be worked with.
    pub fn furnished(&self, adapter: &dyn Adapter, account: Option<&str>) -> Result<Option<PathBuf>, String> {
        let Some(id) = account.filter(|a| !a.is_empty()) else { return Ok(None) };
        let known = self.kept(|k| k.accounts.get(adapter.id()).is_some_and(|all| all.iter().any(|a| a.id == id)));
        let folder = self.account_folder(adapter.id(), account).filter(|f| known && f.is_dir()).ok_or("该账户已移除")?;
        furnish(adapter, &folder).map_err(|e| match e.kind() {
            std::io::ErrorKind::PermissionDenied => {
                "这台电脑不允许创建文件夹链接，可能被安全软件拦截。请在安全软件中信任繁星程序后重试".into()
            }
            _ => e.to_string(),
        })?;
        Ok(Some(folder))
    }

    fn change_account(&self, harness: &str, id: &str, change: impl FnOnce(&mut Account)) {
        self.change_kept(|kept| {
            let accounts = kept.accounts.entry(harness.to_owned()).or_default();
            if let Some(account) = accounts.iter_mut().find(|a| a.id == id) {
                change(account);
            }
        });
    }
    /// The login of the computer itself is always in the list, if its program can tell anything about it.
    pub fn know_own_account(&self, adapter: &dyn Adapter) {
        if adapter.questions(Path::new("")).is_empty()
            || self.kept(|k| k.accounts.get(adapter.id()).is_some_and(|a| a.iter().any(|a| a.id.is_empty())))
        {
            return;
        }
        let own = Account { state: "checking".into(), ..Account::default() };
        self.change_kept(|kept| kept.accounts.entry(adapter.id().into()).or_default().insert(0, own));
    }

    /// Who is signed in and what is left; whether somebody is, if that could be told.
    async fn read_account(&self, adapter: &dyn Adapter, id: &str) -> Option<bool> {
        let folder = self.furnished(adapter, Some(id)).ok()?;
        let harness::Place::At(program) = self.locate(adapter) else { return None };
        // Not while its program is being replaced.
        let gate = self.gate(adapter.id());
        let _in_use = gate.read().await;
        let place = self.setup.data.join("probe").join(adapter.id());
        let log = place.join("account.log");
        std::fs::create_dir_all(&place).ok()?;
        let _ = std::fs::remove_file(&log);
        let mut said = String::new();
        for Question { args, talk: messages } in adapter.questions(&log) {
            let mut command = harness::run(adapter, &program, folder.as_deref());
            command.args(args).current_dir(&place);
            match talk(command, &messages).await {
                Ok(text) => said += &format!("{}\n", plain(&text)),
                Err(why) => tracing::info!("{}: nothing about the account: {why}", adapter.id()), // never what it said: that may be private
            }
        }
        let log = std::fs::read(&log).map(|l| String::from_utf8_lossy(&l).into_owned()).unwrap_or_default();
        let Seen { signed_in, who, quotas, note, link } = adapter.seen(&said, &log);
        self.change_account(adapter.id(), id, |a| {
            if let Some(who) = &who {
                a.name = masked(who);
            }
            match signed_in {
                Some(true) => a.state = "ready".into(),
                Some(false) if a.state != "signing_in" => (a.state, a.quotas, a.quota_at) = ("signed_out".into(), vec![], None),
                None if a.state == "checking" => a.state = "ready".into(), // it says nothing about it; work will show
                _ => {}
            }
            if signed_in.is_some() || note.is_some() {
                (a.note, a.link) = (note.unwrap_or_default(), link);
            }
            if let Some(quotas) = quotas {
                (a.quotas, a.quota_at) = (quotas, Some(now()));
            }
        });
        signed_in
    }
    /// One after another: each starts a program.
    pub async fn read_accounts(self: &Arc<Self>, only: Option<(&str, &str)>) {
        let _turn = self.reading.lock().await;
        self.read_in_turn(only).await;
    }
    async fn read_in_turn(&self, only: Option<(&str, &str)>) {
        for adapter in harness::all() {
            let ids: Vec<String> = self.kept(|k| match k.accounts.get(adapter.id()) {
                Some(accounts) if !k.hidden.contains(adapter.id()) => {
                    accounts.iter().filter(|a| a.state != "signing_in").map(|a| a.id.clone()).collect()
                }
                _ => vec![],
            });
            for id in ids {
                if only.is_none_or(|o| o == (adapter.id(), &*id)) {
                    self.read_account(&*adapter, &id).await;
                }
            }
        }
    }
    /// Refresh one account's quota in the background after work finishes or hits a quota limit.
    pub fn refresh_account(self: &Arc<Self>, harness: &str, account: Option<&str>, urgent: bool) {
        let id = account.unwrap_or_default().to_owned();
        let should = self.kept(|k| should_refresh_account(k, harness, &id, now(), urgent));
        if !should {
            return;
        }
        let (host, harness, asked) = (self.clone(), harness.to_owned(), now());
        tokio::spawn(async move {
            let _turn = host.reading.lock().await;
            // Several Bots of one account may end together: whoever waited here finds it read meanwhile.
            let read = |k: &crate::upkeep::Kept| {
                k.accounts.get(&harness).is_some_and(|all| all.iter().any(|a| a.id == id && a.quota_at.is_some_and(|at| at >= asked)))
            };
            if !host.kept(read) {
                host.read_in_turn(Some((&harness, &id))).await;
            }
        });
    }
    /// Sleep until the next periodic read, or just after the earliest upcoming quota reset.
    fn next_reading(&self) -> Duration {
        self.kept(|k| next_reading_in(k, now()))
    }
    pub async fn keep_reading(self: Arc<Self>) {
        // What was under way when this program ended came to nothing.
        self.change_kept(|kept| {
            for accounts in kept.accounts.values_mut() {
                accounts.retain(|a| a.state != "signing_in" || !a.name.is_empty() || a.id.is_empty());
                accounts.iter_mut().filter(|a| a.state == "signing_in").for_each(|a| a.state = "signed_out".into());
            }
        });
        loop {
            self.read_accounts(None).await;
            tokio::time::sleep(self.next_reading()).await;
        }
    }

    // ---- signing in

    /// Starts the login of its own program and gives the link. With an account it signs that one in again, else it makes one.
    pub async fn sign_in(self: &Arc<Self>, harness: &str, account: Option<String>) -> Res<Value> {
        let adapter = harness::by_id(harness).ok_or_else(|| fail("harness_missing", "电脑上未安装", harness))?;
        let harness::Place::At(program) = self.locate(&*adapter) else {
            return Err(fail("harness_missing", "电脑上未安装", harness));
        };
        let id = match account {
            Some(id) if self.kept(|k| k.accounts.get(harness).is_some_and(|all| all.iter().any(|a| a.id == id))) => id,
            Some(id) => return Err(fail("not_found", "该账户已移除", id)),
            None if adapter.account(Path::new("")).is_none() => String::new(), // it has only the login of the computer
            None => {
                let id = random_hex(6).map_err(|e| fail("host_failed", "电脑端出错", e))?;
                let folder = self.account_folder(harness, Some(&id)).filter(|f| adapter.account(f).is_some());
                let folder = folder.ok_or_else(|| fail("invalid", "该程序仅支持一个账户", ""))?;
                private(&folder).map_err(|e| fail("host_failed", "无法创建账户文件夹", e.to_string()))?;
                self.change_kept(|k| {
                    k.accounts.entry(harness.into()).or_default().push(Account {
                        id: id.clone(),
                        state: "signing_in".into(),
                        ..Account::default()
                    })
                });
                id
            }
        };
        self.give_up_sign_in(harness);
        let begun = self.begin_sign_in(adapter, &program, &id).await;
        if begun.is_err() {
            let (host, harness) = (self.clone(), harness.to_owned());
            tokio::spawn(async move { host.signed_in(&harness, &id, "", false, "登录启动失败").await });
        }
        begun
    }

    async fn begin_sign_in(self: &Arc<Self>, adapter: Box<dyn Adapter>, program: &Path, id: &str) -> Res<Value> {
        let broken = |e: String| fail("login_failed", "登录启动失败", e);
        let folder = self.furnished(&*adapter, Some(id)).map_err(broken)?;
        let Login { args, env, paste, code: coded } =
            adapter.login(folder.as_deref()).ok_or_else(|| fail("invalid", "该程序不支持在此登录，请在电脑上登录", ""))?;
        let mut command = harness::run(&*adapter, program, folder.as_deref());
        command.args(args).envs(env).current_dir(folder.as_deref().unwrap_or(&self.setup.data));
        proc::hidden(&mut command).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
        let mut child = proc::start(command).await.map_err(|e| broken(e.to_string()))?;
        let tree = child.id().filter(|&id| id > 0).map(proc::Tree);
        let (tell, mut said) = watch::channel(String::new());
        let tell = Arc::new(tell);
        listen(child.stdout.take(), tell.clone());
        listen(child.stderr.take(), tell);
        let (give, mut given) = mpsc::channel::<String>(1);
        let login = random_hex(8).map_err(broken)?;
        self.sign_ins().insert(adapter.id().into(), SignIn { id: login.clone(), account: id.into(), paste: give });
        self.change_account(adapter.id(), id, |a| (a.state, a.note, a.link) = ("signing_in".into(), String::new(), None));

        // The program goes on by itself: until it ends, the time is over, or the owner does not want to any more.
        let (host, harness, account, mut stdin) = (self.clone(), adapter.id().to_owned(), id.to_owned(), child.stdin.take());
        let (last, this) = (said.clone(), login.clone());
        tokio::spawn(async move {
            let working = async {
                loop {
                    tokio::select! {
                        end = child.wait() => return end.is_ok_and(|s| s.success()),
                        code = given.recv() => match (code, &mut stdin) {
                            (Some(code), Some(stdin)) => {
                                let _ = stdin.write_all(format!("{code}\n").as_bytes()).await;
                                let _ = stdin.flush().await;
                            }
                            _ => return false,
                        },
                    }
                }
            };
            let fine = timeout(SIGN_IN, working).await;
            let why = why_not(&plain(&last.borrow()));
            drop(tree);
            host.signed_in(&harness, &account, &this, fine.unwrap_or(false), why).await;
        });

        let read = |text: &str| {
            let mut text = plain(text);
            // Without a code nothing tells that the address has come whole, except the end of its line.
            if !paste && !coded {
                text.truncate(text.rfind('\n').unwrap_or(0));
            }
            let link = links(&text).iter().find_map(|l| adapter.sign_in_page(l));
            let code = adapter.code(&text);
            link.filter(|_| code.is_some() || !coded)
                .map(|link| json!({"login": login, "account": id, "link": String::from(link), "code": code, "paste": paste}))
        };
        let found = timeout(LINK, said.wait_for(|text| read(text).is_some())).await;
        match found {
            Ok(Ok(text)) => Ok(read(&text).unwrap_or_default()),
            Ok(Err(_)) => Err(broken("程序已退出，未返回登录链接".into())),
            Err(_) => {
                self.give_up_sign_in(adapter.id());
                Err(broken("获取登录链接超时".into()))
            }
        }
    }

    /// The program that signed in has ended. Only what the account says now counts: an old login may still be good.
    async fn signed_in(self: &Arc<Self>, harness: &str, id: &str, login: &str, fine: bool, why: &str) {
        let Some(adapter) = harness::by_id(harness) else { return };
        {
            let mut sign_ins = self.sign_ins();
            if sign_ins.get(harness).is_some_and(|s| s.id != login && s.account == id) {
                return; // it was begun once more
            }
            sign_ins.retain(|_, s| s.id != login);
        }
        let account = self.kept(|k| k.accounts.get(harness)?.iter().find(|a| a.id == id).cloned());
        let Some(account) = account else {
            // One that tells nothing about its account: only starting it shows whether somebody is signed in.
            if id.is_empty() && !login.is_empty() {
                self.scan(Some(harness)).await;
            }
            return;
        };
        if !fine && !id.is_empty() && account.name.is_empty() {
            return self.drop_account(harness, id); // a new account that never came to be leaves nothing behind
        }
        self.change_account(harness, id, |a| a.state = "checking".into());
        let known = self.read_account(&*adapter, id).await;
        if known == Some(false) || (known.is_none() && !fine) {
            return self.change_account(harness, id, |a| (a.state, a.note) = ("signed_out".into(), why.into()));
        }
        // Which models there are can depend on who is signed in.
        if self.found().iter().any(|h| h.id == harness && h.state != "ready") {
            self.scan(Some(harness)).await;
        }
    }
    /// A code from the page of the provider. It goes straight to the program and is not kept anywhere.
    pub async fn paste(&self, login: &str, code: &str) -> Res<Value> {
        let code = code.trim();
        if code.is_empty() || code.len() > 4096 || code.chars().any(char::is_control) {
            return Err(fail("invalid", "验证码错误，请重新复制", ""));
        }
        let paste = self.sign_ins().values().find(|s| s.id == login).map(|s| s.paste.clone());
        let paste = paste.ok_or_else(|| fail("not_found", "这次登录已经结束，请重新开始", ""))?;
        paste.send(code.to_owned()).await.map_err(|_| fail("not_found", "这次登录已经结束，请重新开始", ""))?;
        Ok(json!({}))
    }
    /// The program ends as soon as nobody can give it a code any more.
    fn give_up_sign_in(&self, harness: &str) {
        self.sign_ins().remove(harness);
    }
    pub fn cancel_sign_in(&self, login: &str) {
        self.sign_ins().retain(|_, s| s.id != login);
    }

    // ---- removing

    fn drop_account(&self, harness: &str, id: &str) {
        if let (Some(folder), Some(adapter)) = (self.account_folder(harness, Some(id)), harness::by_id(harness))
            && let Err(error) = clear_away(&*adapter, &folder)
        {
            tracing::warn!("the folder of an account cannot be removed: {error}");
        }
        self.change_kept(|k| k.accounts.entry(harness.into()).or_default().retain(|a| a.id != id));
    }
    pub async fn remove_account(&self, harness: &str, id: &str) -> Res<Value> {
        if id.is_empty() {
            return Err(fail("invalid", "这是电脑自己的登录，请在电脑上退出", ""));
        }
        let gate = self.gate(&format!("{harness}/{id}"));
        self.end_idle(|l| l.harness == harness && l.account.as_deref() == Some(id));
        let Ok(_alone) = timeout(Duration::from_secs(5), gate.write()).await else {
            return Err(fail("busy", "该账户正在使用，请在任务完成后移除", ""));
        };
        if self.sign_ins().get(harness).is_some_and(|s| s.account == id) {
            self.give_up_sign_in(harness);
        }
        self.drop_account(harness, id);
        Ok(json!({}))
    }
}

/// Everything a program says, both ways together.
fn listen(from: Option<impl tokio::io::AsyncRead + Unpin + Send + 'static>, tell: Arc<watch::Sender<String>>) {
    let Some(mut from) = from else { return };
    tokio::spawn(async move {
        let mut buffer = [0; 4096];
        while let Ok(n @ 1..) = from.read(&mut buffer).await {
            tell.send_modify(|said| {
                if said.len() < LONGEST {
                    said.push_str(&String::from_utf8_lossy(&buffer[..n]));
                }
            });
        }
    });
}
/// Why a login did not work, in words for the owner. What the program said is not shown: it may hold a code.
fn why_not(said: &str) -> &'static str {
    let said = said.to_lowercase();
    let says = |words: &[&str]| words.iter().any(|w| said.contains(w));
    match () {
        () if says(&["expired", "timed out"]) => "登录页面已过期，请重新登录",
        () if says(&["invalid code", "invalid_grant", "code is invalid", "wrong code"]) => "验证码错误，请重新登录",
        () if says(&["device code login is not enabled", "device-auth is disabled", "enable device code"]) => {
            "请先在提供方的安全设置里打开设备代码登录"
        }
        () if says(&["unexpected argument", "unknown option", "unknown command"]) => "程序版本过低，请先更新",
        () => "登录未完成",
    }
}

fn has_unsettled_reset(acc: &Account, at: i64) -> bool {
    acc.quotas.iter().any(|q| q.resets_at.is_some_and(|r| r <= at) && q.left < 99.5)
}

fn should_refresh_account(kept: &crate::upkeep::Kept, harness: &str, id: &str, at: i64, urgent: bool) -> bool {
    if kept.hidden.contains(harness) {
        return false;
    }
    let Some(acc) = kept.accounts.get(harness).and_then(|all| all.iter().find(|a| a.id == id)) else {
        return false;
    };
    if acc.state == "signing_in" {
        return false;
    }
    if urgent {
        return true;
    }
    let stale = acc.quota_at.is_none_or(|read| at.saturating_sub(read) >= AFTER_RUN);
    let reset_passed = acc.quotas.iter().any(|q| q.resets_at.is_some_and(|r| r <= at && acc.quota_at.is_none_or(|read| read < r)));
    let reset_unsettled = has_unsettled_reset(acc, at) && acc.quota_at.is_none_or(|read| at.saturating_sub(read) >= AFTER_RUN / 2);
    stale || reset_passed || reset_unsettled
}

fn next_reading_in(kept: &crate::upkeep::Kept, at: i64) -> Duration {
    let quotas = kept
        .accounts
        .iter()
        .filter(|(h, _)| !kept.hidden.contains(h.as_str()))
        .flat_map(|(_, all)| all.iter())
        .filter(|a| a.state != "signing_in")
        .flat_map(|a| a.quotas.iter());
    let upcoming = quotas.clone().filter_map(|q| q.resets_at).filter(|&reset| reset > at).min();
    let wait = upcoming.map(|reset| Duration::from_millis(u64::try_from(reset - at).unwrap_or(0)).saturating_add(RESET_SLACK));
    // This is asked after a reading, so what is still old then was not to be had: a while later again, and not for ever,
    // as every reading starts each program.
    let unsettled = |q: &Quota| q.left < 99.5 && q.resets_at.is_some_and(|r| r <= at && at - r < RETRY_FOR);
    let retry = quotas.clone().any(unsettled).then_some(RETRY_AFTER_RESET);
    wait.into_iter().chain(retry).min().unwrap_or(EVERY).clamp(RESET_SLACK, EVERY)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::harness::Home;

    #[test]
    fn what_it_shows() {
        assert_eq!(masked("anna@example.com"), "a***a@example.com");
        assert_eq!(masked("ab@example.com"), "a***@example.com");
        assert_eq!(plain("\u{1b}[1;31mred\u{1b}[0m \u{1b}]8;;x\u{7}link"), "red link");
        let found =
            links("see <https://a.example/x?y=1>, https://user@b.example/ http://c.example https://d.example:444/ (https://e.example/z).");
        assert_eq!(found.iter().map(Url::as_str).collect::<Vec<_>>(), ["https://a.example/x?y=1", "https://e.example/z"]);
    }

    struct Shared(PathBuf);
    impl Adapter for Shared {
        fn id(&self) -> &str {
            "shared"
        }
        fn name(&self) -> &str {
            ""
        }
        fn programs(&self) -> Vec<PathBuf> {
            vec![]
        }
        fn command(&self, _: &Path, _: &harness::Job) -> (PathBuf, Vec<String>) {
            Default::default()
        }
        fn hides(&self) -> &'static [&'static str] {
            &[]
        }
        fn mode(&self, _: fan_protocol::Permission, _: bool) -> Option<&str> {
            None
        }
        fn opening(&self, _: &harness::Job) -> Value {
            Value::Null
        }
        fn used(&self, _: &Value) -> Option<harness::Used> {
            None
        }
        fn steer(&self) -> harness::Steer {
            harness::Steer::No
        }
        fn ranges(&self) -> bool {
            false
        }
        fn account(&self, home: &Path) -> Option<Home> {
            let both = |name: &str| (self.0.join(name), home.join(name));
            Some(Home { links: vec![both("talks"), both("nothing")], copies: vec![both("settings.json")], ..Home::default() })
        }
    }

    /// Conversations belong to the computer: they are the same in every account, and removing one leaves them alone.
    #[test]
    fn an_account_shares_conversations_and_takes_none_with_it() {
        let root = std::env::temp_dir().join(format!("fan-accounts-{}", random_hex(4).unwrap()));
        let (real, home) = (root.join("real"), root.join("home"));
        std::fs::create_dir_all(real.join("talks")).unwrap();
        std::fs::write(real.join("talks/1"), "said").unwrap();
        std::fs::write(real.join("settings.json"), "1").unwrap();
        let shared = Shared(real.clone());
        furnish(&shared, &home).unwrap();
        std::fs::write(home.join("token"), "x").unwrap();
        std::fs::write(home.join("talks/2"), "more").unwrap();
        std::fs::write(real.join("settings.json"), "2").unwrap();
        furnish(&shared, &home).unwrap();
        assert!(std::fs::read(home.join("settings.json")).unwrap() == b"2" && !home.join("nothing").exists());
        clear_away(&shared, &home).unwrap();
        assert!(!home.exists() && real.join("talks/1").exists() && real.join("talks/2").exists());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn quota_refresh_respects_urgency_resets_and_throttle() {
        let mut kept = crate::upkeep::Kept::default();
        kept.accounts.insert(
            "claude".into(),
            vec![Account {
                id: String::new(),
                name: "u***@example.com".into(),
                state: "ready".into(),
                quotas: vec![Quota { group: String::new(), models: vec![], minutes: 300, left: 5.0, resets_at: Some(200_000) }],
                quota_at: Some(180_000),
                ..Account::default()
            }],
        );
        // Recently read and before reset: skip non-urgent refresh, allow urgent refresh (e.g. quota hit).
        assert!(!should_refresh_account(&kept, "claude", "", 190_000, false));
        assert!(should_refresh_account(&kept, "claude", "", 190_000, true));
        // Past reset time with older quota_at: refresh even inside the 60s throttle window.
        assert!(should_refresh_account(&kept, "claude", "", 201_000, false));
        // Stale after 60s: refresh.
        assert!(should_refresh_account(&kept, "claude", "", 240_000, false));
        // Next reading wakes shortly after the upcoming reset (200_000 - 190_000 + 5_000 = 15s).
        assert_eq!(next_reading_in(&kept, 190_000), Duration::from_secs(15));
        // The reading after the reset came to nothing, without a network for example: not again at once, and not for ever.
        assert_eq!(next_reading_in(&kept, 201_000), RETRY_AFTER_RESET);
        assert_eq!(next_reading_in(&kept, 200_000 + RETRY_FOR), EVERY);
        // If provider still returned the expired 5% snapshot after reset, retry in 60s instead of sleeping 15m.
        kept.accounts.get_mut("claude").unwrap()[0].quota_at = Some(205_000);
        assert_eq!(next_reading_in(&kept, 215_000), RETRY_AFTER_RESET);
        assert!(!should_refresh_account(&kept, "claude", "", 220_000, false));
        assert!(should_refresh_account(&kept, "claude", "", 235_000, false));
        // Once the expired window reports full (100%), stop short-retrying.
        kept.accounts.get_mut("claude").unwrap()[0].quotas[0].left = 100.0;
        assert_eq!(next_reading_in(&kept, 215_000), EVERY);
        // Hidden harness is skipped.
        kept.hidden.insert("claude".into());
        assert!(!should_refresh_account(&kept, "claude", "", 300_000, true));
        assert_eq!(next_reading_in(&kept, 190_000), EVERY);
    }
}
