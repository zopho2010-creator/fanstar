//! Looking at the folders of this computer: choosing one for a Bot, and opening a file it worked on.
use std::{
    fs,
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
};

use base64::{Engine, engine::general_purpose::STANDARD};
use fan_protocol::HostError;
use serde_json::{Value, json};

use crate::{
    git::fail,
    range::inside,
    setup::{home, plain},
};

type Res<T> = Result<T, HostError>;
/// What can be handed over at all, and in one answer: then the line stays free for everything else.
const BIGGEST: u64 = 500 << 20;
pub const PIECE: u64 = 512 << 10;
const WHOLE: u64 = 20 << 20;
const MANY: usize = 1000;
/// Of what lies in a folder that is only looked at.
const SHOWN: usize = 100;

/// Why a Bot may not work in a folder, if so.
pub fn protected(folder: &Path, data: &Path) -> Option<&'static str> {
    let folder = fs::canonicalize(folder).map_or_else(|_| folder.to_owned(), |f| plain(&f));
    if folder.parent().is_none() {
        return Some("不能选整个磁盘");
    }
    let system =
        ["SystemRoot", "ProgramFiles", "ProgramFiles(x86)", "ProgramData"].map(std::env::var_os).into_iter().flatten().map(PathBuf::from);
    if system.into_iter().chain(["/etc", "/usr", "/bin", "/boot", "/sys", "/proc"].map(PathBuf::from)).any(|s| inside(&folder, &s, &s)) {
        return Some("这是系统目录");
    }
    let home = home();
    if inside(&home, &folder, &folder) {
        return Some("请选里面的某个文件夹，不要选整个用户目录");
    }
    if [".claude", ".codex", ".gemini", ".agents", ".ssh", ".aws", ".gnupg"].iter().any(|n| inside(&folder, &home.join(n), &home)) {
        return Some("这里放着程序的设置和登录信息");
    }
    // Its own folder holds the notes and the credential.
    (inside(&folder, data, data) || inside(data, &folder, &folder)).then_some("这是电脑端自己的文件夹")
}

fn entry(path: &Path, name: &str, data: &Path) -> Value {
    json!({"name": name, "path": path.to_string_lossy(), "refused": protected(path, data)})
}

fn hidden(entry: &fs::DirEntry) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        entry.metadata().is_ok_and(|m| m.file_attributes() & 0x6 != 0) // hidden or system
    }
    #[cfg(not(windows))]
    entry.file_name().to_string_lossy().starts_with('.')
}

/// The folders in a folder; without a path, where to begin.
pub fn list(path: Option<&str>, data: &Path) -> Res<Value> {
    let Some(path) = path.filter(|p| !p.is_empty()) else {
        let home = home();
        let named = [("用户目录", home.clone()), ("桌面", home.join("Desktop")), ("文档", home.join("Documents"))];
        let drives = (b'A'..=b'Z').map(|d| format!("{}:\\", d as char)).filter(|d| cfg!(windows) && Path::new(d).is_dir());
        let places = named.iter().filter(|(_, p)| p.is_dir()).map(|(name, p)| entry(p, name, data));
        let folders: Vec<Value> = places.chain(drives.map(|d| entry(Path::new(&d), &d, data))).collect();
        return Ok(json!({"path": null, "parent": null, "folders": folders}));
    };
    let folder = Path::new(path);
    if !folder.is_absolute() {
        return Err(fail("not_found", "要写完整的路径", ""));
    }
    let read = fs::read_dir(folder).map_err(|e| fail("not_found", "无法打开该文件夹", e.to_string()))?;
    let mut folders: Vec<(String, PathBuf)> = read
        .flatten()
        .filter(|e| e.path().is_dir() && !hidden(e))
        .map(|e| (e.file_name().to_string_lossy().to_string(), e.path()))
        .collect();
    folders.sort_by_key(|(name, _)| name.to_lowercase());
    folders.truncate(MANY);
    let folders: Vec<Value> = folders.iter().map(|(name, path)| entry(path, name, data)).collect();
    Ok(json!({"path": path, "parent": folder.parent(), "refused": protected(folder, data), "folders": folders}))
}

/// A folder somewhere in the one a Bot works in, for looking at it. `path` begins there; links do not lead out of it.
pub fn within(folder: &Path, path: &str, data: &Path) -> Res<PathBuf> {
    let gone = || fail("not_found", "找不到这个文件夹", "");
    let plain = Path::new(path).components().all(|c| matches!(c, std::path::Component::Normal(_)));
    let there = folder.join(path);
    if path.is_empty() || !plain || !inside(&there, folder, folder) || !there.is_dir() {
        return Err(gone());
    }
    // Its own folder lies in that of this program; from outside nothing leads in there.
    if !inside(folder, data, data) && protected(&there, data).is_some() {
        return Err(gone());
    }
    Ok(there)
}

/// What lies in the folder a Bot works in, for looking at it; folders come first.
pub fn inside_of(folder: &Path, data: &Path) -> Res<Value> {
    let read = fs::read_dir(folder).map_err(|e| fail("directory_missing", "找不到工作目录", e.to_string()))?;
    let mut all: Vec<(bool, String, bool)> = read
        .flatten()
        .filter(|e| !hidden(e))
        .map(|e| (e.path().is_dir(), e.file_name().to_string_lossy().into_owned(), e.path().join(".git").exists()))
        .collect();
    all.sort_by_key(|(folder, name, _)| (!folder, name.to_lowercase()));
    let more = all.len().saturating_sub(SHOWN);
    let entries: Vec<Value> =
        all.iter().take(SHOWN).map(|(folder, name, git)| json!({"name": name, "folder": folder, "git": git})).collect();
    let own = inside(folder, data, data);
    Ok(json!({"git": false, "folder": (!own).then_some(folder), "entries": entries, "more": more}))
}

pub fn make(path: &str, name: &str, data: &Path) -> Res<Value> {
    let (parent, name) = (Path::new(path), name.trim());
    let fine = !name.is_empty()
        && name.len() <= 200
        && !name.starts_with('.')
        && !name.ends_with('.')
        && !name.contains(|c: char| c.is_control() || r#"\/:*?"<>|"#.contains(c));
    if !fine {
        return Err(fail("bad_name", "文件夹名称不能包含 \\ / : * ? \" < > |", ""));
    }
    let new = parent.join(name);
    if !parent.is_absolute() || !parent.is_dir() || (parent.parent().is_some() && parent != home() && protected(parent, data).is_some()) {
        return Err(fail("not_found", "不能在这里新建文件夹", ""));
    }
    if !new.is_dir() {
        fs::create_dir(&new).map_err(|e| fail("not_made", "新建文件夹失败", e.to_string()))?;
    }
    Ok(entry(&new, name, data))
}

/// A file of the folder a Bot works in, or one its reply named (`named`, checked by the gateway).
/// It comes in pieces: `from` where this one begins (a gateway that does not say it wants a small file whole), `stamp` what the first one said, so that no file is put together from two.
pub fn read(folder: &Path, path: &str, named: bool, from: Option<u64>, stamp: Option<&str>, data: &Path) -> Res<Value> {
    let file = folder.join(path);
    let in_work = inside(&file, folder, folder);
    let in_data = inside(&file, data, folder);
    let allowed_data = ["worktrees", "bots", "files", "sent"].iter().any(|sub| inside(&file, &data.join(sub), folder));
    if (!in_work && !named) || (in_data && !in_work && !allowed_data) {
        return Err(fail("not_found", "找不到这个文件", ""));
    }
    let info = fs::metadata(&file).map_err(|_| fail("not_found", "找不到这个文件", ""))?;
    if !info.is_file() {
        return Err(fail("not_found", "这不是文件", ""));
    }
    let (most, piece, too_large) = match from {
        Some(_) => (BIGGEST, PIECE, "文件超过 500 MB，请在电脑上打开"),
        None => (WHOLE, WHOLE, "文件超过 20 MB，请在电脑上打开"),
    };
    if info.len() > most {
        return Err(fail("too_large", too_large, ""));
    }
    let written = info.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_nanos());
    let now = format!("{}-{written}", info.len());
    if stamp.is_some_and(|s| s != now) {
        return Err(fail("changed", "文件在传输时有改动，请重新下载", ""));
    }
    let mut data = Vec::new();
    fs::File::open(&file)
        .and_then(|mut f| f.seek(SeekFrom::Start(from.unwrap_or(0))).and_then(|_| f.take(piece).read_to_end(&mut data)))
        .map_err(|e| fail("not_found", "无法打开该文件", e.to_string()))?;
    let mime =
        mime_guess::from_path(&file).first_raw().unwrap_or(if data.contains(&0) { "application/octet-stream" } else { "text/plain" });
    let name = file.file_name().map(|n| n.to_string_lossy().to_string());
    Ok(json!({"name": name, "mime": mime, "size": info.len(), "stamp": now, "data": STANDARD.encode(data)}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn some_folders_cannot_be_chosen() {
        let data = std::env::temp_dir().join(format!("fan-files-{}", crate::setup::random_hex(4).unwrap()));
        let work = data.with_extension("work");
        fs::create_dir_all(&data).unwrap();
        fs::create_dir_all(&work).unwrap();
        assert!(protected(&work, &data).is_none());
        assert!(protected(&data, &data).is_some() && protected(&data.join("x"), &data).is_some());
        assert!(protected(&home(), &data).is_some() && protected(&home().join(".claude").join("x"), &data).is_some());
        #[cfg(windows)]
        for path in ["C:\\", "c:\\windows\\system32", "C:\\Users"] {
            assert!(protected(Path::new(path), &data).is_some(), "{path}");
        }
        assert_eq!(make(work.to_str().unwrap(), "新的", &data).unwrap()["name"], "新的");
        assert!(within(&work, "新的", &data).unwrap().is_dir());
        for path in ["", ".", "..", "新的/..", "新的/../..", "没有", data.to_str().unwrap()] {
            assert!(within(&work, path, &data).is_err(), "{path}");
        }
        for name in ["", "..", "a/b", "a:b", ".git"] {
            assert!(make(work.to_str().unwrap(), name, &data).is_err(), "{name}");
        }
        let seen = list(work.to_str(), &data).unwrap();
        assert_eq!(seen["folders"][0]["name"], "新的");
        fs::write(work.join("a.md"), "# 你好").unwrap();
        let first = read(&work, "a.md", false, Some(0), None, &data).unwrap();
        assert!(first["mime"] == "text/markdown" && first["size"] == 8);
        assert_eq!(read(&work, "a.md", false, Some(2), first["stamp"].as_str(), &data).unwrap()["data"], STANDARD.encode("你好"));
        assert!(
            read(&work.join("新的"), "../a.md", false, None, None, &data).is_err()
                && read(&work.join("新的"), "../a.md", true, None, None, &data).is_ok()
        );
        // Never serve fan-host's own private files (credentials, journal, config), even when named.
        fs::write(data.join("credential"), "secret").unwrap();
        fs::write(data.join("journal.redb"), "db").unwrap();
        fs::write(data.join("config.json"), "{}").unwrap();
        for private in ["credential", "journal.redb", "config.json"] {
            assert!(read(&work, data.join(private).to_str().unwrap(), true, None, None, &data).is_err(), "{private}");
        }
        // Files inside the host's worktrees/files/sent/bots folders stay readable (topic branches live under data/worktrees).
        let topic = data.join("worktrees").join("topic-a");
        fs::create_dir_all(&topic).unwrap();
        fs::write(topic.join("README.md"), "# 繁星").unwrap();
        assert!(read(&topic, "README.md", false, None, None, &data).is_ok());
        assert!(read(&topic, topic.join("README.md").to_str().unwrap(), true, None, None, &data).is_ok());
        assert!(read(&work, topic.join("README.md").to_str().unwrap(), true, None, None, &data).is_ok());
        assert!(read(&work, topic.join("README.md").to_str().unwrap(), false, None, None, &data).is_err());
        assert!(read(&topic, "../../credential", true, None, None, &data).is_err());
        assert!(read(&topic, "../../credential", false, None, None, &data).is_err());
        fs::write(work.join("a.md"), "# 你们好").unwrap();
        assert_eq!(read(&work, "a.md", false, Some(2), first["stamp"].as_str(), &data).unwrap_err().code, "changed");
        for folder in [data, work] {
            fs::remove_dir_all(folder).unwrap();
        }
    }
}
