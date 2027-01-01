//! Writing, forwarding and taking back messages. The same for people and Bots, in private and in groups.
use std::collections::BTreeSet;

use serde_json::{Value, json};

use crate::{
    bots,
    chat::{self, Actor, Chat, Message, Post, Posted},
    collab::{assistant, brief, bundle, partner, speech, tasks, topics, work},
    identity::{self, User},
    platform::{App, Fail, Res, Tx, not_found, push::Push},
    runs, social,
};

/// Call it with the user's scope locked: every way to lose this right locks that scope as well.
pub(super) async fn check_may_write(tx: &mut Tx, user_id: &str, chat: &Chat) -> Res<()> {
    if chat.kind == "group" {
        return Ok(());
    }
    match partner(tx, chat, user_id).await? {
        (Actor::User, other) => social::check_can_write(tx, user_id, &other).await,
        (Actor::Bot, id) => {
            let bot = bots::get(tx, &id).await?;
            assistant::check_room(tx, chat, user_id).await?;
            assistant::may_use(tx, chat, &bot, user_id).await
        }
    }
}

pub struct NewMessage<'a> {
    pub text: &'a str,
    pub files: &'a [String],
    /// Ids of people and Bots, "all" for every person, "bots" for every Bot.
    pub mentions: &'a [String],
    pub reply_to: Option<&'a str>,
    pub client_id: &'a str,
    pub now: bool,
}

pub async fn send(app: &App, user: &User, chat_id: &str, new: &NewMessage<'_>) -> Res<Posted> {
    if new.files.len() > chat::MAX_FILES {
        return Err(Fail::new(400, "too_many_files", format!("一次最多发 {} 个附件", chat::MAX_FILES)));
    }
    let voices = chat::own_voices(app, &user.id, new.files).await?;
    if !voices.is_empty() {
        let mut check = Tx::begin(&app.db).await?;
        let chat = chat::open_for(&mut check, &user.id, chat_id).await?;
        check_may_write(&mut check, &user.id, &chat).await?;
        assistant::check_words(&chat, !new.files.is_empty())?;
        drop(check);
        speech::before_bots(app, user, &[chat_id.to_owned()], &voices).await?;
    }
    let mut tx = Tx::begin(&app.db).await?;
    let everyone = new.mentions.iter().any(|m| m == "all");
    let people = chat::members_in(&mut tx, chat_id, Actor::User).await?;
    if !people.contains(&user.id) {
        return Err(not_found());
    }
    let called: Vec<String> = people.iter().filter(|id| **id != user.id && (everyone || new.mentions.contains(id))).cloned().collect();
    tx.users(called.iter().chain([&user.id])).await?;
    let chat = chat::open_for(&mut tx, &user.id, chat_id).await?;
    check_may_write(&mut tx, &user.id, &chat).await?;
    assistant::check_words(&chat, !new.files.is_empty())?;
    tx.chat(chat_id).await?;
    let bots = chat::members_in(&mut tx, chat_id, Actor::Bot).await?;
    let most = if bots.is_empty() { chat::MAX_TEXT } else { chat::MAX_TEXT_FOR_BOTS };
    if new.text.chars().count() > most {
        return Err(Fail::new(400, "too_long", format!("一条消息最多 {most} 字")));
    }
    let known: Vec<String> =
        new.mentions.iter().filter(|id| *id == "all" || *id == "bots" || people.contains(id) || bots.contains(id)).cloned().collect();
    let post = Post { text: new.text, files: new.files, mentions: &known, reply_to: new.reply_to, client_id: new.client_id };
    let posted = chat::post(&mut tx, chat_id, &user.id, &post, &called).await?;
    if !posted.repeated {
        topics::name(&mut tx, &chat, &bots, new.text).await?;
        let bots = work::targets(&mut tx, &chat, &user.id, &known, new.reply_to).await?;
        let said = work::Said { message_id: &posted.id, seq: posted.seq, by: &user.id, now: new.now };
        work::deliver(&mut tx, &chat, &[said], &bots).await?;
        tell(&mut tx, user, &chat, &posted, &called).await?;
    }
    tx.commit().await?;
    Ok(posted)
}

/// People whose page is closed hear of a message.
async fn tell(tx: &mut Tx, user: &User, chat: &Chat, posted: &Posted, called: &[String]) -> Res<()> {
    let text = chat::message_in(tx, &posted.id).await?.map(|m| brief(&m.parts)).unwrap_or_default();
    for person in chat::members_in(tx, &chat.id, Actor::User).await? {
        let quiet = chat::pref_in(tx, &person, &chat.id).await?.is_none_or(|p| p.muted) && !called.contains(&person);
        if person == user.id || quiet {
            continue;
        }
        let text = if chat.kind == "group" { format!("{}：{text}", user.display_name) } else { text.clone() };
        let title = chat.title.as_deref().unwrap_or(&user.display_name);
        let kind = if called.contains(&person) {
            "mention"
        } else if chat.kind == "group" {
            "group"
        } else {
            "message"
        };
        identity::tell(
            tx,
            &person,
            &Push { kind, title, text: &text, open: format!("/chat/{}", chat.id), tag: format!("chat:{}", chat.id) },
        )
        .await?;
    }
    Ok(())
}

pub struct Passed<'a> {
    pub messages: &'a [String],
    /// Only this one of the messages that were passed on together in the first one.
    pub item: Option<usize>,
}
/// Every target chat is its own transaction; repeating the call completes what is missing and doubles nothing.
pub async fn forward(app: &App, user: &User, what: &Passed<'_>, chats: &[String], note: &str, client_id: &str) -> Res<()> {
    let mut originals: Vec<Message> = Vec::new();
    for id in what.messages.iter().collect::<BTreeSet<_>>() {
        originals.push(chat::readable(app, &user.id, id).await?);
    }
    let mut voices = Vec::new();
    for part in originals.iter().flat_map(|m| chat::files_in(&m.parts)).filter(|p| p["seconds"].is_number() && p["text"].is_null()) {
        voices.push(chat::readable_file(app, &user.id, part["id"].as_str().unwrap_or_default()).await?);
    }
    speech::before_bots(app, user, chats, &voices).await?;
    if !voices.is_empty() {
        for message in &mut originals {
            *message = chat::readable(app, &user.id, &message.id).await?;
        }
    }
    originals.sort_by(|a, b| (&a.chat_id, a.seq).cmp(&(&b.chat_id, b.seq)));
    // One stays what it is. Several would push away what else is said there, and lose who said them.
    let copy = if originals.len() > 1 {
        let mut tx = Tx::begin(&app.db).await?;
        bundle::together(&mut tx, originals).await?
    } else {
        let parts = originals.pop().map(|m| m.parts).unwrap_or_else(|| json!([]));
        bundle::shown_elsewhere(what.item.map_or(parts.clone(), |n| parts[0]["items"][n]["parts"].clone()))?
    };
    hand_out(app, user, vec![copy], chats, note, client_id).await
}
/// The same messages into several chats, with a word of one's own behind them. They arrive together: a Bot reads what it is to do with them
/// before it begins. A new topic is called after that word, else after what was passed on.
pub(super) async fn hand_out(app: &App, user: &User, mut messages: Vec<Value>, chats: &[String], note: &str, client_id: &str) -> Res<()> {
    let first = messages.iter().flat_map(|m| m.as_array().into_iter().flatten()).find_map(|p| match p["kind"].as_str() {
        Some("text") => p["text"].as_str(),
        Some("record") => p["title"].as_str(),
        _ => None,
    });
    let about = if note.is_empty() { first.unwrap_or_default().to_owned() } else { note.to_owned() };
    if !note.is_empty() {
        messages.push(json!([{"kind": "text", "text": note}]));
    }
    for chat_id in chats.iter().collect::<BTreeSet<_>>() {
        let mut tx = Tx::begin(&app.db).await?;
        tx.user(&user.id).await?;
        let chat = chat::open_for(&mut tx, &user.id, chat_id).await?;
        check_may_write(&mut tx, &user.id, &chat).await?;
        let files = messages.iter().any(|m| !chat::files_in(m).is_empty());
        assistant::check_words(&chat, files)?;
        let bots = chat::members_in(&mut tx, chat_id, Actor::Bot).await?;
        let mut sent = Vec::new();
        for (i, parts) in messages.iter().enumerate() {
            let posted = chat::post_copy(&mut tx, chat_id, &user.id, parts, &format!("{client_id}:{i}")).await?;
            if !posted.repeated {
                topics::name(&mut tx, &chat, &bots, &about).await?;
                sent.push(posted);
            }
        }
        let answer = work::targets(&mut tx, &chat, &user.id, &[], None).await?;
        let said: Vec<_> = sent.iter().map(|p| work::Said { message_id: &p.id, seq: p.seq, by: &user.id, now: false }).collect();
        work::deliver(&mut tx, &chat, &said, &answer).await?;
        for posted in &sent {
            tell(&mut tx, user, &chat, posted, &[]).await?;
        }
        tx.commit().await?;
    }
    Ok(())
}

/// Put an emoji under a message, or take one's own away.
pub async fn react(app: &App, user: &User, message_id: &str, emoji: &str, on: bool) -> Res<()> {
    let row = chat::readable(app, &user.id, message_id).await?;
    let mut tx = Tx::begin(&app.db).await?;
    tx.user(&user.id).await?;
    let chat = chat::open_for(&mut tx, &user.id, &row.chat_id).await?;
    check_may_write(&mut tx, &user.id, &chat).await?;
    tx.chat(&chat.id).await?;
    let row = chat::message_in(&mut tx, message_id).await?.filter(|m| !m.recalled).ok_or_else(not_found)?;
    chat::react(&mut tx, &row, &user.id, emoji, on).await?;
    tx.commit().await
}

/// Take a message back. With `waiting` it only works while no Bot has begun with it, however long ago it was sent: the page puts
/// its text back into the box. Returns whether a Bot has read it already.
pub async fn recall(app: &App, user: &User, message_id: &str, waiting: bool) -> Res<bool> {
    let row = chat::readable(app, &user.id, message_id).await?;
    let mut tx = Tx::begin(&app.db).await?;
    tx.chat(&row.chat_id).await?;
    let row = chat::message_in(&mut tx, message_id).await?.filter(|m| !m.recalled).ok_or_else(not_found)?;
    let (started, open): (Vec<_>, Vec<_>) = runs::dues_of_message(&mut tx, message_id).await?.into_iter().partition(|d| d.run_id.is_some());
    if waiting && (!started.is_empty() || open.is_empty()) {
        return Err(Fail::new(409, "started", "Bot 已经开始处理这条消息"));
    }
    let unused = chat::recall(&mut tx, &user.id, &row, waiting).await?;
    runs::drop_dues(&mut tx, &open).await?;
    tasks::let_go(&mut tx, &open).await?;
    tx.commit().await?;
    app.files.delete(&unused).await;
    Ok(!started.is_empty())
}
