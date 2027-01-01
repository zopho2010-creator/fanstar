//! Claude Code through `claude-agent-acp`, which runs in Node and drives the Claude Code that is installed on this computer.
use std::{
    fs,
    path::{Path, PathBuf},
};

use fan_protocol::{
    Amount, ApiAccess, Content, Contents, Inventory, Permission, Quota, StepStatus,
    kit::{Item, ItemState, Source},
};
use reqwest::Url;
use serde_json::{Value, json};

use super::{
    Adapter, Aside, Home, Job, Login, Note, Places, Question, Remembered, Seen, Shelf, Steer, Used, exe, folder, installed,
    lacks_translator, messages, places, server, status, time_of, translate, versions,
};
use crate::{room::Provider, setup::home};

pub struct Claude;

pub const TRANSLATOR: &str = "claude-agent-acp";
/// How it calls the tools of the server `fan`.
const OWN: &str = "mcp__fan__";
/// The skills of a pack are a plugin of this name, and are called `fan:<name>`.
const PLUGIN: &str = "fan:";
const LOOKS: [&str; 3] = ["Read", "Grep", "Glob"];
const FILES: [&str; 5] = ["Read", "Grep", "Glob", "Edit", "Write"];

/// How a name looks as part of the name of a tool.
fn in_tool(name: &str) -> String {
    name.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '_' }).collect()
}

/// `projects/<name>/memory/*.md`. The name is the path with everything but letters and digits as `-`, so the path itself is
/// taken from a conversation in the same folder.
fn remembered(own: &Path) -> Vec<Remembered> {
    let notes = |folder: &Path| {
        let mut files: Vec<PathBuf> = fs::read_dir(folder).into_iter().flatten().flatten().map(|e| e.path()).collect();
        files.retain(|f| f.extension().is_some_and(|e| e == "md") && f.file_name().is_some_and(|n| n != "MEMORY.md") && f.is_file());
        files.sort();
        files.iter().filter_map(|f| Note::of(f)).collect::<Vec<_>>()
    };
    let mut out = Vec::new();
    if let Some(general) = Note::of(&own.join("CLAUDE.md")) {
        out.push(Remembered { id: String::new(), project: None, notes: vec![general] });
    }
    for project in fs::read_dir(own.join("projects")).into_iter().flatten().flatten() {
        let notes = notes(&project.path().join("memory"));
        if !notes.is_empty() {
            let id = project.file_name().to_string_lossy().to_string();
            let cwd = cwd_of(&project.path()).unwrap_or_else(|| PathBuf::from(&id));
            out.push(Remembered { id, project: Some(cwd), notes });
        }
    }
    out
}
/// One of the first lines of a conversation says where it was held.
fn cwd_of(project: &Path) -> Option<PathBuf> {
    let talks = fs::read_dir(project).ok()?.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "jsonl"));
    talks.take(5).find_map(|talk| {
        let lines = std::io::BufRead::lines(std::io::BufReader::new(fs::File::open(talk).ok()?));
        let said = lines.take(30).map_while(Result::ok).filter_map(|l| serde_json::from_str::<Value>(&l).ok());
        said.filter_map(|v| v["cwd"].as_str().map(PathBuf::from)).next()
    })
}

/// Which API and model it uses, without the key.
fn route(job: &Job) -> Vec<(&'static str, String)> {
    let Some(api) = job.api else { return vec![] };
    let model = job.spec.model.clone().unwrap_or_default();
    // It adds the version itself.
    let mut env = vec![("ANTHROPIC_BASE_URL", api.base_url.trim_end_matches('/').trim_end_matches("/v1").to_owned())];
    let models = ["ANTHROPIC_MODEL", "ANTHROPIC_DEFAULT_OPUS_MODEL", "ANTHROPIC_DEFAULT_SONNET_MODEL", "ANTHROPIC_DEFAULT_HAIKU_MODEL"];
    env.extend(models.map(|name| (name, model.clone())));
    env.extend(["ANTHROPIC_AUTH_TOKEN", "ANTHROPIC_CUSTOM_HEADERS", "CLAUDE_CODE_OAUTH_TOKEN"].map(|name| (name, String::new())));
    env.extend(["CLAUDE_CODE_USE_BEDROCK", "CLAUDE_CODE_USE_VERTEX"].map(|name| (name, "0".to_owned())));
    env
}
/// It makes room 33K before the end of a window that one can choose, but which has at least 100K. Below that a part of the window is
/// named, of which it leaves out 20K.
fn shorter_at(limit: Option<i64>) -> Vec<(&'static str, String)> {
    const WINDOW: &str = "CLAUDE_CODE_AUTO_COMPACT_WINDOW";
    match limit {
        None => vec![],
        Some(limit) if limit >= 67_000 => vec![(WINDOW, (limit + 33_000).to_string())],
        Some(limit) => vec![(WINDOW, "100000".into()), ("CLAUDE_AUTOCOMPACT_PCT_OVERRIDE", (limit / 800).clamp(1, 100).to_string())],
    }
}
impl Adapter for Claude {
    fn id(&self) -> &str {
        "claude"
    }
    fn name(&self) -> &str {
        "Claude Code"
    }
    fn programs(&self) -> Vec<PathBuf> {
        let name = exe("claude");
        // `claude.cmd` only calls this file; the translator cannot start a batch file.
        let mut known = installed(&format!("@anthropic-ai/claude-code/bin/{name}"));
        known.push(home().join(".local/bin").join(&name));
        known.extend(versions(&folder("LOCALAPPDATA").join("Microsoft/WinGet/Packages"), "Anthropic.ClaudeCode", &name));
        let mut all = places(known, &name);
        all.extend(versions(&folder("APPDATA").join("Claude/claude-code"), "", &name));
        all
    }
    fn lacks(&self, _version: &str) -> Option<String> {
        lacks_translator(TRANSLATOR)
    }
    fn command(&self, _program: &Path, _job: &Job) -> (PathBuf, Vec<String>) {
        translate(TRANSLATOR)
    }
    fn env(&self, program: &Path, job: &Job) -> Vec<(&'static str, String)> {
        let mut env = vec![("CLAUDE_CODE_EXECUTABLE", program.to_string_lossy().into())];
        env.extend(shorter_at(job.spec.context_limit));
        if let Some(room) = job.room {
            // It only has to believe that it is signed in: the door puts the real login in the place of this one.
            let (stand_in, other) = if job.api.is_some() {
                ("ANTHROPIC_API_KEY", "CLAUDE_CODE_OAUTH_TOKEN")
            } else {
                ("CLAUDE_CODE_OAUTH_TOKEN", "ANTHROPIC_API_KEY")
            };
            env.extend(route(job));
            env.retain(|(name, _)| *name != other && *name != stand_in);
            env.extend([
                ("CLAUDE_CONFIG_DIR", room.inside.home.join("claude").to_string_lossy().into()),
                ("ANTHROPIC_BASE_URL", format!("{}/model", room.address)),
                (stand_in, "fan".into()),
                ("CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC", "1".into()),
            ]);
            return env;
        }
        if let Some(api) = job.api {
            env.push(("ANTHROPIC_API_KEY", api.key.clone()));
            env.extend(route(job));
        }
        env
    }
    fn apis(&self) -> &'static [&'static str] {
        &["anthropic"]
    }
    fn hides(&self) -> &'static [&'static str] {
        &["CLAUDE", "ANTHROPIC", "AI_AGENT"]
    }
    fn mode(&self, permission: Permission, limited: bool) -> Option<&str> {
        Some(match permission {
            _ if limited => "default",
            Permission::Edits => "acceptEdits",
            Permission::Full => "bypassPermissions",
            Permission::Read | Permission::Ask => "default",
        })
    }
    fn opening(&self, job: &Job) -> Value {
        // Without this a continued conversation keeps the role it was begun with.
        let mut options = json!({"extraArgs": {"system-prompt-snapshot": "off"}, "allowedTools": [OWN]});
        let tools = |list: &[&str]| json!(list.iter().chain(job.kit.map(|_| &"Skill")).collect::<Vec<_>>());
        if let Some(kit) = job.kit {
            options["plugins"] = json!([{"type": "local", "path": kit}]);
        }
        if job.spec.permission == Permission::Read {
            options["tools"] = tools(&LOOKS);
        }
        if job.limited() {
            // No rules, hooks or services of the owner, no commands, and a question before every file.
            options["settingSources"] = json!([]);
            options["strictMcpConfig"] = json!(true);
            options["settings"] = json!({"permissions": {"ask": FILES}, "disableAllHooks": true});
            if job.spec.permission != Permission::Read {
                options["tools"] = tools(&FILES);
            }
        }
        if job.spec.talk {
            options["tools"] = json!([]);
            options["allowedTools"] = json!([]);
        }
        if job.api.is_some() {
            // The settings of the user can name another address, and they count more than variables. The key is not repeated here.
            options["settings"]["apiKeyHelper"] = json!("");
            options["settings"]["env"] = route(job).into_iter().collect();
        }
        json!({"_meta": {"systemPrompt": {"append": job.spec.role}, "claudeCode": {"options": options, "emitRawSDKMessages": [{"type": "system", "subtype": "init"}, {"type": "system", "subtype": "background_tasks_changed"}, {"type": "result"}]}}})
    }
    fn used(&self, call: &Value) -> Option<Used> {
        let name = call["_meta"]["claudeCode"]["toolName"].as_str()?;
        if name == "Skill" {
            let skill = call["rawInput"]["skill"].as_str()?;
            let own = skill.strip_prefix(PLUGIN);
            return Some(Used { kind: "skill", name: own.unwrap_or(skill).into(), tool: String::new(), pack: own.is_some() });
        }
        let (name, tool) = name.strip_prefix("mcp__")?.split_once("__")?;
        Some(Used::server(name, tool))
    }
    fn parent<'a>(&self, update: &'a Value) -> Option<&'a str> {
        update["_meta"]["claudeCode"]["parentToolUseId"].as_str()
    }
    fn compacting(&self, update: &Value) -> Option<StepStatus> {
        // After the end it says once more how much is left, without a state.
        let told = update["rawOutput"]["postTokens"].is_number();
        (update["_meta"]["claudeCode"]["toolName"] == "compact").then(|| if told { StepStatus::Done } else { status(update) })
    }
    fn shortens(&self) -> bool {
        true
    }
    fn aside(&self, method: &str, params: &Value) -> Option<Aside> {
        let told = (method == "_claude/sdkMessage").then_some(&params["message"])?;
        match (told["type"].as_str()?, told["subtype"].as_str().unwrap_or_default()) {
            ("system", "init") => Some(Aside::Begins),
            ("system", "background_tasks_changed") => Some(Aside::Tasks(super::tasks(&told["tasks"], "task_id"))),
            ("result", _) => Some(Aside::Ends),
            _ => None,
        }
    }
    fn shelf(&self) -> Shelf {
        Shelf { skills: "skills", files: &[(".claude-plugin/plugin.json", r#"{"name": "fan", "version": "1.0.0", "description": "fan"}"#)] }
    }
    /// Its first message in a turn lists everything it has loaded.
    fn inventory(&self, method: &str, params: &Value, cwd: &Path) -> Option<Inventory> {
        let told = &params["message"];
        if method != "_claude/sdkMessage" || told["subtype"] != "init" {
            return None;
        }
        let words = |name: &str| told[name].as_array().into_iter().flatten().filter_map(Value::as_str).collect::<Vec<_>>();
        let tools = words("tools");
        let mut items: Vec<Item> = Vec::new();
        for told in told["mcp_servers"].as_array().into_iter().flatten() {
            let Some(name) = told["name"].as_str() else { continue };
            let mut item = match name.strip_prefix("claude.ai ") {
                Some(app) => Item::new("app", app, Source::Account),
                None => server(name, Source::Machine),
            };
            let start = format!("mcp__{}__", in_tool(name));
            item.tools = tools.iter().filter_map(|t| t.strip_prefix(&start)).map(str::to_owned).collect();
            (item.state, item.note) = match told["status"].as_str().unwrap_or_default() {
                "connected" => (ItemState::Ready, String::new()),
                "needs-auth" => (ItemState::Missing, "需要先登录".into()),
                "disabled" => (ItemState::Refused, "已在程序设置中关闭".into()),
                "failed" => (ItemState::Failed, "无法连接".into()),
                _ => (ItemState::Unknown, "还在连接".into()),
            };
            items.push(item);
        }
        for name in words("skills") {
            let item = match name.strip_prefix(PLUGIN) {
                Some(name) => Item::new("skill", name, Source::Pack),
                None => {
                    let on_disk = [home(), cwd.to_owned()].iter().any(|f| f.join(".claude/skills").join(name).is_dir());
                    Item::new("skill", name, if on_disk || name.contains(':') { Source::Machine } else { Source::Builtin })
                }
            };
            items.push(item);
        }
        let plugins = told["plugins"].as_array().into_iter().flatten().filter_map(|p| p["name"].as_str());
        items.extend(plugins.filter(|n| *n != "fan").map(|n| Item::new("plugin", n, Source::Machine)));
        items.extend(tools.iter().filter(|t| !t.starts_with("mcp__")).map(|t| Item::new("tool", *t, Source::Builtin)));
        Some(Inventory { items, unread: vec![], commands: vec![] })
    }
    fn places(&self) -> Places {
        let own = home().join(".claude");
        let mut places = Places { skills: vec![own.join("skills")], servers: vec![home().join(".claude.json")] };
        let plugins: Value =
            fs::read(own.join("plugins/installed_plugins.json")).ok().and_then(|d| serde_json::from_slice(&d).ok()).unwrap_or_default();
        for plugin in plugins["plugins"].as_object().into_iter().flat_map(|p| p.values()).flat_map(|p| p.as_array().into_iter().flatten()) {
            places.skills.extend(plugin["installPath"].as_str().map(|p| Path::new(p).join("skills")));
        }
        places
    }
    fn remembered(&self) -> Vec<Remembered> {
        remembered(&home().join(".claude"))
    }
    fn words(&self) -> &'static [&'static str] {
        &["AskUserQuestion", "TodoWrite", "ExitPlanMode", "${CLAUDE_", "$ARGUMENTS", "mcp__"]
    }
    fn parts(&self, program: &Path) -> Option<Vec<PathBuf>> {
        Some(vec![program.to_owned()])
    }
    fn provider(&self, api: Option<&ApiAccess>, account: Option<&Path>) -> Result<Provider, String> {
        let paths = &["/v1/messages", "/v1/messages/count_tokens"];
        if let Some(api) = api {
            let base = api.base_url.trim_end_matches('/').trim_end_matches("/v1").to_owned();
            return Ok(Provider { base, paths, headers: vec![("x-api-key", api.key.clone())] });
        }
        let folder = account.map_or_else(|| home().join(".claude"), Path::to_owned);
        let kept: Value = fs::read(folder.join(".credentials.json")).ok().and_then(|d| serde_json::from_slice(&d).ok()).unwrap_or_default();
        let token = kept["claudeAiOauth"]["accessToken"].as_str().ok_or("未登录")?;
        Ok(Provider { base: "https://api.anthropic.com".into(), paths, headers: vec![("authorization", format!("Bearer {token}"))] })
    }
    fn steer(&self) -> Steer {
        Steer::Extension
    }
    fn ranges(&self) -> bool {
        true
    }
    fn reason(&self, error: &str) -> Option<&'static str> {
        let error = error.to_lowercase();
        if ["usage limit", "rate limit", "hit your limit"].iter().any(|t| error.contains(t)) {
            return Some("quota");
        }
        ["/login", "authenticate", "invalid api key"].iter().any(|t| error.contains(t)).then_some("not_signed_in")
    }

    fn account(&self, account: &Path) -> Option<Home> {
        let own = home().join(".claude");
        let both = |name: &&str| (own.join(name), account.join(name));
        Some(Home {
            env: vec![("CLAUDE_CONFIG_DIR", account.to_string_lossy().into())],
            links: ["projects", "skills", "agents", "commands", "plugins"].iter().map(both).collect(),
            copies: ["settings.json", "CLAUDE.md"].iter().map(both).collect(),
            folders: vec![],
        })
    }
    fn login(&self, _home: Option<&Path>) -> Option<Login> {
        Some(Login { args: vec!["auth", "login", "--claudeai"], env: vec![], paste: true, code: false })
    }
    fn sign_in_page(&self, url: &Url) -> Option<Url> {
        let host = url.host_str()?;
        ["claude.ai", "claude.com", "anthropic.com"].iter().any(|h| host == *h || host.ends_with(&format!(".{h}"))).then(|| url.clone())
    }
    fn questions(&self, _log: &Path) -> Vec<Question> {
        let words = |text: &str| text.split(' ').map(str::to_owned).collect::<Vec<_>>();
        let mut usage = words(
            "--print --input-format stream-json --output-format stream-json --verbose --setting-sources user --strict-mcp-config --settings",
        );
        usage.push(r#"{"disableAllHooks":true}"#.into());
        let request = |id: &str, what: &str| json!({"type": "control_request", "request_id": id, "request": {"subtype": what}});
        vec![
            Question { args: words("auth status --json"), talk: vec![] },
            Question { args: usage, talk: vec![request("hello", "initialize"), request("usage", "get_usage")] },
        ]
    }
    fn weigh(&self, job: &Job) -> Option<Question> {
        let spec = job.spec;
        let words = |text: &str| text.split(' ').map(str::to_owned).collect::<Vec<_>>();
        let mut args = words(
            "--print --input-format stream-json --output-format stream-json --verbose --no-session-persistence --strict-mcp-config --system-prompt-snapshot off",
        );
        args.extend(["--resume".into(), spec.native_id.clone()?]);
        args.extend(["--setting-sources".into(), if job.limited() { String::new() } else { "user,project,local".into() }]);
        args.extend(["--settings".into(), r#"{"disableAllHooks":true}"#.into()]);
        if let Some(model) = &spec.model {
            args.extend(["--model".into(), model.clone()]);
        }
        if let Some(kit) = job.kit {
            args.extend(["--plugin-dir".into(), kit.to_string_lossy().into()]);
        }
        let tools = match spec.permission {
            _ if spec.talk => Some(&[][..]),
            Permission::Read => Some(&LOOKS[..]),
            _ if job.limited() => Some(&FILES[..]),
            _ => None,
        };
        if let Some(tools) = tools {
            args.extend(["--tools".into(), tools.iter().copied().chain(job.kit.map(|_| "Skill")).collect::<Vec<_>>().join(",")]);
        }
        let request = |id: &str, request: Value| json!({"type": "control_request", "request_id": id, "request": request});
        let hello = json!({"subtype": "initialize", "appendSystemPrompt": spec.role});
        Some(Question { args, talk: vec![request("hello", hello), request("context", json!({"subtype": "get_context_usage"}))] })
    }
    fn weighed(&self, said: &str) -> Option<Contents> {
        let answer = messages(said).find(|m| m["type"] == "control_response" && m["response"]["request_id"] == "context")?;
        let told = &answer["response"]["response"];
        let number = |v: &Value| v.as_i64().unwrap_or(0);
        let list =
            |v: &Value, item: &dyn Fn(&Value) -> Option<Amount>| v.as_array().into_iter().flatten().filter_map(item).collect::<Vec<_>>();
        let named = |i: &Value| Some(Amount { name: i["name"].as_str()?.into(), tokens: number(&i["tokens"]) });
        let mut parts: Vec<Content> = Vec::new();
        let mut add = |kind: &str, tokens: i64, items: Vec<Amount>| match parts.iter_mut().find(|p| p.kind == kind) {
            _ if tokens <= 0 => {}
            Some(part) => *part = Content::new(kind, part.tokens + tokens, part.items.drain(..).chain(items).collect()),
            None => parts.push(Content::new(kind, tokens, items)),
        };
        for row in told["categories"].as_array()?.iter().filter(|r| r["kind"] == "used") {
            let tokens = number(&row["tokens"]);
            match row["id"].as_str().unwrap_or_default() {
                "messages" => {
                    // It counts the kinds of messages by itself, not quite to the same sum.
                    let of = &told["messageBreakdown"];
                    let results = number(&of["toolCallTokens"]) + number(&of["toolResultTokens"]);
                    let files = number(&of["attachmentTokens"]);
                    let talk: i64 = ["assistantMessageTokens", "userMessageTokens", "redirectedContextTokens", "unattributedTokens"]
                        .iter()
                        .map(|name| number(&of[*name]))
                        .sum();
                    let all = (results + files + talk).max(1);
                    let part = |n: i64| n * tokens / all;
                    let by_tool = |i: &Value| {
                        let tokens = part(number(&i["callTokens"]) + number(&i["resultTokens"]));
                        Some(Amount { name: i["name"].as_str()?.into(), tokens })
                    };
                    add("results", part(results), list(&of["toolCallsByType"], &by_tool));
                    add("files", part(files), vec![]);
                    add("talk", tokens - part(results) - part(files), vec![]);
                }
                "system_prompt" => add("system", tokens, list(&told["systemPromptSections"], &named)),
                "system_tools" => add("tools", tokens, list(&told["systemTools"], &named)),
                "mcp_tools" => add("tools", tokens, list(&told["mcpTools"], &|i| if i["isLoaded"] == false { None } else { named(i) })),
                "skills" => add("skills", tokens, list(&told["skills"]["skillFrontmatter"], &named)),
                "memory_files" => {
                    let file = |i: &Value| {
                        let name = i["path"].as_str()?.rsplit(['/', '\\']).next()?.to_owned();
                        Some(Amount { name, tokens: number(&i["tokens"]) })
                    };
                    add("notes", tokens, list(&told["memoryFiles"], &file));
                }
                _ => add("other", tokens, vec![]),
            }
        }
        parts.sort_by_key(|p| -p.tokens);
        let used = parts.iter().map(|p| p.tokens).sum();
        (used > 0).then(|| Contents { used, size: told["rawMaxTokens"].as_i64().or(told["maxTokens"].as_i64()), parts })
    }
    fn seen(&self, said: &str, _log: &str) -> Seen {
        let mut seen = Seen::default();
        // The status is written over several lines.
        let status = said
            .find('{')
            .and_then(|at| serde_json::Deserializer::from_str(&said[at..]).into_iter::<Value>().next()?.ok())
            .unwrap_or_default();
        if let Some(signed_in) = status["loggedIn"].as_bool() {
            (seen.signed_in, seen.who) = (Some(signed_in), status["email"].as_str().map(str::to_owned));
        }
        for message in messages(said).filter(|m| m["type"] == "control_response" && m["response"]["request_id"] == "usage") {
            let limits = &message["response"]["response"]["rate_limits"];
            if !limits.is_object() {
                continue;
            }
            let kinds = [
                ("five_hour", "", 300),
                ("seven_day", "", 10080),
                ("seven_day_opus", "Opus", 10080),
                ("seven_day_sonnet", "Sonnet", 10080),
            ];
            let quota = |(name, group, minutes): (&str, &str, i64)| {
                let limit = &limits[name];
                Some(Quota {
                    group: group.into(),
                    models: vec![],
                    minutes,
                    left: 100.0 - limit["utilization"].as_f64()?,
                    resets_at: limit["resets_at"].as_str().and_then(time_of),
                })
            };
            let found: Vec<Quota> = kinds.into_iter().filter_map(quota).collect();
            seen.quotas = Some(found);
        }
        seen
    }
    fn update(&self) -> Option<&'static [&'static str]> {
        Some(&["update"])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_reads_the_account() {
        let said = r#"{
  "loggedIn": true,
  "email": "a@example.com"
}
{"type":"control_response","response":{"request_id":"usage","response":{"rate_limits":{"five_hour":{"utilization":6,"resets_at":"2026-12-25T00:00:00Z"},"seven_day":null}}}}"#;
        let seen = Claude.seen(said, "");
        assert!(seen.signed_in == Some(true) && seen.who.as_deref() == Some("a@example.com"));
        assert_eq!(
            seen.quotas.unwrap(),
            [Quota { group: String::new(), models: vec![], minutes: 300, left: 94.0, resets_at: Some(1_798_156_800_000) }]
        );
        // Empty rate_limits object clears stale quotas instead of preserving old values.
        let cleared = r#"{"type":"control_response","response":{"request_id":"usage","response":{"rate_limits":{"five_hour":null,"seven_day":null}}}}"#;
        assert_eq!(Claude.seen(cleared, "").quotas, Some(vec![]));
        assert_eq!(Claude.seen("Not found", ""), Seen::default());
        for (page, fine) in
            [("https://claude.ai/oauth/authorize?x=1", true), ("https://claude.ai.example.com/", false), ("https://notclaude.ai/", false)]
        {
            assert_eq!(Claude.sign_in_page(&Url::parse(page).unwrap()).is_some(), fine, "{page}");
        }
    }

    #[test]
    fn it_finds_what_it_remembered() {
        let own = std::env::temp_dir().join(format!("fan-claude-{}", crate::setup::random_hex(4).unwrap()));
        let project = own.join("projects/E--work-shop");
        fs::create_dir_all(project.join("memory")).unwrap();
        fs::create_dir_all(own.join("projects/E--empty/memory")).unwrap();
        fs::write(own.join("CLAUDE.md"), "用中文").unwrap();
        fs::write(project.join("memory/MEMORY.md"), "- [a](a.md)").unwrap();
        fs::write(project.join("memory/a.md"), "端口 8080").unwrap();
        fs::write(project.join("talk.jsonl"), "{\"type\":\"x\"}\n{\"cwd\":\"E:/work-shop\"}\n").unwrap();
        let mut found = remembered(&own);
        found.sort_by(|a, b| a.id.cmp(&b.id));
        let note = |file: PathBuf| vec![Note::of(&file).unwrap()];
        assert_eq!(
            found,
            [
                Remembered { id: String::new(), project: None, notes: note(own.join("CLAUDE.md")) },
                Remembered { id: "E--work-shop".into(), project: Some("E:/work-shop".into()), notes: note(project.join("memory/a.md")) },
            ]
        );
        fs::remove_dir_all(own).unwrap();
    }

    #[test]
    fn its_first_message_says_what_it_has() {
        let told = json!({"sessionId": "s", "message": {
            "type": "system", "subtype": "init",
            "tools": ["Read", "mcp__fan__panel_list", "mcp__fan-notes__search", "mcp__claude_ai_Mail__send"],
            "mcp_servers": [{"name": "fan", "status": "connected"}, {"name": "fan-notes", "status": "connected"}, {"name": "claude.ai Mail", "status": "needs-auth"}, {"name": "browser", "status": "failed"}],
            "skills": ["fan:code-review", "other:thing", "loop-no-folder"],
            "plugins": [{"name": "fan", "path": "x"}, {"name": "other", "path": "y"}],
        }});
        let found = Claude.inventory("_claude/sdkMessage", &told, Path::new("/nowhere")).unwrap();
        let have = |kind: &str, name: &str| {
            found.items.iter().find(|i| i.kind == kind && i.name == name).map(|i| (i.source, i.state, i.tools.join(",")))
        };
        assert_eq!(have("mcp", "fan"), Some((Source::Fan, ItemState::Ready, "panel_list".into())));
        assert_eq!(have("mcp", "notes"), Some((Source::Pack, ItemState::Ready, "search".into())));
        assert_eq!(have("app", "Mail"), Some((Source::Account, ItemState::Missing, "send".into())));
        assert_eq!(have("mcp", "browser"), Some((Source::Machine, ItemState::Failed, String::new())));
        assert_eq!(have("skill", "code-review").map(|i| i.0), Some(Source::Pack));
        assert_eq!(have("skill", "other:thing").map(|i| i.0), Some(Source::Machine));
        assert_eq!(have("skill", "loop-no-folder").map(|i| i.0), Some(Source::Builtin));
        assert_eq!((have("plugin", "fan"), have("tool", "Read").map(|i| i.0)), (None, Some(Source::Builtin)));
        assert!(Claude.inventory("_claude/sdkMessage", &json!({"message": {"subtype": "status"}}), Path::new("/")).is_none());

        let call = |name: &str| json!({"_meta": {"claudeCode": {"toolName": name}}, "rawInput": {"skill": "fan:code-review"}});
        assert_eq!(Claude.used(&call("mcp__fan__panel_list")).unwrap().own(), Some("panel_list"));
        let used = Claude.used(&call("mcp__fan-notes__search")).unwrap();
        assert_eq!((used.own(), used.pack, &*used.name, &*used.tool), (None, true, "notes", "search"));
        assert_eq!(Claude.used(&call("Skill")).map(|u| (u.name, u.pack)), Some(("code-review".into(), true)));
        assert_eq!(Claude.used(&call("Read")), None);
    }

    /// Rows of `used` make up the whole; what waits outside or is kept free does not count.
    #[test]
    fn the_context_is_told_in_parts() {
        let said = r#"{"type":"control_response","response":{"request_id":"hello","response":{}}}
{"type":"control_response","response":{"request_id":"context","response":{"rawMaxTokens":1000000,"categories":[
{"id":"system_prompt","tokens":3000,"kind":"used"},{"id":"system_tools","tokens":25000,"kind":"used"},{"id":"system_tools_deferred","tokens":20000,"kind":"deferred"},
{"id":"skills","tokens":700,"kind":"used"},{"id":"memory_files","tokens":50,"kind":"used"},{"id":"messages","tokens":10000,"kind":"used"},{"id":"free_space","tokens":9,"kind":"free"}],
"skills":{"skillFrontmatter":[{"name":"a","tokens":200},{"name":"b","tokens":500}]},"memoryFiles":[{"path":"C:\\\\x\\\\CLAUDE.md","tokens":50}],
"messageBreakdown":{"toolCallTokens":1000,"toolResultTokens":5000,"attachmentTokens":4000,"assistantMessageTokens":8000,"userMessageTokens":2000,"toolCallsByType":[{"name":"Read","callTokens":1000,"resultTokens":5000}]}}}}"#.replace(",\n", ",").replace("[\n", "[");
        let told = Claude.weighed(&said).unwrap();
        let parts: Vec<_> = told.parts.iter().map(|p| (&*p.kind, p.tokens)).collect();
        assert_eq!(
            parts,
            [("tools", 25_000), ("talk", 5_000), ("system", 3_000), ("results", 3_000), ("files", 2_000), ("skills", 700), ("notes", 50)]
        );
        assert!(told.used == 38_750 && told.size == Some(1_000_000) && told.parts[3].items[0].tokens == 3_000);
        assert!(told.parts[5].items[0].name == "b" && told.parts[6].items[0].name == "CLAUDE.md");
        assert_eq!(Claude.weighed("{}"), None);
    }

    /// With the real program and a conversation of yours, which must stay as it is: `FAN_TALK=<folder>|<id>`, run with `--ignored`.
    #[tokio::test]
    #[ignore = "needs the real program"]
    async fn the_real_program_tells_it() {
        let talk = std::env::var("FAN_TALK").unwrap();
        let (cwd, id) = talk.split_once('|').unwrap();
        let spec =
            fan_protocol::Spec { native_id: Some(id.into()), role: "你叫星河。".repeat(400), ..crate::session::nobody(&Claude, None) };
        let cwd = Path::new(cwd);
        let job = Job { spec: &spec, cwd, dirs: &[], temp: cwd, log: cwd, servers: &[], kit: None, api: None, account: None, room: None };
        let program = Claude.programs().into_iter().find(|p| p.is_file()).unwrap();
        let Question { args, talk } = Claude.weigh(&job).unwrap();
        let mut command = super::super::run(&Claude, &program, None);
        command.args(args).current_dir(cwd);
        let said = crate::accounts::talk(command, &talk).await.unwrap();
        println!("{} bytes", said.len());
        for part in Claude.weighed(&said).unwrap().parts {
            println!("{} {} {:?}", part.kind, part.tokens, part.items.iter().take(3).map(|i| i.tokens).collect::<Vec<_>>());
        }
    }
}
