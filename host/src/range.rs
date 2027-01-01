//! Which files a run may touch when it works for somebody else. Decided here by the real path, before anybody is asked, and in
//! every permission mode. A command can reach any file the account can, so without the right to commands it is refused as a whole.
use std::{
    fs,
    path::{Component, Path, PathBuf, Prefix},
};

use crate::setup::plain;

pub struct Folders {
    pub write: Vec<PathBuf>,
    pub read: Vec<PathBuf>,
}

/// Folders from which a Harness or Git starts programs by itself.
const STARTS: [&str; 11] =
    [".agent", ".agents", "_agent", "_agents", ".git", ".gemini", ".claude", ".codex", ".vscode", ".idea", ".mcp.json"];

/// Without `..` and only on a plain drive: device names and network folders are never inside.
fn lexical(path: &Path, base: &Path) -> Option<PathBuf> {
    let path = base.join(path);
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            Component::Prefix(p) if !matches!(p.kind(), Prefix::Disk(_)) => return None,
            Component::Prefix(_) | Component::RootDir | Component::Normal(_) => out.push(part),
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
        }
    }
    out.is_absolute().then_some(out)
}

/// Where a path really is, following links; of what does not exist yet, the part that does.
pub fn real(path: &Path, base: &Path) -> Option<PathBuf> {
    let path = lexical(path, base)?;
    let mut tail = Vec::new();
    for up in path.ancestors() {
        if let Ok(found) = fs::canonicalize(up) {
            let whole = tail.into_iter().rev().fold(plain(&found), |whole: PathBuf, part| whole.join(part));
            return Some(whole);
        }
        // A link that leads nowhere yet could lead anywhere later.
        if fs::symlink_metadata(up).is_ok() {
            return None;
        }
        tail.push(up.file_name()?);
    }
    None
}

fn names(path: &Path) -> Vec<String> {
    let name = |c: Component| c.as_os_str().to_string_lossy().to_string();
    path.components().map(|c| if cfg!(windows) { name(c).to_lowercase() } else { name(c) }).collect()
}
/// The names below `folder`, if it is inside.
fn below(path: &Path, folder: &Path) -> Option<Vec<String>> {
    let (path, folder) = (names(path), names(folder));
    path.strip_prefix(folder.as_slice()).map(<[String]>::to_vec)
}
pub fn inside(path: &Path, folder: &Path, base: &Path) -> bool {
    matches!((real(path, base), real(folder, base)), (Some(p), Some(f)) if below(&p, &f).is_some())
}

/// Where the file is that was opened. Between looking at a path and opening it, a link could have been put there.
pub fn opened(file: &fs::File) -> Option<PathBuf> {
    #[cfg(windows)]
    {
        use std::os::windows::{ffi::OsStringExt, io::AsRawHandle};

        use windows_sys::Win32::Storage::FileSystem::GetFinalPathNameByHandleW;
        let mut name = vec![0u16; 32_768];
        // SAFETY: the handle is open as long as the file is, and the length is that of the buffer.
        let len = unsafe { GetFinalPathNameByHandleW(file.as_raw_handle(), name.as_mut_ptr(), name.len() as u32, 0) } as usize;
        (len > 0 && len < name.len()).then(|| plain(Path::new(&std::ffi::OsString::from_wide(&name[..len]))))
    }
    #[cfg(target_os = "linux")]
    {
        use std::os::fd::AsRawFd;
        fs::read_link(format!("/proc/self/fd/{}", file.as_raw_fd())).ok()
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        let _ = file;
        None
    }
}

/// Names Windows would silently change are refused too: `a.`, `a:stream` and `LONGNA~1` are other files than they seem.
fn odd(name: &str) -> bool {
    let short = name.as_bytes().windows(2).any(|w| w[0] == b'~' && w[1].is_ascii_digit());
    STARTS.contains(&name.to_lowercase().as_str()) || name.ends_with(['.', ' ']) || name.contains(':') || short
}

fn may_write(path: &Path, folder: &Path, base: &Path) -> bool {
    let (Some(seen), Some(real_path), Some(real_folder)) = (lexical(path, base), real(path, base), real(folder, base)) else {
        return false;
    };
    let clean = |names: Option<Vec<String>>| names.is_some_and(|names| !names.iter().any(|n| odd(n)));
    // Both as it was written and as it really is.
    clean(below(&real_path, &real_folder)) && (clean(below(&seen, folder)) || clean(below(&seen, &real_folder)))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Look,
    Change,
    Command,
    /// Thinks or fetches from the web: no files of this computer.
    Harmless,
    Unknown,
}
impl Kind {
    /// The kinds of the Agent Client Protocol.
    pub fn of(kind: &str) -> Self {
        match kind {
            "read" | "search" => Self::Look,
            "edit" | "delete" | "move" => Self::Change,
            "execute" => Self::Command,
            "think" | "fetch" => Self::Harmless,
            _ => Self::Unknown,
        }
    }
    fn rank(self) -> u8 {
        match self {
            Self::Harmless => 0,
            Self::Look => 1,
            Self::Change => 2,
            Self::Unknown => 3,
            Self::Command => 4,
        }
    }
    pub fn stricter(self, other: Self) -> Self {
        if self.rank() >= other.rank() { self } else { other }
    }
}

impl Folders {
    /// Opens a file that is one of those that may be changed, or `None`.
    pub fn open(&self, path: &Path, base: &Path) -> Option<fs::File> {
        let allowed = |path: PathBuf| self.allow(Kind::Change, &[path], base);
        let file = allowed(path.to_owned()).then(|| fs::File::open(path).ok())??;
        opened(&file).map_or(!cfg!(windows), allowed).then_some(file)
    }
    /// A request that does not say which files it is about is refused.
    pub fn allow(&self, kind: Kind, paths: &[PathBuf], base: &Path) -> bool {
        match kind {
            Kind::Harmless => true,
            Kind::Command | Kind::Unknown => false,
            Kind::Look => !paths.is_empty() && paths.iter().all(|p| self.write.iter().chain(&self.read).any(|f| inside(p, f, base))),
            Kind::Change => !paths.is_empty() && paths.iter().all(|p| self.write.iter().any(|f| may_write(p, f, base))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_stay_inside() {
        let root = std::env::temp_dir().join(format!("fan-range-{}", crate::setup::random_hex(4).unwrap()));
        for folder in ["ws/sub", "ws-other", "ro", "out"] {
            fs::create_dir_all(root.join(folder)).unwrap();
        }
        fs::write(root.join("out/secret.txt"), "x").unwrap();
        let folders = Folders { write: vec![root.join("ws")], read: vec![root.join("ro")] };
        let base = root.join("ws");
        let cases = [
            ("edit", "ws/a.txt", true),
            ("edit", "ws/new/deep/a.txt", true),
            ("edit", "ws/.gitignore", true),
            ("edit", "ws/.agents/hooks.json", false),
            ("edit", "ws/.AGENTS/hooks.json", false),
            ("edit", "ws/sub/.agents/x", false),
            ("edit", "ws/.agents./hooks.json", false),
            ("edit", "ws/_agent/x", false),
            ("edit", "ws/.git/hooks/pre-commit", false),
            ("edit", "ws/.mcp.json", false),
            ("edit", "ws/a.txt:s", false),
            ("edit", "ws/AGENTS~1/x", false),
            ("edit", "ws/../out/a", false),
            ("edit", "ws-other/a", false),
            ("move", "ro/r.txt", false),
            ("read", "ws/.agents/x", true),
            ("read", "ro/r.txt", true),
            ("read", "out/secret.txt", false),
            ("execute", "ws/a", false),
            ("other", "ws/a", false),
            ("fetch", "out/a", true),
        ];
        for (kind, path, want) in cases {
            assert_eq!(folders.allow(Kind::of(kind), &[root.join(path)], &base), want, "{kind} {path}");
        }
        assert!(folders.allow(Kind::Change, &["a.txt".into()], &base) && !folders.allow(Kind::Change, &["../out/a".into()], &base));
        assert_eq!(Kind::Change.stricter(Kind::Look), Kind::Change);
        assert_eq!(Kind::Unknown.stricter(Kind::Harmless), Kind::Unknown);
        assert_eq!(Kind::Look.stricter(Kind::Command), Kind::Command);
        assert!(!folders.allow(Kind::Look, &[], &base));
        assert!(!folders.allow(Kind::Look, &[root.join("ws/a"), root.join("out/secret.txt")], &base));
        #[cfg(windows)]
        for path in [r"\\server\share\a", r"\\?\C:\Windows\a", r"\\.\C:\a", r"C:a.txt"] {
            assert!(!folders.allow(Kind::Look, &[path.into()], &base), "{path}");
        }
        // A link that leads out. One that Windows brings along: making links is what security programs stop.
        #[cfg(windows)]
        {
            let users = Folders { write: vec!["C:\\Users".into()], read: vec![] };
            let link: PathBuf = "C:\\Users\\All Users\\a.txt".into(); // is C:\ProgramData
            assert!(!users.allow(Kind::Change, std::slice::from_ref(&link), &base) && !users.allow(Kind::Look, &[link], &base));
            assert!(users.allow(Kind::Look, &["C:\\Users\\a.txt".into()], &base));
        }
        fs::remove_dir_all(root).unwrap();
    }
}
