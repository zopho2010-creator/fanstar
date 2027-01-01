//! The program for computers as this gateway hands it out: which files, and their SHA-256 sums.
use std::{
    collections::{BTreeMap, HashMap},
    path::PathBuf,
    sync::{Mutex, OnceLock, PoisonError},
    time::SystemTime,
};

use sha2::{Digest, Sha256};

use crate::platform::{App, Fail, Res, ids};

const SHARED: [&str; 2] = ["package.json", "package-lock.json"];

/// The program itself and the one that looks after it, for a platform as computers name theirs.
fn programs(platform: &str) -> Option<[&'static str; 2]> {
    match platform {
        "windows" => Some(["fan-host.exe", "fan-watch.exe"]),
        "linux" => Some(["fan-host", "fan-watch"]),
        _ => None,
    }
}
const CLIENT: &str = "fanstar.exe";
/// Its name until 2027. Computers that have it ask for it by that name; it is the same file and renames itself there.
const CLIENT_BEFORE: &str = "fanxing.exe";
/// The window for Windows, and what makes such a computer the server. Not every server has them.
const WINDOW: [&str; 4] = [CLIENT, CLIENT_BEFORE, "WebView2Loader.dll", "fan-server.exe"];
/// Puts all of it onto a computer.
pub const INSTALLER: &str = "fanstar-setup.exe";
/// The app for Android lies there as `fanstar-1.1.apk`, before 2027 `fanxing-1.1.apk`: only its name says which version it is.
fn apk_version(name: &str) -> Option<&str> {
    let rest = name.strip_prefix("fanstar-").or_else(|| name.strip_prefix("fanxing-"))?;
    rest.strip_suffix(".apk").filter(|v| !v.is_empty() && v.bytes().all(|b| b.is_ascii_digit() || b == b'.'))
}
/// Something people install themselves.
pub struct Client {
    pub path: PathBuf,
    pub version: String,
    pub size: u64,
}
pub async fn windows(app: &App) -> Option<Client> {
    let path = app.config.handed_out(INSTALLER)?;
    let size = tokio::fs::metadata(&path).await.ok()?.len();
    Some(Client { path, version: env!("CARGO_PKG_VERSION").into(), size })
}
/// What the command for Linux fetches, if all of it is there.
pub async fn linux(app: &App) -> Option<Client> {
    files(app, "linux").await.ok()?;
    let path = app.config.handed_out("fan-host")?;
    let size = tokio::fs::metadata(&path).await.ok()?.len();
    Some(Client { path, version: env!("CARGO_PKG_VERSION").into(), size })
}
/// Of several the newest version.
pub async fn android(app: &App) -> Option<Client> {
    let order = |version: &str| version.split('.').map(|n| n.parse().unwrap_or(0)).collect::<Vec<u32>>();
    let mut best: Option<Client> = None;
    for folder in &app.config.host_dist {
        let Ok(mut all) = tokio::fs::read_dir(folder).await else { continue };
        while let Ok(Some(entry)) = all.next_entry().await {
            let name = entry.file_name().to_string_lossy().into_owned();
            let Some(version) = apk_version(&name) else { continue };
            if best.as_ref().is_none_or(|b| order(version) > order(&b.version)) {
                let Ok(about) = entry.metadata().await else { continue };
                best = Some(Client { path: entry.path(), version: version.to_owned(), size: about.len() });
            }
        }
    }
    best
}
pub fn is_handed_out(name: &str) -> bool {
    WINDOW.contains(&name) || ["windows", "linux"].iter().filter_map(|p| programs(p)).flatten().chain(SHARED).any(|n| n == name)
}

/// Where a file that is handed out lies.
pub fn place(app: &App, name: &str) -> Option<PathBuf> {
    app.config.handed_out(if name == CLIENT_BEFORE { CLIENT } else { name })
}

/// The sum of one file. It is read again only when the file was replaced.
async fn sum(app: &App, name: &str) -> Option<String> {
    type Known = HashMap<PathBuf, (SystemTime, u64, String)>;
    static KNOWN: OnceLock<Mutex<Known>> = OnceLock::new();
    let known = || KNOWN.get_or_init(Mutex::default).lock().unwrap_or_else(PoisonError::into_inner);
    let path = place(app, name)?;
    let about = tokio::fs::metadata(&path).await.ok()?;
    let (time, size) = (about.modified().ok()?, about.len());
    if let Some((_, _, sum)) = known().get(&path).filter(|(t, s, _)| *t == time && *s == size) {
        return Some(sum.clone());
    }
    let sum = ids::hex(&Sha256::digest(tokio::fs::read(&path).await.ok()?));
    known().insert(path, (time, size, sum.clone()));
    Some(sum)
}

/// Everything a computer of this platform needs, with the sums.
pub async fn files(app: &App, platform: &str) -> Res<Vec<(&'static str, String)>> {
    let missing = || Fail::new(503, "not_packed", "服务器暂未提供适用于该电脑的程序");
    let mut out = Vec::new();
    for name in programs(platform).ok_or_else(missing)?.into_iter().chain(SHARED) {
        out.push((name, sum(app, name).await.ok_or_else(missing)?));
    }
    for name in WINDOW.into_iter().filter(|_| platform == "windows") {
        if let Some(sum) = sum(app, name).await {
            out.push((name, sum));
        }
    }
    Ok(out)
}
/// The version handed out here, if a computer has anything else. `build` is the sum of the program itself, which every computer
/// tells; `has` those of the other files installed there, which only newer ones do.
pub async fn newer(app: &App, platform: &str, build: &str, has: &BTreeMap<String, String>) -> Option<String> {
    let [program, _] = programs(platform)?;
    let files = files(app, platform).await.ok().filter(|_| !build.is_empty())?;
    let other = |name: &str, sum: &str| if name == program { sum != build } else { has.get(name).is_some_and(|s| s != sum) };
    let all: String = files.iter().map(|(_, sum)| sum.as_str()).collect();
    files.iter().any(|(name, sum)| other(name, sum)).then(|| ids::hex(&Sha256::digest(all)))
}
