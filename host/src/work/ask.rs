use std::path::PathBuf;

use fan_protocol::{Answer, Ask, AskOption, Body, Given, Part, Permission, RunState};
use serde_json::{Value, json};

use crate::{
    harness::{Adapter, Used},
    range::Kind,
    session::Live,
};

use super::{LONGEST_OUTPUT, Pending, Work, Workplace, begin, converse::content_of, cut};

impl Work {
    pub(super) fn asked(&mut self, live: &Live, place: &Workplace, id: Value, method: &str, params: &Value, stopping: bool) {
        match method {
            "session/request_permission" => {
                let call = &params["toolCall"];
                if self.calls.contains_key(call["toolCallId"].as_str().unwrap_or_default()) {
                    self.step(call, None);
                }
                let options: Vec<AskOption> = params["options"].as_array().into_iter().flatten().filter_map(option).collect();
                let mut pending = Pending { pos: 0, id, options: Some(options), kind: None };
                if stopping {
                    return self.give_up(live, &pending);
                }
                if self.spec.talk {
                    self.refused = true;
                    return respond(live, &pending, "reject_once");
                }
                let used = self.adapter.as_ref().and_then(|a| a.used(call));
                let used = used.or_else(|| self.calls.get(call["toolCallId"].as_str()?)?.used.clone());
                if used.as_ref().is_some_and(|u| u.own().is_some()) {
                    return respond(live, &pending, "allow_once"); // it touches nothing on this computer, and fan checks who may do what
                }
                // The owner chose what is in the pack, also for the people he shares this Bot with.
                let pack = used.filter(|u| u.pack);
                let looks = |u: &Used| u.kind == "skill" || self.spec.kit.servers.iter().any(|s| s.name == u.name && s.looks);
                if pack.as_ref().is_some_and(looks) {
                    return respond(live, &pending, "allow_once");
                }
                let (kind, paths) = self.about(call);
                if kind == Kind::Change && pending.offers("allow_once").is_some() && place.own.allow(kind, &paths, &place.cwd) {
                    return respond(live, &pending, "allow_once");
                }
                let limited = !self.spec.limits.commands || place.folders.is_some();
                let inside = match &place.folders {
                    _ if pack.is_some() => true, // no file of this computer that it could name
                    Some(folders) => folders.allow(kind, &paths, &place.cwd),
                    None => self.spec.limits.commands || kind != Kind::Command,
                };
                let settled = settled(self.spec.permission, kind);
                if !inside || settled == Some(false) {
                    self.refused = true;
                    return respond(live, &pending, "reject_once");
                }
                // Here this program answers in place of the Harness, which was told to ask about everything, or knows no permissions.
                // The second only for more than asking: what a Harness still asks about in the mode that asks is for the owner.
                let more = matches!(self.spec.permission, Permission::Edits | Permission::Full);
                let unknowing = self.adapter.as_ref().is_some_and(|a| {
                    let mode = a.mode(self.spec.permission, limited);
                    mode.is_none() || more && mode == a.mode(Permission::Ask, limited)
                });
                // With full access nothing is asked, also not what a Harness wants to have confirmed in every mode, such as some
                // deletions. A plan is no permission: whether it is the right one, only the owner knows.
                let full = self.spec.permission == Permission::Full && call["kind"] != "switch_mode";
                if settled == Some(true) && (limited || (unknowing || self.changed_mind || full) && pending.offers("allow_once").is_some())
                {
                    return respond(live, &pending, "allow_once");
                }
                let mut options = pending.options.take().unwrap_or_default();
                if limited {
                    options.retain(|o| o.kind.ends_with("_once")); // "always" would get round the check above
                }
                let raw = &call["rawInput"];
                let detail = raw["command"]
                    .as_str()
                    .map(str::to_owned)
                    .or_else(|| raw.as_object().map(|_| serde_json::to_string_pretty(raw).unwrap_or_default()));
                // Some only name the step they told before.
                let step = call["toolCallId"].as_str().and_then(|id| self.calls.get(id)).map(|c| &self.parts[c.pos as usize].body);
                let (said, does) = match step {
                    Some(Body::Step { title, tool, .. }) => (&**title, &**tool),
                    _ => ("", ""),
                };
                let title = [call["title"].as_str().unwrap_or_default(), said, "需要你确认"].into_iter().find(|t| !t.is_empty());
                let (title, tool) = (cut(title.unwrap_or_default(), 500), call["kind"].as_str().unwrap_or(does).to_owned());
                let (detail, short) = begin(&detail.unwrap_or_default(), LONGEST_OUTPUT);
                (pending.options, pending.kind) = (Some(options.clone()), Some(kind));
                self.wait_for(
                    pending,
                    Ask {
                        about: "permission".into(),
                        title,
                        detail,
                        cut: short,
                        tool,
                        paths: paths.iter().map(|p| p.to_string_lossy().into()).collect(),
                        diffs: call["content"].as_array().map(|c| content_of(c).1).unwrap_or_default(),
                        options,
                        fields: None,
                        closed: false,
                        answer: None,
                    },
                );
            }
            "elicitation/create" if params["mode"] != "url" && !stopping => {
                let ask = Ask {
                    about: "question".into(),
                    title: cut(params["message"].as_str().unwrap_or("需要你回答"), 4000),
                    detail: String::new(),
                    cut: false,
                    tool: String::new(),
                    paths: vec![],
                    diffs: vec![],
                    options: vec![],
                    fields: Some(params["requestedSchema"].clone()),
                    closed: false,
                    answer: None,
                };
                self.wait_for(Pending { pos: 0, id, options: None, kind: None }, ask);
            }
            "elicitation/create" => live.acp.respond(&id, json!({"action": "cancel"})),
            _ => live.acp.respond_unknown(&id),
        }
    }
    /// What a request is about: everything it says itself and everything its step said before.
    fn about(&self, call: &Value) -> (Kind, Vec<PathBuf>) {
        let before = call["toolCallId"].as_str().and_then(|id| self.calls.get(id));
        let mut paths: Vec<PathBuf> =
            call["locations"].as_array().into_iter().flatten().filter_map(|l| l["path"].as_str()).map(PathBuf::from).collect();
        paths.extend(before.iter().flat_map(|b| b.paths.iter().cloned()));
        paths.sort();
        paths.dedup();
        let kind = match (call["kind"].as_str().map(Kind::of), before.map(|b| b.kind)) {
            (Some(a), Some(b)) => a.stricter(b),
            (Some(k), None) | (None, Some(k)) => k,
            (None, None) => Kind::Unknown,
        };
        (kind, paths)
    }
    fn wait_for(&mut self, mut pending: Pending, ask: Ask) {
        pending.pos = self.parts.len() as i64;
        self.pending.push(pending);
        self.head.state = RunState::Waiting;
        self.add(Body::Ask(ask));
        self.flush(true);
        self.orders.mark_changed();
    }
    pub(super) fn answered(&mut self, live: &Live, answers: &[Given]) {
        for given in answers {
            let Some(i) = self.pending.iter().position(|p| p.pos == given.pos) else { continue };
            if !self.given.insert(given.pos) {
                continue;
            }
            let pending = self.pending.remove(i);
            match (&pending.options, &given.answer) {
                (Some(options), Answer::Option(id)) if options.iter().any(|o| o.id == *id) => {
                    self.refused = options.iter().any(|o| o.id == *id && o.kind.starts_with("reject"));
                    live.acp.respond(&pending.id, json!({"outcome": {"outcome": "selected", "optionId": id}}));
                }
                (Some(_), _) => {
                    self.refused = true;
                    respond(live, &pending, "reject_once");
                }
                (None, Answer::Values(values)) => live.acp.respond(&pending.id, json!({"action": "accept", "content": values})),
                (None, _) => live.acp.respond(&pending.id, json!({"action": "decline"})),
            }
            if let Body::Ask(ask) = &mut self.parts[pending.pos as usize].body {
                (ask.closed, ask.answer) = (true, Some(given.answer.clone()));
            }
            self.touch(pending.pos);
            if self.pending.is_empty() {
                self.head.state = RunState::Running;
            }
            self.flush(true);
        }
    }
    /// The owner chose another permission. It holds at once, also for what is being asked just now.
    pub(super) fn permit(&mut self, live: &Live, adapter: &dyn Adapter, place: &Workplace, permission: Permission) {
        self.spec.permission = permission;
        self.changed_mind = true;
        let limited = !self.spec.limits.commands || place.folders.is_some();
        if let Some((method, mode)) = live.change_mode(adapter, permission, limited) {
            live.acp.begin(method, mode);
        }
        let mut answers = Vec::new();
        for pending in &self.pending {
            let kind = pending.kind.and_then(|kind| settled(permission, kind));
            let option = kind.and_then(|yes| pending.offers(if yes { "allow_once" } else { "reject_once" }));
            answers.extend(option.map(|id| Given { pos: pending.pos, answer: Answer::Option(id.to_owned()) }));
        }
        self.answered(live, &answers);
    }
    pub(super) fn give_up(&mut self, live: &Live, pending: &Pending) {
        let answer = if pending.options.is_some() { json!({"outcome": {"outcome": "cancelled"}}) } else { json!({"action": "cancel"}) };
        live.acp.respond(&pending.id, answer);
        if let Some(Part { body: Body::Ask(ask), .. }) = self.parts.get_mut(pending.pos as usize) {
            ask.closed = true;
            self.touch(pending.pos);
        }
    }

    // ---- telling
}

impl Pending {
    fn offers(&self, kind: &str) -> Option<&str> {
        self.options.iter().flatten().find(|o| o.kind == kind).map(|o| o.id.as_str())
    }
}
/// Whether this permission allows or forbids it; none if the owner is to be asked.
fn settled(permission: Permission, kind: Kind) -> Option<bool> {
    let changes = matches!(kind, Kind::Change | Kind::Command | Kind::Unknown);
    match permission {
        _ if !changes => Some(true),
        Permission::Read => Some(false),
        Permission::Full => Some(true),
        Permission::Edits if kind == Kind::Change => Some(true),
        Permission::Edits | Permission::Ask => None,
    }
}
fn option(o: &Value) -> Option<AskOption> {
    let word = |name: &str| o[name].as_str().map(str::to_owned);
    Some(AskOption { id: word("optionId")?, name: word("name").unwrap_or_default(), kind: word("kind").unwrap_or_default() })
}
/// Answer with the option of this kind.
fn respond(live: &Live, pending: &Pending, kind: &str) {
    let outcome = pending.offers(kind).map_or(json!({"outcome": "cancelled"}), |id| json!({"outcome": "selected", "optionId": id}));
    live.acp.respond(&pending.id, json!({"outcome": outcome}));
}
