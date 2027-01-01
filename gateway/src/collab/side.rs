//! The sidebar of a chat: who may see, fill and arrange it. People and Bots go through the same functions.
use std::collections::HashSet;

use serde_json::{Value, json};

use super::{store, talk, tasks};
use crate::{
    chat::{self, Actor},
    identity::{self, User},
    panel::{self, By, Converted, Edit, Edited, Fields, Kind, Placed, Written},
    platform::{App, Fail, Res, Tx, db::Snapshot, not_found, push::Push},
};

/// What a new chat begins with. A group may get a Bot at any time; pages show what Bots do only where there is one.
pub(super) async fn begin(tx: &mut Tx, chat_id: &str) -> Res<()> {
    let group = chat::get(tx, chat_id).await?.kind == "group";
    let with_bot = !chat::members_in(tx, chat_id, Actor::Bot).await?.is_empty();
    let ids: &[&str] = match (group, with_bot) {
        (true, _) | (_, true) => &[panel::STATUS, panel::TODO, panel::ALBUM],
        (false, false) => &[panel::TODO, panel::ALBUM],
    };
    panel::begin(tx, chat_id, ids).await
}

/// Who asks. A Bot has the rights of the one it works for.
#[derive(Debug, Clone, Copy)]
pub struct Who<'a> {
    pub user_id: &'a str,
    /// The Bot and its run.
    pub bot: Option<(&'a str, &'a str)>,
    /// Where the Bot does it: maybe in a topic of the chat the component is in.
    pub chat_id: Option<&'a str>,
}
impl<'a> Who<'a> {
    pub fn user(user: &'a User) -> Self {
        Self { user_id: &user.id, bot: None, chat_id: None }
    }
    fn by(self) -> By<'a> {
        match self.bot {
            Some((id, run_id)) => By { kind: "bot", id, run_id: Some(run_id), chat_id: self.chat_id },
            None => By { kind: "user", id: self.user_id, run_id: None, chat_id: None },
        }
    }
}

/// Locks the chat for somebody who may write in it.
pub(super) async fn may_write(tx: &mut Tx, user_id: &str, chat_id: &str) -> Res<chat::Chat> {
    tx.user(user_id).await?;
    let chat = chat::open_for(tx, user_id, chat_id).await?;
    talk::check_may_write(tx, user_id, &chat).await?;
    tx.chat(chat_id).await?;
    Ok(chat)
}
/// The same for somebody who may also decide which components there are.
async fn may_arrange(tx: &mut Tx, user_id: &str, chat_id: &str) -> Res<()> {
    let chat = may_write(tx, user_id, chat_id).await?;
    let locked = store::group(tx, chat_id).await?.is_some_and(|g| g.panel_locked);
    if locked && chat.owner_id.as_deref() != Some(user_id) {
        return Err(Fail::new(403, "owner_only", "这个群只有群主能管理插件"));
    }
    Ok(())
}
/// The component as it is now, in a chat this user is in.
async fn seen(app: &App, user_id: &str, id: &str) -> Res<(Snapshot, Placed)> {
    let mut now = Snapshot::take(&app.db).await?;
    let placed = panel::placed(&mut now, id).await?;
    chat::pref_in(&mut now, user_id, &placed.chat_id).await?.ok_or_else(not_found)?;
    Ok((now, placed))
}

// ---- which components there are

async fn check_can_see(tx: &mut Tx, user: &User, component_id: &str, chats: &[String]) -> Res<()> {
    if component_id == panel::SERVER {
        identity::check_admin(user)?;
    }
    let meta = panel::component_meta(tx, component_id).await?;
    let can_see = meta.author_id.is_none()
        || meta.author_id.as_deref() == Some(&user.id)
        || meta.listed_state.as_deref() == Some("listed")
        || user.role == "admin"
        || panel::used_by_user(tx, &user.id, component_id, chats).await?
        || chat::has_component_card(tx, &user.id, component_id).await?;
    if !can_see {
        return Err(not_found());
    }
    Ok(())
}

pub async fn place(app: &App, user: &User, chat_id: &str, component_id: &str, version: Option<i64>) -> Res<String> {
    let chats = chat::of_user(app, &user.id).await?;
    let mut tx = Tx::begin(&app.db).await?;
    check_can_see(&mut tx, user, component_id, &chats).await?;
    let chat_id = &chat::get(&mut tx, chat_id).await?.home().to_owned();
    may_arrange(&mut tx, &user.id, chat_id).await?;
    let id = place_in(&mut tx, user, chat_id, component_id, version).await?;
    tx.commit().await?;
    Ok(id)
}
async fn place_in(tx: &mut Tx, user: &User, chat_id: &str, component_id: &str, version: Option<i64>) -> Res<String> {
    if component_id == panel::SERVER {
        identity::check_admin(user)?;
    }
    let placed = panel::place(tx, chat_id, component_id, version, &user.id).await?;
    let line = json!({"kind": "event", "event": "placed", "by": user.id, "who": [], "text": placed.manifest.name, "about": placed.id});
    chat::add_line(tx, chat_id, line).await?;
    Ok(placed.id)
}
pub async fn set_removed(app: &App, user: &User, id: &str, removed: bool) -> Res<()> {
    let (_, placed) = seen(app, &user.id, id).await?;
    let mut tx = Tx::begin(&app.db).await?;
    may_arrange(&mut tx, &user.id, &placed.chat_id).await?;
    let placed = panel::placed(&mut tx, id).await?;
    if !removed && placed.disabled_at.is_some() {
        return Err(panel::disabled_error(placed.disabled_reason.as_deref()));
    }
    panel::set_removed(&mut tx, &placed, removed).await?;
    tx.commit().await
}
pub async fn set_version(
    app: &App,
    user: &User,
    id: &str,
    version: i64,
    converted: Option<Vec<Converted>>,
    confirm_permissions: bool,
) -> Res<()> {
    let (_, placed) = seen(app, &user.id, id).await?;
    let mut tx = Tx::begin(&app.db).await?;
    may_arrange(&mut tx, &user.id, &placed.chat_id).await?;
    let placed = panel::placed(&mut tx, id).await?;
    panel::set_version(&mut tx, &placed, version, converted, confirm_permissions, ("user", &user.id)).await?;
    tx.commit().await
}

// ---- my components

pub async fn library(app: &App, user: &User) -> Res<Vec<Value>> {
    panel::library(app, &user.id, &chat::of_user(app, &user.id).await?).await
}
/// Those everybody has. That of the server is offered only to who can see what it shows.
pub fn with_fan(user: &User) -> Vec<Value> {
    let mut all = panel::with_fan();
    all.retain(|c| c["id"] != panel::SERVER || user.role == "admin");
    all
}
pub async fn about(app: &App, user: &User, component_id: &str) -> Res<Value> {
    let chats = chat::of_user(app, &user.id).await?;
    {
        let mut tx = Tx::begin(&app.db).await?;
        check_can_see(&mut tx, user, component_id, &chats).await?;
    }
    panel::about(app, component_id, &chats).await
}
pub async fn keep(
    app: &App,
    user: &User,
    component_id: &str,
    version: Option<i64>,
    from_id: Option<&str>,
    confirm_permissions: bool,
) -> Res<()> {
    let chats = chat::of_user(app, &user.id).await?;
    let mut tx = Tx::begin(&app.db).await?;
    check_can_see(&mut tx, user, component_id, &chats).await?;
    panel::keep(&mut tx, &user.id, component_id, version, from_id, confirm_permissions).await?;
    tx.commit().await
}
/// Show it to others, as a card in these chats. Only the component goes along, never what somebody wrote in it.
pub async fn share(
    app: &App,
    user: &User,
    component_id: &str,
    version: Option<i64>,
    chats: &[String],
    note: &str,
    client_id: &str,
) -> Res<()> {
    let mine = chat::of_user(app, &user.id).await?;
    {
        let mut tx = Tx::begin(&app.db).await?;
        check_can_see(&mut tx, user, component_id, &mine).await?;
        panel::ensure_enabled(&mut tx, component_id).await?;
    }
    let card = panel::card(app, component_id, version).await?;
    talk::hand_out(app, user, vec![json!([card])], chats, note, client_id).await
}
pub async fn copy(app: &App, user: &User, component_id: &str, version: Option<i64>) -> Res<String> {
    let chats = chat::of_user(app, &user.id).await?;
    let mut tx = Tx::begin(&app.db).await?;
    check_can_see(&mut tx, user, component_id, &chats).await?;
    let id = panel::copy(&mut tx, &user.id, component_id, version).await?;
    tx.commit().await?;
    Ok(id)
}
pub async fn import(app: &App, user: &User, manifest: panel::Manifest, html: &str) -> Res<String> {
    let mut tx = Tx::begin(&app.db).await?;
    let id = panel::import(&mut tx, &user.id, manifest, html).await?;
    tx.commit().await?;
    Ok(id)
}
/// Take what a Bot made, and put it into the chat it was made in when asked to.
pub async fn take_draft(app: &App, user: &User, draft_id: &str, chat_id: Option<&str>) -> Res<(String, Option<String>)> {
    let mut tx = Tx::begin(&app.db).await?;
    // The draft may have been made in a topic; it goes to where the plugins are.
    let home = match chat_id {
        Some(id) => Some(chat::open_for(&mut tx, &user.id, id).await?.home().to_owned()),
        None => None,
    };
    let chat_id = home.as_deref();
    if let Some(chat_id) = chat_id {
        tx.user(&user.id).await?;
        let made_in = panel::chat_of_draft(&mut tx, draft_id).await?;
        tx.chats(made_in.iter().map(String::as_str).chain([chat_id])).await?;
        may_arrange(&mut tx, &user.id, chat_id).await?;
    }
    let (_, component, version) = panel::take_draft(&mut tx, &user.id, draft_id).await?;
    let mut placed = None;
    if let Some(chat_id) = chat_id {
        // A new version of what is there already is not a second one; its contents may have to be converted, which the page does.
        let there = panel::placed_in(&mut tx, chat_id).await?.into_iter().find(|p| p.component_id == component);
        placed = Some(match there {
            Some(there) => there.id,
            None => place_in(&mut tx, user, chat_id, &component, Some(version)).await?,
        });
    }
    tx.commit().await?;
    Ok((component, placed))
}

// ---- contents

pub struct Contents {
    pub placed: Placed,
    pub rev: i64,
    pub items: Vec<Value>,
}
/// Everything that changed after `since`; with 0 everything there is.
pub async fn items(app: &App, user_id: &str, id: &str, since: i64) -> Res<Contents> {
    let (mut now, placed) = seen(app, user_id, id).await?;
    if placed.disabled_at.is_some() {
        return Err(panel::disabled_error(placed.disabled_reason.as_deref()));
    }
    let head = crate::platform::db::heads(&mut *now, crate::platform::db::Scope::Chat, std::slice::from_ref(&placed.chat_id)).await?;
    let items = panel::items(&mut now, id, since).await?;
    Ok(Contents { rev: head.get(&placed.chat_id).copied().unwrap_or(0), placed, items })
}

/// Pictures belong to the chat, and people named in an item are in it.
async fn check(tx: &mut Tx, who: Who<'_>, placed: &Placed, items: &[Edited]) -> Res<()> {
    let (mut images, mut members): (HashSet<String>, HashSet<String>) = Default::default();
    for item in items {
        let (Some(after), Some(collection)) = (&item.after, placed.collection(&item.collection)) else { continue };
        let old: HashSet<&str> = item.before.iter().flat_map(|b| collection.images(b)).collect();
        images.extend(collection.images(after).filter(|id| !old.contains(id)).map(str::to_owned));
        for (name, _) in collection.fields.iter().filter(|(_, f)| f.kind == Kind::Member) {
            let (new, old) = (after.get(name), item.before.as_ref().and_then(|b| b.get(name)));
            members.extend(new.filter(|_| new != old).and_then(Value::as_str).map(str::to_owned));
        }
    }
    if !images.is_empty() {
        let images: Vec<String> = images.into_iter().collect();
        if chat::keep_files(tx, &placed.chat_id, who.user_id, &images).await? != images.len() {
            return Err(Fail::new(422, "bad_item", "图片已失效，请重新选择"));
        }
    }
    if !members.is_empty() {
        let mut there = chat::members_in(tx, &placed.chat_id, Actor::User).await?;
        there.extend(chat::members_in(tx, &placed.chat_id, Actor::Bot).await?);
        if members.iter().any(|id| !there.contains(id)) {
            return Err(Fail::new(422, "bad_item", "这个人不在这个聊天里"));
        }
    }
    Ok(())
}

pub async fn write(app: &App, who: Who<'_>, id: &str, edits: Vec<Edit>) -> Res<Written> {
    let (_, placed) = seen(app, who.user_id, id).await?;
    let mut tx = Tx::begin(&app.db).await?;
    tx.user(who.user_id).await?;
    tx.chats(who.chat_id.into_iter().chain([placed.chat_id.as_str()])).await?;
    let chat = may_write(&mut tx, who.user_id, &placed.chat_id).await?;
    let placed = open(&mut tx, id).await?;
    let written = panel::write(&mut tx, &placed, who.by(), edits).await?;
    check(&mut tx, who, &placed, &written.items).await?;
    tasks::changed(&mut tx, who, &chat, &placed, &written.items).await?;
    tx.commit().await?;
    Ok(written)
}
async fn open(tx: &mut Tx, id: &str) -> Res<Placed> {
    let placed = panel::placed(tx, id).await?;
    if placed.disabled_at.is_some() {
        return Err(panel::disabled_error(placed.disabled_reason.as_deref()));
    }
    if placed.removed_at.is_some() { Err(Fail::new(409, "component_removed", "该插件已移除")) } else { Ok(placed) }
}

pub async fn history(app: &App, user: &User, id: &str, before: i64) -> Res<Vec<Value>> {
    seen(app, &user.id, id).await?;
    panel::history(app, id, before).await
}
/// Take changes of one component back. Returns how many items were left alone because somebody changed them since.
pub async fn undo(app: &App, who: Who<'_>, changes: &[String]) -> Res<usize> {
    let first = changes.first().ok_or_else(not_found)?;
    let id = panel::place_of_change(app, first).await?;
    let (_, placed) = seen(app, who.user_id, &id).await?;
    let mut tx = Tx::begin(&app.db).await?;
    tx.user(who.user_id).await?;
    let shown = panel::chats_of_changes(&mut tx, changes).await?;
    tx.chats(shown.iter().map(String::as_str).chain(who.chat_id).chain([placed.chat_id.as_str()])).await?;
    may_write(&mut tx, who.user_id, &placed.chat_id).await?;
    let placed = open(&mut tx, &id).await?;
    let (_, left) = panel::undo(&mut tx, &placed, changes, who.by()).await?;
    tx.commit().await?;
    Ok(left)
}

// ---- reminders

fn title_of<'a>(placed: &'a Placed, collection: &str, body: &'a Fields) -> &'a str {
    placed
        .collection(collection)
        .and_then(|c| body.get(&c.title))
        .and_then(Value::as_str)
        .filter(|t| !t.is_empty())
        .unwrap_or(&placed.manifest.name)
}
pub async fn remind(app: &App) -> Res<()> {
    let mut tx = Tx::begin(&app.db).await?;
    for due in panel::due(&mut tx).await? {
        let placed = &due.placed;
        if placed.disabled_at.is_some() {
            continue;
        }
        let Some(remind) = placed.collection(&due.collection).and_then(|c| c.remind.clone()) else { continue };
        let named = remind.who.and_then(|field| due.body.get(&field)).and_then(Value::as_str);
        let people = chat::members_in(&mut tx, &placed.chat_id, Actor::User).await?;
        let title = format!("提醒：{}", title_of(placed, &due.collection, &due.body));
        for person in people.iter().filter(|p| named.is_none_or(|n| n == p.as_str())) {
            let open = format!("/chat/{}/c/{}", placed.chat_id, placed.id);
            identity::tell(
                &mut tx,
                person,
                &Push { kind: "remind", title: &title, text: &placed.manifest.name, open, tag: format!("remind:{}", placed.id) },
            )
            .await?;
        }
    }
    tx.commit().await
}
pub async fn tidy(app: &App) -> Res<()> {
    let mut tx = Tx::begin(&app.db).await?;
    let unused = panel::tidy(&mut tx).await?;
    chat::release_files(&mut tx, &unused).await?;
    tx.commit().await
}
