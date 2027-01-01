//! What was said in a voice message, written down by the service an administrator set for everybody.
//! Between people only when one of them asks for it; what goes to a Bot is written down on the way.
use std::time::Duration;

use base64::{Engine, engine::general_purpose::STANDARD};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{
    chat::{self, Actor, File},
    identity::{self, User},
    models::{self, Access},
    platform::{App, DAY, Fail, Res, Tx},
};

const SETTING: &str = "speech";
const A_DAY: i64 = 300;
/// A message waits so long for its words, then it goes without them.
const PATIENCE: Duration = Duration::from_secs(25);

/// As an administrator enters it. It belongs to the installation, not to whoever entered it.
#[derive(Deserialize)]
pub struct Draft {
    base_url: String,
    /// Left out when it stays as it was.
    key: Option<String>,
    model: String,
}
#[derive(Serialize, Deserialize)]
struct Service {
    base_url: String,
    model: String,
    /// Encrypted.
    key: Option<String>,
}
impl Service {
    fn key(&self, app: &App) -> Res<String> {
        let Some(key) = &self.key else { return Ok(String::new()) };
        app.vault.read(&STANDARD.decode(key).unwrap_or_default(), SETTING)
    }
}
async fn service(app: &App) -> Res<Option<Service>> {
    Ok(serde_json::from_value(identity::choice(app, SETTING).await?).ok())
}

/// `None`: turned off, and the key is forgotten. It is tried before it is kept; returned is what the service said when that settled nothing.
pub async fn choose(app: &App, user: &User, to: Option<Draft>) -> Res<Option<String>> {
    identity::check_admin(user)?;
    let Some(to) = to else {
        identity::set_choice(app, SETTING, &Value::Null).await?;
        return Ok(None);
    };
    let model = to.model.trim();
    if model.is_empty() || model.len() > 200 {
        return Err(Fail::new(400, "bad_model", "请填写模型"));
    }
    let old = service(app).await?;
    let key = match (models::new_key(to.key.as_deref(), &to.base_url, old.as_ref().map(|s| s.base_url.as_str()))?, old) {
        (None, Some(old)) => old.key(app)?,
        (key, _) => key.unwrap_or_default(),
    };
    let mut access = models::access_to(app, &to.base_url, key);
    let unsure = models::try_out(&mut access, model).await.map_err(|t| match t.reason {
        "no_model" => Fail { detail: Some(t.detail), ..Fail::new(409, "no_model", "地址或模型不存在") },
        _ => t.into(),
    })?;
    let key = if access.key.is_empty() { None } else { Some(STANDARD.encode(app.vault.seal(&access.key, SETTING)?)) };
    identity::set_choice(app, SETTING, &json!(Service { base_url: access.base_url, model: model.to_owned(), key })).await?;
    Ok(unsure)
}
/// As it was chosen, for administrators. The key does not leave the server.
pub async fn chosen(app: &App) -> Res<Value> {
    Ok(service(app).await?.map_or(Value::Null, |s| json!({"base_url": s.base_url, "model": s.model, "key": s.key.is_some()})))
}
/// Whether it works at all: pages offer it only then.
pub async fn ready(app: &App) -> Res<bool> {
    Ok(service(app).await?.is_some())
}
async fn means(app: &App) -> Res<Option<(Access, String)>> {
    let Some(service) = service(app).await? else { return Ok(None) };
    Ok(Some((models::access_to(app, &service.base_url, service.key(app)?), service.model)))
}

/// Everybody in the chat sees the words from now on.
pub async fn write_down(app: &App, user: &User, file_id: &str) -> Res<String> {
    let file = chat::readable_file(app, &user.id, file_id).await?;
    if file.seconds.is_none() {
        return Err(Fail::new(400, "invalid", "语音文件无效"));
    }
    listen(app, user, &file).await
}
async fn listen(app: &App, user: &User, file: &File) -> Res<String> {
    if let Some(text) = &file.text {
        return Ok(text.clone());
    }
    let text = hear(app, user, &file.mime, tokio::fs::read(app.files.path(&file.blob)).await?).await?;
    let mut tx = Tx::begin(&app.db).await?;
    let text = chat::write_down(&mut tx, file, &text).await?;
    tx.commit().await?;
    Ok(text)
}

async fn hear(app: &App, user: &User, mime: &str, bytes: Vec<u8>) -> Res<String> {
    let (access, model) = means(app).await?.ok_or_else(|| Fail::new(409, "no_speech", "管理员还没有设置语音转文字"))?;
    identity::limit(app, &format!("speech:{}", user.id), A_DAY, DAY).await?;
    let text = models::transcribe(&access, &model, mime, bytes).await?;
    if text.is_empty() { Err(Fail::new(409, "nothing_said", "未识别到语音内容")) } else { Ok(text) }
}
/// What somebody says instead of typing it. The recording is kept nowhere.
pub async fn dictate(app: &App, user: &User, mime: &str, bytes: Vec<u8>) -> Res<String> {
    let mime = chat::audio(mime).ok_or_else(|| Fail::new(400, "invalid", "语音文件无效"))?;
    hear(app, user, mime, bytes).await
}

/// Before recordings go to a chat with Bots. Whatever goes wrong here, the message is sent: the Bot gets the recording anyway.
pub(super) async fn before_bots(app: &App, user: &User, chats: &[String], voices: &[File]) -> Res<()> {
    if voices.is_empty() || !ready(app).await? {
        return Ok(());
    }
    let mut tx = Tx::begin(&app.db).await?;
    let mut bots = false;
    for id in chats {
        bots |= !chat::members_in(&mut tx, id, Actor::Bot).await?.is_empty();
    }
    drop(tx);
    if !bots {
        return Ok(());
    }
    let all = futures_util::future::join_all(voices.iter().map(|file| listen(app, user, file)));
    match tokio::time::timeout(PATIENCE, all).await {
        Ok(done) => {
            done.iter().filter_map(|r| r.as_ref().err()).for_each(|e| tracing::info!(code = e.code, "a recording was not written down"))
        }
        Err(_) => tracing::info!("a recording was not written down in time"),
    }
    Ok(())
}
