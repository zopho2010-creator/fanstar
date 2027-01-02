//! What the owner does with a computer that also concerns the Bots on it: its own update, its accounts, and going on with
//! conversations that were begun there without fan.
use std::collections::BTreeMap;

use serde_json::{Value, json};

use crate::{
    bots, chat,
    collab::{prompt, topics, work},
    identity::User,
    machines::{self, Machine, pack},
    platform::{App, Fail, Res, Tx, not_found},
    runs::{self, SlotChange},
};

/// Bring its program up to date with what this gateway hands out. `false`: it is already.
pub async fn update(app: &App, user: &User, id: &str) -> Res<bool> {
    let machine = machines::mine(app, &user.id, id).await?;
    let files: BTreeMap<_, _> = pack::files(app, &machine.platform).await?.into_iter().collect();
    let Some(version) = pack::newer(app, &machine.platform, &machine.build, &machine.files).await else { return Ok(false) };
    machines::tried_by_hand(app, id, &version).await?;
    machines::ask(app, &machine, "host.update", json!({"files": files})).await?;
    Ok(true)
}
/// The same without anybody asking for it, for every computer where that is not switched off.
pub async fn keep_up_to_date(app: &App) -> Res<()> {
    for machine in machines::all_online(app).await? {
        if !machine.auto_update {
            continue;
        }
        let Some(version) = pack::newer(app, &machine.platform, &machine.build, &machine.files).await else { continue };
        if !machines::try_version(app, &machine.id, &version).await? {
            continue;
        }
        let files: BTreeMap<_, _> = pack::files(app, &machine.platform).await?.into_iter().collect();
        if let Err(why) = machines::ask(app, &machine, "host.update", json!({"files": files})).await {
            tracing::warn!("a computer does not update itself: {}", why.message);
            if ["machine_offline", "machine_silent"].contains(&why.code.as_ref()) {
                machines::try_again_soon(app, &machine.id).await?;
            }
        }
    }
    Ok(())
}

/// The code from the page of the provider goes to the program that waits for it, and is not kept.
pub async fn sign_in(app: &App, user: &User, id: &str, login: &str, code: &str) -> Res<()> {
    let machine = machines::mine(app, &user.id, id).await?;
    machines::ask_with_secret(app, &machine, "account.code", json!({"login": login}), ("code", code)).await?;
    Ok(())
}

/// Bots that use the account go to another one first: `to`, where an empty one is the login of the computer itself.
pub async fn remove_account(app: &App, user: &User, id: &str, harness: &str, account: &str, to: Option<&str>) -> Res<()> {
    let machine = machines::mine(app, &user.id, id).await?;
    if !machine.online {
        return Err(machines::offline());
    }
    if account.is_empty() {
        return Err(Fail::new(400, "invalid", "这是电脑自己的登录，请在电脑上退出"));
    }
    let known = machine.harness(harness).ok_or_else(not_found)?;
    let users = bots::with_account(app, id, harness, account).await?;
    if !users.is_empty() {
        let to =
            to.ok_or_else(|| Fail::new(409, "account_used", format!("有 {} 个 Bot 正在使用该账户，请选择迁移到的账户", users.len())))?;
        if to == account || known.account(Some(to)).is_none() {
            return Err(Fail::new(400, "bad_account", "这台电脑上没有该账户"));
        }
        for bot in &users {
            if runs::active_of_bot(app, bot).await?.iter().any(|r| r.spec.account.as_deref() == Some(account)) {
                return Err(Fail::new(409, "busy", "使用该账户的 Bot 正在工作，请等待完成或先停止"));
            }
        }
        let mut tx = Tx::begin(&app.db).await?;
        bots::move_account(&mut tx, &user.id, id, harness, account, Some(to).filter(|t| !t.is_empty())).await?;
        tx.commit().await?;
    }
    machines::ask(app, &machine, "account.remove", json!({"harness": harness, "account": account})).await?;
    Ok(())
}

/// About the programs the owner adds by their command. A computer with an older program takes the question for one about a folder.
pub async fn added(app: &App, machine: &Machine, op: &str, args: Value) -> Res<Value> {
    machines::ask_patiently(app, machine, op, args).await.map_err(|fail| match fail.message.as_str() {
        "没有写明目录" => Fail::new(409, "outdated", "请先更新这台电脑上的电脑程序"),
        _ => fail,
    })
}

/// Conversations on the computer that are not in a chat yet.
pub async fn history(app: &App, user: &User, id: &str, harness: &str, account: Option<&str>) -> Res<Value> {
    let machine = machines::mine(app, &user.id, id).await?;
    let mut found = machines::ask_patiently(app, &machine, "history.list", json!({"harness": harness, "account": account})).await?;
    let known = runs::natives(app, id, harness).await?;
    if let Some(sessions) = found["sessions"].as_array_mut() {
        sessions.retain(|s| s["id"].as_str().is_some_and(|id| !known.contains(id)));
    }
    Ok(found)
}

pub struct Old {
    pub harness: String,
    pub account: Option<String>,
    /// The number its Harness gave it, the folder it is about, and what it is called.
    pub id: String,
    pub directory: String,
    pub title: String,
    /// It is one of the maker's desktop app: its Harness can read it, but not go on with it.
    pub foreign: bool,
    /// It becomes a topic of its own, instead of what the given chat goes on with.
    pub topic: bool,
}
/// The context, and the chat it is in.
pub struct Imported {
    pub id: String,
    pub chat_id: String,
}

/// What was said in one of them.
pub async fn read(app: &App, user: &User, id: &str, old: &Old) -> Res<Value> {
    let machine = machines::mine(app, &user.id, id).await?;
    let args = json!({"harness": old.harness, "account": old.account, "id": old.id, "directory": old.directory, "foreign": old.foreign});
    machines::ask_patiently(app, &machine, "history.read", args).await
}

/// The Bot goes on with such a conversation in its private chat. One of its own Harness is simply continued, in the folder it is
/// about; of another one, or of the desktop app of the same maker, the model is given what was said. As a topic it also shows what was said. Doing it twice gives the same
/// context.
pub async fn import(app: &App, user: &User, chat_id: &str, bot_id: &str, old: &Old) -> Res<Imported> {
    let bot = bots::mine(app, &user.id, bot_id).await?;
    let (machine_id, harness) = match (&bot.machine_id, &bot.harness) {
        (Some(m), Some(h)) => (m.as_str(), h.as_str()),
        _ => return Err(Fail::new(409, "no_computer", "该 Bot 不在电脑上运行")),
    };
    if bot.lent {
        return Err(Fail::new(409, "lent", "该 Bot 在好友的电脑上，不能导入那里的会话"));
    }
    let own = harness == old.harness && !old.foreign;
    let said = if !own || old.topic {
        match read(app, user, machine_id, old).await {
            // A program that shows nothing of it can go on with it all the same.
            Err(why) if own && why.code == "unreadable" => None,
            said => Some(said?),
        }
    } else {
        None
    };
    let carry = if own { None } else { said.as_ref().map(carried).transpose()? };
    let mut tx = Tx::begin(&app.db).await?;
    tx.user(&user.id).await?;
    let there = if own { runs::by_native(&mut tx, machine_id, &old.harness, &old.id).await? } else { None };
    if old.topic
        && let Some(there) = there.as_ref().filter(|s| s.bot_id == bot_id)
        && chat::open_for(&mut tx, &user.id, &there.chat_id).await.is_ok()
    {
        return Ok(Imported { id: there.id.clone(), chat_id: there.chat_id.clone() });
    }
    let opened = if old.topic { Some(topics::open_in(&mut tx, &user.id, chat_id, None).await?) } else { None };
    let chat_id = opened.as_deref().unwrap_or(chat_id);
    let (chat, slot) = work::open_idle(&mut tx, user, chat_id, bot_id).await?;
    if chat.kind != "direct" {
        return Err(Fail::new(409, "direct_only", "只能导入到与 Bot 的私聊"));
    }
    if own {
        machines::get_in(&mut tx, machine_id).await?.harness(&old.harness).ok_or_else(not_found)?;
        // Two chats must not write into the same conversation.
        if let Some(there) = there {
            if there.chat_id != chat_id || there.bot_id != bot_id {
                return Err(Fail::new(409, "already_imported", "该会话已导入其他聊天"));
            }
            work::enter(&mut tx, user, &there).await?;
            tx.commit().await?;
            return Ok(Imported { id: there.id, chat_id: there.chat_id });
        }
    }
    let id = if runs::is_used(&mut tx, &slot.session_id).await? { runs::new_session(&mut tx, &slot, None).await? } else { slot.session_id };
    let title: String = old.title.trim().chars().take(200).collect();
    let place = own.then(|| json!({"place": {"kind": "directory", "path": old.directory}, "worktree": null}));
    let from = runs::Imported { machine_id, harness, title: &title, native_id: own.then_some(&old.id), place, carry };
    runs::import(&mut tx, &id, &from).await?;
    if own {
        machines::used_directory(&mut tx, &user.id, machine_id, &old.directory).await?;
        runs::set_slot(&mut tx, chat_id, bot_id, &SlotChange { directory: Some(Some(old.directory.clone())), ..Default::default() })
            .await?;
    }
    runs::set_slot(&mut tx, chat_id, bot_id, &SlotChange::default()).await?;
    if opened.is_some() {
        topics::name_as(&mut tx, chat_id, &old.title).await?;
        let name =
            machines::get_in(&mut tx, machine_id).await?.harness(&old.harness).map_or_else(|| old.harness.clone(), |h| h.name.clone());
        show(&mut tx, user, (chat_id, bot_id), &name, said.as_ref()).await?;
    }
    tx.commit().await?;
    Ok(Imported { id, chat_id: chat_id.to_owned() })
}

/// What was said stands in the topic, read by the user and known to the Bot. Times are not known: it is said now.
async fn show(tx: &mut Tx, user: &User, (chat_id, bot_id): (&str, &str), harness: &str, said: Option<&Value>) -> Res<()> {
    let about = match said {
        None => format!("从 {harness} 导入，以前的内容无法显示，可以接着聊"),
        Some(said) if said["cut"] == true => format!("从 {harness} 导入，内容较长，只保留最近的部分"),
        Some(_) => format!("从 {harness} 导入"),
    };
    chat::add_event(tx, chat_id, "imported", &user.id, &[], &about).await?;
    for item in said.and_then(|s| s["items"].as_array()).into_iter().flatten() {
        let who = if item["who"] == "user" { (chat::Actor::User, user.id.as_str()) } else { (chat::Actor::Bot, bot_id) };
        chat::post_as(tx, chat_id, who, &json!([{"kind": "text", "text": item["text"]}]), None).await?;
    }
    let upto = chat::get(tx, chat_id).await?.last_seq;
    runs::set_slot(tx, chat_id, bot_id, &SlotChange { seen_seq: Some(upto), ..Default::default() }).await?;
    chat::read_all(tx, &user.id, chat_id).await
}

fn carried(read: &Value) -> Res<String> {
    let items = read["items"].as_array().into_iter().flatten().rev();
    let said = items.map(|item| (item["who"] == "user", item["text"].as_str().unwrap_or_default().to_owned())).collect();
    prompt::told_before("下面是我们以前在别处的对话，从这里接着来。", said)
        .ok_or_else(|| Fail::new(409, "nothing_said", "该会话没有可导入的内容"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_end_of_a_long_conversation_is_carried() {
        let said = |n: usize| json!({"who": "user", "text": "字".repeat(n)});
        let text = carried(&json!({"items": [said(30_000), {"who": "bot", "text": "好"}, said(20_000)]})).unwrap();
        assert!(text.contains("你：好\n我：字") && text.chars().count() < 21_000);
        assert!(carried(&json!({"items": []})).is_err());
    }
}
