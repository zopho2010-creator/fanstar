//! Bots, the computers they work on, and whom these are shared with.
use serde_json::{Value, json};

use crate::{
    bots::{self, Draft},
    chat::{self, Actor},
    collab::{
        apis::{self, Chosen},
        assistant, groups, library as desk, side, store, topics, work,
    },
    identity::{self, User},
    machines::{self, Folder, Machine, Share},
    memory,
    platform::{App, Fail, Res, Tx, not_found, now, push::Push},
    runs::{self, SlotChange},
    social,
};

// ---- Bots

/// The computer has this Harness, and it can do what is chosen. One that is hidden keeps the Bots it has and gets no new ones.
fn check_account(machine: &Machine, draft: &Draft) -> Res<()> {
    let Some(id) = draft.harness.as_deref() else { return Ok(()) };
    let harness = machine.harness(id).ok_or_else(|| Fail::new(400, "no_harness", "这台电脑上未安装该程序"))?;
    if draft.account.is_some() && harness.account(draft.account.as_deref()).is_none() {
        return Err(Fail::new(400, "bad_account", "这台电脑上没有该账户"));
    }
    Ok(())
}

fn check_new(machine: &Machine, draft: &Draft) -> Res<()> {
    if let Some(id) = draft.harness.as_deref()
        && machine.harness(id).is_some_and(|h| h.hidden)
    {
        return Err(Fail::new(409, "harness_hidden", "该程序在这台电脑上已隐藏，请先恢复显示"));
    }
    check_account(machine, draft)
}

const MOST_PERSONA: usize = 4000;
/// What its card says; the rest is between the Bot and its owner.
fn first_sentence(text: &str) -> String {
    text.split(['\n', '。', '！', '？', '!', '?']).next().unwrap_or_default().chars().take(60).collect::<String>().trim().to_owned()
}

fn tidy(mut draft: Draft) -> Res<Draft> {
    draft.name = identity::check_name(&draft.name)?;
    if draft.name.contains(['@', ' ']) {
        return Err(Fail::new(400, "bad_name", "Bot 的名称不能有空格和 @"));
    }
    draft.account = draft.account.filter(|a| !a.is_empty());
    draft.persona = draft.persona.trim().chars().take(MOST_PERSONA).collect();
    draft.duty = first_sentence(&draft.persona);
    draft.directory = draft.directory.map(|d| d.trim().to_owned()).filter(|d| !d.is_empty());
    if draft.machine_id.is_none() || draft.harness.is_none() {
        if draft.api_id.is_none() {
            return Err(Fail::new(422, "invalid", "请选择它在哪里工作"));
        }
        // Without a computer there are no files and nothing to ask about.
        (draft.machine_id, draft.harness, draft.directory, draft.effort) = (None, None, None, None);
        draft.permission = "read".into();
    }
    Ok(draft)
}

/// Everyone who shares a chat with it reads the Bot again: its name, or whether its computer is there.
pub(super) async fn touch(tx: &mut Tx, bot_ids: &[String]) -> Res<()> {
    let mut places = Vec::new();
    for bot in bot_ids {
        for chat in chat::chats_in(tx, (Actor::Bot, bot)).await? {
            places.push((chat, bot.as_str()));
        }
    }
    tx.chats(places.iter().map(|(chat, _)| chat)).await?;
    for (chat, bot) in places {
        chat::touch_member(tx, &chat, (Actor::Bot, bot)).await?;
    }
    Ok(())
}

/// On somebody else's computer a Bot has its own folder and the login of the computer: folders and accounts are the owner's business.
fn settle(draft: &mut Draft, user: &User, machine: Option<&Machine>) {
    if let Some(machine) = machine {
        draft.lent = machine.owner_id != user.id;
    }
    draft.lent &= draft.machine_id.is_some();
    if draft.lent {
        (draft.directory, draft.account) = (None, None);
    }
}

pub struct Made {
    pub id: String,
    pub chat_id: String,
}

pub async fn create(app: &App, user: &User, draft: Draft) -> Res<Made> {
    let mut draft = tidy(draft)?;
    let machine = apis::check(app, user, &draft).await?;
    settle(&mut draft, user, machine.as_ref());
    if let Some(m) = &machine {
        check_new(m, &draft)?;
    }
    let mut tx = Tx::begin(&app.db).await?;
    let id = bots::save(&mut tx, &user.id, None, &draft).await?;
    desk::fits(&mut tx, &user.id, &draft).await?;
    if let Some((machine, path)) = draft.machine_id.as_ref().zip(draft.directory.as_ref()) {
        machines::used_directory(&mut tx, &user.id, machine, path).await?;
    }
    let chat_id = open_with(&mut tx, &user.id, &id).await?;
    tx.commit().await?;
    Ok(Made { id, chat_id })
}

async fn open_with(tx: &mut Tx, user_id: &str, bot_id: &str) -> Res<String> {
    let chat_id = chat::open_direct(tx, user_id, (Actor::Bot, bot_id)).await?;
    tx.chat(&chat_id).await?;
    runs::slot(tx, &chat_id, bot_id).await?;
    side::begin(tx, &chat_id).await?;
    Ok(chat_id)
}

/// The one chat with a friend or a Bot.
pub async fn open_chat(app: &App, user: &User, user_id: Option<&str>, bot_id: Option<&str>) -> Res<String> {
    let mut tx = Tx::begin(&app.db).await?;
    let chat_id = if let Some(id) = bot_id {
        tx.user(&user.id).await?;
        let bot = bots::get(&mut tx, id).await?;
        let existing = chat::direct_of(&mut tx, &user.id, id).await?;
        if existing.is_none() && bots::check_own(&bot, &user.id).is_err() {
            return Err(not_found());
        }
        open_with(&mut tx, &user.id, id).await?
    } else {
        let id = user_id.ok_or_else(not_found)?;
        tx.users([&user.id, id]).await?;
        if !social::are_friends(&mut tx, &user.id, id).await? {
            return Err(Fail::new(403, "not_friends", "你们还不是好友"));
        }
        let chat_id = chat::open_direct(&mut tx, &user.id, (Actor::User, id)).await?;
        side::begin(&mut tx, &chat_id).await?;
        chat_id
    };
    tx.commit().await?;
    Ok(chat_id)
}

/// Runs under way finish as they began; the next one uses the new settings.
pub async fn edit(app: &App, user: &User, bot_id: &str, change: impl FnOnce(&mut Draft)) -> Res<()> {
    let old = bots::mine(app, &user.id, bot_id).await?;
    let before = Draft::from(old);
    let mut draft = before.clone();
    change(&mut draft);
    let mut draft = tidy(draft)?;
    let works_elsewhere = draft.machine_id != before.machine_id || draft.harness != before.harness || draft.api_id != before.api_id;
    if works_elsewhere {
        // An account belongs to one Harness of one computer.
        if draft.account == before.account {
            draft.account = None;
        }
        let m = apis::check(app, user, &draft).await?;
        settle(&mut draft, user, m.as_ref());
        if let Some(m) = &m {
            check_new(m, &draft)?;
        }
    } else if (draft.account != before.account
        || draft.model != before.model
        || draft.effort != before.effort
        || draft.permission != before.permission)
        && let Some(m) = &apis::check(app, user, &draft).await?
    {
        check_account(m, &draft)?;
    }
    settle(&mut draft, user, None);
    work::check_context_limit(draft.context_limit, draft.compact_at)?;
    let mut tx = Tx::begin(&app.db).await?;
    bots::save(&mut tx, &user.id, Some(bot_id), &draft).await?;
    if draft.pack_id != before.pack_id {
        desk::fits(&mut tx, &user.id, &draft).await?;
    }
    if let Some((machine, path)) =
        draft.machine_id.as_ref().zip(draft.directory.as_ref()).filter(|(_, p)| before.directory.as_ref() != Some(p))
    {
        machines::used_directory(&mut tx, &user.id, machine, path).await?;
    }
    let chats = chat::chats_in(&mut tx, (Actor::Bot, bot_id)).await?;
    tx.chats(&chats).await?;
    // Another program has other models: what was chosen in single chats means nothing there.
    if works_elsewhere {
        for chat in &chats {
            runs::forget_choices(&mut tx, chat, bot_id).await?;
        }
    }
    // In the owner's own chats this permission holds at once. Groups keep what was chosen there. Model, effort and
    // when to compact need nothing: a chat in which nothing else was chosen follows the Bot.
    if draft.permission != before.permission {
        if let Some(home) = chat::direct_of(&mut tx, &user.id, bot_id).await? {
            let chosen = SlotChange { permission: Some(None), ..Default::default() };
            let home = chat::get(&mut tx, &home).await?;
            set_everywhere(&mut tx, &home, bot_id, &chosen).await?;
        }
        for chat in &chats {
            work::permit(&mut tx, chat, bot_id).await?;
        }
    }
    touch(&mut tx, &[bot_id.to_owned()]).await?;
    tx.commit().await
}

/// A Bot that never did anything is deleted, any other is archived: its chats stay readable and it can come back.
pub(super) async fn retire(app: &App, bot_id: &str, allow_delete: bool) -> Res<()> {
    let bot = bots::find(app, bot_id).await?;
    let gone = allow_delete && !runs::ever_used(app, bot_id).await?;
    let chats = chat::of_bot(app, bot_id).await?;
    let mut people = vec![bot.owner_id.clone()];
    if gone {
        for chat_id in &chats {
            people.extend(chat::members(app, chat_id, Actor::User).await?);
        }
    }
    let mut tx = Tx::begin(&app.db).await?;
    tx.users(&people).await?;
    bots::archive(&mut tx, &bot, true, gone).await?;
    if gone {
        memory::forget(&mut tx, &bot.owner_id, Some(bot_id)).await?;
    }
    tx.chats(&chats).await?;
    for chat_id in &chats {
        work::halt(&mut tx, chat_id, bot_id, None).await?;
        chat::touch_member(&mut tx, chat_id, (Actor::Bot, bot_id)).await?;
        if gone && chat::get(&mut tx, chat_id).await?.kind == "direct" {
            chat::dissolve(&mut tx, chat_id).await?; // nothing was ever said in it
        }
    }
    tx.commit().await
}
pub async fn delete(app: &App, user: &User, bot_id: &str) -> Res<()> {
    bots::mine(app, &user.id, bot_id).await?;
    retire(app, bot_id, true).await
}
pub async fn restore(app: &App, user: &User, bot_id: &str) -> Res<()> {
    let bot = bots::mine(app, &user.id, bot_id).await?;
    if let Some(machine) = &bot.machine_id
        && machines::get(app, machine).await?.removed
    {
        return Err(Fail::new(409, "machine_removed", "该 Bot 的电脑已删除，请新建 Bot"));
    }
    let mut tx = Tx::begin(&app.db).await?;
    bots::archive(&mut tx, &bot, false, false).await?;
    touch(&mut tx, &[bot.id]).await?;
    tx.commit().await
}

// ---- sharing

fn card(machine: &Machine) -> Value {
    json!([{"kind": "card", "type": "machine", "id": machine.id, "name": machine.name, "text": "分享的电脑"}])
}

pub struct Given<'a> {
    /// The programs they may use.
    pub harnesses: &'a [String],
    pub level: &'a str,
    pub folders: &'a [Folder],
    /// Left out: as before.
    pub show_quota: Option<bool>,
}

/// A friend may have Bots of their own on this computer. They find a card of it in the chat of the two.
pub async fn share(app: &App, user: &User, machine_id: &str, to: &str, given: &Given<'_>) -> Res<()> {
    let Given { harnesses, level, folders, show_quota } = *given;
    if !["workspace", "folders", "commands"].contains(&level)
        || folders.len() > 30
        || (level == "folders" && folders.is_empty())
        || harnesses.is_empty()
    {
        return Err(Fail::new(422, "invalid", "请选择程序和权限；开放目录时至少选一个"));
    }
    let machine = machines::mine(app, &user.id, machine_id).await?;
    for id in harnesses {
        let harness = machine.harness(id).filter(|h| !h.hidden).ok_or_else(|| Fail::new(400, "no_harness", "这台电脑上未安装该程序"))?;
        if !harness.ranges && level != "commands" {
            return Err(Fail::new(409, "no_ranges", format!("{} 无法限制文件范围，只能在允许运行命令时分享", harness.name)));
        }
    }
    let mut tx = Tx::begin(&app.db).await?;
    tx.users([&user.id, to]).await?;
    if !social::are_friends(&mut tx, &user.id, to).await? {
        return Err(Fail::new(403, "not_friends", "只能分享给自己的好友"));
    }
    let before = machines::share(&mut tx, machine_id, to).await?;
    let share = Share {
        machine_id: machine_id.to_owned(),
        user_id: to.to_owned(),
        owner_id: user.id.clone(),
        harnesses: harnesses.to_vec().into(),
        level: level.to_owned(),
        folders: if level == "folders" { folders.to_vec() } else { vec![] }.into(),
        show_quota: show_quota.unwrap_or(before.as_ref().is_some_and(|b| b.show_quota)),
    };
    machines::set_share(&mut tx, &share).await?;
    // Shared again, the Bots that were left there go on. What is under way was allowed by the old rules.
    let between = chat::direct_of(&mut tx, &user.id, to).await?.ok_or_else(not_found)?;
    let card = before.is_none().then_some(&*between);
    renew_bots(&mut tx, &share, before.is_some(), card).await?;
    if before.is_none() {
        chat::post_as(&mut tx, &between, (Actor::User, &user.id), &self::card(&machine), None).await?;
        let note = Push {
            kind: "social",
            title: &user.display_name,
            text: &format!("把电脑 {} 分享给了你", machine.name),
            open: format!("/chat/{between}"),
            tag: format!("share:{machine_id}"),
        };
        identity::tell(&mut tx, to, &note).await?;
    }
    tx.commit().await
}

/// The Bots this friend has on the computer are read again everywhere, and with `stop` end what they do. `more` is a chat that is
/// needed afterwards: all are locked in one go.
async fn renew_bots(tx: &mut Tx, share: &Share, stop: bool, more: Option<&str>) -> Res<()> {
    let mut places = Vec::new();
    for bot in bots::lent_on(tx, &share.machine_id, &share.user_id).await? {
        for chat in chat::chats_in(tx, (Actor::Bot, &bot)).await? {
            places.push((chat, bot.clone()));
        }
    }
    tx.chats(places.iter().map(|(chat, _)| chat.as_str()).chain(more)).await?;
    for (chat, bot) in &places {
        if stop {
            work::halt(tx, chat, bot, None).await?;
        }
        chat::touch_member(tx, chat, (Actor::Bot, bot)).await?;
    }
    Ok(())
}

/// Bots on it stop at once and stay with their chats. All these people are locked by the caller.
pub(super) async fn take_back(tx: &mut Tx, shares: &[Share]) -> Res<()> {
    let mut places = Vec::new();
    for share in shares {
        machines::revoke(tx, share).await?;
        for bot in bots::lent_on(tx, &share.machine_id, &share.user_id).await? {
            for chat in chat::chats_in(tx, (Actor::Bot, &bot)).await? {
                places.push((chat, bot.clone()));
            }
        }
    }
    tx.chats(places.iter().map(|(chat, _)| chat)).await?;
    for (chat, bot) in &places {
        work::halt(tx, chat, bot, None).await?;
        chat::touch_member(tx, chat, (Actor::Bot, bot)).await?;
    }
    Ok(())
}
pub async fn unshare(app: &App, user: &User, machine_id: &str, from: &str) -> Res<()> {
    machines::mine(app, &user.id, machine_id).await?;
    let mut tx = Tx::begin(&app.db).await?;
    tx.users([&user.id, from]).await?;
    if let Some(share) = machines::share(&mut tx, machine_id, from).await? {
        take_back(&mut tx, &[share]).await?;
    }
    tx.commit().await
}
/// Everything this person has shared or got, or only what is between two.
pub(super) async fn end_shares(app: &App, user_id: &str, machine_id: Option<&str>) -> Res<()> {
    let ends = |s: &Share| machine_id.is_none_or(|id| s.machine_id == id);
    for share in machines::shares_of(app, user_id, None).await?.into_iter().filter(ends) {
        let mut tx = Tx::begin(&app.db).await?;
        tx.users([&share.owner_id, &share.user_id]).await?;
        take_back(&mut tx, &[share]).await?;
        tx.commit().await?;
    }
    Ok(())
}

// ---- computers

/// `machine_id`: it takes the place of this one.
pub async fn approve(app: &App, user: &User, code: &str, name: Option<&str>, machine_id: Option<&str>) -> Res<String> {
    if let Some(id) = machine_id {
        machines::mine(app, &user.id, id).await?;
        let mut tx = Tx::begin(&app.db).await?;
        machines::approve_as(&mut tx, &user.id, code, id).await?;
        tx.commit().await?;
        return Ok(id.to_owned());
    }
    let found = machines::pairing(app, code).await?;
    let name = identity::check_name(name.unwrap_or(&found.name))?;
    let mut tx = Tx::begin(&app.db).await?;
    let id = machines::approve(&mut tx, &user.id, code, &name).await?;
    tx.commit().await?;
    Ok(id)
}

pub async fn remove_machine(app: &App, user: &User, id: &str) -> Res<()> {
    machines::mine(app, &user.id, id).await?;
    // Bots of friends do not keep the owner from it: they are stopped.
    for run in runs::active_on(app, id).await? {
        if bots::find(app, &run.bot_id).await?.owner_id == user.id {
            return Err(Fail::new(409, "machine_busy", "这台电脑上仍有 Bot 在工作，请先停止"));
        }
    }
    end_shares(app, &user.id, Some(id)).await?;
    let bots = bots::on_machine(app, id).await?;
    let mut tx = Tx::begin(&app.db).await?;
    machines::remove(&mut tx, &user.id, id).await?;
    touch(&mut tx, &bots).await?;
    tx.commit().await
}

/// The computer is back or says something new about itself: pages read its Bots again, and waiting messages go on.
pub async fn connected(app: &App, machine: &Machine, hello: &machines::Greeting<'_>) -> Res<()> {
    let bots = bots::on_machine(app, &machine.id).await?;
    // While it still counts as away, so that none of it is begun meanwhile.
    work::ask_if_late(app, &bots, machines::last_seen(app, &machine.id).await?).await?;
    let mut tx = machines::with_friends(app, machine).await?;
    machines::connected(&mut tx, machine, hello).await?;
    machines::tell_friends(&mut tx, &machine.id).await?;
    touch(&mut tx, &bots).await?;
    tx.commit().await?;
    work::lose_forgotten(app, &machine.id, hello.journal_id).await?;
    work::go_on(app).await
}
pub async fn harnesses(app: &App, machine: &Machine, found: &[fan_protocol::Harness], update: Option<&fan_protocol::Update>) -> Res<()> {
    // Quotas are read again and again: the chats only hear about what is shown there.
    let shown = |list: &[fan_protocol::Harness]| list.iter().map(fan_protocol::Harness::for_others).collect::<Vec<_>>();
    let same = shown(&machines::get(app, &machine.id).await?.harnesses) == shown(found);
    let bots = if same { vec![] } else { bots::on_machine(app, &machine.id).await? };
    let mut tx = if same { Tx::begin(&app.db).await? } else { machines::with_friends(app, machine).await? };
    machines::set_harnesses(&mut tx, machine, found, update).await?;
    if !same {
        machines::tell_friends(&mut tx, &machine.id).await?;
    }
    touch(&mut tx, &bots).await?;
    tx.commit().await
}
/// With `conn`: this connection ended. Without: nothing was heard from it for too long.
pub async fn disconnected(app: &App, machine: &Machine, conn: Option<&str>) -> Res<()> {
    let bots = bots::on_machine(app, &machine.id).await?;
    let mut tx = machines::with_friends(app, machine).await?;
    let changed = match conn {
        Some(conn) => machines::disconnected(&mut tx, machine, conn).await?,
        None => machines::gone_silent(&mut tx, machine).await?,
    };
    if !changed {
        return Ok(());
    }
    machines::tell_friends(&mut tx, &machine.id).await?;
    touch(&mut tx, &bots).await?;
    tx.commit().await
}

/// An account was switched off or deleted: its computers are cut off at once, and with `for_good` they do not come back.
pub async fn cut_off(app: &App, user_id: &str, for_good: bool) -> Res<()> {
    if for_good {
        groups::drop_bots_of(app, user_id).await?;
        end_shares(app, user_id, None).await?;
    }
    let mut tx = Tx::begin(&app.db).await?;
    for id in machines::of_owner(&mut tx, user_id).await? {
        if for_good { machines::remove(&mut tx, user_id, &id).await? } else { tx.tell("machine", &id) }
    }
    tx.commit().await
}

// ---- a Bot in one chat

/// What a Bot may do in private holds for all topics with it. Where it works is chosen for each.
async fn set_everywhere(tx: &mut Tx, chat: &chat::Chat, bot_id: &str, change: &SlotChange) -> Res<()> {
    let all = topics::family(tx, chat).await?;
    tx.chats(&all).await?;
    for id in &all {
        runs::slot(tx, id, bot_id).await?;
        runs::set_slot(tx, id, bot_id, change).await?;
        work::permit(tx, id, bot_id).await?;
    }
    Ok(())
}
/// Only the owner of the Bot does.
pub async fn edit_slot(app: &App, user: &User, chat_id: &str, bot_id: &str, change: &SlotChange) -> Res<()> {
    let mut tx = Tx::begin(&app.db).await?;
    tx.user(&user.id).await?;
    let chat = chat::open_for(&mut tx, &user.id, chat_id).await?;
    let bot = bots::get(&mut tx, bot_id).await?;
    if bot.owner_id != user.id {
        return Err(Fail::new(403, "owner_only", "仅主人可执行此操作"));
    }
    if !chat::members_in(&mut tx, chat_id, Actor::Bot).await?.iter().any(|id| id == bot_id) {
        return Err(not_found());
    }
    work::check_context_limit(change.context_limit.flatten(), change.compact_at.flatten())?;
    let mut draft = Draft::from(bot.clone());
    draft.model = change.model.clone().flatten().or(draft.model);
    draft.effort = change.effort.clone().flatten().or(draft.effort);
    draft.permission = change.permission.clone().flatten().unwrap_or(draft.permission);
    if change.model.is_some() || change.effort.is_some() || change.permission.is_some() {
        apis::can_do(&apis::means(&mut tx, Chosen::of(&bot)).await?, &draft)?;
    }
    if let Some(Some(path)) = &change.directory {
        if bot.lent {
            return Err(Fail::new(409, "lent", "该 Bot 在好友的电脑上，只能使用自己的文件夹"));
        }
        let machine = bot.machine_id.as_ref().ok_or_else(work::no_computer)?;
        machines::used_directory(&mut tx, &user.id, machine, path).await?;
    }
    if chat.kind == "direct" {
        let SlotChange { model, effort, context_limit, compact_at, permission, directory, .. } = change.clone();
        if permission.is_some() {
            set_everywhere(&mut tx, &chat, bot_id, &SlotChange { permission, ..Default::default() }).await?;
        }
        if model.is_some() || effort.is_some() || context_limit.is_some() || compact_at.is_some() || directory.is_some() {
            tx.chat(chat_id).await?;
            runs::slot(&mut tx, chat_id, bot_id).await?;
            // What is known of the branch was about the folder before.
            let branch = directory.as_ref().map(|_| Value::Null);
            let here = SlotChange { model, effort, context_limit, compact_at, directory, branch, ..Default::default() };
            runs::set_slot(&mut tx, chat_id, bot_id, &here).await?;
        }
        return tx.commit().await;
    }
    tx.chat(chat_id).await?;
    if let Some(Some(url)) = &change.repo
        && store::group(&mut tx, chat_id).await?.and_then(|g| g.repo).as_ref() != Some(url)
    {
        return Err(Fail::new(409, "changed", "群仓库地址已变更，请确认后再同意"));
    }
    let slot = runs::slot(&mut tx, chat_id, bot_id).await?;
    let mut change = change.clone();
    // What members may do stays what the owner saw when opening it, also when the Bot's own setting changes later.
    if change.for_members.unwrap_or(slot.for_members) && change.permission.clone().unwrap_or(slot.permission).is_none() {
        change.permission = Some(Some(bot.permission.clone()));
    }
    runs::set_slot(&mut tx, chat_id, bot_id, &change).await?;
    work::permit(&mut tx, chat_id, bot_id).await?;
    tx.commit().await
}

/// What is left for this Bot to work with: for its owner, and for those the owner lets see it. Never whose account it is.
pub async fn quota(app: &App, user: &User, chat_id: &str, bot_id: &str) -> Res<Value> {
    let mut tx = Tx::begin(&app.db).await?;
    let chat = chat::open_for(&mut tx, &user.id, chat_id).await?;
    if !chat::members_in(&mut tx, chat_id, Actor::Bot).await?.iter().any(|id| id == bot_id) {
        return Err(not_found());
    }
    let bot = bots::get(&mut tx, bot_id).await?;
    let means = apis::means(&mut tx, Chosen::of(&bot)).await?;
    let may = may_show_quota(&bot, &means)
        && (bot.owner_id == user.id || (chat.kind == "group" && runs::slot(&mut tx, chat_id, bot_id).await?.show_quota));
    if !may {
        return Ok(json!({"shown": false, "quotas": [], "quota_at": null, "balance": null}));
    }
    tx.commit().await?;
    Ok(left(app, &bot, means).await)
}
/// On the computer of a friend it is that friend's quota. In a group the owner of the Bot decides as well.
pub(super) fn may_show_quota(bot: &bots::Bot, means: &apis::Means) -> bool {
    !bot.lent || means.share.as_ref().is_some_and(|s| s.show_quota)
}
pub(super) async fn left(app: &App, bot: &bots::Bot, means: apis::Means) -> Value {
    let apis::Means { machine, right, .. } = means;
    // With an API it does not use the subscription of the computer.
    if bot.api_id.is_some() {
        let balance = match right {
            Some(right) => apis::left(app, &right.api).await,
            None => None,
        };
        let balance = balance.map(|b| json!({"left": b.left, "unit": b.unit, "at": b.at}));
        return json!({"shown": true, "quotas": [], "quota_at": null, "balance": balance});
    }
    let harness = machine.as_ref().zip(bot.harness.as_deref()).and_then(|(m, id)| m.harness(id));
    let account = harness.and_then(|h| h.account(bot.account.as_deref()));
    let at = now();
    let quotas: Vec<_> = account
        .map(|a| {
            a.quotas
                .iter()
                .cloned()
                .map(|mut q| {
                    if q.resets_at.is_some_and(|r| r <= at) {
                        q.left = 100.0;
                    }
                    q
                })
                .collect()
        })
        .unwrap_or_default();
    json!({"shown": true, "quotas": quotas, "quota_at": account.and_then(|a| a.quota_at), "balance": null})
}

/// Now and then: computers nobody hears from, and work a lost notice left lying.
pub async fn sweep(app: &App) -> Res<()> {
    match machines::silent(app).await {
        Ok(list) => {
            for machine in list {
                tracing::info!("computer silent since {}", now());
                if let Err(err) = disconnected(app, &machine, None).await {
                    tracing::warn!("sweep disconnected {}: {} {}", machine.id, err.code, err.message);
                }
            }
        }
        Err(err) => tracing::warn!("sweep silent: {} {}", err.code, err.message),
    }
    for (name, res) in [
        ("assistant::sweep", assistant::sweep(app).await),
        ("work::lose_left", work::lose_left(app).await),
        ("work::remind", work::remind(app, now() - work::QUIET).await),
        ("work::go_on", work::go_on(app).await),
        ("assistant::pass_on", assistant::pass_on(app).await),
    ] {
        if let Err(err) = res {
            tracing::warn!("sweep {name}: {} {}", err.code, err.message);
        }
    }
    Ok(())
}
