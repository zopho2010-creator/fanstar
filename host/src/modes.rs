//! The modes a Harness has, whichever way it tells them, and which of them stand for `read` and `ask`.
use fan_protocol::Permission;
use serde_json::{Value, json};

/// Read by most as "it only looks".
const LOOKS: [&str; 4] = ["plan", "readonly", "architect", "ask"];
/// In these it no longer asks before everything.
const FREE: [&str; 18] = [
    "auto",
    "autoedit",
    "acceptedits",
    "edits",
    "smartapprove",
    "yolo",
    "full",
    "fullaccess",
    "bypasspermissions",
    "autopilot",
    "dontask",
    "unrestricted",
    "smart",
    "bypass",
    "dangerous",
    "autonomous",
    "alwaysapprove",
    "autoapprove",
];
/// The usual mode, by the names it has with several makers.
const USUAL: [&str; 8] = ["default", "approve", "manual", "normal", "agent", "build", "code", "act"];

#[derive(Debug, Default)]
pub struct Modes {
    ids: Vec<String>,
    /// The option they are chosen with, where they are no `modes` of the protocol.
    option: Option<String>,
}

/// `https://…/session-modes#auto_edit` and `autoEdit` are the same.
fn plain(id: &str) -> String {
    let last = id.rsplit(['#', '/']).next().unwrap_or(id);
    last.chars().filter(char::is_ascii_alphanumeric).map(|c| c.to_ascii_lowercase()).collect()
}

impl Modes {
    /// From what a conversation was opened with.
    pub fn of(opened: &Value) -> Self {
        let ids = |list: &Value, key: &str| -> Vec<String> {
            list.as_array().into_iter().flatten().filter_map(|m| m[key].as_str()).map(str::to_owned).collect()
        };
        // Some sort more under this word, such as how fast it is to be or how long it thinks. Without a single name that is known they
        // say nothing about what it may do.
        let known = |ids: &[String]| ids.iter().any(|id| [&LOOKS[..], &FREE, &USUAL].concat().contains(&&*plain(id)));
        let own = ids(&opened["modes"]["availableModes"], "id");
        if known(&own) {
            return Self { ids: own, option: None };
        }
        let mut options = opened["configOptions"].as_array().into_iter().flatten().filter(|o| o["category"] == "mode");
        let option = options.find(|o| known(&ids(&o["options"], "value")));
        let Some((option, id)) = option.and_then(|o| Some((o, o["id"].as_str()?))) else { return Self::default() };
        Self { ids: ids(&option["options"], "value"), option: Some(id.to_owned()) }
    }
    /// Any but this one.
    pub fn other(&self, mode: &str) -> Option<&str> {
        self.ids.iter().find(|id| *id != mode).map(String::as_str)
    }
    pub fn has(&self, mode: &str) -> bool {
        self.ids.iter().any(|id| id == mode)
    }
    /// The mode for a Harness nobody described: one that only looks for `read`, for all else the one in which it asks. What may be
    /// done without the owner is then answered here, so none is trusted to do less than its name says, and one with a name nobody knows
    /// is never taken for the one that asks.
    pub fn guess(&self, permission: Permission, limited: bool) -> Option<&str> {
        let one = |known: &[&str]| known.iter().find_map(|name| self.ids.iter().find(|id| plain(id) == *name));
        let looks = one(&LOOKS);
        if permission == Permission::Read && !limited && looks.is_some() {
            return looks.map(String::as_str);
        }
        one(&USUAL).map(String::as_str)
    }
    /// Whether one of them only looks.
    pub fn looks(&self) -> bool {
        self.ids.iter().any(|id| LOOKS.contains(&&*plain(id)))
    }
    /// The request that changes to this mode.
    pub fn change(&self, session: &str, mode: &str) -> (&'static str, Value) {
        match &self.option {
            Some(option) => ("session/set_config_option", json!({"sessionId": session, "configId": option, "value": mode})),
            None => ("session/set_mode", json!({"sessionId": session, "modeId": mode})),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn modes(ids: &[&str]) -> Modes {
        let all: Vec<Value> = ids.iter().map(|id| json!({"id": id, "name": id})).collect();
        Modes::of(&json!({"modes": {"availableModes": all}}))
    }

    /// The names are those the programs really gave.
    #[test]
    fn the_asking_mode_is_found_among_those_of_many_makers() {
        let copilot = ["agent", "plan", "autopilot"].map(|m| format!("https://agentclientprotocol.com/protocol/session-modes#{m}"));
        let copilot: Vec<&str> = copilot.iter().map(String::as_str).collect();
        for (ids, read, ask) in [
            (&["default", "autoEdit", "yolo", "plan"][..], "plan", "default"),
            (&["plan", "default", "auto-edit", "auto", "yolo"], "plan", "default"),
            (&copilot, copilot[1], copilot[0]),
            (&["auto", "approve", "smart_approve", "chat"], "approve", "approve"),
            (&["agent", "plan", "ask"], "plan", "agent"),
            (&["plan", "act"], "plan", "act"),
        ] {
            let modes = modes(ids);
            assert_eq!(modes.guess(Permission::Read, false), Some(read));
            for permission in [Permission::Ask, Permission::Edits, Permission::Full] {
                assert_eq!(modes.guess(permission, false), Some(ask));
            }
            assert_eq!(modes.guess(Permission::Read, true), Some(ask));
        }
        for free in [&["yolo"][..], &["yolo", "whatever"], &["ask", "accept-edits", "auto-approve"]] {
            assert_eq!(modes(free).guess(Permission::Ask, false), None);
        }
        // How long it thinks is no permission, and is left as it is.
        assert_eq!(modes(&["off", "low", "high"]).guess(Permission::Full, false), None);
    }
    #[test]
    fn modes_that_come_as_an_option() {
        let option =
            json!({"id": "agent", "category": "mode", "currentValue": "build", "options": [{"value": "build"}, {"value": "plan"}]});
        let modes = Modes::of(&json!({"configOptions": [{"id": "model", "category": "model"}, option]}));
        assert!(modes.looks() && modes.has("build"));
        assert_eq!(modes.guess(Permission::Full, false), Some("build"));
        let (method, set) = modes.change("s", "plan");
        assert_eq!((method, &set["configId"], &set["value"]), ("session/set_config_option", &json!("agent"), &json!("plan")));
    }
}
