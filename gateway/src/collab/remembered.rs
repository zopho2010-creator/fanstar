//! Bringing in what a program on a computer of one's own remembered before: which notes there are, having the program sort them,
//! and what became of them. The program needs minutes for it, so whoever began it asks again until it is done.
use std::{collections::HashSet, time::Duration};

use serde_json::{Value, json};

use crate::{
    bots,
    identity::User,
    machines::{self, Machine},
    memory::{
        self, New,
        imports::{self, Import},
    },
    platform::{App, Conn, Fail, Res, Tx, db::Snapshot, not_found, now},
};

const AGAIN: Duration = Duration::from_secs(2);
/// Longer than one question may take. Then the gateway that followed it is gone.
const QUIET: i64 = 60_000;
const LONGEST: i64 = 60 * 60_000;
/// So much of what is known already goes along, for the program not to say it again.
const KNOWN: usize = 12_000;

fn of_program<'a>(machine: &'a Machine, harness: &str) -> Res<&'a fan_protocol::Harness> {
    machine.harness(harness).ok_or_else(not_found)
}

pub async fn list(app: &App, user: &User, machine_id: &str, harness: &str) -> Res<Value> {
    let machine = machines::mine(app, &user.id, machine_id).await?;
    of_program(&machine, harness)?;
    let mut found = machines::ask(app, &machine, "memory.list", json!({"harness": harness})).await?;
    let before = imports::of(&mut *Snapshot::take(&app.db).await?, &user.id, machine_id, harness).await?;
    let read: HashSet<&str> = before.iter().flat_map(|i| i.read.iter().map(String::as_str)).collect();
    for project in found["projects"].as_array_mut().into_iter().flatten() {
        let notes = project["notes"].take();
        let hashes = notes.as_array().into_iter().flatten().filter_map(Value::as_str);
        project["count"] = json!(hashes.clone().count());
        project["fresh"] = json!(hashes.filter(|h| !read.contains(h)).count());
        project.as_object_mut().map(|p| p.remove("notes"));
    }
    found["last"] = json!(before.first().map(shown));
    Ok(found)
}

pub async fn begin(app: &App, user: &User, machine_id: &str, harness: &str, bot_id: &str, projects: &[String]) -> Res<String> {
    let machine = machines::mine(app, &user.id, machine_id).await?;
    of_program(&machine, harness)?;
    if !machine.online {
        return Err(machines::offline());
    }
    if projects.is_empty() {
        return Err(Fail::new(422, "invalid", "请选择要导入的内容"));
    }
    bots::mine(app, &user.id, bot_id).await?;
    let mut tx = Tx::begin(&app.db).await?;
    tx.user(&user.id).await?;
    let not: Vec<String> = imports::of(&mut tx, &user.id, machine_id, harness).await?.into_iter().flat_map(|i| i.read.0).collect();
    let known = known(&mut tx, bot_id).await?;
    let model = bots::model_there(&mut tx, &user.id, machine_id, harness, bot_id).await?;
    let id = imports::begin(&mut tx, &user.id, machine_id, harness, bot_id).await?;
    tx.commit().await?;
    let args = json!({"harness": harness, "id": id, "begin": true, "projects": projects, "not": not, "known": known, "model": model});
    tokio::spawn(follow(app.clone(), machine, user.id.clone(), id.clone(), args));
    Ok(id)
}
async fn known(conn: &mut Conn, bot_id: &str) -> Res<Vec<String>> {
    let places = [format!("bot:{bot_id}")];
    let (mut out, mut left) = (Vec::new(), KNOWN);
    loop {
        let page = memory::all(conn, &places, out.len() as i64).await?;
        if page.is_empty() {
            return Ok(out);
        }
        for memory in page {
            let Some(rest) = left.checked_sub(memory.text.chars().count()) else { return Ok(out) };
            left = rest;
            out.push(memory.text);
        }
    }
}

/// Until the computer has an answer. A line that breaks for a while does not matter.
async fn follow(app: App, machine: Machine, owner_id: String, id: String, mut args: Value) {
    let until = now() + LONGEST;
    let end = loop {
        if !imports::touch(&app.db, &id, 0).await.unwrap_or(true) {
            return; // somebody else has ended it
        }
        let machine = machines::mine(&app, &owner_id, &machine.id).await.unwrap_or_else(|_| machine.clone());
        match machines::ask(&app, &machine, "memory.sort", args.clone()).await {
            Ok(told) if told["state"] == "done" => break Ok(told["found"].clone()),
            Ok(_) => args = json!({"harness": args["harness"], "id": id}),
            Err(why) if (why.code == "machine_offline" || why.code == "machine_silent") && now() < until => {}
            Err(why) => break Err(why),
        }
        tokio::time::sleep(AGAIN).await;
    };
    let saved = match end {
        Ok(found) => finish(&app, &owner_id, &id, &found).await,
        Err(why) => Err(why),
    };
    if let Err(why) = saved {
        tracing::warn!("import {id}: {} {}", why.code, why.message);
        if let Err(why) = fail(&app, &owner_id, &id, &why.message).await {
            tracing::warn!("import {id}: {}", why.message);
        }
    }
}
async fn working(tx: &mut Tx, owner_id: &str, id: &str) -> Res<Option<Import>> {
    tx.user(owner_id).await?;
    Ok(Some(imports::get(tx, owner_id, id).await?).filter(|i| i.state == "working"))
}
async fn fail(app: &App, owner_id: &str, id: &str, why: &str) -> Res<()> {
    let mut tx = Tx::begin(&app.db).await?;
    let Some(mut import) = working(&mut tx, owner_id, id).await? else { return Ok(()) };
    (import.state, import.note) = ("failed".into(), why.to_owned());
    imports::set(&mut tx, &import).await?;
    tx.commit().await
}
fn new<'a>(import: &'a Import, to: &'a str, by: (&'a str, &'a str)) -> Res<New<'a>> {
    // What it learned of how to work goes along always; what is about its owner they have to agree to first.
    let (scope, place_id, always) = match to {
        "user" => ("user", &import.owner_id, false),
        "persona" => ("bot", &import.bot_id, true),
        "bot" => ("bot", &import.bot_id, false),
        _ => return Err(not_found()),
    };
    let source = json!({"import": import.id, "harness": import.harness});
    Ok(New { scope, place_id, owner_id: &import.owner_id, always, pending: scope == "user", by, source })
}
async fn finish(app: &App, owner_id: &str, id: &str, found: &Value) -> Res<()> {
    let mut tx = Tx::begin(&app.db).await?;
    let Some(mut import) = working(&mut tx, owner_id, id).await? else { return Ok(()) };
    if bots::get(&mut tx, &import.bot_id).await.map_or(true, |b| b.deleted) {
        return Err(Fail::new(409, "gone", "该 Bot 已删除"));
    }
    let (mut saved, mut skipped) = (Vec::new(), Vec::new());
    for item in found["items"].as_array().into_iter().flatten() {
        let (to, text) = (item["to"].as_str().unwrap_or_default(), item["text"].as_str().unwrap_or_default());
        let why = match item["skip"].as_str() {
            Some(why) => why,
            // As the Bot would have written it down: what somebody deleted does not come back.
            None => match memory::save(&mut tx, &new(&import, to, ("bot", &import.bot_id))?, text).await {
                Ok(done) if !done.known => {
                    saved.push(json!({"id": done.id, "to": to}));
                    continue;
                }
                Ok(_) => "duplicate",
                Err(why) if why.code == "forgotten" => "deleted",
                Err(why) if why.code == "too_long" => "trivial",
                Err(why) => return Err(why),
            },
        };
        skipped.push(json!({"to": to, "text": memory::covered(text), "why": why}));
    }
    import.state = "done".into();
    import.read.0 = serde_json::from_value(found["notes"].clone())?;
    (import.saved.0, import.skipped.0) = (saved, skipped);
    imports::set(&mut tx, &import).await?;
    tx.commit().await
}

/// As a page gets it.
fn shown(import: &Import) -> Value {
    let count = |to: &str| import.saved.iter().filter(|s| s["to"] == to).count();
    json!({
        "id": import.id, "bot_id": import.bot_id, "state": import.state, "note": import.note, "created_at": import.created_at, "read": import.read.len(),
        "saved": {"user": count("user"), "persona": count("persona"), "bot": count("bot")},
        "skipped": import.skipped.iter().map(|s| json!({"to": s["to"], "text": s["text"], "why": s["why"], "back": s["id"].is_string()})).collect::<Vec<_>>(),
    })
}
pub async fn get(app: &App, user: &User, id: &str) -> Res<Value> {
    let import = imports::get(&mut *Snapshot::take(&app.db).await?, &user.id, id).await?;
    if import.state == "working" && import.touched_at < now() - QUIET && imports::touch(&app.db, id, QUIET).await? {
        let gone = match machines::mine(app, &user.id, &import.machine_id).await {
            Ok(machine) => {
                let args = json!({"harness": import.harness, "id": id});
                tokio::spawn(follow(app.clone(), machine, user.id.clone(), id.to_owned(), args));
                false
            }
            Err(_) => true,
        };
        if gone {
            fail(app, &user.id, id, "该电脑已删除").await?;
        }
    }
    Ok(shown(&import))
}
async fn done(tx: &mut Tx, user: &User, id: &str) -> Res<Import> {
    tx.user(&user.id).await?;
    let import = imports::get(tx, &user.id, id).await?;
    if import.state == "done" { Ok(import) } else { Err(Fail::new(409, "not_done", "该导入已撤销或未完成")) }
}
/// One that was left out is wanted all the same.
pub async fn bring_back(app: &App, user: &User, id: &str, n: usize) -> Res<()> {
    let mut tx = Tx::begin(&app.db).await?;
    let mut import = done(&mut tx, user, id).await?;
    let item = import.skipped.get(n).cloned().ok_or_else(not_found)?;
    if item["why"] == "secret" {
        return Err(Fail::new(422, "secret", "密码和密钥不能保存"));
    }
    if item["id"].is_string() {
        return Ok(());
    }
    let to = item["to"].as_str().unwrap_or_default();
    if to != "user" && bots::get(&mut tx, &import.bot_id).await.map_or(true, |b| b.deleted) {
        return Err(Fail::new(409, "gone", "该 Bot 已删除"));
    }
    let saved = memory::save(&mut tx, &new(&import, to, ("user", &user.id))?, item["text"].as_str().unwrap_or_default()).await?;
    // What was there before is not taken away with this import.
    if !saved.known {
        import.saved.push(json!({"id": saved.id, "to": to}));
    }
    import.skipped[n]["id"] = json!(saved.id);
    imports::set(&mut tx, &import).await?;
    tx.commit().await
}
/// Everything it brought goes again, and its notes can be read once more.
pub async fn undo(app: &App, user: &User, id: &str) -> Res<()> {
    let mut tx = Tx::begin(&app.db).await?;
    let mut import = done(&mut tx, user, id).await?;
    for saved in import.saved.iter() {
        match memory::get(&mut tx, saved["id"].as_str().unwrap_or_default()).await {
            Ok(memory) => memory::delete(&mut tx, &memory, false).await?,
            Err(why) if why.status == 404 => {} // deleted meanwhile
            Err(why) => return Err(why),
        }
    }
    import.state = "undone".into();
    // What was left out is not kept any longer than it can be used.
    import.skipped.0 = vec![];
    imports::set(&mut tx, &import).await?;
    tx.commit().await
}
