//! What administrators see of the whole installation: how it does, who is here, every chat and every run. Only for looking;
//! passwords, keys and logins are never part of it.
use std::collections::{BTreeSet, HashMap};

use serde_json::{Value, json};

use super::{feedback, record};
use crate::{
    bots,
    chat::{
        self,
        search::{self, Search},
    },
    identity::{self, User},
    machines,
    platform::{App, DAY, Res, db, not_found, now, push, stats},
    runs,
};

/// Points of the line that shows how many run at once.
const POINTS: usize = 48;
const FAILED: [&str; 2] = ["failed", "unknown"];

/// `from`: when today began, where the administrator is.
pub async fn overview(app: &App, by: &User, from: i64) -> Res<Value> {
    identity::check_admin(by)?;
    let from = from.clamp(now() - DAY, now());
    let day = now() - DAY;
    let counted = stats::since(app, from).await?;
    let ((active, queued), (online, all)) = (runs::load(app).await?, machines::online(app).await?);
    let (size, open, most) = db::usage(&app.db).await?;
    let failures = with_names(app, runs::listed(app, &FAILED, None, "", 8).await?).await?;
    Ok(json!({
        "people": push::people_here(app).await?,
        "active": active,
        "queued": queued,
        "messages": chat::said_since(app, from).await?,
        "failed": runs::failed_since(app, from).await?,
        "at_once": {"from": day, "until": now(), "most": runs::at_once(app, day, POINTS).await?},
        "failures": failures,
        "machines": {"online": online, "all": all},
        "database": {"size": size, "open": open, "most": most},
        "gateways": counted["gateways"],
        "counts": counted["counts"],
        "feedback": feedback::waiting(app).await?,
    }))
}

pub async fn users(app: &App, by: &User) -> Res<Value> {
    let mut rows = identity::all_users(app, by).await?;
    let ids: Vec<String> = rows.iter().filter_map(|r| r["id"].as_str()).map(str::to_owned).collect();
    let here = push::online_among(&mut *app.db.acquire().await?, &ids).await?;
    let seen = identity::last_here(app).await?;
    let bots: HashMap<String, i64> = bots::per_owner(app).await?.into_iter().collect();
    let computers: HashMap<String, i64> = machines::per_owner(app).await?.into_iter().collect();
    let chats: HashMap<String, (i64, i64, i64, i64)> =
        chat::per_user(app).await?.into_iter().map(|(id, chats, said, bytes, files)| (id, (chats, said, bytes, files))).collect();
    let runs: HashMap<String, (i64, i64)> = runs::per_user(app).await?.into_iter().map(|(id, n, bytes)| (id, (n, bytes))).collect();
    // Everybody shares one database: each gets the part of it that their messages and runs are of all of them.
    let (size, ..) = db::usage(&app.db).await?;
    let all: i64 = chats.values().map(|c| c.2).sum::<i64>() + runs.values().map(|r| r.1).sum::<i64>();
    for row in &mut rows {
        let id = row["id"].as_str().unwrap_or_default().to_owned();
        let (chat, run) = (chats.get(&id).copied().unwrap_or_default(), runs.get(&id).copied().unwrap_or_default());
        let (last, logins, invited_by) = seen.get(&id).cloned().unwrap_or_default();
        row["online"] = json!(here.contains(&id));
        row["seen_at"] = json!(last);
        row["logins"] = json!(logins);
        row["invited_by"] = json!(invited_by);
        row["bots"] = json!(bots.get(&id).unwrap_or(&0));
        row["machines"] = json!(computers.get(&id).unwrap_or(&0));
        row["chats"] = json!(chat.0);
        row["messages"] = json!(chat.1);
        row["files"] = json!(chat.3);
        row["runs"] = json!(run.0);
        row["database"] = json!(if all == 0 { 0 } else { (i128::from(size) * i128::from(chat.2 + run.1) / i128::from(all)) as i64 });
    }
    Ok(json!({"items": rows, "invites_open": identity::invites_open(app).await?}))
}

/// Who the ids in these rows are: `people` and `bots` next to them.
async fn named(app: &App, people: BTreeSet<String>, bots: BTreeSet<String>) -> Res<(Value, Value)> {
    let conn = &mut *app.db.acquire().await?;
    let people = identity::people(conn, &people.into_iter().collect::<Vec<_>>()).await?;
    let bots = bots::profiles(conn, &bots.into_iter().collect::<Vec<_>>()).await?;
    let bots: Vec<Value> =
        bots.iter().map(|b| json!({"id": b.id, "name": b.name, "shape": b.shape, "color": b.color, "owner_id": b.owner_id})).collect();
    Ok((json!(people), json!(bots)))
}
fn ids(rows: &[Value], name: &str, which: impl Fn(&Value) -> bool) -> BTreeSet<String> {
    rows.iter().filter(|r| which(r)).filter_map(|r| r[name].as_str()).map(str::to_owned).collect()
}
async fn with_names(app: &App, rows: Vec<Value>) -> Res<Value> {
    let (people, bots) = named(app, ids(&rows, "requested_by", |_| true), ids(&rows, "bot_id", |_| true)).await?;
    Ok(json!({"items": rows, "people": people, "bots": bots}))
}

pub async fn chats(app: &App, by: &User, user_id: &str) -> Res<Value> {
    identity::check_admin(by)?;
    let rows = chat::all_of(app, user_id).await?;
    let (people, bots) =
        named(app, ids(&rows, "other_id", |r| r["other_kind"] == "user"), ids(&rows, "other_id", |r| r["other_kind"] == "bot")).await?;
    Ok(json!({"items": rows, "people": people, "bots": bots}))
}
/// What was said, the newest page first, with the runs behind it.
pub async fn messages(app: &App, by: &User, chat_id: &str, before: i64) -> Res<Value> {
    identity::check_admin(by)?;
    let conn = &mut *app.db.acquire().await?;
    let info = chat::get_in(conn, chat_id).await?;
    let (messages, more) = chat::any_page(conn, chat_id, before).await?;
    let from = messages.first().map_or(before, |m| m["seq"].as_i64().unwrap_or(0));
    let runs = runs::of_messages(conn, chat_id, from, before).await?.runs;
    let mut who = ids(&messages, "sender_id", |_| true);
    // Lines of the chat itself, like who invited whom, name others than their sender.
    for part in messages.iter().filter_map(|m| m["parts"].as_array()).flatten().filter(|p| p["kind"] == "event") {
        who.extend(part["who"].as_array().into_iter().flatten().chain([&part["by"]]).filter_map(Value::as_str).map(str::to_owned));
    }
    let (people, bots) = named(app, who.clone(), who).await?;
    Ok(
        json!({"id": chat_id, "kind": info.kind, "title": info.title, "messages": messages, "more": more, "runs": runs, "people": people, "bots": bots}),
    )
}
pub async fn find(app: &App, by: &User, user_id: &str, text: &str, before: Option<&str>) -> Res<Value> {
    identity::check_admin(by)?;
    search::search(app, &Search { user_id, text, chat_id: None, topics: false, files: false, before }).await
}

/// `state`: `active`, `failed`, or all of them.
pub async fn runs(app: &App, by: &User, state: &str, user_id: Option<&str>, before: &str) -> Res<Value> {
    identity::check_admin(by)?;
    let states: &[&str] = match state {
        "active" => &["starting", "running", "waiting"],
        "failed" => &FAILED,
        _ => &["starting", "running", "waiting", "done", "failed", "stopped", "unknown"],
    };
    let rows = runs::listed(app, states, user_id, before, 50).await?;
    let more = rows.len() == 50;
    let mut out = with_names(app, rows).await?;
    out["more"] = json!(more);
    Ok(out)
}
/// Everything about one run: what it did, and what it was told.
pub async fn run(app: &App, by: &User, id: &str) -> Res<Value> {
    identity::check_admin(by)?;
    let run = runs::get(app, id).await?.ok_or_else(not_found)?;
    let (shown, parts) = runs::shown(app, &run).await?;
    let (people, bots) = named(app, [run.requested_by.clone()].into(), [run.bot_id.clone()].into()).await?;
    Ok(
        json!({"run": shown, "chat_id": run.chat_id, "parts": parts, "record": record::whole(app, id).await?, "people": people, "bots": bots}),
    )
}
pub async fn step(app: &App, by: &User, id: &str, pos: i64) -> Res<Value> {
    identity::check_admin(by)?;
    runs::part(app, id, pos).await
}
pub async fn file(app: &App, by: &User, id: &str) -> Res<chat::File> {
    identity::check_admin(by)?;
    chat::file(app, id).await
}
