//! Everything that takes more than one module: it opens the transaction and hands it to them.
//! Scopes are locked users first, then chats (`Tx` checks it). Nothing else may join modules.
pub mod admin;
mod answer;
pub mod apis;
pub mod assistant;
pub mod bundle;
pub mod commands;
pub mod computers;
pub mod contents;
pub mod export;
pub mod feedback;
pub mod find;
pub mod groups;
pub mod handover;
pub mod health;
pub mod library;
pub mod lookup;
pub mod market;
pub mod memory;
pub mod news;
pub mod offers;
pub mod people;
pub mod prompt;
pub mod record;
pub mod remembered;
pub mod side;
pub mod solo;
pub mod speech;
mod store;
pub mod talk;
pub mod tasks;
pub mod team;
pub mod tools;
pub mod topics;
pub mod work;

use serde_json::Value;

use crate::{
    chat::{self, Actor, Chat, Message},
    platform::{Res, Tx},
};

/// Whom a private chat of this user is with: a user or a Bot.
async fn partner(tx: &mut Tx, chat: &Chat, user_id: &str) -> Res<(Actor, String)> {
    let bots = chat::members_in(tx, &chat.id, Actor::Bot).await?;
    if let Some(bot) = bots.into_iter().next() {
        return Ok((Actor::Bot, bot));
    }
    let key = chat.direct_key.as_deref().unwrap_or_default();
    Ok((Actor::User, key.split(':').find(|id| *id != user_id).unwrap_or(user_id).to_owned()))
}

/// A message in one line, for a notice that it came.
fn brief(parts: &Value) -> String {
    match parts[0]["title"].as_str() {
        Some(title) if parts[0]["kind"] == "record" => title.to_owned(),
        _ => plain(parts),
    }
}
/// A message as a text, for contexts and quotes.
fn plain(parts: &Value) -> String {
    let mut out = Vec::new();
    for part in parts.as_array().into_iter().flatten() {
        let text = |name: &str| part[name].as_str().unwrap_or_default();
        match text("kind") {
            "text" => out.push(text("text").to_owned()),
            "file" if text("mime").starts_with("image/") => out.push("[图片]".into()),
            "file" if part["seconds"].is_number() => {
                out.push(format!("[语音 {} 秒] {}", part["seconds"], text("text")).trim_end().to_owned())
            }
            "file" => out.push(format!("[文件] {}", text("name"))),
            "card" => {
                let kind = match text("type") {
                    "component" => "插件",
                    "task" => "任务",
                    "handover" => "交接",
                    _ => "名片",
                };
                out.push(format!("[{kind}] {}", text("name")));
            }
            "record" => out.push(bundle::told(part)),
            "letter" => {
                out.push(assistant::heading(part));
                // Until it is put in order it is what was said.
                if !parts.as_array().is_some_and(|all| all.iter().any(|p| p["kind"] == "text")) {
                    out.extend(part["lines"].as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_owned));
                }
            }
            "ended" => out.push(format!("（没有正常完成：{}）", prompt::why(text("state"), text("reason")))),
            _ => {}
        }
    }
    out.join("\n")
}

/// What another Bot leaves to whoever reads this message.
fn handed(parts: &Value) -> String {
    let cards = parts.as_array().into_iter().flatten().filter(|p| p["type"] == "handover");
    cards
        .map(|c| format!("\n\n【交接】来自 {}\n{}", c["name"].as_str().unwrap_or_default(), c["text"].as_str().unwrap_or_default()))
        .collect()
}

/// Who said it, as the others in the chat know them.
fn spoken_by<'a>(message: &'a Message, names: &'a std::collections::HashMap<String, String>) -> &'a str {
    message.sender_id.as_ref().and_then(|id| names.get(id)).map_or("某人", String::as_str)
}
