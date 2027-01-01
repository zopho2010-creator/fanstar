//! The gateway as it runs here: only this computer can reach it, and it ends when nobody holds its input any more.
use std::{fs, path::Path, process::Stdio, time::Duration};

use serde_json::Value;
use time::UtcOffset;
use tokio::process::{Child, Command};

use crate::place::{Config, Place, Res, program, text};

pub struct Gateway {
    child: Child,
    port: u16,
}

/// What the gateway is told about the one that looks after it, and who may make the first account.
pub struct Keys<'a> {
    pub keeper: &'a str,
    pub key: &'a str,
    pub setup: &'a str,
}

fn command(place: &Place, programs: &Path, config: &Config, database: &str, keys: &Keys<'_>) -> Command {
    let mut command = program(&programs.join("fan-gateway.exe"));
    for (name, _) in std::env::vars_os().filter(|(n, _)| n.to_string_lossy().starts_with("FAN_")) {
        command.env_remove(name);
    }
    let clock = UtcOffset::current_local_offset().map_or(480, UtcOffset::whole_minutes);
    command.args(["--port", &config.port.to_string()]).current_dir(&place.root);
    command.env("FAN_DATABASE_URL", database).env("FAN_DATA_DIR", place.data()).env("FAN_CLOCK", clock.to_string());
    command.env("FAN_WEB_DIST", programs.join("web")).env("FAN_HOST_DIST", programs.join("clients"));
    command.env("FAN_ORIGINS", config.address.as_deref().unwrap_or_default()).env("FAN_PROXIES", "127.0.0.1,::1");
    command.env("FAN_KEEPER", keys.keeper).env("FAN_KEEPER_KEY", keys.key).env("FAN_SETUP_KEY", keys.setup);
    command
}

impl Gateway {
    /// It answers when this returns.
    pub async fn start(place: &Place, programs: &Path, config: &Config, database: &str, keys: &Keys<'_>) -> Res<Self> {
        let log = place.log("gateway.log");
        if fs::metadata(&log).is_ok_and(|m| m.len() > 10 << 20) {
            let _ = fs::rename(&log, log.with_extension("old.log"));
        }
        let out = fs::File::options().create(true).append(true).open(&log).map_err(text)?;
        let mut command = command(place, programs, config, database, keys);
        command.stdin(Stdio::piped()).stdout(Stdio::null()).stderr(out);
        let child = command.spawn().map_err(|e| format!("繁星无法启动：{e}"))?;
        let mut gateway = Self { child, port: config.port };
        for _ in 0..240 {
            if gateway.ended() {
                return Err(format!("繁星无法启动，详情见 {}", log.display()));
            }
            if gateway.get("/api/health").await.is_some_and(|said| said["ok"] == true) {
                return Ok(gateway);
            }
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
        gateway.stop().await;
        Err("繁星启动超时".into())
    }
    pub fn ended(&mut self) -> bool {
        !matches!(self.child.try_wait(), Ok(None))
    }
    pub async fn get(&self, path: &str) -> Option<Value> {
        let http = reqwest::Client::builder().no_proxy().timeout(Duration::from_secs(5)).build().ok()?;
        let answer = http.get(format!("http://127.0.0.1:{}{path}", self.port)).send().await.ok()?;
        serde_json::from_slice(&answer.bytes().await.ok()?).ok()
    }
    pub async fn stop(&mut self) {
        drop(self.child.stdin.take());
        if tokio::time::timeout(Duration::from_secs(15), self.child.wait()).await.is_err() {
            let _ = self.child.kill().await;
        }
    }
}
