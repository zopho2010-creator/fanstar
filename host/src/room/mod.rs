//! Where a Harness works for somebody who may only look: a room of its own, kept shut by the system and not by the good will of
//! the Harness. Inside are the folder of this chat, to be read, and the files of this conversation. Outside stay all other files,
//! the login of the owner, and the network: there is one door, and `door` answers it.
//!
//! The Harness is started through this program: `fan-host` with `FAN_ROOM` set takes the place of its program and starts that one
//! inside. So programs that only translate, and start the real one themselves, work as ever.
#[cfg(windows)]
pub mod door;
#[cfg_attr(not(windows), path = "none.rs")]
pub mod open;
#[cfg(windows)]
mod win;

use std::{path::PathBuf, pin::Pin};

use serde::{Deserialize, Serialize};

use crate::tools::Tools;

pub use open::Room;

pub const ROOM: &str = "FAN_ROOM";
/// Whether there are rooms on this system.
pub const HERE: bool = cfg!(windows);

/// What this program is told when it has to start another one inside.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Inside {
    pub name: String,
    pub keys: Vec<String>,
    pub program: PathBuf,
    /// All that the program takes for the folder of its user.
    pub home: PathBuf,
}
impl Inside {
    pub fn told(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }
}

/// What every program needs to run at all. Whatever else is set on a computer may be a key of its owner, and is not for work that
/// somebody else asked for.
const ORDINARY: [&str; 44] = [
    "ALLUSERSPROFILE",
    "ALL_PROXY",
    "APPDATA",
    "COMMONPROGRAMFILES",
    "COMMONPROGRAMFILES(X86)",
    "COMMONPROGRAMW6432",
    "COMSPEC",
    "HOME",
    "HOMEDRIVE",
    "HOMEPATH",
    "HTTPS_PROXY",
    "HTTP_PROXY",
    "LANG",
    "LC_ALL",
    "LC_CTYPE",
    "LOCALAPPDATA",
    "LOGNAME",
    "NODE_EXTRA_CA_CERTS",
    "NO_PROXY",
    "NUMBER_OF_PROCESSORS",
    "OS",
    "PATH",
    "PATHEXT",
    "PROCESSOR_ARCHITECTURE",
    "PROCESSOR_IDENTIFIER",
    "PROGRAMDATA",
    "PROGRAMFILES",
    "PROGRAMFILES(X86)",
    "PROGRAMW6432",
    "PUBLIC",
    "SHELL",
    "SSL_CERT_DIR",
    "SSL_CERT_FILE",
    "SYSTEMDRIVE",
    "SYSTEMROOT",
    "TEMP",
    "TMP",
    "TMPDIR",
    "TZ",
    "USER",
    "USERDOMAIN",
    "USERNAME",
    "USERPROFILE",
    "WINDIR",
];
pub fn is_ordinary(name: &std::ffi::OsStr) -> bool {
    let name = name.to_string_lossy().to_uppercase();
    name.starts_with("XDG_") || ORDINARY.contains(&&*name)
}
#[cfg(windows)]
pub fn ordinary() -> impl Iterator<Item = (std::ffi::OsString, std::ffi::OsString)> {
    std::env::vars_os().filter(|(name, _)| is_ordinary(name))
}

/// Whom a Harness asks for its answers, and as whom.
#[cfg_attr(not(windows), allow(dead_code))]
pub struct Provider {
    pub base: String,
    /// What it may ask for there. The account of the owner has more to tell than a room should know.
    pub paths: &'static [&'static str],
    pub headers: Vec<(&'static str, String)>,
}
/// Looked up for every question: logins are renewed by the programs of the owner in between.
pub type Ask = Box<dyn Fn() -> Result<Provider, String> + Send + Sync>;
/// The program of the owner is asked about its account: it renews the login by itself.
pub type Renew = Box<dyn Fn() -> Pin<Box<dyn Future<Output = ()> + Send>> + Send + Sync>;

#[cfg_attr(not(windows), allow(dead_code))]
pub struct Plan {
    /// The conversation it is for.
    pub id: String,
    pub program: PathBuf,
    /// What the program needs of itself: files, or folders with everything in them.
    pub parts: Vec<PathBuf>,
    pub home: PathBuf,
    pub read: Vec<PathBuf>,
    pub write: Vec<PathBuf>,
    /// The folder of this program: only what is made for a chat is ever opened of it.
    pub data: PathBuf,
    pub ask: Ask,
    pub renew: Renew,
    pub tools: Tools,
}
/// `fan-host`. A test is another program.
pub fn this_program() -> std::io::Result<PathBuf> {
    #[cfg(test)]
    if let Some(given) = std::env::var_os("FAN_HOST_PROGRAM") {
        return Ok(given.into());
    }
    std::env::current_exe()
}
#[cfg(all(test, windows))]
mod trial;
