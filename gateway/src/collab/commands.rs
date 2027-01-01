//! What can be typed with a `/`: the commands and skills a program on the computer says it has. fan's own are the business of the page.
use fan_protocol::Command;

use crate::{
    bots::{self, Bot},
    chat::{self, Actor},
    identity::User,
    platform::{App, Res, Tx, not_found},
    runs::Due,
};

/// For the owner of the Bot only: they reach the computer.
pub async fn list(app: &App, user: &User, chat_id: &str, bot_id: &str) -> Res<Vec<Command>> {
    let mut tx = Tx::begin(&app.db).await?;
    chat::open_for(&mut tx, &user.id, chat_id).await?;
    if !chat::members_in(&mut tx, chat_id, Actor::Bot).await?.iter().any(|id| id == bot_id) {
        return Err(not_found());
    }
    let bot = bots::get(&mut tx, bot_id).await?;
    Ok(if bot.owner_id == user.id && bot.machine_id.is_some() {
        bots::commands(&mut tx, bot_id).await?.unwrap_or_default()
    } else {
        vec![]
    })
}

/// Whether this Bot may take a message as a command: its owner wrote it.
pub fn may(due: &Due, bot: &Bot) -> bool {
    due.via == "user" && due.requested_by == bot.owner_id && bot.machine_id.is_some()
}
/// What stands behind the `/`, with or without the Bot being called before it.
pub fn typed<'a>(text: &'a str, name: &str) -> Option<&'a str> {
    let text = text.trim();
    let text = text.strip_prefix('@').and_then(|t| t.strip_prefix(name)).map_or(text, str::trim_start);
    text.strip_prefix('/').filter(|t| t.starts_with(|c: char| c.is_alphanumeric()))
}
/// As the program wants to hear it. `known`: none as long as it has not said what it has; then it is asked as it was typed.
pub fn meant(text: &str, name: &str, known: Option<&[Command]>) -> Option<String> {
    let said = typed(text, name)?;
    let (word, rest) = said.split_once(char::is_whitespace).map_or((said, ""), |(word, rest)| (word, rest.trim()));
    let run = match known {
        Some(known) => known.iter().find(|c| c.name.eq_ignore_ascii_case(word))?.run.clone(),
        None => format!("/{word}"),
    };
    Some(if rest.is_empty() { run } else { format!("{run} {rest}") })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_the_program_has_is_a_command() {
        let command = |name: &str, run: &str| Command { name: name.into(), run: run.into(), ..Command::default() };
        let known = [command("review", "/review"), command("unslop", "$unslop")];
        let meant = |text: &str| meant(text, "星河", Some(&known));
        assert_eq!(meant(" /review 只看登录\n和注册 ").as_deref(), Some("/review 只看登录\n和注册"));
        assert_eq!(meant("@星河 /unslop").as_deref(), Some("$unslop"));
        assert_eq!(meant("/logout"), None);
        assert_eq!(meant("/etc/hosts 是什么"), None);
        assert_eq!(meant("看 /review"), None);
        assert_eq!(super::meant("/init", "星河", None).as_deref(), Some("/init"));
        assert_eq!(typed("// 注释", "星河"), None);
    }
}
