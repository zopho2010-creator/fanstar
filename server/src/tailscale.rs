//! The address phones can open, without a domain: Tailscale's own program is asked for everything, and only the one entry that
//! belongs to us is ever changed.
use std::{path::PathBuf, process::Stdio, time::Duration};

use serde::Serialize;
use serde_json::Value;
use tokio::{
    io::{AsyncBufReadExt, AsyncRead, BufReader},
    process::Command,
};

use crate::place::{Res, program, said, text};

const SHORT: Duration = Duration::from_secs(15);
/// Somebody may have to sign in or agree to something in their browser first.
const PATIENT: Duration = Duration::from_secs(10 * 60);
/// Another program may have the usual one already.
const PORTS: [u16; 3] = [443, 8443, 10443];

#[derive(Serialize, Default, Clone, PartialEq, Debug)]
pub struct State {
    pub installed: bool,
    pub signed_in: bool,
    /// The name of this computer among the others.
    #[serde(skip)]
    pub name: String,
}

/// `FAN_TAILSCALE`: another program in its place, for trying things out.
fn tool() -> Option<PathBuf> {
    if let Some(given) = std::env::var_os("FAN_TAILSCALE") {
        return Some(PathBuf::from(given)).filter(|p| p.is_file());
    }
    let usual = std::env::var_os("ProgramFiles").map(|p| PathBuf::from(p).join("Tailscale"));
    let path = std::env::var_os("PATH").unwrap_or_default();
    usual.into_iter().chain(std::env::split_paths(&path)).map(|p| p.join("tailscale.exe")).find(|p| p.is_file())
}
fn command(args: &[&str]) -> Res<Command> {
    let mut command = program(&tool().ok_or("这台电脑没有安装 Tailscale")?);
    command.args(args);
    Ok(command)
}

pub async fn state() -> State {
    if tool().is_none() {
        return State::default();
    }
    let status = async { said(command(&["status", "--json"])?, SHORT).await };
    read(&status.await.ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default())
}
fn read(status: &Value) -> State {
    let name = status["Self"]["DNSName"].as_str().unwrap_or_default().trim_end_matches('.').to_owned();
    State { installed: true, signed_in: status["BackendState"] == "Running" && !name.is_empty(), name }
}

/// Connects, and signs in where that is needed. `page`: what has to be opened in a browser for it.
pub async fn sign_in(page: impl Fn(String)) -> Res<()> {
    watched(command(&["up"])?, page).await
}

/// The address leads to this port from now on, also after a restart of the computer.
pub async fn open(port: u16, page: impl Fn(String)) -> Res<String> {
    let there: Value = serde_json::from_str(&said(command(&["serve", "status", "--json"])?, SHORT).await?).unwrap_or_default();
    let https = PORTS.into_iter().find(|https| is_free_for(&there, *https, port)).ok_or("Tailscale 的网址已被其他程序占用")?;
    watched(command(&["serve", "--bg", &format!("--https={https}"), &target(port)])?, page).await?;
    let name = state().await.name;
    if name.is_empty() {
        return Err("Tailscale 没有给出这台电脑的网址".into());
    }
    Ok(if https == 443 { format!("https://{name}") } else { format!("https://{name}:{https}") })
}
/// Whether an address from before still does: the computer may have another name, or somebody took the entry away.
pub async fn leads_here(address: &str, name: &str, port: u16) -> bool {
    let https = port_of(address);
    let status = async { said(command(&["serve", "status", "--json"])?, SHORT).await };
    let there: Value = status.await.ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    let host = address.trim_start_matches("https://").split(':').next().unwrap_or_default();
    host == name && !there["TCP"][https.to_string()].is_null() && is_free_for(&there, https, port)
}
fn port_of(address: &str) -> u16 {
    address.rsplit_once(':').and_then(|(_, p)| p.parse().ok()).unwrap_or(443)
}
/// Takes our entry away again and leaves the others.
pub async fn close(address: &str) {
    let https = port_of(address);
    if let Ok(command) = command(&["serve", &format!("--https={https}"), "off"]) {
        let _ = said(command, SHORT).await;
    }
}
fn target(port: u16) -> String {
    format!("http://127.0.0.1:{port}")
}
/// Nothing is there, or only what we put there before.
fn is_free_for(status: &Value, https: u16, port: u16) -> bool {
    if status["TCP"][https.to_string()].is_null() {
        return true;
    }
    let end = format!(":{https}");
    let sites: Vec<&Value> =
        status["Web"].as_object().into_iter().flatten().filter(|(name, _)| name.ends_with(&end)).map(|(_, v)| v).collect();
    !sites.is_empty()
        && sites.iter().all(|site| {
            site["Handlers"]
                .as_object()
                .is_some_and(|all| all.len() == 1 && all.get("/").is_some_and(|h| h["Proxy"] == target(port).as_str()))
        })
}

/// It says which page to open and waits until somebody has done so.
async fn watched(mut command: Command, page: impl Fn(String)) -> Res<()> {
    let mut child = command.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(text)?;
    let (tell, mut told) = tokio::sync::mpsc::unbounded_channel::<String>();
    fn listen(out: impl AsyncRead + Unpin + Send + 'static, tell: tokio::sync::mpsc::UnboundedSender<String>) {
        tokio::spawn(async move {
            let mut lines = BufReader::new(out).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                let _ = tell.send(line);
            }
        });
    }
    if let Some(out) = child.stdout.take() {
        listen(out, tell.clone());
    }
    if let Some(out) = child.stderr.take() {
        listen(out, tell);
    }
    let mut last = String::new();
    let done = tokio::time::timeout(PATIENT, async {
        while let Some(line) = told.recv().await {
            match page_in(&line) {
                Some(url) => page(url),
                None if !line.trim().is_empty() => last = line.trim().to_owned(),
                None => {}
            }
        }
        child.wait().await
    });
    match done.await {
        Err(_) => Err("等待超时，请重试".into()),
        Ok(Ok(status)) if status.success() => Ok(()),
        Ok(_) if last.is_empty() => Err("Tailscale 操作失败，请重试".into()),
        Ok(_) => Err(format!("Tailscale：{last}")),
    }
}
/// Only pages of Tailscale itself.
fn page_in(line: &str) -> Option<String> {
    let url = line.split_whitespace().find(|w| w.starts_with("https://"))?;
    let host = url["https://".len()..].split(['/', '?', '#', ':']).next()?;
    (host == "tailscale.com" || host.ends_with(".tailscale.com")).then(|| url.to_owned())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn it_is_signed_in_only_when_it_runs_and_has_a_name() {
        let of = |state: &str, name: &str| read(&json!({"BackendState": state, "Self": {"DNSName": name}}));
        assert_eq!(of("Running", "home.tail1234.ts.net."), State { installed: true, signed_in: true, name: "home.tail1234.ts.net".into() });
        assert!(!of("Stopped", "home.tail1234.ts.net.").signed_in && !of("NeedsLogin", "").signed_in);
    }

    #[test]
    fn what_others_opened_stays() {
        let with = |proxy: &str| json!({"TCP": {"443": {"HTTPS": true}}, "Web": {"home.tail1234.ts.net:443": {"Handlers": {"/": {"Proxy": proxy}}}}});
        assert!(is_free_for(&json!({}), 443, 8800));
        assert!(is_free_for(&with("http://127.0.0.1:8800"), 443, 8800));
        assert!(!is_free_for(&with("http://127.0.0.1:3000"), 443, 8800));
        assert!(is_free_for(&with("http://127.0.0.1:3000"), 8443, 8800));
        assert!(!is_free_for(&json!({"TCP": {"443": {"TCPForward": "127.0.0.1:22"}}}), 443, 8800));
    }

    #[test]
    fn only_its_own_pages_are_opened() {
        assert_eq!(page_in("\thttps://login.tailscale.com/a/1b2c").unwrap(), "https://login.tailscale.com/a/1b2c");
        for none in ["https://home.tail1234.ts.net/", "https://tailscale.com.evil.example/", "Success."] {
            assert!(page_in(none).is_none(), "{none}");
        }
    }
}
