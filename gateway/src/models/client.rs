//! Calling an address somebody entered. The server must not become a way into the network it stands in: only public addresses
//! are called, whatever a name resolves to at that moment, and redirects are not followed. FAN_API_HOSTS names exceptions.
use std::{
    net::{IpAddr, SocketAddr},
    sync::LazyLock,
    time::Duration,
};

use futures_util::StreamExt;
use reqwest::{
    Client, Method, RequestBuilder, Response, Url,
    dns::{Addrs, Name, Resolve, Resolving},
};
use serde_json::Value;

use super::{Access, Message, Model, Protocol, Trouble, talk};
use crate::platform::net::is_public;

const CONNECT: Duration = Duration::from_secs(15);
/// Thinking models may be silent for long before the first word.
const SILENCE: Duration = Duration::from_secs(600);
const SHORT: Duration = Duration::from_secs(30);
const MOST: usize = 8 << 20;

#[derive(Debug)]
struct Blocked;
impl std::fmt::Display for Blocked {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("not a public address")
    }
}
impl std::error::Error for Blocked {}

/// The connection goes to exactly the addresses that were checked, so a name cannot mean something else a moment later.
struct PublicOnly;
impl Resolve for PublicOnly {
    fn resolve(&self, name: Name) -> Resolving {
        Box::pin(async move {
            let all: Vec<SocketAddr> = tokio::net::lookup_host((name.as_str(), 0)).await?.collect();
            let public: Vec<SocketAddr> = all.iter().copied().filter(|a| is_public(a.ip())).collect();
            if public.is_empty() && !all.is_empty() {
                return Err(Blocked.into());
            }
            Ok(Box::new(public.into_iter()) as Addrs)
        })
    }
}

fn client(anywhere: bool) -> &'static Client {
    fn build(anywhere: bool) -> Client {
        // No proxy of the server either: it would look up the name itself.
        let plain = Client::builder().no_proxy().redirect(reqwest::redirect::Policy::none()).connect_timeout(CONNECT).read_timeout(SILENCE);
        if anywhere { plain } else { plain.dns_resolver(PublicOnly) }.build().expect("a client can be made")
    }
    static PUBLIC: LazyLock<Client> = LazyLock::new(|| build(false));
    static ANYWHERE: LazyLock<Client> = LazyLock::new(|| build(true));
    if anywhere { &ANYWHERE } else { &PUBLIC }
}

fn parse(text: &str) -> Result<Url, Trouble> {
    let bad = |why: &str| Trouble::new("bad_address", why);
    let url = Url::parse(text.trim()).map_err(|e| bad(&e.to_string()))?;
    let ok = matches!(url.scheme(), "http" | "https") && url.host().is_some() && url.username().is_empty() && url.password().is_none();
    if ok && url.query().is_none() && url.fragment().is_none() { Ok(url) } else { Err(bad("")) }
}
pub fn same_host(a: &str, b: &str) -> bool {
    let of = |text: &str| parse(text).ok().map(|u| u.origin());
    of(a).is_some_and(|a| Some(a) == of(b))
}

impl Access {
    /// A request to `path`: below the address of the API or, when it begins with a slash, on the same host.
    pub(super) fn request(&self, method: Method, path: &str) -> Result<RequestBuilder, Trouble> {
        let base = parse(&self.base_url)?;
        let bad = |e: &dyn std::fmt::Display| Trouble::new("bad_address", e.to_string());
        let full = format!("{}/{path}", base.as_str().trim_end_matches('/'));
        let url = if path.starts_with('/') { base.join(path) } else { Url::parse(&full) }.map_err(|e| bad(&e))?;
        if url.origin() != base.origin() {
            return Err(bad(&""));
        }
        let host = url.host_str().unwrap_or_default().trim_end_matches('.').to_lowercase();
        let named = format!("{host}:{}", url.port_or_known_default().unwrap_or(0));
        let anywhere = self.hosts.iter().any(|h| *h == host || *h == named);
        let literal: Option<IpAddr> = host.trim_matches(['[', ']']).parse().ok();
        if !anywhere && literal.is_some_and(|ip| !is_public(ip)) {
            return Err(Trouble::new("api_blocked", ""));
        }
        let anthropic = self.protocol == Protocol::Anthropic;
        let mut request = client(anywhere).request(method, url);
        if anthropic {
            request = request.header("anthropic-version", "2023-06-01");
        }
        if anthropic && !self.key.is_empty() {
            request = request.header("x-api-key", &self.key);
        }
        // A balance is read with the usual header whatever the API speaks.
        if (!anthropic || path.starts_with('/')) && !self.key.is_empty() {
            request = request.bearer_auth(&self.key);
        }
        Ok(request)
    }

    pub(super) async fn send(&self, request: RequestBuilder) -> Result<Response, Trouble> {
        let response = request.send().await.map_err(|e| self.lost(e))?;
        let status = response.status();
        if status.is_success() {
            return Ok(response);
        }
        if status.is_redirection() {
            return Err(Trouble::new("api_moved", ""));
        }
        let wait =
            response.headers().get("retry-after").and_then(|v| v.to_str().ok()).and_then(|v| v.parse().ok()).map(Duration::from_secs);
        let body = tokio::time::timeout(SHORT, self.body(response, 256 << 10)).await.ok().and_then(Result::ok).unwrap_or_default();
        Err(self.refused(status.as_u16(), &String::from_utf8_lossy(&body), wait))
    }

    pub(super) async fn body(&self, response: Response, most: usize) -> Result<Vec<u8>, Trouble> {
        let mut stream = response.bytes_stream();
        let mut out = Vec::new();
        while let Some(chunk) = stream.next().await {
            out.extend_from_slice(&chunk.map_err(|e| self.lost(e))?);
            if out.len() > most {
                return Err(Trouble::new("api_broken", "too much"));
            }
        }
        Ok(out)
    }
    /// `None` when there is something else than JSON, such as a web page.
    pub(super) async fn get(&self, path: &str) -> Result<Option<Value>, Trouble> {
        let response = self.send(self.request(Method::GET, path)?.timeout(SHORT)).await?;
        Ok(serde_json::from_slice(&self.body(response, MOST).await?).ok())
    }

    pub(super) fn lost(&self, error: reqwest::Error) -> Trouble {
        let mut cause: Option<&dyn std::error::Error> = std::error::Error::source(&error);
        while let Some(e) = cause {
            if e.is::<Blocked>() {
                return Trouble::new("api_blocked", "");
            }
            cause = e.source();
        }
        let begun = error.is_body() || error.is_decode();
        let detail = self.tidy(&error.without_url().to_string());
        Trouble { again: Some(None), ..Trouble::new(if begun { "api_broken" } else { "api_unreachable" }, detail) }
    }

    /// What an error says, without anything that looks like a key.
    fn tidy(&self, text: &str) -> String {
        let text = if self.key.len() >= 6 { text.replace(&self.key, "***") } else { text.to_owned() };
        let words = text.split_inclusive([' ', '"', '\'', ',', '\n']);
        let clean: String = words.map(|w| if w.contains("sk-") || w.contains("***") { "*** " } else { w }).collect();
        clean.trim().chars().take(500).collect()
    }

    /// Also for an error that comes within an answer that had begun well: `status` is 200 then.
    pub(super) fn refused(&self, status: u16, text: &str, wait: Option<Duration>) -> Trouble {
        let value: Value = serde_json::from_str(text).unwrap_or_default();
        let said =
            ["/error/message", "/message", "/error", "/detail", "/msg"].iter().find_map(|p| value.pointer(p).and_then(Value::as_str));
        let page = text.trim_start().starts_with('<');
        let detail = self.tidy(said.unwrap_or(if page { "" } else { text }));
        let low = text.to_lowercase();
        let has = |words: &[&str]| words.iter().any(|w| low.contains(w));
        let empty = has(&[
            "insufficient_",
            "insufficient balance",
            "insufficient credit",
            "insufficient fund",
            "credit balance",
            "exceeded your current quota",
            "余额不足",
            "额度不足",
            "额度已用",
            "欠费",
        ]);
        let long = has(&[
            "context length",
            "context_length",
            "context window",
            "maximum context",
            "prompt is too long",
            "too many tokens",
            "input is too long",
        ]);
        let unknown =
            has(&["model_not_found", "model does not exist", "model not exist", "unknown model", "no available channel", "模型不存在"]);
        let (reason, again) = match status {
            402 => ("quota", None),
            ..500 if empty => ("quota", None),
            401 | 403 => ("bad_key", None),
            413 => ("too_long", None),
            ..500 if long => ("too_long", None),
            404 | 405 => ("no_model", None),
            429 => ("rate_limited", Some(wait)),
            _ if unknown => ("no_model", None),
            200 | 408 | 409 | 500.. => ("api_down", Some(wait)),
            _ => ("api_refused", None),
        };
        // What it says about a key may show part of it.
        let detail = if reason == "bad_key" || detail.is_empty() { format!("HTTP {status}") } else { detail };
        Trouble { again, ..Trouble::new(reason, detail) }
    }
}

/// The address as people copy it: with or without the version, or with the last part of a request.
pub(super) fn candidates(text: &str) -> Result<Vec<String>, Trouble> {
    let url = parse(text)?;
    let mut base = url.as_str().trim_end_matches('/').to_owned();
    for end in ["/chat/completions", "/audio/transcriptions", "/messages", "/models"] {
        base = base.strip_suffix(end).unwrap_or(&base).trim_end_matches('/').to_owned();
    }
    let last = base.rsplit('/').next().unwrap_or_default();
    let versioned = last.strip_prefix('v').is_some_and(|v| v.starts_with(|c: char| c.is_ascii_digit()));
    Ok(if versioned { vec![base] } else { vec![format!("{base}/v1"), base] })
}

fn models(list: &Value) -> Option<Vec<Model>> {
    let rows = list.get("data").or(list.get("models")).unwrap_or(list).as_array()?;
    let mut out: Vec<Model> = Vec::new();
    for row in rows.iter().take(2000) {
        let id = row["id"].as_str().or(row["name"].as_str()).or(row.as_str()).filter(|id| !id.is_empty() && id.len() <= 200);
        let Some(id) = id else { continue };
        let number = |paths: &[&str]| paths.iter().find_map(|p| row.pointer(p).and_then(Value::as_i64)).filter(|n| *n > 0);
        let among = |path: &str, what: &str| row.pointer(path).and_then(Value::as_array).map(|all| all.iter().any(|v| v == what));
        let name = row["display_name"].as_str().or(row["name"].as_str()).unwrap_or(id);
        out.push(Model {
            id: id.into(),
            name: name.chars().take(100).collect(),
            images: row
                .pointer("/capabilities/image_input/supported")
                .and_then(Value::as_bool)
                .or(among("/architecture/input_modalities", "image")),
            tools: among("/supported_parameters", "tools"),
            context: number(&["/context_length", "/max_input_tokens", "/context_window", "/max_model_len"]),
            output: number(&["/top_provider/max_completion_tokens", "/max_tokens", "/max_output_tokens"]),
            typed: false,
        });
    }
    out.sort_by_key(|m| m.id.to_lowercase());
    out.dedup_by(|a, b| a.id == b.id);
    Some(out)
}

/// Finds out where exactly the API is and which models it has. Without a list, the first typed one is asked one word.
pub async fn probe(access: &mut Access, typed: Option<&Model>) -> Result<(Vec<Model>, bool), Trouble> {
    let path = if access.protocol == Protocol::Anthropic { "models?limit=1000" } else { "models" };
    let all = candidates(&access.base_url)?;
    for base in &all {
        access.base_url.clone_from(base);
        match access.get(path).await {
            Ok(list) => {
                if let Some(found) = list.as_ref().and_then(models).filter(|m| !m.is_empty()) {
                    let stranger = Access { key: String::new(), ..access.clone() };
                    let open = !access.key.is_empty() && stranger.get(path).await.is_ok_and(|v| v.is_some());
                    return Ok((found, open));
                }
            }
            Err(t) if matches!(t.reason, "no_model" | "api_refused") => {}
            Err(t) => return Err(t),
        }
    }
    let Some(model) = typed else {
        access.base_url.clone_from(&all[0]);
        return Ok((vec![], true));
    };
    let mut last = Trouble::new("no_model", "");
    for base in &all {
        access.base_url.clone_from(base);
        let hello = [Message::User { text: "hi".into(), images: vec![] }];
        let ask = talk::Ask { model, system: "", messages: &hello, tools: &[], most: Some(16) };
        match talk::talk(access, &ask, &|_| {}).await {
            Ok(_) => return Ok((vec![], false)),
            Err(t) if t.reason == "no_model" => last = t,
            Err(t) => return Err(t),
        }
    }
    Err(last)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn access(hosts: &[&str]) -> Access {
        let hosts = hosts.iter().map(|h| (*h).to_owned()).collect();
        Access {
            protocol: Protocol::Openai,
            base_url: "https://a.example/v1".into(),
            key: "sk-secret-1".into(),
            hosts: std::sync::Arc::new(hosts),
        }
    }

    #[test]
    fn only_public_addresses_are_called() {
        let inside = "127.0.0.1 10.1.2.3 172.20.0.1 192.168.1.1 169.254.169.254 100.100.1.1 0.0.0.0 198.18.0.5 224.0.0.1 255.255.255.255 ::1 :: \
                      fe80::1 fd00::1 ::ffff:127.0.0.1 64:ff9b::7f00:1 2002:7f00:1::1 2001:db8::1 ff02::1";
        for ip in inside.split_whitespace() {
            assert!(!is_public(ip.parse().unwrap()), "{ip}");
        }
        for ip in ["1.1.1.1", "172.32.0.1", "100.128.0.1", "2606:4700::1111", "::ffff:8.8.8.8"] {
            assert!(is_public(ip.parse().unwrap()), "{ip}");
        }
    }

    #[tokio::test]
    async fn an_address_cannot_lead_inside() {
        let inside = ["127.0.0.1", "0x7f.1", "2130706433", "[::1]", "[::ffff:7f00:1]", "localhost", "localhost."];
        for host in inside {
            let call = Access { base_url: format!("http://{host}:1/v1"), ..access(&[]) };
            assert_eq!(call.get("models").await.unwrap_err().reason, "api_blocked", "{host}");
        }
        for (host, allowed) in [("127.0.0.1", "127.0.0.1"), ("localhost", "localhost:1")] {
            let call = Access { base_url: format!("http://{host}:1/v1"), ..access(&[allowed]) };
            assert_eq!(call.get("models").await.unwrap_err().reason, "api_unreachable");
        }
        assert_eq!(access(&["localhost:2"]).request(Method::GET, "//evil.example/x").unwrap_err().reason, "bad_address");
        for bad in ["ftp://a.example", "https://user:pw@a.example", "a.example", "https://a.example/v1?x=1"] {
            assert!(parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn addresses_are_understood_as_people_copy_them() {
        assert_eq!(candidates("https://a.example/v1/chat/completions").unwrap(), ["https://a.example/v1"]);
        assert_eq!(candidates("https://a.example/api/v3/").unwrap(), ["https://a.example/api/v3"]);
        assert_eq!(candidates("https://a.example").unwrap(), ["https://a.example/v1", "https://a.example"]);
        assert!(same_host("https://a.example/v1", "https://a.example"));
        assert!(!same_host("https://a.example", "https://b.example") && !same_host("https://a.example", "http://a.example"));
    }

    #[test]
    fn refusals_have_a_reason_and_no_key() {
        let of = |status, text: &str| access(&[]).refused(status, text, None);
        assert_eq!(of(401, r#"{"error":{"message":"Incorrect API key provided: sk-sec***-1"}}"#).detail, "HTTP 401");
        assert_eq!(of(403, r#"{"error":{"message":"用户额度不足"}}"#).reason, "quota");
        assert_eq!(of(400, r#"{"error":{"message":"This model's maximum context length is 8 tokens"}}"#).reason, "too_long");
        assert!(of(429, "{}").again.is_some() && of(503, "").again.is_some() && of(400, "{}").again.is_none());
        let shown = of(400, r#"{"message":"bad header sk-secret-1 here"}"#);
        assert_eq!((shown.reason, shown.detail.as_str()), ("api_refused", "bad header *** here"));
    }

    #[test]
    fn a_list_tells_what_a_model_can_do() {
        let list = serde_json::json!({"data": [
            {"id": "b", "architecture": {"input_modalities": ["text", "image"]}, "supported_parameters": ["max_tokens"], "context_length": 1000},
            {"id": "a", "display_name": "A", "capabilities": {"image_input": {"supported": false}}, "max_input_tokens": 5, "max_tokens": 6}]});
        let found = models(&list).unwrap();
        assert_eq!(
            (found[0].name.as_str(), found[0].images, found[0].tools, found[0].context, found[0].output),
            ("A", Some(false), None, Some(5), Some(6))
        );
        assert_eq!((found[1].images, found[1].tools, found[1].context), (Some(true), Some(false), Some(1000)));
        assert!(models(&serde_json::json!({"hello": 1})).is_none());
    }
}
