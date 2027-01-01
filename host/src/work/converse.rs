use std::{
    collections::{HashMap, HashSet, VecDeque},
    path::{Path, PathBuf},
};

use base64::{Engine, engine::general_purpose::STANDARD};
use fan_protocol::{
    Accepted, Body, Diff, Input, Part, Picture, PlanItem, RunState, StepStatus,
    kit::{self, Origin, Source},
};
use serde_json::{Value, json};
use tokio::{
    sync::{mpsc, watch},
    time::Instant,
};

use crate::{
    acp::Event,
    harness::{self, Adapter, Aside, Steer, Used},
    proc,
    range::Kind,
    runs::Order,
    session::{Live, Trouble, model_in},
    tree,
};

use super::{
    Call, LONGEST_DIFF, LONGEST_OUTPUT, LOOKED, PICTURE, PICTURES, PIECE, STOPPING, TOGETHER, Work, Workplace, begin, cut, mark, reason_of,
    start::{at, fetch_all},
    wait_until,
};

impl Work {
    pub(super) fn prompt(&self, live: &Live, inputs: &[Input]) -> Value {
        let files = self.host.setup.data.join("files").join(&self.spec.session_id);
        let mut blocks = Vec::new();
        for input in inputs {
            let mut text = input.text.clone();
            let word = text.strip_prefix('/').and_then(|t| t.split_whitespace().next());
            if word.is_some_and(|w| self.adapter.as_ref().is_some_and(|a| harness::withheld(&**a, w))) {
                text = format!("消息原文：\n{text}");
            }
            let mut pictures = Vec::new();
            for file in &input.files {
                let path = at(&files, file);
                text += &format!("\n附件：{}", path.display());
                if live.images
                    && file.size as u64 <= PICTURE
                    && ["image/png", "image/jpeg", "image/webp", "image/gif"].contains(&file.mime.as_str())
                {
                    pictures.extend(
                        std::fs::read(&path)
                            .ok()
                            .map(|data| json!({"type": "image", "mimeType": file.mime, "data": STANDARD.encode(data)})),
                    );
                }
            }
            blocks.push(json!({"type": "text", "text": text}));
            blocks.extend(pictures);
        }
        json!({"sessionId": live.native_id, "prompt": blocks})
    }
    pub(super) fn accept(&mut self, inputs: &[Input]) {
        (self.from, self.growing) = (self.parts.len() as i64, false);
        self.head.accepted.extend(inputs.iter().map(|i| Accepted { id: i.id.clone(), pos: self.from }));
        self.flush(true);
    }

    pub(super) async fn converse(
        &mut self,
        live: &mut Live,
        adapter: &dyn Adapter,
        place: &Workplace,
        inputs: Vec<Input>,
    ) -> Result<RunState, Trouble> {
        self.asked_for.extend(inputs.iter().map(|i| i.text.split_whitespace().collect::<Vec<_>>().join(" ")));
        live.listen(adapter);
        live.aloud.listened();
        if let Some(left) = live.aloud.shortened() {
            self.compact(StepStatus::Done);
            self.left(&left);
        }
        if let Some(why) = live.aloud.gone.take() {
            return Err(Trouble::new("harness_exited", why));
        }
        if let Some(told) = live.told.take() {
            self.titled(&live.native_id, &told);
        }
        self.head.state = RunState::Running;
        self.tried.extend(inputs.iter().map(|i| i.id.clone()));
        let mut prompt = self.prompt(live, &inputs);
        // It speaks by itself: there is nothing to say to it, only to listen until it is done.
        let mut speaks = inputs.iter().any(|i| i.background);
        if !speaks
            && std::mem::take(&mut live.fresh)
            && adapter.role_in_message()
            && !self.spec.role.is_empty()
            && let Some(blocks) = prompt["prompt"].as_array_mut()
        {
            // Only the first thing it hears can be a command.
            let at = if inputs.first().is_some_and(|i| i.command) { blocks.len() } else { 0 };
            blocks.insert(at, json!({"type": "text", "text": self.spec.role}));
        }
        self.accept(&inputs);
        let mut turns = HashSet::new();
        if speaks {
            speaks = !live.aloud.heard.is_empty();
            let (name, took) = live.aloud.ended().unwrap_or_default();
            self.add(step_of("", None));
            if let Some(Part { body: Body::Step { title, tool, status, took: t, .. }, .. }) = self.parts.last_mut() {
                (*title, *tool, *status, *t) =
                    (cut(&name, 200), "background".into(), StepStatus::Done, i64::try_from(took.as_millis()).ok());
            }
        } else {
            turns.insert(live.acp.begin("session/prompt", prompt));
        }
        let mut joining: HashMap<i64, Vec<Input>> = HashMap::new();
        let mut stopping: Option<Instant> = None;
        let mut last = json!(null);
        // Answers may have been given before this program heard the question again.
        self.orders.mark_changed();

        loop {
            if turns.is_empty() && joining.is_empty() && !speaks {
                break;
            }
            let due = self.due;
            tokio::select! {
                event = next(&mut live.aloud.heard, &mut live.events) => match event {
                    None => return Err(Trouble::new("harness_exited", "")),
                    Some(Event::Exit(why)) if stopping.is_some() => {
                        tracing::info!("{why}");
                        return Err(Trouble::new("stopped", ""));
                    }
                    Some(Event::Exit(why)) => return Err(Trouble { detail: why.clone(), ..reason_of(adapter, &why) }),
                    Some(Event::Update(update)) => {
                        if let Some(offers) = harness::commands(adapter, &update) {
                            live.offers = offers;
                            self.take_stock(live, false);
                        }
                        self.update(&live.native_id, &update);
                        if std::mem::take(&mut self.looking) {
                            self.find_made(&place.cwd).await;
                        }
                    }
                    Some(Event::Note { method, params }) => {
                        let before = live.inventory.take();
                        let aside = live.note(adapter, &method, &params);
                        if live.inventory.is_some() {
                            self.take_stock(live, false);
                            self.flush(false);
                        } else {
                            live.inventory = before;
                        }
                        speaks &= aside != Some(Aside::Ends);
                    }
                    Some(Event::Ask { id, method, params }) => self.asked(live, place, id, &method, &params, stopping.is_some()),
                    Some(Event::Answer(id, answer)) => {
                        if let Some(inputs) = joining.remove(&id) {
                            // Without a turn to join it was not taken: it waits and is answered in the next run.
                            if answer.is_ok_and(|a| a["outcome"] != "promptRequired") {
                                self.accept(&inputs);
                            }
                        } else if turns.remove(&id) {
                            last = answer.map_err(|e| if stopping.is_some() { Trouble::new("stopped", "") } else { Trouble::from(adapter, e) })?;
                        } else if let Err(e) = answer {
                            tracing::warn!("the other permission was not taken: {}", Trouble::from(adapter, e).detail);
                        }
                    }
                },
                changed = self.orders.changed() => {
                    if changed.is_err() {
                        self.orders = watch::channel(Order { stop: true, ..Order::default() }).1;
                    }
                    let order = self.orders.borrow_and_update().clone();
                    self.answered(live, &order.answers);
                    if let Some(permission) = order.permission.filter(|p| *p != self.spec.permission && !order.stop) {
                        self.permit(live, adapter, place, permission);
                    }
                    if order.stop && stopping.is_none() {
                        for pending in std::mem::take(&mut self.pending) {
                            self.give_up(live, &pending);
                        }
                        live.acp.notify("session/cancel", json!({"sessionId": live.native_id}));
                        stopping = Some(Instant::now() + STOPPING);
                    }
                    let new: Vec<Input> = order.inputs.into_iter().filter(|i| !self.tried.contains(&i.id)).collect();
                    if !new.is_empty() && stopping.is_none() && !turns.is_empty() {
                        self.join(live, new, &mut turns, &mut joining).await;
                    }
                }
                () = wait_until(stopping) => return Err(Trouble::new("stopped", "")),
                () = wait_until(due) => self.flush(false),
            }
        }
        live.sort_again(adapter);
        live.aloud.ended(); // told in this answer
        for (data, mime) in std::mem::take(&mut self.pictures) {
            if let Err(why) = self.host.send_picture(&self.spec.session_id, data, &mime).await {
                tracing::warn!("a picture was not sent: {why}");
                self.add(Body::notice("picture", "生成的图片未能发送"));
            }
        }
        self.take_stock(live, true);
        self.count(&last["usage"]);
        match last["stopReason"].as_str().unwrap_or("end_turn") {
            _ if stopping.is_some() => Ok(RunState::Stopped),
            "cancelled" if !self.refused => Err(Trouble::new("harness_failed", "程序已中断")),
            "max_tokens" | "max_turn_requests" => {
                self.add(Body::notice("limit", "已达单次回复长度上限，可继续"));
                Ok(RunState::Done)
            }
            "refusal" => {
                self.add(Body::notice("refusal", "模型拒绝回答"));
                Ok(RunState::Done)
            }
            _ => {
                if self.refused {
                    self.add(Body::notice("refused", "操作未获同意，已停止"));
                }
                Ok(RunState::Done)
            }
        }
    }

    /// What the turn has used, if the Harness counts it.
    fn count(&mut self, usage: &Value) {
        let number = |name: &str| usage[name].as_i64();
        if let Some(input) = number("inputTokens") {
            let cached = number("cachedReadTokens").unwrap_or(0);
            let all = self.head.usage.get_or_insert_with(|| json!({}));
            all["input"] = json!(input + cached + number("cachedWriteTokens").unwrap_or(0));
            all["cached"] = json!(cached);
            all["output"] = json!(number("outputTokens"));
        }
    }

    /// Messages for the turn that is under way.
    async fn join(&mut self, live: &Live, inputs: Vec<Input>, turns: &mut HashSet<i64>, joining: &mut HashMap<i64, Vec<Input>>) {
        self.tried.extend(inputs.iter().map(|i| i.id.clone()));
        let files = self.host.setup.data.join("files").join(&self.spec.session_id);
        if fetch_all(&self.host, &files, &inputs).await.is_err() {
            return; // not taken: the next run tries again
        }
        let mut prompt = self.prompt(live, &inputs);
        match live.steer {
            Steer::No => {}
            Steer::Prompt => {
                turns.insert(live.acp.begin("session/prompt", prompt));
                self.accept(&inputs);
            }
            Steer::Extension => {
                prompt["_meta"] = json!({"steering": {"idleBehavior": "promptRequired"}});
                joining.insert(live.acp.begin("_session/steering", prompt), inputs);
            }
        }
    }

    // ---- what the Harness says

    fn update(&mut self, native_id: &str, update: &Value) {
        let u = &update["update"];
        // A sub-agent talks in its own conversation, or is marked with the step that started it.
        let parent = self.adapter.as_ref().and_then(|a| a.parent(u)).or(update["sessionId"].as_str().filter(|id| *id != native_id));
        let words = u["content"]["text"].as_str().unwrap_or_default();
        let own = u["sessionUpdate"] == "agent_message_chunk" && u["content"]["type"] == "image" && parent.is_none();
        let made = own.then(|| &u["content"]).or_else(|| self.adapter.as_ref()?.picture(u));
        if let Some(picture) = made
            && let Ok(data) = STANDARD.decode(picture["data"].as_str().unwrap_or_default())
            && self.pictures.len() < PICTURES
        {
            self.pictures.push((data, picture["mimeType"].as_str().unwrap_or("image/png").to_owned()));
        }
        if let Some(status) = self.adapter.as_ref().and_then(|a| a.compacting(u)) {
            if parent.is_none() {
                self.compact(status);
            }
            return;
        }
        match u["sessionUpdate"].as_str().unwrap_or_default() {
            "agent_message_chunk" if parent.is_none() && !words.is_empty() => self.say(words),
            "agent_thought_chunk" if parent.is_none() && !words.is_empty() => self.think(words),
            "tool_call" | "tool_call_update" => self.step(u, parent),
            "plan" if parent.is_none() => self.plan(&u["entries"]),
            "session_info_update" => self.titled(native_id, update),
            "config_option_update" if parent.is_none() => self.went_over(&u["configOptions"]),
            "usage_update" if parent.is_none() => {
                if apply_usage_update(&mut self.head.usage, u) {
                    self.left(u);
                    self.due.get_or_insert_with(|| Instant::now() + TOGETHER);
                }
            }
            _ => {}
        }
    }

    pub(super) fn touch(&mut self, pos: i64) {
        self.changed.insert(pos);
        // The first word goes out at once, the rest together.
        self.due.get_or_insert_with(|| {
            if self.changed.len() == 1 && self.parts.len() == 1 { Instant::now() } else { Instant::now() + TOGETHER }
        });
    }
    pub(super) fn add(&mut self, body: Body) {
        let pos = self.parts.len() as i64;
        self.parts.push(Part { pos, ver: 0, body });
        self.growing = false;
        self.touch(pos);
    }

    /// The Harness has the model name the conversation. As long as it has no name some tell the beginning of the message instead.
    fn titled(&mut self, native_id: &str, update: &Value) {
        let u = &update["update"];
        if u["sessionUpdate"] != "session_info_update" || update["sessionId"].as_str().is_some_and(|id| id != native_id) {
            return;
        }
        let title = u["title"].as_str().unwrap_or_default().split_whitespace().collect::<Vec<_>>().join(" ");
        let begins = title.trim_end_matches(['…', '.']);
        if begins.is_empty()
            || begins.starts_with(['<', '['])
            || self.asked_for.iter().any(|a| a.starts_with(begins))
            || self.spec.role.contains(begins)
        {
            return;
        }
        if self.head.title.as_ref() != Some(&title) {
            self.head.title = Some(cut(&title, 200));
            self.due.get_or_insert_with(|| Instant::now() + TOGETHER);
        }
    }

    /// A Harness may go over to another model by itself, when the chosen one declines for example. With the model of an API its
    /// options name others than the one it was started for.
    fn went_over(&mut self, options: &Value) {
        let (Some(chosen), Some(now), None) = (&self.spec.model, model_in(options), &self.spec.api) else { return };
        let other = (now != chosen).then(|| cut(now, 200));
        if other.is_some() && self.head.model != other {
            self.head.model = other;
            self.due.get_or_insert_with(|| Instant::now() + TOGETHER);
        }
    }

    /// One line, which says at first that it goes on and then how it ended. Some Harnesses tell the end twice.
    fn compact(&mut self, status: StepStatus) {
        let last = self.parts.last().map(|p| &p.body);
        if status != StepStatus::Running && matches!(last, Some(Body::Notice { status: Some(s), .. }) if *s == status) {
            return;
        }
        if status == StepStatus::Done {
            let all = self.head.usage.get_or_insert_with(|| json!({}));
            all["shortened"] = json!(all["shortened"].as_i64().unwrap_or(0) + 1);
        }
        let before = self.head.usage.as_ref().and_then(|u| u["used"].as_i64()).filter(|n| *n > 0);
        let pos = if let Some((pos, _)) = self.compacting.filter(|_| self.folding) {
            pos
        } else {
            self.add(Body::Notice { code: "compacted".into(), text: String::new(), status: None, before, after: None });
            self.parts.len() as i64 - 1
        };
        if let Body::Notice { text, status: now, .. } = &mut self.parts[pos as usize].body {
            (*text, *now) = (compacted(status).into(), Some(status));
            self.touch(pos);
        }
        // How much is left is said after it, and once more, with all that belongs to it, when the model has answered again.
        self.compacting = (status != StepStatus::Failed).then_some((pos, 2));
        self.folding = status == StepStatus::Running;
    }
    /// How much is in the conversation now, for the line about its being made shorter.
    fn left(&mut self, usage: &Value) {
        let (Some((pos, times)), Some(used)) = (self.compacting, usage["used"].as_i64().filter(|n| *n > 0)) else { return };
        let Some(Part { body: Body::Notice { before, after, .. }, .. }) = self.parts.get_mut(pos as usize) else { return };
        if before.is_some_and(|b| used >= b) {
            return;
        }
        *after = Some(used);
        self.touch(pos);
        self.compacting = (times > 1).then_some((pos, times - 1));
    }

    fn say(&mut self, words: &str) {
        self.refused = false;
        let mut rest = words;
        while !rest.is_empty() {
            if let (true, Some(Part { pos, body: Body::Text { text }, .. })) = (self.growing, self.parts.last_mut())
                && text.len() < PIECE
            {
                let cut = rest
                    .floor_char_boundary(rest.len().min(PIECE + 3 - text.len().min(PIECE)))
                    .max(rest.chars().next().map_or(0, char::len_utf8));
                text.push_str(&rest[..cut]);
                rest = &rest[cut..];
                let pos = *pos;
                self.touch(pos);
                continue;
            }
            // What is said after a step is a paragraph of its own.
            let spoken = self.parts.iter().skip(self.from as usize).any(|p| matches!(p.body, Body::Text { .. }));
            let on = matches!(self.parts.last(), Some(Part { body: Body::Text { .. }, .. })) && self.growing;
            self.add(Body::Text { text: if spoken && !on { "\n\n".into() } else { String::new() } });
            self.growing = true;
        }
    }
    fn think(&mut self, words: &str) {
        if let (true, Some(Part { pos, body: Body::Thought { text }, .. })) = (self.growing, self.parts.last_mut())
            && text.len() < PIECE
        {
            text.push_str(words);
            let pos = *pos;
            self.touch(pos);
            return;
        }
        self.add(Body::Thought { text: words.into() });
        self.growing = true;
    }

    fn plan(&mut self, entries: &Value) {
        let item = |e: &Value| {
            let state = match e["status"].as_str() {
                Some("completed") => "done",
                Some("in_progress") => "doing",
                _ => "open",
            };
            Some(PlanItem { text: cut(e["content"].as_str()?, 500), state: state.into() })
        };
        let plan = Body::Plan { items: entries.as_array().into_iter().flatten().filter_map(item).take(100).collect() };
        if let Some(pos) = self.plan {
            self.parts[pos as usize].body = plan;
            self.touch(pos);
        } else {
            self.plan = Some(self.parts.len() as i64);
            self.add(plan);
        }
    }

    /// Pictures a step looked at. They are kept here, and only fetched when somebody opens the step.
    fn looked_at(&mut self, u: &Value) -> Vec<Picture> {
        if self.adapter.as_ref().is_some_and(|a| a.picture(u).is_some()) {
            return vec![]; // made by it, and sent
        }
        let mut out = Vec::new();
        for picture in u["content"].as_array().into_iter().flatten().map(|c| &c["content"]).filter(|c| c["type"] == "image") {
            let Ok(data) = STANDARD.decode(picture["data"].as_str().unwrap_or_default()) else { continue };
            if self.looked < LOOKED && data.len() as u64 <= PICTURE {
                self.looked += 1;
                out.extend(crate::sent::look(&self.host.setup.data, &data));
            }
        }
        out
    }

    pub(super) fn step(&mut self, u: &Value, parent: Option<&str>) {
        let id = u["toolCallId"].as_str().unwrap_or_default().to_owned();
        if !self.calls.contains_key(&id) && u["sessionUpdate"] == "tool_call_update" && u["title"].is_null() && u["kind"].is_null() {
            return; // about a step of an earlier run
        }
        if !self.calls.contains_key(&id) {
            let pos = self.parts.len() as i64;
            self.calls.insert(id.clone(), Call { pos, kind: Kind::Unknown, paths: vec![], used: None, own: None, command: None });
            self.add(step_of(&id, parent));
        }
        let looked = self.looked_at(u);
        let used = self.adapter.as_ref().and_then(|a| a.used(u));
        let from = used.as_ref().and_then(|u| self.origin(u));
        let Some(call) = self.calls.get_mut(&id) else { return };
        call.used = used.or(call.used.take());
        let pos = call.pos;
        let Body::Step { title, tool, status, paths, output, diffs, about, command, cut: short, source, pictures, at, took, .. } =
            &mut self.parts[pos as usize].body
        else {
            return;
        };
        *source = from.or(source.take());
        if let Some(name) = call.used.as_ref().and_then(Used::own) {
            *title = format!("fan:{name}");
        } else if let Some(t) = u["title"].as_str().filter(|t| !t.is_empty()) {
            *title = cut(t, 500);
        }
        if let Some(k) = u["kind"].as_str() {
            k.clone_into(tool);
            call.kind = Kind::of(k);
        }
        if tool == "execute" && call.own.is_none() {
            let raw = &u["rawInput"];
            if let Some(all) = raw["command"].as_str().or(u["title"].as_str()).filter(|t| !t.is_empty()) {
                let (text, more) = begin(all, LONGEST_OUTPUT);
                *command = text;
                mark(short, "command", more);
            }
            if let Some(what) = raw["description"].as_str() {
                *about = cut(what.trim(), 200);
            }
        }
        if let Some(list) = u["locations"].as_array().filter(|l| !l.is_empty()) {
            *paths = list.iter().filter_map(|l| l["path"].as_str()).map(str::to_owned).collect();
            call.paths = paths.iter().map(PathBuf::from).collect();
        }
        // Some have no tool of their own for skills and just read them.
        if source.is_none() && call.used.is_none() && tool == "read" {
            *source = call.paths.iter().find_map(|p| skill_of(p, &self.host.setup.data.join("kits")));
        }
        match u["status"].as_str() {
            Some("completed") => *status = StepStatus::Done,
            Some("failed") => *status = StepStatus::Failed,
            _ => {}
        }
        if *status != StepStatus::Running && took.is_none() {
            *took = at.map(|at| (clock() - at).max(0));
        }
        if !looked.is_empty() {
            *pictures = looked;
        }
        if call.own.is_none() && matches!(call.kind, Kind::Command | Kind::Unknown) {
            let i = *call.command.get_or_insert_with(|| {
                self.commands.push((proc::now().saturating_sub(proc::SECOND), u64::MAX));
                self.commands.len() - 1
            });
            if *status != StepStatus::Running && self.commands[i].1 == u64::MAX {
                self.commands[i].1 = proc::now() + proc::SECOND;
            }
        }
        let mut got_text = false;
        if let Some(content) = u["content"].as_array() {
            let (text, changes, more) = content_of(content);
            if !text.is_empty() {
                let (text, more) = begin(&text, LONGEST_OUTPUT);
                *output = text;
                mark(short, "output", more);
                got_text = true;
            }
            if !changes.is_empty() {
                *diffs = changes;
                mark(short, "diffs", more);
            }
        }
        if !got_text
            && let Some(raw) = u["rawOutput"].as_str()
            && !raw.is_empty()
        {
            let (text, more) = begin(raw, LONGEST_OUTPUT);
            *output = text;
            mark(short, "output", more);
        }
        self.looking |= *status != StepStatus::Running
            && self.before.is_some()
            && tree::may_make(if command.is_empty() { title } else { command }, output);
        if u["status"] == "completed" {
            self.refused = false;
        }
        self.touch(pos);
    }

    // ---- approvals and questions
}

/// The skill whose text this file is: one of the pack lies in `kits`.
fn skill_of(file: &Path, kits: &Path) -> Option<Origin> {
    let folder = file.parent().filter(|_| file.ends_with(kit::SKILL))?;
    let source = if file.starts_with(kits) { Source::Pack } else { Source::Machine };
    Some(Origin { kind: "skill".into(), name: folder.file_name()?.to_str()?.into(), source })
}
/// What the line about it says.
pub(crate) fn compacted(status: StepStatus) -> &'static str {
    match status {
        StepStatus::Running => "正在压缩上下文",
        StepStatus::Done => "上下文已压缩",
        StepStatus::Failed => "上下文压缩失败",
    }
}
fn clock() -> i64 {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
    i64::try_from(now.as_millis()).unwrap_or(0)
}
fn step_of(id: &str, parent: Option<&str>) -> Body {
    Body::Step {
        id: (!id.is_empty()).then(|| id.to_owned()),
        title: String::new(),
        tool: String::new(),
        status: StepStatus::Running,
        paths: vec![],
        output: String::new(),
        diffs: vec![],
        about: String::new(),
        command: String::new(),
        cut: vec![],
        parent: parent.map(str::to_owned),
        source: None,
        pictures: vec![],
        at: Some(clock()),
        took: None,
    }
}
/// First what was kept, then what comes.
async fn next(heard: &mut VecDeque<Event>, events: &mut mpsc::UnboundedReceiver<Event>) -> Option<Event> {
    match heard.pop_front() {
        Some(event) => Some(event),
        None => events.recv().await,
    }
}

/// Texts and changed files of a step, and whether something of the files was too long.
pub(super) fn content_of(content: &[Value]) -> (String, Vec<Diff>, bool) {
    let texts: Vec<&str> = content.iter().filter_map(|c| c["content"]["text"].as_str()).collect();
    let mut short = false;
    let mut word = |c: &Value, name: &str| {
        let (text, more) = begin(c[name].as_str().unwrap_or_default(), LONGEST_DIFF);
        short |= more;
        text
    };
    let diffs = content.iter().filter(|c| c["type"] == "diff");
    let diffs = diffs.map(|c| Diff { path: word(c, "path"), old: word(c, "oldText"), new: word(c, "newText") }).collect();
    (texts.join("\n"), diffs, short)
}

/// Merge a main-session `usage_update` patch without clobbering existing fields such as `size`, `input`, `output`, or `cached`.
fn apply_usage_update(usage: &mut Option<Value>, u: &Value) -> bool {
    let used = u["used"].as_i64().filter(|&n| n >= 0);
    let size = u["size"].as_i64().filter(|&n| n > 0);
    if used.is_none() && size.is_none() {
        return false;
    }
    let all = usage.get_or_insert_with(|| json!({}));
    if !all.is_object() {
        *all = json!({});
    }
    let mut changed = false;
    if let Some(used) = used
        && all["used"].as_i64() != Some(used)
    {
        all["used"] = json!(used);
        changed = true;
    }
    if let Some(size) = size
        && all["size"].as_i64() != Some(size)
    {
        all["size"] = json!(size);
        changed = true;
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn usage_update_merges_without_dropping_known_fields() {
        let mut usage = Some(json!({"input": 1200, "output": 300, "size": 200_000}));
        // Omitting `size` keeps the previously known window size and billing counters.
        assert!(apply_usage_update(&mut usage, &json!({"used": 45_000})));
        assert_eq!(usage.as_ref().unwrap()["used"], json!(45_000));
        assert_eq!(usage.as_ref().unwrap()["size"], json!(200_000));
        assert_eq!(usage.as_ref().unwrap()["input"], json!(1200));

        // Invalid or null fields do not overwrite valid values.
        assert!(!apply_usage_update(&mut usage, &json!({"used": 45_000, "size": 0})));
        assert!(!apply_usage_update(&mut usage, &json!({"used": -1, "size": null})));
        assert_eq!(usage.as_ref().unwrap()["used"], json!(45_000));
        assert_eq!(usage.as_ref().unwrap()["size"], json!(200_000));

        // Updating `size` reports changed.
        assert!(apply_usage_update(&mut usage, &json!({"used": 45_000, "size": 1_000_000})));
        assert_eq!(usage.as_ref().unwrap()["size"], json!(1_000_000));
    }
}
