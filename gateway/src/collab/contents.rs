//! What takes up the context of a Bot in a chat. A program that can tell it is asked; for the others it is estimated from what
//! was said and done, so that the parts make up the total the program gave.
use fan_protocol::{Content, Contents, Spec};
use serde_json::{Value, json};

use crate::{
    bots,
    chat::{self, Actor},
    identity::User,
    machines,
    platform::{App, Fail, Res, Tx, not_found},
    runs,
};

/// For the owner of the Bot only: it names what is on the computer.
pub async fn of(app: &App, user: &User, chat_id: &str, bot_id: &str) -> Res<Value> {
    let mut tx = Tx::begin(&app.db).await?;
    chat::open_for(&mut tx, &user.id, chat_id).await?;
    if !chat::members_in(&mut tx, chat_id, Actor::Bot).await?.iter().any(|id| id == bot_id) {
        return Err(not_found());
    }
    let bot = bots::get(&mut tx, bot_id).await?;
    bots::check_own(&bot, &user.id)?;
    let nothing = || Fail::new(409, "nothing_yet", "还没有上下文");
    let session_id = runs::slot(&mut tx, chat_id, bot_id).await?.session_id;
    let (spec, usage) = runs::last_told(&mut tx, &session_id).await?.ok_or_else(nothing)?;
    let role = spec["role"].as_str().unwrap_or_default();
    let weights = runs::weights(&mut tx, &session_id, role).await?;
    drop(tx);
    match read_again(app, &session_id).await {
        Ok(Contents { used, size, parts }) => return Ok(json!({"used": used, "size": size, "parts": parts, "exact": true})),
        Err(why) => tracing::debug!("the context is estimated: {}", why.code),
    }
    let used = usage["used"].as_i64().ok_or_else(nothing)?;
    Ok(json!({"used": used, "size": usage["size"], "parts": shared_out(used, weights), "exact": false}))
}

/// Asks the program itself. What it says holds from now on: it may know better than what was told at the end of an answer.
pub async fn read_again(app: &App, session_id: &str) -> Res<Contents> {
    let unknown = || Fail::new(409, "not_told", "该程序不提供明细");
    let mut tx = Tx::begin(&app.db).await?;
    let session = runs::session(&mut tx, session_id).await?;
    let (spec, _) = runs::last_told(&mut tx, session_id).await?.ok_or_else(unknown)?;
    let spec = Spec { native_id: session.native_id, ..serde_json::from_value(spec)? };
    let bot = bots::get(&mut tx, &session.bot_id).await?;
    // The computer of a friend tells nothing about itself. With a model API the program would have to be given the key.
    let there = bot.machine_id.as_ref().filter(|_| !bot.lent && spec.api.is_none() && spec.native_id.is_some());
    let machine = machines::get_in(&mut tx, there.ok_or_else(unknown)?).await?;
    drop(tx);
    let told = machines::ask(app, &machine, "context.read", json!({"spec": spec})).await?;
    let told: Contents = serde_json::from_value(told).map_err(|_| unknown())?;
    let mut tx = Tx::begin(&app.db).await?;
    runs::set_fill(&mut tx, session_id, Some(told.used), None).await?;
    tx.commit().await?;
    Ok(told)
}

/// What is not seen here, such as its own instructions and tools, is the rest. When it was made shorter in between, more was said
/// than is still there: then all is less by the same part, and a little is left for the rest.
fn shared_out(used: i64, [talk, results, files, role]: [i64; 4]) -> Vec<Content> {
    let seen = talk + results + files + role;
    let least = (used * 15 / 100).min(12_000);
    let room = used - least;
    let part = |n: i64| if seen > room { n * room / seen.max(1) } else { n };
    let mut parts: Vec<Content> = [("talk", talk), ("results", results), ("files", files), ("role", role)]
        .into_iter()
        .map(|(kind, n)| Content::new(kind, part(n), vec![]))
        .collect();
    let rest = used - parts.iter().map(|p| p.tokens).sum::<i64>();
    parts.push(Content::new("other", rest, vec![]));
    parts.retain(|p| p.tokens > 0);
    parts.sort_by_key(|p| -p.tokens);
    parts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_parts_make_up_the_total() {
        let told = |used, weights| {
            let parts = shared_out(used, weights);
            assert_eq!(parts.iter().map(|p| p.tokens).sum::<i64>(), used);
            parts.into_iter().map(|p| (p.kind, p.tokens)).collect::<Vec<_>>()
        };
        let kinds = |list: &[(&str, i64)]| list.iter().map(|(k, n)| ((*k).to_owned(), *n)).collect::<Vec<_>>();
        assert_eq!(
            told(50_000, [20_000, 5_000, 0, 1_000]),
            kinds(&[("other", 24_000), ("talk", 20_000), ("results", 5_000), ("role", 1_000)])
        );
        // Made shorter in between.
        assert_eq!(told(20_000, [80_000, 20_000, 0, 0]), kinds(&[("talk", 13_600), ("results", 3_400), ("other", 3_000)]));
        assert_eq!(told(0, [10, 0, 0, 0]), []);
    }
}
