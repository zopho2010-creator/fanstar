//! What differs between Harnesses, one file each. Everything else in this program works with `Adapter` and never asks which it is.
mod antigravity;
mod claude;
mod codex;
pub mod custom;
mod dsh;
mod mock;

use std::{
    collections::HashSet,
    env,
    path::{Path, PathBuf},
    time::SystemTime,
};

use fan_protocol::{
    ApiAccess, Contents, Inventory, Permission, Quota, Spec, StepStatus,
    kit::{Item, Source},
};
use reqwest::Url;
use serde_json::Value;
use tokio::process::Command;

use crate::{
    proc,
    room::{self, Inside, Provider},
};

pub enum Place {
    Missing,
    /// It is there, but something it needs is not.
    Incomplete(String),
    At(PathBuf),
}

/// How a message joins the turn that is under way.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Steer {
    No,
    /// The `_session/steering` request, if the Harness offers it.
    Extension,
    /// Another prompt while the first one is being answered.
    Prompt,
}

/// The servers of a pack are given with this before their name, so that none is taken for one of the user's own.
pub const PREFIX: &str = "fan-";

/// A skill, or a tool of an MCP server, that a step uses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Used {
    pub kind: &'static str,
    /// Of the skill or the server.
    pub name: String,
    pub tool: String,
    /// It came with the conversation, not with the computer or the account.
    pub pack: bool,
}
impl Used {
    fn server(name: &str, tool: &str) -> Self {
        let own = name.strip_prefix(PREFIX);
        Self { kind: "mcp", name: own.unwrap_or(name).into(), tool: tool.into(), pack: own.is_some() }
    }
    /// The name of the tool, if it is one of fan's own. Those need nobody's permission.
    pub fn own(&self) -> Option<&str> {
        (self.kind == "mcp" && !self.pack && self.name == "fan").then_some(&*self.tool)
    }
}
/// A server by the name it goes by in the Harness.
fn server(name: &str, otherwise: Source) -> Item {
    match name.strip_prefix(PREFIX) {
        Some(name) => Item::new("mcp", name, Source::Pack),
        None => Item::new("mcp", name, if name == "fan" { Source::Fan } else { otherwise }),
    }
}

/// How the folder with the skills of a pack has to look.
pub struct Shelf {
    /// The folder in it that has one folder for each skill.
    pub skills: &'static str,
    /// What else has to be there.
    pub files: &'static [(&'static str, &'static str)],
}
/// Where the user's own skills and MCP servers are: folders of skills, and files with `mcpServers` (JSON) or `mcp_servers` (TOML).
#[derive(Default)]
pub struct Places {
    pub skills: Vec<PathBuf>,
    pub servers: Vec<PathBuf>,
}

/// One conversation as a Harness is started for it.
pub struct Job<'a> {
    pub spec: &'a Spec,
    pub cwd: &'a Path,
    /// Other folders it works with.
    pub dirs: &'a [PathBuf],
    /// Folders of its own for passing files and for its log.
    pub temp: &'a Path,
    pub log: &'a Path,
    /// The MCP servers it gets, as the Agent Client Protocol describes them.
    pub servers: &'a [Value],
    /// The folder with the skills of its pack. It is one of `dirs` as well.
    pub kit: Option<&'a Path>,
    /// The model API it is to use instead of its own account, with the model in `spec`.
    pub api: Option<&'a ApiAccess>,
    /// The folder of the account it works with; none: the login of the computer itself.
    pub account: Option<&'a Path>,
    /// Closed in for somebody who may only look: its own folder there, and the address that answers for everything outside.
    pub room: Option<Closed<'a>>,
}
#[derive(Clone, Copy)]
pub struct Closed<'a> {
    pub inside: &'a Inside,
    pub address: &'a str,
}

impl Job<'_> {
    /// It works for somebody who may not do everything on this computer.
    pub fn limited(&self) -> bool {
        !self.spec.limits.commands || self.spec.limits.range.is_some()
    }
}

/// What makes a folder an account of its own: only the login is separate, conversations and habits are those of the computer.
#[derive(Default)]
pub struct Home {
    pub env: Vec<(&'static str, String)>,
    /// Folders of the computer, and where they show up in the account. One that is not there is left out.
    pub links: Vec<(PathBuf, PathBuf)>,
    /// Files that are copied before every start.
    pub copies: Vec<(PathBuf, PathBuf)>,
    /// Folders that have to be there.
    pub folders: Vec<PathBuf>,
}

/// What a Harness remembered by itself about one project, or about everything.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Remembered {
    /// What the program itself calls the project.
    pub id: String,
    /// The folder of the project, if it is known. None: it holds for all projects.
    pub project: Option<PathBuf>,
    pub notes: Vec<Note>,
}
/// One of them; a program may keep many in the same file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Note {
    pub text: String,
    /// When its file was last written.
    pub at: Option<SystemTime>,
}
impl Note {
    /// A file as one note, if anything is in it.
    pub fn of(file: &Path) -> Option<Self> {
        let text = String::from_utf8_lossy(&std::fs::read(file).ok()?).trim().to_owned();
        (!text.is_empty()).then(|| Self { text, at: std::fs::metadata(file).and_then(|m| m.modified()).ok() })
    }
}

/// How its own program signs in.
pub struct Login {
    pub args: Vec<&'static str>,
    pub env: Vec<(String, String)>,
    /// The page of the provider ends with a code (or an address) the program is waiting for.
    pub paste: bool,
    /// The program tells a code that has to be typed in on that page.
    pub code: bool,
}

/// Something to ask its program about the account. None of it calls a model.
pub struct Question {
    pub args: Vec<String>,
    /// JSON messages for it, one a line. One with an id is answered before the next is sent.
    pub talk: Vec<Value>,
}

/// What the answers say. What they do not say stays as it was.
#[derive(Debug, Default, PartialEq)]
pub struct Seen {
    pub signed_in: Option<bool>,
    pub who: Option<String>,
    pub quotas: Option<Vec<Quota>>,
    pub note: Option<String>,
    pub link: Option<String>,
}

/// A code for the page of a provider, such as `ABCD-1234`.
fn code_in(said: &str) -> Option<String> {
    let part = |text: &str| (4..=8).contains(&text.len()) && text.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit());
    let words = said.split_whitespace().map(|w| w.trim_matches(['.', ',', ':', ';', '"', '\'', '(', ')']));
    words.into_iter().find(|w| w.split_once('-').is_some_and(|(a, b)| part(a) && part(b))).map(str::to_owned)
}

/// How far a step is.
fn status(update: &Value) -> StepStatus {
    match update["status"].as_str() {
        Some("completed") => StepStatus::Done,
        Some("failed") => StepStatus::Failed,
        _ => StepStatus::Running,
    }
}

pub trait Adapter: Send + Sync {
    fn id(&self) -> &str;
    fn name(&self) -> &str;
    /// Where its program may be, best first. Those that are not there do not matter.
    fn programs(&self) -> Vec<PathBuf>;
    /// What else it needs and does not have. The version is empty when it is not known.
    fn lacks(&self, _version: &str) -> Option<String> {
        None
    }
    /// The program and arguments that speak the Agent Client Protocol.
    fn command(&self, program: &Path, job: &Job) -> (PathBuf, Vec<String>);
    fn env(&self, _program: &Path, _job: &Job) -> Vec<(&'static str, String)> {
        vec![]
    }
    /// Dynamic environment variables (for user-configured ACP Harnesses).
    fn extra_env(&self, _program: &Path, _job: &Job) -> Vec<(String, String)> {
        vec![]
    }
    /// Variables beginning like this are not passed on: they would change which account or settings it uses.
    fn hides(&self) -> &'static [&'static str];
    /// Additional prefixes to hide (for user-configured ACP Harnesses).
    fn extra_hides(&self) -> &[String] {
        &[]
    }
    /// The kinds of model API it can use instead of its own account.
    fn apis(&self) -> &'static [&'static str] {
        &[]
    }
    /// Its own name for a permission mode; none if it is fixed at the start. For limited work it must ask about everything, and
    /// this program answers.
    fn mode(&self, permission: Permission, limited: bool) -> Option<&str>;
    /// Nobody said which of its modes is for which permission: the names it gives them have to tell.
    fn guesses(&self) -> bool {
        false
    }
    /// The permission modes, if it does not tell them itself.
    fn permissions(&self) -> &[Permission] {
        &[]
    }
    /// What it is told when a conversation is begun or continued, beside what the protocol has for everybody.
    fn opening(&self, job: &Job) -> Value;
    /// It cannot be told its role in any other way than in the first message.
    fn role_in_message(&self) -> bool {
        false
    }
    /// The desktop app of the same maker, if it is on this computer and keeps conversations this program can read but not go on with.
    fn app(&self) -> Option<Box<dyn Adapter>> {
        None
    }
    /// It can work with folders beside the one it is started in.
    fn folders(&self) -> bool {
        true
    }
    /// Which skill or MCP server a step is about, if it says so. With it fan's own tools are known, which need nobody's permission.
    fn used(&self, call: &Value) -> Option<Used>;
    /// The step a sub-agent belongs to, when it says so in the conversation itself. One that has its own needs no word.
    fn parent<'a>(&self, _update: &'a Value) -> Option<&'a str> {
        None
    }
    /// The picture this step made, if it made one. One it only looked at does not count.
    fn picture<'a>(&self, _update: &'a Value) -> Option<&'a Value> {
        None
    }
    /// It is about the Harness making the conversation shorter by itself: how far that is. No step of the work.
    fn compacting(&self, _update: &Value) -> Option<StepStatus> {
        None
    }
    /// One can say for a single conversation how large it may get (`Spec::context_limit`), and nothing of that stays in the settings of
    /// the user.
    fn shortens(&self) -> bool {
        false
    }
    /// What this message of its own tells about work it does without having been asked just now.
    fn aside(&self, _method: &str, _params: &Value) -> Option<Aside> {
        None
    }
    /// Commands of its own that make no sense in a chat, beside those that fan does itself.
    fn withholds(&self) -> &'static [&'static str] {
        &[]
    }
    fn shelf(&self) -> Shelf {
        Shelf { skills: "skills", files: &[] }
    }
    /// What it really has, if this message of its own tells it. Never guessed from settings.
    fn inventory(&self, _method: &str, _params: &Value, _cwd: &Path) -> Option<Inventory> {
        None
    }
    fn places(&self) -> Places {
        Places { skills: vec![], servers: vec![] }
    }
    /// Notes it wrote for itself on this computer. Only read, never changed.
    fn remembered(&self) -> Vec<Remembered> {
        vec![]
    }
    /// Words in a skill that only mean something to this Harness.
    fn words(&self) -> &'static [&'static str] {
        &[]
    }
    /// It can work in a room, where neither its login nor the folders of the user are: the files of itself it needs there.
    fn parts(&self, _program: &Path) -> Option<Vec<PathBuf>> {
        None
    }
    /// It has no other way to look at a file than a command. In a room it gets tools of fan for that, and no commands.
    fn looks_by_command(&self) -> bool {
        false
    }
    /// Files it finds in its folder in a room, by their names there.
    fn belongings(&self, _job: &Job, _address: &str) -> Vec<(&'static str, String)> {
        vec![]
    }
    /// Whom it asks for its answers, and as whom. Asked by the door of a room for every question.
    fn provider(&self, _api: Option<&ApiAccess>, _account: Option<&Path>) -> Result<Provider, String> {
        Err("该程序不支持".into())
    }
    fn steer(&self) -> Steer;
    /// It asks before every file it opens, so limits can be enforced.
    fn ranges(&self) -> bool;
    /// What an error text means, as far as this Harness is special.
    fn reason(&self, _error: &str) -> Option<&'static str> {
        None
    }

    /// A folder as an account of its own, if it can have more than one.
    fn account(&self, _home: &Path) -> Option<Home> {
        None
    }
    fn login(&self, _home: Option<&Path>) -> Option<Login> {
        None
    }
    /// Methods of the protocol that take up the login of the computer. One that is offered is used before a conversation is opened.
    fn takes_login(&self) -> &[String] {
        &[]
    }
    /// The page to sign in on, if this is one. Nothing else it says is ever shown as a link.
    fn sign_in_page(&self, _url: &Url) -> Option<Url> {
        None
    }
    /// The code to type in on that page.
    fn code(&self, _said: &str) -> Option<String> {
        None
    }
    /// What to ask to learn who is signed in and what is left. `log` is a file only for this.
    fn questions(&self, _log: &Path) -> Vec<Question> {
        vec![]
    }
    fn seen(&self, _said: &str, _log: &str) -> Seen {
        Seen::default()
    }
    /// What to ask to learn what takes up the context of a conversation. It must cost nothing and leave the conversation as it is.
    fn weigh(&self, _job: &Job) -> Option<Question> {
        None
    }
    fn weighed(&self, _said: &str) -> Option<Contents> {
        None
    }
    /// The official command that brings it up to date.
    fn update(&self) -> Option<&'static [&'static str]> {
        None
    }
    /// Its package, if npm has to bring a copy that npm installed up to date: started without the script of npm, as here, the
    /// program does not know where it came from and refuses.
    fn package(&self) -> Option<&'static str> {
        None
    }
}

pub fn set_config_dir(dir: &Path) {
    custom::set_config_dir(dir);
}

pub fn custom_generation() -> u64 {
    custom::generation()
}

pub fn all() -> Vec<Box<dyn Adapter>> {
    let real: Vec<Box<dyn Adapter>> =
        vec![Box::new(antigravity::CLI), Box::new(claude::Claude), Box::new(codex::Codex), Box::new(dsh::Dsh)];
    // Tests must not start a real one: it belongs to somebody's account.
    let mut all = if env::var_os("FAN_ONLY_MOCK").is_some() { vec![] } else { real };
    if let Some(programs) = env::var_os("FAN_MOCK") {
        all.push(Box::new(mock::Mock(env::split_paths(&programs).collect(), false)));
    }
    all.extend(custom::load_all().into_iter().map(|a| Box::new(a) as Box<dyn Adapter>));
    all
}
pub fn by_id(id: &str) -> Option<Box<dyn Adapter>> {
    all().into_iter().find(|a| a.id() == id)
}

/// What fan does itself, and what would touch the accounts and settings of the computer.
const OURS: [&str; 18] = [
    "clear",
    "compact",
    "config",
    "effort",
    "exit",
    "login",
    "logout",
    "mcp",
    "model",
    "models",
    "new",
    "permissions",
    "plugin",
    "quit",
    "resume",
    "settings",
    "status",
    "usage",
];
/// What goes on in a Harness beside the answers to messages.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Aside {
    /// All that runs in the background now: an id and what it is.
    Tasks(Vec<(String, String)>),
    /// A turn begins, whoever asked for it.
    Begins,
    Ends,
}
fn tasks(told: &Value, id: &str) -> Vec<(String, String)> {
    let one = |t: &Value| Some((t[id].as_str()?.to_owned(), t["description"].as_str().unwrap_or_default().to_owned()));
    told.as_array().into_iter().flatten().filter_map(one).collect()
}
pub fn withheld(adapter: &dyn Adapter, name: &str) -> bool {
    let name = name.to_lowercase();
    OURS.contains(&&*name) || adapter.withholds().contains(&&*name)
}
/// The commands one can type, if this update tells them. Some call their skills with another sign than `/`.
pub fn commands(adapter: &dyn Adapter, update: &Value) -> Option<Vec<fan_protocol::Command>> {
    let update = &update["update"];
    if update["sessionUpdate"] != "available_commands_update" {
        return None;
    }
    let short = |text: &Value| text.as_str().unwrap_or_default().lines().next().unwrap_or_default().chars().take(120).collect::<String>();
    let command = |c: &Value| {
        let told = c["name"].as_str()?.trim_start_matches('/');
        let name = told.trim_start_matches('$');
        let skill = name.len() < told.len();
        (!name.is_empty() && !name.contains(char::is_whitespace) && (skill || !withheld(adapter, name))).then(|| fan_protocol::Command {
            name: name.into(),
            run: if skill { told.into() } else { format!("/{name}") },
            about: short(&c["description"]),
            hint: short(&c["input"]["hint"]),
            skill,
        })
    };
    Some(update["availableCommands"].as_array()?.iter().filter_map(command).take(300).collect())
}

/// What an error text means. That a conversation has become too long is said nearly the same way everywhere.
pub fn reason(adapter: &dyn Adapter, error: &str) -> Option<&'static str> {
    let low = error.to_lowercase();
    let long = [
        "prompt is too long",
        "input is too long",
        "context length exceeded",
        "context_length_exceeded",
        "maximum context",
        "exceeds the context",
    ];
    if long.iter().any(|t| low.contains(t)) { Some("context_full") } else { adapter.reason(error) }
}

/// The copies of its program that are there, best first, each once.
pub fn copies(adapter: &dyn Adapter) -> Vec<PathBuf> {
    let mut seen = HashSet::new();
    let there = adapter.programs().into_iter().filter(|p| p.is_file() && !is_store(p));
    there.filter(|p| seen.insert(std::fs::canonicalize(p).unwrap_or_else(|_| p.clone()))).collect()
}
/// The copy to use: the chosen one as long as it is there.
pub fn locate(adapter: &dyn Adapter, chosen: Option<&str>) -> Place {
    let copies = copies(adapter);
    let Some(program) = copies.iter().find(|p| chosen.is_some_and(|c| p.to_string_lossy() == c)).or(copies.first()) else {
        return Place::Missing;
    };
    match adapter.lacks("") {
        Some(why) => Place::Incomplete(why),
        None => Place::At(program.clone()),
    }
}

/// Its program without arguments yet. Some are scripts for Node.
pub fn run(adapter: &dyn Adapter, program: &Path, account: Option<&Path>) -> Command {
    let mut command = if is_script(program) {
        let mut node = Command::new(node().unwrap_or_else(|| "node".into()));
        node.arg(program);
        node
    } else {
        Command::new(program)
    };
    clean(&mut command, adapter.hides(), adapter.extra_hides());
    if let Some(home) = account.and_then(|home| adapter.account(home)) {
        command.envs(home.env);
    }
    command
}
/// A command that sees neither other accounts nor programs from the Microsoft Store: those leave the job that ends everything
/// with this program, and a sandboxed account cannot start them.
pub fn command(adapter: &dyn Adapter, program: &Path, job: &Job) -> Command {
    // In a room this program takes the place of its program, and starts that one inside.
    let own = job.room.and_then(|_| room::this_program().ok());
    let program = own.as_deref().unwrap_or(program);
    let (file, args) = adapter.command(program, job);
    let mut command = Command::new(file);
    command.args(args).current_dir(job.cwd);
    clean(&mut command, adapter.hides(), adapter.extra_hides());
    if job.limited() {
        // What the owner has set may be a key, and somebody else is asking.
        for (name, _) in env::vars_os().filter(|(name, _)| !room::is_ordinary(name)) {
            command.env_remove(name);
        }
    }
    if let Some(room) = job.room {
        command.env(room::ROOM, room.inside.told());
        for (name, text) in adapter.belongings(job, room.address) {
            let file = room.inside.home.join(name);
            let _ = file.parent().map(std::fs::create_dir_all);
            let _ = std::fs::write(file, text); // without it the Harness says itself what is missing
        }
    } else if let Some(home) = job.account.and_then(|home| adapter.account(home)) {
        command.envs(home.env);
    }
    command.envs(adapter.env(program, job));
    command.envs(adapter.extra_env(program, job));
    command
}
fn clean(command: &mut Command, hides: &[&str], extra_hides: &[String]) {
    for (name, _) in env::vars_os() {
        let upper = name.to_string_lossy().to_uppercase();
        if upper.starts_with("FAN_")
            || hides.iter().any(|h| upper.starts_with(h))
            || extra_hides.iter().any(|h| upper.starts_with(h.as_str()))
        {
            command.env_remove(&name);
        } else if upper == "PATH"
            && let Ok(path) = env::join_paths(on_path().into_iter().filter(|p| !is_store(p)))
        {
            command.env(&name, path);
        }
    }
}
/// A script for Node.
fn is_script(program: &Path) -> bool {
    program.extension().is_some_and(|e| matches!(e.to_str(), Some("js" | "mjs" | "cjs")))
}
fn is_store(path: &Path) -> bool {
    cfg!(windows) && path.to_string_lossy().to_lowercase().contains("windowsapps")
}

// ---- finding programs

/// The folders of PATH, and those that were added to it after this program was started: what is installed now is found now.
fn on_path() -> Vec<PathBuf> {
    let mut all: Vec<PathBuf> = env::var_os("PATH").map(|p| env::split_paths(&p).collect()).unwrap_or_default();
    let known: HashSet<PathBuf> = all.iter().cloned().collect();
    all.extend(proc::added_to_path().into_iter().filter(|p| !p.as_os_str().is_empty() && !known.contains(p)));
    all
}
/// Named files first, then this name in the folders of PATH.
fn places(known: Vec<PathBuf>, name: &str) -> Vec<PathBuf> {
    known.into_iter().chain(on_path().into_iter().map(|folder| folder.join(name))).collect()
}
/// A file of a package that was installed with npm for the whole computer.
fn installed(file: &str) -> Vec<PathBuf> {
    let roots = [folder("APPDATA").join("npm")].into_iter().chain(on_path());
    roots.flat_map(|root| [root.join("node_modules").join(file), root.join("../lib/node_modules").join(file)]).collect()
}
/// The folder npm installed this copy into, what it calls the prefix. None for copies from elsewhere, other package managers included:
/// npm would only put a second one beside those.
pub fn prefix(program: &Path, package: &str) -> Option<PathBuf> {
    let modules = program.ancestors().filter(|p| p.ends_with("node_modules")).last()?;
    let name = package.rsplit('/').next()?;
    let above = modules.parent()?;
    let (prefix, script) = if cfg!(windows) {
        (above, above.join(format!("{name}.cmd")))
    } else {
        let prefix = above.parent().filter(|_| above.ends_with("lib"))?;
        (prefix, prefix.join("bin").join(name))
    };
    (modules.join(package).join("package.json").is_file() && script.exists()).then(|| prefix.to_owned())
}
/// `below/<begins like this>…/rest`, the newest name first.
fn versions(below: &Path, begins: &str, rest: &str) -> Vec<PathBuf> {
    let entries = std::fs::read_dir(below).into_iter().flatten().flatten();
    let mut found: Vec<PathBuf> = entries.filter(|e| e.file_name().to_string_lossy().starts_with(begins)).map(|e| e.path()).collect();
    found.sort();
    found.into_iter().rev().map(|f| f.join(rest)).collect()
}
/// Whether a command can be started here, by a path or by its name alone.
pub fn has(program: &str) -> bool {
    let path = Path::new(program);
    if path.components().count() > 1 {
        return path.is_file() || Path::new(&exe(program)).is_file();
    }
    let endings: &[&str] = if cfg!(windows) { &["", ".exe", ".cmd", ".bat"] } else { &[""] };
    endings.iter().any(|end| places(vec![], &format!("{program}{end}")).into_iter().any(|p| p.is_file()))
}
#[cfg(test)]
pub fn mock() -> Box<dyn Adapter> {
    Box::new(mock::Mock(vec![PathBuf::new()], false))
}
fn exe(name: &str) -> String {
    format!("{name}{}", env::consts::EXE_SUFFIX)
}
fn folder(variable: &str) -> PathBuf {
    env::var_os(variable).map(PathBuf::from).unwrap_or_default()
}

fn node() -> Option<PathBuf> {
    places(vec![folder("ProgramFiles").join("nodejs").join(exe("node"))], &exe("node")).into_iter().find(|p| p.is_file())
}
/// The package that translates to the Agent Client Protocol: beside this program when installed, in the source folder while developing.
fn translator(package: &str) -> Option<PathBuf> {
    let beside = env::current_exe().ok()?.parent()?.join("adapters");
    let given = env::var_os("FAN_ADAPTERS").map(PathBuf::from);
    let source = cfg!(debug_assertions).then(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("adapters"));
    let folders = given.into_iter().chain([beside]).chain(source).map(|f| f.join("node_modules/@agentclientprotocol").join(package));
    folders.into_iter().find(|p| p.join("dist/index.js").is_file())
}
/// Node with the translator.
fn translate(package: &str) -> (PathBuf, Vec<String>) {
    let script = translator(package).unwrap_or_default().join("dist/index.js");
    (node().unwrap_or_else(|| "node".into()), vec![script.to_string_lossy().into()])
}
fn lacks_translator(package: &str) -> Option<String> {
    if node().is_none() {
        return Some("需要先安装 Node.js（nodejs.org）".into());
    }
    translator(package).is_none().then(|| "缺少转换程序，联网后会自动安装".into())
}

// ---- reading what they say

/// `1.2.3-x` as numbers that can be compared.
fn numbers(version: &str) -> Vec<u32> {
    version.split(['.', '-', '+']).map_while(|n| n.parse().ok()).collect()
}
/// The milliseconds of a time like `2026-12-25T01:02:03Z`.
fn time_of(text: &str) -> Option<i64> {
    let part = |from: usize, to: usize| text.get(from..to)?.parse::<i64>().ok();
    let month = time::Month::try_from(u8::try_from(part(5, 7)?).ok()?).ok()?;
    let day = time::Date::from_calendar_date(i32::try_from(part(0, 4)?).ok()?, month, u8::try_from(part(8, 10)?).ok()?).ok()?;
    let zone = text.get(19..)?.trim_start_matches(|c: char| c == '.' || c.is_ascii_digit());
    let ahead = if zone.starts_with(['+', '-']) {
        let number = |text: Option<&str>| text?.parse::<i64>().ok();
        let minutes = number(zone.get(1..3))? * 60 + number(zone.get(zone.len() - 2..))?;
        if zone.starts_with('-') { -minutes } else { minutes }
    } else {
        0
    };
    let seconds = day.midnight().assume_utc().unix_timestamp() + part(11, 13)? * 3600 + part(14, 16)? * 60 + part(17, 19)? - ahead * 60;
    Some(seconds * 1000)
}
/// The JSON messages among lines of other text.
fn messages(said: &str) -> impl Iterator<Item = Value> {
    said.lines().filter_map(|line| serde_json::from_str::<Value>(line.trim()).ok()).filter(Value::is_object)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_conversation_that_is_too_long() {
        let all: [Box<dyn Adapter>; 4] = [Box::new(antigravity::CLI), Box::new(claude::Claude), Box::new(codex::Codex), Box::new(dsh::Dsh)];
        for adapter in &all {
            for error in ["Prompt is too long", "context_length_exceeded", "This model's maximum context length is 65536 tokens"] {
                assert_eq!(reason(&**adapter, error), Some("context_full"), "{}: {error}", adapter.id());
            }
            assert_ne!(reason(&**adapter, "usage limit reached, too many requests: rate limit 429"), Some("context_full"));
        }
        assert_eq!(reason(&codex::Codex, "Codex ran out of room in the model's context window"), Some("context_full"));
        assert_eq!(
            reason(&antigravity::CLI, "The input token count (1050000) exceeds the maximum number of tokens allowed (1048576)."),
            Some("context_full")
        );
    }
    #[test]
    fn shortening_the_conversation_is_known_as_such() {
        let step = |status: &str| json!({"sessionUpdate": "tool_call_update", "title": "Compact conversation", "status": status, "_meta": {"claudeCode": {"toolName": "compact"}}});
        let all: [Box<dyn Adapter>; 2] = [Box::new(claude::Claude), Box::new(codex::Codex)];
        for adapter in &all {
            assert_eq!(adapter.compacting(&step("in_progress")), Some(StepStatus::Running));
            assert_eq!(adapter.compacting(&step("completed")), Some(StepStatus::Done));
            assert_eq!(adapter.compacting(&json!({"sessionUpdate": "tool_call", "title": "ls", "status": "completed"})), None);
            assert_eq!(
                adapter.compacting(&json!({"sessionUpdate": "agent_message_chunk", "content": {"type": "text", "text": "好"}})),
                None
            );
        }
        let said = json!({"sessionUpdate": "agent_message_chunk", "content": {"type": "text", "text": "*Context compacted to fit the model's context window.*\n\n"}});
        assert_eq!(codex::Codex.compacting(&said), Some(StepStatus::Done));
    }
    #[test]
    fn a_copy_of_npm_is_told_from_others() {
        let folder = std::env::temp_dir().join(format!("fan-prefix-{}", std::process::id()));
        let root = if cfg!(windows) { folder.clone() } else { folder.join("lib") };
        let package = root.join("node_modules/@openai/codex");
        let program = package.join("node_modules/@openai/codex-any/vendor/bin/codex");
        std::fs::create_dir_all(program.parent().unwrap()).unwrap();
        std::fs::write(package.join("package.json"), "{}").unwrap();
        // Without the script of npm somebody else put it there.
        assert_eq!(prefix(&program, "@openai/codex"), None);
        let script = if cfg!(windows) { folder.join("codex.cmd") } else { folder.join("bin/codex") };
        std::fs::create_dir_all(script.parent().unwrap()).and_then(|()| std::fs::write(script, "")).unwrap();
        assert_eq!(prefix(&program, "@openai/codex"), Some(folder.clone()));
        assert_eq!(prefix(&folder.join("extension/bin/codex"), "@openai/codex"), None);
        std::fs::remove_dir_all(folder).unwrap();
    }
    #[test]
    fn times_and_versions() {
        assert_eq!(time_of("2026-12-25T00:00:00Z"), Some(1_798_156_800_000));
        assert_eq!(time_of("2026-12-25T08:00:00.123456+08:00"), Some(1_798_156_800_000));
        assert_eq!(time_of("soon"), None);
        assert!(numbers("0.157.1") < numbers("0.166.0") && numbers("1.0.0-rc.5") >= numbers("1.0.0"));
    }
}
