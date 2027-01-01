use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use fan_protocol::{
    Body, Command, Input, InputFile, Origin, Spec,
    kit::{Item, ItemState, Source},
};
use serde_json::json;

use crate::{
    git::{self, Branch},
    harness::{self, Adapter, Closed, Job, Used},
    kit,
    look::Look,
    range::Folders,
    room::{self, Room},
    runs::Host,
    session::{Live, Trouble},
    setup::sha256,
    tools::Tools,
    tree::Before,
};

use super::{Work, Workplace};

impl Work {
    pub(super) async fn start(
        &mut self,
        slot: &mut Option<Live>,
        out: &mut Option<Workplace>,
    ) -> Result<(Arc<dyn Adapter>, Vec<Input>), Trouble> {
        let host = self.host.clone();
        let spec = self.spec.clone();
        let adapter = harness::by_id(&spec.harness).ok_or_else(|| Trouble::new("harness_missing", &*spec.harness))?;
        let adapter: Arc<dyn Adapter> = adapter.into();
        self.adapter = Some(adapter.clone());
        let program = match host.locate(&*adapter) {
            harness::Place::At(program) => program,
            harness::Place::Incomplete(why) => return Err(Trouble::new("harness_missing", why)),
            harness::Place::Missing => return Err(Trouble::new("harness_missing", adapter.name())),
        };
        let account = host.furnished(&*adapter, spec.account.as_deref()).map_err(|e| Trouble::new("not_signed_in", e))?;

        let chosen = host.place(&spec.place)?;
        let mut place =
            Workplace { cwd: chosen.clone(), folders: None, own: Folders { write: vec![], read: vec![] }, branch: None, shared: false };
        let mut others = Vec::new();
        if let Some(shared) = &spec.shared {
            match git::fetch(&chosen, shared).await {
                Ok(found) => (others, place.shared) = (found, true),
                Err(error) => self.not_shared(&error),
            }
        }
        if let Some(tree) = &spec.worktree {
            match Branch::prepare(&chosen, tree, &host.setup.data, &others).await {
                Ok((branch, note)) => {
                    place.cwd = branch.folder.clone();
                    place.branch = Some(branch);
                    if let Some(note) = note {
                        self.add(Body::notice("branch", note));
                    }
                }
                // A folder without Git is simply used, and only where others may write into it too that has to be known.
                Err(error) if spec.alone && ["not_git", "no_git", "no_commit"].contains(&&*error.code) => {}
                Err(error) => {
                    let text = format!("{}，无法使用独立分支，将直接修改工作目录，与同时进行的其他工作可能互相覆盖", error.message);
                    self.add(Body::notice("no_branch", text));
                }
            }
        }
        if matches!(spec.place, fan_protocol::Place::Directory(_)) && !spec.talk && !spec.room {
            self.before = Before::look(&place.cwd).await;
        }
        let own = |kind: &str| host.setup.data.join(kind).join(&spec.session_id);
        let (files, temp) = (own("files"), own("temp"));
        for folder in [&files, &temp] {
            std::fs::create_dir_all(folder).map_err(|e| Trouble::new("host_failed", e.to_string()))?;
        }
        place.own = Folders { write: vec![files.clone()], read: vec![] };
        if let Some(range) = &spec.limits.range {
            let mut folders = Folders { write: vec![files.clone()], read: vec![] };
            for (from, to) in [(&range.write, &mut folders.write), (&range.read, &mut folders.read)] {
                for entry in from {
                    // In a branch the folder is the one of the branch.
                    to.push(if *entry == spec.place { place.cwd.clone() } else { host.place(entry)? });
                }
            }
            place.folders = Some(folders);
        }
        let mut dirs: Vec<PathBuf> = match &place.folders {
            Some(f) => f.write.iter().chain(&f.read).filter(|d| **d != place.cwd).cloned().collect(),
            None => vec![files.clone()],
        };
        let secrets = self.orders.borrow().secrets.clone();
        let mut given = kit::lay_out(&host, &*adapter, &spec.kit, &secrets, spec.permission).await;
        if spec.room {
            given.servers.clear();
            for item in given.items.iter_mut().filter(|i| i.kind == "mcp" && i.state == ItemState::Ready) {
                (item.state, item.note) = (ItemState::Refused, "群成员使用时不提供".into());
            }
        }
        dirs.extend(given.folder.clone());
        if let Some(folders) = &mut place.folders {
            folders.read.extend(given.folder.clone());
        }
        let (inputs, api) = (self.orders.borrow().inputs.clone(), self.orders.borrow().api.clone());
        fetch_all(&host, &files, &inputs).await?;
        if spec.api.is_some() && api.is_none() {
            return Err(Trouble::new("api_off", "")); // never with its own account instead
        }

        // The same program goes on if nothing it was started with has changed.
        let model = spec.model.as_ref().map(|m| if api.is_some() { m.clone() } else { String::new() });
        let same = Spec { native_id: None, shared: None, model, effort: spec.effort.as_ref().map(|_| String::new()), ..spec.clone() };
        let mut servers = vec![crate::tools::server(&host.setup, &host.secret, &spec.session_id, &place.cwd, &files)];
        servers.extend(given.servers);
        let key = json!([same, dirs, place.cwd, program, sha256(json!(servers).to_string().as_bytes())]).to_string();
        let mut job = Job {
            spec: &spec,
            cwd: &place.cwd,
            dirs: &dirs,
            temp: &temp,
            log: &temp.join("harness.log"),
            servers: &servers,
            kit: given.folder.as_deref(),
            api: api.as_ref(),
            account: account.as_deref(),
            room: None,
        };
        let limited = job.limited();
        // What it says by itself can only be heard where it is said, whatever was changed meanwhile.
        let speaks = inputs.iter().any(|i| i.background);
        let goes_on =
            |l: &Live| (l.key == key || speaks && !l.aloud.heard.is_empty()) && spec.native_id.as_ref().is_none_or(|id| *id == l.native_id);
        if !slot.as_ref().is_some_and(goes_on) {
            *slot = None;
            let room = if spec.room { Some(self.closed_in(&adapter, &program, &job, &files).await?) } else { None };
            // Outside of a room these would be reached by starting a program, or through the network.
            let inside =
                room.as_ref().map(|r| [json!({"type": "http", "name": "fan", "url": format!("{}/tools", r.address), "headers": []})]);
            if let (Some(room), Some(servers)) = (&room, &inside) {
                (job.room, job.servers) = (Some(Closed { inside: &room.inside, address: &room.address }), servers);
            }
            let mut live = Live::open(&*adapter, &program, &job, key).await?;
            live.room = room;
            live.aloud.sit(&self.host.board, &self.spec.session_id);
            if live.lost {
                self.add(Body::notice("context_lost", "无法恢复之前的上下文，本次已重新开始"));
            }
            *slot = Some(live);
            for item in given.items.iter().filter(|i| i.state == ItemState::Missing) {
                self.add(Body::notice("ability", format!("本次无法使用 {}：{}", item.name, item.note)));
            }
        }
        let live = slot.as_mut().ok_or_else(|| Trouble::new("host_failed", ""))?;
        live.prepare(&*adapter, &spec, limited).await?;
        self.items = given.items;
        if !live.http {
            let by_address = |i: &Item| spec.kit.servers.iter().any(|s| i.kind == "mcp" && s.name == i.name && !s.launch.url.is_empty());
            for item in self.items.iter_mut().filter(|i| i.state == ItemState::Ready).filter(|i| by_address(i)) {
                (item.state, item.note) = (ItemState::Failed, "该程序不支持通过网址连接的 MCP".into());
            }
        }
        self.take_stock(live, false);
        self.head.native_id = Some(live.native_id.clone());
        *out = Some(place);
        Ok((adapter, inputs))
    }

    /// Somebody else than the owner asked: it works in a room, with the folder of this chat to look at.
    async fn closed_in(&self, adapter: &Arc<dyn Adapter>, program: &Path, job: &Job<'_>, files: &Path) -> Result<Room, Trouble> {
        let host = self.host.clone();
        let failed = |why: String| Trouble::new("room_failed", why);
        let parts = adapter.parts(program).ok_or_else(|| failed(format!("{} 暂不支持", adapter.name())))?;
        let (asked, api, account) = (adapter.clone(), job.api.cloned(), job.account.map(Path::to_owned));
        let (harness, id) = (self.spec.harness.clone(), self.spec.account.clone().unwrap_or_default());
        let mut read = vec![job.cwd.to_owned()];
        read.extend(job.kit.map(Path::to_owned));
        let look = adapter.looks_by_command().then(|| Look { folders: read.iter().cloned().chain([files.to_owned()]).collect() });
        Room::open(room::Plan {
            id: self.spec.session_id.clone(),
            program: program.to_owned(),
            parts,
            home: host.setup.data.join("rooms").join(&self.spec.session_id),
            read,
            write: vec![files.to_owned()],
            data: host.setup.data.clone(),
            ask: Box::new(move || asked.provider(api.as_ref(), account.as_deref())),
            tools: Tools::closed(&host.setup, &host.secret, &self.spec.session_id, job.cwd, files, look).map_err(failed)?,
            renew: Box::new(move || {
                let (host, harness, id) = (host.clone(), harness.clone(), id.clone());
                Box::pin(async move { host.read_accounts(Some((&harness, &id))).await })
            }),
        })
        .await
        .map_err(failed)
    }

    /// Says what the Harness has, as soon as it has said so itself; `at_last` also that it never did.
    pub(super) fn take_stock(&mut self, live: &Live, at_last: bool) {
        if live.inventory.is_some() || (at_last && self.head.inventory.is_none()) {
            let mut inventory = kit::settle(&self.items, live.inventory.as_ref());
            let is_skill = |name: &str| inventory.items.iter().any(|i| i.kind == "skill" && i.name == name);
            let offers = live.offers.iter().map(|c| Command { skill: c.skill || is_skill(&c.name), ..c.clone() });
            inventory.commands = offers.collect();
            self.head.inventory = Some(inventory);
        }
    }
    /// Where the ability a step uses comes from. Without a report only those of the pack are known.
    pub(super) fn origin(&self, used: &Used) -> Option<Origin> {
        let origin = |kind: &str, name: &str, source| Origin { kind: kind.into(), name: name.into(), source };
        if used.own().is_some() {
            return None;
        }
        if used.pack {
            return Some(origin(used.kind, &used.name, Source::Pack));
        }
        // Names of tools have no spaces and dots, those of servers may.
        let bare = |name: &str| name.chars().filter(char::is_ascii_alphanumeric).collect::<String>().to_lowercase();
        let (name, kinds): (String, &[&str]) = (bare(&used.name), if used.kind == "skill" { &["skill"] } else { &["mcp", "app"] });
        let items = &self.head.inventory.as_ref()?.items;
        let found = items.iter().find(|i| {
            kinds.contains(&&*i.kind)
                && i.source != Source::Pack
                && (bare(&i.name) == name || (i.kind == "app" && name.ends_with(&bare(&i.name))))
        })?;
        Some(origin(&found.kind, &found.name, found.source))
    }

    // ---- the turn
}

/// A folder for each file, so two of one name do not meet, also within one message.
pub(super) fn at(files: &Path, file: &InputFile) -> PathBuf {
    let name: String = file.name.chars().map(|c| if c.is_control() || r#"\/:*?"<>|~"#.contains(c) { '_' } else { c }).collect();
    let name = name.trim_matches(['.', ' ']);
    files.join(&sha256(file.id.as_bytes())[..12]).join(if name.is_empty() { &file.id } else { name })
}
pub(super) async fn fetch_all(host: &Host, files: &Path, inputs: &[Input]) -> Result<(), Trouble> {
    for input in inputs {
        for file in &input.files {
            fetch(host, files, file).await?;
        }
    }
    Ok(())
}
async fn fetch(host: &Host, files: &Path, file: &InputFile) -> Result<(), Trouble> {
    let failed = |e: String| Trouble::new("files_failed", format!("{}：{e}", file.name));
    let path = at(files, file);
    if std::fs::read(&path).is_ok_and(|data| sha256(&data) == file.sha256) {
        return Ok(());
    }
    let request = host.http.get(host.setup.url(&format!("files/{}", file.id))).bearer_auth(&host.secret);
    let answer = request.send().await.and_then(reqwest::Response::error_for_status).map_err(|e| failed(e.without_url().to_string()))?;
    let data = answer.bytes().await.map_err(|e| failed(e.without_url().to_string()))?;
    if sha256(&data) != file.sha256 {
        return Err(failed("内容不完整".into()));
    }
    let write = || {
        std::fs::create_dir_all(path.parent().unwrap_or(files))?;
        std::fs::write(&path, &data)
    };
    write().map_err(|e| failed(e.to_string()))
}
