//! What a conversation gets from the library: the skills in a folder of their own, the MCP servers with their secrets, and at the
//! end what the Harness really has of it. Nothing is ever written into the settings of the user.
use std::{fs, path::Path, path::PathBuf};

use base64::{Engine, engine::general_purpose::STANDARD};
use fan_protocol::{
    Inventory, Kit, Permission, Secrets,
    kit::{Item, ItemState, SkillFile, SkillRef, Source, check_name, check_skill, skill_hash},
};
use serde::Deserialize;
use serde_json::Value;
use tokio::sync::Mutex;

use crate::{
    harness::{self, Adapter, PREFIX, Shelf},
    runs::Host,
    setup::{Res, sha256, text},
};

const KINDS: [&str; 5] = ["skill", "mcp", "plugin", "app", "tool"];

#[derive(Default)]
pub struct Given {
    /// With the skills, laid out the way this Harness finds them.
    pub folder: Option<PathBuf>,
    pub servers: Vec<Value>,
    /// Everything of the pack, also what could not be given.
    pub items: Vec<Item>,
}

/// All files below a folder, with `/` in their paths. Links are left out: they could lead anywhere.
pub fn read_files(folder: &Path, most: usize) -> Res<Vec<SkillFile>> {
    let (mut out, mut size, mut open) = (Vec::new(), 0, vec![folder.to_owned()]);
    while let Some(at) = open.pop() {
        for entry in fs::read_dir(at).map_err(text)?.flatten() {
            let (path, kind) = (entry.path(), entry.file_type().map_err(text)?);
            if kind.is_dir() && entry.file_name() != ".git" {
                open.push(path);
            } else if kind.is_file() {
                size += entry.metadata().map_or(0, |m| m.len() as usize);
                if size > most || out.len() >= 1000 {
                    return Err("这个 skill 超过 2 MB 或 300 个文件".into());
                }
                let name = path
                    .strip_prefix(folder)
                    .map_err(text)?
                    .components()
                    .map(|c| c.as_os_str().to_string_lossy())
                    .collect::<Vec<_>>()
                    .join("/");
                out.push(SkillFile { path: name, data: STANDARD.encode(fs::read(&path).map_err(text)?) });
            }
        }
    }
    Ok(out)
}
fn write(file: &Path, data: &[u8]) -> Res<()> {
    fs::create_dir_all(file.parent().unwrap_or(file)).and_then(|()| fs::write(file, data)).map_err(text)
}

/// Exactly these skills and nothing else: a Bot could have changed them since.
fn is_right(root: &Path, shelf: &Shelf, skills: &[SkillRef]) -> bool {
    let Ok(mut rest) = read_files(root, usize::MAX) else { return false };
    for skill in skills {
        let place = format!("{}/{}/", shelf.skills, skill.name);
        let (mine, others): (Vec<_>, Vec<_>) = rest.into_iter().partition(|f| f.path.starts_with(&place));
        let mine: Vec<SkillFile> = mine.into_iter().map(|f| SkillFile { path: f.path[place.len()..].to_owned(), ..f }).collect();
        if skill_hash(&mine) != skill.hash {
            return false;
        }
        rest = others;
    }
    rest.len() == shelf.files.len()
        && rest.iter().all(|f| shelf.files.iter().any(|(path, text)| f.path == *path && f.data == STANDARD.encode(text)))
}

async fn fetch(host: &Host, skill: &SkillRef) -> Res<Vec<SkillFile>> {
    #[derive(Deserialize)]
    struct Files {
        files: Vec<SkillFile>,
    }
    check_name(&skill.name)?;
    let request = host.http.get(host.setup.url(&format!("skills/{}", skill.hash))).bearer_auth(&host.secret);
    let answer = request.send().await.and_then(reqwest::Response::error_for_status).map_err(|e| e.without_url().to_string())?;
    let files = answer.json::<Files>().await.map_err(|e| e.without_url().to_string())?.files;
    check_skill(&files)?;
    if skill_hash(&files) == skill.hash { Ok(files) } else { Err("内容不完整".into()) }
}

async fn put_skills(host: &Host, adapter: &dyn Adapter, skills: &[SkillRef], items: &mut Vec<Item>) -> Res<PathBuf> {
    // Two conversations may need the same folder at once.
    static BUILDING: Mutex<()> = Mutex::const_new(());
    let _turn = BUILDING.lock().await;
    let shelf = adapter.shelf();
    let kits = host.setup.data.join("kits");
    let id = sha256(&serde_json::to_vec(skills).map_err(text)?);
    let root = kits.join(format!("{}-{}", adapter.id(), &id[..16]));
    if is_right(&root, &shelf, skills) {
        items.extend(skills.iter().map(|s| Item::new("skill", &*s.name, Source::Pack)));
        return Ok(root);
    }
    let new = kits.join("new");
    let _ = fs::remove_dir_all(&new);
    for (path, text) in shelf.files {
        write(&new.join(path), text.as_bytes())?;
    }
    fs::create_dir_all(new.join(shelf.skills)).map_err(text)?;
    for skill in skills {
        let mut item = Item::new("skill", &*skill.name, Source::Pack);
        match fetch(host, skill).await {
            Ok(files) => {
                for file in files {
                    write(&new.join(shelf.skills).join(&skill.name).join(&file.path), &STANDARD.decode(&file.data).map_err(text)?)?;
                }
            }
            Err(why) => (item.state, item.note) = (ItemState::Missing, format!("获取失败：{why}")),
        }
        items.push(item);
    }
    if root.exists() {
        fs::remove_dir_all(&root).map_err(text)?;
    }
    fs::rename(&new, &root).map_err(text)?;
    Ok(root)
}

/// What cannot be given is told and left out: the work goes on without it.
pub async fn lay_out(host: &Host, adapter: &dyn Adapter, kit: &Kit, secrets: &Secrets, permission: Permission) -> Given {
    let mut given = Given::default();
    if !kit.skills.is_empty() {
        match put_skills(host, adapter, &kit.skills, &mut given.items).await {
            Ok(folder) => given.folder = Some(folder),
            Err(why) => {
                let lost =
                    |s: &SkillRef| Item { state: ItemState::Missing, note: why.clone(), ..Item::new("skill", &*s.name, Source::Pack) };
                given.items = kit.skills.iter().map(lost).collect();
            }
        }
    }
    for server in &kit.servers {
        let mut item = Item::new("mcp", &*server.name, Source::Pack);
        if permission == Permission::Read && !server.looks {
            (item.state, item.note) = (ItemState::Refused, "该 Bot 为只读，无法使用会修改内容的能力".into());
            given.items.push(item);
            continue;
        }
        let none = Default::default();
        match server.launch.filled(&format!("{PREFIX}{}", server.name), secrets.0.get(&server.id).unwrap_or(&none)) {
            Err(names) => (item.state, item.note) = (ItemState::Missing, format!("缺少密钥 {}", names.join("、"))),
            Ok(filled) => match filled["command"].as_str() {
                Some(program) if !harness::has(program) => {
                    (item.state, item.note) = (ItemState::Missing, format!("这台电脑上没有 {}", server.launch.command))
                }
                _ => given.servers.push(filled),
            },
        }
        given.items.push(item);
    }
    given
}

/// What it has, by its own report. Something it was given but does not mention did not arrive.
pub fn settle(given: &[Item], reported: Option<&Inventory>) -> Inventory {
    let mut all =
        reported.cloned().unwrap_or_else(|| Inventory { items: vec![], unread: KINDS.map(str::to_owned).to_vec(), commands: vec![] });
    let mut items = Vec::new();
    for item in given {
        let told = all
            .items
            .iter()
            .position(|i| (&i.kind, &i.name, i.source) == (&item.kind, &item.name, item.source))
            .map(|at| all.items.remove(at));
        let mut item = item.clone();
        match told {
            Some(told) if item.state == ItemState::Ready => item = told,
            Some(told) => item.tools = told.tools,
            None if item.state != ItemState::Ready => {}
            None if all.unread.contains(&item.kind) => item.state = ItemState::Unknown,
            None => (item.state, item.note) = (ItemState::Missing, "加载失败".into()),
        }
        items.push(item);
    }
    items.append(&mut all.items);
    Inventory { items, unread: all.unread, commands: vec![] }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_is_claimed_that_was_not_reported() {
        let item = |kind: &str, name: &str| Item::new(kind, name, Source::Pack);
        let refused = Item { state: ItemState::Refused, ..item("mcp", "c") };
        let given = [item("skill", "a"), item("mcp", "b"), refused];
        let states = |i: &Inventory| i.items.iter().map(|i| i.state).collect::<Vec<_>>();

        let silent = settle(&given, None);
        assert_eq!(states(&silent), [ItemState::Unknown, ItemState::Unknown, ItemState::Refused]);
        assert_eq!(silent.unread, KINDS);

        let told = Inventory {
            items: vec![item("mcp", "b"), item("mcp", "c"), Item::new("app", "mail", Source::Account)],
            unread: vec![],
            commands: vec![],
        };
        let known = settle(&given, Some(&told));
        assert_eq!(states(&known), [ItemState::Missing, ItemState::Ready, ItemState::Refused, ItemState::Ready]);
        assert!(known.unread.is_empty());
    }
}
