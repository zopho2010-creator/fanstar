//! What a run was told and allowed to do, for whoever wants to know afterwards.
use serde_json::{Value, json};

use crate::{
    bots, chat,
    collab::{memory, prompt},
    identity::{self, User},
    machines,
    platform::{App, Res, Tx, not_found},
    runs::{self, Run},
};

pub async fn of_run(app: &App, user: &User, run_id: &str) -> Res<Value> {
    let mut tx = Tx::begin(&app.db).await?;
    let run = runs::get_in(&mut tx, run_id).await?;
    chat::open_for(&mut tx, &user.id, &run.chat_id).await?;
    let first = runs::replies(&mut tx, run_id).await?.into_iter().next().ok_or_else(not_found)?;
    chat::readable(app, &user.id, &first.message_id).await?;
    let bot = bots::get(&mut tx, &run.bot_id).await?;
    // What was said before somebody joined stays unknown to them.
    let all = chat::pref_in(&mut tx, &user.id, &run.chat_id).await?.is_some_and(|p| p.hidden_before_seq == 0);
    told(&mut tx, &run, bot.owner_id == user.id, all).await
}
/// With everything in it, for administrators; the caller has asked who it is for.
pub async fn whole(app: &App, run_id: &str) -> Res<Value> {
    let mut tx = Tx::begin(&app.db).await?;
    let run = runs::get_in(&mut tx, run_id).await?;
    told(&mut tx, &run, true, true).await
}
async fn told(tx: &mut Tx, run: &Run, own: bool, all: bool) -> Res<Value> {
    let machine = match &run.machine_id {
        Some(id) => Some(machines::get_in(tx, id).await?),
        None => None,
    };
    let people = identity::names(tx, &[run.requested_by.clone(), run.decider_id.clone()]).await?;
    let spec = &run.spec;
    let mut inputs = runs::texts_given(tx, &run.id).await?;
    if !own {
        inputs.iter_mut().for_each(|text| *text = memory::without(&text.replace(&prompt::told_anew(&spec.role), "")));
    }
    Ok(json!({
        "requested_by": people.get(&run.requested_by),
        "decider": people.get(&run.decider_id),
        // Its persona and what it remembers are for its owner; the persona is also in a message when it changed.
        "role": if own { spec.role.as_str() } else { "" },
        "inputs": all.then_some(inputs),
        "machine": machine.as_ref().map(|m| m.name.as_str()),
        "harness": machine.as_ref().and_then(|m| m.harness(&spec.harness)).map_or(spec.harness.as_str(), |h| h.name.as_str()),
        "place": own.then_some(&spec.place),
        "branch": spec.worktree.as_ref().map(|w| &w.branch),
        "limits": {"commands": spec.limits.commands, "range": spec.limits.range.as_ref().map(|r| if own { json!(r) } else { json!([]) })},
        "usage": run.usage,
        "detail": run.detail,
    }))
}
