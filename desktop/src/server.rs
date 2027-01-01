//! This computer as the server: `fan-server` does it, whether a window is open or not, and writes down how it is.
use std::{
    cell::{Cell, RefCell},
    fs,
    os::windows::process::CommandExt,
    path::PathBuf,
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

use serde_json::{Value, json};

const NO_WINDOW: u32 = 0x0800_0000;
const PROGRAM: &str = "fan-server.exe";

pub struct Server {
    bin: PathBuf,
    data: PathBuf,
    /// Another folder than the usual one, for trying things out.
    given: Option<PathBuf>,
    /// Where the installer lay: the programs of the server may lie there too.
    beside: Option<String>,
    child: RefCell<Option<Child>>,
    /// Not started again before.
    next: Cell<Option<Instant>>,
}

impl Server {
    /// `computer`: the other folder given for this computer, if any.
    pub fn new(bin: PathBuf, computer: Option<&str>, beside: Option<String>) -> Self {
        let given = computer.map(|c| PathBuf::from(c).join("server"));
        let usual = || PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join("fan-server");
        Self { bin, data: given.clone().unwrap_or_else(usual), given, beside, child: RefCell::default(), next: Cell::default() }
    }
    fn read(&self, file: &str) -> Value {
        fs::read_to_string(self.data.join(file)).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
    }
    /// Somebody chose to have the server here.
    pub fn is_here(&self) -> bool {
        self.read("config.json")["wanted"] == true
    }
    pub fn starts_with_windows(&self) -> bool {
        self.read("config.json")["autostart"] != false
    }
    /// Where its pages are on this computer, once a port was chosen.
    pub fn address(&self) -> Option<String> {
        let port = self.read("config.json")["port"].as_u64().filter(|p| *p > 0)?;
        Some(format!("http://127.0.0.1:{port}"))
    }
    pub fn state(&self) -> Value {
        let said = self.read("state.json");
        if said.is_object() { said } else { json!({"at": "fetch", "percent": 0}) }
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut command = Command::new(self.bin.join(PROGRAM));
        command.args(args).creation_flags(NO_WINDOW).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        if let Some(data) = &self.given {
            command.arg("--data").arg(data);
        }
        command
    }
    /// Starts it unless it runs. It is asked for often, so that one that has ended comes back. False: the program is not there.
    pub fn work(&self) -> bool {
        if !self.bin.join(PROGRAM).exists() {
            return false;
        }
        let mut child = self.child.borrow_mut();
        if child.as_mut().is_some_and(|c| matches!(c.try_wait(), Ok(None))) || self.next.get().is_some_and(|at| at > Instant::now()) {
            return true;
        }
        let mut command = self.command(&["run"]);
        if let Some(beside) = &self.beside {
            command.args(["--beside", beside]);
        }
        *child = command.spawn().ok();
        self.next.set(Some(Instant::now() + Duration::from_secs(10)));
        true
    }
    /// Returns once everything is written. `forget`: nobody wanted it after all.
    pub fn rest(&self, forget: bool) {
        let mut command = self.command(&["stop"]);
        if forget {
            command.arg("--forget");
        }
        let _ = command.status();
        // One that had only just begun did not hear of it.
        if let Some(mut child) = self.child.borrow_mut().take()
            && !matches!(child.try_wait(), Ok(Some(_)))
        {
            let _ = child.kill();
            let _ = child.wait();
        }
        self.next.set(None);
    }
}

/// For the installer: ends the one of this user, whose program is about to be exchanged.
pub fn stop_in(bin: &std::path::Path) {
    if bin.join(PROGRAM).exists() {
        Server::new(bin.to_owned(), None, None).rest(false);
    }
}
