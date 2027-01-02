//! Bots, and what each person may make them do.
mod store;

use fan_protocol::{Command, Limits, Permission, Place, Range};
use serde_json::Value;

use crate::platform::{App, Conn, Fail, Res, Tx, not_found};

pub use store::{Bot, Draft, Profile};

pub async fn changed(conn: &mut Conn, owner_id: &str, since: i64) -> Res<Vec<Value>> {
    store::changed(&mut *conn, owner_id, since).await
}
/// What anyone who shares a chat with them may see.
pub async fn per_owner(app: &App) -> Res<Vec<(String, i64)>> {
    store::per_owner(&app.db).await
}
pub async fn profiles(conn: &mut Conn, ids: &[String]) -> Res<Vec<Profile>> {
    store::profiles(conn, ids).await
}
pub async fn get(tx: &mut Tx, id: &str) -> Res<Bot> {
    store::get(&mut **tx, id).await?.ok_or_else(not_found)
}
pub async fn find(app: &App, id: &str) -> Res<Bot> {
    store::get(&app.db, id).await?.ok_or_else(not_found)
}
pub async fn mine(app: &App, owner_id: &str, id: &str) -> Res<Bot> {
    find(app, id).await.ok().filter(|b| b.owner_id == owner_id && !b.deleted).ok_or_else(not_found)
}
pub async fn on_machine(app: &App, machine_id: &str) -> Res<Vec<String>> {
    store::on_machine(&app.db, machine_id).await
}
pub async fn model_there(conn: &mut Conn, owner_id: &str, machine_id: &str, harness: &str, bot_id: &str) -> Res<Option<String>> {
    store::model_there(conn, owner_id, machine_id, harness, bot_id).await
}
pub async fn lent_on(tx: &mut Tx, machine_id: &str, owner_id: &str) -> Res<Vec<String>> {
    store::lent_on(tx, machine_id, owner_id).await
}
/// Those that use this model API, of everybody or of one person.
pub async fn on_api(app: &App, api_id: &str, owner_id: Option<&str>) -> Res<Vec<String>> {
    store::on_api(&app.db, api_id, owner_id).await
}
pub async fn of_owner(app: &App, owner_id: &str) -> Res<Vec<String>> {
    store::of_owner(&app.db, owner_id).await
}
pub async fn owned_by(tx: &mut Tx, owner_id: &str) -> Res<Vec<String>> {
    store::of_owner(&mut **tx, owner_id).await
}
pub async fn set_pack(tx: &mut Tx, owner_id: &str, id: &str, pack_id: &str) -> Res<()> {
    let rev = tx.user(owner_id).await?;
    store::set_pack(tx, id, pack_id, rev).await
}
pub async fn with_pack(tx: &mut Tx, owner_id: &str, pack_id: &str) -> Res<Vec<String>> {
    store::with_pack(tx, owner_id, pack_id).await
}

pub async fn with_account(app: &App, machine_id: &str, harness: &str, account: &str) -> Res<Vec<String>> {
    store::with_account(&app.db, machine_id, harness, account).await
}
pub async fn move_account(tx: &mut Tx, owner_id: &str, machine_id: &str, harness: &str, from: &str, to: Option<&str>) -> Res<()> {
    store::move_account(tx, owner_id, machine_id, harness, from, to).await
}

/// All of this owner that use one model API use another from now on.
pub async fn move_api(tx: &mut Tx, owner_id: &str, from: &str, to: &str) -> Res<()> {
    store::move_api(tx, owner_id, from, to).await
}

/// `None` as the id makes a new one. The name is unique among the Bots of one owner.
pub async fn save(tx: &mut Tx, owner_id: &str, id: Option<&str>, draft: &Draft) -> Res<String> {
    store::save(tx, owner_id, id, draft).await?.ok_or_else(|| Fail::new(409, "bot_name_taken", "已有同名的 Bot"))
}
pub async fn commands(tx: &mut Tx, id: &str) -> Res<Option<Vec<Command>>> {
    store::commands(tx, id).await
}
pub async fn set_commands(tx: &mut Tx, id: &str, commands: &[Command]) -> Res<()> {
    store::set_commands(tx, id, commands).await
}
pub async fn archive(tx: &mut Tx, bot: &Bot, archived: bool, deleted: bool) -> Res<()> {
    if !store::archive(tx, bot, archived, deleted).await? {
        return Err(Fail::new(409, "bot_name_taken", "已有同名的 Bot，请先重命名"));
    }
    Ok(())
}

/// It is this person's own, and still there. Friends only talk to it in a chat made for that, see `collab::assistant`.
pub fn check_own(bot: &Bot, user_id: &str) -> Res<()> {
    if bot.owner_id != user_id {
        return Err(Fail::new(403, "not_shared", "该 Bot 已不再提供给你使用"));
    }
    if bot.archived {
        return Err(Fail::new(409, "bot_archived", "该 Bot 已归档"));
    }
    Ok(())
}

/// The one place that decides what a run may touch. It follows the person who asked, also through other Bots.
/// `for_members`: its owner lets everybody in this group have it do what the owner may.
/// `workspace` is the folder the run works in, `lent` what the owner of the computer allows when that is somebody else.
pub fn limits_for(bot: &Bot, requester_id: &str, for_members: bool, lent: Option<Limits>, workspace: &Place) -> Limits {
    match (for_members || bot.owner_id == requester_id, bot.lent, lent) {
        (true, false, _) => Limits { commands: true, range: None },
        (true, true, Some(limits)) => limits,
        _ => Limits { commands: false, range: Some(Range { write: vec![workspace.clone()], read: vec![] }) },
    }
}

pub fn permission(text: &str) -> Res<Permission> {
    Ok(match text {
        "read" => Permission::Read,
        "ask" => Permission::Ask,
        "edits" => Permission::Edits,
        "full" => Permission::Full,
        _ => return Err(Fail::new(422, "invalid", "权限模式无效")),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limits_follow_the_person_who_asked() {
        let bot = Bot { owner_id: "u_a".into(), ..Bot::example() };
        let place = Place::Own("bots/b/shared/u_b".into());
        assert!(limits_for(&bot, "u_a", false, None, &place).range.is_none());
        let stranger = limits_for(&bot, "u_b", false, None, &place);
        assert!(!stranger.commands && stranger.range.as_ref().unwrap().write == [place.clone()]);
        assert!(limits_for(&bot, "u_b", true, None, &place).range.is_none());
        // On somebody else's computer its owner has what that one allows, and others no more than before.
        let bot = Bot { lent: true, ..bot };
        let commands = Limits { commands: true, range: None };
        assert_eq!(limits_for(&bot, "u_a", false, None, &place), stranger);
        assert_eq!(limits_for(&bot, "u_a", false, Some(commands.clone()), &place), commands);
        assert_eq!(limits_for(&bot, "u_b", false, Some(commands.clone()), &place), stranger);
        // What the owner of the computer does not allow, nobody can pass on.
        assert_eq!(limits_for(&bot, "u_b", true, None, &place), stranger);
        assert_eq!(limits_for(&bot, "u_b", true, Some(commands.clone()), &place), commands);
    }
}
