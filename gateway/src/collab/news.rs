//! What a page is shown, scope by scope: everything that changed after the version it has.
use std::sync::Arc;

use serde_json::{Value, json};

use crate::{
    bots,
    chat::{self, Actor},
    collab::{
        apis::{self, Chosen, Means},
        store,
    },
    identity, library, machines, memory, models, panel,
    platform::{
        App, Res,
        db::{Conn, Scope, Snapshot, heads},
        push,
        share::Piece,
    },
    runs::{self, News},
    social,
};

/// The user's own scope: account, address book, computers, Bots, and what they keep about each chat.
pub async fn of_user(app: &App, user_id: &str, since: i64) -> Res<Value> {
    let now = &mut *Snapshot::take(&app.db).await?;
    let head = heads(&mut *now, Scope::User, &[user_id.to_owned()]).await?.remove(user_id).unwrap_or(0);
    let since = if since > head { 0 } else { since };
    let contacts = social::contacts(now, user_id, since).await?;
    let requests = social::requests(now, user_id, since).await?;
    let text = |row: &Value, name: &str| row[name].as_str().unwrap_or_default().to_owned();
    let mut known: Vec<String> = contacts.iter().filter(|c| c["kind"] == "user").map(|c| text(c, "id")).collect();
    known.extend(requests.iter().map(|r| text(r, "from_id")));
    let names = identity::usernames(now, &known).await?;
    let people: Vec<Value> = identity::people(now, &known)
        .await?
        .into_iter()
        .map(|p| json!({"id": p.id, "name": p.name, "avatar": p.avatar, "username": names.get(&p.id)}))
        .collect();
    Ok(json!({
        "rev": head,
        "reset": since == 0,
        "me": identity::me(now, user_id, since).await?,
        "prefs": chat::prefs(now, user_id, since).await?,
        "contacts": contacts,
        "requests": requests,
        "people": people,
        "machines": machines::changed(app, now, user_id, since).await?,
        "bots": bots::changed(now, user_id, since).await?,
        "shares": [], // pages from before computers were shared read it
        "machine_shares": machines::given(now, user_id, since).await?,
        "shared_machines": machines::got(now, user_id, since).await?,
        "memory": memory::user_news(now, user_id, since).await?,
        "abilities": library::abilities(now, user_id, since).await?,
        "packs": library::packs(now, user_id, since).await?,
        "apis": models::news(now, user_id, since).await?,
    }))
}

/// A Bot as everyone in a chat sees it: who it is, whether it can work now, and what can be chosen for it.
async fn profiles(now: &mut Conn, ids: &[String]) -> Res<Vec<Value>> {
    let profiles = bots::profiles(now, ids).await?;
    let packs: Vec<String> = profiles.iter().filter_map(|p| p.pack_id.clone()).collect();
    let packs = library::briefs(now, &packs).await?;
    let mut out = Vec::new();
    for profile in profiles {
        let mut row = serde_json::to_value(&profile)?;
        row["pack"] = json!(profile.pack_id.as_ref().and_then(|id| packs.get(id)));
        let Means { machine, right, harness, off, .. } = apis::means(now, Chosen::shown(&profile)).await?;
        if let Some(machine) = &machine {
            row["online"] = json!(machine.online);
            row["machine_removed"] = json!(machine.removed);
            row["outdated"] = json!(machine.online && machine.protocol != Some(fan_protocol::PROTOCOL as i64));
        } else {
            row["online"] = json!(true);
        }
        let known = right.is_none_or(|r| r.models.iter().any(|m| Some(&m.id) == profile.model.as_ref()));
        row["computer"] = json!(machine.is_some());
        row["harness"] = json!(harness.map(|h| h.for_others()));
        row["off"] = json!(off.or((!known).then_some("no_model")));
        out.push(row);
    }
    Ok(out)
}

fn ids_of(rows: &[Value]) -> Vec<String> {
    rows.iter().filter_map(|r| r["id"].as_str()).map(str::to_owned).collect()
}

/// `None` when the user is not in the chat.
pub async fn of_chat(app: &App, chat_id: &str, user_id: &str, since: i64, first: i64) -> Res<Option<Value>> {
    let Some(mine) = chat::pref(app, user_id, chat_id).await? else { return Ok(None) };
    let (_, news) = chat_news(app, chat_id, mine.hidden_before_seq, since, first).await?;
    Ok(Some(news))
}

pub struct Told {
    pub rev: i64,
    pub last_seq: i64,
    /// Place and time of the messages in it.
    pub messages: Vec<(i64, i64)>,
    /// The whole event, ready to be sent.
    pub text: String,
}
/// The same as it goes to a page. Everybody who has the same version, and sees as far back, gets the same: it is asked for once.
pub async fn tell_chat(app: &App, chat_id: &str, user_id: &str, since: i64, first: i64) -> Res<Option<Told>> {
    // Nobody holds a connection while waiting for the one who asks: that one needs another.
    let (hidden, head) = {
        let conn = &mut *app.db.acquire().await?;
        let Some(mine) = chat::pref_in(conn, user_id, chat_id).await? else { return Ok(None) };
        let head = heads(&mut *conn, Scope::Chat, &[chat_id.to_owned()]).await?.remove(chat_id).unwrap_or(0);
        (mine.hidden_before_seq, head)
    };
    let make = async {
        let (rev, news) = chat_news(app, chat_id, hidden, since, first).await?;
        let said: Vec<(i64, i64)> = news["messages"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|m| (m["seq"].as_i64().unwrap_or(0), m["created_at"].as_i64().unwrap_or(0)))
            .collect();
        let rest = json!({"last_seq": news["last_seq"], "messages": said});
        Ok(Piece { rev, text: news.to_string(), rest })
    };
    // A page that is just being opened hardly ever does so together with another one, and it gets a lot.
    let piece =
        if since == 0 { Arc::new(make.await?) } else { app.share.get(format!("{chat_id} {hidden} {since} {first}"), head, make).await? };
    let open = piece.text.strip_suffix('}').unwrap_or(&piece.text);
    Ok(Some(Told {
        rev: piece.rev,
        last_seq: piece.rest["last_seq"].as_i64().unwrap_or(0),
        messages: serde_json::from_value(piece.rest["messages"].clone())?,
        text: format!("{open},\"type\":\"chat\"}}"),
    }))
}

/// Its version and everything everybody in this chat is told, including preview drafts.
async fn chat_news(app: &App, chat_id: &str, hidden: i64, since: i64, first: i64) -> Res<(i64, Value)> {
    let now = &mut *Snapshot::take(&app.db).await?;
    let head = heads(&mut *now, Scope::Chat, &[chat_id.to_owned()]).await?.remove(chat_id).unwrap_or(0);
    let since = if since > head { 0 } else { since };
    let changes = chat::changes(now, chat_id, hidden, since, first).await?;
    let since = if changes.reset { 0 } else { since };
    let ids = |kind: Actor| -> Vec<String> {
        changes.members.iter().filter(|m| m["kind"] == kind.as_str()).map(|m| m["id"].as_str().unwrap_or_default().to_owned()).collect()
    };
    let first_seq = changes.messages.first().map_or(i64::MAX, |m| m["seq"].as_i64().unwrap_or(0));
    let from = if changes.reset { first_seq } else { hidden + 1 };
    let News { slots, mut runs, parts, dues } = runs::news(now, chat_id, since, from).await?;
    let deciders: Vec<String> = runs
        .iter()
        .filter(|r| r["state"] == "waiting")
        .filter_map(|r| r["decider_id"].as_str().map(str::to_owned))
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .collect();
    if !deciders.is_empty() {
        let online = push::online_among(now, &deciders).await?;
        let names = identity::names(now, &deciders).await?;
        for run in &mut runs {
            if run["state"] == "waiting"
                && let Some(decider) = run["decider_id"].as_str()
            {
                let is_online = online.contains(decider);
                let name = names.get(decider).cloned().unwrap_or_default();
                run["decider_online"] = json!(is_online);
                run["decider_name"] = json!(name);
                if !is_online {
                    run["waiting_hint"] = json!(format!("等{name}确认"));
                }
            }
        }
    }
    let these = (since == 0).then(|| ids_of(&runs));
    let (done, drafts) = panel::of_runs(now, chat_id, since, these.as_deref()).await?;
    let (proposals, offers) = store::proposals_news(&mut *now, chat_id, since, these.as_deref()).await?;
    let news = json!({
        "id": chat_id,
        "rev": head,
        "reset": changes.reset,
        "kind": changes.chat.kind,
        "title": changes.chat.title,
        "parent_id": changes.chat.parent_id,
        "guest_until": changes.chat.guest_until,
        "owner_id": changes.chat.owner_id,
        "last_seq": changes.chat.last_seq,
        "members": changes.members,
        "people": identity::people(now, &ids(Actor::User)).await?,
        "bots": profiles(now, &ids(Actor::Bot)).await?,
        "messages": changes.messages,
        "group": store::group_news(&mut *now, chat_id, since).await?,
        "rounds": store::rounds_news(&mut *now, chat_id, since).await?,
        "slots": slots,
        "runs": runs,
        "parts": parts,
        "dues": dues,
        "placements": panel::news(now, chat_id, since).await?,
        "changes": done,
        "drafts": drafts,
        "proposals": proposals,
        "offers": offers,
        "memory": null, // a group had some of its own once
        "uses": memory::uses(now, chat_id, since, these.as_deref()).await?,
    });
    Ok((head, news))
}

/// Earlier messages with everything that belongs to them.
pub async fn older(app: &App, chat_id: &str, user_id: &str, before: i64, until: Option<i64>) -> Res<Value> {
    let now = &mut *Snapshot::take(&app.db).await?;
    let (messages, more) = chat::older(now, chat_id, user_id, before, until).await?;
    let from = messages.first().map_or(before, |m| m["seq"].as_i64().unwrap_or(0));
    let News { runs, parts, dues, .. } = runs::of_messages(now, chat_id, from, before).await?;
    let these = ids_of(&runs);
    let (changes, drafts) = panel::of_runs(now, chat_id, 0, Some(&these)).await?;
    let (proposals, offers) = store::proposals_news(&mut *now, chat_id, 0, Some(&these)).await?;
    let uses = memory::uses(now, chat_id, 0, Some(&these)).await?;
    Ok(
        json!({"messages": messages, "more": more, "proposals": proposals, "offers": offers, "runs": runs, "parts": parts, "dues": dues, "changes": changes, "drafts": drafts, "uses": uses}),
    )
}
