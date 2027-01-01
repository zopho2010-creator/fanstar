//! The runs this computer has, and what the gateway knows about them. Orders and reports are always the complete current state,
//! so each may be repeated, late or lost.
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    path::PathBuf,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::Duration,
};

use fan_protocol::{
    ApiAccess, Awake, Body, Given, Harness, Held, Input, Part, Permission, Place, Report, RunState, Secrets, Spec, StepStatus, Update,
};
use tokio::{
    sync::{Mutex as Turn, Notify, RwLock, watch},
    task::JoinSet,
    time::Instant,
};

use crate::{
    accounts::SignIn,
    aside::Board,
    git::fail,
    journal::Journal,
    proc::{self, Proc},
    session::{Live, Trouble},
    setup::Setup,
    upkeep::Kept,
    work::{self, compacted},
};

/// A Harness without work is ended after this time; the conversation is continued when it is needed again. The makers of models
/// keep what was said for up to an hour, so this is a little longer.
const IDLE: Duration = Duration::from_secs(65 * 60);
/// The same while memory is short.
const IDLE_SHORT: Duration = Duration::from_secs(10 * 60);
const SHORT: u64 = 2 << 30;
/// What is not confirmed by then is sent again.
const AGAIN: Duration = Duration::from_secs(30);

/// What is wanted of a run by now, apart from what never changes.
#[derive(Debug, Clone, Default)]
pub struct Order {
    pub inputs: Vec<Input>,
    pub answers: Vec<Given>,
    pub stop: bool,
    /// What the owner allows by now. None: as at the beginning.
    pub permission: Option<Permission>,
    /// For the MCP servers of its pack. Only ever here in memory.
    pub secrets: Secrets,
    /// Only here and in the program that uses it, never in the notes.
    pub api: Option<ApiAccess>,
}

struct Run {
    /// Without parts.
    head: Report,
    /// Those the gateway has not confirmed.
    parts: BTreeMap<i64, Part>,
    confirmed: i64,
    /// The version that first told what the Harness has. It is long, and never sent again once it is confirmed.
    told: i64,
    /// The last version sent on this connection, and when.
    sent: Option<(i64, Instant)>,
    /// To the work, while it is under way.
    order: Option<watch::Sender<Order>>,
}

/// The Harness of a conversation, kept for the next run. Whoever has the turn may use it.
pub type Slot = Arc<Turn<Option<Live>>>;

fn patience(free_memory: Option<u64>) -> Duration {
    if free_memory.is_some_and(|free| free < SHORT) { IDLE_SHORT } else { IDLE }
}

pub struct Host {
    pub setup: Setup,
    pub journal: Journal,
    pub secret: String,
    pub http: reqwest::Client,
    pub harnesses: Mutex<Vec<Harness>>,
    pub kept: Mutex<Kept>,
    pub sign_ins: Mutex<BTreeMap<String, SignIn>>,
    pub gates: Mutex<HashMap<String, Arc<RwLock<()>>>>,
    /// Harnesses that are being updated, or the outcome of their latest update.
    pub updating: Mutex<HashMap<String, crate::upkeep::HarnessUpdate>>,
    pub update: Mutex<Option<Update>>,
    /// One look at the accounts at a time.
    pub reading: Turn<()>,
    pub build: String,
    pub files: BTreeMap<String, String>,
    /// It is about to end for a new version.
    closed: Mutex<bool>,
    /// Something is to be told to the gateway.
    pub news: Notify,
    /// What goes on in the background.
    pub board: Arc<Board>,
    /// Which of its owner's computers this is, once the gateway has said so.
    pub me: Mutex<Option<String>>,
    /// When it is kept from going to sleep. Noted, so that it also holds while there is no connection.
    awake: Mutex<Awake>,
    /// What `state.json` says at the moment.
    pub shown: Mutex<String>,
    runs: Mutex<HashMap<String, Run>>,
    slots: Mutex<HashMap<String, Slot>>,
}

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Nothing is under way in a run that is over.
pub fn close(part: &mut Part, ver: i64) -> bool {
    match &mut part.body {
        Body::Step { status, .. } if *status == StepStatus::Running => *status = StepStatus::Failed,
        Body::Notice { status: Some(status), text, .. } if *status == StepStatus::Running => {
            *status = StepStatus::Failed;
            compacted(*status).clone_into(text);
        }
        Body::Ask(ask) if !ask.closed => ask.closed = true,
        _ => return false,
    }
    part.ver = ver;
    true
}

impl Host {
    pub fn new(setup: Setup, journal: Journal, secret: String) -> Result<Self, String> {
        let name = [("x-fan-client".parse(), concat!("host/", env!("CARGO_PKG_VERSION")).parse())];
        let name = name.into_iter().filter_map(|(k, v)| Some((k.ok()?, v.ok()?))).collect();
        let http = reqwest::Client::builder()
            .default_headers(name)
            .connect_timeout(Duration::from_secs(20))
            .timeout(Duration::from_secs(120))
            .build()
            .map_err(|e| e.to_string())?;
        // What a crash left behind is ended. Those runs have an unknown outcome, which is told; they are not done again.
        proc::end_leftovers(&journal.note::<Vec<Proc>>("programs")?.unwrap_or_default());
        let mut runs = HashMap::new();
        for mut head in journal.runs()? {
            if head.state.active() {
                head.ver += 1;
                head.state = RunState::Unknown;
                head.reason = Some("host_restarted".into());
                let ver = head.ver;
                for part in &mut head.parts {
                    close(part, ver);
                }
                let parts = std::mem::take(&mut head.parts);
                journal.keep(&head, &parts, true)?;
                head.parts = parts;
            }
            let parts = std::mem::take(&mut head.parts).into_iter().map(|p| (p.pos, p)).collect();
            runs.insert(head.run_id.clone(), Run { told: head.ver, head, parts, confirmed: 0, sent: None, order: None });
        }
        let harnesses = journal.note("harnesses")?.unwrap_or_default();
        let kept = journal.note("kept")?.unwrap_or_default();
        let awake = journal.note("awake")?.unwrap_or_default();
        Ok(Self {
            setup,
            journal,
            secret,
            http,
            harnesses: Mutex::new(harnesses),
            kept: Mutex::new(kept),
            sign_ins: Mutex::default(),
            gates: Mutex::default(),
            updating: Mutex::default(),
            update: Mutex::new(crate::upkeep::taken_back()),
            reading: Turn::default(),
            build: crate::upkeep::build(),
            files: crate::upkeep::files(),
            closed: Mutex::default(),
            news: Notify::new(),
            board: Arc::default(),
            me: Mutex::default(),
            awake: Mutex::new(awake),
            shown: Mutex::default(),
            runs: Mutex::new(runs),
            slots: Mutex::default(),
        })
    }

    // ---- what the gateway says

    pub fn order(self: &Arc<Self>, run_id: String, spec: Spec, order: Order) {
        let mut runs = locked(&self.runs);
        if let Some(run) = runs.get(&run_id) {
            if let Some(tell) = &run.order {
                tell.send_replace(order);
            }
            return; // when it is over, its report goes out again until it is confirmed
        }
        if *locked(&self.closed) {
            return; // the order comes again when this program is back
        }
        let head = Report {
            run_id: run_id.clone(),
            ver: 1,
            state: RunState::Starting,
            reason: None,
            detail: None,
            native_id: spec.native_id.clone(),
            accepted: vec![],
            parts: vec![],
            usage: None,
            branch: None,
            shared: None,
            inventory: None,
            title: None,
            model: None,
            made: None,
        };
        // First the note, then the work. Without a note nothing is started; the order comes again.
        if let Err(error) = self.journal.keep(&head, &[], true) {
            tracing::error!("run {run_id} cannot be noted: {error}");
            return;
        }
        let (tell, orders) = watch::channel(order);
        runs.insert(
            run_id.clone(),
            Run { head: head.clone(), parts: BTreeMap::new(), confirmed: 0, told: 0, sent: None, order: Some(tell) },
        );
        drop(runs);
        self.news.notify_one();
        let host = self.clone();
        tokio::spawn(async move {
            let working = tokio::spawn(work::perform(host.clone(), head, spec, orders));
            if let Err(error) = working.await {
                tracing::error!("run {run_id} broke off: {error}");
                host.break_off(&run_id);
            }
        });
    }
    /// A mistake in this program must not leave a run that never ends.
    fn break_off(&self, run_id: &str) {
        let head = locked(&self.runs).get(run_id).map(|r| r.head.clone());
        if let Some(mut head) = head {
            head.ver += 1;
            (head.state, head.reason) = (RunState::Unknown, Some("host_failed".into()));
            self.put(head, vec![], true);
        }
    }

    pub fn set_awake(&self, awake: Awake) {
        if std::mem::replace(&mut *locked(&self.awake), awake) != awake
            && let Err(error) = self.journal.set_note("awake", &awake)
        {
            tracing::warn!("{error}");
        }
    }

    pub fn got(&self, run_id: &str, ver: i64) {
        let mut runs = locked(&self.runs);
        let Some(run) = runs.get_mut(run_id) else { return };
        run.confirmed = run.confirmed.max(ver);
        let done: Vec<i64> = run.parts.values().filter(|p| p.ver <= ver).map(|p| p.pos).collect();
        if !done.is_empty() {
            run.parts.retain(|_, p| p.ver > ver);
            if let Err(error) = self.journal.confirmed(run_id, &done) {
                tracing::warn!("{error}");
            }
        }
    }

    pub fn forget(&self, run_id: &str) {
        if let Some(run) = locked(&self.runs).remove(run_id)
            && let Some(tell) = run.order
        {
            tell.send_modify(|order| order.stop = true); // the work ends by itself, and nobody hears about it
        }
        if let Err(error) = self.journal.forget(run_id) {
            tracing::warn!("{error}");
        }
    }

    // ---- what the gateway is told

    /// How a run is now. A run that was forgotten meanwhile stays forgotten.
    pub fn put(&self, head: Report, changed: Vec<Part>, at_once: bool) {
        let mut runs = locked(&self.runs);
        let Some(run) = runs.get_mut(&head.run_id) else { return };
        if let Err(error) = self.journal.keep(&head, &changed, at_once) {
            tracing::error!("{error}");
        }
        run.parts.extend(changed.into_iter().map(|p| (p.pos, p)));
        if !head.state.active() {
            tracing::info!(run = head.run_id, state = head.state.as_str(), reason = head.reason, "over");
            run.order = None;
        }
        if run.head.inventory != head.inventory {
            run.told = head.ver;
        }
        run.head = head;
        drop(runs);
        self.news.notify_one();
    }

    pub fn held(&self) -> Vec<Held> {
        let mut runs = locked(&self.runs);
        runs.values_mut().for_each(|r| r.sent = None);
        runs.values().map(|r| Held { run_id: r.head.run_id.clone(), ver: r.head.ver }).collect()
    }
    /// Reports that are due: new ones, and those nobody has confirmed for a while.
    pub fn due(&self) -> Vec<Report> {
        let mut runs = locked(&self.runs);
        let due = runs
            .values_mut()
            .filter(|r| r.head.ver > r.confirmed && r.sent.is_none_or(|(ver, at)| ver < r.head.ver || at.elapsed() > AGAIN));
        due.map(|run| {
            run.sent = Some((run.head.ver, Instant::now()));
            let inventory = run.head.inventory.clone().filter(|_| run.confirmed < run.told);
            Report { parts: run.parts.values().cloned().collect(), inventory, ..run.head.clone() }
        })
        .collect()
    }

    // ---- folders and programs

    pub fn place(&self, place: &Place) -> Result<PathBuf, Trouble> {
        match place {
            Place::Own(path) => {
                let folder = self.setup.own(path).map_err(|e| Trouble::new("directory_missing", e))?;
                std::fs::create_dir_all(&folder).map_err(|e| Trouble::new("directory_missing", e.to_string()))?;
                Ok(folder)
            }
            Place::Directory(path) => {
                let folder = PathBuf::from(path);
                if !folder.is_absolute() || !folder.is_dir() {
                    return Err(Trouble::new("directory_missing", path));
                }
                match crate::files::protected(&folder, &self.setup.data) {
                    Some(why) => Err(Trouble::new("directory_missing", format!("{path}：{why}"))),
                    None => Ok(folder),
                }
            }
        }
    }

    pub fn slot(&self, session_id: &str) -> Slot {
        locked(&self.slots).entry(session_id.to_owned()).or_default().clone()
    }

    /// How many tasks are under way.
    pub fn at_work(&self) -> usize {
        locked(&self.runs).values().filter(|r| r.order.is_some()).count()
    }
    fn is_busy(&self) -> bool {
        self.at_work() > 0
    }

    /// From now on nothing new is begun, unless something is under way.
    pub fn close(&self) -> bool {
        let runs = locked(&self.runs);
        let quiet = !runs.values().any(|r| r.order.is_some());
        *locked(&self.closed) = quiet;
        quiet
    }
    /// Ends Harnesses that only wait for the next message; `false` if one of them is still wanted.
    pub fn end_idle(&self, which: impl Fn(&Live) -> bool) -> bool {
        let slots: Vec<Slot> = locked(&self.slots).values().cloned().collect();
        let mut all = true;
        for slot in slots {
            let Ok(mut live) = slot.try_lock() else { continue }; // at work: whoever asks sees that by the gate or the runs
            if live.as_ref().is_some_and(&which) {
                if live.as_ref().is_some_and(Live::background) {
                    all = false;
                } else {
                    *live = None;
                }
            }
        }
        all
    }

    /// Ends what is idle, keeps the computer awake, and notes every program started here while work is under way: some leave the job.
    pub async fn look_after(self: Arc<Self>) {
        let mut noted: HashSet<Proc> = HashSet::new();
        let (hold, mut held) = (crate::awake::Hold::new(), false);
        let mut custom_gen = crate::harness::custom_generation();
        let mut every = tokio::time::interval(Duration::from_secs(2));
        loop {
            every.tick().await;
            let now_gen = crate::harness::custom_generation();
            if now_gen != custom_gen {
                custom_gen = now_gen;
                self.end_idle(|l| crate::harness::custom::is_custom(&l.harness)); // the next message starts it as it is written now
                let host = self.clone();
                tokio::spawn(async move { host.scan_added().await });
            }
            let slots: Vec<(String, Slot)> = locked(&self.slots).iter().map(|(id, slot)| (id.clone(), slot.clone())).collect();
            let (mut open, mut behind, patience) = (false, false, patience(proc::free_memory()));
            for (id, slot) in slots {
                let Ok(mut live) = slot.try_lock() else {
                    open = true;
                    continue;
                };
                if let Some(l) = live.as_mut()
                    && let Some(adapter) = crate::harness::by_id(&l.harness)
                {
                    l.listen(&*adapter);
                    self.tell_aloud(&id, l, &*adapter).await;
                }
                if live.as_ref().is_some_and(|l| l.aloud.gone.is_some()) {
                    *live = None;
                }
                if live.as_ref().is_some_and(|l| l.used.elapsed() > patience && !l.background()) {
                    *live = None;
                }
                open |= live.is_some();
                behind |= live.as_ref().is_some_and(Live::background);
                if live.is_none() {
                    drop(live);
                    let mut slots = locked(&self.slots);
                    // Nobody else has it: only this list and the copy here.
                    if Arc::strong_count(&slot) == 2 {
                        slots.remove(&id);
                    }
                }
            }
            let awake = crate::awake::wanted(*locked(&self.awake), behind || self.is_busy(), crate::awake::on_battery());
            if awake != held && hold.as_ref().is_some_and(|h| h.set(awake)) {
                held = awake;
                tracing::info!("{}", if awake { "the computer is kept awake" } else { "the computer may sleep" });
            }
            if !open && !self.is_busy() && noted.is_empty() {
                continue;
            }
            let now = tokio::task::spawn_blocking(|| proc::descendants(std::process::id())).await.unwrap_or_default();
            let mut all: HashSet<Proc> = noted.iter().copied().filter(|p| proc::started(p.pid) == Some(p.started)).collect();
            all.extend(now);
            if all != noted {
                noted = all;
                if let Err(error) = self.journal.set_note("programs", &noted.iter().collect::<Vec<_>>()) {
                    tracing::warn!("{error}");
                }
            }
        }
    }

    /// Look which Harnesses are there, one search at a time. Each is told as soon as it is known: a slow one holds up no other.
    pub async fn scan(self: &Arc<Self>, only: Option<&str>) {
        static SEARCH: Turn<()> = Turn::const_new(());
        let _turn = SEARCH.lock().await;
        let all = crate::harness::all();
        let order: Vec<String> = all.iter().map(|a| a.id().to_owned()).collect();
        locked(&self.harnesses).retain(|h| order.iter().any(|id| id == &h.id));
        let mut looking = JoinSet::new();
        let known = locked(&self.harnesses).clone();
        for adapter in all.into_iter().filter(|a| only.is_none_or(|id| id == a.id())) {
            let (host, old) = (self.clone(), known.iter().find(|h| h.id == adapter.id()).cloned());
            // What the owner does not want to see is not started either.
            if old.is_some() && self.kept(|k| k.hidden.contains(adapter.id())) {
                continue;
            }
            self.know_own_account(&*adapter);
            looking.spawn(async move { (adapter.id().to_owned(), crate::session::look(&host, &*adapter, old.as_ref()).await) });
        }
        while let Some(looked) = looking.join_next().await {
            let (id, now) = match looked {
                Ok(looked) => looked,
                Err(error) => {
                    tracing::error!("a search broke off: {error}");
                    continue;
                }
            };
            let found = {
                let mut list = locked(&self.harnesses);
                list.retain(|h| h.id != id);
                list.extend(now);
                list.sort_by_key(|h| order.iter().position(|o| o == &h.id));
                list.clone()
            };
            if let Err(error) = self.journal.set_note("harnesses", &found) {
                tracing::warn!("{error}");
            }
            self.news.notify_one();
        }
    }
    /// The programs the owner added, after a change in `config.json`.
    async fn scan_added(self: &Arc<Self>) {
        let ids = crate::harness::custom::ids();
        locked(&self.harnesses).retain(|h| !crate::harness::custom::is_custom(&h.id) || ids.contains(&h.id));
        self.news.notify_one();
        for id in ids {
            self.scan(Some(&id)).await;
        }
    }
    /// It is there and will be looked at in a moment.
    pub fn checking(&self, id: &str) {
        let Some(adapter) = crate::harness::by_id(id) else { return };
        let mut list = locked(&self.harnesses);
        if let Some(there) = list.iter_mut().find(|h| h.id == id) {
            (there.name, there.state) = (adapter.name().into(), "checking".into());
        } else {
            list.push(Harness { id: id.into(), name: adapter.name().into(), state: "checking".into(), custom: true, ..Harness::default() });
        }
        drop(list);
        self.news.notify_one();
    }
    /// A Harness that is not on this computer any more.
    pub fn gone(&self, id: &str) {
        locked(&self.harnesses).retain(|h| h.id != id);
        self.news.notify_one();
    }

    // ---- questions that want their answer at once

    pub async fn ask(self: &Arc<Self>, op: &str, args: serde_json::Value) -> Result<serde_json::Value, fan_protocol::HostError> {
        let data = &self.setup.data;
        let word = |name: &str| args[name].as_str().map(str::to_owned);
        let harness = word("harness").unwrap_or_default();
        match op {
            "harness.scan" => {
                self.scan(None).await;
                return Ok(serde_json::json!({"harnesses": self.found()}));
            }
            "harness.set" => return self.set_harness(&harness, &args).await,
            "harness.update" => return self.update_harness(&harness).await,
            "host.update" => return self.update_self(args["files"].clone()),
            "screen.off" => {
                // Whoever pressed the button on this very computer still has a hand on the mouse, which would wake it.
                tokio::time::sleep(Duration::from_millis(1500)).await;
                return match tokio::task::spawn_blocking(crate::awake::screen_off).await {
                    Ok(true) => Ok(serde_json::json!({})),
                    _ => Err(fail("screen", "屏幕无法关闭", "")),
                };
            }
            "account.login" => return self.sign_in(&harness, word("account")).await,
            "account.code" => return self.paste(&word("login").unwrap_or_default(), &word("code").unwrap_or_default()).await,
            "account.cancel" => {
                self.cancel_sign_in(&word("login").unwrap_or_default());
                return Ok(serde_json::json!({}));
            }
            "account.read" => {
                self.read_accounts(Some((&harness, &word("account").unwrap_or_default()))).await;
                return Ok(serde_json::json!({}));
            }
            "account.remove" => return self.remove_account(&harness, &word("account").unwrap_or_default()).await,
            "history.list" => return self.list_history(&harness, word("account").as_deref()).await,
            "context.read" => {
                let spec = serde_json::from_value(args["spec"].clone()).map_err(|e| fail("invalid", "请求无效", e.to_string()))?;
                return Ok(serde_json::json!(self.weigh(&spec).await?));
            }
            "memory.list" => return crate::remembered::list(&harness),
            "memory.sort" => return self.sort_remembered(&harness, &args),
            "history.read" => {
                let old = serde_json::from_value(args.clone()).map_err(|e| fail("invalid", "请求无效", e.to_string()))?;
                return self.read_history(&harness, word("account").as_deref(), &old).await;
            }
            _ if op.starts_with("acp.") => return self.added(op, &args).await,
            _ => {}
        }
        if op == "library.find" {
            let place: Place = serde_json::from_value(args["place"].clone()).map_err(|e| fail("invalid", "没有写明目录", e.to_string()))?;
            let tree: Option<fan_protocol::Worktree> = serde_json::from_value(args["worktree"].clone()).unwrap_or_default();
            let folder = self.place(&place).map_err(|t| fail(t.reason, "找不到工作目录", t.detail))?;
            let folder = crate::git::workplace(&folder, tree.as_ref(), data).await;
            let (name, paths) = (word("name").unwrap_or_default(), serde_json::from_value::<Vec<String>>(args["paths"].clone()));
            let looking = move || {
                let adapter = crate::harness::by_id(&harness)?;
                crate::scan::find(&*adapter, &folder, &name, &paths.unwrap_or_default())
            };
            let found = tokio::task::spawn_blocking(looking).await.map_err(|e| fail("host_failed", "电脑端出错", e.to_string()))?;
            return found.ok_or_else(|| fail("gone", "电脑上已找不到这个 Skill", ""));
        }
        if let Some(op) = op.strip_prefix("library.") {
            let ids: Vec<String> = serde_json::from_value(args["ids"].clone()).unwrap_or_default();
            let op = op.to_owned();
            let looking = move || match &*op {
                "scan" => Ok(crate::scan::list()),
                "take" => crate::scan::take(&ids).map_err(|why| fail("too_much", why, "")),
                "check" => Ok(crate::scan::missing(&args["programs"])),
                _ => Err(fail("outdated", "电脑端需要更新", op)),
            };
            return tokio::task::spawn_blocking(looking).await.unwrap_or_else(|e| Err(fail("host_failed", "电脑端出错", e.to_string())));
        }
        if op == "sent.read" {
            let (data, held, from) = (data.clone(), word("held").unwrap_or_default(), args["from"].as_u64().unwrap_or(0));
            let reading = move || crate::sent::read(&data, &held, from);
            return tokio::task::spawn_blocking(reading).await.unwrap_or_else(|e| Err(fail("host_failed", "电脑端出错", e.to_string())));
        }
        if op == "fs.list" || op == "fs.mkdir" {
            let (data, path, name) = (data.clone(), word("path"), word("name").unwrap_or_default());
            let making = op == "fs.mkdir";
            let looking = move || {
                if making {
                    crate::files::make(&path.unwrap_or_default(), &name, &data)
                } else {
                    crate::files::list(path.as_deref(), &data)
                }
            };
            return tokio::task::spawn_blocking(looking).await.unwrap_or_else(|e| Err(fail("host_failed", "电脑端出错", e.to_string())));
        }
        let place: Place = serde_json::from_value(args["place"].clone()).map_err(|e| fail("invalid", "没有写明目录", e.to_string()))?;
        let tree: Option<fan_protocol::Worktree> = serde_json::from_value(args["worktree"].clone()).unwrap_or_default();
        let folder = self.place(&place).map_err(|t| fail(t.reason, "找不到工作目录", t.detail))?;
        let (path, seen, mut tree) = (word("path").unwrap_or_default(), word("head").unwrap_or_default(), tree.as_ref());
        let name = word("branch");
        let name = name.as_deref();
        // A folder in there, only to be looked at.
        let deeper = word("inside");
        let folder = match &deeper {
            Some(deeper) if matches!(op, "git.tree" | "git.status" | "git.diff") => {
                tree = None;
                crate::files::within(&folder, deeper, data)?
            }
            Some(_) => return Err(fail("invalid", "这里只能查看", "")),
            None => folder,
        };
        let answer = match op {
            "fs.read" => {
                let folder = crate::git::workplace(&folder, tree, data).await;
                let named = args["named"] == true;
                let (from, stamp, data) = (args["from"].as_u64(), word("stamp"), data.clone());
                let reading = move || crate::files::read(&folder, &path, named, from, stamp.as_deref(), &data);
                tokio::task::spawn_blocking(reading).await.unwrap_or_else(|e| Err(fail("host_failed", "电脑端出错", e.to_string())))
            }
            "git.tree" => {
                let own: Vec<String> = serde_json::from_value(args["own"].clone()).unwrap_or_default();
                crate::tree::tree(&folder, tree, &own, data).await
            }
            "git.status" => crate::git::status(&folder, tree, name, data).await,
            "git.diff" => crate::git::diff(&folder, tree, name, data, &path).await,
            "git.merge" => crate::git::finish(&folder, tree, name, data, &seen, true).await,
            "git.discard" => crate::git::finish(&folder, tree, name, data, &seen, false).await,
            _ => Err(fail("outdated", "电脑端需要更新", op)),
        };
        // Said again, so that the gateway knows it was understood.
        answer.map(|mut seen| {
            if let Some(deeper) = deeper {
                seen["inside"] = deeper.into();
            }
            seen
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_waits_less_when_memory_is_short() {
        assert_eq!(patience(Some(8 << 30)).as_secs(), 65 * 60);
        assert_eq!(patience(Some((2 << 30) - 1)).as_secs(), 10 * 60);
        assert_eq!(patience(None).as_secs(), 65 * 60);
    }
}
