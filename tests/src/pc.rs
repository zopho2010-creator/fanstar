use std::{
    fs,
    path::PathBuf,
    process::{Child, Command, Stdio},
    sync::Mutex,
};

use serde_json::{Value, json};

use crate::{Page, program, random, until};

/// The real computer program, with a Harness without a model.
pub struct Pc {
    pub id: String,
    pub folder: PathBuf,
    pub child: Mutex<Option<Child>>,
    /// With the programs and accounts this computer has. Only trials started by hand do that: they use up quota.
    real: bool,
}
impl Drop for Pc {
    fn drop(&mut self) {
        self.kill();
        if std::thread::panicking() {
            eprintln!("---- the computer said\n{}", fs::read_to_string(self.folder.join("data/host.log")).unwrap_or_default());
        }
    }
}
impl Pc {
    pub async fn plug_in(owner: &Page, i: usize) -> Self {
        let pc = Self::pair(owner, i, false).await;
        let id = &pc.id;
        owner
            .until("its Harness", |s| {
                s.machines.get(id)?["harnesses"].as_array()?.iter().find(|h| h["id"] == "mock" && h["state"] == "ready").map(drop)
            })
            .await;
        let only_mock = owner.state().machines[id]["harnesses"].as_array().unwrap().len() == 1;
        assert!(only_mock, "a test must not start a real Harness");
        pc
    }
    /// With a real Harness; waits until it is found, in whatever state.
    pub async fn real(owner: &Page, harness: &str) -> (Self, Value) {
        let pc = Self::pair(owner, 0, true).await;
        let found = until("the program", 90, || pc.harness(owner, harness).filter(|h| h["state"] != "checking")).await;
        (pc, found)
    }
    pub fn harness(&self, owner: &Page, id: &str) -> Option<Value> {
        owner.state().machines.get(&self.id)?["harnesses"].as_array()?.iter().find(|h| h["id"] == *id).cloned()
    }
    async fn pair(owner: &Page, i: usize, real: bool) -> Self {
        let folder = owner.world.folder.join(format!("pc-{:x}", random() as u32));
        fs::create_dir_all(folder.join("project")).unwrap();
        let pc = Self { id: String::new(), folder, child: Mutex::default(), real };
        pc.run(&owner.world.url(i));
        let said = pc.folder.join("out.txt");
        let code = until("a code", 20, || {
            let text = fs::read_to_string(&said).ok()?;
            text.lines()
                .map(|l| l.replace(' ', ""))
                .find(|l| l.len() == 8 && l.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit()))
        });
        let code = code.await;
        let id = owner.post(&format!("/pairings/{code}"), json!({})).await["id"].as_str().unwrap().to_owned();
        // The window on this computer finds out which one it is.
        let state = until("its own id", 10, || {
            serde_json::from_str::<Value>(&fs::read_to_string(pc.folder.join("data/state.json")).ok()?).ok().filter(|s| s["id"].is_string())
        });
        assert_eq!(state.await["id"], json!(id));
        // `Pc` has a drop, so it is taken apart by hand.
        let (folder, child) = (pc.folder.clone(), pc.child.lock().unwrap().take());
        Self { id, folder, child: Mutex::new(child), real }
    }
    pub fn run(&self, server: &str) {
        let out = fs::File::options().create(true).append(true).open(self.folder.join("out.txt")).unwrap();
        self.start(&program("fan-host"), server, out);
    }
    /// As the installer leaves it: in a folder of its own, looked after by `fan-watch`, which has `trial` seconds of patience.
    pub fn install(&self, server: &str, trial: u32) -> PathBuf {
        self.kill();
        let folder = self.folder.join("installed");
        fs::create_dir_all(folder.join("adapters")).unwrap();
        for name in ["fan-host", "fan-watch"] {
            let file = program(name);
            fs::write(folder.join(file.file_name().unwrap()), [&fs::read(&file).unwrap()[..], b"old"].concat()).unwrap();
            #[cfg(unix)]
            fs::set_permissions(folder.join(name), std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
        }
        fs::write(folder.join("adapters/package-lock.json"), "{}").and_then(|()| fs::write(folder.join("adapters/ready"), "")).unwrap();
        let mut command = Command::new(folder.join(program("fan-watch").file_name().unwrap()));
        command.env("FAN_TRIAL_SECS", trial.to_string());
        self.spawn(command, server, Stdio::null());
        folder
    }
    fn start(&self, file: &std::path::Path, server: &str, out: fs::File) {
        self.spawn(Command::new(file), server, out.into());
    }
    fn spawn(&self, mut command: Command, server: &str, out: Stdio) {
        command.args(["--server", server, "--name", "测试电脑", "--data"]).arg(self.folder.join("data"));
        command.stdin(Stdio::null()).stdout(out).stderr(Stdio::inherit());
        if !self.real {
            command.env("FAN_MOCK", program("fan-mock")).env("FAN_ONLY_MOCK", "1").env("FAN_MOCK_HOME", self.folder.join("home"));
        }
        *self.child.lock().unwrap() = Some(command.spawn().unwrap());
    }
    pub fn kill(&self) {
        if let Some(mut child) = self.child.lock().unwrap().take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
    /// The settings of whoever uses this computer: `skills/`, `mcp.json`, `apps.json`.
    pub fn home(&self, file: &str, text: &str) {
        let file = self.folder.join("home").join(file);
        fs::create_dir_all(file.parent().unwrap()).and_then(|()| fs::write(file, text)).unwrap();
    }
    pub fn project(&self) -> String {
        self.folder.join("project").to_string_lossy().into()
    }
}
