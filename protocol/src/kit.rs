//! Skills and MCP servers: how the library keeps them, what a conversation is given of them, and what a Harness then really has.
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt,
};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

/// What a conversation gets from the library, besides everything its Harness brings along.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Kit {
    #[serde(default)]
    pub skills: Vec<SkillRef>,
    #[serde(default)]
    pub servers: Vec<Server>,
}

/// The files are fetched by their hash.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillRef {
    pub name: String,
    pub hash: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Server {
    /// Of the library.
    pub id: String,
    pub name: String,
    /// Its owner says that it only looks things up, so also a Bot that may change nothing can use it.
    #[serde(default)]
    pub looks: bool,
    #[serde(flatten)]
    pub launch: Launch,
}

/// A program (`command`) or an address (`url`). Secrets are never written here, only `${NAME}` where each belongs.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Launch {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub command: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub args: Vec<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub env: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub url: String,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub headers: BTreeMap<String, String>,
}

/// The values of one server by their names, for the servers of a kit by their ids. Sent when a conversation is opened, stored
/// nowhere on the way, and never printed.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Secrets(pub BTreeMap<String, BTreeMap<String, String>>);
impl fmt::Debug for Secrets {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Secrets of {:?}", self.0.keys())
    }
}

/// Text and the names in it, in turn: `a ${B} c` is `("a ", "B")`, `(" c", "")`.
fn pieces(text: &str) -> Vec<(&str, &str)> {
    let (mut out, mut rest) = (Vec::new(), text);
    while let Some(at) = rest.find("${") {
        let after = &rest[at + 2..];
        if let Some((name, tail)) = after.split_once('}').filter(|(name, _)| is_name(name)) {
            out.push((&rest[..at], name));
            rest = tail;
        } else {
            out.push((&rest[..at + 2], ""));
            rest = after;
        }
    }
    out.push((rest, ""));
    out
}
/// What a secret or a variable may be called.
pub fn is_name(name: &str) -> bool {
    !name.is_empty() && name.len() <= 100 && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

impl Launch {
    fn texts(&self) -> impl Iterator<Item = &String> {
        [&self.command, &self.url].into_iter().chain(&self.args).chain(self.env.values()).chain(self.headers.values())
    }
    /// The names of the secrets it needs.
    pub fn needs(&self) -> BTreeSet<String> {
        self.texts().flat_map(|t| pieces(t)).filter(|(_, name)| !name.is_empty()).map(|(_, name)| name.to_owned()).collect()
    }
    /// As the Agent Client Protocol wants it described, or the secrets that are missing.
    pub fn filled(&self, name: &str, secrets: &BTreeMap<String, String>) -> Result<Value, Vec<String>> {
        let missing: Vec<String> = self.needs().into_iter().filter(|n| !secrets.contains_key(n)).collect();
        if !missing.is_empty() {
            return Err(missing);
        }
        let put = |text: &String| {
            pieces(text)
                .into_iter()
                .map(|(text, name)| format!("{text}{}", secrets.get(name).map_or("", String::as_str)))
                .collect::<String>()
        };
        let pairs =
            |map: &BTreeMap<String, String>| map.iter().map(|(name, value)| json!({"name": name, "value": put(value)})).collect::<Vec<_>>();
        Ok(if self.url.is_empty() {
            json!({"name": name, "command": put(&self.command), "args": self.args.iter().map(put).collect::<Vec<_>>(), "env": pairs(&self.env)})
        } else {
            json!({"type": "http", "name": name, "url": put(&self.url), "headers": pairs(&self.headers)})
        })
    }

    /// Everything that is or could be a secret becomes a name. What a value was is not told: only that one belongs there.
    pub fn without_secrets(mut self) -> Self {
        for (name, value) in self.env.iter_mut().filter(|(_, v)| !v.is_empty()) {
            *value = format!("${{{}}}", plain(name));
        }
        for (name, value) in self.headers.iter_mut().filter(|(_, v)| !v.is_empty()) {
            *value = format!("${{{}}}", plain(name));
        }
        let mut after = None; // `--token VALUE`
        for arg in &mut self.args {
            let flag = after.take();
            if let Some((name, value)) = arg.clone().split_once('=').filter(|(name, _)| !name.contains(['/', ':', '?'])) {
                if is_secret(name, value) {
                    *arg = format!("{name}=${{{}}}", plain(name));
                }
            } else if let Some(name) = flag.filter(|_| !arg.starts_with('-')) {
                *arg = format!("${{{name}}}");
            } else if arg.starts_with('-') {
                after = names_a_secret(arg).then(|| plain(arg));
            } else if arg.contains("://") {
                *arg = address(arg);
            } else if is_secret("", arg) {
                *arg = "${KEY}".into();
            }
        }
        self.url = address(&self.url);
        self
    }
    /// The first place where somebody wrote a secret itself instead of its name.
    pub fn leaks(&self) -> Option<String> {
        let bare = |name: &str, text: &str| !text.contains("${") && is_secret(name, text);
        let named = self.env.iter().chain(&self.headers).find(|(name, value)| bare(name, value)).map(|(name, _)| name.clone());
        let clean = Self { env: BTreeMap::new(), headers: BTreeMap::new(), ..self.clone() };
        named.or_else(|| (clean.clone().without_secrets() != clean).then(|| "KEY".into()))
    }
}

/// `--api-key`, `X-Api-Key` → `API_KEY`, `X_API_KEY`
fn plain(name: &str) -> String {
    name.trim_start_matches('-').chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_uppercase() } else { '_' }).collect()
}
/// An address without the password and the values that may be one.
fn address(url: &str) -> String {
    let Some((scheme, rest)) = url.split_once("://") else { return url.to_owned() };
    let (place, asked) = rest.split_once('?').map_or((rest, None), |(p, q)| (p, Some(q)));
    let (host, path) = place.split_once('/').map_or((place, None), |(h, p)| (h, Some(p)));
    let host =
        host.rsplit_once('@').filter(|(who, _)| !who.contains("${")).map_or(host.to_owned(), |(_, host)| format!("${{LOGIN}}@{host}"));
    let hide = |name: &str, value: &str| {
        if !value.contains("${") && is_secret(name, value) {
            format!("${{{}}}", if name.is_empty() { "KEY".into() } else { plain(name) })
        } else {
            value.to_owned()
        }
    };
    let path = path.map(|p| format!("/{}", p.split('/').map(|part| hide("", part)).collect::<Vec<_>>().join("/"))).unwrap_or_default();
    let asked = asked.map(|q| {
        q.split('&')
            .map(|pair| pair.split_once('=').map_or(pair.to_owned(), |(n, v)| format!("{n}={}", hide(n, v))))
            .collect::<Vec<_>>()
            .join("&")
    });
    format!("{scheme}://{host}{path}{}", asked.map(|q| format!("?{q}")).unwrap_or_default())
}
fn names_a_secret(name: &str) -> bool {
    let name = plain(name);
    ["TOKEN", "SECRET", "PASSWORD", "PASSWD", "CREDENTIAL", "AUTH", "COOKIE"].iter().any(|w| name.contains(w))
        || name.split('_').any(|w| ["KEY", "APIKEY", "PAT", "PWD"].contains(&w))
}
/// By its name, or because it looks like nothing a person would write.
fn is_secret(name: &str, value: &str) -> bool {
    if value.is_empty() || value.contains("${") {
        return false;
    }
    let any = |f: fn(char) -> bool| value.chars().any(f);
    let random = value.len() >= 20
        && any(|c| c.is_ascii_digit())
        && any(|c| c.is_ascii_alphabetic())
        && value.chars().all(|c| c.is_ascii_alphanumeric() || "-_+=".contains(c));
    names_a_secret(name) || random
}

// ---- skills

/// A file of a skill, its content in base64.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillFile {
    pub path: String,
    pub data: String,
}

pub const SKILL: &str = "SKILL.md";
pub const SKILL_SIZE: usize = 2 << 20;

/// The same on every computer, whatever the order of the files.
pub fn skill_hash(files: &[SkillFile]) -> String {
    let all: BTreeMap<&str, &str> = files.iter().map(|f| (&*f.path, &*f.data)).collect();
    hash(&serde_json::to_vec(&all).unwrap_or_default())
}
pub fn hash(data: &[u8]) -> String {
    Sha256::digest(data).iter().map(|b| format!("{b:02x}")).collect()
}

/// Whether these files may be written into a folder, and are a skill.
pub fn check_skill(files: &[SkillFile]) -> Result<(), &'static str> {
    let fine = |part: &str| {
        !part.is_empty()
            && part != ".git"
            && !part.ends_with(['.', ' '])
            && !part.contains(|c: char| c.is_control() || r#"\:*?"<>|"#.contains(c))
    };
    let mut seen = BTreeSet::new();
    if !files.iter().all(|f| f.path.len() <= 200 && f.path.split('/').all(fine) && seen.insert(f.path.to_lowercase())) {
        return Err("这个 skill 里有不能用的文件名");
    }
    if !seen.contains(&SKILL.to_lowercase()) {
        return Err("缺少 SKILL.md");
    }
    if files.len() > 300 || files.iter().map(|f| f.data.len() / 4 * 3).sum::<usize>() > SKILL_SIZE {
        return Err("这个 skill 超过 2 MB 或 300 个文件");
    }
    Ok(())
}

/// What a skill or a server may be called: it becomes the name of a folder, and part of the names of tools.
pub fn check_name(name: &str) -> Result<(), &'static str> {
    let fine = !name.is_empty() && name.len() <= 60 && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    if fine && !name.contains("__") && !name.starts_with(['-', '_']) && !name.ends_with('_') {
        Ok(())
    } else {
        Err("名称只能用英文字母、数字和 -")
    }
}

/// The lines between `---` at the top of a `SKILL.md`: names and texts, which may go on in indented lines.
pub fn front(text: &str) -> BTreeMap<String, String> {
    let mut out: BTreeMap<String, String> = BTreeMap::new();
    let text = text.trim_start_matches('\u{feff}').replace("\r\n", "\n");
    let Some((head, _)) = text.strip_prefix("---\n").and_then(|t| t.split_once("\n---")) else { return out };
    let mut last = None;
    for line in head.lines() {
        if line.starts_with([' ', '\t']) {
            if let Some(value) = last.as_ref().and_then(|name| out.get_mut(name)) {
                if !value.is_empty() {
                    value.push(' ');
                }
                value.push_str(line.trim());
            }
        } else if let Some((name, value)) = line.split_once(':') {
            let value = value.trim();
            let value = if [">", ">-", ">+", "|", "|-", "|+"].contains(&value) { "" } else { value };
            let bare = ['"', '\''].iter().find_map(|q| value.strip_prefix(*q)?.strip_suffix(*q)).unwrap_or(value);
            out.insert(name.trim().to_owned(), bare.to_owned());
            last = Some(name.trim().to_owned());
        }
    }
    out
}

// ---- what a Harness really has

/// Where an ability comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    Pack,
    Fan,
    Account,
    Machine,
    Builtin,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ItemState {
    #[default]
    Ready,
    /// It was handed over, but this Harness does not say whether it took it.
    Unknown,
    /// Something it needs is not there; `note` says what.
    Missing,
    Failed,
    /// It is there, but what this Bot may do does not allow it.
    Refused,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Item {
    /// `skill`, `mcp`, `plugin`, `app` or `tool`.
    pub kind: String,
    pub name: String,
    pub source: Source,
    #[serde(default)]
    pub state: ItemState,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
    /// The names of the tools of an MCP server.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tools: Vec<String>,
}
impl Item {
    pub fn new(kind: &str, name: impl Into<String>, source: Source) -> Self {
        Self { kind: kind.into(), name: name.into(), source, state: ItemState::Ready, note: String::new(), tools: vec![] }
    }
}

/// As the Harness itself reported it when the conversation began. Nothing here is guessed from settings.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Inventory {
    #[serde(default)]
    pub items: Vec<Item>,
    /// The kinds this Harness says nothing about: not the same as having none.
    #[serde(default)]
    pub unread: Vec<String>,
    /// What can be typed there with a `/`, without what fan does itself.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub commands: Vec<Command>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Command {
    /// Without the sign before it.
    pub name: String,
    /// What the Harness has to be told, such as `/review`.
    pub run: String,
    #[serde(default)]
    pub about: String,
    /// What may be written behind it.
    #[serde(default)]
    pub hint: String,
    #[serde(default)]
    pub skill: bool,
}

/// Which ability a step used.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Origin {
    pub kind: String,
    pub name: String,
    pub source: Source,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn launch(value: Value) -> Launch {
        serde_json::from_value(value).unwrap()
    }

    #[test]
    fn secrets_become_names_and_are_put_back() {
        let found = launch(
            json!({"command": "npx", "args": ["-y", "@x/server-files@1.2.0", "--api-key", "abc", "--token=xyz", "--port=80", "C:/work", "sk-1234567890abcdefghij"], "env": {"GITHUB_TOKEN": "ghp_1"}}),
        );
        let clean = found.without_secrets();
        assert_eq!(
            clean.args,
            ["-y", "@x/server-files@1.2.0", "--api-key", "${API_KEY}", "--token=${TOKEN}", "--port=80", "C:/work", "${KEY}"]
        );
        assert_eq!(clean.env["GITHUB_TOKEN"], "${GITHUB_TOKEN}");
        assert_eq!(clean.needs().into_iter().collect::<Vec<_>>(), ["API_KEY", "GITHUB_TOKEN", "KEY", "TOKEN"]);
        assert_eq!(
            clean.filled("x", &BTreeMap::from([("KEY".into(), "k".into())])),
            Err(vec!["API_KEY".into(), "GITHUB_TOKEN".into(), "TOKEN".into()])
        );
        assert!(clean.leaks().is_none());

        let web = launch(json!({"url": "https://me:pass@x.example/mcp/v1?key=1&team=a", "headers": {"Authorization": "Bearer abc"}}))
            .without_secrets();
        assert_eq!(web.url, "https://${LOGIN}@x.example/mcp/v1?key=${KEY}&team=a");
        let given = web.needs().into_iter().map(|n| (n.clone(), format!("<{n}>"))).collect();
        let filled = web.filled("x", &given).unwrap();
        assert_eq!(
            (filled["url"].as_str(), filled["headers"][0]["value"].as_str()),
            (Some("https://<LOGIN>@x.example/mcp/v1?key=<KEY>&team=a"), Some("<AUTHORIZATION>"))
        );

        assert!(launch(json!({"command": "x", "env": {"API_TOKEN": "abc"}})).leaks().is_some());
        assert!(launch(json!({"command": "x", "args": ["--password", "abc"]})).leaks().is_some());
        assert!(launch(json!({"command": "x", "env": {"MODE": "fast", "API_TOKEN": "${API_TOKEN}"}})).leaks().is_none());
        assert!(!format!("{:?}", Secrets(BTreeMap::from([("a".into(), BTreeMap::from([("K".into(), "hush".into())]))]))).contains("hush"));

        // Invalid `${...}` does not stop scanning later valid secret placeholders.
        let mixed = launch(json!({"command": "x", "args": ["${bad name}-${API_KEY}", "${unclosed ${TOKEN}"]}));
        assert_eq!(mixed.needs().into_iter().collect::<Vec<_>>(), ["API_KEY", "TOKEN"]);
        let filled = mixed.filled("x", &BTreeMap::from([("API_KEY".into(), "v1".into()), ("TOKEN".into(), "v2".into())])).unwrap();
        assert_eq!(filled["args"], json!(["${bad name}-v1", "${unclosed v2"]));
    }

    #[test]
    fn skills_are_read_and_checked() {
        let head = front("---\r\nname: sun\r\ndescription: >-\r\n  Says it\r\n  twice\r\nlicense: \"MIT\"\r\n---\r\ntext");
        assert_eq!((&*head["name"], &*head["description"], &*head["license"]), ("sun", "Says it twice", "MIT"));
        let file = |path: &str| SkillFile { path: path.into(), data: "YQ==".into() };
        assert!(check_skill(&[file("SKILL.md"), file("scripts/a b.py")]).is_ok());
        for wrong in ["../x", "/x", "C:/x", "a//b", "a/..", "a\\b", "x.", "skill.md", ".git/config"] {
            assert!(check_skill(&[file("SKILL.md"), file(wrong)]).is_err(), "{wrong}");
        }
        assert!(check_skill(&[file("README.md")]).is_err());
        assert_eq!(skill_hash(&[file("a"), file("b")]), skill_hash(&[file("b"), file("a")]));
        assert!(check_name("code-review").is_ok() && check_name("a__b").is_err() && check_name("代码").is_err() && check_name("").is_err());
    }
}
