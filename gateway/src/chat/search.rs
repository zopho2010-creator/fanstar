//! Finding messages and files again, only among what this user can see in their chats.
use serde::Deserialize;
use serde_json::{Value, json};

use super::store::{self, Wanted};
use crate::platform::{App, Res};

const PAGE: usize = 30;
const MOST_WORDS: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    #[default]
    Messages,
    Files,
    /// People, Bots and groups.
    Names,
}

pub struct Search<'a> {
    pub user_id: &'a str,
    pub text: &'a str,
    pub chat_id: Option<&'a str>,
    /// Also in the topics below that chat.
    pub topics: bool,
    /// File names instead of what was said.
    pub files: bool,
    /// `next` of the page before.
    pub before: Option<&'a str>,
}

/// All of them have to be there, in any order and in letters of any size.
pub fn words(text: &str) -> Vec<String> {
    text.split_whitespace().take(MOST_WORDS).map(str::to_lowercase).collect()
}

/// The newest first. `next` is there when there may be more.
pub async fn search(app: &App, s: &Search<'_>) -> Res<Value> {
    let words = words(s.text);
    if words.is_empty() {
        return Ok(json!({"items": []}));
    }
    let before = s.before.and_then(|b| b.split_once('.')).and_then(|(at, id)| Some((at.parse().ok()?, id))).unwrap_or((i64::MAX, ""));
    let chats = match s.chat_id {
        Some(id) if s.topics => Some(store::with_topics(&app.db, id).await?),
        id => id.map(|id| vec![id.to_owned()]),
    };
    let wanted = Wanted { user_id: s.user_id, words: &words, chats, before };
    let most = PAGE as i64 + 1;
    let mut found =
        if s.files { store::find_files(&app.db, &wanted, most).await? } else { store::find_messages(&app.db, &wanted, most).await? };
    let more = found.len() > PAGE;
    found.truncate(PAGE);
    let next = found.last().filter(|_| more).map(|last| format!("{}.{}", last.created_at, last.id));
    let items = found.into_iter().map(|f| {
        let mut row = f.row;
        if !s.files {
            row["text"] = around(&f.text, &words).into();
        }
        row
    });
    Ok(json!({"items": items.collect::<Vec<_>>(), "next": next}))
}

/// The place where the first of the words stands, on one line.
fn around(text: &str, words: &[String]) -> String {
    let line: Vec<char> = text.split_whitespace().collect::<Vec<_>>().join(" ").chars().collect();
    let small: Vec<char> = line.iter().map(|c| c.to_lowercase().next().unwrap_or(*c)).collect();
    let at = words
        .iter()
        .filter_map(|word| small.windows(word.chars().count()).position(|w| w.iter().copied().eq(word.chars())))
        .min()
        .unwrap_or(0);
    let from = if at <= 16 { 0 } else { at - 12 };
    let upto = line.len().min(from + 120);
    format!(
        "{}{}{}",
        if from > 0 { "…" } else { "" },
        line[from..upto].iter().collect::<String>(),
        if upto < line.len() { "…" } else { "" }
    )
}

#[cfg(test)]
mod tests {
    use super::around;

    #[test]
    fn a_result_shows_the_place_it_was_found() {
        let long = format!("{}登录页\n改好了{}", "前".repeat(50), "后".repeat(200));
        let shown = around(&long, &["登录页".into()]);
        assert!(shown.starts_with("…前前前前前前前前前前前前登录页 改好了后") && shown.ends_with('…'), "{shown}");
        assert_eq!(around("Hello Fan", &["fan".into()]), "Hello Fan");
        assert_eq!(around("", &["x".into()]), "");
    }
}
