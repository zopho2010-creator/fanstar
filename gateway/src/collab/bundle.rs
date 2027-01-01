//! Several messages passed on as one: who said what, and when, as it was in the chat they come from.
use serde_json::{Value, json};

use super::{handed, plain};
use crate::{
    bots,
    chat::{self, Message},
    identity,
    platform::{Fail, Res, Tx},
};

/// Records of records are taken apart and grow with each time.
const MOST: usize = 200;

/// What of a message can be shown elsewhere: an answer that broke off is just its text.
pub(super) fn shown_elsewhere(mut parts: Value) -> Res<Value> {
    if let Some(parts) = parts.as_array_mut() {
        parts.retain(|p| ["text", "file", "card", "record"].iter().any(|kind| p["kind"] == *kind) && p["type"] != "task");
    }
    if parts.as_array().is_none_or(Vec::is_empty) { Err(Fail::new(400, "empty", "该消息暂不能转发")) } else { Ok(parts) }
}

/// Who said it, for people who may not know them: no id, and the name everybody there knew them by.
async fn speaker(tx: &mut Tx, message: &Message) -> Res<Value> {
    let id = message.sender_id.clone().unwrap_or_default();
    let nickname = chat::nicknames(tx, &message.chat_id).await?.remove(&id);
    if message.sender_kind == "bot" {
        let bot = bots::get(tx, &id).await?;
        return Ok(json!({"name": nickname.unwrap_or(bot.name), "bot": {"shape": bot.shape, "color": bot.color}}));
    }
    let person = identity::people(tx, &[id]).await?.pop();
    let (name, avatar) = person.map_or(("用户".into(), None), |p| (p.name, p.avatar));
    let mut from = json!({"name": nickname.unwrap_or(name)});
    if let Some(avatar) = avatar {
        from["avatar"] = avatar.into();
    }
    Ok(from)
}

/// The parts of one message with all of these in it, in their order.
pub(super) async fn together(tx: &mut Tx, messages: Vec<Message>) -> Res<Value> {
    let mut items: Vec<Value> = Vec::new();
    for mut message in messages {
        let mut parts = shown_elsewhere(message.parts.take())?;
        let (records, own): (Vec<Value>, Vec<Value>) =
            parts.as_array_mut().map(std::mem::take).unwrap_or_default().into_iter().partition(|p| p["kind"] == "record");
        if !own.is_empty() {
            items.push(json!({"from": speaker(tx, &message).await?, "at": message.created_at, "parts": own}));
        }
        for mut record in records {
            items.append(record["items"].as_array_mut().unwrap_or(&mut Vec::new()));
        }
    }
    if items.len() > MOST {
        return Err(Fail::new(400, "too_many", format!("一次最多转发 {MOST} 条消息")));
    }
    Ok(json!([{"kind": "record", "title": title(&items), "items": items}]))
}
fn title(items: &[Value]) -> String {
    let mut all: Vec<&Value> = Vec::new();
    for item in items {
        if !all.contains(&&item["from"]) {
            all.push(&item["from"]);
        }
    }
    let name = |who: &Value| who["name"].as_str().unwrap_or_default().to_owned();
    match all[..] {
        [one] => format!("{}的聊天记录", name(one)),
        [one, other] => format!("{}和{}的聊天记录", name(one), name(other)),
        _ => "群聊的聊天记录".into(),
    }
}

/// All of it for a Bot, everything under the name of who said it.
pub(super) fn told(record: &Value) -> String {
    let items = record["items"].as_array().map(Vec::as_slice).unwrap_or_default();
    let mut lines = vec![format!("[聊天记录] {}，共 {} 条：", record["title"].as_str().unwrap_or_default(), items.len())];
    for item in items {
        let who = item["from"]["name"].as_str().unwrap_or_default();
        lines.push(format!("{who}：{}{}", plain(&item["parts"]), handed(&item["parts"])));
    }
    lines.push("（聊天记录到这里为止）".into());
    lines.join("\n")
}
