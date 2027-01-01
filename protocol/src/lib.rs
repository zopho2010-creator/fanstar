//! What the gateway and a computer say to each other. Both sides always send the complete current state of a run,
//! so a message that is lost, repeated or late changes nothing. Published fields are only ever added.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

pub mod kit;

pub use kit::{Command, Inventory, Kit, Origin, Secrets};

/// Raised only when an older computer program could misunderstand a run.
pub const PROTOCOL: u32 = 1;
pub const HEARTBEAT_SECS: u64 = 20;
pub const SILENCE_SECS: u64 = 45;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RunState {
    Starting,
    Running,
    Waiting,
    Done,
    Failed,
    Stopped,
    Unknown,
}

impl RunState {
    pub fn active(self) -> bool {
        matches!(self, Self::Starting | Self::Running | Self::Waiting)
    }
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Starting => "starting",
            Self::Running => "running",
            Self::Waiting => "waiting",
            Self::Done => "done",
            Self::Failed => "failed",
            Self::Stopped => "stopped",
            Self::Unknown => "unknown",
        }
    }
}

/// What fan's own tools sign in with, for one conversation of one computer. Both sides can make it, so it is never sent or stored.
pub fn tools_token(credential_hash: &str, session_id: &str) -> String {
    use hmac::{Hmac, Mac};
    let mut mac = Hmac::<sha2::Sha256>::new_from_slice(credential_hash.as_bytes()).expect("any length will do");
    mac.update(b"tools:");
    mac.update(session_id.as_bytes());
    mac.finalize().into_bytes().iter().map(|b| format!("{b:02x}")).collect()
}

/// The four permission modes every Harness is mapped to, from the least to the most.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Permission {
    Read,
    Ask,
    Edits,
    Full,
}

/// A folder: one the owner chose, or one below the computer program's own folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "path", rename_all = "lowercase")]
pub enum Place {
    Directory(String),
    Own(String),
}

/// Enforced on the computer, whatever the permission mode says. Without a range every file is allowed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Limits {
    pub commands: bool,
    pub range: Option<Range>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Range {
    pub write: Vec<Place>,
    pub read: Vec<Place>,
}

/// Work in a branch of its own instead of the folder itself.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Worktree {
    pub branch: String,
    pub name: String,
}

/// A repository through which Bots on different computers see each other's work. What the others pushed is there before a run,
/// as `shared/<branch>`; the own work is pushed after it, with the Git login this computer has.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Shared {
    pub url: String,
    /// The branch this Bot pushes to. Nobody else does.
    pub branch: String,
    /// The branch everybody goes on from, if somebody leads.
    pub follow: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Spec {
    pub chat_id: String,
    pub bot_id: String,
    pub session_id: String,
    /// The conversation of the Harness to continue.
    pub native_id: Option<String>,
    pub harness: String,
    pub model: Option<String>,
    pub effort: Option<String>,
    pub permission: Permission,
    pub role: String,
    pub place: Place,
    pub limits: Limits,
    pub worktree: Option<Worktree>,
    #[serde(default)]
    pub shared: Option<Shared>,
    #[serde(default)]
    pub kit: Kit,
    /// The Harness is to use a model API of the owner instead of its own account: which one, in which state. How to reach it comes
    /// beside the run, because it is not to be written down.
    #[serde(default)]
    pub api: Option<String>,
    /// Which of the accounts of this Harness; none: the login of the computer itself.
    #[serde(default)]
    pub account: Option<String>,
    /// It only talks: no tool of any kind, not even to look at something.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub talk: bool,
    /// Somebody else than the owner asked in a group: it works where the system lets it only look at its folder, without the login
    /// and the network of the owner. Only for a Harness that has `rooms`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub room: bool,
    /// Nobody else works in this chat, so a folder without Git is used as it is and nothing is said about it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub alone: bool,
    /// The Harness is to make the conversation shorter once so many tokens are in it. Only for one that `shortens`; without this it
    /// does so when it thinks fit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context_limit: Option<i64>,
}

/// How to reach a model API. It holds a key: it is kept in memory only.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApiAccess {
    /// `openai` or `anthropic`.
    pub protocol: String,
    /// With the version, such as `https://api.example.com/v1`.
    pub base_url: String,
    pub key: String,
}
impl std::fmt::Debug for ApiAccess {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "ApiAccess({})", self.base_url)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InputFile {
    pub id: String,
    pub name: String,
    pub mime: String,
    pub size: i64,
    pub sha256: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Input {
    /// The message together with how often it was asked: unique within all runs.
    pub id: String,
    pub text: String,
    #[serde(default)]
    pub files: Vec<InputFile>,
    /// A command of the Harness: it has to be the very first thing it hears.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub command: bool,
    /// Nobody wrote it: something that went on in the background has ended, and the Harness speaks by itself.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub background: bool,
}

/// What a person answered to an `ask` part.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Answer {
    Option(String),
    Values(serde_json::Map<String, Value>),
    Decline,
}

/// The answer to the `ask` part at `pos`. A list of these, not a map: JSON keys are text, and serde does not turn them back into
/// numbers inside a tagged message.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Given {
    pub pos: i64,
    pub answer: Answer,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum ToHost {
    /// How this run should be by now. The computer does whatever is missing and nothing twice.
    /// The secrets and `api` are not part of the spec, which is stored. `api` comes only until the run has begun.
    Run {
        run_id: String,
        spec: Box<Spec>,
        inputs: Vec<Input>,
        #[serde(default)]
        answers: Vec<Given>,
        #[serde(default)]
        stop: bool,
        #[serde(default)]
        secrets: Secrets,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        api: Option<ApiAccess>,
        /// The request that last had to do with it, for the log. The same in `Ask`.
        #[serde(default)]
        trace: Option<String>,
    },
    /// Everything up to this version is stored.
    Got { run_id: String, ver: i64 },
    /// The run is over and stored, or not known: stop it and drop it.
    Forget { run_id: String },
    /// A question that wants its answer at once; safe to repeat.
    Ask {
        id: String,
        op: String,
        args: Value,
        #[serde(default)]
        trace: Option<String>,
    },
    /// The answer to a beat: this connection still reaches the gateway.
    Beat,
    /// This computer was removed: stop everything and do not come back.
    Removed,
    /// Right after the greeting, and when something of it changes: which of the owner's computers this one is, and whether it may
    /// go to sleep.
    You {
        machine_id: String,
        #[serde(default)]
        awake: Awake,
    },
}

#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum ToGateway {
    Hello {
        protocol: u32,
        version: String,
        journal_id: String,
        platform: String,
        harnesses: Vec<Harness>,
        runs: Vec<Held>,
        /// The SHA-256 of the program itself, to see whether there is a newer one.
        #[serde(default)]
        build: String,
        #[serde(default)]
        update: Option<Update>,
        /// Which computer it is: stays the same when the program is installed again or the computer gets another name.
        #[serde(default)]
        device: Option<String>,
        /// The files that were installed there with it, and their SHA-256 sums. Empty when it was not installed.
        #[serde(default)]
        files: BTreeMap<String, String>,
        /// Its screen can be switched off without the computer going to sleep.
        #[serde(default)]
        screen: bool,
    },
    Report(Report),
    Reply {
        id: String,
        #[serde(default)]
        result: Value,
        #[serde(default)]
        error: Option<HostError>,
    },
    /// The Harnesses found on this computer changed, or how far its own update is.
    Harnesses {
        harnesses: Vec<Harness>,
        #[serde(default)]
        update: Option<Update>,
    },
    /// All that goes on in the background there now. Told once after the greeting and whenever it is something else.
    Behind {
        tasks: Vec<Behind>,
    },
    Beat,
}

/// Something a Harness left running when it had answered.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Behind {
    pub session_id: String,
    pub id: String,
    #[serde(default)]
    pub name: String,
    /// For how long already, in milliseconds: the clocks of two computers differ.
    #[serde(default)]
    pub ms: i64,
}

/// When a computer is kept from going to sleep.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Awake {
    /// As its own power settings say.
    Off,
    /// While Bots work there.
    #[default]
    Work,
    /// Also in between, unless it runs on its battery.
    Always,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Held {
    pub run_id: String,
    pub ver: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HostError {
    pub code: String,
    pub message: String,
    #[serde(default)]
    pub detail: Option<String>,
}

/// How this run is now. `parts` holds only those the gateway has not confirmed, each complete.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Report {
    pub run_id: String,
    pub ver: i64,
    pub state: RunState,
    #[serde(default)]
    pub reason: Option<String>,
    #[serde(default)]
    pub detail: Option<String>,
    #[serde(default)]
    pub native_id: Option<String>,
    /// Inputs handed to the model, and the position from which the reply to them starts.
    #[serde(default)]
    pub accepted: Vec<Accepted>,
    #[serde(default)]
    pub parts: Vec<Part>,
    #[serde(default)]
    pub usage: Option<Value>,
    /// The branch it worked in, at the end: name, commits ahead, changed files, and what went wrong.
    #[serde(default)]
    pub branch: Option<Value>,
    /// What became of pushing it: `pushed`, `head` and, if it did not work, `trouble`.
    #[serde(default)]
    pub shared: Option<Value>,
    /// What the Harness really has, until it is confirmed.
    #[serde(default)]
    pub inventory: Option<Inventory>,
    /// What the model calls this conversation, once it has named it.
    #[serde(default)]
    pub title: Option<String>,
    /// The model the Harness went over to by itself, when it is not the chosen one.
    #[serde(default)]
    pub model: Option<String>,
    /// The branches it has made itself in the repository it works in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub made: Option<Made>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Made {
    /// The same for all checkouts of a repository.
    pub repo: String,
    pub names: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Accepted {
    pub id: String,
    pub pos: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Part {
    pub pos: i64,
    pub ver: i64,
    pub body: Body,
}

/// What takes up the context of a conversation, as the Harness itself tells it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Contents {
    pub used: i64,
    #[serde(default)]
    pub size: Option<i64>,
    /// Together they are `used`.
    pub parts: Vec<Content>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Content {
    /// `talk`, `results` (of tools), `files`, `tools`, `skills`, `notes` (files it always reads), `system`, `role` or `other`.
    pub kind: String,
    pub tokens: i64,
    /// What it is made of, the largest first, as far as that is known.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub items: Vec<Amount>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Amount {
    pub name: String,
    pub tokens: i64,
}
impl Content {
    pub fn new(kind: &str, tokens: i64, mut items: Vec<Amount>) -> Self {
        items.retain(|i| i.tokens > 0);
        items.sort_by_key(|i| -i.tokens);
        Self { kind: kind.into(), tokens, items }
    }
}

/// A piece of a reply. It has a fixed place and is replaced as a whole, so nothing is ever compared by its text.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Body {
    Text {
        text: String,
    },
    Thought {
        text: String,
    },
    Step {
        /// Harness tool-call identifier so child sub-agent steps can link to this step.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        id: Option<String>,
        title: String,
        #[serde(default)]
        tool: String,
        status: StepStatus,
        #[serde(default)]
        paths: Vec<String>,
        #[serde(default)]
        output: String,
        #[serde(default)]
        diffs: Vec<Diff>,
        /// In a few words what a command is for, as the Harness says.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        about: String,
        /// All of the command; `title` is only its beginning.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        command: String,
        /// What was too long and lacks its end: `command`, `output` or `diffs`.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        cut: Vec<String>,
        /// The step (of a sub-agent) this one belongs to.
        #[serde(default)]
        parent: Option<String>,
        /// The ability it used, when that is known.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        source: Option<Origin>,
        /// What it looked at. The pictures stay on the computer.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pictures: Vec<Picture>,
        /// When it began, by the clock of the computer, and how long it took, in milliseconds.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        at: Option<i64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        took: Option<i64>,
    },
    /// What it set out to do. There is one in a run, which changes.
    Plan {
        items: Vec<PlanItem>,
    },
    Ask(Ask),
    Notice {
        code: String,
        #[serde(default)]
        text: String,
        /// Only for something that takes a while.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        status: Option<StepStatus>,
        /// `compacted`: how much was in the conversation before and after.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        before: Option<i64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        after: Option<i64>,
    },
}
impl Body {
    pub fn notice(code: &str, text: impl Into<String>) -> Self {
        Self::Notice { code: code.into(), text: text.into(), status: None, before: None, after: None }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StepStatus {
    Running,
    Done,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlanItem {
    pub text: String,
    /// `open`, `doing` or `done`.
    pub state: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Picture {
    /// The name of the copy on the computer.
    pub held: String,
    pub mime: String,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Diff {
    pub path: String,
    #[serde(default)]
    pub old: String,
    #[serde(default)]
    pub new: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Ask {
    /// `permission` or `question`.
    pub about: String,
    pub title: String,
    #[serde(default)]
    pub detail: String,
    /// `detail` was too long and lacks its end.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub cut: bool,
    #[serde(default)]
    pub tool: String,
    #[serde(default)]
    pub paths: Vec<String>,
    #[serde(default)]
    pub diffs: Vec<Diff>,
    #[serde(default)]
    pub options: Vec<AskOption>,
    /// A question: the fields to fill in, as a JSON schema.
    #[serde(default)]
    pub fields: Option<Value>,
    /// Nobody can answer it any more (answered, stopped or withdrawn).
    #[serde(default)]
    pub closed: bool,
    #[serde(default)]
    pub answer: Option<Answer>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AskOption {
    pub id: String,
    pub name: String,
    pub kind: String,
}

/// How the update of the program on a computer goes: `fetching`, `waiting` (for the work to end) or `failed`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Update {
    pub state: String,
    #[serde(default)]
    pub note: String,
}

/// A Harness on a computer and what it can do. Pages and gateway decide by this, never by its name.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Harness {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub version: String,
    /// `ready`, `signed_out`, `missing_part`, `failed` or `checking`.
    pub state: String,
    #[serde(default)]
    pub note: String,
    #[serde(default)]
    pub models: Vec<Choice>,
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub efforts: Vec<Choice>,
    #[serde(default)]
    pub effort: Option<String>,
    #[serde(default)]
    pub permissions: Vec<Permission>,
    /// A message can join the turn that is under way.
    #[serde(default)]
    pub steer: bool,
    /// File limits hold for this Harness, so its Bots may be shared.
    #[serde(default)]
    pub ranges: bool,
    /// It can work in a room, see `Spec::room`.
    #[serde(default)]
    pub rooms: bool,
    /// It makes a conversation shorter by itself, also in the middle of its work, and one can say at what size.
    #[serde(default)]
    pub shortens: bool,
    /// The kinds of model API it can use instead of its own account.
    #[serde(default)]
    pub apis: Vec<String>,
    /// The owner does not want to see it when choosing.
    #[serde(default)]
    pub hidden: bool,
    /// The copies of its program on this computer, and which one is used.
    #[serde(default)]
    pub programs: Vec<Program>,
    #[serde(default)]
    pub program: Option<String>,
    #[serde(default)]
    pub accounts: Vec<Account>,
    /// Its own program can sign in with a link given to the owner.
    #[serde(default)]
    pub login: bool,
    /// It can have more accounts than the login of the computer.
    #[serde(default)]
    pub many: bool,
    /// Its own program can update itself; whether it does so now, and why the last time did not work.
    #[serde(default)]
    pub updates: bool,
    #[serde(default)]
    pub updating: bool,
    #[serde(default)]
    pub update_note: String,
    /// It can tell which conversations there are on the computer.
    #[serde(default)]
    pub history: bool,
    /// So many notes it wrote for itself are on the computer.
    #[serde(default)]
    pub remembered: usize,
    /// The owner added it, by the command that starts it.
    #[serde(default)]
    pub custom: bool,
}

impl Harness {
    /// What everybody in a chat with one of its Bots may know. Accounts, folders and programs are the business of the owner.
    pub fn for_others(&self) -> Self {
        let own = self.clone();
        Self {
            models: own.models.iter().map(|m| Choice { group: String::new(), ..m.clone() }).collect(),
            hidden: false,
            programs: vec![],
            program: None,
            accounts: vec![],
            login: false,
            many: false,
            updates: false,
            updating: false,
            update_note: String::new(),
            remembered: 0,
            history: false,
            note: String::new(),
            custom: false,
            ..own
        }
    }
    /// Whether this account can be used, as far as is known.
    pub fn account(&self, id: Option<&str>) -> Option<&Account> {
        self.accounts.iter().find(|a| a.id == id.unwrap_or_default())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Program {
    pub path: String,
    #[serde(default)]
    pub version: String,
}

/// A login of a Harness. Passwords and tokens stay with its own program and are never here.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Account {
    /// Empty: the login of the computer itself, which is not ours to remove.
    pub id: String,
    /// Who it is, shortened already on the computer (`a***n@example.com`).
    #[serde(default)]
    pub name: String,
    /// `ready`, `signed_out`, `signing_in` or `checking`.
    pub state: String,
    #[serde(default)]
    pub note: String,
    /// A page of the provider the owner has to visit, for example to confirm the account.
    #[serde(default)]
    pub link: Option<String>,
    #[serde(default)]
    pub quotas: Vec<Quota>,
    /// When the quotas were read (milliseconds). What cannot be read now stays with its old time.
    #[serde(default)]
    pub quota_at: Option<i64>,
}

/// What is left of a subscription.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Quota {
    /// Models that share this quota; empty when there is only one kind.
    #[serde(default)]
    pub group: String,
    /// Which models that are, as far as their names tell. Empty: all of them, or it is not known.
    #[serde(default)]
    pub models: Vec<String>,
    /// How long the window is, in minutes; 0 when unknown.
    #[serde(default)]
    pub minutes: i64,
    /// Percent.
    pub left: f64,
    /// Milliseconds.
    #[serde(default)]
    pub resets_at: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Choice {
    pub id: String,
    pub name: String,
    /// Whose model it is, when a program with models of several providers says so. Only for the owner.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub group: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_keep_their_shape() {
        let text = r#"{"type":"report","run_id":"r","ver":3,"state":"waiting","parts":[{"pos":0,"ver":3,"body":{"kind":"ask","about":"permission","title":"x"}}],"later":1}"#;
        let ToGateway::Report(report) = serde_json::from_str(text).unwrap() else { panic!() };
        assert!(matches!(&report.parts[0].body, Body::Ask(ask) if !ask.closed) && report.state.active());
        let run = serde_json::json!({"type": "run", "run_id": "r", "inputs": [], "answers": [{"pos": 4, "answer": "decline"}],
            "spec": {"chat_id": "c", "bot_id": "b", "session_id": "s", "harness": "h", "place": {"kind": "own", "path": "x"}, "role": "", "permission": "ask", "limits": {"commands": true}}});
        let ToHost::Run { answers, .. } = serde_json::from_value(run).unwrap() else { panic!() };
        assert_eq!(answers, [Given { pos: 4, answer: Answer::Decline }]);
        assert_eq!(serde_json::to_value(Answer::Option("a".into())).unwrap(), serde_json::json!({"option": "a"}));
        assert_eq!(serde_json::to_value(Place::Own("x".into())).unwrap(), serde_json::json!({"kind": "own", "path": "x"}));
    }
}
