//! Several topics with one Bot. A topic is a chat of its own with the same two members, so messages, context, unread and work are
//! separate and may go on at the same time. The plugins and what is chosen for the Bot belong to the chat it was opened from.
use super::{plain, prompt, store, talk, work};
use crate::{
    chat::{self, Actor, Chat, Message},
    identity::User,
    panel,
    platform::{App, Fail, Res, Tx, not_found},
    runs::{self, SlotChange},
};

const MOST: usize = 200;
const TITLE: usize = 40;
/// A name taken from the first sentence is shorter than one somebody may write.
const NAMED: usize = 20;
const CARRY_MESSAGES: i64 = 400;

/// This chat and all others with the same Bot: the one everything belongs to first.
pub(super) async fn family(tx: &mut Tx, chat: &Chat) -> Res<Vec<String>> {
    let home = chat.home().to_owned();
    let mut all = chat::topics_of(tx, &home).await?;
    all.insert(0, home);
    Ok(all)
}

/// Begin a topic, empty or with what was said in this chat up to a message.
pub async fn open(app: &App, user: &User, chat_id: &str, message_id: Option<&str>) -> Res<String> {
    let mut tx = Tx::begin(&app.db).await?;
    tx.user(&user.id).await?;
    let id = open_in(&mut tx, &user.id, chat_id, message_id).await?;
    tx.commit().await?;
    Ok(id)
}
/// The same as part of something else; the caller has locked the user.
pub(super) async fn open_in(tx: &mut Tx, user_id: &str, chat_id: &str, message_id: Option<&str>) -> Res<String> {
    let from = chat::open_for(tx, user_id, chat_id).await?;
    let bots = chat::members_in(tx, chat_id, Actor::Bot).await?;
    let bot_id =
        bots.first().filter(|_| from.kind == "direct").ok_or_else(|| Fail::new(409, "direct_only", "只能在与 Bot 的私聊中新建话题"))?;
    if from.guest_until.is_some() {
        return Err(Fail::new(409, "guest_only", "与留言助手的对话不能新建话题"));
    }
    talk::check_may_write(tx, user_id, &from).await?;
    let upto = match message_id {
        Some(id) => {
            let mine = chat::pref_in(tx, user_id, chat_id).await?.ok_or_else(not_found)?;
            let message = chat::message_in(tx, id).await?;
            Some(message.filter(|m| m.chat_id == chat_id && !m.recalled && m.seq > mine.hidden_before_seq).ok_or_else(not_found)?.seq)
        }
        None => None,
    };
    let family = family(tx, &from).await?;
    // One that nobody has written in is as good as a new one.
    let unused = if upto.is_none() { chat::unused_topic(tx, from.home()).await? } else { None };
    if unused.is_none() && family.len() > MOST {
        return Err(Fail::new(409, "too_many", format!("一个 Bot 最多 {MOST} 个话题，请先删除不用的")));
    }
    let id = match unused {
        Some(id) => id,
        None => chat::add_topic(tx, user_id, bot_id, from.home(), upto.map(|seq| (chat_id, seq))).await?,
    };
    let chosen = runs::slot(tx, chat_id, bot_id).await?; // it goes on as in the one it was opened from
    let slot = runs::slot(tx, &id, bot_id).await?;
    let same = SlotChange {
        model: Some(chosen.model),
        effort: Some(chosen.effort),
        context_limit: Some(chosen.context_limit),
        compact_at: Some(chosen.compact_at),
        permission: Some(chosen.permission),
        // What was brought from the computer stays in the folder it is about, and so does what branches off it. Anything new is where the Bot works.
        directory: Some(chosen.directory.filter(|_| upto.is_some())),
        ..Default::default()
    };
    runs::set_slot(tx, &id, bot_id, &same).await?;
    if upto.is_some() {
        let topic = chat::get(tx, &id).await?;
        if let Some(text) = said_before(tx, user_id, &topic).await? {
            runs::set_carry(tx, &slot.session_id, &text).await?;
        }
        chat::add_event(tx, &id, "branched", user_id, &[], from.title.as_deref().unwrap_or_default()).await?;
        chat::read_all(tx, user_id, &id).await?;
    }
    Ok(id)
}

/// What a branch goes on from: the chat it came out of up to that message, and what that one came out of.
async fn said_before(tx: &mut Tx, user_id: &str, topic: &Chat) -> Res<Option<String>> {
    let mut said: Vec<(bool, String)> = Vec::new(); // the newest first
    let mut next = topic.from_chat.clone().zip(topic.from_seq);
    while let Some((id, seq)) = next.take() {
        // One that was deleted since, or the part of it that was, is not told again.
        let Some(mine) = chat::pref_in(tx, user_id, &id).await? else { break };
        let rows: Vec<Message> = chat::between(tx, &id, mine.hidden_before_seq, seq, CARRY_MESSAGES).await?;
        let words = rows.iter().rev().filter(|m| !m.recalled && m.sender_kind != "system");
        said.extend(words.map(|m| (m.sender_kind == "user", plain(&m.parts))).filter(|(_, text)| !text.is_empty()));
        let from = chat::get(tx, &id).await?;
        next = from.from_chat.zip(from.from_seq);
    }
    Ok(prompt::told_before("这是从我们之前的聊天里分出来的话题，下面是分出来以前说过的，从这里接着来。", said))
}

/// Named after what it was elsewhere.
pub(super) async fn name_as(tx: &mut Tx, id: &str, title: &str) -> Res<()> {
    let title: String = title.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(TITLE).collect();
    chat::set_title(tx, id, if title.is_empty() { "导入的会话" } else { &title }).await
}
/// A topic without a name takes it from the first thing that is said in it. The first chat with a Bot is one too.
pub(super) async fn name(tx: &mut Tx, chat: &Chat, bots: &[String], text: &str) -> Res<()> {
    if chat.kind != "direct" || bots.is_empty() || chat.guest_until.is_some() || chat.title.is_some() {
        return Ok(());
    }
    match named(text) {
        Some(title) => chat::set_own_title(tx, &chat.id, &title, "said").await,
        None => Ok(()),
    }
}
/// What the model calls the conversation takes the place of the first sentence, once. A name somebody wrote stays.
pub(super) async fn named_by_model(tx: &mut Tx, chat_id: &str, title: &str) -> Res<()> {
    let title: String = title.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(TITLE).collect();
    if title.is_empty() || chat::get(tx, chat_id).await?.title_by.as_deref() != Some("said") {
        return Ok(());
    }
    chat::set_own_title(tx, chat_id, &title, "ai").await
}
fn named(text: &str) -> Option<String> {
    let line = text.lines().map(str::trim).find(|l| !l.is_empty())?;
    let sentence = line.split(['。', '！', '？', '!', '?']).map(str::trim).find(|s| !s.is_empty()).unwrap_or(line);
    let short: String = sentence.chars().take(NAMED).collect();
    Some(if short.len() < sentence.len() { format!("{}…", short.trim_end()) } else { short })
}

/// A topic, or the chat they all belong to, which is one among them.
async fn topic(tx: &mut Tx, user: &User, id: &str) -> Res<Chat> {
    tx.user(&user.id).await?;
    let chat = chat::open_for(tx, &user.id, id).await?;
    if chat.kind != "direct" || chat.guest_until.is_some() || chat::members_in(tx, id, Actor::Bot).await?.is_empty() {
        return Err(Fail::new(409, "topic_only", "只有话题可以执行此操作"));
    }
    Ok(chat)
}
pub async fn rename(app: &App, user: &User, id: &str, title: &str) -> Res<()> {
    let title = title.split_whitespace().collect::<Vec<_>>().join(" ");
    if title.is_empty() || title.chars().count() > TITLE {
        return Err(Fail::new(422, "invalid", format!("话题名称需为 1 到 {TITLE} 个字")));
    }
    let mut tx = Tx::begin(&app.db).await?;
    let chat = topic(&mut tx, user, id).await?;
    chat::set_title(&mut tx, &chat.id, &title).await?;
    tx.commit().await
}
/// Delete a chat for this user. A topic is gone with it, and what is being done in it stops; the first chat with a Bot holds what
/// all share, so it stays there empty while there are others. Any other chat only leaves the list.
pub async fn remove(app: &App, user: &User, id: &str) -> Res<()> {
    let mut tx = Tx::begin(&app.db).await?;
    tx.user(&user.id).await?;
    let first = chat::open_for(&mut tx, &user.id, id).await?.parent_id.is_none();
    if first && chat::topics_of(&mut tx, id).await?.is_empty() {
        drop(tx);
        return chat::hide(app, &user.id, id).await;
    }
    tx.chat(id).await?;
    for bot in chat::members_in(&mut tx, id, Actor::Bot).await? {
        work::halt(&mut tx, id, &bot, None).await?;
        if first {
            let slot = runs::slot(&mut tx, id, &bot).await?;
            let new = runs::new_session(&mut tx, &slot, None).await?;
            runs::use_session(&mut tx, id, &bot, &new).await?;
        }
    }
    if first {
        chat::clear(&mut tx, &user.id, id).await?;
        return tx.commit().await;
    }
    chat::dissolve(&mut tx, id).await?;
    tx.commit().await?;
    tidy(app).await
}
/// What was said in deleted topics goes too, once nothing is being done in them any more.
pub async fn tidy(app: &App) -> Res<()> {
    for id in chat::deleted_topics(app).await? {
        let mut tx = Tx::begin(&app.db).await?;
        tx.chat(&id).await?;
        if runs::any_active(&mut tx, &id).await? {
            continue;
        }
        let topic = chat::get(&mut tx, &id).await?;
        store::erase_proposals(&mut tx, &id).await?;
        runs::erase(&mut tx, &id).await?;
        panel::erase(&mut tx, &id).await?;
        let unused = chat::erase_topic(&mut tx, &topic).await?;
        tx.commit().await?;
        app.files.delete(&unused).await;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::named;

    #[test]
    fn a_topic_is_named_after_its_first_sentence() {
        assert_eq!(named("\n 修复登录超时。改成 10 秒\n再加重试").as_deref(), Some("修复登录超时"));
        assert_eq!(named("？？？").as_deref(), Some("？？？"));
        assert_eq!(named("  \n"), None);
        assert_eq!(named(&"长".repeat(30)), Some(format!("{}…", "长".repeat(20))));
    }
}
