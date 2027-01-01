use std::collections::HashMap;

use fan_protocol::{Place, Shared, Worktree};
use serde_json::{Value, json};

use crate::{
    bots::{self, Bot},
    chat::{self, Actor, Chat},
    collab::{
        apis::{self, Chosen},
        store::Group,
    },
    identity::User,
    machines::{self, Machine},
    platform::{App, Fail, Res, Tx, not_found},
    runs::{self, Slot, SlotChange},
};

use super::{group_of, no_computer, short};

/// The folder of a Bot in this chat, for this person.
pub fn place_of(chat: &Chat, bot: &Bot, slot: &Slot, requester: &str) -> Place {
    let chosen = slot.directory.as_ref().or(bot.directory.as_ref()).filter(|_| bot.machine_id.is_some() && !bot.lent);
    match (chat.kind.as_str(), chosen) {
        ("direct", _) if bot.owner_id != requester => Place::Own(format!("bots/{}/shared/{requester}", bot.id)),
        (_, Some(path)) => Place::Directory(path.clone()),
        ("direct", None) => Place::Own(format!("bots/{}/work", bot.id)),
        // Not its private folder: others in the group may see this one.
        (_, None) => Place::Own(format!("bots/{}/groups/{}", bot.id, chat.id)),
    }
}

/// The branch of a Bot in this chat.
pub fn branch_of(chat_id: &str, bot_id: &str) -> String {
    format!("fan/{}-{}", short(chat_id), short(bot_id))
}
/// Its work goes to the repository of the group. For the Bots of others their owners have to agree, and again when the address changes:
/// what is in the folder leaves the computer.
pub fn shared_of(chat: &Chat, group: Option<&Group>, bot: &Bot, slot: &Slot, place: &Place) -> Option<Shared> {
    let group = group.filter(|_| matches!(place, Place::Directory(_)))?;
    let url = group.repo.clone()?;
    if chat.owner_id.as_deref() != Some(&bot.owner_id) && slot.repo.as_ref() != Some(&url) {
        return None;
    }
    let follow = group.coordinator_id.as_ref().filter(|id| **id != bot.id).map(|id| branch_of(&chat.id, id));
    Some(Shared { url, branch: branch_of(&chat.id, &bot.id), follow })
}

/// Every topic has a branch of its own. Bots of a group that would write into the same folder each get a branch of their own, except the one who coordinates.
pub async fn worktree_of(tx: &mut Tx, chat: &Chat, group: Option<&Group>, bot: &Bot, slot: &Slot, place: &Place) -> Res<Option<Worktree>> {
    // A topic may be worked on while another one is: it never writes into the folder itself.
    let topic = chat.parent_id.is_some();
    let own_branch = topic || group.is_some_and(|g| g.worktrees && g.coordinator_id.as_deref() != Some(&bot.id));
    if !own_branch || !matches!(place, Place::Directory(_)) {
        return Ok(None);
    }
    // One that goes on with a conversation from the computer stays in the folder that is about.
    if topic && runs::worked_in(tx, &chat.id, &bot.id, &json!({"place": place, "worktree": null})).await? {
        return Ok(None);
    }
    let branch = branch_of(&chat.id, &bot.id);
    let own = Worktree { name: branch.trim_start_matches("fan/").to_owned(), branch };
    if topic || shared_of(chat, group, bot, slot, place).is_some() {
        return Ok(Some(own));
    }
    for id in chat::members_in(tx, &chat.id, Actor::Bot).await? {
        if id == bot.id {
            continue;
        }
        let other = bots::get(tx, &id).await?;
        let slot = runs::slot(tx, &chat.id, &id).await?;
        let same = matches!((place_of(chat, &other, &slot, &other.owner_id), place), (Place::Directory(a), Place::Directory(b)) if a.eq_ignore_ascii_case(b));
        if same && other.machine_id == bot.machine_id && !other.archived {
            return Ok(Some(own));
        }
    }
    Ok(None)
}

/// Where a Bot works in this chat right now, for looking at its files and changes.
pub async fn workplace(app: &App, user: &User, chat_id: &str, bot_id: &str) -> Res<(Machine, Bot, Value)> {
    let mut tx = Tx::begin(&app.db).await?;
    let chat = chat::open_for(&mut tx, &user.id, chat_id).await?;
    if !chat::members_in(&mut tx, chat_id, Actor::Bot).await?.iter().any(|id| id == bot_id) {
        return Err(not_found());
    }
    let (bot, group) = (bots::get(&mut tx, bot_id).await?, group_of(&mut tx, &chat).await?);
    if chat.kind == "direct" {
        bots::check_own(&bot, &user.id)?; // guests only talk
    }
    if bot.lent && apis::means(&mut tx, Chosen::of(&bot)).await?.share.is_none() {
        return Err(Fail::new(403, "not_shared", "好友已停止分享这台电脑"));
    }
    let slot = runs::slot(&mut tx, chat_id, bot_id).await?;
    let place = place_of(&chat, &bot, &slot, &user.id);
    let worktree = worktree_of(&mut tx, &chat, group.as_ref(), &bot, &slot, &place).await?;
    let machine = machines::get_in(&mut tx, bot.machine_id.as_ref().ok_or_else(no_computer)?).await?;
    Ok((machine, bot, json!({"place": place, "worktree": worktree})))
}

/// May this person open any file of the computer a reply names? Only who could have the Bot read it as well: what others write
/// in a group can bring a Bot to name a file.
pub async fn sees_all(app: &App, user: &User, chat_id: &str, bot_id: &str) -> Res<bool> {
    let mut tx = Tx::begin(&app.db).await?;
    let group = chat::open_for(&mut tx, &user.id, chat_id).await?.kind == "group";
    let for_members = group && runs::slot(&mut tx, chat_id, bot_id).await?.for_members;
    let bot = bots::get(&mut tx, bot_id).await?;
    let share = apis::means(&mut tx, Chosen::of(&bot)).await?.share;
    let nowhere = Place::Own(String::new());
    Ok(bots::limits_for(&bot, &user.id, for_members, share.map(|s| s.limits(&nowhere)), &nowhere).range.is_none())
}

/// The state of a branch after a run or a look at it.
async fn set_branch(app: &App, chat_id: &str, bot_id: &str, branch: Value) -> Res<()> {
    let mut tx = Tx::begin(&app.db).await?;
    tx.chat(chat_id).await?;
    runs::set_slot(&mut tx, chat_id, bot_id, &SlotChange { branch: Some(branch), ..Default::default() }).await?;
    tx.commit().await
}

// ---- the branches of the repository

/// Whose work a branch is: that of a topic, which has one of its own, or one a Bot made itself there.
struct Maker {
    repo: Option<String>,
    chat_id: String,
    bot_id: String,
}
async fn makers(tx: &mut Tx, machine_id: &str, owner_id: &str, app: &App) -> Res<HashMap<String, Vec<Maker>>> {
    let mut out: HashMap<String, Vec<Maker>> = HashMap::new();
    for made in runs::made_on(tx, machine_id).await? {
        let runs::MadeBranch { repo, name, chat_id, bot_id } = made;
        out.entry(name).or_default().push(Maker { repo: Some(repo), chat_id, bot_id });
    }
    for bot_id in bots::of_owner(app, owner_id).await? {
        for chat_id in chat::chats_in(tx, (Actor::Bot, &bot_id)).await? {
            let maker = Maker { repo: None, chat_id: chat_id.clone(), bot_id: bot_id.clone() };
            out.entry(branch_of(&chat_id, &bot_id)).or_default().push(maker);
        }
    }
    Ok(out)
}
/// The same name may stand in several repositories of a computer.
fn is_in(maker: &Maker, repo: &Value) -> bool {
    maker.repo.is_none() || maker.repo.as_deref() == repo.as_str()
}
/// What a page writes beside a branch.
async fn about(tx: &mut Tx, maker: &Maker) -> Res<Value> {
    let (chat, bot) = (chat::get(tx, &maker.chat_id).await?, bots::get(tx, &maker.bot_id).await?);
    let title = chat.title.unwrap_or(bot.name);
    Ok(json!({"chat_id": chat.id, "bot_id": bot.id, "title": title, "made": maker.repo.is_some()}))
}
fn owner_only(bot: &Bot, user: &User) -> Res<()> {
    if bot.owner_id == user.id { Ok(()) } else { Err(Fail::new(403, "owner_only", "仅主人可执行此操作")) }
}

/// The folder of a Bot in this chat with the branches around it. They tell of its owner's other topics, so nobody else sees them.
/// `inside`: a folder in it, only to be looked at.
pub async fn tree(app: &App, user: &User, chat_id: &str, bot_id: &str, inside: Option<&str>) -> Res<Value> {
    let (machine, bot, mut args) = workplace(app, user, chat_id, bot_id).await?;
    owner_only(&bot, user)?;
    look_inside(&mut args, inside);
    let mut tx = Tx::begin(&app.db).await?;
    let makers = makers(&mut tx, &machine.id, &user.id, app).await?;
    tx.commit().await?;
    let here = |m: &Maker| m.chat_id == chat_id && m.bot_id == bot_id;
    let own: Vec<&String> =
        makers.iter().filter(|(_, all)| all.iter().any(|m| m.repo.is_some() && here(m))).map(|(name, _)| name).collect();
    args["own"] = json!(own);
    let mut seen = there(machines::ask(app, &machine, "git.tree", args.clone()).await?, inside)?;
    let repo = seen["repo"].clone();
    let mut tx = Tx::begin(&app.db).await?;
    for list in ["branches", "open", "merged"] {
        for branch in seen[list].as_array_mut().into_iter().flatten() {
            let all = branch["name"].as_str().and_then(|name| makers.get(name)).into_iter().flatten();
            if let Some(maker) = all.into_iter().find(|m| is_in(m, &repo)) {
                branch["of"] = about(&mut tx, maker).await?;
            }
        }
    }
    if inside.is_some() {
        tx.commit().await?;
        return Ok(seen);
    }
    seen["own"] = args["worktree"]["branch"].clone();
    // What the page writes beside the folder is as new as this look at it.
    let named = |b: &&Value| b["name"] == args["worktree"]["branch"];
    let state = seen["branches"].as_array().into_iter().flatten().find(named);
    let state = state.map(|b| json!({"name": b["name"], "head": b["head"], "ahead": b["ahead"], "files": b["files"]}));
    let known = runs::slot(&mut tx, chat_id, bot_id).await?.branch;
    if state.is_some() && state != known {
        tx.chat(chat_id).await?;
        runs::set_slot(&mut tx, chat_id, bot_id, &SlotChange { branch: state, ..Default::default() }).await?;
    }
    tx.commit().await?;
    Ok(seen)
}

/// Where the question goes is a folder in that of the Bot, where it has no branch of its own.
fn look_inside(args: &mut Value, inside: Option<&str>) {
    if let Some(path) = inside {
        args["inside"] = json!(path);
        args["worktree"] = Value::Null;
    }
}
/// An older program does not know of folders in there and answers for the whole.
fn there(seen: Value, inside: Option<&str>) -> Res<Value> {
    if inside.is_none_or(|path| seen["inside"] == *path) {
        Ok(seen)
    } else {
        Err(Fail::new(409, "outdated", "请先更新这台电脑上的电脑程序"))
    }
}

/// Which work of a Bot a page looks at: that of this chat, or one that is for its owner alone.
#[derive(Clone, Copy, Default)]
pub struct Aside<'a> {
    /// Another branch than the one it works on.
    pub branch: Option<&'a str>,
    /// A folder in its own.
    pub inside: Option<&'a str>,
}

/// A question about the folder of a Bot.
pub async fn ask_there(app: &App, user: &User, at: (&str, &str), op: &str, more: Value, aside: Aside<'_>) -> Res<Value> {
    let Aside { branch, inside } = aside;
    let (machine, bot, mut args) = workplace(app, user, at.0, at.1).await?;
    if let (Some(args), Some(more)) = (args.as_object_mut(), more.as_object()) {
        args.extend(more.clone());
    }
    if inside.is_some() {
        owner_only(&bot, user)?;
        look_inside(&mut args, inside);
    }
    let Some(name) = branch.filter(|b| args["worktree"]["branch"] != **b) else {
        return there(machines::ask(app, &machine, op, args).await?, inside);
    };
    owner_only(&bot, user)?;
    args["branch"] = json!(name);
    let mut seen = there(machines::ask(app, &machine, op, args).await?, inside)?;
    if op == "git.status" {
        if seen["branch"]["name"] != *name {
            return Err(Fail::new(409, "outdated", "请先更新这台电脑上的电脑程序"));
        }
        let mut tx = Tx::begin(&app.db).await?;
        let all = makers(&mut tx, &machine.id, &user.id, app).await?.remove(name).unwrap_or_default();
        if let Some(maker) = all.iter().find(|m| is_in(m, &seen["repo"])) {
            seen["branch"]["of"] = about(&mut tx, maker).await?;
        }
        tx.commit().await?;
    }
    Ok(seen)
}

/// Brings a branch into the main folder, or throws away what is new in it. `head`: the commit the page has seen.
pub async fn finish_branch(app: &App, user: &User, at: (&str, &str), merge: bool, head: &str, branch: Option<&str>) -> Res<Value> {
    let (machine, bot, mut args) = workplace(app, user, at.0, at.1).await?;
    owner_only(&bot, user)?;
    args["head"] = json!(head);
    let op = if merge { "git.merge" } else { "git.discard" };
    let Some(name) = branch.filter(|b| args["worktree"]["branch"] != **b) else {
        let done = machines::ask(app, &machine, op, args).await?;
        set_branch(app, at.0, at.1, done["branch"].clone()).await?;
        return Ok(done);
    };
    args["branch"] = json!(name);
    // An older program would take it for the branch of this topic.
    let known = machines::ask(app, &machine, "git.status", args.clone()).await?;
    if known["branch"]["name"] != *name {
        return Err(Fail::new(409, "outdated", "请先更新这台电脑上的电脑程序"));
    }
    let mut tx = Tx::begin(&app.db).await?;
    let mut makers = makers(&mut tx, &machine.id, &user.id, app).await?.remove(name).unwrap_or_default();
    makers.retain(|m| is_in(m, &known["repo"]));
    for maker in &makers {
        if runs::active(&mut tx, &maker.chat_id, &maker.bot_id).await?.is_some() {
            return Err(Fail::new(409, "busy", "Bot 正在这个分支所属的话题里工作，请等待完成或先停止"));
        }
    }
    tx.commit().await?;
    if !merge && makers.is_empty() {
        return Err(Fail::new(409, "not_made_here", "这个分支不是 Bot 建的，请自己用 Git 处理"));
    }
    let done = machines::ask(app, &machine, op, args).await?;
    if let Some(topic) = makers.iter().position(|m| m.repo.is_none()).map(|k| makers.swap_remove(k)) {
        set_branch(app, &topic.chat_id, &topic.bot_id, done["branch"].clone()).await?;
    }
    Ok(done)
}
