//! The boundaries between the modules. Breaking one fails here, before anybody builds on it.
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};

const BUSINESS: [&str; 10] = ["identity", "social", "chat", "machines", "library", "models", "bots", "runs", "panel", "memory"];
const TABLES: [(&str, &[&str]); 12] = [
    ("platform", &["scopes", "push_targets", "pushes", "presence", "counts", "gateways"]),
    ("identity", &["users", "logins", "login_requests", "login_tickets", "attempts", "invites", "settings", "exports"]),
    ("social", &["contacts", "friend_requests"]),
    ("chat", &["chats", "chat_members", "chat_prefs", "messages", "files", "reactions", "stickers"]),
    ("machines", &["machines", "machine_dirs", "machine_shares", "pairings", "machine_asks"]),
    ("library", &["abilities", "ability_versions", "ability_secrets", "packs"]),
    ("bots", &["bots", "bot_shares"]),
    ("runs", &["sessions", "chat_bots", "runs", "inbox", "replies", "run_parts", "answers", "made_branches"]),
    (
        "panel",
        &[
            "bundles",
            "components",
            "component_versions",
            "library",
            "drafts",
            "placements",
            "items",
            "item_changes",
            "item_history",
            "market_listings",
            "market_shots",
            "market_indexes",
            "market_reports",
        ],
    ),
    ("models", &["apis", "api_grants", "api_usage"]),
    ("memory", &["memories", "memory_mutes", "memory_uses", "memory_imports"]),
    ("collab", &["groups", "rounds", "task_links", "proposals", "feedback", "assistants"]),
];
/// Reading a table of another module, each with its reason.
const EXCEPTIONS: [(&str, &str); 2] = [
    ("runs", "messages"),     // which runs belong to a page of messages: only the number of a message
    ("platform", "settings"), // the key pair for notifications, which belongs to the installation
];

fn may_use(module: &str) -> Vec<&'static str> {
    match module {
        "platform" => vec![],
        "collab" => BUSINESS.into_iter().chain(["platform"]).collect(),
        "api" => BUSINESS.into_iter().chain(["platform", "collab"]).collect(),
        _ => vec!["platform"],
    }
}

fn walk(folder: &Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() { walk(&path, out) } else { out.push(path) }
    }
}

fn sources() -> Vec<(String, String, String)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    walk(&root, &mut files);
    let named = files.into_iter().filter_map(|path| {
        let mut parts = path.strip_prefix(&root).unwrap().iter().map(|p| p.to_str().unwrap().to_owned());
        let (module, file) = (parts.next()?, parts.next()?); // lib.rs and main.rs put everything together
        let text = fs::read_to_string(&path).unwrap();
        Some((module, file, text.split("#[cfg(test)]").next().unwrap().to_owned()))
    });
    named.collect()
}

fn words(text: &str) -> Vec<&str> {
    text.split(|c: char| !(c.is_alphanumeric() || c == '_')).filter(|w| !w.is_empty()).collect()
}

/// The modules named after `crate::`, also inside braces: `use crate::{chat::{self, Actor}, runs}`.
fn used(text: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for rest in text.split("crate::").skip(1) {
        let Some(list) = rest.strip_prefix('{') else {
            out.extend(words(rest).first().map(|w| (*w).to_owned()));
            continue;
        };
        let (mut depth, mut item) = (0, String::new());
        for c in list.chars() {
            match c {
                '{' => depth += 1,
                '}' if depth == 0 => break,
                '}' => depth -= 1,
                ',' if depth == 0 => out.extend(words(&std::mem::take(&mut item)).first().map(|w| (*w).to_owned())),
                _ if depth == 0 => item.push(c),
                _ => {}
            }
        }
        out.extend(words(&item).first().map(|w| (*w).to_owned()));
    }
    out
}

#[test]
fn modules_only_use_what_is_below_them() {
    let known: BTreeSet<&str> = TABLES.iter().map(|(m, _)| *m).chain(["api"]).collect();
    let mut wrong = Vec::new();
    for (module, file, text) in sources() {
        for target in used(&text) {
            if known.contains(target.as_str()) && target != module && !may_use(&module).contains(&target.as_str()) {
                wrong.push(format!("{module}/{file} uses {target}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn sql_stays_in_the_store_and_on_own_tables() {
    let owner: BTreeMap<&str, &str> = TABLES.iter().flat_map(|(m, tables)| tables.iter().map(|t| (*t, *m))).collect();
    let mut wrong = Vec::new();
    for (module, file, text) in sources() {
        let words = words(&text);
        for pair in words.windows(2).filter(|w| ["FROM", "JOIN", "INTO", "UPDATE"].contains(&w[0])) {
            let Some(own) = owner.get(pair[1]) else { continue };
            let allowed = *own == module || EXCEPTIONS.contains(&(module.as_str(), pair[1]));
            if !allowed || (module != "platform" && file != "store.rs" && file != "store") {
                wrong.push(format!("{module}/{file} touches {}", pair[1]));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn every_table_belongs_to_a_module() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("migrations");
    let text: String = fs::read_dir(folder).unwrap().map(|f| fs::read_to_string(f.unwrap().path()).unwrap()).collect();
    let made: BTreeSet<&str> = words(&text).windows(3).filter(|w| w[0] == "CREATE" && w[1] == "TABLE").map(|w| w[2]).collect();
    let owned: BTreeSet<&str> = TABLES.iter().flat_map(|(_, tables)| tables.iter().copied()).collect();
    assert_eq!(made, owned);
}

/// Whatever is shared decides by what a Harness can do, never by its name. What is special about one stays in host/src/harness.
#[test]
fn no_harness_is_named() {
    const NAMES: [&str; 8] = ["agy", "antigravity", "claude", "claudecode", "codex", "deepseek", "dsh", "gemini"];
    // Said to people who have not installed any yet; the addresses of known model APIs.
    const MAY: [&str; 2] = ["web/src/pages/MachinePages.tsx", "web/src/pages/ApiPages.tsx"];
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let mut files = Vec::new();
    for part in ["gateway/src", "protocol/src", "desktop/src", "host/src", "web/src"] {
        walk(&root.join(part), &mut files);
    }
    let mut found = Vec::new();
    for path in files {
        let name = path.strip_prefix(root).unwrap().to_str().unwrap().replace('\\', "/");
        let code = [".rs", ".ts", ".tsx", ".css"].iter().any(|end| name.ends_with(end));
        if !code || name.starts_with("host/src/harness/") || MAY.contains(&&*name) {
            continue;
        }
        let text = fs::read_to_string(&path).unwrap();
        for (n, line) in text.split("#[cfg(test)]").next().unwrap().lines().enumerate() {
            let line = if line.trim_start().starts_with(['*', '/']) { "" } else { line.split(" // ").next().unwrap() };
            // A folder such as `.claude` is one that is protected, whoever uses it.
            let line = line.split(['"', '\'', '/']).filter(|w| !w.starts_with('.')).collect::<Vec<_>>().join(" ").to_lowercase();
            if words(&line).iter().any(|w| NAMES.contains(w)) {
                found.push(format!("{name}:{}", n + 1));
            }
        }
    }
    assert!(found.is_empty(), "put it into host/src/harness: {found:#?}");
}
