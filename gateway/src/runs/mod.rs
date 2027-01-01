//! What Bots have to answer and are answering: contexts, waiting messages, runs and their output. Knows no rules of groups or
//! sharing; `collab` decides and calls these.
mod store;

use std::collections::{BTreeMap, HashSet};

use fan_protocol::{Answer, Input, Inventory, Part, Permission, Spec, ToHost};
use serde_json::Value;

use crate::platform::{App, Conn, DAY, Fail, Res, Tx, not_found, now, trace};

pub use store::{Due, Imported, MadeBranch, NewDue, NewRun, Reply, Run, Session, Slot, SlotChange, Turn};
pub use store::{last_told, weights};

// ---- a Bot in a chat, and its contexts

/// The state of a Bot in a chat; made together with a first, empty context.
pub async fn slot(tx: &mut Tx, chat_id: &str, bot_id: &str) -> Res<Slot> {
    if let Some(slot) = store::slot(tx, chat_id, bot_id).await? {
        return Ok(slot);
    }
    let session = store::add_session(tx, chat_id, bot_id, None, None, false).await?;
    store::add_slot(tx, chat_id, bot_id, &session).await?;
    store::slot(tx, chat_id, bot_id).await?.ok_or_else(not_found)
}
/// The same for those who may only look: the Bot has a conversation of its own with them.
pub async fn in_room(tx: &mut Tx, slot: Slot) -> Res<Slot> {
    let id = match &slot.room_session_id {
        Some(id) => id.clone(),
        None => {
            let id = store::add_session(tx, &slot.chat_id, &slot.bot_id, None, None, true).await?;
            store::use_session(tx, &slot.chat_id, &slot.bot_id, &id, true).await?;
            id
        }
    };
    Ok(Slot { room_session_id: Some(id.clone()), session_id: id, seen_seq: slot.room_seen_seq, room: true, ..slot })
}
/// That conversation is over; the next one begins with nothing.
pub async fn end_room(tx: &mut Tx, slot: &Slot) -> Res<()> {
    if slot.room_session_id.is_none() { Ok(()) } else { store::end_room(tx, &slot.chat_id, &slot.bot_id).await }
}
pub async fn said_in(tx: &mut Tx, session_id: &str, messages: &[String]) -> Res<Vec<String>> {
    store::said_in(tx, session_id, messages).await
}
pub async fn set_slot(tx: &mut Tx, chat_id: &str, bot_id: &str, change: &SlotChange) -> Res<()> {
    store::set_slot(tx, chat_id, bot_id, change).await
}
/// Answers in this chat that came to their end after this conversation last looked: until then their messages are empty.
pub async fn finished_since(tx: &mut Tx, chat_id: &str, session_id: &str, most: i64) -> Res<Vec<String>> {
    store::finished_since(tx, chat_id, session_id, most).await
}
/// All that goes on in the background on a computer now.
pub async fn set_behind(tx: &mut Tx, machine_id: &str, tasks: &[fan_protocol::Behind]) -> Res<()> {
    store::set_behind(tx, machine_id, tasks).await
}
/// Branches a run has made itself with Git, and all such on a computer with the chat they were made in.
pub async fn add_made(tx: &mut Tx, run: &Run, made: &fan_protocol::Made) -> Res<()> {
    store::add_made(tx, run, made).await
}
pub async fn made_on(tx: &mut Tx, machine_id: &str) -> Res<Vec<MadeBranch>> {
    store::made_on(tx, machine_id).await
}
/// The branch it has in this chat, if it works on one of its own.
pub async fn branch(tx: &mut Tx, chat_id: &str, bot_id: &str) -> Res<Option<String>> {
    store::branch(tx, chat_id, bot_id).await
}
/// What the Harness of a run really had.
pub async fn set_inventory(tx: &mut Tx, id: &str, inventory: &Inventory) -> Res<()> {
    store::set_inventory(tx, id, inventory).await
}
pub async fn inventory(app: &App, id: &str) -> Res<Option<Value>> {
    store::inventory(&app.db, id).await
}
/// The newest one of a Bot, from its work for this person.
pub async fn last_inventory(app: &App, bot_id: &str, requester: &str) -> Res<Option<Value>> {
    store::last_inventory(&app.db, bot_id, requester).await
}
/// How a run went, in a few words.
pub async fn brief(tx: &mut Tx, id: &str) -> Res<Value> {
    store::brief(tx, id).await
}
pub async fn session(tx: &mut Tx, id: &str) -> Res<Session> {
    store::session(tx, id).await?.ok_or_else(not_found)
}
/// The model starts from nothing again; the chat stays as it is. `carry_from`: what was said from there on is told to it.
pub async fn new_session(tx: &mut Tx, slot: &Slot, carry_from: Option<i64>) -> Res<String> {
    let id = store::add_session(tx, &slot.chat_id, &slot.bot_id, Some(&slot.session_id), carry_from, slot.room).await?;
    store::use_session(tx, &slot.chat_id, &slot.bot_id, &id, slot.room).await?;
    Ok(id)
}
pub async fn use_session(tx: &mut Tx, chat_id: &str, bot_id: &str, id: &str) -> Res<()> {
    session(tx, id).await.ok().filter(|s| s.chat_id == chat_id && s.bot_id == bot_id && !s.room).ok_or_else(not_found)?;
    store::use_session(tx, chat_id, bot_id, id, false).await
}
pub async fn fill_session(tx: &mut Tx, id: &str, spec: &Spec, place: &Value, machine_id: Option<&str>) -> Res<()> {
    store::fill_session(tx, id, spec, place, machine_id).await
}
/// Notes that a conversation knows the sidebar up to this version, and returns up to which it knew it before.
pub async fn told_of_panel(tx: &mut Tx, session_id: &str, upto: i64) -> Res<i64> {
    store::told_of_panel(tx, session_id, upto).await
}
pub async fn folded(tx: &mut Tx, session_id: &str) -> Res<()> {
    store::folded(tx, session_id).await
}
pub async fn still_there(tx: &mut Tx, session_id: &str, asked: &[String]) -> Res<Vec<String>> {
    store::still_there(tx, session_id, asked).await
}
pub async fn told_role(tx: &mut Tx, session_id: &str, role: &str) -> Res<Option<String>> {
    store::told_role(tx, session_id, role).await
}
pub async fn begun(tx: &mut Tx, session_id: &str) -> Res<(Option<i64>, bool)> {
    store::begun(tx, session_id).await
}
pub async fn fill(tx: &mut Tx, session_id: &str) -> Res<Option<(i64, i64)>> {
    store::fill(tx, session_id).await
}
/// It is another amount now than at the end of the last run.
pub async fn set_fill(tx: &mut Tx, session_id: &str, used: Option<i64>, size: Option<i64>) -> Res<()> {
    store::set_fill(tx, session_id, used, size).await
}
pub async fn window(tx: &mut Tx, owner_id: &str, harness: Option<&str>, model: &str) -> Res<Option<i64>> {
    store::window(tx, owner_id, harness, model).await
}
pub async fn window_here(tx: &mut Tx, chat_id: &str, bot_id: &str) -> Res<Option<i64>> {
    store::window_here(tx, chat_id, bot_id).await
}
/// The context this one took the place of.
pub async fn previous(tx: &mut Tx, session_id: &str) -> Res<Option<String>> {
    store::previous(tx, session_id).await
}
pub async fn forget_choices(tx: &mut Tx, chat_id: &str, bot_id: &str) -> Res<()> {
    store::forget_choices(tx, chat_id, bot_id).await
}
pub async fn runs_in(tx: &mut Tx, session_id: &str) -> Res<i64> {
    store::runs_in(tx, session_id).await
}
pub async fn edited(tx: &mut Tx, session_id: &str) -> Res<Vec<String>> {
    store::edited(tx, session_id).await
}
pub async fn texts_given(tx: &mut Tx, run_id: &str) -> Res<Vec<String>> {
    store::texts_given(tx, run_id).await
}
pub async fn is_used(tx: &mut Tx, session_id: &str) -> Res<bool> {
    store::is_used(tx, session_id).await
}
pub async fn sessions(app: &App, chat_id: &str, bot_id: &str) -> Res<Vec<Value>> {
    store::sessions(&app.db, chat_id, bot_id).await
}
/// A conversation that was begun elsewhere becomes this context, which nobody has used yet.
pub async fn import(tx: &mut Tx, session_id: &str, from: &Imported<'_>) -> Res<()> {
    store::import(tx, session_id, from).await
}
/// What a context brings along from another Harness, until the model has read it.
pub async fn carry(tx: &mut Tx, session_id: &str) -> Res<Option<String>> {
    store::carry(tx, session_id).await
}
pub async fn set_carry(tx: &mut Tx, session_id: &str, carry: &str) -> Res<()> {
    store::set_carry(tx, session_id, carry).await
}
/// The conversations of a Harness on a computer that belong to a chat.
pub async fn natives(app: &App, machine_id: &str, harness: &str) -> Res<HashSet<String>> {
    Ok(store::natives(&app.db, machine_id, harness).await?.into_iter().collect())
}
pub async fn by_native(tx: &mut Tx, machine_id: &str, harness: &str, native_id: &str) -> Res<Option<Session>> {
    store::by_native(tx, machine_id, harness, native_id).await
}
/// Whether a context of this chat was ever about this folder, given with its branch.
pub async fn worked_in(tx: &mut Tx, chat_id: &str, bot_id: &str, place: &Value) -> Res<bool> {
    store::worked_in(tx, chat_id, bot_id, place).await
}
/// How often Bots have answered in this chat.
pub async fn answered(app: &App, chat_id: &str) -> Res<i64> {
    store::answered(&app.db, chat_id).await
}
pub async fn ever_used(app: &App, bot_id: &str) -> Res<bool> {
    store::ever_used(&app.db, bot_id).await
}

// ---- messages a Bot has to answer

pub async fn add_due(tx: &mut Tx, due: &NewDue<'_>) -> Res<()> {
    store::add_due(tx, due).await
}
pub async fn waiting(tx: &mut Tx, chat_id: &str, bot_id: &str) -> Res<Vec<Due>> {
    store::waiting(tx, chat_id, bot_id).await
}
pub async fn dues_of_message(tx: &mut Tx, message_id: &str) -> Res<Vec<Due>> {
    store::dues_of_message(tx, message_id).await
}
pub async fn dues_of_run(tx: &mut Tx, run_id: &str) -> Res<Vec<Due>> {
    store::dues_of_run(tx, run_id).await
}
pub async fn dues_of_root(tx: &mut Tx, root_id: &str) -> Res<Vec<Due>> {
    store::dues_of_root(tx, root_id).await
}
/// Nobody works on these any more.
pub async fn drop_dues(tx: &mut Tx, dues: &[Due]) -> Res<()> {
    for due in dues {
        store::drop_due(tx, due).await?;
    }
    Ok(())
}
pub async fn hurry(tx: &mut Tx, due: &Due) -> Res<()> {
    store::hurry(tx, due).await
}
pub async fn kept(app: &App, bot_ids: &[String], before: i64) -> Res<Vec<(String, String)>> {
    store::kept(&app.db, bot_ids, before).await
}
pub async fn make_late(tx: &mut Tx, bot_ids: &[String], before: i64, chat_id: &str, user_id: &str) -> Res<bool> {
    store::make_late(tx, bot_ids, before, chat_id, user_id).await
}
pub async fn late(tx: &mut Tx, chat_id: &str, user_id: &str) -> Res<Vec<Due>> {
    store::late(tx, chat_id, user_id).await
}
pub async fn not_late(tx: &mut Tx, due: &Due) -> Res<()> {
    store::not_late(tx, due).await
}
pub async fn move_dues(tx: &mut Tx, chat_id: &str, bot_id: &str, session_id: &str) -> Res<()> {
    store::move_dues(tx, chat_id, bot_id, session_id).await
}
/// Chats in which a Bot could go on working: something waits, nothing runs and it was not halted.
pub async fn idle_with_work(app: &App) -> Res<Vec<(String, String)>> {
    store::idle_with_work(&app.db).await
}

// ---- runs

pub async fn get(app: &App, id: &str) -> Res<Option<Run>> {
    store::run(&app.db, id).await
}
pub async fn get_in(tx: &mut Tx, id: &str) -> Res<Run> {
    store::run(&mut **tx, id).await?.ok_or_else(not_found)
}
pub async fn active(tx: &mut Tx, chat_id: &str, bot_id: &str) -> Res<Option<Run>> {
    store::active(tx, chat_id, bot_id).await
}
pub async fn any_active(tx: &mut Tx, chat_id: &str) -> Res<bool> {
    store::any_active(tx, chat_id).await
}
/// The computer a conversation is on, and what is being done in it right now.
pub async fn at_work(app: &App, session_id: &str) -> Res<(Option<String>, Option<Run>)> {
    store::at_work(&app.db, session_id).await
}
pub async fn active_on(app: &App, machine_id: &str) -> Res<Vec<Run>> {
    store::active_on(&app.db, machine_id).await
}
pub async fn active_of_bot(app: &App, bot_id: &str) -> Res<Vec<Run>> {
    store::active_of_bot(&app.db, bot_id).await
}
/// How runs that began since then ended, or that they go on: `{state, reason, count}`.
pub async fn outcomes(app: &App, from: i64) -> Res<Vec<Value>> {
    store::outcomes(&app.db, from).await
}

/// Begin: these messages belong to the run from now on, and its first reply is this message.
pub async fn start(tx: &mut Tx, new: &NewRun<'_>, dues: &[(Due, Input)], reply_id: &str) -> Res<String> {
    // Often it starts long after the request that asked for it, when the one before it is done.
    let trace = dues.last().and_then(|(due, _)| due.trace.clone()).or_else(trace::current);
    let id = store::add_run(tx, new, trace.as_deref()).await?;
    tracing::info!(run = id, trace, "run begins");
    for (due, input) in dues {
        store::assign(tx, due, &id, new.root_id, input).await?;
    }
    store::add_reply(tx, reply_id, &id, 0).await?;
    match new.machine_id {
        Some(machine) => tx.tell("machine", machine),
        None => tx.tell("work", "api"),
    }
    Ok(id)
}
/// Whether a run has written into this message.
pub async fn is_reply(tx: &mut Tx, message_id: &str) -> Res<bool> {
    store::is_reply(tx, message_id).await
}
/// A message joins a run that is under way.
pub async fn join(tx: &mut Tx, run: &Run, due: &Due, input: &Input) -> Res<()> {
    store::assign(tx, due, &run.id, &due.root_id, input).await?;
    want(tx, run).await
}
async fn want(tx: &mut Tx, run: &Run) -> Res<()> {
    store::want(tx, run).await?;
    match &run.machine_id {
        Some(machine) => tx.tell("machine", machine),
        None => tx.tell("run", &run.id),
    }
    Ok(())
}
/// `yields`: only to make room for another message, so the Bot goes on afterwards. Else what waits stays until somebody speaks to it
/// or lets it go on, which may be before it has come to its halt.
pub async fn stop(tx: &mut Tx, run: &Run, by: Option<&str>, yields: bool) -> Res<()> {
    store::stop(tx, run, by, yields).await?;
    if !yields {
        store::set_slot(tx, &run.chat_id, &run.bot_id, &SlotChange { paused: Some(true), ..Default::default() }).await?;
    }
    want(tx, run).await
}
/// The owner chose another permission while it works.
pub async fn permit(tx: &mut Tx, run: &Run, permission: Permission) -> Res<()> {
    store::permit(tx, run, permission).await?;
    want(tx, run).await
}
/// Who ended it, without telling its computer.
pub async fn stopped_by(tx: &mut Tx, run: &Run, by: &str) -> Res<()> {
    store::stop(tx, run, Some(by), false).await
}
pub async fn waiting_chats_for_decider(app: &App, user_id: &str) -> Res<Vec<String>> {
    store::waiting_chats_for_decider(&app.db, user_id).await
}
pub async fn touch_waiting_decider(tx: &mut Tx, chat_id: &str, user_id: &str) -> Res<()> {
    store::touch_waiting_decider(tx, chat_id, user_id).await
}
pub async fn waiting_in(conn: &mut Conn, chat_id: &str) -> Res<Vec<Run>> {
    store::waiting_in(conn, chat_id).await
}
pub async fn ask_title(tx: &mut Tx, run_id: &str) -> Res<Option<String>> {
    store::ask_title(tx, run_id).await
}
/// The first answer counts, whichever device or gateway it comes from.
pub async fn answer(tx: &mut Tx, run: &Run, pos: i64, answer: &Answer, by: &str) -> Res<()> {
    if !store::ask_is_open(tx, run, pos).await? || !store::add_answer(tx, run, pos, answer, by).await? {
        return Err(Fail::new(409, "answered", "已处理"));
    }
    want(tx, run).await
}

pub async fn set_parts(tx: &mut Tx, run: &Run, parts: &[Part]) -> Res<()> {
    store::set_parts(tx, run, parts).await
}
pub async fn accept(tx: &mut Tx, run: &Run, message_id: &str, turn: i64) -> Res<()> {
    store::accept(tx, run, message_id, turn).await
}
pub async fn add_reply(tx: &mut Tx, message_id: &str, run_id: &str, from_pos: i64) -> Res<()> {
    store::add_reply(tx, message_id, run_id, from_pos).await
}
pub async fn replies(tx: &mut Tx, run_id: &str) -> Res<Vec<Reply>> {
    store::replies(tx, run_id).await
}
/// What the Bot said, piece by piece, and of everything else only what it was.
pub async fn course(tx: &mut Tx, run_id: &str) -> Res<Vec<(i64, Value)>> {
    store::course(tx, run_id).await
}
pub async fn quiet(app: &App, before: i64) -> Res<Vec<Run>> {
    store::quiet(&app.db, before).await
}
pub async fn mark_stalled(tx: &mut Tx, run: &Run, before: i64) -> Res<bool> {
    store::mark_stalled(tx, run, before).await
}
pub async fn set_state(tx: &mut Tx, run: &Run) -> Res<()> {
    if !run.is_active() {
        tracing::info!(run = run.id, trace = run.trace, state = run.state, reason = run.reason, "run is over");
    }
    store::set_state(tx, run).await
}
/// The computer never gave these to the model: they wait again.
pub async fn return_unread(tx: &mut Tx, run: &Run) -> Res<()> {
    store::return_unread(tx, run).await
}
pub async fn set_native(tx: &mut Tx, session_id: &str, native_id: &str) -> Res<()> {
    store::set_native(tx, session_id, native_id).await
}

// ---- for the gateway that does it itself

/// How long a gateway that says nothing keeps its runs.
const LEASE: i64 = 20_000;
/// A run that needs no computer and that nobody has taken yet. From now on only this worker reports about it.
pub async fn claim(app: &App, worker: &str) -> Res<Option<Run>> {
    store::claim(&app.db, worker, now() + LEASE).await
}
pub async fn renew(app: &App, worker: &str, ids: &[String]) -> Res<()> {
    store::renew(&app.db, worker, ids, now() + LEASE).await
}
/// Runs whose gateway is gone.
pub async fn left(app: &App) -> Res<Vec<Run>> {
    store::left(&app.db, now()).await
}
pub async fn is_left(tx: &mut Tx, run: &Run) -> Res<bool> {
    Ok(store::left(&mut **tx, now()).await?.iter().any(|r| r.id == run.id))
}
/// Whatever ended a run: none of its steps goes on and none of its questions waits any more.
pub async fn close_steps(tx: &mut Tx, run: &Run) -> Res<()> {
    store::close_steps(tx, run).await
}
/// What was said in this conversation before, with the older part summed up.
pub async fn history(app: &App, run: &Run) -> Res<(Option<String>, Vec<Turn>)> {
    store::history(&app.db, run).await
}
pub async fn sum_up(app: &App, session_id: &str, summary: &str, upto: &str) -> Res<()> {
    store::sum_up(&app.db, session_id, summary, upto).await
}
pub async fn inputs(app: &App, run: &Run) -> Res<Vec<Input>> {
    Ok(store::inputs_and_answers(&app.db, &run.id).await?.0)
}

// ---- for the computer

/// How every active run of this computer should be. `known` says which version of it the computer has been sent already.
pub async fn orders(app: &App, machine_id: &str, known: &BTreeMap<String, i64>) -> Res<Vec<(i64, ToHost)>> {
    let mut out = Vec::new();
    for run in active_on(app, machine_id).await? {
        if known.get(&run.id) == Some(&run.wanted) {
            continue;
        }
        let (inputs, answers) = store::inputs_and_answers(&app.db, &run.id).await?;
        let order = ToHost::Run {
            run_id: run.id,
            spec: Box::new(run.spec.0),
            inputs,
            answers,
            stop: run.stop_requested,
            secrets: Default::default(),
            api: None,
            trace: run.trace,
        };
        out.push((run.wanted, order));
    }
    Ok(out)
}
pub async fn machine_works_on(app: &App, machine_id: &str, message_id: &str) -> Res<bool> {
    store::machine_works_on(&app.db, machine_id, message_id).await
}

// ---- for the page

pub struct News {
    pub slots: Vec<Value>,
    pub runs: Vec<Value>,
    pub parts: Vec<Value>,
    pub dues: Vec<Value>,
}

/// Runs that are active or belong to the messages from `from_seq` on, and everything else that changed after `since`.
pub async fn news(conn: &mut Conn, chat_id: &str, since: i64, from_seq: i64) -> Res<News> {
    Ok(News {
        slots: store::slots_news(&mut *conn, chat_id, since).await?,
        runs: store::runs_news(&mut *conn, chat_id, since, from_seq).await?,
        parts: store::parts_news(&mut *conn, chat_id, since, from_seq).await?,
        dues: store::dues_news(&mut *conn, chat_id, since, from_seq).await?,
    })
}
/// The same for a page of earlier messages.
pub async fn of_messages(conn: &mut Conn, chat_id: &str, from_seq: i64, before_seq: i64) -> Res<News> {
    Ok(News {
        slots: vec![],
        runs: store::runs_between(&mut *conn, chat_id, from_seq, before_seq).await?,
        parts: store::parts_between(&mut *conn, chat_id, from_seq, before_seq).await?,
        dues: store::dues_between(&mut *conn, chat_id, from_seq, before_seq).await?,
    })
}
pub async fn of_reply(tx: &mut Tx, message_id: &str) -> Res<Option<String>> {
    store::of_reply(tx, message_id).await
}

// ---- for administrators; whoever calls these has asked who it is for

/// A run as pages get it, with all it did.
pub async fn shown(app: &App, run: &Run) -> Res<(Value, Vec<Value>)> {
    let found = store::shown_run(&app.db, &run.chat_id, &run.id).await?.ok_or_else(not_found)?;
    Ok((found, store::shown_parts(&app.db, &run.chat_id, &run.id).await?))
}
pub async fn load(app: &App) -> Res<(i64, i64)> {
    store::load(&app.db).await
}
pub async fn failed_since(app: &App, from: i64) -> Res<i64> {
    store::failed_since(&app.db, from).await
}
pub async fn listed(app: &App, states: &[&str], user_id: Option<&str>, before: &str, most: i64) -> Res<Vec<Value>> {
    store::listed(&app.db, states, user_id, before, most).await
}
pub async fn per_user(app: &App) -> Res<Vec<(String, i64, i64)>> {
    store::per_user(&app.db).await
}
/// How many worked at once, at most, in each of `n` equal stretches from `from` until now.
pub async fn at_once(app: &App, from: i64, n: usize) -> Res<Vec<i64>> {
    Ok(most_at_once(&store::spans(&app.db, from).await?, from, now(), n))
}
fn most_at_once(spans: &[(i64, Option<i64>)], from: i64, until: i64, n: usize) -> Vec<i64> {
    let step = ((until - from) / n as i64).max(1);
    let mut edges: Vec<(i64, i64)> = spans.iter().flat_map(|(a, b)| [(*a, 1), (b.unwrap_or(i64::MAX), -1)]).collect();
    edges.sort_unstable(); // an end comes before a beginning at the same moment
    let (mut edges, mut now) = (edges.into_iter().peekable(), 0);
    (0..n as i64)
        .map(|k| {
            let end = if k + 1 == n as i64 { until + 1 } else { from + (k + 1) * step };
            let mut most = now;
            while let Some((at, by)) = edges.next_if(|(at, _)| *at < end) {
                now += by;
                // What was over before the first stretch does not count.
                most = if at < from { now } else { most.max(now) };
            }
            most
        })
        .collect()
}

/// One piece of output with everything in it: the page gets steps without their output.
pub async fn part(app: &App, run_id: &str, pos: i64) -> Res<Value> {
    store::part(&app.db, run_id, pos).await?.ok_or_else(not_found)
}
pub async fn last_heard(tx: &mut Tx, session_id: &str) -> Res<Option<Due>> {
    store::last_heard(tx, session_id).await
}
pub async fn picture(app: &App, run_id: &str, pos: i64, n: i32) -> Res<Option<(Option<String>, Option<Value>)>> {
    store::picture(&app.db, run_id, pos, n).await
}
/// So long a computer keeps what its steps looked at.
const PICTURES_KEPT: i64 = 30 * DAY;
pub async fn pictures_on(app: &App, machine_id: &str) -> Res<Vec<String>> {
    store::pictures_on(&app.db, machine_id, now() - PICTURES_KEPT).await
}
/// Did an unlimited run of this Bot name this file in this chat? Then everyone in the chat may look at it.
/// The files the steps of a run opened that used this skill of the computer; `None` when it used none of this name.
pub async fn paths_of_skill(app: &App, run_id: &str, name: &str) -> Res<Option<Vec<String>>> {
    store::paths_of_skill(&app.db, run_id, name).await
}
pub async fn named_file(app: &App, chat_id: &str, bot_id: &str, path: &str) -> Res<bool> {
    store::named_file(&app.db, chat_id, bot_id, path).await
}
/// Nobody is left who could read this chat: what was done in it goes, that something was done stays.
pub async fn erase(tx: &mut Tx, chat_id: &str) -> Res<()> {
    store::erase(tx, chat_id).await
}

#[cfg(test)]
mod tests {
    use super::most_at_once;

    #[test]
    fn counts_the_most_at_once_in_each_stretch() {
        let spans = [(-5, Some(5)), (2, Some(12)), (3, Some(4)), (12, Some(13)), (25, None)];
        assert_eq!(most_at_once(&spans, 0, 40, 4), [3, 1, 1, 1]);
        assert_eq!(most_at_once(&[], 0, 40, 4), [0; 4]);
    }
}
