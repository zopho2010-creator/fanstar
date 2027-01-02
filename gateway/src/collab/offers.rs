//! What a Bot would do outside this chat in the name of its owner: a message to others, a new group, other settings of a Bot.
//! It only says so; nothing happens until its owner agrees, perhaps to something they changed first.
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::{Map, Value, json};

use super::{
    apis::{self, Chosen},
    find,
    groups::{self, Guests},
    handover, lookup,
    store::{self, Offer},
    talk, team,
};
use crate::{
    bots::{self, Bot},
    chat,
    identity::User,
    platform::{App, Fail, Res, Tx, new_id, not_found},
    runs::{self, Run},
};

/// So many things one answer may propose, and so much of a list is named when something was not found.
const MOST: i64 = 5;
const NAMED: usize = 20;
const MOST_MESSAGES: usize = 30;

fn wrong(why: impl Into<String>) -> Fail {
    Fail::new(422, "invalid", why)
}
fn parse<T: DeserializeOwned>(what: Value) -> Res<T> {
    serde_json::from_value(what).map_err(|e| wrong(format!("参数不对：{e}")))
}

#[derive(Deserialize)]
struct Message {
    /// Where it goes: a chat, or a friend there is no chat with in the list.
    chat: Option<String>,
    user: Option<String>,
    name: String,
    #[serde(default)]
    text: String,
    /// Of this chat, passed on before the text.
    #[serde(default)]
    messages: Vec<String>,
}
#[derive(Deserialize)]
struct Group {
    title: String,
    #[serde(default)]
    users: Vec<String>,
    #[serde(default)]
    bots: Vec<String>,
}
/// Only what becomes different.
#[derive(Deserialize)]
struct Change {
    id: String,
    name: Option<String>,
    persona: Option<String>,
    model: Option<String>,
    effort: Option<String>,
    /// Empty: the login of the computer itself.
    account: Option<String>,
}

// ---- what a Bot proposes

/// By id or name among what was found. More than one of a name has to be told apart.
fn pick<'a>(all: &'a [Value], kinds: &[&str], wanted: &str) -> Res<&'a Value> {
    let wanted = wanted.trim().trim_start_matches('@').to_lowercase();
    let fits = |v: &Value| v.as_str().is_some_and(|v| v.to_lowercase() == wanted);
    let all: Vec<&Value> = all.iter().filter(|v| v["kind"].as_str().is_some_and(|k| kinds.contains(&k))).collect();
    if let Some(one) = all.iter().find(|v| fits(&v["id"]) || fits(&v["chat_id"])) {
        return Ok(one);
    }
    let named: Vec<&Value> = all.iter().filter(|v| fits(&v["name"]) || fits(&v["username"])).copied().collect();
    let close = || all.iter().filter(|v| !wanted.is_empty() && v["name"].as_str().is_some_and(|n| n.to_lowercase().contains(&wanted)));
    let found = if named.is_empty() { close().copied().collect() } else { named };
    let list = |some: &[&Value], ids: bool| {
        let name = |v: &&Value| match (v["name"].as_str().unwrap_or_default(), v["id"].as_str().unwrap_or_default()) {
            (name, id) if ids => format!("{name}（{id}）"),
            (name, _) => name.to_owned(),
        };
        some.iter().take(NAMED).map(name).collect::<Vec<_>>().join("、")
    };
    match &found[..] {
        [one] => Ok(one),
        [] if all.is_empty() => Err(wrong(format!("找不到“{wanted}”，也没有别的可以选"))),
        [] => Err(wrong(format!("找不到“{wanted}”。有：{}", list(&all, false)))),
        several => Err(wrong(format!("有几个“{wanted}”，请写编号：{}", list(several, true)))),
    }
}
fn own(value: &Value) -> String {
    value.as_str().unwrap_or_default().to_owned()
}

#[derive(Deserialize)]
pub struct NewMessage {
    to: String,
    #[serde(default)]
    text: String,
    #[serde(default)]
    messages: Vec<i64>,
}
pub async fn message(app: &App, run: &Run, new: NewMessage) -> Res<String> {
    let text = new.text.trim();
    if text.is_empty() && new.messages.is_empty() {
        return Err(wrong("请写明要发的 text，或要转发的 messages"));
    }
    if text.chars().count() > chat::MAX_TEXT || new.messages.len() > MOST_MESSAGES {
        return Err(wrong(format!("一次最多 {} 字、{MOST_MESSAGES} 条消息", chat::MAX_TEXT)));
    }
    let hidden = allowed(app, run).await?;
    let all = find::known(app, &run.requested_by, &[]).await?;
    let to = pick(&all, &["group", "user"], &new.to)?;
    let mut tx = Tx::begin(&app.db).await?;
    let mut ids = Vec::new();
    for seq in new.messages {
        let found = chat::between(&mut tx, &run.chat_id, hidden.max(seq.saturating_sub(1)), seq, 1).await?.pop();
        let found = found.filter(|m| m.seq == seq && !m.recalled && m.sender_kind != "system");
        ids.push(found.ok_or_else(|| wrong(format!("这个聊天里没有编号为 {seq} 的消息，用 chat_read 看编号")))?.id);
    }
    drop(tx);
    let (name, chat) = (own(&to["name"]), to["chat_id"].as_str());
    let what = json!({"chat": chat, "user": to["id"].as_str().filter(|_| chat.is_none()), "name": name, "text": text, "messages": ids});
    propose(app, run, "message", chat.unwrap_or(&own(&to["id"])), what, &format!("发送到“{name}”")).await?;
    Ok(told("发送"))
}

#[derive(Deserialize)]
pub struct NewGroup {
    title: String,
    #[serde(default)]
    people: Vec<String>,
    #[serde(default)]
    bots: Vec<String>,
}
pub async fn group(app: &App, run: &Run, new: NewGroup) -> Res<String> {
    let title = crate::identity::check_name(&new.title)?;
    allowed(app, run).await?;
    let all = find::known(app, &run.requested_by, &[]).await?;
    let mut tx = Tx::begin(&app.db).await?;
    let (mut users, mut bots) = (Vec::new(), Vec::new());
    for name in &new.people {
        let id = own(&pick(&all, &["user"], name)?["id"]);
        if !crate::social::are_friends(&mut tx, &run.requested_by, &id).await? {
            return Err(wrong(format!("“{name}”不是对方的好友，不能邀请")));
        }
        users.push(id);
    }
    for name in &new.bots {
        let id = own(&pick(&all, &["bot"], name)?["id"]);
        let bot = bots::get(&mut tx, &id).await?;
        if bots::check_own(&bot, &run.requested_by).is_err() || bot.archived {
            return Err(wrong(format!("“{name}”不是对方的 Bot，或者已归档")));
        }
        bots.push(id);
    }
    drop(tx);
    if users.is_empty() && bots.is_empty() {
        return Err(wrong("请写明邀请哪些好友或 Bot"));
    }
    let what = json!({"title": title, "users": users, "bots": bots});
    propose(app, run, "group", &title.to_lowercase(), what, &format!("创建群聊“{title}”")).await?;
    Ok(told("创建"))
}

#[derive(Deserialize)]
pub struct NewChange {
    bot: String,
    name: Option<String>,
    persona: Option<String>,
    model: Option<String>,
    effort: Option<String>,
    account: Option<String>,
}
const DEFAULT_ACCOUNT: &str = "电脑默认登录";
/// Without anything to change it tells how the Bot is set now and what can be chosen.
pub async fn change(app: &App, run: &Run, new: NewChange) -> Res<String> {
    allowed(app, run).await?;
    let mut tx = Tx::begin(&app.db).await?;
    let mut all = Vec::new();
    for id in bots::owned_by(&mut tx, &run.requested_by).await? {
        let bot = bots::get(&mut tx, &id).await?;
        if !bot.archived && !bot.deleted {
            all.push(json!({"kind": "bot", "id": id, "name": bot.name}));
        }
    }
    let bot = bots::get(&mut tx, &own(&pick(&all, &["bot"], &new.bot)?["id"])).await?;
    let means = apis::means(&mut tx, Chosen::of(&bot)).await?;
    drop(tx);
    let harness = means.harness.unwrap_or_default();
    let choices = |list: &[fan_protocol::Choice]| -> Vec<(String, String)> {
        list.iter().filter(|c| c.id != "default").map(|c| (c.id.clone(), c.name.clone())).collect()
    };
    let (models, efforts) = (choices(&harness.models), choices(&harness.efforts));
    // With an API it uses no account, and on the computer of a friend not one of its own.
    let accounts: Vec<(String, String)> = if bot.api_id.is_some() || bot.lent || harness.accounts.len() < 2 {
        vec![]
    } else {
        let name = |a: &fan_protocol::Account| if a.name.is_empty() { DEFAULT_ACCOUNT.into() } else { a.name.clone() };
        harness.accounts.iter().map(|a| (a.id.clone(), name(a))).collect()
    };
    let now = [
        bot.model.clone().or(harness.model).unwrap_or_default(),
        bot.effort.clone().or(harness.effort).unwrap_or_default(),
        bot.account.clone().unwrap_or_default(),
    ];
    let mut what = Map::new();
    let name = new.name.as_deref().map(str::trim).filter(|n| !n.is_empty() && *n != bot.name);
    let persona = new.persona.as_deref().map(str::trim).filter(|p| *p != bot.persona);
    what.extend([("name", name), ("persona", persona)].into_iter().filter_map(|(key, v)| Some((key.to_owned(), json!(v?)))));
    let asked = [
        ("model", "模型", &new.model, &models),
        ("effort", "推理强度", &new.effort, &efforts),
        ("account", "账户", &new.account, &accounts),
    ];
    for ((key, word, wanted, list), now) in asked.into_iter().zip(&now) {
        let Some(wanted) = wanted.as_deref().map(str::trim).filter(|w| !w.is_empty()) else { continue };
        let found = list.iter().find(|(id, name)| id.eq_ignore_ascii_case(wanted) || name.eq_ignore_ascii_case(wanted));
        let Some((id, _)) = found else {
            let names: Vec<&str> = list.iter().map(|(_, name)| name.as_str()).collect();
            let why = if names.is_empty() { "它现在没有可以换的".into() } else { format!("可以选：{}", names.join("、")) };
            return Err(wrong(format!("没有“{wanted}”这个{word}。{why}")));
        };
        if id != now {
            what.insert(key.to_owned(), json!(id));
        }
    }
    if what.is_empty() {
        let called =
            |list: &[(String, String)], id: &str| list.iter().find(|(x, _)| x == id).map_or(id.to_owned(), |(_, name)| name.clone());
        let names = |list: &[(String, String)]| list.iter().map(|(_, name)| name.clone()).collect::<Vec<_>>();
        let [model, effort, account] = &now;
        return Ok(json!({
            "note": "没有提议任何修改。这是它现在的设置和可以选的",
            "name": bot.name, "persona": bot.persona,
            "model": called(&models, model), "models": names(&models),
            "effort": called(&efforts, effort), "efforts": names(&efforts),
            "account": called(&accounts, account), "accounts": names(&accounts),
        })
        .to_string());
    }
    what.insert("id".into(), json!(bot.id));
    propose(app, run, "bot", &bot.id, Value::Object(what), &format!("修改“{}”", bot.name)).await?;
    Ok(told("修改"))
}

fn told(yes: &str) -> String {
    format!("回复下面会有一张写明内容的卡片，对方点“{yes}”才生效，现在还没有做。告诉对方等确认就行，不用把内容再写一遍。")
}
/// Names of chats, friends and other Bots are told, so it is the same as with looking elsewhere. Returns what of this chat is hidden.
async fn allowed(app: &App, run: &Run) -> Res<i64> {
    let mut tx = Tx::begin(&app.db).await?;
    lookup::alone_with_owner(&mut tx, run, "只有和主人私聊时才能提议这件事，在这里请直接说明").await?;
    lookup::hidden_before(&mut tx, run, &run.requested_by).await
}
async fn propose(app: &App, run: &Run, kind: &str, about: &str, what: Value, text: &str) -> Res<()> {
    let mut tx = Tx::begin(&app.db).await?;
    let chat = chat::open_for(&mut tx, &run.requested_by, &run.chat_id).await?;
    let new = store::Proposal {
        id: &new_id("t"),
        chat_id: &chat.id,
        run_id: &run.id,
        bot_id: &run.bot_id,
        kind,
        about,
        to_bot: None,
        note: "",
        what: Some(&what),
    };
    store::propose(&mut tx, &new).await?;
    if store::offered(&mut tx, &run.id).await? > MOST {
        return Err(Fail::new(429, "too_many", format!("一次回复最多提议 {MOST} 件事")));
    }
    handover::tell(&mut tx, run, &chat, text).await?;
    tx.commit().await
}

// ---- what its owner says to it

/// `edits` takes the place of what the Bot proposed. Returns the chat it led to, if any.
pub async fn accept(app: &App, user: &User, id: &str, edits: &Map<String, Value>) -> Res<Option<String>> {
    let mut tx = Tx::begin(&app.db).await?;
    let offer = store::offer(&mut tx, id).await?.ok_or_else(not_found)?;
    let chat = chat::open_for(&mut tx, &user.id, &offer.chat_id).await?;
    if runs::get_in(&mut tx, &offer.run_id).await?.requested_by != user.id {
        return Err(not_found());
    }
    let what = changed(&offer, edits);
    // Whoever is first decides it, also when both taps came from the same person.
    if !store::set_proposal(&mut tx, &offer.chat_id, id, "done").await? {
        return Err(Fail::new(409, "decided", "这个提议已经处理过了"));
    }
    tx.commit().await?;
    match act(app, user, &offer, what).await {
        Ok((text, to)) => {
            let mut tx = Tx::begin(&app.db).await?;
            let mut line = json!({"kind": "event", "event": "note", "by": offer.bot_id, "who": [], "text": text});
            if let Some(to) = &to {
                line["topic"] = json!(to);
            }
            chat::add_line(&mut tx, &chat.id, line).await?;
            tx.commit().await?;
            Ok(to)
        }
        Err(why) => {
            let mut tx = Tx::begin(&app.db).await?;
            store::reopen(&mut tx, &offer.chat_id, id).await?;
            tx.commit().await?;
            Err(why)
        }
    }
}
/// Whom it goes to and which Bot it is about stays as it was shown.
fn changed(offer: &Offer, edits: &Map<String, Value>) -> Value {
    let may: &[&str] = match offer.kind.as_str() {
        "message" => &["text"],
        "group" => &["title", "users", "bots"],
        _ => &["name", "persona", "model", "effort", "account"],
    };
    let mut what = offer.what.clone();
    for (key, value) in edits.iter().filter(|(key, _)| may.contains(&key.as_str())) {
        what[key] = value.clone();
    }
    what
}
/// Everything is checked again where it is done: this may be long after it was proposed.
async fn act(app: &App, user: &User, offer: &Offer, what: Value) -> Res<(String, Option<String>)> {
    match offer.kind.as_str() {
        "message" => {
            let Message { chat, user: friend, name, text, messages } = parse(what)?;
            let text = text.trim();
            if text.is_empty() && messages.is_empty() {
                return Err(wrong("请填写要发送的内容"));
            }
            if text.chars().count() > chat::MAX_TEXT {
                return Err(wrong(format!("一条消息最多 {} 字", chat::MAX_TEXT)));
            }
            let chat = match chat {
                Some(id) => id,
                None => team::open_chat(app, user, friend.as_deref(), None).await?,
            };
            // Proposed again later in the same answer it is another message.
            let client_id = format!("{}:{}", offer.id, offer.created_at);
            let to = std::slice::from_ref(&chat);
            if messages.is_empty() {
                talk::hand_out(app, user, vec![], to, text, &client_id).await?;
            } else {
                talk::forward(app, user, &talk::Passed { messages: &messages, item: None }, to, text, &client_id).await?;
            }
            Ok((format!("已发送到“{name}”"), Some(chat)))
        }
        "group" => {
            let Group { title, users, bots } = parse(what)?;
            if users.len() > 50 || bots.len() > 50 {
                return Err(wrong("选择数量过多"));
            }
            let id = groups::create(app, user, &title, &Guests { users, bots }).await?;
            Ok((format!("已创建群聊“{}”", title.trim()), Some(id)))
        }
        _ => {
            let new: Change = parse(what)?;
            let Bot { name: before, .. } = bots::mine(app, &user.id, &new.id).await?;
            let words = [
                ("名称", new.name.is_some()),
                ("人设", new.persona.is_some()),
                ("模型", new.model.is_some()),
                ("推理强度", new.effort.is_some()),
                ("账户", new.account.is_some()),
            ];
            let words: Vec<&str> = words.into_iter().filter(|(_, given)| *given).map(|(word, _)| word).collect();
            if words.is_empty() {
                return Err(wrong("没有要修改的内容"));
            }
            team::edit(app, user, &new.id, |d| {
                let Change { name, persona, model, effort, account, .. } = new;
                d.name = name.unwrap_or_else(|| d.name.clone());
                d.persona = persona.unwrap_or_else(|| d.persona.clone());
                d.model = model.or_else(|| d.model.clone());
                d.effort = effort.or_else(|| d.effort.clone());
                d.account = account.or_else(|| d.account.clone());
            })
            .await?;
            Ok((format!("已修改“{before}”的{}", words.join("、")), None))
        }
    }
}
