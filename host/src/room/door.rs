//! The only way out of a room. What comes through it is answered here, outside: the model with the login of the owner, which is
//! never inside, and fan's own tools. Nothing else of the network or of this computer can be reached.
use std::{convert::Infallible, sync::Arc, time::Duration};

use http_body_util::{BodyExt, Full, Limited, StreamBody, combinators::UnsyncBoxBody};
use hyper::{
    Method, Request, Response, StatusCode,
    body::{Bytes, Frame, Incoming},
    header::{AUTHORIZATION, CONTENT_LENGTH, CONTENT_TYPE, HOST, HeaderMap, HeaderName, HeaderValue, TRANSFER_ENCODING},
    service::service_fn,
};
use hyper_util::rt::{TokioIo, TokioTimer};
use serde_json::Value;
use tokio::{
    io::{AsyncRead, AsyncWrite},
    sync::Mutex,
};

use super::{Ask, Provider, Renew};
use crate::tools::Tools;

type Body = UnsyncBoxBody<Bytes, String>;
/// Pictures go along in a question.
const MOST: usize = 64 << 20;

pub struct Door {
    pub ask: Ask,
    pub renew: Renew,
    /// Several questions may find the login too old at once: one renews it.
    pub renewing: Mutex<()>,
    pub tools: Mutex<Tools>,
    pub http: reqwest::Client,
    /// The first part of every path. Other programs of this computer can find the port, but not this.
    pub word: String,
}

fn plain(status: StatusCode, said: impl Into<String>) -> Response<Body> {
    let body = Full::new(Bytes::from(said.into())).map_err(|never: Infallible| match never {}).boxed_unsync();
    let mut answer = Response::new(body);
    *answer.status_mut() = status;
    answer
}
/// Those of one connection only, and whatever could say who somebody is: that is added here.
fn passes(name: &HeaderName) -> bool {
    let kept = [AUTHORIZATION, HOST, CONTENT_LENGTH, TRANSFER_ENCODING];
    !kept.contains(name)
        && !["connection", "keep-alive", "upgrade", "te", "trailer", "cookie", "x-api-key", "proxy-authorization"].contains(&name.as_str())
}

impl Door {
    pub async fn serve(self: Arc<Self>, through: impl AsyncRead + AsyncWrite + Unpin + Send + 'static) {
        let door = self.clone();
        let answer = service_fn(move |request| {
            let door = door.clone();
            async move { Ok::<_, Infallible>(door.answer(request).await) }
        });
        let mut http = hyper::server::conn::http1::Builder::new();
        let _ = http
            .timer(TokioTimer::new())
            .header_read_timeout(Duration::from_secs(600))
            .serve_connection(TokioIo::new(through), answer)
            .await;
    }

    async fn answer(&self, request: Request<Incoming>) -> Response<Body> {
        let path = request.uri().path_and_query().map_or("", |p| p.as_str()).to_owned();
        let Some(rest) = path.strip_prefix('/').and_then(|p| p.strip_prefix(&*self.word)).and_then(|p| p.strip_prefix('/')) else {
            return plain(StatusCode::NOT_FOUND, "");
        };
        match rest.strip_prefix("model").filter(|r| r.starts_with('/')) {
            Some(path) => self.model(path, request).await.unwrap_or_else(|why| {
                tracing::warn!("a room got no answer: {why}");
                plain(StatusCode::BAD_GATEWAY, why)
            }),
            None if rest == "tools" => self.tool(request).await,
            None => plain(StatusCode::NOT_FOUND, ""),
        }
    }

    async fn send(
        &self,
        provider: &Provider,
        path: &str,
        method: &Method,
        kept: &HeaderMap,
        body: &Bytes,
    ) -> Result<reqwest::Response, String> {
        let mut headers = kept.clone();
        for (name, value) in &provider.headers {
            headers.insert(HeaderName::from_static(name), HeaderValue::from_str(value).map_err(|_| "登录信息无效")?);
        }
        let url = format!("{}{path}", provider.base.trim_end_matches('/'));
        let asked = self.http.request(method.clone(), url).headers(headers).body(body.clone()).send().await;
        asked.map_err(|e| format!("无法连接模型服务：{}", e.without_url()))
    }
    async fn model(&self, path: &str, request: Request<Incoming>) -> Result<Response<Body>, String> {
        let mut provider = (self.ask)()?;
        let bare = path.split('?').next().unwrap_or_default();
        if !provider.paths.contains(&bare) {
            tracing::info!("a room asked for {bare}, which it does not get");
            return Ok(plain(StatusCode::NOT_FOUND, ""));
        }
        let (head, body) = request.into_parts();
        let body = Limited::new(body, MOST).collect().await.map_err(|e| e.to_string())?.to_bytes();
        let kept: HeaderMap = head.headers.into_iter().filter_map(|(n, v)| Some((n?, v))).filter(|(n, _)| passes(n)).collect();
        let mut said = self.send(&provider, path, &head.method, &kept, &body).await?;
        if said.status() == StatusCode::UNAUTHORIZED {
            let _turn = self.renewing.lock().await;
            let mut newer = (self.ask)()?;
            if newer.headers == provider.headers {
                (self.renew)().await;
                newer = (self.ask)()?;
            }
            if newer.headers != provider.headers {
                provider = newer;
                said = self.send(&provider, path, &head.method, &kept, &body).await?;
            }
        }
        let mut answer = Response::builder().status(said.status());
        if let Some(headers) = answer.headers_mut() {
            headers.extend(said.headers().iter().filter(|(n, _)| passes(n)).map(|(n, v)| (n.clone(), v.clone())));
        }
        let (send, receive) = tokio::sync::mpsc::channel::<Result<Frame<Bytes>, String>>(8);
        tokio::spawn(async move {
            loop {
                let part = match said.chunk().await {
                    Ok(Some(part)) => Ok(Frame::data(part)),
                    Ok(None) => break,
                    Err(e) => Err(e.without_url().to_string()),
                };
                let last = part.is_err();
                if send.send(part).await.is_err() || last {
                    break;
                }
            }
        });
        let parts = futures_util::stream::unfold(receive, |mut receive| async { receive.recv().await.map(|part| (part, receive)) });
        answer.body(StreamBody::new(parts).boxed_unsync()).map_err(|e| e.to_string())
    }

    /// The Model Context Protocol, one message a request.
    async fn tool(&self, request: Request<Incoming>) -> Response<Body> {
        if request.method() != Method::POST {
            return plain(StatusCode::METHOD_NOT_ALLOWED, "");
        }
        let Ok(body) = Limited::new(request.into_body(), MOST).collect().await else { return plain(StatusCode::PAYLOAD_TOO_LARGE, "") };
        let Ok(message) = serde_json::from_slice::<Value>(&body.to_bytes()) else { return plain(StatusCode::BAD_REQUEST, "") };
        let Some(said) = self.tools.lock().await.answer(&message).await else { return plain(StatusCode::ACCEPTED, "") };
        let mut answer = plain(StatusCode::OK, said.to_string());
        answer.headers_mut().insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
        answer
    }
}
