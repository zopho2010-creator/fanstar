//! Looking at files for a Harness that can only do it with commands. In a room it gets no commands: with one it would reach what
//! Windows shows to every program, such as the settings of the user in the registry.
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use serde_json::{Value, json};

use crate::{range, setup::Res};

/// What one answer holds: more would only fill the conversation.
const MOST_LINES: usize = 1000;
const MOST_TEXT: usize = 60_000;
const MOST_NAMES: usize = 500;
const MOST_HITS: usize = 100;
const MOST_FILE: u64 = 4 << 20;
const LONGEST: Duration = Duration::from_secs(15);
/// Large, and hardly ever what is looked for.
const LEFT_OUT: [&str; 4] = [".git", "node_modules", "target", ".venv"];

pub struct Look {
    /// The first is where relative paths begin.
    pub folders: Vec<PathBuf>,
}

pub fn tools() -> [Value; 3] {
    let path = |about: &str| json!({"type": "string", "description": about});
    let count = |about: &str| json!({"type": "integer", "minimum": 1, "description": about});
    let tool = |name: &str, about: &str, fields: Value, needs: Value| {
        json!({"name": name, "description": about, "inputSchema": {"type": "object", "properties": fields, "required": needs},
               "annotations": {"readOnlyHint": true}})
    };
    [
        tool("folder_list", "列出目录里的文件和子目录", json!({"path": path("目录，默认是工作目录")}), json!([])),
        tool(
            "folder_read",
            "读取一个文本文件，每行前有行号",
            json!({"path": path("文件"), "from": count("从第几行开始，默认 1"), "lines": count("最多读几行，默认 1000")}),
            json!(["path"]),
        ),
        tool(
            "folder_search",
            "按文件名和内容查找文字，不区分大小写，包括子目录",
            json!({"text": path("要查找的文字"), "path": path("目录，默认是工作目录")}),
            json!(["text"]),
        ),
    ]
}

impl Look {
    pub fn call(&self, name: &str, args: &Value) -> Option<Res<String>> {
        let path = args["path"].as_str().unwrap_or(".");
        let number = |field: &str, or: usize| args[field].as_u64().map_or(or, |n| n.max(1) as usize);
        Some(match name {
            "folder_list" => self.list(path),
            "folder_read" => self.read(path, number("from", 1), number("lines", MOST_LINES).min(MOST_LINES)),
            "folder_search" => self.search(args["text"].as_str().unwrap_or_default(), path),
            _ => return None,
        })
    }
    /// Where it really is, if that is in one of the folders.
    fn real(&self, path: &str) -> Res<PathBuf> {
        let base = self.folders.first().ok_or("没有可以查看的目录")?;
        let real = range::real(Path::new(path), base).filter(|p| self.folders.iter().any(|f| range::inside(p, f, base)));
        real.ok_or_else(|| format!("只能查看工作目录和会话附件：{path}"))
    }
    fn text(&self, path: &Path) -> Res<String> {
        let failed = |why: std::io::Error| format!("无法读取 {}：{why}", path.display());
        let file = fs::File::open(path).map_err(failed)?;
        // A link could have been put there since.
        if range::opened(&file).map_or(cfg!(windows), |at| self.real(&at.to_string_lossy()).is_err()) {
            return Err(format!("无法读取 {}", path.display()));
        }
        if !file.metadata().map_err(failed)?.is_file() {
            return Err(format!("{} 不是文件", path.display()));
        }
        let mut data = Vec::new();
        file.take(MOST_FILE + 1).read_to_end(&mut data).map_err(failed)?;
        if data.len() as u64 > MOST_FILE {
            return Err(format!("{} 超过 4 MB", path.display()));
        }
        if data.iter().take(8000).any(|b| *b == 0) {
            return Err(format!("{} 不是文本文件", path.display()));
        }
        Ok(String::from_utf8_lossy(&data).into_owned())
    }
    /// In a fixed order. Links are named, but not followed.
    fn inside(folder: &Path) -> Res<Vec<(PathBuf, fs::FileType, u64)>> {
        let found = fs::read_dir(folder).map_err(|e| format!("无法打开 {}：{e}", folder.display()))?;
        let one = |e: fs::DirEntry| Some((e.path(), e.file_type().ok()?, e.metadata().map_or(0, |m| m.len())));
        let mut all: Vec<_> = found.flatten().filter_map(one).collect();
        all.sort_by_key(|(path, kind, _)| (!kind.is_dir(), path.clone()));
        Ok(all)
    }

    fn list(&self, path: &str) -> Res<String> {
        let folder = self.real(path)?;
        let all = Self::inside(&folder)?;
        let one = |(path, kind, size): &(PathBuf, fs::FileType, u64)| {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            if kind.is_dir() { format!("{name}/") } else { format!("{name}  {size} 字节") }
        };
        let mut said = vec![folder.display().to_string()];
        said.extend(all.iter().take(MOST_NAMES).map(one));
        if all.len() > MOST_NAMES {
            said.push(format!("共 {} 项，只列出前 {MOST_NAMES} 项", all.len()));
        }
        Ok(said.join("\n"))
    }
    fn read(&self, path: &str, from: usize, lines: usize) -> Res<String> {
        let text = self.text(&self.real(path)?)?;
        let (mut said, mut next, all) = (String::new(), from, text.lines().count());
        for line in text.lines().skip(from - 1).take(lines) {
            if said.len() + line.len() > MOST_TEXT {
                if said.is_empty() {
                    said = line.chars().take(MOST_TEXT / 4).collect::<String>() + "…（该行过长，已截断）\n";
                    next += 1;
                }
                break;
            }
            said += &format!("{next}\t{line}\n");
            next += 1;
        }
        if next <= all {
            said += &format!("共 {all} 行，后面从第 {next} 行开始读取");
        }
        Ok(said)
    }
    fn search(&self, text: &str, path: &str) -> Res<String> {
        let wanted = text.to_lowercase();
        if wanted.trim().is_empty() {
            return Err("请写明要查找的文字".into());
        }
        let (top, begun) = (self.real(path)?, Instant::now());
        let (mut left, mut hits, mut cut) = (vec![top.clone()], Vec::new(), false);
        'all: while let Some(folder) = left.pop() {
            let mut below = Vec::new();
            for (path, kind, size) in Self::inside(&folder).unwrap_or_default() {
                if begun.elapsed() > LONGEST || hits.len() >= MOST_HITS {
                    cut = true;
                    break 'all;
                }
                let name = path.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
                let told = path.strip_prefix(&top).unwrap_or(&path).display().to_string();
                if kind.is_dir() {
                    if !LEFT_OUT.contains(&&*name) {
                        below.push(path);
                    }
                    continue;
                }
                if name.contains(&wanted) {
                    hits.push(told.clone());
                }
                if !kind.is_file() || size > MOST_FILE {
                    continue;
                }
                let Ok(text) = self.text(&path) else { continue };
                let found = text.lines().enumerate().filter(|(_, line)| line.to_lowercase().contains(&wanted));
                hits.extend(
                    found.take(20).map(|(n, line)| format!("{told}:{}: {}", n + 1, line.trim().chars().take(300).collect::<String>())),
                );
            }
            left.extend(below.into_iter().rev());
        }
        if hits.is_empty() {
            hits.push(if cut { "已查找的部分没有找到" } else { "没有找到" }.into());
        }
        if cut {
            hits.push("结果未列全，请缩小目录或换更具体的文字".into());
        }
        Ok(hits.join("\n"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_its_folders_are_looked_at() {
        let top = std::env::temp_dir().join(format!("fan-look-{}", std::process::id()));
        let (shop, other) = (top.join("shop"), top.join("other"));
        for folder in [shop.join("menu/node_modules"), other.clone()] {
            fs::create_dir_all(folder).unwrap();
        }
        fs::write(shop.join("menu/drinks.txt"), "tea\nHot Cocoa\nmilk\n").unwrap();
        fs::write(shop.join("menu/node_modules/x.txt"), "cocoa").unwrap();
        fs::write(shop.join("raw.bin"), [0u8, 1, 2]).unwrap();
        fs::write(other.join("secret.txt"), "cocoa secret").unwrap();
        #[cfg(windows)]
        junction::create(&other, shop.join("way")).unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(&other, shop.join("way")).unwrap();
        let look = Look { folders: vec![shop.clone()] };
        let call = |name: &str, args: Value| look.call(name, &args).unwrap();

        let listed = call("folder_list", json!({})).unwrap();
        assert!(listed.contains("menu/") && listed.contains("raw.bin  3 字节"), "{listed}");
        assert_eq!(
            call("folder_read", json!({"path": "menu/drinks.txt", "from": 2, "lines": 1})).unwrap(),
            "2\tHot Cocoa\n共 3 行，后面从第 3 行开始读取"
        );
        let found = call("folder_search", json!({"text": "cocoa"})).unwrap();
        assert!(found.ends_with("drinks.txt:2: Hot Cocoa") && found.lines().count() == 1, "{found}");
        assert!(call("folder_read", json!({"path": "raw.bin"})).is_err());

        let outside = other.join("secret.txt").to_string_lossy().to_string();
        for path in ["../other/secret.txt", "way/secret.txt", &outside, r"\\localhost\c$\Windows\win.ini", r"\\?\C:\Windows\win.ini"] {
            assert!(call("folder_read", json!({"path": path})).is_err(), "{path}");
        }
        for path in ["..", "way", other.to_str().unwrap()] {
            assert!(call("folder_list", json!({"path": path})).is_err(), "{path}");
            assert!(call("folder_search", json!({"path": path, "text": "cocoa"})).is_err(), "{path}");
        }
        assert!(look.call("memory_list", &json!({})).is_none());
        fs::remove_dir_all(&top).unwrap();
    }
}
