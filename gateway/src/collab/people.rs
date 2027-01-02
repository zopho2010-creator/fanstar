//! Friends and accounts.
use serde_json::{Value, json};

use crate::{
    chat,
    chat::Actor,
    collab::{assistant, export, groups, side, store, team},
    identity::{self, Client, Login, User},
    machines, memory, panel,
    platform::{App, Fail, Res, Tx, not_found, push::Push},
    runs,
    social::{self, Asked},
};

/// Friends always have a chat, so either of them hears when the other changes their name or picture.
async fn make_friends(tx: &mut Tx, a: &str, b: &str) -> Res<()> {
    social::befriend(tx, a, b).await?;
    let chat = chat::open_direct(tx, a, (Actor::User, b)).await?;
    side::begin(tx, &chat).await?;
    chat::add_event(tx, &chat, "friends", a, &[b.to_owned()], "").await
}

pub struct Newcomer<'a> {
    pub username: &'a str,
    pub name: &'a str,
    pub password: &'a str,
}

/// Make an account with an invitation; the two are friends from the start. Returns the login.
pub async fn register(app: &App, code: &str, new: &Newcomer<'_>, client: &Client) -> Res<Login> {
    identity::inviter(app, code, &client.ip).await?; // refuse a dead link before the slow password hash
    identity::check_username(new.username)?;
    identity::check_password(new.password)?;
    let (name, hashed) = (identity::check_name(new.name)?, identity::hash_password(new.password).await?);
    let mut tx = Tx::begin(&app.db).await?;
    let (invite, inviter) = identity::take_invite(app, &mut tx, code).await?;
    tx.user(&inviter).await?; // an older account sorts before the new one, so the order holds
    let user_id = identity::add_user(&mut tx, new.username, &name, &hashed, "user").await?;
    identity::use_invite(&mut tx, &invite, &user_id).await?;
    make_friends(&mut tx, &inviter, &user_id).await?;
    identity::tell(
        &mut tx,
        &inviter,
        &Push {
            kind: "social",
            title: &name,
            text: "接受了你的邀请，你们已经是好友",
            open: "/contacts".into(),
            tag: format!("friend:{user_id}"),
        },
    )
    .await?;
    let login = identity::new_login(&mut tx, &user_id, client).await?;
    tx.commit().await?;
    Ok(login)
}

/// By full username, or for someone in the same chat. True when they are friends right away.
pub async fn request(app: &App, user: &User, username: Option<&str>, user_id: Option<&str>, note: &str) -> Res<bool> {
    let to = match (username, user_id) {
        (Some(name), _) => identity::find(app, user, name).await?["id"].as_str().unwrap_or_default().to_owned(),
        (None, Some(id)) if chat::share_a_chat(app, (Actor::User, &user.id), (Actor::User, id)).await? => id.to_owned(),
        _ => return Err(not_found()),
    };
    let note: String = note.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(60).collect();
    let mut tx = Tx::begin(&app.db).await?;
    let asked = social::request(&mut tx, &user.id, &to, &note).await?;
    let tag = format!("friend:{}", user.id);
    match asked {
        Asked::Mutual => {
            make_friends(&mut tx, &user.id, &to).await?;
            identity::tell(
                &mut tx,
                &to,
                &Push { kind: "social", title: &user.display_name, text: "你们已经是好友了", open: "/contacts".into(), tag },
            )
            .await?;
        }
        Asked::Sent => {
            let text = if note.is_empty() { "请求添加你为好友" } else { &note };
            identity::tell(&mut tx, &to, &Push { kind: "social", title: &user.display_name, text, open: "/contacts/new".into(), tag })
                .await?;
        }
        Asked::Unheard => {}
    }
    tx.commit().await?;
    Ok(matches!(asked, Asked::Mutual))
}

pub async fn accept(app: &App, user: &User, request_id: &str) -> Res<()> {
    let from = social::open_request(app, &user.id, request_id).await?;
    if !identity::exists(app, &from).await? {
        return Err(Fail::new(404, "no_such_user", "对方的账户已不可用"));
    }
    let mut tx = Tx::begin(&app.db).await?;
    social::check_accept(&mut tx, &user.id, request_id, &from).await?;
    make_friends(&mut tx, &user.id, &from).await?;
    let tag = format!("friend:{}", user.id);
    identity::tell(
        &mut tx,
        &from,
        &Push { kind: "social", title: &user.display_name, text: "同意了你的好友申请", open: "/contacts".into(), tag },
    )
    .await?;
    tx.commit().await
}

/// Computers they had shared with each other are taken back as well; the chats stay.
pub async fn unfriend(app: &App, user: &User, other: &str) -> Res<()> {
    let shared = machines::shares_of(app, &user.id, Some(other)).await?;
    let mut tx = Tx::begin(&app.db).await?;
    tx.users([&user.id, other]).await?;
    social::unfriend(&mut tx, &user.id, other).await?;
    team::take_back(&mut tx, &shared).await?;
    tx.commit().await?;
    assistant::end_between(app, &user.id, other).await
}
/// Whoever is blocked has nothing of the other any more. That does not come back with the friendship.
pub async fn block(app: &App, user: &User, other: &str, on: bool) -> Res<()> {
    social::block(app, &user.id, other, on).await?;
    if !on {
        return Ok(());
    }
    let shared = machines::shares_of(app, &user.id, Some(other)).await?;
    let mut tx = Tx::begin(&app.db).await?;
    tx.users([&user.id, other]).await?;
    team::take_back(&mut tx, &shared).await?;
    tx.commit().await?;
    assistant::end_between(app, &user.id, other).await
}

/// Everyone who shares a chat with them reads the new name or picture.
async fn touch(tx: &mut Tx, user_id: &str) -> Res<()> {
    let chats = chat::chats_in(tx, (Actor::User, user_id)).await?;
    tx.chats(&chats).await?;
    for id in &chats {
        chat::touch_member(tx, id, (Actor::User, user_id)).await?;
    }
    Ok(())
}

pub async fn set_name(app: &App, user: &User, name: &str) -> Res<()> {
    let name = identity::check_name(name)?;
    let mut tx = Tx::begin(&app.db).await?;
    identity::set_name(&mut tx, &user.id, &name).await?;
    touch(&mut tx, &user.id).await?;
    tx.commit().await
}
pub async fn set_about(app: &App, user: &User, about: &str) -> Res<()> {
    let mut tx = Tx::begin(&app.db).await?;
    identity::set_about(&mut tx, &user.id, about).await?;
    tx.commit().await
}
/// What only one's own Bots are told.
pub async fn set_for_bots(app: &App, user: &User, call_name: Option<&str>, wishes: Option<&str>) -> Res<()> {
    let mut tx = Tx::begin(&app.db).await?;
    if let Some(name) = call_name {
        identity::set_call_name(&mut tx, &user.id, name).await?;
    }
    if let Some(text) = wishes {
        identity::set_wishes(&mut tx, &user.id, text).await?;
    }
    tx.commit().await
}
/// What only friends see of somebody.
pub async fn card(app: &App, user: &User, id: &str) -> Res<Value> {
    let mut tx = Tx::begin(&app.db).await?;
    if !social::are_friends(&mut tx, &user.id, id).await? {
        return Err(not_found());
    }
    let about = identity::about(&mut tx, id).await?.ok_or_else(not_found)?;
    Ok(json!({"about": about, "assistant": assistant::of_friend(&mut tx, &user.id, id).await?}))
}
pub async fn set_avatar(app: &App, user: &User, key: Option<&str>) -> Res<()> {
    let mut tx = Tx::begin(&app.db).await?;
    identity::set_avatar(&mut tx, &user.id, key).await?;
    touch(&mut tx, &user.id).await?;
    tx.commit().await
}

/// The account goes; what was said stays, by "a deleted user". Their Bots stop and their computers are cut off.
pub async fn delete_user(app: &App, by: &User, user_id: &str) -> Res<()> {
    identity::check_may_delete(app, by, user_id).await?;
    erase(app, user_id, false).await
}
/// The same, by themself.
pub async fn close_account(app: &App, user: &User, password: &str) -> Res<()> {
    identity::check_may_leave(app, user, password).await?;
    erase(app, &user.id, true).await
}
async fn erase(app: &App, user_id: &str, keep_admin: bool) -> Res<()> {
    // Chats nobody else can read are emptied: those with their own Bots, and groups or old direct chats without other active people.
    let mut alone = Vec::new();
    for id in chat::of_user(app, user_id).await? {
        let others: Vec<String> = chat::members(app, &id, Actor::User).await?.into_iter().filter(|m| m != user_id).collect();
        if !identity::any_active(app, &others).await? {
            alone.push(id);
        }
    }
    team::cut_off(app, user_id, true).await?;
    for chat_id in chat::of_user(app, user_id).await? {
        groups::leave_for_good(app, &chat_id, user_id).await?;
    }
    let known = social::everyone_known(app, user_id).await?;
    let mut tx = Tx::begin(&app.db).await?;
    tx.users(known.iter().map(String::as_str).chain([user_id])).await?;
    social::drop_everyone(&mut tx, user_id, &known).await?;
    let avatar = identity::delete_user(&mut tx, user_id, keep_admin).await?;
    memory::forget(&mut tx, user_id, None).await?;
    let shown = chat::chats_in(&mut tx, (Actor::User, user_id)).await?;
    tx.chats(shown.iter().chain(&alone)).await?;
    for id in &shown {
        chat::touch_member(&mut tx, id, (Actor::User, user_id)).await?;
    }
    let mut unused: Vec<String> = avatar.into_iter().collect();
    unused.extend(store::drop_feedback(&mut tx, user_id).await?);
    for id in &alone {
        store::erase_proposals(&mut tx, id).await?;
        runs::erase(&mut tx, id).await?;
        panel::erase(&mut tx, id).await?;
        unused.extend(chat::erase(&mut tx, id).await?);
    }
    tx.commit().await?;
    app.files.delete(&unused).await;
    export::forget(app, Some(user_id)).await
}
