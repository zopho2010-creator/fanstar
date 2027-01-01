//! Skills and MCP servers that are already on this computer. They are only read; a value that is or could be a secret never leaves it.
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

use fan_protocol::kit::{Launch, SKILL, SKILL_SIZE, check_name, check_skill, front, hash, skill_hash};
use serde_json::{Value, json};

use crate::{
    harness::{self, Adapter},
    kit::read_files,
};

/// More does not go through one answer.
const TOGETHER: usize = 8 << 20;

struct Found {
    id: String,
    kind: &'static str,
    name: String,
    about: String,
    license: String,
    /// The repository it was fetched from, and the version, when that can be seen.
    source: String,
    only_for: Option<String>,
    /// The Harnesses that have it.
    from: Vec<String>,
    needs: Vec<String>,
    /// Why it cannot be taken.
    wrong: Option<String>,
    body: Value,
}

fn cut(text: &str, most: usize) -> String {
    text.trim().chars().take(most).collect()
}

fn skill(folder: &Path, adapter: &dyn Adapter) -> Option<Found> {
    let main = fs::read_to_string(folder.join(SKILL)).ok()?;
    let mut head = front(&main);
    let mut word = |name: &str| head.remove(name).unwrap_or_default();
    let (named, about, mut license) = (word("name"), word("description"), word("license"));
    let name = if named.is_empty() { folder.file_name()?.to_string_lossy().into_owned() } else { named.clone() };
    let repo = repository(folder);
    let source = repo.as_ref().map(|r| r.name.clone()).or_else(|| locked(folder)).unwrap_or_default();
    if license.is_empty() {
        let near = [Some(folder), repo.as_ref().map(|r| &*r.folder)];
        license = near.into_iter().flatten().find_map(license_in).unwrap_or_default();
    }
    let files = read_files(folder, SKILL_SIZE);
    let wrong = match &files {
        Err(why) => Some(why.clone()),
        Ok(_) if named.is_empty() || about.is_empty() => Some("SKILL.md 里没有写 name 或 description".into()),
        Ok(files) => check_name(&name).and_then(|()| check_skill(files)).err().map(str::to_owned),
    };
    let files = files.unwrap_or_default();
    Some(Found {
        id: if files.is_empty() { hash(folder.to_string_lossy().as_bytes()) } else { skill_hash(&files) },
        kind: "skill",
        name,
        about: cut(&about, 1000),
        license: cut(&license, 200),
        source: cut(&source, 200),
        only_for: adapter.words().iter().any(|w| main.contains(w)).then(|| adapter.name().to_owned()),
        from: vec![adapter.name().to_owned()],
        needs: vec![],
        wrong,
        body: json!({"files": files}),
    })
}

fn license_in(folder: &Path) -> Option<String> {
    let text = ["LICENSE", "LICENSE.txt", "LICENSE.md"].iter().find_map(|n| fs::read_to_string(folder.join(n)).ok())?;
    text.lines().map(str::trim).find(|l| !l.is_empty()).map(str::to_owned)
}
struct Repository {
    folder: PathBuf,
    name: String,
}
fn github(url: &str, commit: &str) -> Option<String> {
    let path = url.split_once("github.com")?.1.trim_start_matches([':', '/']).trim_end_matches('/').trim_end_matches(".git");
    let short: String = commit.chars().take(7).collect();
    Some(if short.is_empty() { format!("GitHub，{path}") } else { format!("GitHub，{path}@{short}") })
}
/// The clone it lies in. Only read from files: no program is started for each skill.
fn repository(folder: &Path) -> Option<Repository> {
    let folder = folder.canonicalize().ok()?;
    let root = folder.ancestors().take(7).find(|f| f.join(".git").is_dir())?;
    let git = root.join(".git");
    let config = fs::read_to_string(git.join("config")).ok()?;
    let url = config.lines().find_map(|l| l.trim().strip_prefix("url")?.trim_start().strip_prefix('=').map(str::trim))?;
    let head = fs::read_to_string(git.join("HEAD")).unwrap_or_default();
    let commit = match head.trim().strip_prefix("ref: ") {
        None => head.trim().to_owned(),
        Some(name) => fs::read_to_string(git.join(name)).ok().unwrap_or_else(|| {
            let packed = fs::read_to_string(git.join("packed-refs")).unwrap_or_default();
            packed.lines().find_map(|l| l.strip_suffix(name)).unwrap_or_default().trim().to_owned()
        }),
    };
    Some(Repository { folder: root.to_owned(), name: github(url, commit.trim())? })
}
/// What the usual installer of skills noted about the ones it put into `.agents/skills`.
fn locked(folder: &Path) -> Option<String> {
    let folder = folder.canonicalize().ok()?;
    let shelf = folder.parent()?;
    if !shelf.ends_with(".agents/skills") {
        return None;
    }
    let list: Value = serde_json::from_slice(&fs::read(shelf.parent()?.join(".skill-lock.json")).ok()?).ok()?;
    let about = &list["skills"][folder.file_name()?.to_str()?];
    github(about["sourceUrl"].as_str()?, about["commit"].as_str().unwrap_or_default())
}

/// The servers in one file of settings, in the form most Harnesses share.
fn servers_in(file: &Path) -> Vec<(String, Value)> {
    let Ok(text) = fs::read_to_string(file) else { return vec![] };
    if file.extension().is_none_or(|e| e != "toml") {
        let read: Value = serde_json::from_str(&text).unwrap_or_default();
        return read["mcpServers"].as_object().cloned().unwrap_or_default().into_iter().collect();
    }
    let read: Value = toml::from_str(&text).unwrap_or_default();
    let common = |(name, mut value): (String, Value)| {
        let mut headers = value["http_headers"].as_object().cloned().unwrap_or_default();
        for (header, variable) in value["env_http_headers"].as_object().into_iter().flatten() {
            headers.insert(header.clone(), json!(format!("${{{}}}", variable.as_str().unwrap_or_default())));
        }
        if let Some(variable) = value["bearer_token_env_var"].as_str() {
            headers.insert("Authorization".into(), json!(format!("Bearer ${{{variable}}}")));
        }
        if !headers.is_empty() {
            value["headers"] = json!(headers);
        }
        (name, value)
    };
    read["mcp_servers"].as_object().cloned().unwrap_or_default().into_iter().map(common).collect()
}

fn server(name: &str, value: &Value, adapter: &dyn Adapter) -> Found {
    let mut value = value.clone();
    if let Some(url) = ["serverUrl", "httpUrl"].iter().find_map(|n| value[*n].as_str().map(str::to_owned)) {
        value["url"] = json!(url);
    }
    let launch: Result<Launch, _> = serde_json::from_value(value.clone());
    let wrong = match &launch {
        _ if value["type"] == "sse" => Some("不支持旧版 SSE 连接方式".to_owned()),
        Ok(l) if l.command.is_empty() == l.url.is_empty() => Some("无法识别启动方式".into()),
        Err(_) => Some("无法识别启动方式".into()),
        Ok(_) => None,
    };
    let launch = launch.unwrap_or_default().without_secrets();
    let name: String = name.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
    let name = name.split('-').filter(|p| !p.is_empty()).collect::<Vec<_>>().join("-");
    Found {
        id: hash(json!([name, launch]).to_string().as_bytes()),
        kind: "mcp",
        wrong: wrong.or_else(|| check_name(&name).err().map(str::to_owned)),
        name,
        about: String::new(),
        license: String::new(),
        source: String::new(),
        only_for: None,
        from: vec![adapter.name().to_owned()],
        needs: launch.needs().into_iter().collect(),
        body: json!({"launch": launch}),
    }
}

/// The same thing in two Harnesses is one.
fn all() -> Vec<Found> {
    let mut out: BTreeMap<String, Found> = BTreeMap::new();
    let mut add = |found: Found| match out.get_mut(&found.id) {
        Some(old) => {
            old.from.extend(found.from);
            old.from.dedup();
        }
        None => drop(out.insert(found.id.clone(), found)),
    };
    for adapter in harness::all() {
        let places = adapter.places();
        for folder in places.skills.iter().filter_map(|f| fs::read_dir(f).ok()).flat_map(|f| f.flatten()) {
            // A link to the folder of a skill is common; only links inside it are not followed.
            if let Some(found) = skill(&folder.path(), &*adapter) {
                add(found);
            }
        }
        for file in &places.servers {
            for (name, value) in servers_in(file) {
                add(server(&name, &value, &*adapter));
            }
        }
    }
    let mut all: Vec<Found> = out.into_values().collect();
    all.sort_by(|a, b| (a.kind, a.name.to_lowercase()).cmp(&(b.kind, b.name.to_lowercase())));
    all
}

pub fn list() -> Value {
    let show = |f: Found| json!({"id": f.id, "kind": f.kind, "name": f.name, "about": f.about, "license": f.license, "source": f.source, "only_for": f.only_for, "from": f.from, "needs": f.needs, "wrong": f.wrong});
    json!({"items": all().into_iter().map(show).collect::<Vec<_>>()})
}
/// With their contents. What changed since the list was made is not among them.
pub fn take(ids: &[String]) -> Result<Value, &'static str> {
    let chosen: Vec<Value> = all()
        .into_iter()
        .filter(|f| ids.contains(&f.id) && f.wrong.is_none())
        .map(
            |f| json!({"name": f.name, "about": f.about, "license": f.license, "source": f.source, "only_for": f.only_for, "body": f.body}),
        )
        .collect();
    let answer = json!({"items": chosen});
    if answer.to_string().len() > TOGETHER { Err("选择数量过多，请分批导入") } else { Ok(answer) }
}
const SCRIPTS: [&str; 13] = ["sh", "bash", "ps1", "bat", "cmd", "py", "js", "mjs", "cjs", "ts", "rb", "pl", "exe"];
/// A skill that was used in a folder: `paths` are what the steps opened, `name` is what the Harness calls it. With its contents.
pub fn find(adapter: &dyn Adapter, folder: &Path, name: &str, paths: &[String]) -> Option<Value> {
    let bare = name.rsplit(':').next().unwrap_or(name);
    let roots = adapter.places().skills;
    let allowed = |p: &Path| crate::range::inside(p, folder, folder) || roots.iter().any(|r| crate::range::inside(p, r, folder));
    let opened: Vec<PathBuf> = paths
        .iter()
        .map(|p| folder.join(p))
        .filter(|p| p.ends_with(SKILL) && allowed(p))
        .filter_map(|p| p.parent().map(Path::to_owned))
        .collect();
    let near = [".claude/skills", ".agents/skills", ".codex/skills", "skills"].map(|f| folder.join(f));
    let known: Vec<PathBuf> = if fan_protocol::kit::check_name(bare).is_ok() {
        near.into_iter().chain(roots).map(|f| f.join(bare)).collect()
    } else {
        Vec::new()
    };
    let found = opened.into_iter().chain(known).find_map(|f| skill(&f, adapter))?;
    let files = found.body["files"].as_array().cloned().unwrap_or_default();
    let names: Vec<&str> = files.iter().filter_map(|f| f["path"].as_str()).collect();
    let runs = |name: &&&str| name.rsplit_once('.').is_some_and(|(_, end)| SCRIPTS.contains(&&*end.to_lowercase()));
    let scripts = names.iter().filter(runs).count();
    Some(
        json!({"id": found.id, "name": found.name, "about": found.about, "license": found.license, "source": found.source, "only_for": found.only_for,
        "wrong": found.wrong, "names": names, "scripts": scripts, "body": found.body}),
    )
}
/// The ids whose program is not here.
pub fn missing(programs: &Value) -> Value {
    let lacks =
        |(id, program): (&String, &Value)| program.as_str().is_some_and(|p| !p.contains("${") && !harness::has(p)).then(|| id.clone());
    json!({"missing": programs.as_object().into_iter().flatten().filter_map(lacks).collect::<Vec<_>>()})
}

#[cfg(test)]
mod tests {
    use base64::{Engine, engine::general_purpose::STANDARD};

    use super::*;

    #[test]
    fn a_secret_stays_here() {
        let adapter = harness::mock();
        let found = server("My Notes", &json!({"command": "x", "args": ["--token", "hush-1"], "env": {"API_KEY": "hush-2"}}), &*adapter);
        assert_eq!((&*found.name, found.needs.len(), &found.wrong), ("My-Notes", 2, &None));
        assert!(!found.body.to_string().contains("hush"));
        assert!(server("a", &json!({"type": "sse", "url": "http://x"}), &*adapter).wrong.is_some());
        assert!(server("a", &json!({}), &*adapter).wrong.is_some());

        let folder = std::env::temp_dir().join(format!("fan-scan-{}", crate::setup::random_hex(4).unwrap()));
        fs::create_dir_all(folder.join("scripts")).unwrap();
        assert!(skill(&folder, &*adapter).is_none());
        fs::write(folder.join(SKILL), "---\nname: sun\ndescription: shines\n---\n").unwrap();
        fs::write(folder.join("LICENSE"), "\nMIT License\n").unwrap();
        fs::write(folder.join("scripts/a.py"), "1").unwrap();
        let found = skill(&folder, &*adapter).unwrap();
        assert_eq!((&*found.name, &*found.license, &found.wrong), ("sun", "MIT License", &None));
        assert_eq!(found.body["files"].as_array().unwrap().len(), 3);
        assert_eq!(
            STANDARD
                .decode(
                    found.body["files"].as_array().unwrap().iter().find(|f| f["path"] == "scripts/a.py").unwrap()["data"].as_str().unwrap()
                )
                .unwrap(),
            b"1"
        );
        // In a clone the repository says where it comes from, and its licence holds.
        let clone = folder.join("clone");
        fs::create_dir_all(clone.join(".git/refs/heads")).unwrap();
        fs::write(clone.join(".git/config"), "[remote \"origin\"]\n\turl = https://github.com/some/one.git\n").unwrap();
        fs::write(clone.join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();
        fs::write(clone.join(".git/refs/heads/main"), "0123456789abcdef\n").unwrap();
        fs::write(clone.join("LICENSE"), "Apache License\n").unwrap();
        fs::create_dir_all(clone.join("skills/moon/scripts")).unwrap();
        fs::write(clone.join("skills/moon/SKILL.md"), "---\nname: moon\ndescription: glows\n---\n").unwrap();
        fs::write(clone.join("skills/moon/scripts/a.py"), "1").unwrap();
        for (name, paths) in [("moon", vec!["skills/moon/SKILL.md".to_owned()]), ("x:moon", vec![])] {
            let found = find(&*adapter, &clone, name, &paths).unwrap();
            assert_eq!((&found["source"], &found["license"]), (&json!("GitHub，some/one@0123456"), &json!("Apache License")));
            assert_eq!((&found["scripts"], found["names"].as_array().unwrap().len()), (&json!(1), 2));
        }
        assert!(find(&*adapter, &clone, "sea", &[]).is_none());
        // Path traversal via skill name or step paths cannot escape the workspace/skill roots.
        assert!(find(&*adapter, &clone, "x:..", &[]).is_none());
        assert!(find(&*adapter, &clone, "sun", &["../SKILL.md".to_owned()]).is_none());

        fs::write(folder.join("config.toml"), "[mcp_servers.web]\nurl = \"https://x.test\"\nbearer_token_env_var = \"WEB_KEY\"\n").unwrap();
        let (name, value) = servers_in(&folder.join("config.toml")).remove(0);
        assert_eq!(server(&name, &value, &*adapter).needs, ["AUTHORIZATION"]);
        fs::remove_dir_all(folder).unwrap();
    }
}
