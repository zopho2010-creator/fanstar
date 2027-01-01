//! Writes down whose work is inside the programs, with the full text of every licence. Used by tools/pack.ps1:
//! `cargo run -p fan-protocol --example notices -- <file>`. Reads what cargo has fetched already.
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    fmt::Write,
    fs,
    path::Path,
    process::Command,
};

const PROGRAMS: [&str; 4] = ["fan-host", "fan-desktop", "fan-server", "fan-gateway"];
const NAMES: [&str; 5] = ["license", "licence", "copying", "copyright", "notice"];

fn main() {
    let out = std::env::args().nth(1).expect("notices <file>");
    let target = format!("{}-pc-windows-{}", std::env::consts::ARCH, if cfg!(target_env = "msvc") { "msvc" } else { "gnu" });
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
    let told = Command::new(cargo)
        .args(["metadata", "--format-version", "1", "--locked", "--filter-platform", &target, "--manifest-path"])
        .arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("../Cargo.toml"))
        .output()
        .expect("cargo metadata");
    assert!(told.status.success(), "{}", String::from_utf8_lossy(&told.stderr));
    let all: serde_json::Value = serde_json::from_slice(&told.stdout).expect("what cargo says");
    let list = |v: &serde_json::Value| v.as_array().cloned().unwrap_or_default();
    let word = |v: &serde_json::Value| v.as_str().unwrap_or_default().to_owned();
    let packages: HashMap<String, serde_json::Value> = list(&all["packages"]).into_iter().map(|p| (word(&p["id"]), p)).collect();
    let nodes: HashMap<String, serde_json::Value> = list(&all["resolve"]["nodes"]).into_iter().map(|n| (word(&n["id"]), n)).collect();

    // Everything that ends up in a program; what only builds or tests it does not.
    let mut open: Vec<String> = packages.iter().filter(|(_, p)| PROGRAMS.contains(&&*word(&p["name"]))).map(|(id, _)| id.clone()).collect();
    assert_eq!(open.len(), PROGRAMS.len(), "a program is missing");
    let mut inside = BTreeSet::new();
    while let Some(id) = open.pop() {
        if !inside.insert(id.clone()) {
            continue;
        }
        for dep in list(&nodes[&id]["deps"]) {
            if list(&dep["dep_kinds"]).iter().any(|k| k["kind"].is_null()) {
                open.push(word(&dep["pkg"]));
            }
        }
    }

    // The same text is written once, below everybody it belongs to.
    let mut texts: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut without = BTreeSet::new();
    let mut count = 0;
    for p in inside.iter().map(|id| &packages[id]).filter(|p| !p["source"].is_null()) {
        count += 1;
        let who = format!("{} {} ({})", word(&p["name"]), word(&p["version"]), word(&p["license"]));
        let folder = Path::new(p["manifest_path"].as_str().unwrap()).parent().unwrap();
        let mut found = false;
        for file in fs::read_dir(folder).expect("fetched").flatten() {
            let name = file.file_name().to_string_lossy().to_lowercase();
            if file.path().is_file() && NAMES.iter().any(|n| name.starts_with(n)) {
                let text = String::from_utf8_lossy(&fs::read(file.path()).unwrap()).replace('\r', "").trim().to_owned();
                texts.entry(text).or_default().insert(who.clone());
                found = true;
            }
        }
        if !found {
            let authors: Vec<String> = list(&p["authors"]).iter().map(word).collect();
            without.insert(format!("{who}: {} {}", authors.join(", "), word(&p["repository"])));
        }
    }

    let mut said = format!("Fanstar is made with the work of others: {count} parts written in Rust. Thank you.\n");
    writeln!(said, "\nThese name their licence without its text. The texts of MIT, Apache-2.0 and the others are below:\n").unwrap();
    without.iter().for_each(|w| writeln!(said, "  {w}").unwrap());
    for (text, whose) in &texts {
        writeln!(said, "\n{}\n{}\n\n{text}", "=".repeat(78), whose.iter().cloned().collect::<Vec<_>>().join("\n")).unwrap();
    }
    fs::write(&out, said).expect("written");
    println!("{count} parts, {} texts, {} without a text", texts.len(), without.len());
}
