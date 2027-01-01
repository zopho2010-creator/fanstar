//! What people tell the administrators, and what they hear back.
use serde_json::{Value, json};

use super::store::{self, NewFeedback};
use crate::{
    chat,
    identity::{self, User},
    platform::{App, Fail, Res, Tx, not_found, push::Push},
    runs,
};

const MOST_PICTURES: i64 = 6;
/// So many in a day are enough for one person.
const A_DAY: i64 = 30;

pub struct Told<'a> {
    pub client_id: &'a str,
    pub kind: &'a str,
    pub text: &'a str,
    pub message_id: Option<&'a str>,
    pub device: Option<&'a str>,
    pub version: Option<&'a str>,
}

/// Sent twice it is still one.
pub async fn tell(app: &App, user: &User, told: &Told<'_>) -> Res<String> {
    let text = told.text.trim();
    if text.is_empty() || !["problem", "idea"].contains(&told.kind) {
        return Err(Fail::new(400, "bad_feedback", "请填写内容"));
    }
    let about = match told.message_id {
        Some(id) => Some(chat::readable(app, &user.id, id).await?),
        None => None,
    };
    let mut tx = Tx::begin(&app.db).await?;
    if let Some(id) = store::feedback_sent(&mut tx, &user.id, told.client_id).await? {
        return Ok(id);
    }
    if store::feedback_today(&mut tx, &user.id).await? >= A_DAY {
        return Err(Fail::new(429, "too_many", "今天提交的反馈过多，请明天再试"));
    }
    let run_id = match &about {
        Some(m) => runs::of_reply(&mut tx, &m.id).await?,
        None => None,
    };
    let new = NewFeedback {
        user_id: &user.id,
        client_id: told.client_id,
        kind: told.kind,
        text,
        message_id: about.as_ref().map(|m| m.id.as_str()),
        chat_id: about.as_ref().map(|m| m.chat_id.as_str()),
        run_id: run_id.as_deref(),
        device: told.device,
        version: told.version,
    };
    let id = store::add_feedback(&mut tx, &new).await?;
    for admin in identity::admins(&mut tx).await? {
        let (open, tag) = (format!("/admin/feedback/{id}"), id.clone());
        identity::tell(&mut tx, &admin, &Push { kind: "feedback", title: &format!("{}的反馈", user.display_name), text, open, tag })
            .await?;
    }
    tx.commit().await?;
    Ok(id)
}
/// One more picture for what they sent. `false`: there are enough, and it is not kept.
pub async fn add_picture(app: &App, user: &User, id: &str, blob: &str, mime: &str) -> Res<()> {
    let mut tx = Tx::begin(&app.db).await?;
    if !store::add_feedback_picture(&mut tx, id, &user.id, &json!([{"blob": blob, "mime": mime}]), MOST_PICTURES).await? {
        return Err(not_found());
    }
    tx.commit().await
}
/// Their own, or of anybody for an administrator: the file and what kind it is.
pub async fn picture(app: &App, user: &User, id: &str, n: usize) -> Res<(String, String)> {
    let found = one(app, id).await?;
    if found["user_id"] != user.id.as_str() {
        identity::check_admin(user)?;
    }
    let text = |name: &str| found["pictures"][n][name].as_str().map(str::to_owned).ok_or_else(not_found);
    Ok((text("blob")?, text("mime")?))
}
async fn one(app: &App, id: &str) -> Res<Value> {
    store::feedback(&app.db, id).await?.ok_or_else(not_found)
}
/// Where a picture is kept is nobody's business.
fn shown(mut row: Value) -> Value {
    row["pictures"] = json!(row["pictures"].as_array().map_or(0, Vec::len));
    row
}
pub async fn of_user(app: &App, user: &User) -> Res<Value> {
    let rows = store::feedback_list(&app.db, Some(&user.id), None).await?;
    Ok(json!({"items": rows.into_iter().map(shown).collect::<Vec<_>>()}))
}

// ---- for administrators

pub async fn all(app: &App, by: &User, state: &str) -> Res<Value> {
    identity::check_admin(by)?;
    let mut rows: Vec<Value> = store::feedback_list(&app.db, None, Some(state)).await?.into_iter().map(shown).collect();
    let ids: Vec<String> = rows.iter().filter_map(|r| r["user_id"].as_str()).map(str::to_owned).collect();
    let names = identity::names(&mut *app.db.acquire().await?, &ids).await?;
    for row in &mut rows {
        row["user"] = json!(row["user_id"].as_str().and_then(|id| names.get(id)));
    }
    Ok(json!({"items": rows}))
}
/// One of them with the message it is about.
pub async fn detail(app: &App, by: &User, id: &str) -> Res<Value> {
    identity::check_admin(by)?;
    let mut row = shown(one(app, id).await?);
    let conn = &mut *app.db.acquire().await?;
    let user_id = row["user_id"].as_str().unwrap_or_default().to_owned();
    row["user"] = json!(identity::names(conn, std::slice::from_ref(&user_id)).await?.get(&user_id));
    if let Some(message) = row["message_id"].as_str().map(str::to_owned) {
        row["message"] =
            json!(chat::any_message(conn, &message).await?.map(|m| json!({"seq": m.seq, "parts": m.parts, "recalled": m.recalled})));
    }
    Ok(row)
}
pub async fn waiting(app: &App) -> Res<i64> {
    store::feedback_waiting(&app.db).await
}
/// An answer reaches them as a notification; `done` can be taken back.
pub async fn answer(app: &App, by: &User, id: &str, reply: Option<&str>, done: Option<bool>) -> Res<()> {
    identity::check_admin(by)?;
    let old = one(app, id).await?;
    let reply = reply.map(str::trim).filter(|r| !r.is_empty());
    let mut tx = Tx::begin(&app.db).await?;
    store::answer_feedback(&mut tx, id, reply, done).await?;
    let user_id = old["user_id"].as_str().unwrap_or_default();
    let done_now = done == Some(true) && old["state"] != "done";
    if let Some(text) = reply.or(done_now.then_some("你的反馈已处理")) {
        let push = Push { kind: "feedback", title: "意见反馈", text, open: "/me/feedback".into(), tag: id.to_owned() };
        identity::tell(&mut tx, user_id, &push).await?;
    }
    tx.commit().await
}
