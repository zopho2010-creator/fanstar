//! The whole of it with the real programs: set up, first account, address, backup, restore, a version that does not work, an end.
//! It needs what `tools/pack.ps1 -Server` makes: FAN_SERVER_PACK=server\dist cargo test -p fan-server --test whole
//! Tailscale is only played here, by a small script.
#![cfg(windows)]
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

use serde_json::{Value, json};
use sha2::{Digest, Sha256};

struct Home {
    /// With letters and a space, as many people have them in their name.
    folder: PathBuf,
    pack: PathBuf,
    /// The packed file it began with.
    first: String,
    child: Option<Child>,
    http: reqwest::Client,
}
const PROGRAM: &str = env!("CARGO_BIN_EXE_fan-server");

/// Signed in or not, it says so in a file; what is opened is written down in the way the real one shows it.
const TAILSCALE: &str = r#"@echo off
if "%1"=="status" (
  if exist "%~dp0in" (echo {"BackendState":"Running","Self":{"DNSName":"home.tail1234.ts.net."}}) else (echo {"BackendState":"NeedsLogin","Self":{"DNSName":""}})
  exit /b 0
)
if "%1"=="up" (
  echo To authenticate, visit: 1>&2
  echo https://login.tailscale.com/a/1b2c 1>&2
  ping -n 3 127.0.0.1 >nul
  echo x>"%~dp0in"
  exit /b 0
)
if "%~2"=="status" (
  if exist "%~dp0serve.json" (type "%~dp0serve.json") else (echo {})
  exit /b 0
)
echo %*>>"%~dp0asked"
exit /b 0
"#;

impl Home {
    fn new() -> Option<Self> {
        let pack = PathBuf::from(std::env::var_os("FAN_SERVER_PACK")?);
        let pack = if pack.is_absolute() { pack } else { Path::new(env!("CARGO_MANIFEST_DIR")).parent()?.join(pack) };
        let folder = std::env::temp_dir().join(format!("繁星 test {}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(folder.join("backup of it")).unwrap();
        fs::create_dir_all(folder.join("pack")).unwrap();
        fs::write(folder.join("tailscale.cmd"), TAILSCALE).unwrap();
        for entry in fs::read_dir(pack).unwrap().flatten() {
            let name = entry.file_name();
            if !name.to_string_lossy().ends_with(".exe") {
                fs::copy(entry.path(), folder.join("pack").join(name)).unwrap();
            }
        }
        let http = reqwest::Client::builder().no_proxy().timeout(Duration::from_secs(50)).build().unwrap();
        let list: Value = serde_json::from_slice(&fs::read(folder.join("pack/server.json")).unwrap()).unwrap();
        Some(Self { pack: folder.join("pack"), first: list["file"].as_str().unwrap().to_owned(), folder, child: None, http })
    }
    fn data(&self) -> PathBuf {
        self.folder.join("data")
    }
    fn command(&self, args: &[&str]) -> Command {
        let mut command = Command::new(PROGRAM);
        command.args(args).arg("--data").arg(self.data()).env("FAN_TAILSCALE", self.folder.join("tailscale.cmd"));
        command.env_remove("FAN_RELEASES").stdin(Stdio::null());
        command
    }
    fn run(&mut self) {
        let _ = fs::remove_file(self.data().join("state.json")); // what a crash left; the program itself needs a moment to do so
        self.child = Some(self.command(&["run"]).arg("--beside").arg(&self.pack).spawn().unwrap());
    }
    fn stop(&mut self) {
        assert!(self.command(&["stop"]).status().unwrap().success());
        assert!(self.child.take().unwrap().try_wait().unwrap().is_some(), "it has ended when `stop` returns");
        assert!(!self.data().join("database/postmaster.pid").exists(), "the database ended in good order");
    }
    fn read(&self, file: &str) -> Value {
        fs::read_to_string(self.data().join(file)).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
    }
    async fn ready(&self) -> Value {
        let begun = Instant::now();
        while begun.elapsed() < Duration::from_secs(150) {
            let now = self.read("state.json");
            if now["at"] == "ready" {
                return now;
            }
            assert_ne!(now["at"], "failed", "{now}");
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
        panic!("not ready: {}", self.read("state.json"));
    }
    fn url(&self, path: &str) -> String {
        format!("http://127.0.0.1:{}/api{path}", self.read("config.json")["port"])
    }
    async fn ask(&self, token: &str, path: &str, body: Option<Value>) -> (u16, Value) {
        let asked = match &body {
            Some(body) => self.http.post(self.url(path)).body(body.to_string()),
            None => self.http.get(self.url(path)),
        };
        let asked = asked.header("content-type", "application/json").header("x-fan-client", "ios/1");
        let Ok(answer) = asked.header("authorization", format!("Bearer {token}")).send().await else { return (0, Value::Null) };
        (answer.status().as_u16(), serde_json::from_str(&answer.text().await.unwrap_or_default()).unwrap_or_default())
    }
    async fn kept(&self, token: &str) -> Value {
        let begun = Instant::now();
        loop {
            // It is away for a moment while it starts again.
            let (status, said) = self.ask(token, "/admin/server", None).await;
            if status == 200 {
                return said["kept"].clone();
            }
            assert!(begun.elapsed() < Duration::from_secs(60), "{status} {said}");
            tokio::time::sleep(Duration::from_millis(300)).await;
        }
    }
    /// Does it and waits until it is over. Why it failed, if it did.
    async fn job(&self, token: &str, order: Value) -> Option<String> {
        let (status, said) = self.ask(token, "/admin/server", Some(order.clone())).await;
        assert_eq!(status, 200, "{order}: {said}");
        loop {
            let kept = self.kept(token).await;
            if kept["busy"].is_null() {
                return kept["failed"]["why"].as_str().map(ToOwned::to_owned);
            }
            tokio::time::sleep(Duration::from_millis(300)).await;
        }
    }
    async fn name(&self, token: &str) -> String {
        self.ask(token, "/me", None).await.1["display_name"].as_str().unwrap_or_default().to_owned()
    }
    async fn call_me(&self, token: &str, name: &str) {
        let asked =
            self.http.patch(self.url("/me")).body(json!({"display_name": name}).to_string()).header("content-type", "application/json");
        let answer = asked.header("x-fan-client", "ios/1").header("authorization", format!("Bearer {token}")).send().await.unwrap();
        assert_eq!(answer.status(), 200);
    }
    /// The same programs under another version; `broken`: with a gateway that does not start.
    fn publish(&self, version: &str, broken: bool) {
        use std::io::{Read, Write};
        let bytes = fs::read(self.pack.join(&self.first)).unwrap();
        let (mut from, mut to) =
            (zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap(), zip::ZipWriter::new(std::io::Cursor::new(vec![])));
        for i in 0..from.len() {
            let mut entry = from.by_index(i).unwrap();
            let name = entry.enclosed_name().unwrap().to_string_lossy().replace('\\', "/");
            if broken && name == "fan-gateway.exe" {
                to.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
                to.write_all(b"MZ nothing").unwrap();
            } else if entry.is_file() {
                let mut data = vec![];
                entry.read_to_end(&mut data).unwrap();
                to.start_file(name, zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored)).unwrap();
                to.write_all(&data).unwrap();
            }
        }
        let bytes = to.finish().unwrap().into_inner();
        let sum: String = Sha256::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect();
        let file = format!("fan-server-{version}.zip");
        fs::write(self.pack.join(&file), &bytes).unwrap();
        let list = json!({"version": version, "file": file, "sha256": sum, "size": bytes.len()});
        fs::write(self.pack.join("server.json"), list.to_string()).unwrap();
    }
}
impl Drop for Home {
    fn drop(&mut self) {
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
            std::thread::sleep(Duration::from_secs(1));
        }
        let _ = self.command(&["stop", "--leave"]).status();
        if std::thread::panicking() {
            eprintln!("left for a look: {}", self.folder.display());
        } else {
            let _ = fs::remove_dir_all(&self.folder);
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_computer_becomes_the_server_and_stays_one() {
    let Some(mut home) = Home::new() else {
        eprintln!("left out: FAN_SERVER_PACK is not set");
        return;
    };
    let begun = Instant::now();
    let step = |what: &str| eprintln!("{:>5.1}s {what}", begun.elapsed().as_secs_f32());
    home.run();
    let key = home.ready().await["setup"].as_str().expect("a key for the first account").to_owned();
    step("ready");

    // The first account: only with the key, and only once.
    let first = |key: &str| json!({"key": key, "username": "afan", "display_name": "小夏", "password": "secret-1"});
    assert_eq!(home.ask("none", "/setup", Some(first("wrong"))).await.0, 403);
    let (status, said) = home.ask("none", "/setup", Some(first(&key))).await;
    assert_eq!(status, 200, "{said}");
    let token = said["token"].as_str().unwrap().to_owned();
    assert_eq!(home.ask("none", "/setup", Some(first(&key))).await.0, 403);
    assert_eq!(home.ask("none", "/admin/server", None).await.0, 401);
    let folder = home.folder.join("backup of it");
    // Before anything goes to the usual place on another disk.
    assert_eq!(home.ask(&token, "/admin/server", Some(json!({"what": "folder", "folder": folder}))).await.0, 200);
    assert_eq!(home.ask(&token, "/admin/server", Some(json!({"what": "folder", "folder": "here"}))).await.0, 400);
    step("first account");

    // The address, after signing in at Tailscale.
    assert_eq!(home.kept(&token).await["tailscale"], json!({"installed": true, "signed_in": false}));
    assert_eq!(home.ask(&token, "/admin/server", Some(json!({"what": "sign_in"}))).await.0, 200);
    let page = loop {
        let kept = home.kept(&token).await;
        if let Some(page) = kept["page"].as_str() {
            break page.to_owned();
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    };
    assert_eq!(page, "https://login.tailscale.com/a/1b2c");
    while !home.kept(&token).await["busy"].is_null() {
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    assert_eq!(home.job(&token, json!({"what": "open"})).await, None);
    let port = home.read("config.json")["port"].as_u64().unwrap();
    let asked = fs::read_to_string(home.folder.join("asked")).unwrap();
    assert_eq!(asked.trim().replace('"', ""), format!("serve --bg --https=443 http://127.0.0.1:{port}"));
    let serve = json!({"TCP": {"443": {"HTTPS": true}}, "Web": {"home.tail1234.ts.net:443": {"Handlers": {"/": {"Proxy": format!("http://127.0.0.1:{port}")}}}}});
    fs::write(home.folder.join("serve.json"), serve.to_string()).unwrap();
    assert_eq!(home.kept(&token).await["address"], "https://home.tail1234.ts.net");
    assert_eq!(home.ask("none", "/site", None).await.1["address"], "https://home.tail1234.ts.net");
    step("address");

    // Back to how it was.
    assert_eq!(home.job(&token, json!({"what": "back_up"})).await, None);
    let list = home.kept(&token).await["backup"]["list"].clone();
    let name = list[0]["name"].as_str().unwrap().to_owned();
    assert!(folder.join(format!("{name}.key")).exists());
    home.call_me(&token, "别的名字").await;
    assert_eq!(home.job(&token, json!({"what": "restore", "name": name})).await, None);
    assert_eq!(home.name(&token).await, "小夏");
    assert!(home.job(&token, json!({"what": "restore", "name": "../x"})).await.is_some());
    step("restored");

    // One that does not start is taken back, with everything that was written before.
    home.call_me(&token, "升级之前").await;
    home.publish("90.0.0", true);
    assert!(home.job(&token, json!({"what": "update"})).await.unwrap().contains("已恢复原版本"));
    assert_eq!(home.name(&token).await, "升级之前");
    step("taken back");
    home.publish("91.0.0", false);
    assert_eq!(home.job(&token, json!({"what": "update"})).await, None);
    assert_eq!((home.name(&token).await.as_str(), &home.kept(&token).await["version"]), ("升级之前", &json!("91.0.0")));
    step("updated");

    // It ends in good order, begins again as it was, and survives being ended without a word.
    home.stop();
    step("stopped");
    home.run();
    assert!(home.ready().await["setup"].is_null());
    assert_eq!(home.name(&token).await, "升级之前");
    home.child.as_mut().unwrap().kill().unwrap();
    home.child.take().unwrap().wait().unwrap();
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert_eq!(home.ask(&token, "/health", None).await.0, 0, "nothing is left behind");
    home.run();
    home.ready().await;
    assert_eq!(home.name(&token).await, "升级之前");
    step("back after a crash");
    home.stop();
    // Uninstalled: the address goes, the data stays.
    assert!(home.command(&["stop", "--leave"]).status().unwrap().success());
    assert!(fs::read_to_string(home.folder.join("asked")).unwrap().replace('"', "").trim().ends_with("serve --https=443 off"));
    assert!(home.data().join("database/PG_VERSION").exists());
}
