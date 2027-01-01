use fan_protocol::{Accepted, Report, RunState, ToHost};
use serde_json::{Value, json};

use crate::{
    bots,
    chat::{self, Actor, Chat},
    collab::{
        answer, assistant, groups, prompt,
        store::{self, Group},
        tasks, topics,
    },
    identity,
    models::{self, Usage},
    platform::{App, MINUTE, Res, Tx, not_found, now, push::Push},
    runs::{self, NewDue, Run, SlotChange},
};

use super::{
    dispatch::{advance, redo, renew},
    group_of, paused,
};

/// Who does a run and may say how it is: a computer, or a gateway for a Bot that needs none.
#[derive(Clone, Copy)]
pub enum Doer<'a> {
    Machine(&'a str),
    Gateway(&'a str),
}
impl Doer<'_> {
    pub fn does(self, run: &Run) -> bool {
        match self {
            Self::Machine(id) => run.machine_id.as_deref() == Some(id),
            Self::Gateway(worker) => run.machine_id.is_none() && run.worker.as_deref() == Some(worker),
        }
    }
}

/// Everything is stored before it is confirmed, so whatever gets lost comes again.
pub async fn report(app: &App, doer: Doer<'_>, report: Report) -> Res<ToHost> {
    let forget = || ToHost::Forget { run_id: report.run_id.clone() };
    let Some(seen) = runs::get(app, &report.run_id).await?.filter(|r| doer.does(r) && r.is_active()) else { return Ok(forget()) };
    let ends = !report.state.active();
    let mut tx = Tx::begin(&app.db).await?;
    if ends {
        tx.user(&seen.requested_by).await?;
    }
    tx.chat(&seen.chat_id).await?;
    let mut run = runs::get_in(&mut tx, &seen.id).await?;
    if !run.is_active() {
        return Ok(forget());
    }
    if report.ver <= run.ver && !ends {
        return Ok(ToHost::Got { run_id: run.id, ver: run.ver });
    }
    runs::set_parts(&mut tx, &run, &report.parts).await?;
    take_accepted(&mut tx, &run, &report.accepted).await?;
    if let Some(native) = report.native_id.as_deref().filter(|n| run.spec.native_id.as_deref() != Some(n)) {
        runs::set_native(&mut tx, &run.session_id, native).await?;
    }
    if let Some(inventory) = &report.inventory {
        // The commands are the same for every run: they are kept once, with the Bot.
        let mut inventory = inventory.clone();
        let commands = std::mem::take(&mut inventory.commands);
        if !commands.is_empty() && bots::get(&mut tx, &run.bot_id).await?.harness.as_ref() == Some(&run.spec.harness) {
            bots::set_commands(&mut tx, &run.bot_id, &commands).await?;
        }
        runs::set_inventory(&mut tx, &run.id, &inventory).await?;
    }
    if let Some(title) = &report.title {
        topics::named_by_model(&mut tx, &run.chat_id, title).await?;
    }
    let asks = report.state == RunState::Waiting && run.state != "waiting";
    run.enter(report.state);
    run.ver = report.ver;
    run.reason = None; // it speaks again
    run.usage = report.usage.clone();
    run.model = report.model.clone();
    if asks {
        let (chat, bot) = (chat::get(&mut tx, &run.chat_id).await?, bots::get(&mut tx, &run.bot_id).await?);
        let note = Push {
            kind: "ask",
            title: chat.heading().unwrap_or(&bot.name),
            text: &format!("{} 待确认", bot.name),
            open: format!("/chat/{}", chat.id),
            tag: format!("run:{}", run.id),
        };
        identity::tell(&mut tx, &run.decider_id, &note).await?;
    }
    if let Some(branch) = &report.branch {
        runs::set_slot(&mut tx, &run.chat_id, &run.bot_id, &SlotChange { branch: Some(branch.clone()), ..Default::default() }).await?;
    }
    if let Some(made) = &report.made {
        runs::add_made(&mut tx, &run, made).await?;
    }
    if let Some(shared) = &report.shared {
        let before = runs::slot(&mut tx, &run.chat_id, &run.bot_id).await?.shared;
        runs::set_slot(&mut tx, &run.chat_id, &run.bot_id, &SlotChange { shared: Some(shared.clone()), ..Default::default() }).await?;
        // Said once, not after every run.
        if let Some(trouble) = shared["trouble"].as_str().filter(|t| before.is_none_or(|b| b["trouble"] != **t)) {
            chat::add_event(&mut tx, &run.chat_id, "not_shared", &run.bot_id, &[], trouble).await?;
        }
    }
    if ends {
        run.reason = report.reason.clone();
        run.detail = report.detail.clone().map(|d| d.chars().take(4000).collect());
        runs::return_unread(&mut tx, &run).await?;
        settle(&mut tx, &run).await?;
        tx.commit().await?;
        return Ok(forget());
    }
    runs::set_state(&mut tx, &run).await?;
    tx.commit().await?;
    Ok(ToHost::Got { run_id: run.id, ver: report.ver })
}

/// The model was given these. What it says from there on answers them, in a message below them.
async fn take_accepted(tx: &mut Tx, run: &Run, accepted: &[Accepted]) -> Res<()> {
    let mut starts: Vec<i64> = runs::replies(tx, &run.id).await?.iter().map(|r| r.from_pos).collect();
    let dues = runs::dues_of_run(tx, &run.id).await?;
    for input in accepted {
        let Some(due) = dues.iter().find(|d| d.input_id() == input.id && !d.accepted) else { continue };
        runs::accept(tx, run, &due.message_id, due.turn).await?;
        if !starts.contains(&input.pos) {
            let (reply, _) = chat::post_as(tx, &run.chat_id, (Actor::Bot, &run.bot_id), &json!([]), None).await?;
            runs::add_reply(tx, &reply, &run.id, input.pos).await?;
            starts.push(input.pos);
        }
        let seen = Some(run.upto_seq.max(due.seq));
        let (seen_seq, room_seen_seq) = if run.spec.room { (None, seen) } else { (seen, None) };
        runs::set_slot(tx, &run.chat_id, &run.bot_id, &SlotChange { seen_seq, room_seen_seq, ..Default::default() }).await?;
    }
    Ok(())
}

/// Somebody else does it instead: over here, whatever the computer still says. The requester and the chat are locked by the caller.
pub async fn give_up(tx: &mut Tx, run: &Run, by: &str) -> Res<()> {
    let mut run = run.clone();
    runs::stopped_by(tx, &run, by).await?;
    run.enter(RunState::Stopped);
    run.reason = Some("transferred".into());
    run.yields = false;
    runs::return_unread(tx, &run).await?;
    settle(tx, &run).await
}

/// The program cannot be kept to looking, and nobody but the owner may do more.
const NO_ROOM: &str = "no_room";
/// It ends before it began: whoever asked is told why.
pub(super) async fn refuse(tx: &mut Tx, run_id: &str) -> Res<()> {
    let mut run = runs::get_in(tx, run_id).await?;
    run.enter(RunState::Failed);
    run.reason = Some(NO_ROOM.into());
    settle(tx, &run).await
}
/// A run is over, `run` says how. The requester and the chat are locked by the caller.
async fn settle(tx: &mut Tx, run: &Run) -> Res<()> {
    let done = run.state == "done";
    // Too much was said for one context: it goes on in a new one, unless that was new already.
    let overflows = run.state == "failed"
        && run.reason.as_deref() == Some("context_full")
        && !run.yields
        && runs::runs_in(tx, &run.session_id).await? > 1;
    runs::set_state(tx, run).await?;
    runs::close_steps(tx, run).await?;
    if let Some(api_id) = &run.api_id
        && runs::dues_of_run(tx, &run.id).await?.iter().any(|d| d.accepted)
    {
        let number = |name: &str| run.usage.as_ref().and_then(|u| u[name].as_i64());
        let (input, output, cached) = (number("input"), number("output"), number("cached"));
        let model = run.spec.model.as_deref().unwrap_or_default();
        models::used(
            tx,
            &Usage {
                run_id: &run.id,
                api_id,
                payer_id: &run.billed_to,
                asked_by: &run.requested_by,
                bot_id: &run.bot_id,
                model,
                input,
                output,
                cached,
            },
        )
        .await?;
    }
    let course = runs::course(tx, &run.id).await?;
    let replies = runs::replies(tx, &run.id).await?;
    let (mut said, mut last, mut letter) = (String::new(), None, None);
    for (i, reply) in replies.iter().enumerate() {
        let upto = replies.get(i + 1).map_or(i64::MAX, |next| next.from_pos);
        // The message is the answer. What was said on the way to it stays with the steps.
        let told = answer::told(course.iter().filter(|(pos, _)| (reply.from_pos..upto).contains(pos)).map(|(pos, body)| (*pos, body)));
        let text = told.answer.as_str();
        // A letter keeps saying whose it is.
        let written = chat::message_in(tx, &reply.message_id).await?.map(|m| m.parts).unwrap_or_default();
        let own = assistant::first(&written);
        letter = letter.or(own.clone());
        let mut parts: Vec<Value> = own.into_iter().collect();
        if !text.is_empty() {
            parts.push(json!({"kind": "text", "text": text}));
        }
        let sent = chat::sent_in(tx, &reply.message_id).await?;
        let silent = text.is_empty() && sent.is_empty();
        parts.extend(sent);
        if !done && i + 1 == replies.len() {
            parts.push(json!({"kind": "ended", "state": run.state, "reason": run.reason}));
        }
        chat::set_parts(tx, &run.chat_id, &reply.message_id, &Value::Array(parts)).await?;
        if !silent || last.is_none() {
            last = Some(reply.message_id.clone());
        }
        said = if i == 0 { text.to_owned() } else { format!("{said}\n\n{text}") };
    }
    // Unless it stopped only to make room, it does not go on by itself after anything but a good end. One that was told to stop was
    // halted then: who spoke to it since wants it to go on.
    if done || run.yields || !run.stop_requested {
        // What a member may not have it do is no reason to keep the others waiting.
        let halts = !done && !run.yields && run.reason.as_deref() != Some(NO_ROOM);
        runs::set_slot(tx, &run.chat_id, &run.bot_id, &paused(halts)).await?;
    } else if run.usage.as_ref().and_then(|u| u["used"].as_i64()).is_some() {
        runs::set_slot(tx, &run.chat_id, &run.bot_id, &SlotChange::default()).await?;
    }
    chat::mark_news(tx, &run.requested_by, &run.chat_id).await?;

    let (chat, bot) = (chat::get(tx, &run.chat_id).await?, bots::get(tx, &run.bot_id).await?);
    if !run.yields && run.state != "stopped" && !overflows {
        let line: String = said.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(120).collect();
        let mut text = if done { line } else { prompt::why(&run.state, run.reason.as_deref().unwrap_or_default()).to_owned() };
        let mut title = chat.heading().map_or(bot.name.clone(), |t| format!("{} · {t}", bot.name));
        // Of a letter it says whose it is, and when it could not be put in order the words themselves.
        if let Some(letter) = &letter {
            title = assistant::heading(letter);
            if !done {
                text = assistant::lines(letter);
            }
        }
        identity::tell(
            tx,
            &run.requested_by,
            &Push {
                kind: if done { "done" } else { "failed" },
                title: &title,
                text: &text,
                open: format!("/chat/{}", chat.id),
                tag: format!("run:{}", run.id),
            },
        )
        .await?;
    }
    if !overflows && let Some(last) = last {
        match group_of(tx, &chat).await? {
            Some(group) => pass_on(tx, &chat, &group, run, &said, &last).await?,
            None => drop(tasks::ended(tx, run, &said, &last, false).await?),
        }
    }
    if overflows {
        let (slot, session) = (runs::slot(tx, &chat.id, &run.bot_id).await?, runs::session(tx, &run.session_id).await?);
        let slot = if session.room { runs::in_room(tx, slot).await? } else { slot };
        if slot.session_id == session.id {
            if chat.kind == "direct" {
                chat::add_event(tx, &chat.id, "compacted", &run.bot_id, &[], "").await?;
            }
            renew(tx, &slot, &session).await?;
        }
        redo(tx, run, &run.requested_by).await?;
    }
    for bot_id in chat::members_in(tx, &chat.id, Actor::Bot).await? {
        advance(tx, &chat.id, &bot_id).await?;
    }
    Ok(())
}

/// The rules of a group: who goes on after this answer.
async fn pass_on(tx: &mut Tx, chat: &Chat, group: &Group, run: &Run, said: &str, message_id: &str) -> Res<()> {
    let bots = groups::bot_names(tx, &chat.id).await?;
    let coordinator = group.coordinator_id.as_deref();
    let mut to: Vec<String> = Vec::new();
    if run.state == "done" {
        to = prompt::called(said, &bots).into_iter().filter(|id| *id != run.bot_id).collect();
        // Called together with others, the coordinator decides alone, or the same would be done twice.
        if let Some(lead) = coordinator.filter(|c| to.iter().any(|t| t == c)) {
            to = vec![lead.to_owned()];
        }
    }
    // Tasks it gave away, or that go on to who checks them. A coordinator is not done while others work for it.
    let gives = coordinator == Some(&run.bot_id) && (!to.is_empty() || tasks::gives_away(tx, run).await?);
    for next in tasks::ended(tx, run, said, message_id, gives).await? {
        if !to.contains(&next) {
            to.push(next);
        }
    }
    let mut via = "relay";
    if to.is_empty() && !run.yields {
        let round = runs::dues_of_root(tx, &run.root_id).await?;
        let mut busy = false;
        for due in &round {
            busy |= match &due.run_id {
                None => true,
                Some(id) => *id != run.id && runs::get_in(tx, id).await?.is_active(),
            };
        }
        let sent_out = coordinator.filter(|c| *c != run.bot_id && round.iter().any(|d| d.from_bot.as_deref() == Some(c)));
        if let Some(lead) = sent_out.filter(|c| !busy && run.state != "stopped" && bots.iter().any(|(id, _)| id == c)) {
            (to, via) = (vec![lead.to_owned()], "summary");
        }
    }
    if to.is_empty() {
        return Ok(());
    }
    let seq = chat::message_in(tx, message_id).await?.ok_or_else(not_found)?.seq;
    let mut round = store::round(tx, &chat.id, &run.root_id, group.relay_limit).await?;
    let held_before = round.hops > round.allowed;
    for bot_id in &to {
        round.hops += 1;
        let slot = runs::slot(tx, &chat.id, bot_id).await?;
        let due = NewDue {
            message_id,
            seq,
            chat_id: &chat.id,
            bot_id,
            session_id: &slot.session_id,
            requested_by: &run.requested_by,
            root_id: &run.root_id,
            via,
            hop: round.hops,
            from_bot: Some(&run.bot_id),
            hurry: false,
        };
        runs::add_due(tx, &due).await?;
    }
    store::set_round(tx, &chat.id, &round).await?;
    if round.hops > round.allowed && !held_before {
        let title = chat.title.as_deref().unwrap_or_default();
        let note = Push {
            kind: "ask",
            title,
            text: "接力已达上限，已暂停",
            open: format!("/chat/{}", chat.id),
            tag: format!("round:{}", round.root_id),
        };
        identity::tell(tx, &run.requested_by, &note).await?;
    }
    Ok(())
}

// ---- when a computer comes back

/// How long a run takes is nobody's business, but silence for this long is worth a word. It is not stopped: the user decides.
pub const QUIET: i64 = 30 * MINUTE;
pub async fn remind(app: &App, before: i64) -> Res<()> {
    for run in runs::quiet(app, before).await? {
        let mut tx = Tx::begin(&app.db).await?;
        if runs::mark_stalled(&mut tx, &run, before).await? {
            let bot = bots::get(&mut tx, &run.bot_id).await?;
            let note = Push {
                kind: "ask",
                title: &bot.name,
                text: "已 30 分钟无进展，是否停止？",
                open: format!("/chat/{}", run.chat_id),
                tag: format!("run:{}", run.id),
            };
            identity::tell(&mut tx, &run.requested_by, &note).await?;
        }
        tx.commit().await?;
    }
    Ok(())
}

/// So long after the computer was gone, what was asked meanwhile is not begun by itself: it may not be wanted any more.
const LATE: i64 = 60 * MINUTE;
pub async fn ask_if_late(app: &App, bot_ids: &[String], away_since: Option<i64>) -> Res<()> {
    let before = now() - LATE;
    if away_since.is_none_or(|since| since >= before) {
        return Ok(()); // it was there meanwhile, or never before
    }
    for (chat_id, asked_by) in runs::kept(app, bot_ids, before).await? {
        let mut tx = Tx::begin(&app.db).await?;
        tx.user(&asked_by).await?;
        if !runs::make_late(&mut tx, bot_ids, before, &chat_id, &asked_by).await? {
            continue;
        }
        let title = match chat::get(&mut tx, &chat_id).await?.heading() {
            Some(title) => title.to_owned(),
            None => match chat::members_in(&mut tx, &chat_id, Actor::Bot).await?.first() {
                Some(bot) => bots::get(&mut tx, bot).await?.name,
                None => String::new(),
            },
        };
        chat::mark_news(&mut tx, &asked_by, &chat_id).await?;
        let note = Push {
            kind: "ask",
            title: &title,
            text: "电脑已恢复连接，是否继续处理之前的消息？",
            open: format!("/chat/{chat_id}"),
            tag: format!("late:{chat_id}"),
        };
        identity::tell(&mut tx, &asked_by, &note).await?;
        tx.commit().await?;
    }
    Ok(())
}

/// It lost its notes: nobody knows what became of the runs it had, and nothing is done twice.
pub async fn lose_forgotten(app: &App, machine_id: &str, journal_id: &str) -> Res<()> {
    for seen in runs::active_on(app, machine_id).await? {
        if seen.journal_id.as_deref() == Some(journal_id) {
            continue;
        }
        let mut tx = Tx::begin(&app.db).await?;
        tx.user(&seen.requested_by).await?;
        tx.chat(&seen.chat_id).await?;
        let mut run = runs::get_in(&mut tx, &seen.id).await?;
        if run.is_active() {
            run.enter(RunState::Unknown);
            run.reason = Some("host_restarted".into());
            settle(&mut tx, &run).await?;
            tx.commit().await?;
        }
    }
    Ok(())
}
/// The gateway that did these is gone. They end here and are not done again by themselves: something may have been written already.
pub async fn lose_left(app: &App) -> Res<()> {
    for seen in runs::left(app).await? {
        let mut tx = Tx::begin(&app.db).await?;
        tx.user(&seen.requested_by).await?;
        tx.chat(&seen.chat_id).await?;
        let mut run = runs::get_in(&mut tx, &seen.id).await?;
        if run.is_active() && runs::is_left(&mut tx, &run).await? {
            runs::return_unread(&mut tx, &run).await?;
            run.enter(RunState::Failed);
            run.reason = Some("gateway_restarted".into());
            settle(&mut tx, &run).await?;
            tx.commit().await?;
        }
    }
    Ok(())
}

/// Every Bot that could work and does not. Each on its own: one that fails does not hold up the others.
pub async fn go_on(app: &App) -> Res<()> {
    for (chat_id, bot_id) in runs::idle_with_work(app).await? {
        let step = async {
            let mut tx = Tx::begin(&app.db).await?;
            advance(&mut tx, &chat_id, &bot_id).await?;
            tx.commit().await
        };
        if let Err(err) = step.await {
            tracing::warn!("go_on skipped {chat_id}/{bot_id}: {} {}", err.code, err.message);
        }
    }
    Ok(())
}

/// When a user's online status flips, bump `rev` on chats where they have a waiting confirmation so clients update immediately.
pub async fn touch_waiting_decider(app: &App, user_id: &str) -> Res<()> {
    let chats = runs::waiting_chats_for_decider(app, user_id).await?;
    if chats.is_empty() {
        return Ok(());
    }
    let mut tx = Tx::begin(&app.db).await?;
    for chat_id in &chats {
        runs::touch_waiting_decider(&mut tx, chat_id, user_id).await?;
    }
    tx.commit().await
}
