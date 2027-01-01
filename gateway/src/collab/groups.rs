//! Groups: who is in, who coordinates, and how far Bots may pass work on.
use std::collections::{HashMap, HashSet};

use crate::{
    bots,
    chat::{self, Actor, Chat, Joining},
    collab::{side, store, team, work},
    identity::{self, User},
    memory,
    platform::{App, Fail, Res, Tx, not_found},
    runs, social,
};

pub use store::Group;

/// The people and Bots named in a request.
#[derive(Debug, Clone, Default)]
pub struct Guests {
    pub users: Vec<String>,
    pub bots: Vec<String>,
}

async fn check_friends(tx: &mut Tx, user_id: &str, others: &[String]) -> Res<()> {
    tx.users(others.iter().map(String::as_str).chain([user_id])).await?;
    for other in others {
        if !social::are_friends(tx, user_id, other).await? {
            return Err(Fail::new(403, "not_friends", "只能添加自己的好友入群"));
        }
    }
    Ok(())
}

/// Own Bots may always come along; those of others only when their owner is in the group and allows it.
async fn check_bots(tx: &mut Tx, user_id: &str, people: &[String], ids: &[String]) -> Res<Vec<bots::Bot>> {
    let mut out: Vec<bots::Bot> = Vec::new();
    for id in ids {
        let bot = bots::get(tx, id).await?;
        let invited = bot.owner_id == user_id || (bot.joinable && people.contains(&bot.owner_id));
        if !invited || bot.deleted {
            return Err(not_found());
        }
        if bot.archived {
            return Err(Fail::new(409, "bot_archived", format!("{} 已归档", bot.name)));
        }
        if !out.iter().any(|b| b.id == bot.id) {
            out.push(bot);
        }
    }
    Ok(out)
}

/// Bots of one name get a number inside the group, so an @ always means one of them.
/// One that was there before gets back the name it had.
fn nicknames(taken: &mut HashSet<String>, bots: &[bots::Bot], before: &HashMap<String, String>) -> Vec<Option<String>> {
    let mut out = Vec::new();
    for bot in bots {
        let wanted = before.get(&bot.id).unwrap_or(&bot.name);
        let mut name = wanted.clone();
        for n in 2.. {
            if taken.insert(name.to_lowercase()) {
                break;
            }
            name = format!("{wanted}{n}");
        }
        out.push(Some(name).filter(|n| *n != bot.name));
    }
    out
}

fn joining<'a>(users: &'a [String], bots: &'a [bots::Bot], names: Vec<Option<String>>) -> Vec<Joining<'a>> {
    let people = users.iter().map(|id| Joining { kind: Actor::User, id, nickname: None });
    people.chain(bots.iter().zip(names).map(|(b, nickname)| Joining { kind: Actor::Bot, id: &b.id, nickname })).collect()
}

/// Names every Bot in this chat goes by.
pub async fn bot_names(tx: &mut Tx, chat_id: &str) -> Res<Vec<(String, String)>> {
    let ids = chat::members_in(tx, chat_id, Actor::Bot).await?;
    let given = chat::nicknames(tx, chat_id).await?;
    let mut profiles = bots::profiles(tx, &ids).await?;
    profiles.sort_by_key(|p| ids.iter().position(|id| *id == p.id));
    Ok(profiles
        .into_iter()
        .map(|p| {
            let name = given.get(&p.id).cloned().unwrap_or(p.name);
            (p.id, name)
        })
        .collect())
}

pub async fn create(app: &App, user: &User, title: &str, guests: &Guests) -> Res<String> {
    let title = identity::check_name(title)?;
    let users: Vec<String> = guests.users.iter().filter(|id| **id != user.id).cloned().collect::<HashSet<_>>().into_iter().collect();
    let mut tx = Tx::begin(&app.db).await?;
    check_friends(&mut tx, &user.id, &users).await?;
    let people: Vec<String> = users.iter().cloned().chain([user.id.clone()]).collect();
    let bots = check_bots(&mut tx, &user.id, &people, &guests.bots).await?;
    let names = nicknames(&mut HashSet::new(), &bots, &HashMap::new());
    let id = chat::create_group(&mut tx, &user.id, &title, &joining(&users, &bots, names)).await?;
    store::add_group(&mut tx, &id, bots.first().map(|b| b.id.as_str())).await?;
    for bot in &bots {
        runs::slot(&mut tx, &id, &bot.id).await?;
    }
    side::begin(&mut tx, &id).await?;
    tx.commit().await?;
    Ok(id)
}

/// Only the owner brings in people; everyone may bring their own Bots.
pub async fn add(app: &App, user: &User, chat_id: &str, guests: &Guests) -> Res<()> {
    let mut tx = Tx::begin(&app.db).await?;
    check_friends(&mut tx, &user.id, &guests.users).await?;
    let chat = chat::group_for(&mut tx, &user.id, chat_id, !guests.users.is_empty()).await?;
    tx.chat(chat_id).await?;
    let chat = Chat { last_seq: chat::get(&mut tx, chat_id).await?.last_seq, ..chat };
    let mut people = chat::members_in(&mut tx, chat_id, Actor::User).await?;
    people.extend(guests.users.iter().cloned());
    let bots = check_bots(&mut tx, &user.id, &people, &guests.bots).await?;
    if bots.iter().any(|b| b.owner_id != user.id) && chat.owner_id.as_deref() != Some(&user.id) {
        return Err(Fail::new(403, "owner_only", "仅群主可添加他人的 Bot"));
    }
    let present_users = chat::members_in(&mut tx, chat_id, Actor::User).await?;
    let new_users: Vec<String> =
        guests.users.iter().filter(|id| !present_users.contains(id)).cloned().collect::<HashSet<_>>().into_iter().collect();
    let present = bot_names(&mut tx, chat_id).await?;
    let bots: Vec<bots::Bot> = bots.into_iter().filter(|b| !present.iter().any(|(id, _)| *id == b.id)).collect();
    let mut taken = present.iter().map(|(_, name)| name.to_lowercase()).collect();
    let names = nicknames(&mut taken, &bots, &chat::nicknames(&mut tx, chat_id).await?);
    chat::add_to_group(&mut tx, &user.id, &chat, &joining(&new_users, &bots, names)).await?;
    for bot in &bots {
        let slot = runs::slot(&mut tx, chat_id, &bot.id).await?;
        // It learns what is said from now on, like everybody who joins.
        let change = runs::SlotChange {
            seen_seq: Some(chat.last_seq),
            room_seen_seq: Some(chat.last_seq),
            paused: Some(false),
            ..Default::default()
        };
        runs::set_slot(&mut tx, &slot.chat_id, &bot.id, &change).await?;
    }
    if present.is_empty()
        && let Some(first) = bots.first()
    {
        let group = get(&mut tx, chat_id).await?;
        store::set_group(&mut tx, chat_id, &Group { coordinator_id: Some(first.id.clone()), ..group }).await?;
    }
    // Automatically deliver a concise group brief when new members (users or Bots) join.
    if !new_users.is_empty() || !bots.is_empty() {
        let brief = crate::collab::memory::group_brief(&mut tx, chat_id, 15).await?;
        let mut who = new_users;
        who.extend(bots.iter().map(|b| b.id.clone()));
        let text = brief["summary"].as_str().unwrap_or_default().to_owned();
        chat::add_line(
            &mut tx,
            chat_id,
            serde_json::json!({"kind": "event", "event": "brief", "by": user.id, "who": who, "text": text, "brief": brief}),
        )
        .await?;
    }
    tx.commit().await
}

pub(super) async fn get(tx: &mut Tx, chat_id: &str) -> Res<Group> {
    store::group(tx, chat_id).await?.ok_or_else(not_found)
}

pub struct GroupChange {
    pub title: Option<String>,
    /// An inner `None`: nobody coordinates.
    pub coordinator_id: Option<Option<String>>,
    pub relay_limit: Option<i64>,
    pub worktrees: Option<bool>,
    pub panel_locked: Option<bool>,
    pub repo: Option<Option<String>>,
    pub goal: Option<String>,
}

/// An address of a repository without a login in it: `https://…`, `ssh://…` or `git@host:path`.
fn check_repo(url: &str) -> Res<String> {
    let url = url.trim();
    let plain = url.len() <= 500 && url.chars().all(|c| c.is_ascii_graphic() && !"\"'`<>|\\^{}".contains(c));
    let (login, rest) = match (url.strip_prefix("https://"), url.strip_prefix("ssh://"), url.strip_prefix("git@")) {
        (Some(rest), _, _) => (rest.split('/').next().is_some_and(|host| host.contains('@')), rest.split_once('/')),
        (_, Some(rest), _) => {
            (rest.split('/').next().and_then(|host| host.split_once('@')).is_some_and(|(user, _)| user.contains(':')), rest.split_once('/'))
        }
        (_, _, Some(rest)) => (false, rest.split_once(':')),
        _ => (false, None),
    };
    if login {
        return Err(Fail::new(422, "invalid", "地址里不要带账户或密码，用那台电脑上已有的 Git 登录"));
    }
    let fine =
        plain && rest.is_some_and(|(host, path)| !host.is_empty() && !host.starts_with('-') && !path.is_empty() && !path.starts_with('-'));
    if fine { Ok(url.to_owned()) } else { Err(Fail::new(422, "invalid", "请填 https:// 或 git@ 开头的仓库地址")) }
}

pub async fn edit(app: &App, user: &User, chat_id: &str, change: GroupChange) -> Res<()> {
    let mut tx = Tx::begin(&app.db).await?;
    chat::group_for(&mut tx, &user.id, chat_id, true).await?;
    tx.chat(chat_id).await?;
    if let Some(title) = change.title {
        chat::rename_group(&mut tx, &user.id, chat_id, &identity::check_name(&title)?).await?;
    }
    let mut group = get(&mut tx, chat_id).await?;
    if let Some(coordinator) = change.coordinator_id {
        if let Some(id) = &coordinator
            && !chat::members_in(&mut tx, chat_id, Actor::Bot).await?.contains(id)
        {
            return Err(not_found());
        }
        group.coordinator_id = coordinator;
    }
    if let Some(limit) = change.relay_limit {
        group.relay_limit = limit.clamp(1, 50);
    }
    group.worktrees = change.worktrees.unwrap_or(group.worktrees);
    group.panel_locked = change.panel_locked.unwrap_or(group.panel_locked);
    if let Some(repo) = change.repo {
        group.repo = repo.filter(|r| !r.trim().is_empty()).map(|r| check_repo(&r)).transpose()?;
    }
    group.goal = change.goal.unwrap_or(group.goal);
    store::set_group(&mut tx, chat_id, &group).await?;
    tx.commit().await
}

/// What the owner of a group sets for a Bot in it. Nothing of it changes the Bot elsewhere.
#[derive(Debug, Default)]
pub struct PartChange {
    pub nickname: Option<Option<String>>,
    pub duty: Option<Option<String>>,
    pub context_limit: Option<Option<i64>>,
    pub compact_at: Option<Option<i16>>,
}

pub async fn edit_part(app: &App, user: &User, chat_id: &str, bot_id: &str, change: PartChange) -> Res<()> {
    let mut tx = Tx::begin(&app.db).await?;
    chat::group_for(&mut tx, &user.id, chat_id, true).await?;
    tx.chat(chat_id).await?;
    let present = bot_names(&mut tx, chat_id).await?;
    if !present.iter().any(|(id, _)| id == bot_id) {
        return Err(not_found());
    }
    let own = bots::get(&mut tx, bot_id).await?.name;
    let nickname = match change.nickname {
        None => None,
        Some(name) => {
            let name = name.filter(|n| !n.trim().is_empty()).map(|n| identity::check_name(&n)).transpose()?.unwrap_or_else(|| own.clone());
            if present.iter().any(|(id, other)| id != bot_id && other.to_lowercase() == name.to_lowercase()) {
                return Err(Fail::new(409, "name_taken", "群里已有同名的 Bot"));
            }
            Some(Some(name).filter(|n| *n != own))
        }
    };
    let duty = change.duty.map(|d| d.map(|d| d.trim().chars().take(2000).collect::<String>()).filter(|d| !d.is_empty()));
    chat::set_part(&mut tx, chat_id, bot_id, nickname.as_ref().map(Option::as_deref), duty.as_ref().map(Option::as_deref)).await?;
    work::check_context_limit(change.context_limit.flatten(), change.compact_at.flatten())?;
    if change.context_limit.is_some() || change.compact_at.is_some() {
        let context_limit = change.context_limit.or_else(|| change.compact_at.is_some().then_some(None));
        runs::set_slot(&mut tx, chat_id, bot_id, &runs::SlotChange { context_limit, compact_at: change.compact_at, ..Default::default() })
            .await?;
    }
    tx.commit().await
}

async fn drop_bot(tx: &mut Tx, by: &str, chat_id: &str, bot_id: &str) -> Res<()> {
    work::halt(tx, chat_id, bot_id, None).await?;
    chat::drop_member(tx, by, chat_id, (Actor::Bot, bot_id)).await?;
    let group = get(tx, chat_id).await?;
    if group.coordinator_id.as_deref() == Some(bot_id) {
        store::set_group(tx, chat_id, &Group { coordinator_id: None, ..group }).await?;
    }
    Ok(())
}

pub async fn remove_bot(app: &App, user: &User, chat_id: &str, bot_id: &str) -> Res<()> {
    let mut tx = Tx::begin(&app.db).await?;
    let chat = chat::group_for(&mut tx, &user.id, chat_id, false).await?;
    tx.chat(chat_id).await?;
    let bot = bots::get(&mut tx, bot_id).await?;
    if !chat::members_in(&mut tx, chat_id, Actor::Bot).await?.contains(&bot.id) {
        return Err(not_found());
    }
    if chat.owner_id.as_deref() != Some(&user.id) && bot.owner_id != user.id {
        return Err(Fail::new(403, "owner_only", "仅群主和 Bot 的主人可执行此操作"));
    }
    drop_bot(&mut tx, &user.id, chat_id, bot_id).await?;
    tx.commit().await
}

/// Someone leaves by themself, or the owner removes them. Their Bots go along.
async fn drop_user(tx: &mut Tx, by: &str, chat_id: &str, user_id: &str) -> Res<()> {
    tx.user(user_id).await?;
    tx.chat(chat_id).await?;
    for id in chat::members_in(tx, chat_id, Actor::Bot).await? {
        if bots::get(tx, &id).await?.owner_id == user_id {
            drop_bot(tx, by, chat_id, &id).await?;
        }
    }
    work::drop_requests(tx, chat_id, user_id).await?;
    chat::drop_member(tx, by, chat_id, (Actor::User, user_id)).await
}

pub async fn remove_user(app: &App, user: &User, chat_id: &str, other: &str) -> Res<()> {
    let mut tx = Tx::begin(&app.db).await?;
    tx.user(other).await?;
    let chat = chat::group_for(&mut tx, &user.id, chat_id, other != user.id).await?;
    if chat.owner_id.as_deref() == Some(other) {
        return Err(Fail::new(400, "owner_stays", "群主不能退群，可以删除群"));
    }
    if !chat::members_in(&mut tx, chat_id, Actor::User).await?.iter().any(|id| id == other) {
        return Err(not_found());
    }
    drop_user(&mut tx, &user.id, chat_id, other).await?;
    tx.commit().await
}

/// `people`: everybody in it, locked.
async fn close(tx: &mut Tx, chat_id: &str, people: &[String]) -> Res<()> {
    for id in chat::members_in(tx, chat_id, Actor::Bot).await? {
        work::halt(tx, chat_id, &id, None).await?;
    }
    memory::clear(tx, chat_id, people).await?;
    chat::dissolve(tx, chat_id).await
}

pub async fn dissolve(app: &App, user: &User, chat_id: &str) -> Res<()> {
    let mut tx = Tx::begin(&app.db).await?;
    let members = chat::members_in(&mut tx, chat_id, Actor::User).await?;
    tx.users(&members).await?;
    chat::group_for(&mut tx, &user.id, chat_id, true).await?;
    tx.chat(chat_id).await?;
    close(&mut tx, chat_id, &members).await?;
    tx.commit().await
}

/// A deleted account leaves its groups; one it owned passes to whoever has been there longest.
pub(super) async fn leave_for_good(app: &App, chat_id: &str, user_id: &str) -> Res<()> {
    let mut tx = Tx::begin(&app.db).await?;
    let members = chat::members_in(&mut tx, chat_id, Actor::User).await?;
    tx.users(&members).await?;
    tx.chat(chat_id).await?;
    let chat = chat::get(&mut tx, chat_id).await?;
    if chat.kind == "group" {
        let heir = chat::members_in(&mut tx, chat_id, Actor::User).await?.into_iter().find(|id| id != user_id);
        match heir {
            None => close(&mut tx, chat_id, &members).await?,
            Some(heir) => {
                drop_user(&mut tx, user_id, chat_id, user_id).await?;
                if chat.owner_id.as_deref() == Some(user_id) {
                    chat::set_owner(&mut tx, chat_id, &heir).await?;
                    // The Bots of a group's owner push to its repository without being asked. The heir did not choose this one.
                    let group = get(&mut tx, chat_id).await?;
                    store::set_group(&mut tx, chat_id, &Group { repo: None, ..group }).await?;
                }
            }
        }
    }
    tx.commit().await
}

// ---- a round that reached its limit

/// `on`: allow as many hops again. Otherwise what is waiting for them is dropped.
pub async fn resume_round(app: &App, user: &User, root_id: &str, on: bool) -> Res<()> {
    let mut tx = Tx::begin(&app.db).await?;
    let root = chat::message_in(&mut tx, root_id).await?.ok_or_else(not_found)?;
    chat::open_for(&mut tx, &user.id, &root.chat_id).await?;
    tx.chat(&root.chat_id).await?;
    let mut round = store::rounds(&mut tx, &[root_id.to_owned()]).await?.remove(root_id).ok_or_else(not_found)?;
    let held: Vec<runs::Due> =
        runs::dues_of_root(&mut tx, root_id).await?.into_iter().filter(|d| d.run_id.is_none() && d.hop > round.allowed).collect();
    if on {
        round.allowed = round.hops + get(&mut tx, &root.chat_id).await?.relay_limit;
        store::set_round(&mut tx, &root.chat_id, &round).await?;
        for bot in held.iter().map(|d| d.bot_id.clone()).collect::<HashSet<_>>() {
            work::advance(&mut tx, &root.chat_id, &bot).await?;
        }
    } else {
        runs::drop_dues(&mut tx, &held).await?;
        store::set_round(&mut tx, &root.chat_id, &round).await?;
    }
    tx.commit().await
}

/// Bots of this owner in all chats of others, for `team`.
pub(super) async fn drop_bots_of(app: &App, user_id: &str) -> Res<()> {
    for bot_id in bots::of_owner(app, user_id).await? {
        team::retire(app, &bot_id, false).await?;
    }
    Ok(())
}
