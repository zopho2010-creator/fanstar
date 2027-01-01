//! The library of one person: skills and MCP servers, each registered once and with versions, and the packs that put them together.
//! Knows nothing about chats, Bots or which Harness will use them.
mod builtin;
mod packs;
mod store;

use std::collections::{BTreeMap, HashMap};

use base64::{Engine, engine::general_purpose::STANDARD};
use fan_protocol::{
    Kit, Secrets,
    kit::{self, Launch, SkillFile},
};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::platform::{App, Conn, Fail, Res, Tx, new_id, not_found};

pub use packs::{Pack, Plan, add_to_pack, kit_of, pack, remove_pack, save_pack};
pub use store::Ability;

const MOST: i64 = 500;

fn wrong(why: impl Into<String>) -> Fail {
    Fail::new(422, "invalid", why)
}
fn short(text: &str, most: usize) -> String {
    text.trim().chars().take(most).collect()
}

// ---- what a page is shown

pub async fn abilities(conn: &mut Conn, owner_id: &str, since: i64) -> Res<Vec<Value>> {
    let own = builtin::ABILITIES.iter().filter(|_| since == 0);
    let own = own.map(|a| json!({"id": a.id, "kind": a.kind, "name": a.name, "about": a.about, "license": a.license, "looks": a.looks, "version": 1, "secrets": [], "builtin": true}));
    Ok(own.chain(store::abilities(conn, owner_id, since).await?).collect())
}
pub async fn packs(conn: &mut Conn, owner_id: &str, since: i64) -> Res<Vec<Value>> {
    store::packs(conn, owner_id, since).await
}
/// The names of these packs, for everybody who sees a Bot with one.
pub async fn briefs(conn: &mut Conn, ids: &[String]) -> Res<HashMap<String, Value>> {
    store::briefs(conn, ids).await
}

/// Everything about one ability: its versions, and what is in the one asked for or in use.
pub async fn detail(app: &App, owner_id: &str, id: &str, version: Option<i32>) -> Res<Value> {
    if let Some(own) = builtin::ABILITIES.iter().find(|a| a.id == id) {
        return Ok(json!({"versions": [{"version": 1}], "version": 1, "body": own.body}));
    }
    let (version, body) = store::body(&app.db, owner_id, id, version).await?.ok_or_else(not_found)?;
    Ok(json!({"versions": store::versions(&app.db, owner_id, id).await?, "version": version, "body": body}))
}

// ---- abilities

/// What an ability consists of.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Body {
    Files(Vec<SkillFile>),
    /// The text of a `SKILL.md`, which is the whole skill.
    Text(String),
    Launch(Launch),
}
struct Checked {
    kind: &'static str,
    hash: String,
    body: Value,
    needs: Vec<String>,
    /// From the skill itself.
    front: BTreeMap<String, String>,
}

impl Body {
    fn check(self) -> Res<Checked> {
        match self {
            Self::Text(text) => Self::Files(builtin::skill_of(&text)).check(),
            Self::Files(files) => {
                kit::check_skill(&files).map_err(wrong)?;
                let main = files.iter().find(|f| f.path == kit::SKILL).ok_or_else(|| wrong("缺少 SKILL.md"))?;
                let text = STANDARD
                    .decode(&main.data)
                    .ok()
                    .and_then(|t| String::from_utf8(t).ok())
                    .ok_or_else(|| wrong("SKILL.md 不是文本文件"))?;
                let front = kit::front(&text);
                if ["name", "description"].iter().any(|n| front.get(*n).is_none_or(String::is_empty)) {
                    return Err(wrong("SKILL.md 开头要写 name 和 description"));
                }
                Ok(Checked { kind: "skill", hash: kit::skill_hash(&files), body: json!({"files": files}), needs: vec![], front })
            }
            Self::Launch(launch) => {
                if launch.command.trim().is_empty() == launch.url.trim().is_empty() {
                    return Err(wrong("写启动命令或网址，只写一个"));
                }
                if !launch.url.is_empty() && !launch.url.starts_with("https://") && !launch.url.starts_with("http://") {
                    return Err(wrong("网址要以 https:// 开头"));
                }
                if let Some(name) = launch.leaks() {
                    return Err(wrong(format!("“{name}”像是密钥。这里写成 ${{{name}}}，值单独填")));
                }
                let body = serde_json::to_value(&launch)?;
                if body.to_string().len() > 20_000 || !launch.env.keys().chain(launch.headers.keys()).all(|n| kit::is_name(n)) {
                    return Err(wrong("变量名只能用字母、数字、_ 和 -"));
                }
                Ok(Checked {
                    kind: "mcp",
                    hash: kit::hash(body.to_string().as_bytes()),
                    body,
                    needs: launch.needs().into_iter().collect(),
                    front: BTreeMap::new(),
                })
            }
        }
    }
}

/// An ability that comes into the library, or that a Bot would like to have there.
pub struct New<'a> {
    /// A skill says its name itself.
    pub name: &'a str,
    pub about: &'a str,
    pub license: &'a str,
    pub source: &'a str,
    pub only_for: Option<&'a str>,
    pub looks: bool,
    pub body: Body,
    /// The Bot that proposes it, and why.
    pub proposed: Option<(&'a str, &'a str)>,
}

/// One of the same kind and name gets a new version; the same content changes nothing.
pub async fn add(tx: &mut Tx, owner_id: &str, new: New<'_>) -> Res<String> {
    let body = new.body.check()?;
    let own = |name: &str, given: &str| {
        if given.trim().is_empty() { body.front.get(name).cloned().unwrap_or_default() } else { given.trim().to_owned() }
    };
    let name = if body.kind == "skill" { own("name", "") } else { new.name.trim().to_owned() };
    kit::check_name(&name).map_err(wrong)?;
    let rev = tx.user(owner_id).await?;
    let old = store::named(tx, owner_id, body.kind, &name).await?;
    match old {
        Some(old) if new.proposed.is_none() => {
            if body.kind == "mcp" && old.hash != body.hash {
                store::forget_secrets(tx, &old.id).await?;
            }
            add_version(tx, &old.id, &body, rev).await?;
            return Ok(old.id);
        }
        Some(old) if old.hash == body.hash => return Err(Fail::new(409, "already_there", format!("能力库里的 {name} 已经是这样"))),
        _ => {}
    }
    if new.proposed.is_some()
        && let Some(before) = store::proposed(tx, owner_id, body.kind, &name, &body.hash).await?
    {
        return Ok(before.id);
    }
    if store::count(tx, owner_id).await? >= MOST {
        return Err(Fail::new(409, "too_many", "能力库已满，请先删除不需要的能力"));
    }
    let id = new_id("ab");
    let (by, why) = new.proposed.unzip();
    let row = store::Row {
        id: &id,
        owner_id,
        kind: body.kind,
        name: &name,
        about: &short(&own("description", new.about), 1000),
        license: &short(&own("license", new.license), 200),
        source: &short(new.source, 200),
        only_for: new.only_for,
        looks: new.looks || body.kind == "skill",
        by,
        why: &short(why.unwrap_or_default(), 1000),
    };
    store::add(tx, &row, rev).await?;
    store::add_version(tx, &id, 1, &body.hash, &body.body, &json!(body.needs)).await?;
    Ok(id)
}
async fn add_version(tx: &mut Tx, id: &str, new: &Checked, rev: i64) -> Res<()> {
    // Back to content it had before: that version, not another copy.
    let version = match store::version_of(tx, id, &new.hash).await? {
        Some(version) => version,
        None => {
            let version = store::newest(tx, id).await? + 1;
            store::add_version(tx, id, version, &new.hash, &new.body, &json!(new.needs)).await?;
            version
        }
    };
    store::use_version(tx, id, version, rev).await?;
    Ok(())
}

#[derive(Default)]
pub struct Change {
    pub about: Option<String>,
    pub license: Option<String>,
    pub looks: Option<bool>,
    pub body: Option<Body>,
    /// Use this version again.
    pub version: Option<i32>,
}
pub async fn edit(tx: &mut Tx, owner_id: &str, id: &str, change: Change) -> Res<()> {
    let rev = tx.user(owner_id).await?;
    let old = store::ability(tx, owner_id, id).await?.ok_or_else(not_found)?;
    if let Some(body) = change.body {
        let body = body.check()?;
        if body.kind != old.kind || body.front.get("name").is_some_and(|n| *n != old.name) {
            return Err(wrong(format!("名称要一直是 {}；要换名称就新建一个", old.name)));
        }
        add_version(tx, id, &body, rev).await?;
    }
    if let Some(version) = change.version
        && !store::use_version(tx, id, version, rev).await?
    {
        return Err(not_found());
    }
    let (about, license) = (change.about.map(|t| short(&t, 1000)), change.license.map(|t| short(&t, 200)));
    store::edit(tx, id, about.as_deref(), license.as_deref(), change.looks, rev).await
}

/// Take in what a Bot proposed. It becomes a new version if there is one of this name, but a server does not get the secrets that were
/// given to the old one: the Bot may have written another address.
pub async fn accept(tx: &mut Tx, owner_id: &str, id: &str) -> Res<String> {
    let rev = tx.user(owner_id).await?;
    if store::ability(tx, owner_id, id).await?.is_some() {
        return Ok(id.to_owned()); // asked for twice
    }
    let Some(new) = store::proposal(tx, owner_id, id).await? else {
        return store::accepted_into(tx, owner_id, id).await?.ok_or_else(not_found);
    };
    let Some(old) = store::named(tx, owner_id, &new.kind, &new.name).await? else {
        store::accept(tx, id, rev).await?;
        return Ok(id.to_owned());
    };
    let mut body = new.body.0;
    let body = if new.kind == "skill" {
        Body::Files(serde_json::from_value(body["files"].take())?)
    } else {
        Body::Launch(serde_json::from_value(body)?)
    };
    add_version(tx, &old.id, &body.check()?, rev).await?;
    store::forget_secrets(tx, &old.id).await?;
    store::remove(tx, id, rev).await?;
    Ok(old.id)
}
/// Its secrets go at once, and no pack holds it any more.
pub async fn remove(tx: &mut Tx, owner_id: &str, id: &str) -> Res<()> {
    let rev = tx.user(owner_id).await?;
    if !store::is_own(tx, owner_id, id).await? {
        return Err(not_found());
    }
    store::leave_packs(tx, owner_id, id, rev).await?;
    store::remove(tx, id, rev).await
}

// ---- secrets

fn place(id: &str, name: &str) -> String {
    format!("ability:{id}:{name}")
}
/// `None` forgets it. Nobody can read it back: it only goes to a computer of its owner.
pub async fn set_secret(app: &App, tx: &mut Tx, owner_id: &str, id: &str, name: &str, value: Option<&str>) -> Res<()> {
    let rev = tx.user(owner_id).await?;
    let ability = store::ability(tx, owner_id, id).await?.filter(|a| a.kind == "mcp").ok_or_else(not_found)?;
    let launch: Launch = serde_json::from_value(ability.body.0)?;
    if value.is_some() && !launch.needs().contains(name) {
        return Err(not_found());
    }
    let sealed = value.map(|v| app.vault.seal(v, &place(id, name))).transpose()?;
    store::set_secret(tx, id, name, sealed.as_deref(), rev).await
}
/// For a computer of this owner that opens a conversation. What cannot be read any more counts as missing.
pub async fn secrets(app: &App, owner_id: &str, kit: &Kit) -> Res<Secrets> {
    let mut out = Secrets::default();
    let ids: Vec<String> = kit.servers.iter().map(|s| s.id.clone()).collect();
    if ids.is_empty() {
        return Ok(out);
    }
    for (id, name, sealed) in store::secrets(&app.db, owner_id, &ids).await? {
        if let Ok(value) = app.vault.read(&sealed, &place(&id, &name)) {
            out.0.entry(id).or_default().insert(name, value);
        }
    }
    Ok(out)
}
/// The files of a skill of this owner.
pub async fn skill(app: &App, owner_id: &str, hash: &str) -> Res<Value> {
    if let Some(own) = builtin::ABILITIES.iter().find(|a| a.hash == hash) {
        return Ok(own.body.0.clone());
    }
    store::skill(&app.db, owner_id, hash).await?.ok_or_else(not_found)
}
/// The programs its servers need, by ability.
pub async fn programs(app: &App, owner_id: &str) -> Res<HashMap<String, String>> {
    store::programs(&app.db, owner_id).await
}
