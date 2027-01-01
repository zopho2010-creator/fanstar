//! One run from beginning to end. Only the formal answer of the Harness ends a turn; nothing is guessed from text or silence.
mod ask;
mod converse;
pub(crate) use converse::compacted;
mod start;

use std::{
    collections::{BTreeSet, HashMap, HashSet},
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

use fan_protocol::{AskOption, Body, HostError, Part, Report, RunState, Spec, kit::Item};
use serde_json::{Value, json};
use tokio::{sync::watch, time::Instant};

use crate::{
    git::Branch,
    harness::{self, Adapter, Used},
    proc,
    range::{Folders, Kind},
    runs::{Host, Order, close},
    session::{Live, Trouble},
    tree::{self, Before},
};

/// A text grows up to this size, then the next one begins: so little is sent again.
const PIECE: usize = 4096;
/// Text arrives in small bits; pages get it twice a second.
const TOGETHER: Duration = Duration::from_millis(500);
const LONGEST_OUTPUT: usize = 20_000;
const LONGEST_DIFF: usize = 60_000;
/// A Harness that has not stopped by then is ended.
const STOPPING: Duration = Duration::from_secs(10);
const PICTURE: u64 = 5 << 20;
/// So many of one turn are sent.
const PICTURES: usize = 10;
/// So many it looked at are kept to be shown.
const LOOKED: usize = 30;

struct Pending {
    pos: i64,
    id: Value,
    /// The offered options; none for a question.
    options: Option<Vec<AskOption>>,
    /// What it wants to do; none for a question.
    kind: Option<Kind>,
}

struct Call {
    pos: i64,
    kind: Kind,
    paths: Vec<PathBuf>,
    used: Option<Used>,
    /// One of fan's own tools, by its name.
    own: Option<String>,
    /// Which entry of `commands` it is.
    command: Option<usize>,
}

struct Work {
    host: Arc<Host>,
    spec: Spec,
    orders: watch::Receiver<Order>,
    adapter: Option<Arc<dyn Adapter>>,
    head: Report,
    parts: Vec<Part>,
    /// Pictures the Harness made, and their kind: sent at the end of the turn.
    pictures: Vec<(Vec<u8>, String)>,
    changed: BTreeSet<i64>,
    /// When the changes are to be sent.
    due: Option<Instant>,
    /// Where the current answer begins.
    from: i64,
    /// The last part still grows.
    growing: bool,
    /// What its pack should give it.
    items: Vec<Item>,
    calls: HashMap<String, Call>,
    looked: usize,
    /// Where its plan is.
    plan: Option<i64>,
    /// The messages of this run in one line each: no name for the conversation.
    asked_for: Vec<String>,
    /// The notice about a conversation that was made shorter, as long as it may still hear how much is left, and how often.
    compacting: Option<(i64, u8)>,
    /// That goes on just now.
    folding: bool,
    pending: Vec<Pending>,
    given: HashSet<i64>,
    tried: HashSet<String>,
    /// The last thing that happened was a refusal.
    refused: bool,
    /// The owner chose another permission since it began. A Harness may only heed that in its next turn, so this program answers.
    changed_mind: bool,
    /// When commands ran, or may have.
    commands: Vec<(u64, u64)>,
    /// The branches there were when it began, and whether a step may have made some since.
    before: Option<Before>,
    looking: bool,
}

struct Workplace {
    cwd: PathBuf,
    folders: Option<Folders>,
    /// What was sent to this conversation and what it makes for fan. It is no folder of the user, so nobody is asked about it.
    own: Folders,
    branch: Option<Branch>,
    /// What the others pushed is there, so the own work can go out.
    shared: bool,
}

pub async fn perform(host: Arc<Host>, head: Report, spec: Spec, orders: watch::Receiver<Order>) {
    // The run before in the same conversation gives back its Harness when it is over.
    let slot = host.slot(&spec.session_id);
    let mut live = slot.lock().await;
    let mut work = Work {
        host,
        spec,
        orders,
        adapter: None,
        head,
        parts: vec![],
        changed: BTreeSet::new(),
        due: None,
        from: 0,
        growing: false,
        pictures: vec![],
        items: vec![],
        calls: HashMap::new(),
        looked: 0,
        plan: None,
        asked_for: vec![],
        compacting: None,
        folding: false,
        pending: vec![],
        given: HashSet::new(),
        tried: HashSet::new(),
        refused: false,
        changed_mind: false,
        commands: vec![],
        before: None,
        looking: false,
    };
    let mut workplace = None;
    let end = work.go(&mut live, &mut workplace).await;
    match &mut *live {
        Some(l) if end.is_ok() => {
            l.used = Instant::now();
            let now = proc::now();
            l.commands.extend(work.commands.drain(..).map(|(from, to)| (from, to.min(now))));
        }
        // Its state is not known any more. The next run continues the conversation in a new program.
        _ => *live = None,
    }
    if let Some(place) = &workplace {
        work.find_made(&place.cwd).await;
    }
    if let Some(branch) = workplace.as_ref().and_then(|w| w.branch.as_ref()) {
        match branch.finish("繁星：一轮改动").await {
            Ok(state) => work.head.branch = Some(state),
            Err(error) => work.add(Body::notice("branch", format!("保存到分支失败：{}", error.detail.unwrap_or(error.message)))),
        }
    }
    if let (Some(shared), Some(place)) = (&work.spec.shared, workplace.filter(|w| w.shared)) {
        match crate::git::push(&place.cwd, shared).await {
            Ok(_) => work.head.shared = Some(json!({"pushed": true, "branch": shared.branch})),
            Err(error) => work.not_shared(&error),
        }
    }
    let quota_hit = matches!(&end, Err(trouble) if trouble.reason == "quota");
    let finished = matches!(&end, Ok(RunState::Done));
    work.end(end);
    if work.spec.api.is_none() && (quota_hit || finished) {
        work.host.refresh_account(&work.spec.harness, work.spec.account.as_deref(), quota_hit);
    }
}

impl Work {
    fn not_shared(&mut self, error: &HostError) {
        self.head.shared = Some(json!({"pushed": false, "trouble": error.message, "detail": error.detail}));
    }
    /// The branches it has made itself, as far as its steps tell.
    async fn find_made(&mut self, folder: &Path) {
        let Some(before) = &self.before else { return };
        let steps = self.parts.iter().filter_map(|p| match &p.body {
            Body::Step { title, command, output, .. } => Some((if command.is_empty() { title } else { command }.as_str(), output.as_str())),
            _ => None,
        });
        let said: Vec<(&str, &str)> = steps.filter(|(command, output)| tree::may_make(command, output)).collect();
        if !said.is_empty() {
            self.head.made = before.made(folder, &said).await;
        }
    }
    /// Ready when somebody wants it to stop.
    async fn stopped(orders: &mut watch::Receiver<Order>) {
        while !orders.borrow_and_update().stop {
            if orders.changed().await.is_err() {
                std::future::pending::<()>().await;
            }
        }
    }

    async fn go(&mut self, slot: &mut Option<Live>, out: &mut Option<Workplace>) -> Result<RunState, Trouble> {
        let mut orders = self.orders.clone();
        // Nobody replaces its program or removes the account while it works, and it waits for whoever does so now.
        let harness = &self.spec.harness;
        let gates = [self.host.gate(harness), self.host.gate(&format!("{harness}/{}", self.spec.account.as_deref().unwrap_or_default()))];
        let started = async {
            let guards = (gates[0].read().await, gates[1].read().await);
            self.start(slot, out).await.map(|started| (started, guards))
        };
        let started = tokio::select! {
            biased;
            () = Self::stopped(&mut orders) => return Ok(RunState::Stopped), // nothing was given to the model
            started = started => started,
        };
        let ((adapter, inputs), _guards) = started?;
        let (Some(live), Some(place)) = (slot.as_mut(), out.as_ref()) else { return Err(Trouble::new("host_failed", "")) };
        self.converse(live, &*adapter, place, inputs).await
    }

    // ---- before the first word

    fn flush(&mut self, at_once: bool) {
        self.due = None;
        self.head.ver += 1;
        let ver = self.head.ver;
        let changed: Vec<Part> = std::mem::take(&mut self.changed)
            .into_iter()
            .map(|pos| {
                let part = &mut self.parts[pos as usize];
                part.ver = ver;
                part.clone()
            })
            .collect();
        self.host.put(self.head.clone(), changed, at_once);
    }

    fn end(&mut self, end: Result<RunState, Trouble>) {
        for i in 0..self.parts.len() {
            if close(&mut self.parts[i], 0) {
                self.changed.insert(i as i64);
            }
        }
        match end {
            Ok(state) => self.head.state = state,
            Err(trouble) if trouble.reason == "stopped" => self.head.state = RunState::Stopped,
            Err(trouble) => {
                self.head.state = RunState::Failed;
                self.head.reason = Some(trouble.reason.into());
                self.head.detail = Some(cut(&trouble.detail, 2000));
            }
        }
        self.flush(true);
    }
}

fn reason_of(adapter: &dyn Adapter, why: &str) -> Trouble {
    Trouble::new(harness::reason(adapter, why).unwrap_or("harness_exited"), why)
}

async fn wait_until(at: Option<Instant>) {
    match at {
        Some(at) => tokio::time::sleep_until(at).await,
        None => std::future::pending().await,
    }
}

pub(crate) fn cut(text: &str, most: usize) -> String {
    if text.len() <= most { text.to_owned() } else { format!("{}…", &text[..text.floor_char_boundary(most)]) }
}
/// For what is shown as it is, such as a command: only its beginning, and whether something is missing.
pub(crate) fn begin(text: &str, most: usize) -> (String, bool) {
    (text[..text.floor_char_boundary(most)].to_owned(), text.len() > most)
}
/// Notes whether this field lacks its end.
pub(crate) fn mark(cut: &mut Vec<String>, name: &str, short: bool) {
    cut.retain(|n| n != name);
    if short {
        cut.push(name.to_owned());
    }
}
