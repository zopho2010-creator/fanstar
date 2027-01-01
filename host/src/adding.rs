//! Programs the owner adds by the command that starts them: looking which are there, trying one, and writing it into `config.json`.
use std::{
    fs,
    path::Path,
    sync::{Arc, Mutex, PoisonError},
    time::Duration,
};

use fan_protocol::HostError;
use serde_json::{Map, Value, json};

use crate::{
    git::fail,
    harness::{
        self, Adapter,
        custom::{CustomAcp, CustomSpec, KNOWN, stem, valid_id},
    },
    runs::Host,
    setup::write_whole,
};

type Res<T> = Result<T, HostError>;

/// The gateway waits a little longer.
const TRY: Duration = Duration::from_secs(60);

/// A command line as it is typed: words in quotes stay together, and a path with spaces does when its file is there.
fn words(line: &str) -> Vec<String> {
    let (mut all, mut word, mut quoted, mut begun) = (vec![], String::new(), false, false);
    for c in line.trim().chars() {
        match c {
            '"' => (quoted, begun) = (!quoted, true),
            c if c.is_whitespace() && !quoted => {
                if begun {
                    all.push(std::mem::take(&mut word));
                }
                begun = false;
            }
            c => {
                word.push(c);
                begun = true;
            }
        }
    }
    if begun {
        all.push(word);
    }
    if !line.trim().starts_with('"') {
        let file = |n: &usize| Path::new(&all[..*n].join(" ")).is_file();
        if let Some(n) = (2..=all.len()).find(file) {
            let path = all.drain(..n).collect::<Vec<_>>().join(" ");
            all.insert(0, path);
        }
    }
    all
}
fn line_of(entry: &Value) -> String {
    let args = entry["args"].as_array().into_iter().flatten().filter_map(Value::as_str);
    let quote = |w: &str| if w.is_empty() || w.contains(char::is_whitespace) { format!("\"{w}\"") } else { w.to_owned() };
    entry["command"].as_str().into_iter().chain(args).map(quote).collect::<Vec<_>>().join(" ")
}

/// What was typed, as an entry of `config.json`.
fn entry(id: &str, args: &Value) -> Res<Map<String, Value>> {
    let line = args["line"].as_str().unwrap_or_default();
    let mut words = words(line);
    if words.is_empty() || words[0].is_empty() || line.len() > 2000 || line.contains(['\n', '\0']) {
        return Err(fail("invalid", "请填写启动命令", ""));
    }
    let command = words.remove(0);
    let name: String = args["name"].as_str().unwrap_or_default().trim().chars().take(40).collect();
    let entry = json!({"id": id, "name": name, "command": command, "args": words});
    Ok(entry.as_object().cloned().unwrap_or_default())
}
/// A name for it that no other has.
fn new_id(command: &str, taken: &[&str]) -> String {
    let plain: String = stem(command).chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).take(24).collect();
    let plain = Some(plain.trim_matches('-')).filter(|p| !p.is_empty()).unwrap_or("program").to_owned();
    let numbered = (2..).map(|n| format!("{plain}-{n}"));
    [plain.clone()].into_iter().chain(numbered).find(|id| valid_id(id) && !taken.contains(&&**id)).unwrap_or(plain)
}
fn id_of(entry: &Value) -> &str {
    entry["id"].as_str().unwrap_or_default().trim()
}
fn spec(entry: Value) -> Res<CustomAcp> {
    let spec: CustomSpec = serde_json::from_value(entry).map_err(|e| fail("invalid", "启动命令无效", e.to_string()))?;
    CustomAcp::from_spec(spec).map_err(|e| fail("invalid", "启动命令无效", e))
}

impl Host {
    fn config(&self) -> Res<Map<String, Value>> {
        let text = fs::read_to_string(self.setup.data.join("config.json")).unwrap_or_else(|_| "{}".into());
        serde_json::from_str(text.trim_start_matches('\u{feff}'))
            .map_err(|e| fail("broken", "电脑上的 config.json 格式有误，请先修正", e.to_string()))
    }
    /// Changes the list of added programs. All else in the file stays as it is.
    fn change_added<T>(&self, change: impl FnOnce(&mut Vec<Value>) -> Res<T>) -> Res<T> {
        static WRITING: Mutex<()> = Mutex::new(());
        let _alone = WRITING.lock().unwrap_or_else(PoisonError::into_inner);
        let mut config = self.config()?;
        let list = config.entry("acp").or_insert_with(|| json!([]));
        let list = list.as_array_mut().ok_or_else(|| fail("broken", "电脑上的 config.json 格式有误，请先修正", "acp"))?;
        let done = change(list)?;
        let text = serde_json::to_vec_pretty(&config).unwrap_or_default();
        write_whole(&self.setup.data.join("config.json"), &text).map_err(|e| fail("host_failed", "电脑端出错", e.to_string()))?;
        Ok(done)
    }

    pub async fn added(self: &Arc<Self>, op: &str, args: &Value) -> Res<Value> {
        let id = args["id"].as_str().unwrap_or_default();
        match op {
            "acp.find" => self.known_here(),
            "acp.try" => self.try_out(id, args).await,
            "acp.set" => {
                let id = self.change_added(|list| add(list, id, args))?;
                self.checking(&id); // whoever looks after the programs here sees the change and looks at it
                Ok(json!({"id": id}))
            }
            "acp.remove" => {
                let there = self.change_added(|list| {
                    let before = list.len();
                    list.retain(|e| id_of(e) != id);
                    Ok(list.len() < before)
                })?;
                if !there {
                    return Err(fail("not_found", "电脑上没有这个程序", id));
                }
                self.end_idle(|l| l.harness == id);
                self.change_kept(|k| {
                    k.hidden.remove(id);
                    k.programs.remove(id);
                });
                self.gone(id);
                Ok(json!({}))
            }
            _ => Err(fail("outdated", "电脑程序需要更新", op)),
        }
    }

    /// Known programs that are on this computer and not in the list yet, and the added ones as they were typed.
    fn known_here(&self) -> Res<Value> {
        let config = self.config()?;
        let own: Vec<&Value> = config.get("acp").and_then(Value::as_array).into_iter().flatten().collect();
        let used: Vec<String> = own.iter().filter_map(|e| e["command"].as_str()).map(stem).collect();
        let there = |program: &str| spec(json!({"id": "a", "command": program})).is_ok_and(|a| !harness::copies(&a).is_empty());
        let found = KNOWN.iter().filter(|k| !used.contains(&k.program) && there(&k.program));
        let found: Vec<Value> =
            found.map(|k| json!({"name": k.name, "line": line_of(&json!({"command": k.program, "args": k.args}))})).collect();
        let own: Vec<Value> = own.iter().map(|e| json!({"id": id_of(e), "name": e["name"], "line": line_of(e)})).collect();
        Ok(json!({"found": found, "own": own}))
    }

    /// Starts it once and looks what it says about itself. No model is called and nothing is kept.
    async fn try_out(self: &Arc<Self>, id: &str, args: &Value) -> Res<Value> {
        // One that is there already keeps what else is set for it.
        let config = self.config()?;
        let old = config.get("acp").and_then(Value::as_array).and_then(|l| l.iter().find(|e| !id.is_empty() && id_of(e) == id));
        let mut trial = old.and_then(Value::as_object).cloned().unwrap_or_default();
        trial.extend(entry("trial", args)?);
        let adapter = spec(json!(trial))?;
        let looked = tokio::time::timeout(TRY, crate::session::look(self, &adapter, None)).await;
        let _ = fs::remove_dir_all(self.setup.data.join("probe").join(adapter.id()));
        match looked {
            Err(_) => Err(fail("failed", "程序没有按 ACP 协议应答，请检查启动参数", "")),
            Ok(None) => Err(fail("not_found", "电脑上找不到这个程序", args["line"].as_str().unwrap_or_default())),
            Ok(Some(mut seen)) => {
                if seen.name == seen.id {
                    seen.name = args["line"].as_str().map(|l| stem(&words(l)[0])).unwrap_or_default();
                }
                Ok(json!(seen))
            }
        }
    }
}

/// Adds one, or changes the one with this id and leaves what else is set for it.
fn add(list: &mut Vec<Value>, id: &str, args: &Value) -> Res<String> {
    if id.is_empty() {
        let mut new = entry("", args)?;
        let taken: Vec<&str> = list.iter().map(id_of).collect();
        let id = new_id(new["command"].as_str().unwrap_or_default(), &taken);
        new.insert("id".into(), json!(id));
        spec(json!(new))?;
        list.push(json!(new));
        return Ok(id);
    }
    let old = list.iter_mut().find(|e| id_of(e) == id).and_then(Value::as_object_mut);
    old.ok_or_else(|| fail("not_found", "电脑上没有这个程序", id))?.extend(entry(id, args)?);
    Ok(id.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_command_line_as_it_is_typed() {
        assert_eq!(words(r"  gemini   --acp "), ["gemini", "--acp"]);
        assert_eq!(words(r#""C:\Program Files\a b.exe" run "x y" """#), [r"C:\Program Files\a b.exe", "run", "x y", ""]);
        let folder = std::env::temp_dir().join(format!("fan adding {}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let file = folder.join("my cli.exe").to_string_lossy().into_owned();
        assert!(words(&format!("{file} acp")).len() > 2);
        fs::write(&file, "").unwrap();
        assert_eq!(words(&format!("{file} acp")), [&*file, "acp"]);
        assert_eq!(line_of(&json!({"command": file, "args": ["acp"]})), format!("\"{file}\" acp"));
        fs::remove_dir_all(folder).unwrap();
    }
    #[test]
    fn what_else_is_set_stays() {
        let mut list = vec![json!({"id": "gemini", "command": "gemini", "env": {"KEY": "1"}, "args": ["old"]})];
        assert_eq!(add(&mut list, "gemini", &json!({"name": "G", "line": "gemini --acp"})).unwrap(), "gemini");
        assert_eq!(list[0], json!({"id": "gemini", "name": "G", "command": "gemini", "args": ["--acp"], "env": {"KEY": "1"}}));
        assert_eq!(add(&mut list, "", &json!({"line": r"D:\x\Gemini.exe --acp"})).unwrap(), "gemini-2");
        assert_eq!(add(&mut list, "", &json!({"line": "claude"})).unwrap(), "claude-2"); // never one that fan brings itself
        assert_eq!(add(&mut list, "", &json!({"line": "程序"})).unwrap(), "program");
        for bad in ["", "  ", "\"\"", "a\nb"] {
            assert!(add(&mut list, "", &json!({"line": bad})).is_err(), "{bad:?}");
        }
        assert!(add(&mut list, "gone", &json!({"line": "x"})).is_err() && list.len() == 4);
    }
}
