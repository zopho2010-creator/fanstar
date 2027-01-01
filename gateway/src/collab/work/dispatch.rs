use std::collections::BTreeSet;

use fan_protocol::{Answer, Harness, Input, Kit, Limits, PROTOCOL, Permission, Place, Range, Spec};
use serde_json::{Value, json};

use crate::{
    bots::{self, Bot},
    chat::{self, Actor, Chat},
    collab::{
        apis::{self, Chosen, Means},
        assistant, contents, library as desk, memory,
        prompt::{self, Held},
        store, tasks,
    },
    identity::User,
    library, machines,
    platform::{App, Fail, Res, Tx, not_found},
    runs::{self, Due, NewDue, NewRun, Run, Session, Slot, SlotChange},
};

use super::{
    BATCH_CHARS, group_of, paused,
    place::{place_of, shared_of, worktree_of},
    settle,
};

// ---- starting

/// Go on with what waits for this Bot, if it can. Calling it too often does no harm. The chat is locked by the caller.
pub async fn advance(tx: &mut Tx, chat_id: &str, bot_id: &str) -> Res<()> {
    tx.chat(chat_id).await?;
    let slot = runs::slot(tx, chat_id, bot_id).await?;
    if slot.paused {
        return Ok(());
    }
    if let Some(run) = runs::active(tx, chat_id, bot_id).await? {
        return overhear(tx, &run).await;
    }
    let mut waiting = runs::waiting(tx, chat_id, bot_id).await?;
    waiting.retain(|d| !d.late);
    if waiting.is_empty() {
        return Ok(());
    }
    let bot = bots::get(tx, bot_id).await?;
    let Means { machine, right, harness, share, off } = apis::means(tx, Chosen::of(&bot)).await?;
    let there = machine.as_ref().is_none_or(|m| m.online && m.journal_id.is_some() && m.protocol == Some(PROTOCOL as i64));
    let Some(harness) = harness.filter(|_| there && off.is_none() && !bot.archived) else { return Ok(()) };
    let machine_id = machine.as_ref().map(|m| m.id.as_str());
    let chat = chat::get(tx, chat_id).await?;
    let group = group_of(tx, &chat).await?;
    let batch = batch(tx, waiting, &bot).await?;
    let Some(last) = batch.last() else { return Ok(()) };
    let (requester, root) = (last.requested_by.clone(), last.root_id.clone());

    // What a friend said is put in order in the folder of that friend, not in one of the owner.
    let letter = if last.is_letter() { assistant::order(tx, &bot, last).await? } else { None };
    if last.is_letter() && letter.is_none() {
        return runs::drop_dues(tx, &batch).await; // never as if the owner had said it
    }
    let asker = letter.as_ref().map_or(&requester, |l| &l.friend).clone();
    let place = match &letter {
        Some(l) => Place::Own(format!("bots/{}/shared/{}", bot.id, l.friend)),
        None => place_of(&chat, &bot, &slot, &requester),
    };
    let worktree = worktree_of(tx, &chat, group.as_ref(), &bot, &slot, &place).await?;
    if may_ask(tx, &chat, bot_id, &requester).await.is_err() {
        return Ok(());
    }
    let talk = chat.guest_until.is_some() || letter.is_some();
    let limits = |whose: &str| {
        let lent = share.as_ref().map(|s| s.limits(&place));
        bots::limits_for(&bot, whose, group.is_some() && slot.for_members, lent, &place)
    };
    let held = limits(&bot.owner_id).commands; // for its owner it could run commands
    let limits = limits(&asker);
    // Somebody else in a group, whom its owner does not let do everything: it only looks, and the computer keeps it in a room.
    let guest = group.is_some() && machine_id.is_some() && !slot.for_members && asker != bot.owner_id;
    let room = guest && harness.rooms;
    let limits = match limits.range {
        Some(range) if room => Limits { range: Some(Range { write: vec![], read: range.write }), ..limits },
        range => Limits { range, ..limits },
    };
    let held = (held && !limits.commands).then_some(if room { Held::Room } else { Held::Commands });
    let slot = if room { runs::in_room(tx, slot).await? } else { slot };
    // A conversation of a Harness lives in one folder of one computer with one account. Elsewhere it begins anew.
    let mut at = json!({"place": place, "worktree": worktree});
    if let (Some(_), Some(right)) = (machine_id, &right) {
        at["api"] = json!(right.api.id); // a Harness cannot go on elsewhere with what one API has signed
    }
    if let Some(account) = bot.account.as_deref().filter(|_| machine_id.is_some()) {
        at["account"] = json!(account); // switching accounts cannot resume the old account's session
    }
    let mut session = runs::session(tx, &slot.session_id).await?;
    let elsewhere = session.machine_id.as_deref().is_some_and(|m| Some(m) != machine_id)
        || session.harness.as_ref().is_some_and(|h| *h != harness.id)
        || session.place.as_ref().is_some_and(|p| *p != at);
    let background = last.is_background();
    let full = !elsewhere && !background && letter.is_none() && is_full(tx, &slot, &bot, &session, harness.shortens).await?;
    if full && group.is_none() {
        chat::add_event(tx, chat_id, "compacted", bot_id, &[], "").await?;
    }
    if letter.is_some() {
        // Nothing else is known to it, and what comes after it begins anew from this card.
        let id = runs::new_session(tx, &slot, Some(last.seq)).await?;
        runs::move_dues(tx, chat_id, bot_id, &id).await?;
        session = runs::session(tx, &id).await?;
    } else if elsewhere || full {
        session = renew(tx, &slot, &session).await?;
    }
    let slot = Slot { session_id: session.id.clone(), ..slot };
    // Chosen in this chat, else the Bot's own setting; never something the Harness does not offer.
    let offered = |id: &Option<String>, all: &[fan_protocol::Choice]| id.clone().filter(|id| all.iter().any(|c| c.id == *id));
    let model = offered(&slot.model, &harness.models).or(offered(&bot.model, &harness.models));
    let effort = offered(&slot.effort, &harness.efforts).or(offered(&bot.effort, &harness.efforts));
    if right.is_some() && model.is_none() {
        return Ok(()); // the one it used is gone: the page says so
    }
    let permission = if talk { offered_by(&harness, Permission::Read) } else { permission_in(&slot, &bot, &harness)? };
    let shared = if room { None } else { shared_of(&chat, group.as_ref(), &bot, &slot, &place) };
    let role = match &letter {
        Some(l) => l.role.clone(),
        None => prompt::role(tx, &chat, group.as_ref(), &bot, &requester, shared.as_ref(), held).await?,
    };
    let mut kit = match &bot.pack_id {
        Some(id) if !talk => {
            let pack = library::pack(tx, &bot.owner_id, id).await?;
            library::kit_of(tx, &bot.owner_id, &pack).await?
        }
        _ => Kit::default(),
    };
    if bot.lent && !limits.commands {
        kit.servers.clear(); // they are programs that would start on the computer of somebody else
    }
    let spec = Spec {
        chat_id: chat_id.into(),
        bot_id: bot_id.into(),
        session_id: session.id.clone(),
        native_id: session.native_id.clone(),
        harness: harness.id.clone(),
        api: right.as_ref().filter(|_| machine.is_some()).map(|r| format!("{}:{}", r.api.id, r.api.keyed_at)),
        model: model.or(harness.model.clone()),
        effort: effort.or(harness.effort.clone()),
        permission,
        role,
        place,
        limits,
        worktree,
        shared,
        kit,
        account: bot.account.clone(),
        talk,
        room,
        alone: group.is_none(),
        context_limit: if harness.shortens { chosen_limit(tx, &slot, &bot).await? } else { None },
    };
    // It would open every file without asking, and nothing keeps it in.
    let refused = guest && !kept_in(&harness);
    let reply = match last.is_letter() {
        true => Some(assistant::card_for(tx, chat_id, &bot, last).await?),
        false => None,
    };
    let mut upto = batch.iter().map(|d| d.seq).max().unwrap_or(0);
    let (dues, memories) = if let Some(letter) = letter {
        (batch.into_iter().map(|due| (due, letter.input.clone())).collect(), vec![])
    } else if background || refused {
        let heard = |due: Due| (Input { id: due.input_id(), text: String::new(), files: vec![], command: false, background: true }, due);
        (batch.into_iter().map(heard).map(|(input, due)| (due, input)).collect(), vec![])
    } else {
        // In a group also what was said after that: it may have changed what is to be done.
        if group.is_some() {
            upto = chat.last_seq;
        }
        let turn = prompt::Turn::Begins { role: &spec.role, upto };
        let mut dues = prompt::inputs(tx, &chat, group.as_ref(), &bot, &slot, batch, turn).await?;
        let memories = memory::bring(tx, &chat, &bot, &requester, &session.id, &mut dues, None).await?;
        (dues, memories)
    };
    let reply = match reply {
        Some(card) => card,
        None => chat::post_as(tx, chat_id, (Actor::Bot, bot_id), &json!([]), None).await?.0,
    };
    let new = NewRun {
        chat_id,
        bot_id,
        session_id: &session.id,
        machine_id,
        journal_id: machine.as_ref().and_then(|m| m.journal_id.as_deref()),
        api_id: right.as_ref().map(|r| r.api.id.as_str()),
        requested_by: &requester,
        // Alone with a Bot one decides oneself; in a group it is always about the owner's computer.
        decider_id: if group.is_some() { &bot.owner_id } else { &requester },
        billed_to: &bot.owner_id,
        root_id: &root,
        upto_seq: upto,
        spec: &spec,
    };
    let run_id = runs::start(tx, &new, &dues, &reply).await?;
    if refused {
        return Box::pin(settle::refuse(tx, &run_id)).await;
    }
    crate::memory::used(tx, chat_id, &run_id, &memories).await?;
    runs::fill_session(tx, &session.id, &spec, &at, machine_id).await
}

/// What comes closest to it and is not more, as far as the Harness has that.
fn offered_by(harness: &Harness, wanted: Permission) -> Permission {
    let permission = desk::permission(wanted, &harness.permissions);
    if harness.permissions.contains(&permission) { permission } else { harness.permissions.first().copied().unwrap_or(Permission::Ask) }
}
/// Chosen in this chat, else the Bot's own.
fn permission_in(slot: &Slot, bot: &Bot, harness: &Harness) -> Res<Permission> {
    Ok(offered_by(harness, bots::permission(slot.permission.as_deref().unwrap_or(&bot.permission))?))
}
/// The owner chose another permission: it holds for what the Bot is doing here just now, too.
pub async fn permit(tx: &mut Tx, chat_id: &str, bot_id: &str) -> Res<()> {
    tx.chat(chat_id).await?;
    let Some(run) = runs::active(tx, chat_id, bot_id).await? else { return Ok(()) };
    if run.stop_requested || run.spec.talk {
        return Ok(()); // it only talks, whatever is chosen
    }
    let bot = bots::get(tx, bot_id).await?;
    let Means { harness, .. } = apis::means(tx, Chosen::of(&bot)).await?;
    let Some(harness) = harness.filter(|h| h.id == run.spec.harness) else { return Ok(()) };
    let permission = permission_in(&runs::slot(tx, chat_id, bot_id).await?, &bot, &harness)?;
    if permission == run.spec.permission { Ok(()) } else { runs::permit(tx, &run, permission).await }
}

/// Its context is as full as was chosen, or the Harness did not make room by itself. One that `shortens` is left to do it, unless
/// it was told the size already and did not keep to it: an old version may not know the setting.
async fn is_full(tx: &mut Tx, slot: &Slot, bot: &Bot, session: &Session, shortens: bool) -> Res<bool> {
    let Some((used, _)) = runs::fill(tx, &session.id).await? else { return Ok(false) };
    if !shortens {
        return Ok(room(tx, slot, bot).await?.is_some_and(|most| used >= most));
    }
    let told = runs::last_told(tx, &session.id).await?.and_then(|(spec, _)| spec["context_limit"].as_i64());
    let most = window(tx, slot, bot).await?.map(|size| size / 100 * i64::from(FULLEST));
    Ok(most.into_iter().chain(told.map(|limit| limit + limit / 2)).any(|most| used >= most))
}
async fn window(tx: &mut Tx, slot: &Slot, bot: &Bot) -> Res<Option<i64>> {
    let size = match slot.model.as_deref().or(bot.model.as_deref()) {
        Some(model) => runs::window(tx, &bot.owner_id, bot.harness.as_deref(), model).await?,
        None => runs::window_here(tx, &slot.chat_id, &slot.bot_id).await?,
    };
    Ok(size.filter(|size| *size > 0))
}
/// At what size it is to be made shorter, if anybody chose that. Zero is as full as can be.
async fn chosen_limit(tx: &mut Tx, slot: &Slot, bot: &Bot) -> Res<Option<i64>> {
    let limit = slot.context_limit.or(bot.context_limit);
    let part = match slot.compact_at.or(bot.compact_at).or((limit == Some(0)).then_some(FULLEST)) {
        Some(at) => window(tx, slot, bot).await?.map(|size| size / 100 * i64::from(at)),
        None => None,
    };
    Ok(part.into_iter().chain(limit.filter(|most| *most > 0)).min())
}
/// How much may be in the context of a Bot here before it is made shorter, as far as is known.
pub async fn room(tx: &mut Tx, slot: &Slot, bot: &Bot) -> Res<Option<i64>> {
    let most = window(tx, slot, bot).await?.map(|size| size / 100 * i64::from(FULLEST));
    Ok(most.into_iter().chain(chosen_limit(tx, slot, bot).await?).min())
}
/// In percent. More, and the next answer might not fit.
const FULLEST: i16 = 95;
/// Less than this and the instructions alone would fill it.
const LEAST_CONTEXT: i64 = 50_000;
pub fn check_context_limit(most: Option<i64>, at: Option<i16>) -> Res<()> {
    if most.is_some_and(|n| n != 0 && !(LEAST_CONTEXT..=1_000_000_000).contains(&n)) {
        return Err(Fail::new(422, "invalid", format!("自动压缩的数值不能小于 {}K", LEAST_CONTEXT / 1000)));
    }
    if at.is_some_and(|at| !(50..=FULLEST).contains(&at)) {
        return Err(Fail::new(422, "invalid", format!("自动压缩需在 50% 到 {FULLEST}% 之间")));
    }
    Ok(())
}
/// A new context that goes on from this one: what was said is told to it. Nobody has to notice, so the chat says nothing.
pub(super) async fn renew(tx: &mut Tx, slot: &Slot, session: &Session) -> Res<Session> {
    let from = session.carry_from.or(runs::begun(tx, &session.id).await?.0);
    let carried = runs::carry(tx, &session.id).await?;
    let id = runs::new_session(tx, slot, from).await?;
    if let Some(text) = &carried {
        runs::set_carry(tx, &id, text).await?;
    }
    if !slot.room {
        runs::move_dues(tx, &slot.chat_id, &slot.bot_id, &id).await?;
    }
    runs::session(tx, &id).await
}

/// The earliest message that may be worked on, with those after it that belong to the same person and round.
/// A command stands alone: a Harness only knows one that is all it hears. So does what the Harness says by itself, and a letter.
async fn batch(tx: &mut Tx, waiting: Vec<Due>, bot: &Bot) -> Res<Vec<Due>> {
    let roots: Vec<String> = waiting.iter().map(|d| d.root_id.clone()).collect();
    let rounds = store::rounds(tx, &roots).await?;
    let mut out: Vec<Due> = Vec::new();
    let mut size = 0;
    let mut commanded = false;
    for due in waiting.into_iter().filter(|d| rounds.get(&d.root_id).is_none_or(|r| d.hop <= r.allowed)) {
        size += chat::message_in(tx, &due.message_id).await?.map_or(0, |m| m.parts.to_string().len() / 2);
        let command = due.is_background() || due.is_letter() || prompt::is_command(tx, &due, bot).await?;
        if !out.is_empty() && (command || commanded) {
            break;
        }
        commanded = command;
        if let Some(last) = out.last() {
            let together = due.requested_by == last.requested_by
                && due.hurry == last.hurry
                && ((due.via == "user" && last.via == "user") || due.root_id == last.root_id);
            if !together || size > BATCH_CHARS {
                break;
            }
        }
        out.push(due);
    }
    out.sort_by_key(|d| (d.seq, d.turn));
    Ok(out)
}

/// It can be closed in, or asks before every file. Without either only its owner, and whom they let do as much, may use it in a group.
fn kept_in(harness: &Harness) -> bool {
    harness.rooms || harness.ranges
}
/// In this group it does nothing for this person. The page says so as well (`shutTo`).
async fn shut_to(tx: &mut Tx, chat: &Chat, bot_id: &str, user_id: &str) -> Res<bool> {
    let bot = bots::get(tx, bot_id).await?;
    if bot.owner_id == user_id || runs::slot(tx, &chat.id, bot_id).await?.for_members {
        return Ok(false);
    }
    let Means { machine, harness, .. } = apis::means(tx, Chosen::of(&bot)).await?;
    Ok(machine.is_some() && harness.is_some_and(|h| !kept_in(&h)))
}

/// Who answers a message somebody wrote in this chat. Among people a Bot only speaks when it is called or quoted;
/// alone with Bots one need not call anybody.
pub async fn targets(tx: &mut Tx, chat: &Chat, by: &str, mentions: &[String], reply_to: Option<&str>) -> Res<Vec<String>> {
    let bots = chat::members_in(tx, &chat.id, Actor::Bot).await?;
    if chat.kind == "direct" {
        return Ok(bots);
    }
    if mentions.iter().any(|m| m == "bots") {
        let mut all = Vec::new();
        for id in bots {
            // Called by its name it says why it does nothing; among all of them it is not meant.
            if mentions.contains(&id) || !shut_to(tx, chat, &id, by).await? {
                all.push(id);
            }
        }
        return Ok(all);
    }
    let called: Vec<String> = bots.iter().filter(|b| mentions.contains(b)).cloned().collect();
    if !called.is_empty() || !mentions.is_empty() {
        return Ok(called); // only people were called: no Bot answers
    }
    if let Some(id) = reply_to
        && let Some(quoted) = chat::message_in(tx, id).await?.filter(|m| m.chat_id == chat.id)
        && let Some(bot) = quoted.sender_id.filter(|id| bots.contains(id))
    {
        return Ok(vec![bot]);
    }
    if chat::members_in(tx, &chat.id, Actor::User).await?.len() > 1 {
        return Ok(vec![]);
    }
    let coordinator = group_of(tx, chat).await?.and_then(|g| g.coordinator_id).filter(|id| bots.contains(id));
    Ok(coordinator.or(bots.into_iter().next()).into_iter().collect())
}

pub struct Said<'a> {
    pub message_id: &'a str,
    pub seq: i64,
    pub by: &'a str,
    /// Do not wait until the Bot is done with what it is doing.
    pub now: bool,
}

/// Hand a person's messages to these Bots, which read all of them before they begin. It ends every halt: somebody spoke.
pub async fn deliver(tx: &mut Tx, chat: &Chat, all: &[Said<'_>], bots: &[String]) -> Res<()> {
    if bots.is_empty() || all.is_empty() {
        return Ok(());
    }
    if let Some(group) = group_of(tx, chat).await? {
        for said in all {
            store::round(tx, &chat.id, said.message_id, group.relay_limit).await?;
        }
    }
    for bot_id in bots {
        let slot = runs::slot(tx, &chat.id, bot_id).await?;
        for said in all {
            let due = NewDue {
                message_id: said.message_id,
                seq: said.seq,
                chat_id: &chat.id,
                bot_id,
                session_id: &slot.session_id,
                requested_by: said.by,
                root_id: said.message_id,
                via: "user",
                hop: 0,
                from_bot: None,
                hurry: false,
            };
            runs::add_due(tx, &due).await?;
        }
        runs::set_slot(tx, &chat.id, bot_id, &paused(false)).await?;
        for said in all.iter().filter(|s| s.now) {
            hurry(tx, chat, said.message_id, bot_id).await?;
        }
        advance(tx, &chat.id, bot_id).await?;
    }
    Ok(())
}

/// Something a Bot left running in this context has ended, and it speaks by itself. That becomes an answer of its own, on behalf of
/// whoever asked last, with everything that holds for the others: it can ask, and be stopped.
pub async fn aloud(app: &App, session_id: &str) -> Res<()> {
    let over = || Fail::new(409, "over", "这段对话已经结束");
    let mut tx = Tx::begin(&app.db).await?;
    let session = runs::session(&mut tx, session_id).await?;
    let (chat_id, bot_id) = (session.chat_id.as_str(), session.bot_id.as_str());
    tx.chat(chat_id).await?;
    let slot = runs::slot(&mut tx, chat_id, bot_id).await?;
    let last = runs::last_heard(&mut tx, session_id).await?.ok_or_else(over)?;
    let current = [Some(&slot.session_id), slot.room_session_id.as_ref()].into_iter().flatten().any(|id| id == session_id);
    if !current || !chat::members_in(&mut tx, chat_id, Actor::Bot).await?.iter().any(|id| id == bot_id) {
        return Err(over());
    }
    let waiting = runs::waiting(&mut tx, chat_id, bot_id).await?;
    if waiting.iter().any(Due::is_background) {
        return Ok(());
    }
    let due = NewDue {
        message_id: &last.message_id,
        seq: last.seq,
        chat_id,
        bot_id,
        session_id,
        requested_by: &last.requested_by,
        root_id: &last.root_id,
        via: "background",
        hop: last.hop,
        from_bot: last.from_bot.as_deref(),
        hurry: true,
    };
    runs::add_due(&mut tx, &due).await?;
    if waiting.is_empty() {
        runs::set_slot(&mut tx, chat_id, bot_id, &paused(false)).await?;
    }
    advance(&mut tx, chat_id, bot_id).await?;
    tx.commit().await
}

/// The Harness has made a context shorter between two answers. `used` is what it says is left, which is often less than there is.
pub async fn shortened(app: &App, session_id: &str, used: Option<i64>, size: Option<i64>) -> Res<()> {
    let mut tx = Tx::begin(&app.db).await?;
    let session = runs::session(&mut tx, session_id).await?;
    tx.chat(&session.chat_id).await?;
    let chat = chat::get(&mut tx, &session.chat_id).await?;
    let before = runs::fill(&mut tx, session_id).await?.map(|(before, _)| before);
    // Told twice, because the answer got lost.
    if used.is_some() && before == used {
        return Ok(());
    }
    runs::set_fill(&mut tx, session_id, used, size).await?;
    runs::folded(&mut tx, session_id).await?;
    let mut line = None;
    if chat.kind == "direct" && runs::slot(&mut tx, &chat.id, &session.bot_id).await?.session_id == session_id {
        line = Some(chat::add_line(&mut tx, &chat.id, made_shorter(&session.bot_id, before, used)).await?);
    }
    tx.commit().await?;
    let (app, id) = (app.clone(), session_id.to_owned());
    tokio::spawn(async move {
        match (contents::read_again(&app, &id).await, line) {
            (Ok(now), Some(line)) => {
                let part = made_shorter(&session.bot_id, before, Some(now.used));
                if let Err(why) = corrected(&app, &chat.id, &line, part).await {
                    tracing::debug!("the line was not corrected: {}", why.code);
                }
            }
            (Err(why), _) => tracing::debug!("how much is left is not known better: {}", why.code),
            _ => {}
        }
    });
    Ok(())
}
/// The line in the chat, with how much there was before and after where that is known.
fn made_shorter(bot_id: &str, before: Option<i64>, after: Option<i64>) -> Value {
    let mut part = json!({"kind": "event", "event": "compacted", "by": bot_id, "who": [], "text": ""});
    if let (Some(before), Some(after)) = (before, after)
        && (1..before).contains(&after)
    {
        (part["before"], part["after"]) = (json!(before), json!(after));
    }
    part
}
async fn corrected(app: &App, chat_id: &str, line: &str, part: Value) -> Res<()> {
    let mut tx = Tx::begin(&app.db).await?;
    chat::set_parts(&mut tx, chat_id, line, &json!([part])).await?;
    tx.commit().await
}

/// What goes on in the background on a computer after the answers.
pub async fn behind(app: &App, machine_id: &str, tasks: &[fan_protocol::Behind]) -> Res<()> {
    let mut tx = Tx::begin(&app.db).await?;
    runs::set_behind(&mut tx, machine_id, tasks).await?;
    tx.commit().await
}

/// A waiting message is to be heard at once: it joins the run where the Harness can do that, else the run makes room for it.
async fn hurry(tx: &mut Tx, chat: &Chat, message_id: &str, bot_id: &str) -> Res<()> {
    let waiting = runs::waiting(tx, &chat.id, bot_id).await?;
    let Some(due) = waiting.into_iter().find(|d| d.message_id == message_id) else { return Ok(()) };
    let Some(run) = runs::active(tx, &chat.id, bot_id).await? else {
        return runs::set_slot(tx, &chat.id, bot_id, &paused(false)).await;
    };
    // A letter is put in order for itself; what its owner says comes after it.
    if run.spec.talk && chat.guest_until.is_none() {
        return Ok(());
    }
    if !join(tx, chat, &run, &due).await? {
        runs::hurry(tx, &due).await?;
        runs::stop(tx, &run, None, true).await?;
    }
    Ok(())
}
/// Tell it to a Bot that is at work, if its Harness listens then and it is the same work for the same person.
async fn join(tx: &mut Tx, chat: &Chat, run: &Run, due: &Due) -> Res<bool> {
    let steers = match &run.machine_id {
        Some(id) => machines::get_in(tx, id).await?.harness(&run.spec.harness).is_some_and(|h| h.steer),
        None => false,
    };
    let bot = bots::get(tx, &run.bot_id).await?;
    if !steers
        || prompt::is_command(tx, due, &bot).await?
        || run.stop_requested
        || run.requested_by != due.requested_by
        || (run.session_id != due.session_id && !run.spec.room)
    {
        return Ok(false);
    }
    let group = group_of(tx, chat).await?;
    let slot = runs::slot(tx, &chat.id, &bot.id).await?;
    let mut dues = prompt::inputs(tx, chat, group.as_ref(), &bot, &slot, vec![due.clone()], prompt::Turn::Joins(run)).await?;
    let memories = memory::bring(tx, chat, &bot, &run.requested_by, &run.session_id, &mut dues, Some(&run.id)).await?;
    for (due, input) in dues {
        runs::join(tx, run, &due, &input).await?;
    }
    crate::memory::used(tx, &chat.id, &run.id, &memories).await?;
    Ok(true)
}
/// Another Bot called this one while it works in the same round: it learns of it now, and not when it has gone on with what no longer
/// holds. Where that cannot be, it waits. A task is work of its own and waits too.
async fn overhear(tx: &mut Tx, run: &Run) -> Res<()> {
    let mut called = runs::waiting(tx, &run.chat_id, &run.bot_id).await?;
    called.retain(|d| d.via == "relay" && d.root_id == run.root_id && !d.late);
    if called.is_empty() {
        return Ok(());
    }
    let chat = chat::get(tx, &run.chat_id).await?;
    let rounds = store::rounds(tx, std::slice::from_ref(&run.root_id)).await?;
    for due in called.into_iter().filter(|d| rounds.get(&d.root_id).is_none_or(|r| d.hop <= r.allowed)) {
        if tasks::told(tx, &due.message_id, &run.bot_id).await?.is_empty() {
            join(tx, &chat, run, &due).await?;
        }
    }
    Ok(())
}

// ---- what people do to runs

async fn open(tx: &mut Tx, user: &User, chat_id: &str) -> Res<Chat> {
    let chat = chat::open_for(tx, &user.id, chat_id).await?;
    tx.chat(chat_id).await?;
    Ok(chat)
}

/// Everyone in the chat may stop a Bot, ask again and let it go on.
async fn open_run(app: &App, tx: &mut Tx, user: &User, run_id: &str) -> Res<(Chat, Run)> {
    let chat_id = runs::get(app, run_id).await?.ok_or_else(not_found)?.chat_id;
    let chat = open(tx, user, &chat_id).await?;
    Ok((chat, runs::get_in(tx, run_id).await?))
}

pub async fn stop(app: &App, user: &User, run_id: &str) -> Res<()> {
    let mut tx = Tx::begin(&app.db).await?;
    let (_, run) = open_run(app, &mut tx, user, run_id).await?;
    if run.is_active() {
        runs::stop(&mut tx, &run, Some(&user.id), false).await?;
    }
    tx.commit().await
}

pub async fn answer(app: &App, user: &User, run_id: &str, pos: i64, answer: &Answer) -> Res<()> {
    let mut tx = Tx::begin(&app.db).await?;
    let (_, run) = open_run(app, &mut tx, user, run_id).await?;
    if run.decider_id != user.id {
        return Err(Fail::new(403, "not_yours", "仅 Bot 的主人可确认"));
    }
    runs::answer(&mut tx, &run, pos, answer, &user.id).await?;
    tx.commit().await
}

/// Do the same once more. The old answer stays. What it may touch follows the one who asks now.
pub async fn again(app: &App, user: &User, run_id: &str) -> Res<()> {
    let mut tx = Tx::begin(&app.db).await?;
    let (chat, run) = open_run(app, &mut tx, user, run_id).await?;
    if run.is_active() {
        return Err(Fail::new(409, "busy", "该 Bot 正在工作"));
    }
    if runs::dues_of_run(&mut tx, run_id).await?.iter().all(Due::is_background) {
        return Err(Fail::new(409, "over", "后台任务的说明无法重新生成"));
    }
    may_ask(&mut tx, &chat, &run.bot_id, &user.id).await?;
    redo(&mut tx, &run, &user.id).await?;
    advance(&mut tx, &chat.id, &run.bot_id).await?;
    tx.commit().await
}
/// Everything this run had to answer waits again, before what waits already.
pub(super) async fn redo(tx: &mut Tx, run: &Run, by: &str) -> Res<()> {
    let slot = runs::slot(tx, &run.chat_id, &run.bot_id).await?;
    for due in runs::dues_of_run(tx, &run.id).await? {
        if due.is_background() || chat::message_in(tx, &due.message_id).await?.is_none_or(|m| m.recalled) {
            continue; // what is over cannot be heard again
        }
        let new = NewDue {
            message_id: &due.message_id,
            seq: due.seq,
            chat_id: &run.chat_id,
            bot_id: &run.bot_id,
            session_id: &slot.session_id,
            requested_by: by,
            root_id: &due.root_id,
            via: &due.via,
            hop: due.hop,
            from_bot: due.from_bot.as_deref(),
            hurry: true,
        };
        runs::add_due(tx, &new).await?;
    }
    runs::set_slot(tx, &run.chat_id, &run.bot_id, &paused(false)).await
}

/// May this person make this Bot work in this chat?
pub async fn may_ask(tx: &mut Tx, chat: &Chat, bot_id: &str, user_id: &str) -> Res<()> {
    let bot = bots::get(tx, bot_id).await?;
    if chat.kind == "direct" { assistant::may_use(tx, chat, &bot, user_id).await } else { Ok(()) }
}

/// After it was stopped or failed: go on with what waits.
pub async fn go_on_in(app: &App, user: &User, chat_id: &str, bot_id: &str) -> Res<()> {
    let mut tx = Tx::begin(&app.db).await?;
    open(&mut tx, user, chat_id).await?;
    runs::slot(&mut tx, chat_id, bot_id).await?;
    runs::set_slot(&mut tx, chat_id, bot_id, &paused(false)).await?;
    advance(&mut tx, chat_id, bot_id).await?;
    tx.commit().await
}

/// What somebody asked while the computer was away for long: it is done after all, or not any more. Only they decide.
pub async fn decide_late(app: &App, user: &User, chat_id: &str, go_on: bool) -> Res<()> {
    let mut tx = Tx::begin(&app.db).await?;
    open(&mut tx, user, chat_id).await?;
    let late = runs::late(&mut tx, chat_id, &user.id).await?;
    if go_on {
        for due in &late {
            runs::not_late(&mut tx, due).await?;
        }
        for bot_id in late.iter().map(|d| d.bot_id.as_str()).collect::<BTreeSet<_>>() {
            runs::set_slot(&mut tx, chat_id, bot_id, &paused(false)).await?;
            advance(&mut tx, chat_id, bot_id).await?;
        }
    } else {
        runs::drop_dues(&mut tx, &late).await?;
        tasks::let_go(&mut tx, &late).await?;
    }
    tx.commit().await
}

/// A waiting message is to be heard now.
pub async fn say_now(app: &App, user: &User, message_id: &str) -> Res<()> {
    let message = chat::readable(app, &user.id, message_id).await?;
    if message.sender_id.as_deref() != Some(&user.id) {
        return Err(not_found());
    }
    let mut tx = Tx::begin(&app.db).await?;
    let chat = open(&mut tx, user, &message.chat_id).await?;
    for due in runs::dues_of_message(&mut tx, message_id).await?.into_iter().filter(|d| d.run_id.is_none()) {
        hurry(&mut tx, &chat, message_id, &due.bot_id).await?;
        advance(&mut tx, &chat.id, &due.bot_id).await?;
    }
    tx.commit().await
}

// ---- contexts

pub async fn open_idle(tx: &mut Tx, user: &User, chat_id: &str, bot_id: &str) -> Res<(Chat, Slot)> {
    let chat = open(tx, user, chat_id).await?;
    let bot = bots::get(tx, bot_id).await?;
    if chat.kind == "group" && chat.owner_id.as_deref() != Some(&user.id) && bot.owner_id != user.id {
        return Err(Fail::new(403, "owner_only", "仅群主和该 Bot 的主人可执行此操作"));
    }
    if !chat::members_in(tx, chat_id, Actor::Bot).await?.iter().any(|id| id == bot_id) {
        return Err(not_found());
    }
    if runs::active(tx, chat_id, bot_id).await?.is_some() || runs::waiting(tx, chat_id, bot_id).await?.iter().any(|d| !d.late) {
        return Err(Fail::new(409, "busy", "该 Bot 正在工作，请等待完成或先停止"));
    }
    let slot = runs::slot(tx, chat_id, bot_id).await?;
    Ok((chat, slot))
}

/// The model forgets, the chat stays. It needs no computer: the next message simply begins a new context.
pub async fn clear(app: &App, user: &User, chat_id: &str, bot_id: &str) -> Res<String> {
    let mut tx = Tx::begin(&app.db).await?;
    let (_, slot) = open_idle(&mut tx, user, chat_id, bot_id).await?;
    runs::end_room(&mut tx, &slot).await?;
    let id = if runs::is_used(&mut tx, &slot.session_id).await? { runs::new_session(&mut tx, &slot, None).await? } else { slot.session_id };
    tx.commit().await?;
    Ok(id)
}
/// Only what was said stays in its context; the details of what it did go. Taken back like `clear`.
pub async fn compact(app: &App, user: &User, chat_id: &str, bot_id: &str) -> Res<String> {
    let mut tx = Tx::begin(&app.db).await?;
    let (chat, slot) = open_idle(&mut tx, user, chat_id, bot_id).await?;
    if !runs::is_used(&mut tx, &slot.session_id).await? {
        return Err(Fail::new(409, "empty", "该 Bot 的上下文为空"));
    }
    let session = runs::session(&mut tx, &slot.session_id).await?;
    let id = renew(&mut tx, &slot, &session).await?.id;
    if chat.kind == "direct" {
        chat::add_event(&mut tx, chat_id, "compacted", &user.id, &[], "").await?;
    }
    tx.commit().await?;
    Ok(id)
}
/// Go back to an earlier context; also the undo of `clear`.
pub async fn use_session(app: &App, user: &User, chat_id: &str, bot_id: &str, session_id: &str) -> Res<()> {
    let mut tx = Tx::begin(&app.db).await?;
    let (chat, slot) = open_idle(&mut tx, user, chat_id, bot_id).await?;
    let session = runs::session(&mut tx, session_id).await?;
    if session.chat_id != chat_id || session.bot_id != bot_id {
        return Err(not_found());
    }
    let now = runs::session(&mut tx, &slot.session_id).await?;
    if chat.kind == "direct" && now.carry_from.is_some() && runs::previous(&mut tx, &now.id).await?.as_deref() == Some(session_id) {
        chat::add_event(&mut tx, chat_id, "compact_undone", &user.id, &[], "").await?;
    }
    enter(&mut tx, user, &session).await?;
    tx.commit().await
}
/// With the folder it is about: anywhere else it could not be continued.
pub async fn enter(tx: &mut Tx, user: &User, session: &Session) -> Res<()> {
    let (chat_id, bot_id) = (&session.chat_id, &session.bot_id);
    runs::use_session(tx, chat_id, bot_id, &session.id).await?;
    let Some(place) = &session.place else { return Ok(()) };
    let (chat, bot, slot) = (chat::get(tx, chat_id).await?, bots::get(tx, bot_id).await?, runs::slot(tx, chat_id, bot_id).await?);
    if bot.owner_id == user.id && json!(place_of(&chat, &bot, &slot, &user.id)) != place["place"] {
        let directory = (place["place"]["kind"] == "directory").then(|| place["place"]["path"].as_str().map(str::to_owned)).flatten();
        runs::set_slot(tx, chat_id, bot_id, &SlotChange { directory: Some(directory), ..Default::default() }).await?;
    }
    Ok(())
}
pub async fn sessions(app: &App, user: &User, chat_id: &str, bot_id: &str) -> Res<Vec<Value>> {
    chat::pref(app, &user.id, chat_id).await?.ok_or_else(not_found)?;
    let mut rows = runs::sessions(app, chat_id, bot_id).await?;
    let ids: Vec<String> = rows.iter().filter_map(|r| r["message_id"].as_str()).map(str::to_owned).collect();
    let lines = chat::first_lines(app, &ids).await?;
    for row in &mut rows {
        if let Some(line) = lines.get(row["message_id"].as_str().unwrap_or_default()) {
            row["title"] = json!(line);
        }
    }
    Ok(rows)
}

// ---- ending

/// Drop what waits for a Bot in a chat and stop what it does; with `person`, only what that one asked for.
pub async fn halt(tx: &mut Tx, chat_id: &str, bot_id: &str, person: Option<&str>) -> Res<()> {
    let theirs = |by: &str| person.is_none_or(|p| p == by);
    let waiting: Vec<Due> = runs::waiting(tx, chat_id, bot_id).await?.into_iter().filter(|d| theirs(&d.requested_by)).collect();
    runs::drop_dues(tx, &waiting).await?;
    tasks::let_go(tx, &waiting).await?;
    if let Some(run) = runs::active(tx, chat_id, bot_id).await?.filter(|r| theirs(&r.requested_by)) {
        runs::stop(tx, &run, None, false).await?;
    }
    Ok(())
}
/// Somebody left the group: what they asked for and nobody began is void.
pub async fn drop_requests(tx: &mut Tx, chat_id: &str, user_id: &str) -> Res<()> {
    for bot_id in chat::members_in(tx, chat_id, Actor::Bot).await? {
        let waiting: Vec<Due> = runs::waiting(tx, chat_id, &bot_id).await?.into_iter().filter(|d| d.requested_by == user_id).collect();
        runs::drop_dues(tx, &waiting).await?;
        tasks::let_go(tx, &waiting).await?;
    }
    Ok(())
}
