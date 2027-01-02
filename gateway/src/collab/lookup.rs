//! What a Bot can look up by itself while it answers: what is left to work with, the files of this chat, and, alone with its owner,
//! what was said elsewhere. It also begins a topic for something that is a matter of its own.
use std::collections::HashMap;

use serde_json::{Value, json};

use super::{
    apis::{self, Chosen},
    handed, plain, prompt, spoken_by, team, topics, work,
};
use crate::{
    bots::{self, Bot},
    chat::{self, Actor, Chat, Message, search::Search},
    identity, machines,
    platform::{App, DAY, Fail, Res, Tx, not_found, sha256_hex, words},
    runs::{self, Run},
};

fn wrong(why: impl Into<String>) -> Fail {
    Fail::new(422, "invalid", why)
}

/// What neither whoever asks nor the owner of the Bot can see is not for the Bot either.
pub(super) async fn hidden_before(tx: &mut Tx, run: &Run, owner_id: &str) -> Res<i64> {
    let mut hidden = 0;
    for person in [run.requested_by.as_str(), owner_id] {
        hidden = hidden.max(chat::pref_in(tx, person, &run.chat_id).await?.ok_or_else(not_found)?.hidden_before_seq);
    }
    Ok(hidden)
}

// ---- what is left

/// Bots that work with the same account share what is left of it.
struct Shared {
    key: String,
    names: Vec<String>,
    /// Only where it may be seen.
    known: Option<(Bot, apis::Means)>,
}

/// Of the Bots in this group, or, in private, of all of this person. Everybody reads the answer in a group, so there it is only what
/// everybody may see.
pub async fn quota(app: &App, run: &Run) -> Res<Vec<(Vec<String>, Value)>> {
    let mut tx = Tx::begin(&app.db).await?;
    let chat = chat::open_for(&mut tx, &run.requested_by, &run.chat_id).await?;
    let group = chat.kind == "group";
    let ids =
        if group { chat::members_in(&mut tx, &chat.id, Actor::Bot).await? } else { bots::owned_by(&mut tx, &run.requested_by).await? };
    let names = prompt::names(&mut tx, &chat.id).await?;
    let alone = chat::members_in(&mut tx, &chat.id, Actor::User).await?.len() == 1;
    let mut all: Vec<Shared> = Vec::new();
    for id in ids {
        let bot = bots::get(&mut tx, &id).await?;
        if bot.archived {
            continue;
        }
        let means = apis::means(&mut tx, Chosen::of(&bot)).await?;
        let own = bot.owner_id == run.requested_by && (!group || alone);
        let shown = team::may_show_quota(&bot, &means) && (own || (group && runs::slot(&mut tx, &chat.id, &id).await?.show_quota));
        let key = match (&bot.api_id, &bot.machine_id) {
            _ if !shown => id.clone(),
            (Some(api), _) => api.clone(),
            (None, machine) => format!("{machine:?}/{:?}/{:?}", bot.harness, bot.account),
        };
        let name = names.get(&id).unwrap_or(&bot.name).clone();
        match all.iter_mut().find(|s| s.key == key) {
            Some(same) => same.names.push(name),
            None => all.push(Shared { key, names: vec![name], known: shown.then_some((bot, means)) }),
        }
    }
    drop(tx);
    let mut out = Vec::new();
    for Shared { names, known, .. } in all {
        let left = match known {
            Some((bot, means)) => team::left(app, &bot, means).await,
            None => json!({"shown": false}),
        };
        out.push((names, left));
    }
    Ok(out)
}

// ---- files

/// The newest first.
pub async fn files(app: &App, run: &Run, query: &str, before: Option<i64>, most: i64) -> Res<Vec<chat::Sent>> {
    let mut tx = Tx::begin(&app.db).await?;
    chat::open_for(&mut tx, &run.requested_by, &run.chat_id).await?;
    let owner = bots::get(&mut tx, &run.bot_id).await?.owner_id;
    let hidden = hidden_before(&mut tx, run, &owner).await?;
    chat::files_between(&mut tx, &run.chat_id, hidden, before.unwrap_or(i64::MAX), &chat::search::words(query), most).await
}

/// Name and words of a file that was sent here.
pub async fn read_file(app: &App, run: &Run, id: &str) -> Res<(String, String)> {
    let gone = || wrong("这个聊天里没有这个文件，用 file_list 看有哪些");
    let mut tx = Tx::begin(&app.db).await?;
    chat::open_for(&mut tx, &run.requested_by, &run.chat_id).await?;
    let owner = bots::get(&mut tx, &run.bot_id).await?.owner_id;
    let hidden = hidden_before(&mut tx, run, &owner).await?;
    let file = chat::file_in(&mut tx, id).await?.filter(|f| f.chat_id == run.chat_id && f.seq.is_some_and(|seq| seq > hidden));
    let file = file.ok_or_else(gone)?;
    drop(tx);
    if file.seconds.is_some() {
        return Ok((file.name, file.text.ok_or_else(|| wrong("这条语音还没有转成文字，请对方先点“转文字”"))?));
    }
    if file.mime.starts_with("image/") {
        return Err(wrong("这是图片，没有能读的文字。要看图片，请对方引用那条消息再问一次"));
    }
    if file.size > words::LARGEST {
        return Err(wrong("这个文件超过 20 MB，读不了"));
    }
    let bytes = match (&file.machine_id, &file.held) {
        (Some(machine), Some(held)) => machines::read_all_held(app, machine, held, words::LARGEST as usize).await?,
        _ => tokio::fs::read(app.files.path(&file.blob)).await.map_err(|_| gone())?,
    };
    let text = words::of(&file.name, bytes).await?;
    Ok((file.name, text))
}

// ---- what was said elsewhere

/// Only alone with its owner: in a group everybody would read what there is somewhere else, and the computer of a friend would keep it.
pub(super) async fn alone_with_owner(tx: &mut Tx, run: &Run, why: &str) -> Res<()> {
    let chat = chat::open_for(tx, &run.requested_by, &run.chat_id).await?;
    let bot = bots::get(tx, &run.bot_id).await?;
    if chat.kind != "direct" || bot.owner_id != run.requested_by {
        return Err(Fail::new(403, "private_only", why));
    }
    if bot.lent {
        return Err(Fail::new(403, "private_only", "你在好友的电脑上工作，不能使用主人的其他聊天、好友和 Bot"));
    }
    Ok(())
}

async fn may_look_elsewhere(tx: &mut Tx, run: &Run) -> Res<()> {
    alone_with_owner(tx, run, "只有和主人私聊时才能查其他聊天。这里只能用 chat_read 看当前聊天").await
}

pub struct Elsewhere {
    pub items: Value,
    /// What these chats are called, by their ids.
    pub chats: HashMap<String, String>,
    pub names: HashMap<String, String>,
}
pub async fn search(app: &App, run: &Run, text: &str, before: Option<&str>) -> Res<Elsewhere> {
    let mut tx = Tx::begin(&app.db).await?;
    may_look_elsewhere(&mut tx, run).await?;
    drop(tx);
    let search = Search { user_id: &run.requested_by, text, chat_id: None, topics: false, files: false, before };
    let items = chat::search::search(app, &search).await?;
    let (mut chats, mut names) = (HashMap::new(), HashMap::new());
    let mut tx = Tx::begin(&app.db).await?;
    for id in items["items"].as_array().into_iter().flatten().filter_map(|i| i["chat_id"].as_str()) {
        if !chats.contains_key(id) {
            let there = prompt::names(&mut tx, id).await?;
            chats.insert(id.to_owned(), called(&chat::get(&mut tx, id).await?, &run.requested_by, &there));
            names.extend(there);
        }
    }
    Ok(Elsewhere { items, chats, names })
}
fn called(chat: &Chat, user_id: &str, names: &HashMap<String, String>) -> String {
    if chat.kind == "group" {
        return chat.title.clone().filter(|t| !t.is_empty()).unwrap_or_else(|| "群聊".into());
    }
    let other = names.iter().find(|(id, _)| *id != user_id).map_or("已离开的人", |(_, name)| name);
    match &chat.title {
        Some(title) => format!("{other} · {title}"),
        None => other.to_owned(),
    }
}

/// So many messages before and after the one that was found.
const AROUND: i64 = 5;
pub async fn around(app: &App, run: &Run, chat_id: &str, seq: i64) -> Res<(String, Vec<Message>, HashMap<String, String>)> {
    let mut tx = Tx::begin(&app.db).await?;
    may_look_elsewhere(&mut tx, run).await?;
    let gone = || wrong("找不到这个聊天，chat 要写搜索结果里的编号");
    let mine = chat::pref_in(&mut tx, &run.requested_by, chat_id).await?.ok_or_else(gone)?;
    let chat = chat::get(&mut tx, chat_id).await?;
    let names = prompt::names(&mut tx, chat_id).await?;
    let from = mine.hidden_before_seq.max(seq.saturating_sub(AROUND + 1));
    let found = chat::between(&mut tx, chat_id, from, seq.saturating_add(AROUND), 2 * AROUND + 1).await?;
    Ok((called(&chat, &run.requested_by, &names), found, names))
}
pub(super) fn said(message: &Message, names: &HashMap<String, String>) -> Option<(String, String)> {
    if message.recalled || message.sender_kind == "system" {
        return None;
    }
    let text = format!("{}{}", plain(&message.parts), handed(&message.parts));
    (!text.is_empty()).then(|| (spoken_by(message, names).to_owned(), text))
}

// ---- a topic

const MOST_TOPICS: i64 = 3;
const TITLE: usize = 40;
const NOTE: usize = 4000;

/// Something that is a matter of its own goes on in a topic of its own, at once. Returns its name.
pub async fn begin_topic(app: &App, run: &Run, title: &str, note: &str) -> Res<String> {
    let title: String = title.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(TITLE).collect();
    let note = note.trim();
    if title.is_empty() || note.is_empty() {
        return Err(wrong("请写明 title 和 note"));
    }
    if note.chars().count() > NOTE {
        return Err(wrong(format!("note 最多 {NOTE} 字")));
    }
    let user_id = run.requested_by.as_str();
    let mut tx = Tx::begin(&app.db).await?;
    let from = chat::open_for(&mut tx, user_id, &run.chat_id).await?;
    if from.kind != "direct" {
        return Err(Fail::new(409, "direct_only", "只有和 Bot 私聊时能新建话题，在群里请直接回答"));
    }
    // One that began this way does not begin others, or it would never end.
    let made_by_bot = |m: Message| m.parts.as_array().is_some_and(|all| all.iter().any(|p| p["type"] == "handover" && p["topic"] == true));
    if chat::message_in(&mut tx, &run.root_id).await?.is_some_and(made_by_bot) {
        return Err(Fail::new(409, "already_a_topic", "这个话题就是为这件事新建的，直接在这里做"));
    }
    drop(tx);
    let client_id = format!("{}:{}", run.id, sha256_hex(&title));
    let mut tx = Tx::begin(&app.db).await?;
    tx.user(user_id).await?;
    if chat::topic_with(&mut tx, from.home(), user_id, &client_id).await?.is_some() {
        return Ok(title); // asked for twice
    }
    drop(tx);
    if identity::limit(app, &format!("topics-of-run:{}", run.id), MOST_TOPICS, DAY).await.is_err() {
        return Err(Fail::new(429, "too_many", format!("一次回复最多新建 {MOST_TOPICS} 个话题")));
    }
    let mut tx = Tx::begin(&app.db).await?;
    tx.user(user_id).await?;
    let id = topics::open_in(&mut tx, user_id, &run.chat_id, None).await?;
    topics::name_as(&mut tx, &id, &title).await?;
    let bot = bots::get(&mut tx, &run.bot_id).await?;
    let topic = chat::get(&mut tx, &id).await?;
    tx.chat(&id).await?;
    let card = json!({"kind": "card", "type": "handover", "id": bot.id, "name": bot.name, "shape": bot.shape, "color": bot.color,
        "messages": 0, "files": 0, "text": note, "topic": true});
    let posted = chat::post_once(&mut tx, &id, user_id, &json!([{"kind": "text", "text": title}, card]), &client_id).await?;
    let message = work::Said { message_id: &posted.id, seq: posted.seq, by: user_id, now: false };
    work::deliver(&mut tx, &topic, &[message], std::slice::from_ref(&run.bot_id)).await?;
    tx.commit().await?;
    // The other chat is another transaction, as chats are only locked in order.
    let mut tx = Tx::begin(&app.db).await?;
    let line = json!({"kind": "event", "event": "note", "by": bot.id, "who": [], "text": format!("已新建话题“{title}”"), "topic": id});
    chat::add_line(&mut tx, &run.chat_id, line).await?;
    tx.commit().await?;
    Ok(title)
}
