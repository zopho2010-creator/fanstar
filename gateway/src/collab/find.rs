//! Finding people, Bots and groups by the names this user knows them by.
use std::collections::{HashMap, HashSet};

use serde_json::{Value, json};

use crate::{
    bots,
    chat::{self, search::words},
    identity,
    platform::{App, Res, db::Snapshot},
    social,
};

const MOST: usize = 50;

pub async fn names(app: &App, user_id: &str, text: &str) -> Res<Value> {
    let words = words(text);
    let mut found = if words.is_empty() { vec![] } else { known(app, user_id, &words).await? };
    found.truncate(MOST);
    Ok(json!({"items": found}))
}
/// Groups in one's list, friends and one's own Bots, and whoever a private chat is with. The ones talked with last come first.
/// Only those with all these words in a name, without any all of them.
pub(super) async fn known(app: &App, user_id: &str, words: &[String]) -> Res<Vec<Value>> {
    let now = &mut *Snapshot::take(&app.db).await?;
    let value = |row: &Value, name: &str| row[name].as_str().map(str::to_owned);
    let (mut groups, mut others, mut topics): (Vec<_>, Vec<_>, Vec<_>) = Default::default(); // (place in the list, …)
    for (place, chat) in chat::listed(now, user_id).await?.into_iter().enumerate() {
        match chat.other {
            Some(bot) if chat.topic => topics.extend(chat.title.map(|title| (place, bot, chat.id, title))),
            Some(id) => others.push((place, id, Some(chat.id))),
            None if chat.kind.is_none() => groups.push((place, chat.id, chat.title.unwrap_or_else(|| "群聊".into()))),
            None => {}
        }
    }
    let mut remarks = HashMap::new();
    let mut known: HashSet<String> = others.iter().map(|(_, id, _)| id.clone()).collect();
    for contact in social::contacts(now, user_id, 0).await? {
        let Some(id) = value(&contact, "id") else { continue };
        if let Some(remark) = value(&contact, "remark") {
            remarks.insert(id.clone(), remark);
        }
        if contact["kind"] == "user" && contact["state"] == "friend" && known.insert(id.clone()) {
            others.push((usize::MAX, id, None));
        }
    }
    for id in bots::changed(now, user_id, 0).await?.iter().filter(|b| b["deleted"] != true).filter_map(|b| value(b, "id")) {
        if known.insert(id.clone()) {
            others.push((usize::MAX, id, None));
        }
    }
    let ids: Vec<String> = known.into_iter().collect();
    let usernames = identity::usernames(now, &ids).await?;
    let people = identity::people(now, &ids).await?.into_iter().map(|p| (p.id, ("user", p.name)));
    let bots = bots::profiles(now, &ids).await?.into_iter().map(|b| (b.id, ("bot", b.name)));
    let named: HashMap<String, (&str, String)> = people.chain(bots).collect();

    let fits = |names: &[Option<&String>]| {
        names.iter().flatten().any(|name| {
            let name = name.to_lowercase();
            words.iter().all(|word| name.contains(word))
        })
    };
    let mut found: Vec<(usize, Value)> = groups
        .into_iter()
        .filter(|(_, _, title)| fits(&[Some(title)]))
        .map(|(place, id, title)| (place, json!({"kind": "group", "id": id, "chat_id": id, "name": title})))
        .collect();
    for (place, bot, id, title) in topics {
        if fits(&[Some(&title)]) {
            let of = named.get(&bot).map(|(_, name)| name);
            found.push((place, json!({"kind": "topic", "id": id, "chat_id": id, "name": title, "of": of})));
        }
    }
    for (place, id, chat_id) in others {
        let (Some((kind, name)), remark) = (named.get(&id), remarks.get(&id)) else { continue };
        if fits(&[remark, Some(name), usernames.get(&id)]) {
            found.push((
                place,
                json!({"kind": kind, "id": id, "chat_id": chat_id, "name": remark.unwrap_or(name), "username": usernames.get(&id)}),
            ));
        }
    }
    found.sort_by_key(|(place, _)| *place);
    Ok(found.into_iter().map(|(_, row)| row).collect())
}
