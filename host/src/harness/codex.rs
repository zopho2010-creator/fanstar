//! Codex through `codex-acp`, which runs in Node and drives the Codex that is installed on this computer.
use std::path::{Path, PathBuf};

use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use fan_protocol::{ApiAccess, Permission, Quota, StepStatus};
use reqwest::Url;
use serde_json::{Value, json};

use super::{
    Adapter, Home, Job, Login, Note, Places, Question, Remembered, Seen, Steer, Used, code_in, exe, installed, lacks_translator, messages,
    numbers, places, status, translate, translator, versions,
};
use crate::{room::Provider, setup::home};

pub struct Codex;

const TRANSLATOR: &str = "codex-acp";

/// npm keeps the program itself in a package for each kind of computer.
fn packed() -> Option<(&'static str, &'static str)> {
    Some(match (std::env::consts::OS, std::env::consts::ARCH) {
        ("windows", "x86_64") => ("codex-win32-x64", "x86_64-pc-windows-msvc"),
        ("windows", "aarch64") => ("codex-win32-arm64", "aarch64-pc-windows-msvc"),
        ("linux", "x86_64") => ("codex-linux-x64", "x86_64-unknown-linux-musl"),
        ("linux", "aarch64") => ("codex-linux-arm64", "aarch64-unknown-linux-musl"),
        _ => return None,
    })
}

/// The login of an account, or that of the computer.
fn kept(account: Option<&Path>) -> Value {
    let folder = account.map_or_else(|| home().join(".codex"), Path::to_owned);
    std::fs::read(folder.join("auth.json")).ok().and_then(|d| serde_json::from_slice(&d).ok()).unwrap_or_default()
}
/// Which models it offers depends on what was subscribed to.
fn plan(account: Option<&Path>) -> String {
    let kept = kept(account);
    let told = kept["tokens"]["id_token"].as_str().and_then(|t| t.split('.').nth(1)).unwrap_or_default();
    let told: Value = URL_SAFE_NO_PAD.decode(told).ok().and_then(|d| serde_json::from_slice(&d).ok()).unwrap_or_default();
    told[ABOUT]["chatgpt_plan_type"].as_str().unwrap_or("plus").to_owned()
}
const ABOUT: &str = "https://api.openai.com/auth";
/// A login that opens nothing: with it Codex works as somebody who is signed in, and the door puts the real one in its place.
fn stand_in(plan: &str) -> String {
    let part = |value: Value| URL_SAFE_NO_PAD.encode(value.to_string());
    let about = json!({"exp": 4_102_444_800_i64, "email": "room@fan.invalid", ABOUT: {"chatgpt_account_id": "fan", "chatgpt_user_id": "fan", "chatgpt_plan_type": plan}});
    let token = format!("{}.{}.fan", part(json!({"alg": "none", "typ": "JWT"})), part(about));
    let tokens = json!({"id_token": token, "access_token": token, "refresh_token": "fan", "account_id": "fan"});
    json!({"auth_mode": "chatgpt", "OPENAI_API_KEY": null, "tokens": tokens, "last_refresh": "2099-01-01T00:00:00Z"}).to_string()
}

/// What it wrote into `memories` (or `memories_v2`, whichever is newer). `MEMORY.md` has a part for each subject, which says
/// the folder it is about; `memory_summary.md` begins with what holds everywhere and ends with a list of the other file.
fn remembered(own: &Path) -> Vec<Remembered> {
    let books = ["memories", "memories_v2"].map(|f| own.join(f)).into_iter();
    let books = books.filter_map(|b| Some((Note::of(&b.join("memory_summary.md"))?, b))).max_by_key(|(summary, _)| summary.at);
    let mut out: Vec<Remembered> = vec![];
    let mut add = |project: Option<PathBuf>, note: Note| {
        let id = project.as_ref().map_or_else(String::new, |p| p.to_string_lossy().into());
        match out.iter_mut().find(|r| r.id == id) {
            Some(there) => there.notes.push(note),
            None => out.push(Remembered { id, project, notes: vec![note] }),
        }
    };
    if let Some(rules) = Note::of(&own.join("AGENTS.md")) {
        add(None, rules);
    }
    let Some((summary, book)) = books else { return out };
    let general = summary.text.split("\n## What's in Memory").next().unwrap_or_default().trim();
    if general.contains("\n- ") {
        add(None, Note { text: general.to_owned(), ..summary });
    }
    if let Some(all) = Note::of(&book.join("MEMORY.md")) {
        for part in format!("\n{}", all.text).split("\n# Task Group: ").skip(1) {
            add(folder_of(part), Note { text: without_lists(part), at: all.at });
        }
    }
    out
}
/// `applies_to: cwd=E:\shop and E:\other; reuse_rule=…`: the first one.
fn folder_of(part: &str) -> Option<PathBuf> {
    let told = part.lines().find_map(|l| l.strip_prefix("applies_to:"))?.split(';').find_map(|p| p.trim().strip_prefix("cwd="))?;
    let whole = |p: &str| p.starts_with(['/', '~', '\\']) || p.get(1..3).is_some_and(|c| c == ":\\" || c == ":/");
    let first = told.find(" and ").filter(|at| whole(&told[at + 5..])).map_or(told, |at| &told[..at]).trim();
    whole(first).then(|| first.strip_prefix(r"\\?\").unwrap_or(first).into())
}
/// Without what only helps it to look something up in its own files.
fn without_lists(part: &str) -> String {
    let mut listed = false;
    let keeps = |line: &&str| {
        if line.starts_with('#') {
            listed = ["### rollout_summary_files", "### keywords"].contains(&line.trim());
        }
        !listed
    };
    part.lines().filter(keeps).collect::<Vec<_>>().join("\n").trim().to_owned()
}

impl Adapter for Codex {
    fn id(&self) -> &str {
        "codex"
    }
    fn name(&self) -> &str {
        "Codex"
    }
    fn programs(&self) -> Vec<PathBuf> {
        let name = exe("codex");
        let mut known = Vec::new();
        if let Some((package, target)) = packed() {
            let file = format!("{package}/vendor/{target}/bin/{name}");
            known.extend(installed(&format!("@openai/codex/node_modules/@openai/{file}")));
            known.extend(installed(&format!("@openai/{file}")));
        }
        let mut all = places(known, &name);
        for extension in versions(&home().join(".vscode/extensions"), "openai.chatgpt-", "bin") {
            all.extend(versions(&extension, "", &name));
        }
        all
    }
    fn lacks(&self, version: &str) -> Option<String> {
        if let Some(why) = lacks_translator(TRANSLATOR) {
            return Some(why);
        }
        // The translator says itself which versions it understands.
        let about: Value = serde_json::from_slice(&std::fs::read(translator(TRANSLATOR)?.join("package.json")).ok()?).ok()?;
        let least = about["minimumCodexVersion"].as_str()?;
        (!version.is_empty() && numbers(version) < numbers(least)).then(|| format!("版本过低，至少需要 {least}，请先更新"))
    }
    fn command(&self, _program: &Path, _job: &Job) -> (PathBuf, Vec<String>) {
        translate(TRANSLATOR)
    }
    fn env(&self, program: &Path, job: &Job) -> Vec<(&'static str, String)> {
        let mut env = vec![("CODEX_PATH", program.to_string_lossy().into())];
        if let Some(limit) = job.spec.context_limit {
            env.push(("CODEX_CONFIG", json!({"model_auto_compact_token_limit": limit}).to_string()));
        }
        if let Some(room) = job.room {
            env.push(("CODEX_HOME", room.inside.home.join("codex").to_string_lossy().into()));
            return env;
        }
        // Its sandbox may write to the folder for temporary files, so that is one of its own.
        env.extend(["TEMP", "TMP", "TMPDIR"].map(|name| (name, job.temp.to_string_lossy().into())));
        env
    }
    fn hides(&self) -> &'static [&'static str] {
        &["CODEX", "OPENAI", "INITIAL_AGENT_MODE"]
    }
    fn mode(&self, permission: Permission, limited: bool) -> Option<&str> {
        // Read only it asks before anything that changes something; this program then says no, or asks the owner.
        // Its mode `agent` is not used: there a model decides instead of the owner.
        Some(match permission {
            Permission::Edits if !limited => "workspace-write",
            Permission::Full if !limited => "agent-full-access",
            _ => "read-only",
        })
    }
    fn opening(&self, job: &Job) -> Value {
        let mut role = job.spec.role.clone();
        if job.room.is_some() {
            role += "\n这里不能运行命令。查看工作目录里的文件用 fan 的 folder_list、folder_read 和 folder_search。";
        }
        json!({"systemPrompt": {"mode": "append", "content": [{"type": "text", "text": role}]}})
    }
    fn used(&self, call: &Value) -> Option<Used> {
        let input = &call["rawInput"];
        if call["_meta"]["is_mcp_tool_call"] == true {
            Some(Used::server(input["server"].as_str()?, input["tool"].as_str()?))
        } else {
            None
        }
    }
    fn picture<'a>(&self, update: &'a Value) -> Option<&'a Value> {
        update["rawOutput"].get("revisedPrompt")?; // made, not looked at
        update["content"].as_array()?.iter().map(|c| &c["content"]).find(|c| c["type"] == "image")
    }
    fn compacting(&self, update: &Value) -> Option<StepStatus> {
        let said = update["content"]["text"].as_str().is_some_and(|t| t.starts_with("*Context compacted to fit"));
        match update["sessionUpdate"].as_str()? {
            "agent_message_chunk" => said.then_some(StepStatus::Done),
            "tool_call" | "tool_call_update" => (update["title"] == "Compact conversation").then(|| status(update)),
            _ => None,
        }
    }
    fn shortens(&self) -> bool {
        true
    }
    fn parts(&self, program: &Path) -> Option<Vec<PathBuf>> {
        // Beside it are the programs it searches with.
        let own = program.parent()?;
        Some(vec![if own.file_name().is_some_and(|n| n == "bin") { own.parent()?.to_owned() } else { program.to_owned() }])
    }
    fn belongings(&self, job: &Job, address: &str) -> Vec<(&'static str, String)> {
        let settings = format!(
            "model_provider = \"fan\"\nchatgpt_base_url = \"{address}/none\"\ncli_auth_credentials_store = \"file\"\n\
             check_for_update_on_startup = false\n[analytics]\nenabled = false\n[features]\napps = false\nshell_tool = false\nunified_exec = false\nplugins = false\n\
             browser_use = false\nin_app_browser = false\ncomputer_use = false\nmulti_agent = false\nhooks = false\n[model_providers.fan]\nname = \"OpenAI\"\nbase_url = \"{address}/model\"\nwire_api = \"responses\"\n\
             requires_openai_auth = true\nsupports_websockets = false\n"
        );
        vec![("codex/config.toml", settings), ("codex/auth.json", stand_in(&plan(job.account)))]
    }
    fn provider(&self, _api: Option<&ApiAccess>, account: Option<&Path>) -> Result<Provider, String> {
        let kept = kept(account);
        let paths = &["/responses", "/responses/compact", "/models"];
        if let Some(key) = kept["OPENAI_API_KEY"].as_str().filter(|_| kept["tokens"].is_null()) {
            let headers = vec![("authorization", format!("Bearer {key}"))];
            return Ok(Provider { base: "https://api.openai.com/v1".into(), paths, headers });
        }
        let word = |name: &str| kept["tokens"][name].as_str().ok_or("未登录");
        let headers =
            vec![("authorization", format!("Bearer {}", word("access_token")?)), ("chatgpt-account-id", word("account_id")?.into())];
        Ok(Provider { base: "https://chatgpt.com/backend-api/codex".into(), paths, headers })
    }
    fn looks_by_command(&self) -> bool {
        true
    }
    fn steer(&self) -> Steer {
        Steer::Extension
    }
    fn ranges(&self) -> bool {
        false // its sandbox lets it read every file without asking
    }
    fn reason(&self, error: &str) -> Option<&'static str> {
        let error = error.to_lowercase();
        if error.contains("ran out of room") {
            return Some("context_full");
        }
        if ["usage limit", "rate limit", "quota"].iter().any(|t| error.contains(t)) {
            return Some("quota");
        }
        ["not logged in", "401 unauthorized", "codex login", "authentication required"]
            .iter()
            .any(|t| error.contains(t))
            .then_some("not_signed_in")
    }

    fn places(&self) -> Places {
        let own = home().join(".codex");
        Places { skills: vec![own.join("skills"), home().join(".agents/skills")], servers: vec![own.join("config.toml")] }
    }

    fn remembered(&self) -> Vec<Remembered> {
        remembered(&home().join(".codex"))
    }

    /// They change how the whole conversation goes on, or go on by themselves after the answer.
    fn withholds(&self) -> &'static [&'static str] {
        &["plan", "goal", "rename", "skills"]
    }

    fn account(&self, account: &Path) -> Option<Home> {
        let own = home().join(".codex");
        let both = |name: &&str| (own.join(name), account.join(name));
        Some(Home {
            env: vec![("CODEX_HOME", account.to_string_lossy().into())],
            links: ["sessions", "archived_sessions", "skills", "prompts", "rules"].iter().map(both).collect(),
            copies: ["config.toml", "AGENTS.md"].iter().map(both).collect(),
            folders: vec![],
        })
    }
    fn login(&self, _home: Option<&Path>) -> Option<Login> {
        Some(Login { args: vec!["login", "--device-auth"], env: vec![], paste: false, code: true })
    }
    fn sign_in_page(&self, url: &Url) -> Option<Url> {
        (url.host_str() == Some("auth.openai.com") && url.path() == "/codex/device").then(|| url.clone())
    }
    fn code(&self, said: &str) -> Option<String> {
        code_in(said)
    }
    fn questions(&self, _log: &Path) -> Vec<Question> {
        let ask = |id: i64, method: &str, params: Value| json!({"id": id, "method": method, "params": params});
        let me = json!({"clientInfo": {"name": "fan-host", "title": "fan", "version": env!("CARGO_PKG_VERSION")}, "capabilities": null});
        vec![Question {
            args: vec!["app-server".into()],
            talk: vec![
                ask(1, "initialize", me),
                json!({"method": "initialized"}),
                ask(2, "account/read", json!({"refreshToken": false})),
                ask(3, "account/rateLimits/read", json!({})),
            ],
        }]
    }
    fn seen(&self, said: &str, _log: &str) -> Seen {
        let mut seen = Seen::default();
        for message in messages(said) {
            let result = &message["result"];
            if message["id"] == 2 && result.is_object() {
                seen.signed_in = Some(result["account"].is_object());
                seen.who = result["account"]["email"].as_str().map(str::to_owned);
            } else if message["id"] == 3 && result.is_object() {
                let many: Vec<Value> = result["rateLimitsByLimitId"].as_object().into_iter().flat_map(|m| m.values().cloned()).collect();
                let limits = if many.is_empty() { vec![result["rateLimits"].clone()] } else { many };
                let found: Vec<Quota> = limits.iter().flat_map(|l| [quota(l, "primary"), quota(l, "secondary")]).flatten().collect();
                seen.quotas = (!found.is_empty()).then_some(found);
            }
        }
        seen
    }
    fn update(&self) -> Option<&'static [&'static str]> {
        Some(&["update"])
    }
    fn package(&self) -> Option<&'static str> {
        Some("@openai/codex")
    }
}

fn quota(limit: &Value, window: &str) -> Option<Quota> {
    let w = &limit[window];
    Some(Quota {
        group: limit["limitName"].as_str().unwrap_or_default().into(),
        models: vec![],
        minutes: w["windowDurationMins"].as_i64().unwrap_or(0),
        left: 100.0 - w["usedPercent"].as_f64()?,
        resets_at: w["resetsAt"].as_i64().map(|s| s * 1000),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What is not in this list is not installed on any computer.
    #[test]
    fn every_translator_is_installed() {
        let list: Value = serde_json::from_str(include_str!("../../adapters/package.json")).unwrap();
        for name in [TRANSLATOR, super::super::claude::TRANSLATOR] {
            assert!(list["dependencies"][format!("@agentclientprotocol/{name}")].is_string(), "{name}");
        }
    }

    #[test]
    fn a_picture_it_made_is_told_from_one_it_saw() {
        let image = json!({"type": "content", "content": {"type": "image", "data": "eA==", "mimeType": "image/png"}});
        let made = json!({"toolCallId": "1", "content": [image], "rawOutput": {"status": "completed", "revisedPrompt": null}});
        assert_eq!(Codex.picture(&made).unwrap()["data"], "eA==");
        assert!(Codex.picture(&json!({"toolCallId": "2", "content": [image]})).is_none());
    }

    #[test]
    fn it_reads_the_account() {
        let said = r#"noise
{"id":2,"result":{"account":{"type":"chatgpt","email":"a@example.com","planType":"plus"}}}
{"id":3,"result":{"rateLimits":{"primary":{"usedPercent":25,"resetsAt":1798156800,"windowDurationMins":300},"secondary":null},"rateLimitsByLimitId":null}}"#;
        let seen = Codex.seen(said, "");
        assert!(seen.signed_in == Some(true) && seen.who.as_deref() == Some("a@example.com"));
        assert_eq!(
            seen.quotas.unwrap(),
            [Quota { group: String::new(), models: vec![], minutes: 300, left: 75.0, resets_at: Some(1_798_156_800_000) }]
        );
        assert_eq!(Codex.seen(r#"{"id":2,"result":{"account":null}}"#, "").signed_in, Some(false));
        assert_eq!(Codex.code("Enter this one-time code\n  ABCD-12345\n").as_deref(), Some("ABCD-12345"));
    }
    #[test]
    fn it_finds_what_it_remembered() {
        let own = std::env::temp_dir().join(format!("fan-codex-{}", crate::setup::random_hex(4).unwrap()));
        assert_eq!(remembered(&own), []);
        let book = own.join("memories");
        std::fs::create_dir_all(&book).unwrap();
        std::fs::write(own.join("AGENTS.md"), "").unwrap();
        std::fs::write(
            book.join("memory_summary.md"),
            "v1\n\n## User preferences\n- 先说结论\n\n## What's in Memory\n### E:\\shop\n- 目录\n",
        )
        .unwrap();
        let part = |title: &str, at: &str, text: &str| {
            format!(
                "# Task Group: {title}\nscope: 某事\n{at}\n\n## Task 1: 做\n\n### rollout_summary_files\n- a.md (thread_id=1)\n\n### keywords\n- 店\n\n## Reusable knowledge\n- {text}\n\n"
            )
        };
        let all = part("店铺", r"applies_to: cwd=\\?\E:\shop and E:\other; reuse_rule=看情况", "端口 8080")
            + &part("店铺二", r"applies_to: cwd=E:\shop; reuse_rule=看情况", "周五部署")
            + &part("别的", "applies_to: cwd=/home/me/salt and pepper; reuse_rule=x", "用 pnpm")
            + &part("没写", "applies_to: anywhere", "通用");
        std::fs::write(book.join("MEMORY.md"), all).unwrap();
        let found = remembered(&own);
        let seen: Vec<(&str, usize)> = found.iter().map(|r| (r.id.as_str(), r.notes.len())).collect();
        assert_eq!(seen, [("", 2), (r"E:\shop", 2), ("/home/me/salt and pepper", 1)]);
        let text = |n: usize, k: usize| found[n].notes[k].text.as_str();
        assert!(text(0, 0).contains("先说结论") && !text(0, 0).contains("目录"), "{}", text(0, 0));
        assert!(text(1, 0).starts_with("店铺\n") && text(1, 0).contains("端口 8080") && !text(1, 0).contains("thread_id"));
        assert!(!text(1, 0).contains("keywords") && text(0, 1).contains("通用"));
        std::fs::remove_dir_all(own).unwrap();
    }
    #[test]
    fn it_knows_our_tools() {
        let call =
            |server: &str| json!({"title": "x", "rawInput": {"server": server, "tool": "panel_list"}, "_meta": {"is_mcp_tool_call": true}});
        assert_eq!(Codex.used(&call("fan")).unwrap().own(), Some("panel_list"));
        assert_eq!(Codex.used(&call("other")).unwrap().own(), None);
        assert_eq!(Codex.used(&json!({"rawInput": {"server": "fan", "tool": "x"}})), None);
    }
}
