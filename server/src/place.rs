//! The folder of the server, and what is written down there.
use std::{
    fs::{self, File},
    path::{Path, PathBuf},
    process::Stdio,
    time::Duration,
};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use tokio::process::Command;

pub type Res<T> = Result<T, String>;

pub fn text(error: impl std::fmt::Display) -> String {
    error.to_string()
}

/// No black window for the programs behind this one.
const NO_WINDOW: u32 = 0x0800_0000;

/// Kept in `config.json`. Whatever is missing there is as below.
#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// Somebody chose to have the server here. The client reads it as well.
    pub wanted: bool,
    /// The programs in use: a folder below `programs`.
    pub version: Option<String>,
    /// While a newer one is tried out: that version, and the backup from just before. Found at a start, it did not work.
    pub trying: Option<(String, String)>,
    /// Where the pages are, on this computer only.
    pub port: u16,
    pub database_port: u16,
    pub password: String,
    /// The first administrator is there.
    pub settled: bool,
    /// Where phones open the pages, once that was set up.
    pub address: Option<String>,
    pub autostart: bool,
    pub awake: bool,
    pub backup: bool,
    pub backups: PathBuf,
    /// The time of the last one that worked, in milliseconds.
    pub backed_up: i64,
    pub backup_failed: Option<String>,
}
impl Default for Config {
    fn default() -> Self {
        Self {
            wanted: true,
            version: None,
            trying: None,
            port: 0,
            database_port: 0,
            password: String::new(),
            settled: false,
            address: None,
            autostart: true,
            awake: true,
            backup: true,
            backups: PathBuf::new(),
            backed_up: 0,
            backup_failed: None,
        }
    }
}

#[derive(Clone)]
pub struct Place {
    pub root: PathBuf,
    /// Another folder than the usual one: everything stays in it.
    given: bool,
}

impl Place {
    pub fn new(given: Option<PathBuf>) -> Self {
        let usual = || PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join("fan-server");
        Self { given: given.is_some(), root: given.unwrap_or_else(usual) }
    }
    /// Only one per folder. It lasts as long as the file is open.
    pub fn alone(&self) -> Option<File> {
        fs::create_dir_all(self.root.join("logs")).ok()?;
        let lock = File::create(self.root.join("run.lock")).ok()?;
        lock.try_lock().ok()?;
        Some(lock)
    }
    pub fn is_running(&self) -> bool {
        File::open(self.root.join("run.lock")).is_ok_and(|lock| lock.try_lock().is_err())
    }

    /// Where backups may go to another disk by themselves.
    pub fn is_usual(&self) -> bool {
        !self.given
    }
    pub fn programs(&self) -> PathBuf {
        self.root.join("programs")
    }
    pub fn cluster(&self) -> PathBuf {
        self.root.join("database")
    }
    pub fn data(&self) -> PathBuf {
        self.root.join("data")
    }
    /// The same folder by a name in plain letters. PostgreSQL cannot be started from another: it takes its own path for text in
    /// UTF-8, but gets it from Windows in the old letters of the country.
    pub fn plain(&self) -> Res<PathBuf> {
        if self.root.to_string_lossy().is_ascii() {
            return Ok(self.root.clone());
        }
        let link = self.link();
        if fs::canonicalize(&link).ok() != fs::canonicalize(&self.root).ok() {
            let _ = fs::remove_dir(&link); // only one that is empty, or leads somewhere else
            junction::create(&self.root, &link).map_err(|e| format!("无法准备数据库的文件夹：{e}"))?;
        }
        Ok(link)
    }
    fn link(&self) -> PathBuf {
        let name = Sha256::digest(self.root.to_string_lossy().to_lowercase().as_bytes());
        let name: String = name.iter().take(6).map(|b| format!("{b:02x}")).collect();
        PathBuf::from(std::env::var_os("ProgramData").unwrap_or_default()).join(format!("fan-server-{name}"))
    }
    pub fn unlink(&self) {
        if junction::exists(self.link()).unwrap_or(false) {
            let _ = fs::remove_dir(self.link());
        }
    }
    pub fn log(&self, name: &str) -> PathBuf {
        self.root.join("logs").join(name)
    }

    pub fn read(&self, name: &str) -> Value {
        fs::read_to_string(self.root.join(name)).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
    }
    /// Whole or not at all, also when the power goes.
    pub fn write(&self, name: &str, what: &impl Serialize) -> Res<()> {
        write_whole(&self.root.join(name), &serde_json::to_vec_pretty(what).map_err(text)?)
    }
    /// A file that cannot be read is not taken for none: the password of the database is in it.
    pub fn config(&self) -> Res<Config> {
        match fs::read(self.root.join("config.json")) {
            Ok(bytes) => serde_json::from_slice(&bytes).map_err(|e| format!("无法读取服务器设置：{e}")),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Config::default()),
            Err(e) => Err(format!("无法读取服务器设置：{e}")),
        }
    }
}

pub fn write_whole(path: &Path, bytes: &[u8]) -> Res<()> {
    let part = path.with_extension("part");
    let mut file = File::create(&part).map_err(text)?;
    std::io::Write::write_all(&mut file, bytes).map_err(text)?;
    file.sync_all().map_err(text)?;
    drop(file);
    fs::rename(&part, path).map_err(text)
}

/// Letters and digits nobody can guess.
pub fn secret() -> String {
    let mut bytes = [0u8; 24];
    getrandom::fill(&mut bytes).expect("Windows has random numbers");
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Whether nobody listens there.
pub fn is_free(port: u16) -> bool {
    port != 0 && std::net::TcpListener::bind(("127.0.0.1", port)).is_ok()
}
pub fn any_free() -> Res<u16> {
    let there = std::net::TcpListener::bind(("127.0.0.1", 0)).map_err(text)?;
    Ok(there.local_addr().map_err(text)?.port())
}

pub fn program(path: &Path) -> Command {
    let mut command = Command::new(path);
    command.creation_flags(NO_WINDOW).stdin(Stdio::null()).kill_on_drop(true);
    command
}
/// What it said, or why it failed.
pub async fn said(command: Command, long: Duration) -> Res<String> {
    said_into(command, None, long).await
}
/// What it says goes into this file instead.
pub async fn said_into(mut command: Command, out: Option<File>, long: Duration) -> Res<String> {
    command.stdout(out.map_or_else(Stdio::piped, Stdio::from)).stderr(Stdio::piped());
    let child = command.spawn().map_err(text)?;
    let done = tokio::time::timeout(long, child.wait_with_output()).await.map_err(|_| "操作超时".to_owned())?.map_err(text)?;
    if done.status.success() {
        return Ok(String::from_utf8_lossy(&done.stdout).into_owned());
    }
    let why = String::from_utf8_lossy(&done.stderr);
    Err(why.trim().lines().last().filter(|l| !l.is_empty()).unwrap_or("程序意外结束").to_owned())
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// A folder of its own for one test, with letters every program here has to manage.
    pub struct Temp(pub PathBuf);
    impl Temp {
        pub fn new() -> Self {
            let folder = std::env::temp_dir().join(format!("繁星 {}", secret()));
            fs::create_dir_all(&folder).unwrap();
            Self(folder)
        }
    }
    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn a_broken_file_is_not_taken_for_a_new_start() {
        let temp = Temp::new();
        let place = Place::new(Some(temp.0.clone()));
        assert!(place.config().unwrap().autostart);
        place.write("config.json", &Config { port: 8800, awake: false, ..Config::default() }).unwrap();
        let kept = place.config().unwrap();
        assert_eq!((kept.port, kept.awake, kept.backup), (8800, false, true));
        fs::write(temp.0.join("config.json"), "{\"port\":").unwrap();
        assert!(place.config().is_err());
    }

    #[test]
    fn the_folder_has_a_name_in_plain_letters_too() {
        let temp = Temp::new();
        let place = Place::new(Some(temp.0.clone()));
        fs::write(temp.0.join("x"), "1").unwrap();
        for _ in 0..2 {
            let plain = place.plain().unwrap();
            assert!(plain.to_string_lossy().is_ascii());
            assert_eq!(fs::read_to_string(plain.join("x")).unwrap(), "1");
        }
        place.unlink();
        assert!(!place.link().exists() && temp.0.join("x").exists());
    }

    #[test]
    fn there_is_one_per_folder() {
        let temp = Temp::new();
        let place = Place::new(Some(temp.0.clone()));
        assert!(!place.is_running());
        let first = place.alone();
        assert!(first.is_some() && place.alone().is_none() && place.is_running());
        drop(first);
        assert!(!place.is_running());
    }
}
