//! Model APIs people add: where they are, what they offer, how to talk to them and what was used.
//! The key is encrypted in the database. It leaves this module only as `Access`, never towards a page.
mod balance;
mod client;
mod speech;
mod store;
mod talk;

use std::{collections::HashSet, sync::Arc, time::Duration};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::types::Json;

use crate::platform::{App, Conn, Fail, Res, Tx, new_id, not_found, now};

pub use speech::{transcribe, try_out};
pub use store::Api;
pub use talk::{Answer, Ask, Call, End, Image, Message, Outcome, Piece, Tokens, talk};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Protocol {
    Openai,
    Anthropic,
}
impl Protocol {
    pub fn as_str(self) -> &'static str {
        if self == Self::Openai { "openai" } else { "anthropic" }
    }
}
impl TryFrom<String> for Protocol {
    type Error = String;
    fn try_from(text: String) -> Result<Self, String> {
        [Self::Openai, Self::Anthropic].into_iter().find(|p| p.as_str() == text).ok_or(text)
    }
}

/// What is not known is left out: then it is tried.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Model {
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub images: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tools: Option<bool>,
    /// So many tokens it can take in one go, and give in one answer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output: Option<i64>,
    /// Entered by hand, because the API has no list.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub typed: bool,
}

/// A place the balance can be read from: a path on the same host, and where the number stands in the answer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BalanceFrom {
    pub path: String,
    pub field: String,
    #[serde(default)]
    pub unit: String,
}
/// `left` is empty when there is no limit.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Balance {
    pub left: Option<f64>,
    pub unit: String,
    pub at: i64,
    /// Which of the known ways worked.
    pub way: String,
}

pub struct Usage<'a> {
    pub run_id: &'a str,
    pub api_id: &'a str,
    pub payer_id: &'a str,
    pub asked_by: &'a str,
    pub bot_id: &'a str,
    pub model: &'a str,
    pub input: Option<i64>,
    pub output: Option<i64>,
    pub cached: Option<i64>,
}

/// Everything needed to talk to an API.
#[derive(Clone)]
pub struct Access {
    pub protocol: Protocol,
    pub base_url: String,
    pub key: String,
    /// Hosts that may be called although they are not on the public internet.
    hosts: Arc<Vec<String>>,
}
impl std::fmt::Debug for Access {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Access({})", self.base_url)
    }
}

/// Why an API did not answer. `reason` is a code pages have words for.
#[derive(Debug, Clone)]
pub struct Trouble {
    pub reason: &'static str,
    pub detail: String,
    /// It may work if tried again, after this long if it said so.
    again: Option<Option<Duration>>,
}
impl Trouble {
    pub fn new(reason: &'static str, detail: impl Into<String>) -> Self {
        Self { reason, detail: detail.into(), again: None }
    }
    /// It is about the API itself and stays until its owner does something.
    pub fn lasts(&self) -> bool {
        matches!(self.reason, "bad_key" | "quota")
    }
}
fn why(reason: &str) -> &'static str {
    match reason {
        "bad_key" => "密钥错误或已失效",
        "quota" => "该 API 额度已用完",
        "rate_limited" => "该 API 请求过于频繁，请稍后重试",
        "api_unreachable" => "无法连接该地址",
        "api_blocked" => "不支持内网地址。如需使用，请联系管理员在服务器设置中允许",
        "api_moved" => "该地址会重定向，请填写最终地址",
        "no_model" => "模型不存在",
        "no_list" => "该地址未提供模型列表，请手动填写模型名",
        "bad_address" => "地址格式错误，示例：https://api.example.com/v1",
        "api_refused" => "模型 API 拒绝了这个请求",
        "api_down" => "模型 API 服务出错，请稍后重试",
        "too_long" => "内容过长，超出模型上限",
        "no_balance" => "该 API 未提供余额查询，可手动填写查询路径",
        _ => "模型 API 的回答不完整",
    }
}
impl From<Trouble> for Fail {
    fn from(t: Trouble) -> Self {
        Self { detail: Some(t.detail).filter(|d| !d.is_empty()), ..Self::new(409, t.reason, why(t.reason)) }
    }
}

// ---- the APIs of one person

pub async fn news(conn: &mut Conn, user_id: &str, since: i64) -> Res<Vec<Value>> {
    store::news(conn, user_id, since).await
}
/// Without a check of who asks.
pub async fn one(conn: &mut Conn, id: &str) -> Res<Option<Api>> {
    store::get(conn, id).await
}
pub async fn mine(app: &App, owner_id: &str, id: &str) -> Res<Api> {
    store::get(&app.db, id).await?.filter(|a| a.owner_id == owner_id && !a.deleted).ok_or_else(not_found)
}

/// What an owner fills in.
#[derive(Debug, Clone, Deserialize)]
pub struct Draft {
    pub name: String,
    pub protocol: Protocol,
    pub base_url: String,
    /// Left out when it stays as it was.
    #[serde(default)]
    pub key: Option<String>,
    /// Model names entered by hand.
    #[serde(default)]
    pub typed: Vec<String>,
    /// Only these; all when left out.
    #[serde(default)]
    pub chosen: Option<Vec<String>>,
    #[serde(default)]
    pub balance_from: Option<BalanceFrom>,
    /// Chosen by the page: sending the same one again adds nothing.
    #[serde(default)]
    pub client_id: Option<String>,
}

pub struct Found {
    pub base_url: String,
    pub models: Vec<Model>,
    /// The list is there for everybody, so nobody knows yet whether the key is right.
    pub open: bool,
}

pub fn access(app: &App, api: &Api) -> Res<Access> {
    let key = if api.key.is_empty() { String::new() } else { app.vault.read(&api.key, &api.id)? };
    Ok(Access { protocol: api.protocol, base_url: api.base_url.clone(), key, hosts: Arc::new(app.config.api_hosts.clone()) })
}

/// To an address that is in nobody's list.
pub fn access_to(app: &App, base_url: &str, key: String) -> Access {
    Access { protocol: Protocol::Openai, base_url: base_url.to_owned(), key, hosts: Arc::new(app.config.api_hosts.clone()) }
}

fn clean(key: Option<&str>) -> Res<Option<String>> {
    let key = key.map(str::trim);
    if key.is_some_and(|k| k.len() > 4000 || !k.bytes().all(|b| (33..127).contains(&b))) {
        return Err(Fail::new(422, "bad_key", "密钥包含无效字符，请重新复制"));
    }
    Ok(key.map(str::to_owned))
}

/// The key to use for an address, or `None` when the one stored for `old`, its address until now, stays:
/// that goes only to the host it was given for.
pub fn new_key(given: Option<&str>, base_url: &str, old: Option<&str>) -> Res<Option<String>> {
    match (clean(given)?, old) {
        (None, Some(old)) if client::same_host(old, base_url) => Ok(None),
        (None, Some(_)) => Err(Fail::new(422, "key_needed", "地址已变更，请重新填写密钥")),
        (given, _) => Ok(Some(given.unwrap_or_default())),
    }
}

/// Tries an address and a key as they were entered, and reads which models there are. Nothing is stored.
pub async fn probe(app: &App, draft: &Draft, old: Option<&Api>) -> Res<Found> {
    let key = match (new_key(draft.key.as_deref(), &draft.base_url, old.map(|a| a.base_url.as_str()))?, old) {
        (None, Some(api)) => access(app, api)?.key,
        (key, _) => key.unwrap_or_default(),
    };
    let mut access =
        Access { protocol: draft.protocol, base_url: draft.base_url.clone(), key, hosts: Arc::new(app.config.api_hosts.clone()) };
    let mut typed: Vec<Model> = Vec::new();
    for name in draft.typed.iter().map(|n| n.trim()).filter(|n| !n.is_empty() && n.len() <= 200).take(100) {
        typed.push(Model { id: name.into(), name: name.into(), typed: true, ..Default::default() });
    }
    let (mut models, open) = client::probe(&mut access, typed.first()).await?;
    let known: HashSet<String> = models.iter().map(|m| m.id.clone()).collect();
    models.extend(typed.into_iter().filter(|m| !known.contains(&m.id)));
    Ok(Found { base_url: access.base_url, models, open })
}

fn name_of(draft: &Draft) -> Res<String> {
    let name: String = draft.name.trim().chars().take(40).collect();
    if name.is_empty() { Err(Fail::new(400, "bad_name", "请填写名称")) } else { Ok(name) }
}
/// What is wrong in it without asking the API.
pub fn check(draft: &Draft) -> Res<()> {
    name_of(draft)?;
    draft.balance_from.as_ref().map_or(Ok(()), balance::check)
}
/// The one that was added before with the same request.
pub async fn added(conn: &mut Conn, owner_id: &str, draft: &Draft) -> Res<Option<String>> {
    match &draft.client_id {
        Some(client_id) => store::added(conn, owner_id, client_id).await,
        None => Ok(None),
    }
}
/// As it is now, while its owner is locked. Whoever has looked at an older address or key has to look again.
pub async fn again(tx: &mut Tx, seen: &Api) -> Res<Api> {
    let api = store::get(&mut **tx, &seen.id).await?.filter(|a| !a.deleted).ok_or_else(not_found)?;
    if api.keyed_at != seen.keyed_at {
        return Err(Fail::new(409, "changed_meanwhile", "内容已在其他位置更新，请重新打开后编辑"));
    }
    Ok(api)
}
/// Stores what `probe` has found to work. For a new one `old` is empty.
pub async fn save(app: &App, tx: &mut Tx, owner_id: &str, draft: &Draft, found: &Found, old: Option<Api>) -> Res<String> {
    let name = name_of(draft)?;
    if found.models.is_empty() {
        return Err(Trouble::new("no_list", "").into());
    }
    if let Some(from) = &draft.balance_from {
        balance::check(from)?;
    }
    let new = old.is_none();
    let mut api = old.unwrap_or_else(|| Api {
        id: new_id("api"),
        owner_id: owner_id.into(),
        name: String::new(),
        protocol: draft.protocol,
        base_url: String::new(),
        key: vec![],
        keyed_at: 0,
        models: Json(vec![]),
        chosen: None,
        enabled: true,
        problem: None,
        balance_from: None,
        balance: None,
        deleted: false,
    });
    let key = clean(draft.key.as_deref())?;
    let moved = new || key.is_some() || api.base_url != found.base_url || api.protocol != draft.protocol;
    if moved {
        api.keyed_at = now();
        api.balance = None;
    }
    if let Some(key) = key {
        api.key = if key.is_empty() { vec![] } else { app.vault.seal(&key, &api.id)? };
    }
    (api.name, api.protocol, api.base_url) = (name, draft.protocol, found.base_url.clone());
    api.models = Json(found.models.clone());
    api.chosen = draft.chosen.clone().map(|c| Json(c.into_iter().filter(|id| found.models.iter().any(|m| m.id == *id)).collect()));
    api.balance_from = draft.balance_from.clone().map(Json);
    if new {
        store::add(tx, &api, draft.client_id.as_deref()).await?
    } else {
        store::save(tx, &api).await?
    }
    if moved || !found.open {
        set_problem(tx, &api, None).await?;
    }
    Ok(api.id)
}
pub async fn set_enabled(tx: &mut Tx, api: &mut Api, enabled: bool) -> Res<()> {
    api.enabled = enabled;
    store::save(tx, api).await
}
pub async fn remove(tx: &mut Tx, api: &Api) -> Res<()> {
    store::remove(tx, api).await
}

/// What went wrong the last time, for its owner: a reason and what the API said. `None` when it works.
pub async fn set_problem(tx: &mut Tx, api: &Api, trouble: Option<(&str, &str)>) -> Res<()> {
    store::set_problem(tx, api, trouble).await
}
/// A model does not take `images` or `tools`: it is not tried again until the list is read anew.
pub async fn learn(tx: &mut Tx, api: &Api, model: &str, what: &str) -> Res<()> {
    store::learn(tx, api, model, what).await
}

pub async fn read_balance(app: &App, api: &Api) -> Res<Balance> {
    let from = api.balance_from.as_ref().map(|f| &f.0);
    Ok(balance::read(&access(app, api)?, from, api.balance.as_ref().map(|b| b.way.as_str())).await?)
}
pub async fn set_balance(tx: &mut Tx, api: &Api, balance: &Balance) -> Res<()> {
    store::set_balance(tx, api, balance).await
}

// ---- who may use it

/// What an owner may do with an API. Nobody else may do anything with it.
#[derive(Debug, Clone)]
pub struct Right {
    pub api: Api,
    pub models: Vec<Model>,
    /// Why it cannot be used right now.
    pub off: Option<&'static str>,
}
pub async fn right(conn: &mut Conn, api_id: &str, user_id: &str) -> Res<Option<Right>> {
    let Some(api) = store::get(&mut *conn, api_id).await?.filter(|a| a.owner_id == user_id) else { return Ok(None) };
    let models = api.models.iter().filter(|m| api.chosen.as_ref().is_none_or(|c| c.contains(&m.id))).cloned().collect();
    let off = match () {
        () if api.deleted => Some("api_deleted"),
        () if !api.enabled => Some("api_off"),
        () => None,
    };
    Ok(Some(Right { api, models, off }))
}

// ---- once administrators could let others use theirs

/// (API, user) of what is still open to somebody.
pub async fn granted(app: &App) -> Res<Vec<(String, String)>> {
    store::granted(&app.db).await
}
/// They get one of their own that is the same, limited to the models they could use. `None` when another gateway did it, or it is gone.
pub async fn make_own(app: &App, tx: &mut Tx, api_id: &str, user_id: &str) -> Res<Option<String>> {
    let Some(models) = store::end_grant(tx, api_id, user_id).await? else { return Ok(None) };
    let Some(mut api) = store::get(&mut **tx, api_id).await?.filter(|a| !a.deleted) else { return Ok(None) };
    let key = access(app, &api).map(|a| a.key).unwrap_or_default(); // one that cannot be read has to be entered again
    (api.id, api.owner_id, api.keyed_at) = (new_id("api"), user_id.to_owned(), now());
    api.key = if key.is_empty() { vec![] } else { app.vault.seal(&key, &api.id)? };
    let within = |m: &&Model| [&api.chosen, &models].into_iter().flatten().all(|list| list.contains(&m.id));
    if api.chosen.is_some() || models.is_some() {
        api.chosen = Some(Json(api.models.iter().filter(within).map(|m| m.id.clone()).collect()));
    }
    store::add(tx, &api, None).await?;
    store::save(tx, &api).await?;
    Ok(Some(api.id))
}

// ---- what was used

pub async fn used(tx: &mut Tx, usage: &Usage<'_>) -> Res<()> {
    store::add_usage(tx, usage).await
}
pub async fn usage(app: &App, user_id: &str, since: i64) -> Res<Vec<Value>> {
    store::usage(&app.db, user_id, since).await
}
