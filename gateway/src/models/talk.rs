//! One request to a model and its answer, piece by piece. The two protocols are told apart only here. APIs that claim to speak one of
//! them differ in small things, so what comes back is read generously, and what one of them does not take is left out.
use std::{
    collections::HashSet,
    sync::atomic::{AtomicBool, Ordering::Relaxed},
    time::Duration,
};

use base64::{Engine, engine::general_purpose::STANDARD};
use futures_util::StreamExt;
use reqwest::Method;
use serde_json::{Value, json};

use super::{Access, Model, Protocol, Trouble};

/// More than this no answer is.
const MOST: usize = 8 << 20;
const TRIES: u32 = 2;
const PATIENCE: Duration = Duration::from_secs(15);
const OUTPUT: i64 = 8192;
const MOST_OUTPUT: i64 = 32_000;

#[derive(Debug, Clone)]
pub struct Image {
    pub mime: String,
    pub bytes: Vec<u8>,
}
#[derive(Debug, Clone)]
pub enum Message {
    User {
        text: String,
        images: Vec<Image>,
    },
    Bot(String),
    /// What the model said when it wanted tools, as it came, and what they gave: (call, text, whether it failed).
    Round {
        said: Value,
        results: Vec<(String, String, bool)>,
    },
}

pub struct Ask<'a> {
    pub model: &'a Model,
    pub system: &'a str,
    pub messages: &'a [Message],
    /// `{name, description, inputSchema}` each.
    pub tools: &'a [Value],
    /// So many tokens at most, where the protocol wants to know.
    pub most: Option<i64>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Piece {
    /// The API took the request.
    Begun,
    Text(String),
    Thought(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Call {
    pub id: String,
    pub name: String,
    /// `None` when it was not JSON.
    pub args: Option<Value>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum End {
    Done,
    /// It had to stop because the answer became too long.
    Long,
    Refused,
}
/// As the API counts them; `input` contains `cached`.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Tokens {
    pub input: Option<i64>,
    pub output: Option<i64>,
    pub cached: Option<i64>,
}
#[derive(Debug, Clone)]
pub struct Answer {
    pub said: Value,
    pub text: String,
    pub calls: Vec<Call>,
    pub end: End,
    pub tokens: Tokens,
}
#[derive(Debug, Clone)]
pub struct Outcome {
    pub answer: Answer,
    /// It answered only without this: `images` or `tools`.
    pub left_out: Option<&'static str>,
    /// The model itself does not take it. Otherwise something in the request was wrong, and the next one may have it again.
    pub learned: bool,
}

/// What is left out because it was refused.
#[derive(Clone, Copy, Default)]
struct Without {
    count: bool,
    images: bool,
    tools: bool,
}

/// `on` gets every piece as it comes. Before the first word it is tried again where that may help; after it an answer that breaks off is lost.
pub async fn talk(access: &Access, ask: &Ask<'_>, on: &(dyn Fn(Piece) + Sync)) -> Result<Outcome, Trouble> {
    let (mut without, mut left_out, mut learned, mut tries) = (Without::default(), None, false, 0);
    let mut droppable: Vec<&'static str> = Vec::new();
    if ask.messages.iter().any(|m| matches!(m, Message::User { images, .. } if !images.is_empty())) {
        droppable.push("images");
    }
    if !ask.tools.is_empty() && !ask.messages.iter().any(|m| matches!(m, Message::Round { .. })) {
        droppable.push("tools");
    }
    if access.protocol == Protocol::Openai {
        droppable.insert(0, "count");
    }
    loop {
        let said = AtomicBool::new(false);
        let hear = |piece: Piece| {
            said.fetch_or(piece != Piece::Begun, Relaxed);
            on(piece);
        };
        let trouble = match once(access, ask, without, &hear).await {
            Ok(answer) => return Ok(Outcome { answer, left_out: left_out.filter(|w| *w != "count"), learned }),
            Err(trouble) => trouble,
        };
        if said.load(Relaxed) {
            return Err(trouble);
        }
        if let Some(wait) = trouble.again {
            let wait = wait.unwrap_or(Duration::from_secs(1 << (2 * tries)));
            if tries < TRIES && wait <= PATIENCE {
                tries += 1;
                tokio::time::sleep(wait).await;
                continue;
            }
        }
        let low = trouble.detail.to_lowercase();
        let named = |what: &str| match what {
            "images" => ["image", "vision", "modal", "图"].iter().any(|w| low.contains(w)),
            "tools" => ["tool", "function"].iter().any(|w| low.contains(w)),
            _ => low.contains("stream_options"),
        };
        let guess = trouble.reason == "api_refused" && !droppable.is_empty();
        let Some(at) = droppable.iter().position(|w| named(w)).or(guess.then_some(0)) else { return Err(trouble) };
        let what = droppable.remove(at);
        match what {
            "images" => without.images = true,
            "tools" => without.tools = true,
            _ => without.count = true,
        }
        // A description it cannot read is a fault of ours and says nothing about the model.
        learned = what != "tools" || !low.contains("schema");
        if what == "tools" {
            tracing::warn!("{} is asked again without tools: {}", ask.model.id, trouble.detail);
        }
        left_out = Some(what);
    }
}

// ---- the request

/// Two messages of the same side in a row are one: not every API takes them otherwise.
fn joined(messages: &[Message]) -> Vec<Message> {
    let mut out: Vec<Message> = Vec::new();
    for message in messages {
        match (out.last_mut(), message) {
            (Some(Message::User { text, images }), Message::User { text: more, images: others }) => {
                *text += &format!("\n\n{more}");
                images.extend(others.iter().cloned());
            }
            (Some(Message::Bot(text)), Message::Bot(more)) => *text += &format!("\n\n{more}"),
            _ => out.push(message.clone()),
        }
    }
    out
}

fn openai(ask: &Ask<'_>, without: Without) -> Value {
    let mut messages = Vec::new();
    if !ask.system.is_empty() {
        messages.push(json!({"role": "system", "content": ask.system}));
    }
    for message in joined(ask.messages) {
        match message {
            Message::User { text, images } if images.is_empty() || without.images => {
                messages.push(json!({"role": "user", "content": text}))
            }
            Message::User { text, images } => {
                let mut content = vec![json!({"type": "text", "text": text})];
                content.extend(images.iter().map(|i| {
                    let url = format!("data:{};base64,{}", i.mime, STANDARD.encode(&i.bytes));
                    json!({"type": "image_url", "image_url": {"url": url}})
                }));
                messages.push(json!({"role": "user", "content": content}));
            }
            Message::Bot(text) => messages.push(json!({"role": "assistant", "content": text})),
            Message::Round { said, results } => {
                messages.push(said);
                messages.extend(results.into_iter().map(|(id, text, _)| json!({"role": "tool", "tool_call_id": id, "content": text})));
            }
        }
    }
    let mut body = json!({"model": ask.model.id, "stream": true, "messages": messages});
    if !without.count {
        body["stream_options"] = json!({"include_usage": true});
    }
    if !ask.tools.is_empty() && !without.tools {
        let one = |t: &Value| json!({"type": "function", "function": {"name": t["name"], "description": t["description"], "parameters": t["inputSchema"]}});
        body["tools"] = ask.tools.iter().map(one).collect();
    }
    body
}

fn anthropic(ask: &Ask<'_>, without: Without) -> Value {
    let text_of = |text: &str| json!({"type": "text", "text": if text.trim().is_empty() { "（空）" } else { text }});
    let messages: Vec<Value> = joined(ask.messages)
        .into_iter()
        .flat_map(|message| match message {
            Message::User { text, images } => {
                let shown = images.iter().filter(|_| !without.images);
                let mut content: Vec<Value> =
                    shown.map(|i| json!({"type": "image", "source": {"type": "base64", "media_type": i.mime, "data": STANDARD.encode(&i.bytes)}})).collect();
                content.push(text_of(&text));
                vec![json!({"role": "user", "content": content})]
            }
            Message::Bot(text) => vec![json!({"role": "assistant", "content": [text_of(&text)]})],
            Message::Round { said, results } => {
                let results: Vec<Value> =
                    results.iter().map(|(id, text, failed)| json!({"type": "tool_result", "tool_use_id": id, "is_error": failed, "content": [text_of(text)]})).collect();
                vec![json!({"role": "assistant", "content": said}), json!({"role": "user", "content": results})]
            }
        })
        .collect();
    let most = ask.most.unwrap_or(ask.model.output.unwrap_or(OUTPUT)).min(MOST_OUTPUT);
    let mut body = json!({"model": ask.model.id, "stream": true, "max_tokens": most, "messages": messages});
    if !ask.system.is_empty() {
        body["system"] = json!(ask.system);
    }
    if !ask.tools.is_empty() && !without.tools {
        body["tools"] = ask
            .tools
            .iter()
            .map(|t| json!({"name": t["name"], "description": t["description"], "input_schema": t["inputSchema"]}))
            .collect();
    }
    body
}

// ---- the answer

#[derive(Default)]
struct Taking {
    text: String,
    /// Only when the API calls it `reasoning_content`: then it wants it back together with the results of tools.
    reasoning: String,
    calls: Vec<Partial>,
    /// Of an Anthropic answer, by index.
    blocks: Vec<(i64, Value, String)>,
    tokens: Tokens,
    end: Option<End>,
    over: bool,
    size: usize,
    pieces: Vec<Piece>,
}
#[derive(Default)]
struct Partial {
    index: Option<i64>,
    id: String,
    name: String,
    args: String,
}

fn number(value: &Value, paths: &[&str]) -> Option<i64> {
    paths.iter().find_map(|p| value.pointer(p).and_then(Value::as_i64))
}
fn words(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Array(parts) => parts.iter().filter_map(|p| p["text"].as_str()).collect(),
        _ => String::new(),
    }
}
fn arguments(text: &str) -> Option<Value> {
    if text.trim().is_empty() { Some(json!({})) } else { serde_json::from_str(text).ok().filter(Value::is_object) }
}

impl Taking {
    fn say(&mut self, text: String) {
        if !text.is_empty() {
            self.size += text.len();
            self.text += &text;
            self.pieces.push(Piece::Text(text));
        }
    }
    fn think(&mut self, text: &str) {
        if !text.is_empty() {
            self.size += text.len();
            self.pieces.push(Piece::Thought(text.to_owned()));
        }
    }

    fn openai(&mut self, event: &Value) {
        if let Some(usage) = event.get("usage").filter(|u| u.is_object()) {
            self.tokens = Tokens {
                input: number(usage, &["/prompt_tokens", "/input_tokens"]),
                output: number(usage, &["/completion_tokens", "/output_tokens"]),
                cached: number(usage, &["/prompt_tokens_details/cached_tokens", "/prompt_cache_hit_tokens"]),
            };
        }
        let choice = &event["choices"][0];
        let part = choice.get("delta").filter(|d| d.is_object()).or(choice.get("message")).unwrap_or(&Value::Null);
        if let Some(text) = part["reasoning_content"].as_str() {
            self.reasoning += text;
            self.think(text);
        } else if let Some(text) = part["reasoning"].as_str() {
            self.think(text);
        }
        self.say(words(&part["content"]));
        for call in part["tool_calls"].as_array().into_iter().flatten() {
            let (id, index) = (call["id"].as_str().unwrap_or_default(), call["index"].as_i64());
            let at = match index {
                // Some count every call as the first one.
                Some(_) => self.calls.iter().rposition(|c| c.index == index && (id.is_empty() || c.id.is_empty() || c.id == id)),
                None if id.is_empty() => self.calls.len().checked_sub(1),
                None => self.calls.iter().position(|c| c.id == id),
            };
            let at = at.unwrap_or_else(|| {
                self.calls.push(Partial { index, ..Default::default() });
                self.calls.len() - 1
            });
            let (known, function) = (&mut self.calls[at], &call["function"]);
            if known.id.is_empty() {
                known.id = id.to_owned();
            }
            if known.name.is_empty() {
                known.name = function["name"].as_str().unwrap_or_default().to_owned();
            }
            let args = match &function["arguments"] {
                Value::String(text) => text.clone(),
                Value::Null => String::new(),
                other => other.to_string(),
            };
            self.size += args.len();
            known.args += &args;
        }
        self.end = match choice["finish_reason"].as_str() {
            None | Some("") => self.end,
            Some("length") => Some(End::Long),
            Some("content_filter") => Some(End::Refused),
            Some(_) => Some(End::Done),
        };
    }

    fn anthropic(&mut self, event: &Value) {
        let index = event["index"].as_i64().unwrap_or(0);
        match event["type"].as_str().unwrap_or_default() {
            "message_start" => self.count(&event["message"]["usage"]),
            "content_block_start" => self.block(index, &event["content_block"]),
            "content_block_delta" => {
                let delta = &event["delta"];
                let Some((_, block, args)) = self.blocks.iter_mut().rfind(|(i, ..)| *i == index) else { return };
                let mut add = |name: &str| {
                    let more = delta[name].as_str().unwrap_or_default().to_owned();
                    block[name] = json!(block[name].as_str().unwrap_or_default().to_owned() + &more);
                    more
                };
                match delta["type"].as_str().unwrap_or_default() {
                    "text_delta" => {
                        let more = add("text");
                        self.say(more);
                    }
                    "thinking_delta" => {
                        let more = add("thinking");
                        self.think(&more);
                    }
                    "signature_delta" => drop(add("signature")),
                    "input_json_delta" => {
                        let more = delta["partial_json"].as_str().unwrap_or_default();
                        args.push_str(more);
                        self.size += more.len();
                    }
                    _ => {}
                }
            }
            "message_delta" => {
                self.count(&event["usage"]);
                self.stopped(&event["delta"]["stop_reason"]);
            }
            "message_stop" => self.over = true,
            // A whole answer at once.
            "message" => {
                self.count(&event["usage"]);
                for (i, block) in event["content"].as_array().into_iter().flatten().enumerate() {
                    self.block(i as i64, block);
                }
                self.stopped(&event["stop_reason"]);
            }
            _ => {}
        }
    }
    fn block(&mut self, index: i64, block: &Value) {
        self.blocks.push((index, block.clone(), String::new()));
        self.say(block["text"].as_str().unwrap_or_default().to_owned());
        self.think(block["thinking"].as_str().unwrap_or_default());
    }
    fn stopped(&mut self, reason: &Value) {
        self.end = match reason.as_str() {
            None => self.end,
            Some("max_tokens" | "model_context_window_exceeded") => Some(End::Long),
            Some("refusal") => Some(End::Refused),
            Some(_) => Some(End::Done),
        };
    }
    /// Said at the beginning, and again at the end with more or less in it.
    fn count(&mut self, usage: &Value) {
        let cached = number(usage, &["/cache_read_input_tokens"]);
        if let Some(fresh) = number(usage, &["/input_tokens"]) {
            let whole = fresh + cached.unwrap_or(0) + number(usage, &["/cache_creation_input_tokens"]).unwrap_or(0);
            self.tokens.input = self.tokens.input.max(Some(whole));
        }
        self.tokens.cached = self.tokens.cached.max(cached);
        self.tokens.output = number(usage, &["/output_tokens"]).or(self.tokens.output);
    }

    fn answer(mut self, protocol: Protocol) -> Answer {
        let (mut calls, said) = match protocol {
            Protocol::Openai => {
                let mut taken = HashSet::new();
                for (i, call) in self.calls.iter_mut().enumerate() {
                    if call.id.is_empty() || !taken.insert(call.id.clone()) {
                        call.id = format!("call_{i}");
                    }
                }
                let calls: Vec<Call> =
                    self.calls.iter().map(|c| Call { id: c.id.clone(), name: c.name.clone(), args: arguments(&c.args) }).collect();
                let mut said = json!({"role": "assistant", "content": self.text});
                if !self.reasoning.is_empty() {
                    said["reasoning_content"] = json!(self.reasoning);
                }
                let again = |c: &Call| {
                    let args = c.args.clone().unwrap_or(json!({})).to_string();
                    json!({"id": c.id, "type": "function", "function": {"name": c.name, "arguments": args}})
                };
                said["tool_calls"] = calls.iter().map(again).collect();
                (calls, said)
            }
            Protocol::Anthropic => {
                let (mut calls, mut said) = (Vec::new(), Vec::new());
                for (_, mut block, partial) in self.blocks {
                    if block["type"] == "tool_use" {
                        let args =
                            if partial.is_empty() { Some(block["input"].clone()).filter(Value::is_object) } else { arguments(&partial) };
                        block["input"] = args.clone().unwrap_or(json!({}));
                        let text = |name: &str| block[name].as_str().unwrap_or_default().to_owned();
                        calls.push(Call { id: text("id"), name: text("name"), args });
                    }
                    if block["type"] != "text" || block["text"].as_str().is_some_and(|t| !t.trim().is_empty()) {
                        said.push(block);
                    }
                }
                (calls, Value::Array(said))
            }
        };
        calls.retain(|c| !c.name.is_empty());
        Answer { said, text: self.text, calls, end: self.end.unwrap_or(End::Done), tokens: self.tokens }
    }
}

async fn once(access: &Access, ask: &Ask<'_>, without: Without, on: &(dyn Fn(Piece) + Sync)) -> Result<Answer, Trouble> {
    let (path, body) = match access.protocol {
        Protocol::Openai => ("chat/completions", openai(ask, without)),
        Protocol::Anthropic => ("messages", anthropic(ask, without)),
    };
    let request = access.request(Method::POST, path)?.header("content-type", "application/json").body(body.to_string());
    let response = access.send(request).await?;
    on(Piece::Begun);
    let mut stream = response.bytes_stream();
    let (mut taking, mut waiting, mut other, mut events) = (Taking::default(), Vec::<u8>::new(), String::new(), 0);
    let mut open = true;
    while open && !taking.over {
        match stream.next().await {
            Some(chunk) => waiting.extend_from_slice(&chunk.map_err(|e| access.lost(e))?),
            None => {
                waiting.push(b'\n');
                open = false;
            }
        }
        while let Some(end) = waiting.iter().position(|b| *b == b'\n') {
            let line: Vec<u8> = waiting.drain(..=end).collect();
            let line = String::from_utf8_lossy(&line);
            let Some(data) = line.trim().strip_prefix("data:").map(str::trim) else {
                if events == 0 {
                    other += &line;
                }
                continue;
            };
            events += 1;
            take(access, &mut taking, data)?;
        }
        if waiting.len() + other.len() + taking.size > MOST {
            return Err(Trouble::new("api_broken", "too much"));
        }
        taking.pieces.drain(..).for_each(on);
    }
    if events == 0 {
        take(access, &mut taking, other.trim())?; // it does not stream: everything is there at once
        taking.pieces.drain(..).for_each(on);
    }
    if taking.end.is_none() && !taking.over {
        return Err(Trouble { again: Some(None), ..Trouble::new("api_broken", "") });
    }
    Ok(taking.answer(access.protocol))
}

fn take(access: &Access, taking: &mut Taking, data: &str) -> Result<(), Trouble> {
    if data == "[DONE]" {
        taking.over = true;
        return Ok(());
    }
    let Ok(event) = serde_json::from_str::<Value>(data) else { return Ok(()) };
    if event.get("error").is_some_and(|e| !e.is_null()) {
        return Err(access.refused(200, data, None));
    }
    match access.protocol {
        Protocol::Openai => taking.openai(&event),
        Protocol::Anthropic => taking.anthropic(&event),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn model() -> Model {
        Model { id: "m".into(), name: "m".into(), ..Default::default() }
    }

    #[test]
    fn calls_come_together_whatever_they_are_numbered() {
        let mut t = Taking::default();
        for event in [
            json!({"choices": [{"delta": {"reasoning_content": "hm"}}]}),
            json!({"choices": [{"delta": {"tool_calls": [{"index": 0, "id": "a", "function": {"name": "x", "arguments": "{\"n\""}}]}}]}),
            json!({"choices": [{"delta": {"tool_calls": [{"index": 0, "function": {"arguments": ":1}"}}]}}]}),
            json!({"choices": [{"delta": {"tool_calls": [{"index": 0, "id": "b", "function": {"name": "y", "arguments": "{"}}]}, "finish_reason": "tool_calls"}]}),
            json!({"choices": [], "usage": {"prompt_tokens": 7, "completion_tokens": 2, "prompt_tokens_details": {"cached_tokens": 3}}}),
        ] {
            t.openai(&event);
        }
        let answer = t.answer(Protocol::Openai);
        assert_eq!(
            answer.calls,
            [Call { id: "a".into(), name: "x".into(), args: Some(json!({"n": 1})) }, Call { id: "b".into(), name: "y".into(), args: None }]
        );
        assert_eq!(
            (answer.said["reasoning_content"].as_str(), answer.said["tool_calls"][1]["function"]["arguments"].as_str()),
            (Some("hm"), Some("{}"))
        );
        assert_eq!(answer.tokens, Tokens { input: Some(7), output: Some(2), cached: Some(3) });
    }

    #[test]
    fn blocks_go_back_as_they_came() {
        let mut t = Taking::default();
        for event in [
            json!({"type": "message_start", "message": {"usage": {"input_tokens": 5, "cache_read_input_tokens": 10, "output_tokens": 1}}}),
            json!({"type": "content_block_start", "index": 0, "content_block": {"type": "thinking", "thinking": "", "signature": ""}}),
            json!({"type": "content_block_delta", "index": 0, "delta": {"type": "thinking_delta", "thinking": "so"}}),
            json!({"type": "content_block_delta", "index": 0, "delta": {"type": "signature_delta", "signature": "sig"}}),
            json!({"type": "content_block_start", "index": 1, "content_block": {"type": "tool_use", "id": "t", "name": "x", "input": {}}}),
            json!({"type": "content_block_delta", "index": 1, "delta": {"type": "input_json_delta", "partial_json": "{\"n\":1}"}}),
            json!({"type": "message_delta", "delta": {"stop_reason": "tool_use"}, "usage": {"output_tokens": 9}}),
        ] {
            t.anthropic(&event);
        }
        assert_eq!(t.pieces, [Piece::Thought("so".into())]);
        let answer = t.answer(Protocol::Anthropic);
        assert_eq!(
            answer.said,
            json!([{"type": "thinking", "thinking": "so", "signature": "sig"}, {"type": "tool_use", "id": "t", "name": "x", "input": {"n": 1}}])
        );
        assert_eq!((answer.end, answer.tokens), (End::Done, Tokens { input: Some(15), output: Some(9), cached: Some(10) }));
    }

    #[test]
    fn both_protocols_get_the_same_conversation() {
        let picture = Image { mime: "image/png".into(), bytes: vec![1] };
        let messages = [
            Message::User { text: "a".into(), images: vec![] },
            Message::User { text: "b".into(), images: vec![picture] },
            Message::Round { said: json!([]), results: vec![("t".into(), "ok".into(), false)] },
        ];
        let (m, tools) = (model(), [json!({"name": "x", "description": "d", "inputSchema": {"type": "object"}})]);
        let ask = Ask { model: &m, system: "s", messages: &messages, tools: &tools, most: None };
        let one = openai(&ask, Without::default());
        assert_eq!((one["messages"].as_array().unwrap().len(), &one["messages"][1]["content"][0]["text"]), (4, &json!("a\n\nb")));
        assert_eq!((&one["messages"][3]["role"], &one["tools"][0]["function"]["name"]), (&json!("tool"), &json!("x")));
        let two = anthropic(&ask, Without { images: true, tools: true, ..Default::default() });
        assert_eq!(two["messages"][0]["content"], json!([{"type": "text", "text": "a\n\nb"}]));
        assert!(two.get("tools").is_none() && two["max_tokens"] == OUTPUT && two["messages"][2]["content"][0]["type"] == "tool_result");
    }
}
