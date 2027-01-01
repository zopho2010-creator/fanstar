//! Notifications for closed pages and apps. They are written in the transaction of the event itself and sent by whichever gateway
//! is free, each device by its own service.
mod vendors;

use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use serde_json::{Value, json};
use sqlx::PgExecutor;
use web_push_native::{
    Auth,
    jwt_simple::algorithms::{ECDSAP256PublicKeyLike, ES256KeyPair},
    p256::PublicKey,
};

use super::{App, DAY, Fail, MINUTE, Res, Tx, new_id, now, q, qa, qs};
use vendors::{LIFE, Notice, Sent};
pub use vendors::{Senders, Vendors};

/// `kind` is what a user can switch off, see `identity::tell`; `open` is the page to go to; `tag` replaces an earlier notice about the same thing.
pub struct Push<'a> {
    pub kind: &'a str,
    pub title: &'a str,
    pub text: &'a str,
    pub open: String,
    pub tag: String,
}

/// Whoever has a device that wants notifications gets it; `identity::tell` asks first whether they want this kind.
pub async fn push(tx: &mut Tx, user_id: &str, push: &Push<'_>) -> Res<()> {
    let text: String = push.text.chars().take(160).collect();
    let payload = json!({"title": push.title, "text": text, "open": push.open, "tag": push.tag});
    let sql = "INSERT INTO pushes (id, user_id, payload, created_at) SELECT $1, $2, $3, $4 WHERE EXISTS (SELECT 1 FROM push_targets WHERE user_id = $2)";
    if q!(sql, new_id("p"), user_id, payload, now()).execute(&mut **tx).await?.rows_affected() > 0 {
        tx.tell("push", "all");
    }
    Ok(())
}

/// The key pair this installation signs with, made at the first use.
pub async fn keys(db: &super::Db) -> Res<ES256KeyPair> {
    let read = async || -> Res<Option<Value>> { Ok(qs!("SELECT value FROM settings WHERE name = 'push_key'").fetch_optional(db).await?) };
    let stored = match read().await? {
        Some(stored) => stored,
        None => {
            let made = json!(URL_SAFE_NO_PAD.encode(ES256KeyPair::generate().to_bytes()));
            q!("INSERT INTO settings (name, value) VALUES ('push_key', $1) ON CONFLICT DO NOTHING", &made).execute(db).await?;
            read().await?.unwrap_or(made)
        }
    };
    let bytes = URL_SAFE_NO_PAD.decode(stored.as_str().unwrap_or_default()).map_err(Fail::broken)?;
    ES256KeyPair::from_bytes(&bytes).map_err(Fail::broken)
}

/// What a browser needs to subscribe.
pub async fn public_key(db: &super::Db) -> Res<String> {
    Ok(URL_SAFE_NO_PAD.encode(keys(db).await?.public_key().public_key().to_bytes_uncompressed()))
}

fn allowed(app: &App, address: &str) -> bool {
    let Ok(url) = reqwest::Url::parse(address) else { return false };
    let host = url.host_str().unwrap_or_default();
    (url.scheme() == "https" || host == "127.0.0.1")
        && app.config.push_hosts.iter().any(|h| h == host || (h.starts_with('.') && host.ends_with(h.as_str())))
}

/// `address` is what the browser or the phone's service calls this device. A login has one: a new one replaces it.
pub async fn subscribe(app: &App, user_id: &str, login_id: &str, kind: &str, address: &str, keys: &Value) -> Res<()> {
    let good = match kind {
        "web" => allowed(app, address) && parse_keys(keys).is_some(),
        "apple" => (32..=400).contains(&address.len()) && address.chars().all(|c| c.is_ascii_hexdigit()),
        _ => !address.is_empty() && address.chars().all(|c| c.is_ascii_graphic()),
    };
    match app.config.vendors.on(kind) {
        Some(true) if good => {}
        Some(false) => return Err(Fail::new(409, "push_off", "服务器未开通该类手机的通知")),
        _ => return Err(Fail::new(400, "bad_push", "这台设备的通知服务不支持")),
    }
    let mut tx = Tx::begin(&app.db).await?;
    q!("DELETE FROM push_targets WHERE login_id = $1 AND address <> $2", login_id, address).execute(&mut *tx).await?;
    q!(
        "INSERT INTO push_targets (address, kind, user_id, login_id, keys, created_at) VALUES ($1, $6, $2, $3, $4, $5) \
        ON CONFLICT (address) DO UPDATE SET kind = $6, user_id = $2, login_id = $3, keys = $4",
        address,
        user_id,
        login_id,
        keys,
        now(),
        kind
    )
    .execute(&mut *tx)
    .await?;
    tx.commit().await
}

pub async fn unsubscribe(app: &App, user_id: &str, address: &str) -> Res<()> {
    q!("DELETE FROM push_targets WHERE address = $1 AND user_id = $2", address, user_id).execute(&app.db).await?;
    Ok(())
}

/// How many people have a page in front of them.
pub async fn people_here(app: &App) -> Res<i64> {
    Ok(qs!("SELECT count(DISTINCT user_id) FROM presence WHERE until > $1", now()).fetch_one(&app.db).await?)
}

/// Which of these users currently have a visible page.
pub async fn online_among(conn: &mut super::Conn, user_ids: &[String]) -> Res<std::collections::HashSet<String>> {
    if user_ids.is_empty() {
        return Ok(Default::default());
    }
    let rows: Vec<String> =
        qs!("SELECT DISTINCT user_id FROM presence WHERE user_id = ANY($1) AND until > $2", user_ids, now()).fetch_all(&mut *conn).await?;
    Ok(rows.into_iter().collect())
}

/// Logins that ended take their notifications along.
pub async fn forget_logins(db: impl PgExecutor<'_>, login_ids: &[String]) -> Res<()> {
    q!("DELETE FROM push_targets WHERE login_id = ANY($1)", login_ids).execute(db).await?;
    Ok(())
}

/// Pending notices and presence of an account that is gone.
pub async fn forget_user(tx: &mut Tx, user_id: &str) -> Res<()> {
    q!("DELETE FROM pushes WHERE user_id = $1", user_id).execute(&mut **tx).await?;
    q!("DELETE FROM presence WHERE user_id = $1", user_id).execute(&mut **tx).await?;
    Ok(())
}

/// A page in front says so again and again; while one does, the system shows no notification.
/// Returns `true` when this user's overall online status changed (offline <-> online).
pub async fn seen(app: &App, user_id: &str, page_id: &str, visible: bool) -> Res<bool> {
    let t = now();
    let before: bool =
        qs!("SELECT EXISTS (SELECT 1 FROM presence WHERE user_id = $1 AND until > $2)", user_id, t).fetch_one(&app.db).await?;
    let until = if visible { t + 40_000 } else { 0 };
    q!("INSERT INTO presence (page_id, user_id, until) VALUES ($1, $2, $3) ON CONFLICT (page_id) DO UPDATE SET until = $3 WHERE presence.user_id = $2",
        page_id, user_id, until).execute(&app.db).await?;
    let after: bool =
        qs!("SELECT EXISTS (SELECT 1 FROM presence WHERE user_id = $1 AND until > $2)", user_id, t).fetch_one(&app.db).await?;
    Ok(before != after)
}

pub async fn tidy(app: &App) -> Res<()> {
    q!("DELETE FROM presence WHERE until < $1", now() - DAY).execute(&app.db).await?;
    q!("DELETE FROM pushes WHERE created_at < $1", now() - 10 * MINUTE).execute(&app.db).await?;
    Ok(())
}

fn parse_keys(keys: &Value) -> Option<(PublicKey, Auth)> {
    let bytes = |name: &str| URL_SAFE_NO_PAD.decode(keys.get(name)?.as_str()?.trim_end_matches('=')).ok();
    let (key, auth) = (bytes("p256dh")?, bytes("auth")?);
    Some((PublicKey::from_sec1_bytes(&key).ok()?, Auth::try_from(auth.as_slice()).ok()?))
}

/// Send what is due. Returns when there is nothing left.
pub async fn work(app: &App, senders: &Senders) -> Res<()> {
    let signer = keys(&app.db).await?;
    loop {
        let next: Option<(String, String, Value, i64)> = qa!(
            "UPDATE pushes SET leased_until = $1 WHERE id = (SELECT id FROM pushes WHERE leased_until < $2 ORDER BY id LIMIT 1 FOR UPDATE SKIP LOCKED) \
             RETURNING id, user_id, payload, created_at", now() + MINUTE, now()).fetch_optional(&app.db).await?;
        let Some((id, user_id, payload, created_at)) = next else { return Ok(()) };
        let here: bool =
            qs!("SELECT EXISTS (SELECT 1 FROM presence WHERE user_id = $1 AND until > $2)", &user_id, now()).fetch_one(&app.db).await?;
        let mut again = false;
        if !here && created_at > now() - LIFE {
            let notice: Notice = serde_json::from_value(payload)?;
            let targets: Vec<(String, String, Value)> =
                qa!("SELECT kind, address, keys FROM push_targets WHERE user_id = $1", user_id).fetch_all(&app.db).await?;
            for (kind, address, keys) in targets {
                match senders.send(&app.config, &signer, &kind, &address, &keys, &notice).await {
                    Sent::Done => {}
                    Sent::Gone => {
                        q!("DELETE FROM push_targets WHERE address = $1", address).execute(&app.db).await?;
                    }
                    Sent::Later(why) => {
                        tracing::warn!("{kind} push failed: {why}");
                        again = true;
                    }
                    Sent::Refused(why) => tracing::warn!("{kind} push refused: {why}"),
                }
            }
        }
        // A notice that failed stays; its lease runs out and it is tried again, for ten minutes. The tag keeps it from showing twice.
        if !again {
            q!("DELETE FROM pushes WHERE id = $1", id).execute(&app.db).await?;
        }
    }
}
