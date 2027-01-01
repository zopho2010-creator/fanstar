//! Opening a room: whose folders it may use, its door, and the port in it that leads to the door.
use std::{
    collections::HashMap,
    env,
    ffi::OsString,
    io::Write,
    path::{Path, PathBuf},
    process::Stdio,
    sync::Arc,
    time::Duration,
};

use tokio::{
    io::{AsyncBufReadExt, BufReader, copy_bidirectional},
    net::{TcpListener, windows::named_pipe::ClientOptions},
    process::{Child, Command},
    sync::Mutex,
    task::JoinHandle,
    time::{sleep, timeout},
};

use super::{Inside, Plan, ROOM, door::Door, ordinary, win};
use crate::{
    proc,
    setup::{Res, home, plain, random_hex, sha256, text},
};

const PROGRAMS: &str = "fan.programs";
/// `ERROR_PIPE_BUSY`: the next one is made in a moment.
const BUSY: i32 = 231;

/// Open as long as this is kept.
pub struct Room {
    /// How the door is called from inside.
    pub address: String,
    pub inside: Inside,
    relay: Child,
    doors: JoinHandle<()>,
}
impl Drop for Room {
    fn drop(&mut self) {
        self.doors.abort();
        let _ = self.relay.start_kill();
        // Windows keeps its note as long as something still ends in there. What is left is for `tidy`.
        let name = std::mem::take(&mut self.inside.name);
        std::thread::spawn(move || {
            for _ in 0..20 {
                std::thread::sleep(Duration::from_millis(250));
                if win::forget(&name) {
                    break;
                }
            }
        });
    }
}
/// Of one data folder: another copy of this program may have rooms of its own.
fn rooms_of(data: &Path) -> String {
    format!("fan.room.{}.", &sha256(data.to_string_lossy().to_lowercase().as_bytes())[..8])
}
/// Windows keeps a note of every room. Those of a program that did not end properly are left over.
pub fn tidy(data: &Path) {
    let notes = env::var_os("LOCALAPPDATA").map(|l| PathBuf::from(l).join("Packages"));
    let begins = rooms_of(data);
    for note in notes.and_then(|n| std::fs::read_dir(n).ok()).into_iter().flatten().flatten() {
        let name = note.file_name().to_string_lossy().to_string();
        if name.starts_with(&begins) {
            win::forget(&name);
        }
    }
}

fn key_of(kind: &str, what: &str) -> String {
    format!("fan.{kind}.{}", &sha256(what.to_lowercase().as_bytes())[..32])
}
/// The folder of the user, what programs keep in it for themselves, and everything around that.
fn is_private(folder: &Path, home: &Path, data: &Path) -> bool {
    let lower = |p: &Path| PathBuf::from(plain(&p.canonicalize().unwrap_or_else(|_| p.to_owned())).to_string_lossy().to_lowercase());
    let (folder, home, data) = (lower(folder), lower(home), lower(data));
    if folder.starts_with(&data) {
        // Only what is made for one chat.
        return !["bots", "worktrees", "kits"].iter().any(|own| folder.starts_with(data.join(own)) && folder != data.join(own));
    }
    let first =
        folder.strip_prefix(&home).ok().and_then(|rest| rest.components().next()).map(|c| c.as_os_str().to_string_lossy().to_string());
    home.starts_with(&folder) || data.starts_with(&folder) || first.is_some_and(|f| f.starts_with('.') || f == "appdata")
}
/// Every folder has a key of its own, so what a room may read ends as soon as it is not given that key any more.
fn unlock(plan: &Plan) -> Res<Vec<String>> {
    let mut keys = vec![PROGRAMS.to_owned()];
    win::open(&super::this_program().map_err(text)?, PROGRAMS, false)?;
    for part in &plan.parts {
        win::open(part, PROGRAMS, false)?;
    }
    let own = key_of("own", &plan.id);
    for folder in [&plan.home].into_iter().chain(&plan.write) {
        std::fs::create_dir_all(folder).map_err(text)?;
        win::open(folder, &own, true)?;
    }
    keys.push(own);
    for folder in &plan.read {
        let real = folder.canonicalize().map_err(|e| format!("{}：{e}", folder.display()))?;
        if is_private(&plain(&real), &home(), &plan.data) {
            return Err(format!("{} 包含电脑上的登录信息，不能开放给群成员，请选择其他目录", folder.display()));
        }
        let key = key_of("folder", &real.to_string_lossy());
        win::open(folder, &key, false)?;
        keys.push(key);
    }
    Ok(keys)
}

impl Room {
    pub async fn open(plan: Plan) -> Res<Self> {
        let name = format!("{}{}", rooms_of(&plan.data), random_hex(12)?);
        let (keys, plan) = tokio::task::spawn_blocking(move || unlock(&plan).map(|keys| (keys, plan))).await.map_err(text)??;
        // Windows gives everything in a room this folder for temporary files, below the one meant for programs, and does not make it.
        // The name is another one each time, so what is left of the last is of no use to anybody.
        let kept = plan.home.join("Packages");
        let _ = std::fs::remove_dir_all(&kept);
        std::fs::create_dir_all(kept.join(&name).join("AC").join("Temp")).map_err(text)?;
        let word = random_hex(16)?;
        let pipe = format!(r"\\.\pipe\fan-door-{}", random_hex(16)?);
        let guard = win::Guard::new(&win::who(&name)?)?;
        let http = reqwest::Client::builder().redirect(reqwest::redirect::Policy::none()).connect_timeout(Duration::from_secs(20));
        let door = Arc::new(Door {
            ask: plan.ask,
            renew: plan.renew,
            renewing: Mutex::new(()),
            tools: Mutex::new(plan.tools),
            http: http.build().map_err(text)?,
            word: word.clone(),
        });
        let mut next = guard.pipe(&pipe, true).map_err(text)?;
        let at = pipe.clone();
        let doors = tokio::spawn(async move {
            while next.connect().await.is_ok() {
                let Ok(another) = guard.pipe(&at, false) else { break };
                tokio::spawn(door.clone().serve(std::mem::replace(&mut next, another)));
            }
        });
        let own = super::this_program().map_err(text)?;
        let inside = Inside { name, keys, program: own.clone(), home: plan.home };
        let mut relay = Command::new(own);
        relay.args(["relay", &pipe]).env_clear().envs(ordinary()).env(ROOM, inside.told()).current_dir(&inside.home);
        proc::hidden(&mut relay).stdout(Stdio::piped()).stderr(Stdio::piped());
        let mut relay = proc::start(relay).await.map_err(text)?;
        let mut said = String::new();
        if let Some(out) = relay.stdout.take() {
            let _ = timeout(Duration::from_secs(30), BufReader::new(out).read_line(&mut said)).await;
        }
        let Ok(port) = said.trim().parse::<u16>() else {
            let mut why = String::new();
            if let Some(err) = relay.stderr.take() {
                let _ = timeout(Duration::from_secs(2), BufReader::new(err).read_line(&mut why)).await;
            }
            let end =
                timeout(Duration::from_secs(2), relay.wait()).await.ok().and_then(Result::ok).and_then(|s| s.code()).unwrap_or_default();
            return Err(format!("沙箱未能启动：{} {end:#x}", why.trim()));
        };
        let inside = Inside { program: plan.program, ..inside };
        Ok(Self { address: format!("http://127.0.0.1:{port}/{word}"), inside, relay, doors })
    }
}

/// Inside: a port of the room, since no Harness can be told to use a pipe. It ends with the room.
pub async fn relay(pipe: &str) -> Res<()> {
    let port = TcpListener::bind("127.0.0.1:0").await.map_err(text)?;
    println!("{}", port.local_addr().map_err(text)?.port());
    std::io::stdout().flush().map_err(text)?;
    loop {
        let (mut asks, _) = port.accept().await.map_err(text)?;
        let pipe = pipe.to_owned();
        tokio::spawn(async move {
            for _ in 0..200 {
                match ClientOptions::new().open(&pipe) {
                    Ok(mut door) => return drop(copy_bidirectional(&mut asks, &mut door).await),
                    Err(e) if e.raw_os_error() == Some(BUSY) => sleep(Duration::from_millis(20)).await,
                    Err(_) => return,
                }
            }
        });
    }
}

/// In place of the program: starts it inside. What it is given as variables was chosen by whoever started this; the folders of the
/// user are replaced here, for whatever is in between needs the real ones.
pub fn enter(told: &str) -> Res<i32> {
    let inside: Inside = serde_json::from_str(told).map_err(text)?;
    let home = &inside.home;
    let mut all: HashMap<OsString, OsString> = env::vars_os().filter(|(n, _)| !named(n, &["FAN_ROOM", "USERNAME", "USERDOMAIN"])).collect();
    let system = PathBuf::from(env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into())).join("System32");
    let mut path = vec![system.clone(), system.join("WindowsPowerShell\\v1.0")];
    path.extend(inside.program.parent().map(Path::to_owned));
    let own: [(&str, OsString); 5] = [
        ("PATH", env::join_paths(path).map_err(text)?),
        ("HOME", home.into()),
        ("USERPROFILE", home.into()),
        ("APPDATA", home.into()),
        ("LOCALAPPDATA", home.into()),
    ];
    let replaced = own.each_ref().map(|(n, _)| *n);
    all.retain(|n, _| !named(n, &replaced) && !named(n, &["HOMEDRIVE", "HOMEPATH", "TMPDIR"]));
    all.extend(own.map(|(n, v)| (n.into(), v)));
    let mut all: Vec<_> = all.into_iter().collect();
    all.sort_by_key(|(n, _)| n.to_string_lossy().to_uppercase()); // as Windows wants them
    win::enter(&inside, &all)
}
fn named(name: &OsString, all: &[&str]) -> bool {
    all.iter().any(|n| name.eq_ignore_ascii_case(n))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_with_logins_is_not_opened() {
        let (home, data) = (Path::new(r"C:\Users\a"), Path::new(r"C:\Users\a\AppData\Local\fan-host"));
        let private = |folder: &str| is_private(Path::new(folder), home, data);
        for folder in [r"C:\", r"C:\Users", r"C:\users\A", r"C:\Users\a\.ssh", r"C:\Users\a\.codex\x", r"C:\Users\a\AppData\Roaming"] {
            assert!(private(folder), "{folder}");
        }
        for folder in [
            r"C:\Users\a\AppData\Local\fan-host",
            r"C:\Users\a\AppData\Local\fan-host\bots",
            r"C:\Users\a\AppData\Local\fan-host\files\s_1",
        ] {
            assert!(private(folder), "{folder}");
        }
        for folder in [r"C:\Users\a\code", r"C:\Users\ab", r"D:\work", r"C:\Users\a\AppData\Local\fan-host\bots\b\groups\c"] {
            assert!(!private(folder), "{folder}");
        }
    }
}
