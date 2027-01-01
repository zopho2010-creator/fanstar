//! This computer as `fan-host` keeps it: which server it belongs to, whether it is connected, and the programs that do the work.
use std::{
    fs,
    io::{BufRead, BufReader},
    os::windows::process::CommandExt,
    path::PathBuf,
    process::{Child, Command, Stdio},
    thread,
};

use serde_json::{Value, json};

use crate::system;

/// No black window for the programs behind this one.
const NO_WINDOW: u32 = 0x0800_0000;

pub struct Computer {
    /// Where the programs are.
    pub bin: PathBuf,
    pub data: PathBuf,
    /// The installer may know a server before this computer belongs to one.
    pub server: Option<String>,
    /// Another folder than the usual one, for trying things out.
    given: Option<String>,
}

/// What `fan-host` says about itself.
#[derive(Default, PartialEq, Clone, Copy)]
pub struct State {
    /// Whether it belongs to somebody.
    pub paired: bool,
    pub connected: bool,
    pub tasks: u64,
}

impl Computer {
    pub fn new(data: Option<String>, from: Option<String>) -> Self {
        let bin = std::env::current_exe().ok().and_then(|p| p.parent().map(ToOwned::to_owned)).unwrap_or_default();
        let folder = data
            .clone()
            .map_or_else(|| PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join("fan-host"), PathBuf::from);
        let mut computer = Self { bin, data: folder, server: None, given: data };
        let kept = computer.read("config.json")["server"].as_str().and_then(crate::address::from_person);
        // One that belongs to a server stays with it, wherever a newer version came from.
        computer.server = if computer.is_paired() { kept.or(from) } else { from.or(kept) };
        computer
    }
    fn read(&self, file: &str) -> Value {
        let text = fs::read_to_string(self.data.join(file)).unwrap_or_default();
        serde_json::from_str(text.trim_start_matches('\u{feff}')).unwrap_or_default()
    }
    pub fn is_paired(&self) -> bool {
        self.data.join("paired").exists()
    }
    pub fn state(&self) -> State {
        let said = self.read("state.json");
        State { paired: self.is_paired(), connected: said["connected"] == true, tasks: said["tasks"].as_u64().unwrap_or(0) }
    }
    /// Which of its owner's computers it is. The server has said so if it has been connected since it was started.
    pub fn id(&self) -> Option<String> {
        self.read("state.json")["id"].as_str().map(ToOwned::to_owned)
    }
    pub fn name() -> String {
        std::env::var("COMPUTERNAME").unwrap_or_default()
    }
    /// The server whose pages are shown, for the next start. `fan-host` reads the same file.
    pub fn choose(&mut self, server: &str) {
        self.server = Some(server.into());
        if !self.is_paired() {
            let mut config = self.read("config.json");
            if !config.is_object() {
                config = json!({});
            }
            config["server"] = json!(server); // what else its owner wrote there stays
            let _ = fs::write(self.data.join("config.json"), config.to_string());
        }
    }

    fn program(&self, name: &str) -> Command {
        let mut command = Command::new(self.bin.join(name));
        command.creation_flags(NO_WINDOW).stdin(Stdio::null()).stderr(Stdio::null());
        command
    }
    /// Asks the server for a code and waits until the owner has allowed it. Every line it says goes to `told`, `Null` at its end.
    pub fn pair(&self, server: &str, told: impl Fn(Value) + Send + 'static) -> Option<Child> {
        let mut command = self.program("fan-host.exe");
        command.args(["pair", "--window", "--server", server]).stdout(Stdio::piped());
        if let Some(data) = &self.given {
            command.args(["--data", data]);
        }
        let mut child = command.spawn().ok()?;
        let out = child.stdout.take()?;
        thread::spawn(move || {
            for line in BufReader::new(out).lines().map_while(Result::ok) {
                if let Ok(said) = serde_json::from_str(&line) {
                    told(said);
                }
            }
            told(Value::Null);
        });
        Some(child)
    }
    /// `fan-watch` runs once however often it is started.
    pub fn work(&self) {
        let mut command = self.program("fan-watch.exe");
        if let Some(data) = &self.given {
            command.args(["--data", data]);
        }
        let _ = command.stdout(Stdio::null()).spawn();
    }
    pub fn rest(&self) {
        system::stop_in(&self.bin, &["fan-watch.exe", "fan-host.exe"]);
        let _ = fs::remove_file(self.data.join("state.json"));
    }
}
