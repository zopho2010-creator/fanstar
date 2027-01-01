//! What a Harness does between the answers: programs it left running in the background, and the turns it begins by itself when one
//! of them has ended. Such a turn waits here until the gateway has made a run of it.
use std::{
    collections::{BTreeMap, VecDeque},
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

use fan_protocol::{Behind, StepStatus, tools_token};
use serde_json::{Value, json};
use tokio::{sync::Notify, task::JoinHandle};

use crate::{
    acp::Event,
    harness::{self, Adapter, Aside},
    runs::Host,
    session::Live,
    setup::sha256,
    work::cut,
};

/// So long a turn is kept that no run was made of, for example because the Bot was stopped.
const LONGEST: Duration = Duration::from_secs(3600);

/// So long it is waited for how much is left in a conversation that was made shorter.
const LEFT: Duration = Duration::from_secs(10);

struct Task {
    id: String,
    name: String,
    since: Instant,
    took: Option<Duration>,
}

/// What goes on in the background in all conversations here, for the gateway.
#[derive(Default)]
pub struct Board {
    held: Mutex<BTreeMap<u64, Vec<(Behind, Instant)>>>,
    pub news: Notify,
}
impl Board {
    fn put(&self, seat: u64, tasks: Vec<(Behind, Instant)>) {
        let mut held = self.held.lock().unwrap_or_else(PoisonError::into_inner);
        if tasks.is_empty() {
            held.remove(&seat)
        } else {
            held.insert(seat, tasks)
        };
        self.news.notify_one();
    }
    pub fn all(&self) -> Vec<Behind> {
        let held = self.held.lock().unwrap_or_else(PoisonError::into_inner);
        let told = |(task, since): &(Behind, Instant)| Behind { ms: since.elapsed().as_millis() as i64, ..task.clone() };
        held.values().flatten().map(told).collect()
    }
}
/// The place of one conversation on the board. What it says there goes with it, also when its program ended by itself.
struct Seat {
    board: Arc<Board>,
    number: u64,
    session_id: String,
}
impl Drop for Seat {
    fn drop(&mut self) {
        self.board.put(self.number, vec![]);
    }
}

#[derive(Default)]
pub struct Aloud {
    tasks: Vec<Task>,
    seat: Option<Seat>,
    /// A turn nobody asked for, from its beginning.
    pub heard: VecDeque<Event>,
    since: Option<Instant>,
    /// The gateway is being told. `true`: a run comes for it.
    telling: Option<Telling>,
    told: bool,
    /// The Harness is not there any more, and why.
    pub gone: Option<String>,
    shorter: Option<Shorter>,
}
/// The conversation was made shorter while nobody waited for an answer. How much is left is told right after it, if at all.
struct Shorter {
    since: Instant,
    left: Value,
    telling: Option<Telling>,
}
/// `true`: it was taken; `false`: it is of no use there. None: to be tried again.
type Telling = JoinHandle<Option<bool>>;

impl Aloud {
    pub fn busy(&self) -> bool {
        self.waits() || self.tasks.iter().any(|t| t.took.is_none())
    }
    /// Somebody may still come to hear it.
    fn waits(&self) -> bool {
        !self.heard.is_empty() && self.since.is_some_and(|s| s.elapsed() < LONGEST)
    }
    fn set(&mut self, now: Vec<(String, String)>) {
        for task in self.tasks.iter_mut().filter(|t| t.took.is_none() && !now.iter().any(|(id, _)| *id == t.id)) {
            task.took = Some(task.since.elapsed());
        }
        for (id, name) in now {
            if !self.tasks.iter().any(|t| t.id == id && t.took.is_none()) {
                self.tasks.push(Task { id, name, since: Instant::now(), took: None });
            }
        }
        self.show();
    }
    pub fn sit(&mut self, board: &Arc<Board>, session_id: &str) {
        static SEATS: AtomicU64 = AtomicU64::new(0);
        let number = SEATS.fetch_add(1, Ordering::Relaxed);
        self.seat = Some(Seat { board: board.clone(), number, session_id: session_id.to_owned() });
        self.show();
    }
    fn show(&self) {
        let Some(seat) = &self.seat else { return };
        let task = |t: &Task| Behind { session_id: seat.session_id.clone(), id: t.id.clone(), name: cut(&t.name, 2000), ms: 0 };
        seat.board.put(seat.number, self.tasks.iter().filter(|t| t.took.is_none()).map(|t| (task(t), t.since)).collect());
    }
    /// What ended since this was asked last: its name and how long it took.
    pub fn ended(&mut self) -> Option<(String, Duration)> {
        let last = self.tasks.iter().rev().find_map(|t| Some((t.name.clone(), t.took?)));
        self.tasks.retain(|t| t.took.is_none());
        last
    }
    /// It said something in this turn. That one begins is not enough: nothing may follow.
    fn speaks(&self) -> bool {
        self.heard.iter().any(|event| match event {
            Event::Ask { .. } => true,
            Event::Update(u) => {
                ["agent_message_chunk", "agent_thought_chunk", "tool_call"].iter().any(|kind| u["update"]["sessionUpdate"] == *kind)
            }
            _ => false,
        })
    }
    /// A run is here, which tells it instead.
    pub fn shortened(&mut self) -> Option<Value> {
        self.shorter.take_if(|s| s.telling.is_none()).map(|s| s.left)
    }
    /// A run is here: the next turn is told anew.
    pub fn listened(&mut self) {
        (self.telling, self.told) = (None, false);
    }
}

impl Live {
    /// Takes in what a message outside the protocol tells.
    pub fn note(&mut self, adapter: &dyn Adapter, method: &str, params: &Value) -> Option<Aside> {
        if let Some(inventory) = adapter.inventory(method, params, &self.cwd) {
            self.inventory = Some(inventory);
        }
        let aside = adapter.aside(method, params);
        if let Some(Aside::Tasks(tasks)) = &aside {
            self.aloud.set(tasks.clone());
            self.used = tokio::time::Instant::now();
        }
        aside
    }

    /// Between two runs. What belongs to no turn only changes what is known; a turn is kept.
    pub fn listen(&mut self, adapter: &dyn Adapter) {
        while let Ok(event) = self.events.try_recv() {
            self.sort(adapter, event);
        }
    }
    fn sort(&mut self, adapter: &dyn Adapter, event: Event) {
        let aside = match &event {
            Event::Note { method, params } => adapter.aside(method, params),
            _ => None,
        };
        let begins = aside == Some(Aside::Begins);
        if let Event::Update(update) = &event
            && self.shortens(adapter, update)
        {
            return;
        }
        if let Event::Exit(why) = event {
            self.aloud.gone = Some(why);
        } else if begins || !self.aloud.heard.is_empty() {
            if self.aloud.heard.is_empty() {
                self.aloud.since = Some(Instant::now());
            }
            self.aloud.heard.push_back(event);
            // It only did something with the conversation itself: nobody has to hear that.
            if aside == Some(Aside::Ends) && !self.aloud.speaks() {
                self.pass_over(adapter);
            }
        } else {
            match event {
                Event::Ask { id, .. } => self.acp.respond_unknown(&id),
                Event::Note { method, params } => drop(self.note(adapter, &method, &params)),
                Event::Update(update) => {
                    if let Some(offers) = harness::commands(adapter, &update) {
                        self.offers = offers;
                    } else if update["update"]["sessionUpdate"] == "session_info_update" {
                        self.told = Some(update);
                    }
                }
                _ => {}
            }
        }
    }
    /// Whether this is about the conversation being made shorter, or how much is left after that.
    fn shortens(&mut self, adapter: &dyn Adapter, update: &Value) -> bool {
        let u = &update["update"];
        if update["sessionId"].as_str().is_some_and(|id| id != self.native_id) {
            return false;
        }
        if let Some(status) = adapter.compacting(u) {
            if status == StepStatus::Done && self.aloud.shorter.is_none() {
                self.aloud.shorter = Some(Shorter { since: Instant::now(), left: json!({}), telling: None });
            }
            return true;
        }
        match &mut self.aloud.shorter {
            Some(shorter) if u["sessionUpdate"] == "usage_update" && shorter.left["used"].is_null() => {
                shorter.left = json!({"used": u["used"], "size": u["size"]});
                true
            }
            _ => false,
        }
    }
    /// The turn that was kept is of no use to anybody.
    fn pass_over(&mut self, adapter: &dyn Adapter) {
        for event in std::mem::take(&mut self.aloud.heard) {
            if let Event::Ask { id, .. } = event {
                self.acp.respond_unknown(&id);
            } else if let Event::Note { method, params } = event {
                self.note(adapter, &method, &params);
            }
        }
    }
    /// A turn is over. What came after it may be the next one.
    pub fn sort_again(&mut self, adapter: &dyn Adapter) {
        for event in std::mem::take(&mut self.aloud.heard) {
            self.sort(adapter, event);
        }
    }
}

impl Host {
    /// It speaks by itself: the gateway is told until it answers. Without a run for it nobody will hear it.
    pub async fn tell_aloud(&self, session_id: &str, live: &mut Live, adapter: &dyn Adapter) {
        if let Some(telling) = live.aloud.telling.take_if(|t| t.is_finished()) {
            match telling.await.unwrap_or_default() {
                Some(true) => live.aloud.told = true,
                Some(false) => live.pass_over(adapter),
                None => {}
            }
        }
        if live.aloud.telling.is_none() && !live.aloud.told && live.aloud.speaks() {
            live.aloud.telling = Some(self.tell(session_id, "aloud", &json!({})));
        }
        // Without a run there is no other way to know it.
        if let Some(shorter) = &mut live.aloud.shorter {
            if let Some(telling) = shorter.telling.take_if(|t| t.is_finished()) {
                if telling.await.unwrap_or_default().is_some() {
                    live.aloud.shorter = None;
                }
            } else if shorter.telling.is_none() && (!shorter.left["used"].is_null() || shorter.since.elapsed() > LEFT) {
                shorter.telling = Some(self.tell(session_id, "shortened", &shorter.left));
            }
        }
    }
    fn tell(&self, session_id: &str, what: &str, more: &Value) -> Telling {
        let key = format!("{session_id}.{}", tools_token(&sha256(self.secret.as_bytes()), session_id));
        let request = self.http.post(self.setup.url(what)).bearer_auth(key).timeout(Duration::from_secs(20)).json(more);
        tokio::spawn(async move {
            let status = request.send().await.ok()?.status();
            if status.is_success() { Some(true) } else { status.is_client_error().then_some(false) }
        })
    }
}
