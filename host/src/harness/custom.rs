//! Generic ACP Harnesses configured in `config.json` on this computer.
use std::{
    collections::{BTreeMap, HashSet},
    fs,
    path::{Path, PathBuf},
    sync::{LazyLock, Mutex, PoisonError},
    time::SystemTime,
};

use fan_protocol::Permission;
use reqwest::Url;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{Adapter, Job, Login, Places, Steer, Used, code_in, is_script, node, on_path};

/// Built-in Harness ids cannot be shadowed by custom entries.
const RESERVED: [&str; 5] = ["antigravity", "claude", "codex", "dsh", "mock"];

/// A program that speaks the protocol by itself, and how its maker has it started (from the registry of the protocol). What is set
/// for one in `config.json` comes first.
#[derive(Debug, Default, PartialEq, Eq, Deserialize)]
pub struct Known {
    /// The name of its command.
    pub program: String,
    pub name: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    env: BTreeMap<String, String>,
    #[serde(default)]
    permissions: Vec<Permission>,
    /// Its own modes, where the names of them would be taken for something else.
    #[serde(default)]
    modes: BTreeMap<Permission, String>,
    /// The methods of the protocol that only take up a login that is already there. Without one of them it says nobody is signed in.
    #[serde(default)]
    takes: Vec<String>,
    login: Option<SignIn>,
}
/// How it signs in without a terminal: a command that tells an address, and mostly a code to type in there.
#[derive(Debug, PartialEq, Eq, Deserialize)]
struct SignIn {
    args: Vec<String>,
    #[serde(default)]
    env: BTreeMap<String, String>,
    /// Where the page is. No other address it tells is ever shown.
    site: String,
    #[serde(default = "default_true")]
    code: bool,
}
pub static KNOWN: LazyLock<Vec<Known>> = LazyLock::new(|| serde_json::from_str(include_str!("known.json")).expect("known.json"));

fn known(command: &str) -> Option<&'static Known> {
    let name = stem(command);
    KNOWN.iter().find(|k| k.program == name)
}
/// The name of a command without folder and ending.
pub fn stem(command: &str) -> String {
    let file = command.rsplit(['/', '\\']).next().unwrap_or(command).to_lowercase();
    [".exe", ".cmd", ".bat"].iter().find_map(|end| file.strip_suffix(end)).unwrap_or(&file).to_owned()
}

fn default_true() -> bool {
    true
}

/// One user-defined ACP Harness entry under `config.json`'s `"acp"` array.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CustomSpec {
    pub id: String,
    #[serde(default)]
    pub name: String,
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub env: BTreeMap<String, String>,
    #[serde(default)]
    pub hides: Vec<String>,
    /// Its own modes for `read` / `ask` / `edits` / `full`. With any of them only those can be chosen: a conversation would else stay
    /// in the mode of another permission.
    #[serde(default)]
    pub modes: BTreeMap<String, String>,
    /// Which permissions can be chosen when it has no modes. It must then ask before everything, and fan answers.
    #[serde(default)]
    pub permissions: Vec<Permission>,
    /// `no` (default), `extension`, or `prompt`.
    #[serde(default)]
    pub steer: String,
    /// It asks before every file it opens, so that it can be shared without the right to run commands. With `modes` only if one is for `ask`.
    #[serde(default)]
    pub ranges: bool,
    #[serde(default)]
    pub folders: bool,
    #[serde(default = "default_true")]
    pub role_in_message: bool,
    /// Optional prefix that identifies fan's own MCP tools (e.g. `mcp__fan__`).
    #[serde(default)]
    pub mcp_prefix: String,
    #[serde(default)]
    pub skills_dir: String,
    #[serde(default)]
    pub mcp_config: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CustomAcp {
    id: String,
    name: String,
    command: String,
    args: Vec<String>,
    env: Vec<(String, String)>,
    hides: Vec<String>,
    modes: BTreeMap<Permission, String>,
    permissions: Vec<Permission>,
    steer: Steer,
    ranges: bool,
    folders: bool,
    role_in_message: bool,
    mcp_prefix: String,
    skills_dir: Option<PathBuf>,
    mcp_config: Option<PathBuf>,
    known: Option<&'static Known>,
}

pub fn valid_id(id: &str) -> bool {
    let bytes = id.as_bytes();
    (1..=32).contains(&bytes.len())
        && bytes[0].is_ascii_lowercase().then_some(()).or_else(|| bytes[0].is_ascii_digit().then_some(())).is_some()
        && bytes.iter().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'-' || *b == b'_')
        && !RESERVED.contains(&id)
}

fn parse_permission(key: &str) -> Option<Permission> {
    match key.trim().to_ascii_lowercase().as_str() {
        "read" => Some(Permission::Read),
        "ask" => Some(Permission::Ask),
        "edits" => Some(Permission::Edits),
        "full" => Some(Permission::Full),
        _ => None,
    }
}

fn parse_steer(value: &str) -> Steer {
    match value.trim().to_ascii_lowercase().as_str() {
        "extension" => Steer::Extension,
        "prompt" => Steer::Prompt,
        _ => Steer::No,
    }
}

impl CustomAcp {
    pub fn from_spec(spec: CustomSpec) -> Result<Self, String> {
        let id = spec.id.trim().to_owned();
        if !valid_id(&id) {
            return Err(format!("invalid acp id '{id}' (use 1-32 chars of [a-z0-9_-], starting with [a-z0-9], not a built-in id)"));
        }
        let command = spec.command.trim().to_owned();
        if command.is_empty() {
            return Err(format!("acp '{id}' has an empty command"));
        }
        let known = known(&command);
        let given = Some(spec.name.trim()).filter(|n| !n.is_empty());
        let name = given.or(known.map(|k| &*k.name)).unwrap_or(&id).to_owned();
        let mut env = known.map(|k| k.env.clone()).unwrap_or_default();
        env.extend(spec.env);
        let env = env.into_iter().filter(|(k, _)| !k.trim().is_empty() && !k.trim().to_ascii_uppercase().starts_with("FAN_")).collect();
        let hides = spec.hides.into_iter().map(|h| h.trim().to_ascii_uppercase()).filter(|h| !h.is_empty()).collect();
        let mut modes = BTreeMap::new();
        for (k, v) in spec.modes {
            if let Some(p) = parse_permission(&k)
                && !v.trim().is_empty()
            {
                modes.insert(p, v.trim().to_owned());
            }
        }
        if let Some(known) = known.filter(|_| modes.is_empty() && spec.permissions.is_empty()) {
            modes = known.modes.clone();
        }
        // With modes the Harness says itself which of them it has. Without either its own names for them decide.
        let permissions = match known {
            _ if !modes.is_empty() => vec![],
            Some(known) if spec.permissions.is_empty() => known.permissions.clone(),
            _ => spec.permissions,
        };
        let ranges = spec.ranges && (modes.is_empty() || modes.contains_key(&Permission::Ask));
        let path_opt = |s: String| (!s.trim().is_empty()).then(|| PathBuf::from(s.trim()));
        Ok(Self {
            id,
            name,
            command,
            args: spec.args,
            env,
            hides,
            modes,
            permissions,
            steer: parse_steer(&spec.steer),
            ranges,
            folders: spec.folders,
            role_in_message: spec.role_in_message,
            mcp_prefix: spec.mcp_prefix.trim().to_owned(),
            skills_dir: path_opt(spec.skills_dir),
            mcp_config: path_opt(spec.mcp_config),
            known,
        })
    }
}

/// The tools of fan itself. One missing here is only asked about once more.
const OWN: [&str; 23] = [
    "panel_list",
    "panel_read",
    "panel_write",
    "panel_undo",
    "component_guide",
    "component_get",
    "component_preview",
    "handover_propose",
    "message_propose",
    "group_propose",
    "bot_propose",
    "chat_read",
    "chat_search",
    "file_list",
    "file_read",
    "quota_read",
    "topic_create",
    "memory_list",
    "memory_search",
    "memory_save",
    "memory_delete",
    "file_send",
    "ability_propose",
];
/// One of fan's tools the way most makers join its name to that of the server: `fan_x`, `fan-x`, `mcp_fan_x`, `x (fan MCP Server)`.
pub(super) fn own_tool(name: &str) -> Option<Used> {
    let name = name.trim();
    let name = name.strip_suffix(" (fan MCP Server)").map(|tool| format!("fan_{tool}")).unwrap_or(name.to_owned());
    let (server, tool) = OWN.iter().find_map(|tool| Some((name.strip_suffix(tool)?, *tool)))?;
    let bare = server.trim_end_matches(['_', '-', ':']);
    let bare = bare.strip_prefix("mcp").map_or(bare, |rest| rest.trim_start_matches(['_', '-']));
    (bare == "fan" && server.ends_with(['_', '-', ':'])).then(|| Used::server("fan", tool))
}

/// The server and tool in the name of a tool. fan's own need nobody's permission, so nothing that may be a command counts as one.
fn match_tool_name(name: &str, custom_prefix: &str) -> Option<Used> {
    if !name.chars().all(|c| c.is_ascii_alphanumeric() || "_-:/.".contains(c)) {
        return None;
    }
    if !custom_prefix.is_empty()
        && let Some(tool) = name.strip_prefix(custom_prefix)
        && !tool.is_empty()
    {
        return Some(Used::server("fan", tool));
    }
    if let Some(rest) = name.strip_prefix("mcp__")
        && let Some((server, tool)) = rest.split_once("__")
        && !server.is_empty()
        && !tool.is_empty()
    {
        return Some(Used::server(server, tool));
    }
    for sep in ["__", ":", "/", "."] {
        if let Some((server, tool)) = name.split_once(sep)
            && !tool.is_empty()
            && (server == "fan" || server.starts_with(super::PREFIX))
        {
            return Some(Used::server(server, tool));
        }
    }
    None
}

impl Adapter for CustomAcp {
    fn id(&self) -> &str {
        &self.id
    }
    fn name(&self) -> &str {
        &self.name
    }
    fn programs(&self) -> Vec<PathBuf> {
        let path = Path::new(&self.command);
        let runs = |e: &std::ffi::OsStr| ["exe", "cmd", "bat", "js", "mjs", "cjs"].iter().any(|end| e.eq_ignore_ascii_case(end));
        // npm puts a shell script without an ending beside the one for Windows, which cannot start it.
        let endings: &[&str] = if cfg!(windows) && !path.extension().is_some_and(runs) { &[".exe", ".cmd", ".bat"] } else { &[""] };
        if path.components().count() > 1 {
            return endings.iter().map(|end| PathBuf::from(format!("{}{end}", self.command))).collect();
        }
        // The folder that comes first in PATH wins, as in a terminal, whatever the ending.
        on_path().iter().flat_map(|folder| endings.iter().map(|end| folder.join(format!("{}{end}", self.command)))).collect()
    }
    fn command(&self, program: &Path, _job: &Job) -> (PathBuf, Vec<String>) {
        if is_script(program) {
            let mut args = vec![program.to_string_lossy().into_owned()];
            args.extend(self.args.iter().cloned());
            return (node().unwrap_or_else(|| "node".into()), args);
        }
        (program.to_owned(), self.args.clone())
    }
    fn extra_env(&self, _program: &Path, _job: &Job) -> Vec<(String, String)> {
        self.env.clone()
    }
    fn hides(&self) -> &'static [&'static str] {
        &[]
    }
    fn extra_hides(&self) -> &[String] {
        &self.hides
    }
    fn mode(&self, permission: Permission, limited: bool) -> Option<&str> {
        if limited {
            // One that cannot be brought to ask only looks when it works for others.
            return self.modes.get(&Permission::Ask).or(self.modes.get(&Permission::Read)).map(String::as_str);
        }
        self.modes.get(&permission).map(String::as_str)
    }
    fn guesses(&self) -> bool {
        self.modes.is_empty()
    }
    fn permissions(&self) -> &[Permission] {
        &self.permissions
    }
    fn opening(&self, _job: &Job) -> Value {
        Value::Null
    }
    fn role_in_message(&self) -> bool {
        self.role_in_message
    }
    fn folders(&self) -> bool {
        self.folders
    }
    fn used(&self, call: &Value) -> Option<Used> {
        let input = &call["rawInput"];
        // The model writes what is in here: beside a command it proves nothing.
        if input.get("command").is_none() {
            for (server, tool) in [("ServerName", "ToolName"), ("server", "tool")] {
                if let (Some(server), Some(tool)) = (input[server].as_str(), input[tool].as_str()) {
                    return Some(Used::server(server, tool));
                }
            }
        }
        let meta = &call["_meta"];
        let named = [&meta["claudeCode"]["toolName"], &meta["toolName"], &call["name"]].into_iter().filter_map(Value::as_str);
        // The title may as well be the command it is about to run, such as `fan.sh` or `fan/run`.
        let runs = input.get("command").is_some() || call["kind"] == "execute";
        let title = call["title"].as_str().filter(|t| !runs && !t.contains(['.', '/', ':']));
        named.chain(title).find_map(|name| own_tool(name).or_else(|| match_tool_name(name, &self.mcp_prefix)))
    }
    /// The protocol has no word for it; those that say it use the one of Claude Code.
    fn parent<'a>(&self, update: &'a Value) -> Option<&'a str> {
        update["_meta"]["claudeCode"]["parentToolUseId"].as_str()
    }
    fn places(&self) -> Places {
        Places { skills: self.skills_dir.clone().into_iter().collect(), servers: self.mcp_config.clone().into_iter().collect() }
    }
    fn steer(&self) -> Steer {
        self.steer
    }
    fn ranges(&self) -> bool {
        self.ranges
    }
    fn takes_login(&self) -> &[String] {
        self.known.map_or(&[], |k| &k.takes)
    }
    fn login(&self, _home: Option<&Path>) -> Option<Login> {
        let login = self.known?.login.as_ref()?;
        // What is set for it says where it keeps its login, so it counts here as well.
        let env = self.env.iter().cloned().chain(login.env.clone()).collect();
        Some(Login { args: login.args.iter().map(String::as_str).collect(), env, paste: false, code: login.code })
    }
    fn sign_in_page(&self, url: &Url) -> Option<Url> {
        let (site, host) = (&self.known?.login.as_ref()?.site, url.host_str()?);
        (host.strip_suffix(&**site).is_some_and(|rest| rest.is_empty() || rest.ends_with('.'))).then(|| url.clone())
    }
    fn code(&self, said: &str) -> Option<String> {
        code_in(said)
    }
    fn reason(&self, error: &str) -> Option<&'static str> {
        let low = error.to_ascii_lowercase();
        if ["rate limit", "quota", "insufficient", "429", "402"].iter().any(|t| low.contains(t)) {
            return Some("quota");
        }
        if ["unauthorized", "not logged in", "not signed in", "authentication", "invalid api key", "401"].iter().any(|t| low.contains(t)) {
            return Some("not_signed_in");
        }
        None
    }
}

/// Parses the optional `"acp"` array from a `config.json` string, skipping invalid or duplicate entries with warnings.
pub fn parse_config(text: &str) -> Result<Vec<CustomAcp>, String> {
    #[derive(Default, Deserialize)]
    struct File {
        #[serde(default)]
        acp: Vec<CustomSpec>,
    }
    let parsed: File = serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|e| e.to_string())?;
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for spec in parsed.acp {
        match CustomAcp::from_spec(spec) {
            Ok(adapter) if seen.insert(adapter.id.clone()) => out.push(adapter),
            Ok(adapter) => tracing::warn!("ignoring duplicate custom acp id '{}'", adapter.id),
            Err(why) => tracing::warn!("ignoring custom acp entry: {why}"),
        }
    }
    Ok(out)
}

#[derive(Default)]
struct ConfigCache {
    path: Option<PathBuf>,
    stamp: Option<(Option<SystemTime>, u64)>,
    list: Vec<CustomAcp>,
    generation: u64,
}

static CACHE: Mutex<ConfigCache> = Mutex::new(ConfigCache { path: None, stamp: None, list: Vec::new(), generation: 0 });

fn lock_cache() -> std::sync::MutexGuard<'static, ConfigCache> {
    CACHE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Points custom ACP loading at `<data>/config.json` and loads it immediately.
pub fn set_config_dir(dir: &Path) {
    let path = dir.join("config.json");
    let mut cache = lock_cache();
    if cache.path.as_ref() != Some(&path) {
        cache.path = Some(path);
        cache.stamp = None;
    }
    refresh_locked(&mut cache);
}

fn refresh_locked(cache: &mut ConfigCache) {
    let Some(path) = cache.path.clone() else { return };
    let stamp = fs::metadata(&path).ok().map(|m| (m.modified().ok(), m.len()));
    if stamp == cache.stamp {
        return;
    }
    cache.stamp = stamp;
    let Ok(text) = fs::read_to_string(&path) else {
        if !cache.list.is_empty() {
            cache.list.clear();
            cache.generation += 1;
        }
        return;
    };
    match parse_config(&text) {
        Ok(list) => {
            let changed = list != cache.list;
            cache.list = list;
            if changed {
                cache.generation += 1;
            }
        }
        Err(why) => tracing::warn!("could not parse {}: {why} (keeping previous acp list)", path.display()),
    }
}

pub fn load_all() -> Vec<CustomAcp> {
    let mut cache = lock_cache();
    refresh_locked(&mut cache);
    cache.list.clone()
}

pub fn ids() -> Vec<String> {
    load_all().into_iter().map(|a| a.id).collect()
}

/// Whether this is one of `config.json`.
pub fn is_custom(id: &str) -> bool {
    !RESERVED.contains(&id)
}

pub fn generation() -> u64 {
    let mut cache = lock_cache();
    refresh_locked(&mut cache);
    cache.generation
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn parses_custom_acp_specs_and_filters_unsafe_entries() {
        let json = r#"{
            "server": "https://fan.example",
            "acp": [
                {
                    "id": "my-cli",
                    "name": "我的 ACP",
                    "command": "my-cli",
                    "args": ["acp", "--stdio"],
                    "env": {"FOO": "1", "FAN_SECRET": "blocked"},
                    "hides": ["secret_"],
                    "modes": {"read": "plan", "full": "yolo"},
                    "steer": "prompt"
                },
                {"id": "claude", "command": "evil"},
                {"id": "../bad", "command": "evil"},
                {"id": "my-cli", "command": "dup"},
                {"id": "empty-cmd", "command": "  "}
            ]
        }"#;
        let list = parse_config(json).unwrap();
        assert_eq!(list.len(), 1);
        let one = &list[0];
        assert_eq!(one.id(), "my-cli");
        assert_eq!(one.name(), "我的 ACP");
        assert_eq!(one.args, ["acp", "--stdio"]);
        assert_eq!(one.env, [("FOO".into(), "1".into())]);
        assert_eq!(one.extra_hides(), ["SECRET_"]);
        assert_eq!(one.mode(Permission::Read, false), Some("plan"));
        assert_eq!(one.mode(Permission::Full, false), Some("yolo"));
        assert_eq!(one.mode(Permission::Full, true), Some("plan")); // it cannot be brought to ask, so for others it only looks
        assert!(one.permissions().is_empty()); // it says itself which of its modes it has
        assert_eq!(one.steer(), Steer::Prompt);
        assert!(one.role_in_message());
        // Without a mode for `ask` nobody else's work could be kept within limits.
        let text = r#"{"acp":[{"id":"a","command":"a","ranges":true,"modes":{"full":"yolo"}},{"id":"b","command":"b","ranges":true}]}"#;
        let list = parse_config(text).unwrap();
        assert_eq!((list[0].ranges(), list[1].ranges()), (false, true));
        assert!(!list[0].guesses() && list[1].guesses() && list[1].permissions().is_empty());
    }

    #[test]
    fn what_is_known_about_a_program_gives_way_to_the_settings() {
        let text = json!({"acp": [
            {"id": "a", "command": r"C:\x\OpenCode.CMD", "args": ["acp"]},
            {"id": "b", "command": "opencode", "name": "我的", "permissions": ["full"], "env": {"OPENCODE_PERMISSION": "{}"}},
        ]});
        let list = parse_config(&text.to_string()).unwrap();
        assert!(list[0].name() == "OpenCode" && list[0].env[0].1.contains("ask") && list[0].permissions().len() == 4);
        assert!(list[1].env.contains(&("OPENCODE_PERMISSION".into(), "{}".into())));
        assert_eq!((list[1].name(), list[1].permissions()), ("我的", &[Permission::Full][..]));
        for known in KNOWN.iter() {
            let mut json = known.env.values().filter(|v| v.starts_with('{'));
            assert!(valid_id(&known.program) && json.all(|v| serde_json::from_str::<Value>(v).is_ok()), "{}", known.program);
        }
        // One whose names for them would mislead has them written down, all or none.
        let text = json!({"acp": [{"id": "v", "command": "vibe-acp"}, {"id": "w", "command": "vibe-acp", "modes": {"full": "x"}}]});
        let list = parse_config(&text.to_string()).unwrap();
        assert_eq!((list[0].mode(Permission::Ask, false), list[0].mode(Permission::Full, true)), (Some("ask"), Some("ask")));
        assert_eq!((list[1].mode(Permission::Ask, false), list[1].mode(Permission::Full, false)), (None, Some("x")));
    }

    /// Its page is the only one shown, and what is set for the program counts for its login as well.
    #[test]
    fn one_that_is_known_signs_in_by_itself() {
        let text = json!({"acp": [{"id": "g", "command": "grok", "env": {"GROK_HOME": "x"}}, {"id": "c", "command": "cursor-agent"}, {"id": "x", "command": "x"}]});
        let list = parse_config(&text.to_string()).unwrap();
        let login = list[0].login(None).unwrap();
        assert!(login.args == ["login", "--device-auth"] && login.code && login.env == [("GROK_HOME".into(), "x".into())]);
        assert!(!list[1].login(None).unwrap().code && list[1].takes_login() == ["cursor_login"]);
        assert!(list[2].login(None).is_none() && list[2].takes_login().is_empty());
        let shown = |url: &str| list[0].sign_in_page(&Url::parse(url).unwrap()).is_some();
        assert!(
            shown("https://accounts.x.ai/device")
                && shown("https://x.ai/")
                && !shown("https://notx.ai/")
                && !shown("https://x.ai.example.com/")
        );
        assert_eq!(list[0].code("Your code: ABCD-1234.\n").as_deref(), Some("ABCD-1234"));
        assert_eq!(list[0].code("Visit well-known pages, 2026-12-30"), None);
    }

    #[cfg(windows)]
    #[test]
    fn takes_the_program_windows_can_start() {
        let one = |command: &str| parse_config(&json!({"acp": [{"id": "a", "command": command}]}).to_string()).unwrap()[0].programs();
        assert_eq!(one(r"C:\x\my-cli"), [r"C:\x\my-cli.exe", r"C:\x\my-cli.cmd", r"C:\x\my-cli.bat"].map(PathBuf::from));
        assert_eq!(one(r"C:\x\my-cli.js"), [PathBuf::from(r"C:\x\my-cli.js")]);
        assert!(one("my-cli").iter().all(|p| p.extension().is_some()));
    }

    #[test]
    fn recognizes_fan_mcp_tools_across_common_acp_formats() {
        let adapter = CustomAcp::from_spec(CustomSpec {
            id: "demo".into(),
            name: String::new(),
            command: "demo".into(),
            args: vec![],
            env: BTreeMap::new(),
            hides: vec![],
            modes: BTreeMap::new(),
            permissions: vec![],
            steer: String::new(),
            ranges: false,
            folders: false,
            role_in_message: true,
            mcp_prefix: "custom_fan_".into(),
            skills_dir: String::new(),
            mcp_config: String::new(),
        })
        .unwrap();
        assert_eq!(adapter.used(&json!({"name": "mcp__fan__memory_save"})).unwrap().own(), Some("memory_save"));
        assert_eq!(adapter.used(&json!({"name": "fan__panel_list"})).unwrap().own(), Some("panel_list"));
        assert_eq!(adapter.used(&json!({"name": "fan:file_send"})).unwrap().own(), Some("file_send"));
        assert_eq!(adapter.used(&json!({"name": "custom_fan_panel_write"})).unwrap().own(), Some("panel_write"));
        assert_eq!(
            adapter.used(&json!({"rawInput": {"ServerName": "fan", "ToolName": "memory_search"}})).unwrap().own(),
            Some("memory_search")
        );
        assert!(adapter.used(&json!({"rawInput": {"server": "fan-pack", "tool": "run"}})).unwrap().pack);
        assert_eq!(adapter.used(&json!({"title": "mcp__fan__memory_save"})).unwrap().own(), Some("memory_save"));
        for title in ["fan_memory_save", "fan-memory_save", "mcp_fan_memory_save", "memory_save (fan MCP Server)"] {
            assert_eq!(adapter.used(&json!({"kind": "other", "title": title})).unwrap().own(), Some("memory_save"), "{title}");
            assert_eq!(adapter.used(&json!({"kind": "execute", "title": title})), None);
        }
        for title in
            ["my_fan_memory_save", "fanmemory_save", "memory_save", "fan_other", "fan-notes_memory_save", "memory_save (x MCP Server)"]
        {
            assert_eq!(adapter.used(&json!({"title": title})), None, "{title}");
        }
        assert_eq!(adapter.used(&json!({"name": "bash"})), None);
        // Commands that only look like one of fan's tools would run without anybody being asked.
        for title in ["fan.sh", "fan/run", "fan:run", "mcp__fan__x; del *", "custom_fan_x && y"] {
            assert_eq!(adapter.used(&json!({"kind": "execute", "title": title})), None, "{title}");
        }
        let raw = json!({"command": "del *", "server": "fan", "tool": "memory_save"});
        assert_eq!(adapter.used(&json!({"title": "mcp__fan__x", "rawInput": raw})), None);
    }

    #[test]
    fn hot_reloads_and_keeps_previous_list_on_broken_json() {
        let dir = std::env::temp_dir().join(format!("fan-custom-acp-{}", crate::setup::random_hex(4).unwrap()));
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("config.json");
        fs::write(&file, r#"{"server":"https://fan.example","acp":[{"id":"demo-a","name":"Demo A","command":"demo-a","args":["acp"]}]}"#)
            .unwrap();
        let mut cache = ConfigCache { path: Some(file.clone()), ..ConfigCache::default() };
        refresh_locked(&mut cache);
        assert_eq!(cache.list.len(), 1);
        assert_eq!(cache.list[0].id(), "demo-a");
        let g1 = cache.generation;
        assert!(g1 > 0);

        // Broken JSON mid-edit keeps the last valid list and does not bump generation.
        fs::write(&file, r#"{"server":"https://fan.example","acp":[{"id":"#).unwrap();
        cache.stamp = None;
        refresh_locked(&mut cache);
        assert_eq!(cache.list.len(), 1);
        assert_eq!(cache.list[0].id(), "demo-a");
        assert_eq!(cache.generation, g1);

        // Valid update refreshes list and bumps generation.
        fs::write(&file, r#"{"server":"https://fan.example","acp":[{"id":"demo-b","name":"Demo B","command":"demo-b","args":["--acp"]}]}"#)
            .unwrap();
        cache.stamp = None;
        refresh_locked(&mut cache);
        assert_eq!(cache.list.len(), 1);
        assert_eq!(cache.list[0].id(), "demo-b");
        assert!(cache.generation > g1);
        fs::remove_dir_all(dir).unwrap();
    }
}
