//! What of a reply is the answer, and what was only said on the way to it. It goes by the order of things alone, so it holds for every
//! Harness: a short remark after which the work went on is about the work. `web/src/chat/answer.ts` does the same while it is being
//! written; both are held to `web/tests/answers.json`.
use serde_json::Value;

use super::tools;

/// More than this is never only a remark: whoever explains something at length wants it read.
const REMARK: usize = 200;

#[derive(Debug, Default, PartialEq)]
pub struct Told {
    pub answer: String,
    /// Where each remark begins, and what it says.
    pub remarks: Vec<(i64, String)>,
}

/// The work goes on with this. What a sub-agent does, what ends in the background and fan's own tools do not count.
fn works(body: &Value) -> bool {
    let title = body["title"].as_str().unwrap_or_default();
    let own = |name: &str| tools::list().as_array().is_some_and(|all| all.iter().any(|t| t["name"] == name));
    body["kind"] == "step"
        && body["tool"] != "background"
        && body["parent"].as_str().is_none_or(str::is_empty)
        && !own(title.strip_prefix("fan:").unwrap_or(title))
}

/// Somebody is called: they have to see what for. An address, a path or code calls nobody.
fn calls(text: &str) -> bool {
    let mut before = ' ';
    text.chars().any(|c| {
        let called = c == '@' && !before.is_ascii_alphanumeric() && !"_`/\"'(<.".contains(before);
        before = c;
        called
    })
}

pub fn told<'a>(parts: impl IntoIterator<Item = (i64, &'a Value)>) -> Told {
    let (mut said, mut on, mut joined): (Vec<(i64, String)>, bool, bool) = (Vec::new(), false, false);
    for (pos, body) in parts {
        let Some(text) = body["text"].as_str().filter(|_| body["kind"] == "text") else {
            on &= !works(body);
            joined = false;
            continue;
        };
        match said.last_mut().filter(|_| on) {
            Some((_, all)) if joined => all.push_str(text),
            // Said after something was looked up: a paragraph of its own.
            Some((_, all)) => *all = format!("{}\n\n{}", all.trim_end(), text.trim_start_matches('\n')),
            None => said.push((pos, text.to_owned())),
        }
        (on, joined) = (true, true);
    }
    said.retain_mut(|(_, text)| {
        *text = text.trim().to_owned();
        !text.is_empty()
    });
    let last = said.last().map(|(pos, _)| *pos);
    let (kept, remarks): (Vec<_>, Vec<_>) =
        said.into_iter().partition(|(pos, text)| Some(*pos) == last || text.chars().count() > REMARK || calls(text));
    Told { answer: kept.into_iter().map(|(_, text)| text).collect::<Vec<_>>().join("\n\n"), remarks }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_answer_is_what_the_pages_take_for_it() {
        let cases: Vec<Value> = serde_json::from_str(include_str!("../../../web/tests/answers.json")).unwrap();
        assert!(cases.len() > 8);
        for case in cases {
            // "x*201" stands for a long text.
            let text = |v: &Value| {
                v.as_str().unwrap().split_once("*").map_or(v.as_str().unwrap().to_owned(), |(c, n)| c.repeat(n.parse().unwrap()))
            };
            let parts: Vec<Value> = case["parts"]
                .as_array()
                .unwrap()
                .iter()
                .map(|p| {
                    let mut p = p.clone();
                    if p["kind"] == "text" {
                        p["text"] = text(&p["text"]).into();
                    }
                    p
                })
                .collect();
            let told = told(parts.iter().enumerate().map(|(pos, p)| (pos as i64, p)));
            let answer: Vec<String> = case["answer"].as_array().unwrap().iter().map(text).collect();
            assert_eq!(told.answer, answer.join("\n\n"), "{}", case["name"]);
            let remarks: Vec<Value> = told.remarks.iter().map(|(pos, text)| serde_json::json!([pos, text])).collect();
            assert_eq!(Value::Array(remarks), case["remarks"], "{}", case["name"]);
        }
    }
}
