//! Conversations that were begun on this computer without fan: which there are, and what was said in one. Reading one asks no
//! model anything.
use std::{path::Path, sync::Arc, time::Duration};

use fan_protocol::HostError;
use serde_json::{Value, json};

use crate::{
    acp::{Acp, Event},
    files::protected,
    git::fail,
    harness::{self, Adapter, Job},
    range::inside,
    runs::Host,
    session::{self, Trouble},
};

type Res = Result<Value, HostError>;

const ANSWER: Duration = Duration::from_secs(60);
const MOST: usize = 200;
/// Of a long conversation the end is shown.
const LETTERS: usize = 200_000;

fn failed(trouble: Trouble) -> HostError {
    fail(trouble.reason, "当前无法读取这台电脑上的会话", trouble.detail)
}

impl Host {
    async fn open_for_reading(&self, adapter: Box<dyn Adapter>, account: Option<&str>) -> Result<Reading, HostError> {
        let id = adapter.id();
        let harness::Place::At(program) = self.locate(&*adapter) else { return Err(fail("not_found", "电脑上未安装", id)) };
        let folder = self.furnished(&*adapter, account).map_err(|e| fail("not_found", e, ""))?;
        let place = self.setup.data.join("probe").join(adapter.id());
        std::fs::create_dir_all(&place).map_err(|e| fail("host_failed", "电脑端出错", e.to_string()))?;
        let spec = session::nobody(&*adapter, account.map(str::to_owned));
        let job = Job {
            spec: &spec,
            cwd: &place,
            dirs: &[],
            temp: &place,
            log: &place.join("harness.log"),
            servers: &[],
            kit: None,
            api: None,
            account: folder.as_deref(),
            room: None,
        };
        let (acp, events, info) = session::greet(&*adapter, &program, &job).await.map_err(failed)?;
        let base = session::opening(&*adapter, &job);
        Ok(Reading { adapter, acp, events, info, base })
    }

    pub async fn list_history(self: &Arc<Self>, harness: &str, account: Option<&str>) -> Res {
        let gate = self.gate(harness);
        let _in_use = gate.read().await;
        let adapter = known(harness)?;
        // The app belongs to the computer, not to one of the accounts fan keeps.
        let app = adapter.app().filter(|_| account.is_none_or(str::is_empty));
        let (mut found, primary_err) = match self.listed(adapter, account, false).await {
            Ok(list) => (list, None),
            Err(why) => (Vec::new(), Some(why)),
        };
        if let Some(app) = app {
            match self.listed(app, None, true).await {
                Ok(more) => found.extend(more),
                Err(why) => {
                    if let Some(err) = primary_err {
                        return Err(err);
                    }
                    tracing::warn!("conversations of the app of {harness}: {} {}", why.code, why.detail.unwrap_or_default());
                }
            }
        } else if let Some(err) = primary_err {
            return Err(err);
        }
        found.sort_by(|a, b| b["updated_at"].as_str().cmp(&a["updated_at"].as_str()));
        found.truncate(MOST);
        Ok(json!({"sessions": found}))
    }

    /// Those of the app are `foreign`: they can be read, but the program does not go on with them.
    async fn listed(&self, adapter: Box<dyn Adapter>, account: Option<&str>, foreign: bool) -> Result<Vec<Value>, HostError> {
        let Reading { adapter, acp, .. } = self.open_for_reading(adapter, account).await?;
        let (mut found, mut cursor) = (Vec::new(), Value::Null);
        while found.len() < MOST {
            let ask = if cursor.is_null() { json!({}) } else { json!({"cursor": cursor}) };
            let mut page = acp.request("session/list", ask, ANSWER).await.map_err(|e| failed(Trouble::from(&*adapter, e)))?;
            let sessions = page["sessions"].as_array_mut().map(std::mem::take).unwrap_or_default();
            let ours = |s: &Value| s["cwd"].as_str().is_none_or(|c| inside(Path::new(c), &self.setup.data, &self.setup.data));
            // Those fan began are in the chats already. One of the app that is about no folder is said to be where we ask from.
            found.extend(sessions.into_iter().filter(|s| foreign || !ours(s)).map(|s| {
                if foreign {
                    let directory = if ours(&s) { json!("") } else { s["cwd"].clone() };
                    return json!({"id": s["sessionId"], "title": s["title"], "directory": directory, "updated_at": s["updatedAt"], "refused": null, "foreign": true});
                }
                let cwd = Path::new(s["cwd"].as_str().unwrap_or_default());
                let refused = if cwd.is_dir() { protected(cwd, &self.setup.data) } else { Some("该文件夹已不存在") };
                json!({"id": s["sessionId"], "title": s["title"], "directory": s["cwd"], "updated_at": s["updatedAt"], "refused": refused})
            }));
            cursor = page["nextCursor"].take();
            if !cursor.is_string() {
                break;
            }
        }
        Ok(found)
    }

    pub async fn read_history(self: &Arc<Self>, harness: &str, account: Option<&str>, old: &Old) -> Res {
        let gate = self.gate(harness);
        let _in_use = gate.read().await;
        let adapter = known(harness)?;
        let (adapter, account) = if old.foreign {
            (adapter.app().ok_or_else(|| fail("not_found", "这台电脑上找不到该会话", harness))?, None)
        } else {
            (adapter, account)
        };
        let Reading { adapter, acp, mut events, info, mut base } = self.open_for_reading(adapter, account).await?;
        if info["agentCapabilities"]["loadSession"] != true {
            return Err(fail("unreadable", "该程序不支持读取历史内容，但可继续聊", ""));
        }
        base["sessionId"] = json!(old.id);
        // One that is about no folder is read from where we are.
        if !old.directory.is_empty() {
            base["cwd"] = json!(old.directory);
        }
        acp.request("session/load", base, ANSWER).await.map_err(|e| failed(Trouble::from(&*adapter, e)))?;
        let mut said: Vec<(&str, String)> = Vec::new();
        while let Ok(event) = events.try_recv() {
            let Event::Update(update) = event else { continue };
            let u = &update["update"];
            // What a sub-agent said belongs to its step.
            if adapter.parent(u).is_some() {
                continue;
            }
            let who = match u["sessionUpdate"].as_str().unwrap_or_default() {
                "user_message_chunk" => "user",
                "agent_message_chunk" => "bot",
                "tool_call" => {
                    said.push(("step", String::new())); // what is said after a step is a paragraph of its own
                    continue;
                }
                _ => continue,
            };
            let words = u["content"]["text"].as_str().unwrap_or_default();
            match said.last_mut() {
                Some((last, text)) if *last == who => text.push_str(words),
                _ => said.push((who, words.to_owned())),
            }
        }
        said.retain(|(who, text)| *who != "step" && !text.trim().is_empty());
        let (mut letters, all) = (0, said.len());
        let mut items: Vec<Value> = Vec::new();
        for (who, text) in said.iter().rev().take(MOST) {
            let trimmed = text.trim();
            if letters + trimmed.len() > LETTERS {
                if items.is_empty() {
                    let at = trimmed.floor_char_boundary(LETTERS);
                    items.push(json!({"who": who, "text": &trimmed[..at]}));
                }
                break;
            }
            letters += trimmed.len();
            items.push(json!({"who": who, "text": trimmed}));
        }
        items.reverse();
        let cut = items.len() < all || (all > 0 && items[0]["text"].as_str().map_or(0, str::len) < said[all - items.len()].1.trim().len());
        Ok(json!({"cut": cut, "items": items}))
    }
}

fn known(harness: &str) -> Result<Box<dyn Adapter>, HostError> {
    harness::by_id(harness).ok_or_else(|| fail("not_found", "电脑上未安装", harness))
}

/// One conversation: its number, its folder, and whether it is one of the app.
#[derive(serde::Deserialize)]
pub struct Old {
    id: String,
    directory: String,
    #[serde(default)]
    foreign: bool,
}

struct Reading {
    adapter: Box<dyn Adapter>,
    acp: Acp,
    events: tokio::sync::mpsc::UnboundedReceiver<Event>,
    info: Value,
    base: Value,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{journal::Journal, setup::Setup};

    /// In a home folder that is a copy: USERPROFILE names it, FAN_TRIAL an empty folder and the Harness, as `folder|harness`.
    #[tokio::test]
    #[ignore = "needs the real program"]
    async fn the_real_program_reads_those_of_its_app() {
        let trial = std::env::var("FAN_TRIAL").unwrap();
        let (data, harness) = trial.split_once('|').unwrap();
        let setup = Setup { server: "http://127.0.0.1:1".into(), name: "x".into(), data: data.into() };
        let host = Arc::new(Host::new(setup, Journal::open(Path::new(data)).unwrap(), String::new()).unwrap());
        let all = host.list_history(harness, None).await.unwrap();
        let foreign: Vec<_> = all["sessions"].as_array().unwrap().iter().filter(|s| s["foreign"] == true).collect();
        assert!(!foreign.is_empty());
        for s in foreign {
            let read = host.read_history(harness, None, &serde_json::from_value(s.clone()).unwrap()).await.unwrap();
            println!("{} in {:?}: {} parts", s["id"], s["directory"], read["items"].as_array().unwrap().len());
            assert_ne!(read["items"], json!([]));
        }
    }
}
