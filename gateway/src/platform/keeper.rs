//! The program that looks after this server where somebody's own computer is the server (`server/`): it starts and stops us, makes
//! backups and brings us up to date. Elsewhere there is none.
use std::time::Duration;

use axum::http::Method;
use serde_json::{Value, json};

use super::{App, Fail, Res};

/// `None` when nobody looks after this server.
pub async fn ask(app: &App, method: Method, path: &str, body: &Value) -> Res<Option<Value>> {
    let Some((at, key)) = &app.config.keeper else { return Ok(None) };
    let gone = || Fail::new(503, "keeper_gone", "服务器程序没有响应，请稍后重试");
    let http = reqwest::Client::builder().no_proxy().timeout(Duration::from_secs(45)).build().map_err(Fail::broken)?;
    let asked = http.request(method, format!("{at}{path}")).header("x-key", key).header("content-type", "application/json");
    let answer = asked.body(body.to_string()).send().await.map_err(|_| gone())?;
    let fine = answer.status().is_success();
    let said: Value = serde_json::from_slice(&answer.bytes().await.map_err(|_| gone())?).unwrap_or_else(|_| json!({}));
    if fine {
        return Ok(Some(said));
    }
    Err(Fail::new(400, "keeper_refused", said["message"].as_str().unwrap_or("操作失败，请重试").to_owned()))
}
