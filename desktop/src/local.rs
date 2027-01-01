//! The page this program has itself: before there is a server to show, and while it cannot be reached.
use serde_json::{Value, json};

pub const PAGE: &str = include_str!("local.html");
/// Windows gives pages of a scheme of ours this address.
pub const ORIGIN: &str = "http://fan.localhost";

#[derive(Clone)]
pub enum Stage {
    /// Somebody else's server, or this computer?
    Choose,
    /// Which server?
    Ask { wrong: &'static str },
    /// This computer becomes the server; how far that is comes from `fan-server`.
    Making { said: Value },
    /// The pages of this server, as soon as it answers.
    Here { server: String },
}

impl Stage {
    pub fn server(&self) -> Option<&str> {
        match self {
            Self::Choose | Self::Ask { .. } | Self::Making { .. } => None,
            Self::Here { server } => Some(server),
        }
    }
    /// For `stage()` in the page. `other`: another server may still be chosen.
    pub fn told(&self, other: bool) -> Value {
        match self {
            Self::Choose => json!({"at": "choose"}),
            Self::Ask { wrong } => json!({"at": "ask", "wrong": wrong, "other": true}),
            Self::Making { said } => json!({"at": "making", "said": said}),
            Self::Here { server } => json!({"at": "wait", "reach": server, "other": other}),
        }
    }
}
