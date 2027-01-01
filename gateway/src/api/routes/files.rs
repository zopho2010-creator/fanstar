use std::{io, time::Duration};

use axum::{
    Router,
    body::{Body as RawBody, Bytes},
    extract::{Path, Query, State},
    http::{HeaderMap, header},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use base64::{Engine, engine::general_purpose::STANDARD};
use futures_util::{StreamExt, stream};
use serde::Deserialize;
use serde_json::{Value, json};

use super::{
    super::web::{Done, Me, reply},
    Id, S,
};
use crate::{
    chat::{self, Upload},
    collab::speech,
    machines,
    platform::{App, Fail, Res, not_found},
};

pub(super) fn routes() -> Router<App> {
    Router::new()
        .route("/files", post(upload))
        .route("/files/{id}", get(download))
        .route("/files/{id}/text", post(write_down))
        .route("/speech", post(dictate))
}

#[derive(Deserialize)]
struct NewFile {
    chat_id: String,
    name: String,
    width: Option<i32>,
    height: Option<i32>,
    /// The length of a recording.
    seconds: Option<i32>,
}
/// The body is the file itself.
async fn write_down(State(app): S, Me(user): Me, Path(id): Id) -> Done {
    reply(json!({"text": speech::write_down(&app, &user, &id).await?}))
}
/// The body is the recording. What was said comes back, nothing is stored.
async fn dictate(State(app): S, Me(user): Me, headers: HeaderMap, body: RawBody) -> Done {
    let mime = headers.get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).unwrap_or_default();
    let bytes = axum::body::to_bytes(body, 20 << 20).await.map_err(|_| Fail::new(413, "file_too_large", "文件不能超过 20 MB"))?;
    reply(json!({"text": speech::dictate(&app, &user, mime, bytes.into()).await?}))
}
async fn upload(State(app): S, Me(user): Me, Query(q): Query<NewFile>, headers: HeaderMap, body: RawBody) -> Done {
    let mime = headers.get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).unwrap_or_default();
    let side = |v: Option<i32>| v.filter(|v| (1..=100_000).contains(v));
    let file = Upload { chat_id: &q.chat_id, name: &q.name, mime, width: side(q.width), height: side(q.height), seconds: q.seconds };
    reply(chat::upload(&app, &user.id, file, body.into_data_stream()).await?)
}
#[derive(Deserialize)]
pub struct How {
    /// A small picture is enough.
    #[serde(default)]
    small: bool,
    /// Only the file itself, also when the computer that has it is away.
    #[serde(default)]
    full: bool,
}
async fn download(State(app): S, Me(user): Me, Path(id): Id, Query(how): Query<How>) -> Res<Response> {
    hand_over(&app, &chat::readable_file(&app, &user.id, &id).await?, &how).await
}
/// Whoever calls this knows that they may have it.
pub async fn hand_over(app: &App, file: &chat::File, how: &How) -> Res<Response> {
    if let (Some(machine), Some(held)) = (&file.machine_id, &file.held) {
        let small = async |cache| send_file(app, &file.blob, "image/jpeg", cache, Some(&file.name)).await;
        if how.small && !file.blob.is_empty() {
            return small("private, max-age=86400").await;
        }
        return match relay_held(app, machine, held, &file.name, &file.mime, how.full).await {
            Err(_) if !how.full && !file.blob.is_empty() => small("no-store").await,
            Err(fail) if fail.code == "machine_offline" => Err(Fail::new(409, "machine_offline", "电脑离线，暂时无法下载")),
            answer => answer,
        };
    }
    send_file(app, &file.blob, &file.mime, "private, max-age=86400", Some(&file.name)).await
}

/// One answer of the computer. While a file is on its way the connection may break: the piece is asked for again.
async fn piece(app: &App, machine_id: &str, op: &str, args: &Value) -> Res<(Value, Vec<u8>)> {
    let mut tries = 0;
    loop {
        let machine = machines::get(app, machine_id).await?;
        match machines::ask(app, &machine, op, args.clone()).await {
            Err(fail) if tries < 10 && args["from"] != 0 && ["machine_offline", "machine_silent"].contains(&&*fail.code) => tries += 1,
            Err(fail) => return Err(fail),
            Ok(mut got) => {
                let data = STANDARD.decode(got["data"].take().as_str().unwrap_or_default()).map_err(Fail::broken)?;
                return Ok((got, data));
            }
        }
        tokio::time::sleep(Duration::from_secs(3)).await;
    }
}
/// From the computer to whoever asked, piece by piece; nothing of it is stored here. `about`: name and kind, if the computer does
/// not say them.
pub async fn relay(
    app: &App,
    machine_id: &str,
    op: &'static str,
    mut args: Value,
    about: Option<(&str, &str)>,
    download: bool,
) -> Res<Response> {
    args["from"] = json!(0);
    let (got, first) = piece(app, machine_id, op, &args).await?;
    let text = |name: &str| got[name].as_str().unwrap_or_default();
    // A computer program from before files came in pieces sends everything at once and no size.
    let (here, size) = (first.len() as u64, got["size"].as_u64().unwrap_or(first.len() as u64));
    args["stamp"] = got["stamp"].clone();
    let rest = stream::try_unfold((app.clone(), machine_id.to_owned(), args, here), move |(app, machine, mut args, from)| async move {
        if from >= size {
            return Ok(None);
        }
        args["from"] = json!(from);
        let (_, data) = piece(&app, &machine, op, &args).await.map_err(|f| io::Error::other(f.message))?;
        if data.is_empty() {
            return Err(io::Error::other("the file ends too early"));
        }
        let next = from + data.len() as u64;
        Ok(Some((Bytes::from(data), (app, machine, args, next))))
    });
    let body = RawBody::from_stream(stream::once(async { Ok(Bytes::from(first)) }).chain(rest));
    let length = [(header::CONTENT_LENGTH, size.to_string())];
    let (name, mime) = about.unwrap_or((text("name"), text("mime")));
    Ok((length, file_headers(name, mime, "no-store", download), body).into_response())
}
pub async fn relay_held(app: &App, machine_id: &str, held: &str, name: &str, mime: &str, download: bool) -> Res<Response> {
    relay(app, machine_id, "sent.read", json!({"held": held}), Some((name, mime)), download).await
}

/// Only pictures and PDF open in the page; anything else is handed over as a download and never runs here.
pub fn file_headers(name: &str, mime: &str, cache: &str, download: bool) -> [(header::HeaderName, String); 4] {
    let pdf = mime == "application/pdf"; // the browser's own viewer does not start in a sandbox
    let shown = !download && (pdf || chat::IMAGES.contains(&mime));
    let encoded: String = name
        .bytes()
        .map(|b| if b.is_ascii_alphanumeric() || b"-._~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") })
        .collect();
    let csp = if pdf { "default-src 'none'; style-src 'unsafe-inline'" } else { "default-src 'none'; style-src 'unsafe-inline'; sandbox" };
    [
        (header::CONTENT_TYPE, if shown { mime } else { "application/octet-stream" }.into()),
        (header::CONTENT_DISPOSITION, format!("{}; filename*=UTF-8''{encoded}", if shown { "inline" } else { "attachment" })),
        (header::CACHE_CONTROL, cache.into()),
        (header::CONTENT_SECURITY_POLICY, csp.into()),
    ]
}
pub async fn send_file(app: &App, key: &str, mime: &str, cache: &str, name: Option<&str>) -> Res<Response> {
    let file = tokio::fs::File::open(app.files.path(key)).await.map_err(|_| not_found())?;
    let size = file.metadata().await?.len();
    let body = RawBody::from_stream(tokio_util::io::ReaderStream::new(file));
    let length = [(header::CONTENT_LENGTH, size.to_string())];
    Ok(match name {
        Some(name) => (length, file_headers(name, mime, cache, false), body).into_response(),
        None => (length, [(header::CONTENT_TYPE, mime.to_owned()), (header::CACHE_CONTROL, cache.to_owned())], body).into_response(),
    })
}
