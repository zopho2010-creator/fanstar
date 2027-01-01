//! Items of a component that are tasks. Changing the state is all anybody does; what follows from it happens here: a Bot is given
//! the work or the check, people hear of it, and the state follows what the Bot does.
use serde_json::{Value, json};

use super::{
    prompt, side,
    store::{self, TaskLink},
    work,
};
use crate::{
    chat::{self, Actor, Chat},
    identity,
    panel::{self, By, Edit, Edited, Fields, Placed},
    platform::{App, Fail, Res, Tx, not_found, now, push::Push},
    runs::{self, Run},
};

/// So often a task goes back by itself; then a person looks at it.
const MOST_RETURNS: i64 = 2;
const RESULT: usize = 2000;
/// What a Bot may write into a task by itself; the rest follows from what happens.
const BY_BOTS: [&str; 14] =
    ["title", "note", "who", "due", "remind", "reviewer", "checks", "images", "state", "passed", "result", "reason", "message", "by"];

fn text<'a>(body: &'a Fields, name: &str) -> &'a str {
    body.get(name).and_then(Value::as_str).unwrap_or_default()
}
fn state(body: Option<&Fields>) -> &str {
    match body.map(|b| text(b, "state")) {
        None | Some("") => "open",
        Some(state) => state,
    }
}
fn no(why: &str) -> Fail {
    Fail::new(422, "bad_task", why)
}
fn is_task(placed: &Placed, collection: &str) -> bool {
    placed.collection(collection).is_some_and(|c| c.tasks)
}

/// A small change that nobody made by hand.
async fn note(tx: &mut Tx, placed: &Placed, collection: &str, id: &str, by: (&str, &str), fields: Value) -> Res<()> {
    let edit = Edit { collection: collection.into(), id: Some(id.into()), fields: fields.as_object().cloned() };
    panel::write(tx, placed, By { kind: by.0, id: by.1, run_id: None, chat_id: None }, vec![edit]).await.map(drop)
}
/// The task a link is about, if it is still there.
async fn of_link(tx: &mut Tx, link: &TaskLink) -> Res<Option<(Placed, String, Fields)>> {
    let placed = panel::placed(tx, &link.placement_id).await?;
    let found = panel::item(tx, &placed.id, &link.item_id).await?.filter(|(c, _)| placed.removed_at.is_none() && is_task(&placed, c));
    Ok(found.map(|(collection, body)| (placed, collection, body)))
}
async fn tell(tx: &mut Tx, person: &str, placed: &Placed, id: &str, body: &Fields, what: &str) -> Res<()> {
    let title = format!("{what}：{}", text(body, "title"));
    let open = format!("/chat/{}/c/{}/i/{id}", placed.chat_id, placed.id);
    identity::tell(tx, person, &Push { kind: "mention", title: &title, text: &placed.manifest.name, open, tag: format!("task:{id}") }).await
}

// ---- somebody changed something

/// Called with every change by a person or a Bot, before it is final.
pub async fn changed(tx: &mut Tx, who: side::Who<'_>, chat: &Chat, placed: &Placed, items: &[Edited]) -> Res<()> {
    if !items.iter().any(|i| is_task(placed, &i.collection)) {
        return Ok(());
    }
    let bots = chat::members_in(tx, &chat.id, Actor::Bot).await?;
    let is_bot = |id: &str| bots.iter().any(|b| b == id);
    for item in items.iter().filter(|i| is_task(placed, &i.collection)) {
        let Some(after) = &item.after else { continue };
        let old = |name: &str| item.before.as_ref().map_or("", |b| text(b, name));
        let (doer, reviewer) = (text(after, "who"), text(after, "reviewer"));
        if !reviewer.is_empty() && reviewer == doer && is_bot(doer) {
            return Err(no("Bot 不能验收自己执行的任务，请更换验收人"));
        }
        let (before, now_is) = (state(item.before.as_ref()), state(Some(after)));
        let moved = before != now_is;
        let next = match now_is {
            "doing" if is_bot(doer) && (moved || old("who") != doer) => Some((doer, "work")),
            "review" if is_bot(reviewer) && (moved || old("reviewer") != reviewer) => Some((reviewer, "review")),
            _ => None,
        };
        if let Some((bot, run_id)) = who.bot {
            check_bot(bot, item, after, moved)?;
            // One that checked it says no: the count and the way back follow when its answer is there.
            let sent_back = before == "review" && now_is == "doing";
            if let Some((next, role)) = next.filter(|_| !sent_back) {
                // Itself: with the message it is answering. Another one: with this answer, once it is there.
                let message = if next == bot {
                    runs::dues_of_run(tx, run_id).await?.pop().map(|d| d.message_id)
                } else {
                    runs::replies(tx, run_id).await?.pop().map(|r| r.message_id)
                };
                let said_in = who.chat_id.unwrap_or(&chat.id);
                store::link_task(tx, (said_in, &message.ok_or_else(not_found)?), next, &placed.id, &item.id, role).await?;
            }
        } else {
            if moved && now_is == "done" && !reviewer.is_empty() && reviewer != who.user_id && !is_bot(reviewer) {
                return Err(no("要验收人通过才算完成"));
            }
            if let Some((next, role)) = next {
                ask(tx, who.user_id, chat, placed, (&item.id, after), next, role).await?;
            }
        }
        let by = who.bot.map_or(("user", who.user_id), |(bot, _)| ("bot", bot));
        let mut more = json!({});
        if before == "review" && now_is == "doing" {
            more["returns"] = json!(after.get("returns").and_then(Value::as_i64).unwrap_or(0) + 1);
        }
        if moved && now_is == "done" {
            more["trouble"] = Value::Null;
            if after.get("done_at").is_none() {
                more["done_at"] = json!(now());
            }
        }
        if more != json!({}) {
            note(tx, placed, &item.collection, &item.id, by, more).await?;
        }
        // People whose turn it is now.
        let say = match now_is {
            "review" if moved => Some((reviewer, "待你验收")),
            "doing" if before == "review" => Some((doer, "已退回")),
            "open" | "doing" if old("who") != doer => Some((doer, "已分配给你")),
            _ => None,
        };
        if let Some((person, what)) = say.filter(|(id, _)| !id.is_empty() && *id != by.1 && !is_bot(id)) {
            tell(tx, person, placed, &item.id, after, what).await?;
        }
    }
    Ok(())
}

/// The one who made it does not say that it is good, and a Bot does not move what the others rely on.
fn check_bot(bot: &str, item: &Edited, after: &Fields, moved: bool) -> Res<()> {
    let empty = Fields::new();
    let old = item.before.as_ref().unwrap_or(&empty);
    let differs = |name: &str| old.get(name) != after.get(name);
    let own = |name: &str| item.before.is_none() && name == "state" || BY_BOTS.contains(&name);
    if let Some(name) = after.keys().chain(old.keys()).find(|n| differs(n) && !own(n)) {
        return Err(no(&format!("{name} 会自动更新，不用写")));
    }
    let (doer, reviewer) = (text(old, "who"), text(old, "reviewer"));
    if doer == bot && !reviewer.is_empty() && (differs("reviewer") || differs("checks") || differs("who")) {
        return Err(no("不能改自己任务的执行人、验收人和验收条件"));
    }
    if moved && state(Some(after)) == "done" && !text(after, "reviewer").is_empty() && text(after, "reviewer") != bot {
        return Err(no("这个任务要由验收人通过。做完以后会自动交给验收人，不用自己改状态"));
    }
    Ok(())
}

/// Hand it to a Bot, as a message of whoever did it: everybody sees it, and the Bot's answer stands below.
async fn ask(tx: &mut Tx, user_id: &str, chat: &Chat, placed: &Placed, (id, body): (&str, &Fields), bot_id: &str, role: &str) -> Res<()> {
    let names = prompt::names(tx, &chat.id).await?;
    let at = if chat.kind == "group" { format!("@{} ", names.get(bot_id).map_or("", String::as_str)) } else { String::new() };
    let what = match role {
        "review" => "请验收",
        _ if !text(body, "reason").is_empty() => "接着改",
        _ => "请做",
    };
    let m = &placed.manifest;
    let card = json!({"kind": "card", "type": "task", "id": id, "place": placed.id, "name": text(body, "title"), "icon": m.icon, "color": m.color, "text": m.name});
    let parts = json!([{"kind": "text", "text": format!("{at}{what}"), "mentions": [bot_id]}, card]);
    let (message, seq) = chat::post_as(tx, &chat.id, (Actor::User, user_id), &parts, None).await?;
    store::link_task(tx, (&chat.id, &message), bot_id, &placed.id, id, role).await?;
    work::deliver(tx, chat, &[work::Said { message_id: &message, seq, by: user_id, now: false }], &[bot_id.to_owned()]).await
}

// ---- what a Bot is told

/// The tasks that come with a message, in front of it.
pub async fn told(tx: &mut Tx, message_id: &str, bot_id: &str) -> Res<String> {
    let mut out = String::new();
    for link in store::links_of_message(tx, message_id, bot_id).await? {
        let Some((placed, collection, body)) = of_link(tx, &link).await? else { continue };
        let names = prompt::names(tx, &placed.chat_id).await?;
        let name = |id: &str| names.get(id).map_or("已离开的人", String::as_str).to_owned();
        let checks = body.get("checks").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str);
        let checks: String = checks.enumerate().map(|(i, c)| format!("\n{}. {c}", i + 1)).collect();
        let (doer, reviewer, review) = (text(&body, "who"), text(&body, "reviewer"), link.role == "review");
        let mut lines = vec![format!("【{}】{}", if review { "要验收的任务" } else { "任务" }, text(&body, "title"))];
        let mut line = |label: &str, value: String| {
            if !value.is_empty() {
                lines.push(format!("{label}：{value}"));
            }
        };
        line("说明", text(&body, "note").into());
        line("要在这天前做完", text(&body, "due").into());
        line("做到这些才算完成", checks);
        if review {
            line("谁做的", name(doer));
            line("对方说的结果", text(&body, "result").into());
            line("改动在分支", runs::branch(tx, &placed.chat_id, doer).await?.unwrap_or_default());
            lines.push(format!(
                "请亲自检查，不要只听对方说，也不要替对方改。然后用 panel_write 写回：component {}，collection {collection}，id {}；\
                 通过就把 state 写成 done，passed 写做到了的那几条；没通过就把 state 写成 doing，reason 写清楚哪里不行、要怎么改。",
                placed.id, link.item_id
            ));
        } else {
            line("上次没通过，原因", text(&body, "reason").into());
            line("之前做到的", text(&body, "result").into());
            line("之前出的问题", text(&body, "trouble").into());
            // Somebody else began with it.
            for other in store::workers(tx, &placed.id, &link.item_id).await?.iter().filter(|b| *b != bot_id) {
                line(&format!("{}之前的改动在分支", name(other)), runs::branch(tx, &placed.chat_id, other).await?.unwrap_or_default());
            }
            lines.push(match reviewer {
                "" => "做完后用一两句话说明结果，任务会自动标成完成。".into(),
                reviewer => format!("做完后用一两句话说明结果，任务会自动交给{}验收，不用你改状态。", name(reviewer)),
            });
        }
        out += &lines.join("\n");
        out += "\n\n";
    }
    Ok(out)
}

// ---- a Bot is done

/// Did it give tasks to others in this answer?
pub async fn gives_away(tx: &mut Tx, run: &Run) -> Res<bool> {
    let replies: Vec<String> = runs::replies(tx, &run.id).await?.into_iter().map(|r| r.message_id).collect();
    Ok(run.state == "done" && !store::links_of_messages(tx, &replies).await?.is_empty())
}

/// The states follow. Returns the Bots whose turn it is now, with the message `last`. `passes_on`: others go on for it.
pub async fn ended(tx: &mut Tx, run: &Run, said: &str, last: &str, passes_on: bool) -> Res<Vec<String>> {
    let messages: Vec<String> = runs::dues_of_run(tx, &run.id).await?.into_iter().map(|d| d.message_id).collect();
    if run.yields {
        store::cut_links(tx, &run.bot_id, &messages).await?;
        return Ok(vec![]);
    }
    let (done, bot) = (run.state == "done", ("bot", run.bot_id.as_str()));
    let mut next: Vec<String> = Vec::new();
    // Those it gave to others in this answer.
    let replies: Vec<String> = runs::replies(tx, &run.id).await?.into_iter().map(|r| r.message_id).collect();
    for link in store::links_of_messages(tx, &replies).await? {
        if done {
            next.push(link.bot_id);
        } else {
            if let Some((placed, collection, _)) = of_link(tx, &link).await? {
                note(tx, &placed, &collection, &link.item_id, bot, json!({"state": "open"})).await?;
            }
            store::close_link(tx, &link).await?;
        }
    }
    store::move_links(tx, &replies, last).await?;

    for link in store::open_links(tx, &run.chat_id, &run.bot_id, &messages, &run.root_id).await? {
        let Some((placed, collection, body)) = of_link(tx, &link).await? else {
            store::close_link(tx, &link).await?;
            continue;
        };
        let (now_is, id) = (state(Some(&body)), link.item_id.as_str());
        if link.role == "review" {
            if done && !passes_on && now_is == "review" {
                note(tx, &placed, &collection, id, bot, json!({"trouble": "验收没有给出结论"})).await?;
                tell(tx, &run.requested_by, &placed, id, &body, "验收没有结论").await?;
            }
            if done && now_is == "doing" {
                next.extend(sent_back(tx, run, &placed, &collection, (id, &body), last).await?);
            }
            if done || now_is != "review" {
                store::close_link(tx, &link).await?;
            }
            continue;
        }
        if text(&body, "who") != run.bot_id || !matches!(now_is, "open" | "doing") {
            store::close_link(tx, &link).await?;
            continue;
        }
        if passes_on {
            continue;
        }
        if !done {
            // It can be tried again, or given to somebody else.
            let mut fields = json!({"run": run.id});
            if run.state == "stopped" {
                fields["state"] = json!("open");
            } else {
                fields["trouble"] = json!(prompt::why(&run.state, run.reason.as_deref().unwrap_or_default()));
            }
            note(tx, &placed, &collection, id, bot, fields).await?;
            continue;
        }
        let reviewer = text(&body, "reviewer");
        let result: String = said.chars().take(RESULT).collect();
        let mut fields = json!({"state": "review", "result": result, "run": run.id, "trouble": null});
        if reviewer.is_empty() {
            fields["state"] = json!("done");
            fields["done_at"] = json!(now());
        }
        note(tx, &placed, &collection, id, bot, fields).await?;
        store::close_link(tx, &link).await?;
        if chat::members_in(tx, &run.chat_id, Actor::Bot).await?.iter().any(|b| b == reviewer) {
            store::link_task(tx, (&run.chat_id, last), reviewer, &placed.id, id, "review").await?;
            next.push(reviewer.to_owned());
        } else if !reviewer.is_empty() {
            tell(tx, reviewer, &placed, id, &body, "待你验收").await?;
        }
    }
    next.retain(|b| *b != run.bot_id);
    Ok(next)
}
/// A Bot did not let it pass. Its reason goes to who made it, a few times; after that somebody has to look.
async fn sent_back(
    tx: &mut Tx,
    run: &Run,
    placed: &Placed,
    collection: &str,
    (id, body): (&str, &Fields),
    last: &str,
) -> Res<Option<String>> {
    let doer = text(body, "who");
    if !chat::members_in(tx, &run.chat_id, Actor::Bot).await?.iter().any(|b| b == doer) {
        return Ok(None);
    }
    if body.get("returns").and_then(Value::as_i64).unwrap_or(0) > MOST_RETURNS {
        note(
            tx,
            placed,
            collection,
            id,
            ("bot", &run.bot_id),
            json!({"state": "review", "trouble": format!("退回 {MOST_RETURNS} 次仍未通过")}),
        )
        .await?;
        let person = Some(text(body, "by")).filter(|p| !p.is_empty()).unwrap_or(&run.requested_by);
        tell(tx, person, placed, id, body, "多次未通过验收，请查看").await?;
        return Ok(None);
    }
    store::link_task(tx, (&run.chat_id, last), doer, &placed.id, id, "work").await?;
    Ok(Some(doer.to_owned()))
}
/// Another Bot goes on with what this one was given: with this message.
pub async fn pass_to(tx: &mut Tx, user: &identity::User, chat: &Chat, from: &str, to: &str, message_id: &str) -> Res<()> {
    for link in store::work_of(tx, &chat.id, from).await? {
        let Some((placed, collection, body)) = of_link(tx, &link).await? else { continue };
        if link.role == "review" {
            if text(&body, "reviewer") == from && state(Some(&body)) == "review" && text(&body, "who") != to {
                note(tx, &placed, &collection, &link.item_id, ("user", &user.id), json!({"reviewer": to})).await?;
                store::close_link(tx, &link).await?;
                store::link_task(tx, (&chat.id, message_id), to, &placed.id, &link.item_id, "review").await?;
            }
        } else if text(&body, "who") == from && matches!(state(Some(&body)), "open" | "doing") && text(&body, "reviewer") != to {
            note(tx, &placed, &collection, &link.item_id, ("user", &user.id), json!({"who": to, "state": "doing"})).await?;
            store::close_link(tx, &link).await?;
            store::link_task(tx, (&chat.id, message_id), to, &placed.id, &link.item_id, "work").await?;
        }
    }
    Ok(())
}
/// A message was taken back before the Bot began, or its work was called off.
pub async fn let_go(tx: &mut Tx, dues: &[runs::Due]) -> Res<()> {
    for due in dues {
        for link in store::links_of_message(tx, &due.message_id, &due.bot_id).await? {
            if let Some((placed, collection, body)) = of_link(tx, &link).await?
                && link.role == "work"
                && state(Some(&body)) == "doing"
                && text(&body, "who") == due.bot_id
            {
                note(tx, &placed, &collection, &link.item_id, ("bot", &due.bot_id), json!({"state": "open"})).await?;
            }
            store::close_link(tx, &link).await?;
        }
    }
    Ok(())
}

// ---- looking at one

/// Every time a Bot worked on it or checked it, the newest first.
pub async fn past(app: &App, user_id: &str, placement_id: &str, id: &str) -> Res<Vec<Value>> {
    let mut tx = Tx::begin(&app.db).await?;
    let placed = panel::placed(&mut tx, placement_id).await?;
    chat::open_for(&mut tx, user_id, &placed.chat_id).await?;
    let mut out = Vec::new();
    for link in store::links_of_item(&mut tx, placement_id, id).await? {
        let dues = runs::dues_of_message(&mut tx, &link.message_id).await?;
        for due in dues.iter().rev().filter(|d| d.bot_id == link.bot_id) {
            let run = match &due.run_id {
                Some(run) => runs::brief(&mut tx, run).await?,
                None => json!({"state": if due.dropped { "stopped" } else { "queued" }}),
            };
            out.push(json!({"message_id": link.message_id, "seq": due.seq, "bot_id": link.bot_id, "role": link.role, "run": run}));
        }
    }
    Ok(out)
}
