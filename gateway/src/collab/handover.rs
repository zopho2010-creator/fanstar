//! Work goes from one Bot to another: a person decides it, sees beforehand what goes along, and it arrives as a message like any
//! other. A Bot can only propose it.
use serde_json::{Value, json};

use super::{plain, prompt, spoken_by, store, talk, tasks, topics, work};
use crate::{
    bots,
    chat::{self, Actor, Chat},
    identity::{self, User},
    machines,
    platform::{App, Fail, Res, Tx, db::Snapshot, new_id, not_found, push},
    runs::{self, Run},
};

const LONGEST: usize = 40_000;
const NOTE: usize = 4000;
/// A whole topic, as far as `LONGEST` allows.
const MESSAGES: i64 = 400;

/// What goes along.
#[derive(Debug, Clone)]
pub struct Pack {
    pub messages: i64,
    pub changes: bool,
}
struct Packed {
    text: String,
    messages: usize,
    files: usize,
}

/// The packet itself: what the other one could not know.
async fn pack(tx: &mut Tx, user: &User, chat: &Chat, bot_id: &str, pack: &Pack) -> Res<Packed> {
    let bot = bots::get(tx, bot_id).await?;
    if !chat::members_in(tx, &chat.id, Actor::Bot).await?.iter().any(|id| id == bot_id) {
        return Err(not_found());
    }
    let names = prompt::names(tx, &chat.id).await?;
    let slot = runs::slot(tx, &chat.id, bot_id).await?;
    let mut out = Vec::new();
    let mut files = 0;
    if pack.changes {
        let paths = runs::edited(tx, &slot.session_id).await?;
        files = paths.len();
        if !paths.is_empty() {
            out.push(format!("改过的文件：\n{}", paths.iter().map(|p| format!("- {p}")).collect::<Vec<_>>().join("\n")));
        }
        if let Some(branch) = runs::branch(tx, &chat.id, bot_id).await? {
            out.push(format!("还没合并的改动在分支 {branch}"));
        } else if let Some((path, machine_id)) =
            slot.directory.as_ref().or(bot.directory.as_ref()).zip(bot.machine_id.as_deref()).filter(|_| bot.owner_id == user.id)
        {
            out.push(format!("工作目录：{path}（电脑“{}”）", machines::get_in(tx, machine_id).await?.name));
        }
    }
    // Only what this person can see themself.
    let hidden = chat::pref_in(tx, &user.id, &chat.id).await?.ok_or_else(not_found)?.hidden_before_seq;
    let mut lines = Vec::new();
    let mut left = LONGEST;
    for message in chat::between(tx, &chat.id, hidden, i64::MAX, pack.messages.clamp(0, MESSAGES)).await?.into_iter().rev() {
        let text = plain(&message.parts);
        if message.recalled || message.sender_kind == "system" || text.is_empty() {
            continue;
        }
        let Some(rest) = left.checked_sub(text.chars().count()) else { break };
        left = rest;
        lines.push(format!("{}：{text}", spoken_by(&message, &names)));
    }
    lines.reverse();
    let messages = lines.len();
    if messages > 0 {
        out.push(format!("最近聊过的：\n{}", lines.join("\n")));
    }
    Ok(Packed { text: out.join("\n\n"), messages, files })
}

pub async fn preview(app: &App, user: &User, chat_id: &str, bot_id: &str, what: &Pack) -> Res<Value> {
    let mut tx = Tx::begin(&app.db).await?;
    let chat = chat::open_for(&mut tx, &user.id, chat_id).await?;
    let packed = pack(&mut tx, user, &chat, bot_id, what).await?;
    Ok(json!({"text": packed.text, "messages": packed.messages, "files": packed.files}))
}

pub struct Handover<'a> {
    pub to: &'a str,
    pub note: &'a str,
    pub what: Pack,
    /// The first Bot does not go on with what it has.
    pub stop: bool,
    pub proposal: Option<&'a str>,
    pub client_id: &'a str,
}

/// In the same group when the other one is there, else as a topic of its own with it. Returns where it went.
pub async fn hand_over(app: &App, user: &User, chat_id: &str, bot_id: &str, new: &Handover<'_>) -> Res<String> {
    if new.to == bot_id {
        return Err(Fail::new(422, "invalid", "请选择其他 Bot"));
    }
    if new.note.chars().count() > NOTE {
        return Err(Fail::new(422, "too_long", format!("留言最多 {NOTE} 字")));
    }
    let mut tx = Tx::begin(&app.db).await?;
    tx.user(&user.id).await?;
    let from = chat::open_for(&mut tx, &user.id, chat_id).await?;
    let packed = pack(&mut tx, user, &from, bot_id, &new.what).await?;
    let bot = bots::get(&mut tx, bot_id).await?;
    let name = prompt::names(&mut tx, chat_id).await?.remove(bot_id).unwrap_or(bot.name);
    let here = from.kind == "group" && chat::members_in(&mut tx, chat_id, Actor::Bot).await?.iter().any(|id| id == new.to);
    let target = if here {
        from.clone()
    } else {
        let other = bots::get(&mut tx, new.to).await?;
        bots::check_own(&other, &user.id)?;
        let home = chat::open_direct(&mut tx, &user.id, (Actor::Bot, new.to)).await?;
        let id = match chat::topic_with(&mut tx, &home, &user.id, new.client_id).await? {
            Some(id) => id,
            None => {
                let id = topics::open_in(&mut tx, &user.id, &home, None).await?;
                let title = from.title.clone().filter(|t| !t.is_empty());
                topics::name_as(&mut tx, &id, &title.unwrap_or_else(|| format!("接手{name}的工作"))).await?;
                id
            }
        };
        chat::get(&mut tx, &id).await?
    };
    talk::check_may_write(&mut tx, &user.id, &target).await?;
    tx.chat(&target.id).await?;
    let at = if here { format!("@{} ", prompt::names(&mut tx, chat_id).await?.remove(new.to).unwrap_or_default()) } else { String::new() };
    let note = Some(new.note.trim()).filter(|n| !n.is_empty()).unwrap_or("请接着做");
    let card = json!({"kind": "card", "type": "handover", "id": bot_id, "name": name, "shape": bot.shape, "color": bot.color,
        "messages": packed.messages, "files": packed.files, "text": packed.text});
    let parts = json!([{"kind": "text", "text": format!("{at}{note}"), "mentions": [new.to]}, card]);
    let posted = chat::post_once(&mut tx, &target.id, &user.id, &parts, new.client_id).await?;
    if !posted.repeated {
        if here {
            tasks::pass_to(&mut tx, user, &target, bot_id, new.to, &posted.id).await?;
            if new.stop {
                work::halt(&mut tx, chat_id, bot_id, None).await?;
            }
        }
        work::deliver(
            &mut tx,
            &target,
            &[work::Said { message_id: &posted.id, seq: posted.seq, by: &user.id, now: false }],
            &[new.to.to_owned()],
        )
        .await?;
    }
    tx.commit().await?;
    // Another chat is another transaction; doing this twice does no harm.
    let mut tx = Tx::begin(&app.db).await?;
    tx.chat(chat_id).await?;
    if new.stop && !here {
        work::halt(&mut tx, chat_id, bot_id, None).await?;
    }
    if let Some(id) = new.proposal {
        store::set_proposal(&mut tx, chat_id, id, "done").await?;
    }
    tx.commit().await?;
    Ok(target.id)
}

pub async fn ignore(app: &App, user: &User, id: &str) -> Res<()> {
    let mut tx = Tx::begin(&app.db).await?;
    let chat_id = store::chat_of_proposal(&mut tx, id).await?.ok_or_else(not_found)?;
    chat::open_for(&mut tx, &user.id, &chat_id).await?;
    store::set_proposal(&mut tx, &chat_id, id, "ignored").await?;
    tx.commit().await
}

// ---- waiting confirmations when a Bot's owner is offline (G21)

/// List waiting confirmation/question runs in a chat with owner online status and transfer eligibility.
pub async fn waiting(app: &App, user: &User, chat_id: &str) -> Res<Value> {
    let mut now = Snapshot::take(&app.db).await?;
    chat::pref_in(&mut now, &user.id, chat_id).await?.ok_or_else(not_found)?;
    let chat = chat::get_in(&mut now, chat_id).await?;
    let waiting = runs::waiting_in(&mut now, chat_id).await?;
    if waiting.is_empty() {
        return Ok(json!({"items": []}));
    }
    let deciders: Vec<String> = waiting.iter().map(|r| r.decider_id.clone()).collect();
    let bot_ids: Vec<String> = waiting.iter().map(|r| r.bot_id.clone()).collect();
    let online = push::online_among(&mut now, &deciders).await?;
    let user_names = identity::names(&mut now, &deciders).await?;
    let bot_profiles = bots::profiles(&mut now, &bot_ids).await?;
    let nicknames = chat::nicknames_in(&mut now, chat_id).await?;
    let bot_names: std::collections::HashMap<String, String> = bot_profiles
        .into_iter()
        .map(|p| {
            let display = nicknames.get(&p.id).cloned().unwrap_or(p.name);
            (p.id, display)
        })
        .collect();
    let other_bots = chat::members_in_conn(&mut now, chat_id, Actor::Bot).await?.len() > 1;
    let items: Vec<Value> = waiting
        .iter()
        .map(|r| {
            let decider_online = online.contains(&r.decider_id);
            let decider_name = user_names.get(&r.decider_id).cloned().unwrap_or_default();
            let bot_name = bot_names.get(&r.bot_id).cloned().unwrap_or_default();
            let waiting_label = format!("等{decider_name}确认");
            let can_transfer = chat.kind == "group" && other_bots && (!decider_online || r.decider_id == user.id);
            json!({
                "run_id": r.id,
                "bot_id": r.bot_id,
                "bot_name": bot_name,
                "decider_id": r.decider_id,
                "decider_name": decider_name,
                "decider_online": decider_online,
                "waiting_label": waiting_label,
                "can_transfer": can_transfer,
                "created_at": r.progress_at,
            })
        })
        .collect();
    Ok(json!({"items": items}))
}

pub struct Transfer<'a> {
    pub to: &'a str,
    pub note: &'a str,
    pub messages: i64,
    pub client_id: &'a str,
}

/// Transfer a stalled waiting run in a group to another Bot without touching the offline owner's computer.
/// Idempotent per `(chat_id, user.id, client_id)`.
pub async fn transfer(app: &App, user: &User, run_id: &str, new: &Transfer<'_>) -> Res<Value> {
    if new.note.chars().count() > NOTE {
        return Err(Fail::new(422, "too_long", format!("留言最多 {NOTE} 字")));
    }
    let seen = runs::get(app, run_id).await?.ok_or_else(not_found)?;
    let chat_id = seen.chat_id;
    let mut tx = Tx::begin(&app.db).await?;
    tx.users([&user.id, &seen.requested_by]).await?;
    let chat = chat::open_for(&mut tx, &user.id, &chat_id).await?;
    if chat.kind != "group" {
        return Err(Fail::new(409, "group_only", "只能在群里把等待确认的事情转给其他 Bot"));
    }
    talk::check_may_write(&mut tx, &user.id, &chat).await?;
    tx.chat(&chat_id).await?;

    // Check idempotency before state checks so retrying a completed transfer returns the original result.
    if let Some((message_id, _)) = chat::sent_id(&mut tx, &chat_id, &user.id, new.client_id).await? {
        return Ok(json!({"chat_id": chat_id, "message_id": message_id, "run_id": run_id, "repeated": true}));
    }

    let run = runs::get_in(&mut tx, run_id).await?;
    if run.bot_id == new.to {
        return Err(Fail::new(422, "invalid", "请选择其他 Bot"));
    }
    if !chat::members_in(&mut tx, &chat_id, Actor::Bot).await?.iter().any(|id| id == new.to) {
        return Err(not_found());
    }
    if run.state != "waiting" {
        return Err(Fail::new(409, "not_waiting", "该事项当前无需确认"));
    }
    if run.decider_id != user.id {
        let online = push::online_among(&mut tx, std::slice::from_ref(&run.decider_id)).await?;
        if online.contains(&run.decider_id) {
            return Err(Fail::new(409, "owner_online", "Bot 的主人当前在线，请先等对方确认"));
        }
    }

    // Build the handover context strictly from what the transferring user can see (`hidden_before_seq`),
    // never exposing the offline owner's computer paths or ask diffs.
    let mut packed = pack(&mut tx, user, &chat, &run.bot_id, &Pack { messages: new.messages, changes: false }).await?;
    if let Some(title) = runs::ask_title(&mut tx, &run.id).await?.filter(|t| !t.trim().is_empty()) {
        let line = format!("等待确认的问题：{title}");
        packed.text = if packed.text.is_empty() { line } else { format!("{line}\n\n{}", packed.text) };
    }

    let bot = bots::get(&mut tx, &run.bot_id).await?;
    let mut names = prompt::names(&mut tx, &chat_id).await?;
    let from_name = names.remove(&run.bot_id).unwrap_or(bot.name);
    let to_name = names.remove(new.to).unwrap_or_default();
    let note = Some(new.note.trim()).filter(|n| !n.is_empty()).unwrap_or("原主人不在线，请接手处理");
    let card = json!({
        "kind": "card",
        "type": "handover",
        "id": run.bot_id,
        "name": from_name,
        "shape": bot.shape,
        "color": bot.color,
        "messages": packed.messages,
        "files": packed.files,
        "text": packed.text,
        "run_id": run.id,
        "reason": "transferred"
    });
    let parts = json!([{"kind": "text", "text": format!("@{to_name} {note}"), "mentions": [new.to]}, card]);
    let posted = chat::post_once(&mut tx, &chat_id, &user.id, &parts, new.client_id).await?;
    if !posted.repeated {
        // Its tasks first: what is still its own when it ends would be free again.
        tasks::pass_to(&mut tx, user, &chat, &run.bot_id, new.to, &posted.id).await?;
        work::give_up(&mut tx, &run, &user.id).await?;
        work::deliver(
            &mut tx,
            &chat,
            &[work::Said { message_id: &posted.id, seq: posted.seq, by: &user.id, now: false }],
            &[new.to.to_owned()],
        )
        .await?;
    }
    tx.commit().await?;
    Ok(json!({"chat_id": chat_id, "message_id": posted.id, "run_id": run.id, "repeated": posted.repeated}))
}

/// Whoever asked hears what the Bot proposes, also when their page is closed.
pub(super) async fn tell(tx: &mut Tx, run: &Run, chat: &Chat, what: &str) -> Res<()> {
    let bot = bots::get(tx, &run.bot_id).await?;
    let given = chat::nicknames(tx, &chat.id).await?;
    let title = chat.heading().unwrap_or(&bot.name);
    let text = format!("{} 提议{what}", given.get(&bot.id).unwrap_or(&bot.name));
    let note = push::Push { kind: "ask", title, text: &text, open: format!("/chat/{}", chat.id), tag: format!("run:{}", run.id) };
    identity::tell(tx, &run.requested_by, &note).await
}

/// A Bot thinks another one should do it. The last proposal of an answer counts.
pub async fn propose(app: &App, run: &Run, to: &str, note: &str) -> Res<String> {
    let mut tx = Tx::begin(&app.db).await?;
    let chat = chat::open_for(&mut tx, &run.requested_by, &run.chat_id).await?;
    let mut ids = if chat.kind == "group" {
        chat::members_in(&mut tx, &chat.id, Actor::Bot).await?
    } else {
        bots::of_owner(app, &run.requested_by).await?
    };
    ids.retain(|id| *id != run.bot_id);
    let given = chat::nicknames(&mut tx, &chat.id).await?;
    let others: Vec<(String, String)> =
        bots::profiles(&mut tx, &ids).await?.into_iter().map(|p| (given.get(&p.id).cloned().unwrap_or(p.name), p.id)).collect();
    let to = to.trim().trim_start_matches('@');
    let Some((name, id)) = others.iter().find(|(name, id)| name.eq_ignore_ascii_case(to) || id == to) else {
        let names: Vec<&str> = others.iter().map(|(name, _)| name.as_str()).collect();
        return Err(Fail::new(
            422,
            "invalid",
            format!("找不到“{to}”。可以交给：{}", if names.is_empty() { "没有别的 Bot".into() } else { names.join("、") }),
        ));
    };
    let note: String = note.chars().take(NOTE).collect();
    let new = store::Proposal {
        id: &new_id("t"),
        chat_id: &chat.id,
        run_id: &run.id,
        bot_id: &run.bot_id,
        kind: "handover",
        about: "",
        to_bot: Some(id),
        note: &note,
        what: None,
    };
    store::propose(&mut tx, &new).await?;
    tell(&mut tx, run, &chat, &format!("交给 {name}")).await?;
    tx.commit().await?;
    Ok(format!("回复下面会有一个“交给{name}”的提议，由对方决定交不交。不要自己再说一遍留言。"))
}
