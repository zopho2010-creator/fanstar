//! Antigravity speaks the Agent Client Protocol by itself.
use std::path::{Path, PathBuf};

use fan_protocol::{ApiAccess, Permission, Quota};
use reqwest::Url;
use serde_json::{Value, json};

use super::{
    Adapter, Home, Job, Login, Places, Question, Seen, Shelf, Steer, Used, custom::own_tool, exe, folder, messages, places, time_of,
};
use crate::{
    accounts::links,
    room::Provider,
    setup::{credential, home},
};

pub struct Antigravity {
    /// Its desktop app keeps conversations of its own. The program lists and opens them only when told to work with that data.
    app: bool,
}
pub const CLI: Antigravity = Antigravity { app: false };
const APP: &str = "antigravity";
const TOKEN: &str = ".gemini/antigravity-cli/antigravity-oauth-token";
/// In a room it is this agent of its own kind: with files, and without commands.
const AGENT: &str = "fan-room";

impl Adapter for Antigravity {
    fn id(&self) -> &str {
        "antigravity"
    }
    fn name(&self) -> &str {
        "Antigravity"
    }
    fn programs(&self) -> Vec<PathBuf> {
        places(vec![folder("LOCALAPPDATA").join("agy/bin").join(exe("agy"))], &exe("agy"))
    }
    fn command(&self, program: &Path, job: &Job) -> (PathBuf, Vec<String>) {
        // Its own log file: without one it links its newest log at every start, which can hold up the whole computer.
        let log = job.room.map_or_else(|| job.log.to_owned(), |room| room.inside.home.join("harness.log"));
        let mut args = vec!["acp".into(), "--log-file".into(), log.to_string_lossy().into()];
        if let Some(room) = job.room {
            args.extend(["--cloud_code_endpoint".into(), format!("{}/model", room.address)]);
            args.extend(["--agent".into(), AGENT.into()]);
        }
        if self.app {
            args.extend(["--app-data-dir".into(), APP.into()]);
        }
        if job.limited() {
            args.push("--include-default-customizations=false".into());
        } else if job.spec.permission == Permission::Full {
            args.push("--dangerously-skip-permissions".into());
        }
        (program.to_owned(), args)
    }
    fn env(&self, _program: &Path, job: &Job) -> Vec<(&'static str, String)> {
        // It may always read the folder for temporary files, so limited work gets one of its own.
        if job.room.is_some() {
            return vec![("AGY_CLI_FORCE_FILE_TOKEN_STORAGE", "1".into()), ("AGY_CLI_DISABLE_AUTO_UPDATE", "1".into())];
        }
        let temp = job.temp.to_string_lossy().to_string();
        if job.limited() { vec![("TEMP", temp.clone()), ("TMP", temp.clone()), ("TMPDIR", temp)] } else { vec![] }
    }
    /// All tools of servers are called through one of its own, which says whose they are.
    fn used(&self, call: &Value) -> Option<Used> {
        if let Some(own) = call["name"].as_str().filter(|name| name.starts_with("mcp_")).and_then(own_tool) {
            return Some(own); // in a room it has them as tools of their own
        }
        let input = &call["rawInput"];
        let (server, tool) = (input["ServerName"].as_str()?, input["ToolName"].as_str()?);
        (call["name"] == "call_mcp_tool").then(|| Used::server(server, tool))
    }
    fn hides(&self) -> &'static [&'static str] {
        &["ANTIGRAVITY", "AGY", "GEMINI", "GOOGLE_"]
    }
    fn mode(&self, permission: Permission, limited: bool) -> Option<&str> {
        Some(match permission {
            Permission::Read => "plan",
            Permission::Edits if !limited => "accept-edits",
            _ => "default", // full access is an argument at the start
        })
    }
    fn opening(&self, job: &Job) -> Value {
        json!({"_meta": {"antigravity": {"systemPrompt": {"append": job.spec.role}}}})
    }
    /// It finds them in every folder it works with. It does not tell what it has.
    fn shelf(&self) -> Shelf {
        Shelf { skills: ".agents/skills", files: &[] }
    }
    fn places(&self) -> Places {
        let own = home().join(".gemini/config");
        let plugins = std::fs::read_dir(own.join("plugins")).into_iter().flatten().flatten().map(|p| p.path().join("skills"));
        Places { skills: [own.join("skills")].into_iter().chain(plugins).collect(), servers: vec![own.join("mcp_config.json")] }
    }
    fn app(&self) -> Option<Box<dyn Adapter>> {
        let there = !self.app && home().join(".gemini").join(APP).join("conversations").is_dir();
        there.then(|| Box::new(Self { app: true }) as Box<dyn Adapter>)
    }
    fn words(&self) -> &'static [&'static str] {
        &["browser_subagent", "task_boundary", "notify_user"]
    }
    fn parts(&self, program: &Path) -> Option<Vec<PathBuf>> {
        (!self.app).then(|| vec![program.to_owned()])
    }
    fn belongings(&self, job: &Job, _address: &str) -> Vec<(&'static str, String)> {
        // It only has to believe that it is signed in: the door puts the real login in the place of this one.
        let token = json!({"access_token": "fan", "token_type": "Bearer", "refresh_token": "fan", "expiry": "2099-01-01T00:00:00Z"});
        let agent = format!(
            "---\nname: {AGENT}\ndescription: Works in a room of fan.\nmainAgent: true\nsubagent: false\nmcpServers:\n  - name: fan\ntools: [read_file, write_file, edit_file]\n---\n\
             You help the people of a chat.\n"
        );
        // What kind of account it is goes along: the service has several, and asks which one.
        let real = kept(job.account);
        let login = json!({"token": token, "auth_method": real["auth_method"], "unified": real["unified"]});
        // If it ever does not take that agent, it quietly works as its usual one, which has commands.
        let rules = json!({"permissions": {"deny": ["command(*)"]}});
        vec![
            (TOKEN, login.to_string()),
            (".gemini/config/agents/fan-room.md", agent),
            (".gemini/antigravity-cli/settings.json", rules.to_string()),
        ]
    }
    fn provider(&self, _api: Option<&ApiAccess>, account: Option<&Path>) -> Result<Provider, String> {
        let kept = kept(account);
        let token = kept["token"]["access_token"].as_str().ok_or("未登录")?;
        Ok(Provider {
            base: "https://daily-cloudcode-pa.googleapis.com".into(),
            paths: &[
                "/v1internal:loadCodeAssist",
                "/v1internal:listExperiments",
                "/v1internal:fetchAdminControls",
                "/v1internal:fetchAvailableModels",
                "/v1internal:streamGenerateContent",
            ],
            headers: vec![("authorization", format!("Bearer {token}"))],
        })
    }
    fn steer(&self) -> Steer {
        Steer::Prompt
    }
    fn ranges(&self) -> bool {
        true
    }
    fn reason(&self, error: &str) -> Option<&'static str> {
        let error = error.to_lowercase();
        if error.contains("exceeds the maximum number of tokens") {
            return Some("context_full");
        }
        if ["resource_exhausted", "quota", "429"].iter().any(|t| error.contains(t)) {
            return Some("quota");
        }
        ["unauthenticated", "not logged in", "sign in", "login"].iter().any(|t| error.contains(t)).then_some("not_signed_in")
    }

    fn account(&self, account: &Path) -> Option<Home> {
        let real = home().join(".gemini");
        let both = |name: &&str| (real.join(name), account.join(".gemini").join(name));
        let shared =
            ["config", "antigravity-cli/conversations", "antigravity-cli/brain", "antigravity-cli/implicit", "antigravity-cli/annotations"];
        Some(Home {
            env: vec![
                (if cfg!(windows) { "USERPROFILE" } else { "HOME" }, account.to_string_lossy().into()),
                // The keychain of the computer has room for one login only.
                ("AGY_CLI_FORCE_FILE_TOKEN_STORAGE", "1".into()),
            ],
            links: shared.iter().map(both).collect(),
            copies: vec![],
            folders: ["AppData/Local", "AppData/Roaming", ".gemini/antigravity-cli"].iter().map(|f| account.join(f)).collect(),
        })
    }
    fn login(&self, account: Option<&Path>) -> Option<Login> {
        // Without other programs in reach it opens no browser on this computer: the owner may be somewhere else.
        let nowhere = account.map(|a| ("PATH", a.to_string_lossy().into()));
        Some(Login {
            args: vec!["acp", "--login"],
            env: nowhere.into_iter().map(|(name, value)| (name.into(), value)).collect(),
            paste: true,
            code: false,
        })
    }
    fn sign_in_page(&self, url: &Url) -> Option<Url> {
        if url.host_str() != Some("accounts.google.com") {
            return None;
        }
        // Otherwise it takes whoever is signed in to the browser without asking.
        let mut page = url.clone();
        let others: Vec<(String, String)> =
            url.query_pairs().filter(|(name, _)| name != "prompt").map(|(k, v)| (k.into(), v.into())).collect();
        page.query_pairs_mut().clear().extend_pairs(others).append_pair("prompt", "select_account consent");
        Some(page)
    }
    fn questions(&self, log: &Path) -> Vec<Question> {
        let args = [
            "--log-file".into(),
            log.to_string_lossy().into_owned(),
            "-p".into(),
            "/usage".into(),
            "--output-format".into(),
            "json".into(),
        ];
        vec![Question { args: args.into(), talk: vec![] }]
    }
    fn seen(&self, said: &str, log: &str) -> Seen {
        let mut seen = Seen::default();
        let usage = messages(said).find(|m| m["command"]["name"] == "usage");
        if let Some(usage) = &usage {
            let groups = usage["command"]["data"]["groups"].as_array().into_iter().flatten();
            // Models of different makers have quotas of their own.
            let found: Vec<Quota> =
                groups.flat_map(|g| g["buckets"].as_array().into_iter().flatten().filter_map(move |b| quota(&g["name"], b))).collect();
            (seen.signed_in, seen.quotas) = (Some(true), (!found.is_empty()).then_some(found));
        }
        let all = format!("{said}\n{log}");
        let who = all.lines().rev().find_map(|l| l.split_once("applyAuthResult: email=").map(|(_, rest)| rest));
        seen.who = who.and_then(|w| w.split([',', ' ', '"']).next()).filter(|w| w.contains('@')).map(str::to_owned);
        let low = all.to_lowercase();
        if usage.is_none()
            && ["not signed in", "not logged in", "please sign in", "authentication required", "login required"]
                .iter()
                .any(|t| low.contains(t))
        {
            seen.signed_in = Some(false);
        }
        if ["eligibility check failed", "not eligible for antigravity", "verify your account"].iter().any(|t| low.contains(t)) {
            seen.note = Some("提供方要求先确认这个账户".into());
            let page = |url: &Url| matches!(url.host_str(), Some("accounts.google.com" | "myaccount.google.com"));
            seen.link = links(&all).into_iter().find(page).map(Into::into);
        }
        seen
    }
    fn update(&self) -> Option<&'static [&'static str]> {
        Some(&["update"])
    }
}

/// The login of an account, or of the computer.
fn kept(account: Option<&Path>) -> Value {
    let kept = match account {
        Some(account) => std::fs::read(account.join(TOKEN)).ok(),
        None => credential("gemini:antigravity-unified").or_else(|| std::fs::read(home().join(TOKEN)).ok()),
    };
    kept.and_then(|k| serde_json::from_slice(&k).ok()).unwrap_or_default()
}

/// The models that share a quota, as people are told. The names of its makers stay in it, by them the models are found.
fn pool(name: &str) -> String {
    match name.to_lowercase().as_str() {
        "gemini models" => "Gemini",
        "claude/gpt" | "claude / gpt" | "claude and gpt models" => "Claude 与 GPT",
        _ => name,
    }
    .into()
}

fn quota(group: &Value, bucket: &Value) -> Option<Quota> {
    let minutes = match bucket["window"].as_str()? {
        "5h" => 300,
        "weekly" => 10080,
        _ => 0,
    };
    let left = bucket["remaining_fraction"].as_f64()? * 100.0;
    Some(Quota {
        group: pool(group.as_str().unwrap_or_default().trim()),
        models: vec![],
        minutes,
        left,
        resets_at: bucket["reset_time"].as_str().and_then(time_of),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// As 1.6.4 asked on 2026-12-28.
    #[test]
    fn it_says_which_server_a_tool_belongs_to() {
        let call = |name: &str, server: &str| {
            let input = json!({"Arguments": {"text": "x"}, "ServerName": server, "ToolName": "memory_save"});
            json!({"toolCallId": "call_1", "name": name, "kind": "execute", "title": "MCP Tool memory_save", "rawInput": input})
        };
        assert_eq!(CLI.used(&call("call_mcp_tool", "fan")).unwrap().own(), Some("memory_save"));
        let used = CLI.used(&call("call_mcp_tool", "fan-notes")).unwrap();
        assert_eq!((used.own(), used.pack, &*used.name, &*used.tool), (None, true, "notes", "memory_save"));
        assert_eq!(CLI.used(&call("call_mcp_tool", "other")).unwrap().own(), None);
        // A command that only looks like one is asked about like any other.
        assert_eq!(CLI.used(&call("run_command", "fan")), None);
        assert_eq!(CLI.used(&json!({"name": "call_mcp_tool", "title": "MCP Tool memory_save"})), None);
    }

    /// As 1.6.6 did in a room on 2026-12-31.
    #[test]
    fn in_a_room_it_calls_the_tools_by_their_names() {
        assert_eq!(CLI.used(&json!({"name": "mcp_fan_memory_save", "kind": "other"})).unwrap().own(), Some("memory_save"));
        assert_eq!(CLI.used(&json!({"name": "mcp_fan_files_delete"})), None);
        assert_eq!(CLI.used(&json!({"name": "run_command", "title": "mcp_fan_memory_save"})), None);
    }

    #[test]
    fn it_reads_the_account() {
        let said = r#"{"command":{"name":"usage","data":{"groups":[{"name":"Gemini Models","buckets":[{"window":"5h","remaining_fraction":0.5,"reset_time":"2026-12-25T00:00:00Z"}]},{"name":"Claude/GPT","buckets":[{"window":"weekly","remaining_fraction":1}]}]}}}"#;
        let seen = CLI.seen(said, "I0101 applyAuthResult: email=a@example.com, tier=x");
        assert!(seen.signed_in == Some(true) && seen.who.as_deref() == Some("a@example.com"));
        let quotas = seen.quotas.unwrap();
        assert!(
            quotas[0].group == "Gemini"
                && (quotas[0].left - 50.0).abs() < 0.01
                && quotas[1].group == "Claude 与 GPT"
                && quotas[1].minutes == 10080
        );
        assert_eq!(CLI.seen("Error: not signed in", "").signed_in, Some(false));
        let seen = CLI.seen("", "Eligibility check failed: visit https://accounts.google.com/verify?x=1.");
        assert!(seen.link.unwrap().starts_with("https://accounts.google.com/verify"));
    }
}
