//! The one stream every page keeps open. A page says which versions it has; it gets everything newer, then whatever changes.
//!
//! Reconnecting, waking up and ordinary updates are the same code: compare versions, send the newest state. A lost notice only
//! means the regular comparison finds the change a little later.
use std::{
    collections::{BTreeMap, BTreeSet},
    time::Duration,
};

use axum::{
    body::{Body, Bytes},
    http::header,
    response::{IntoResponse, Response},
};
use serde_json::{Value, json};
use tokio::{sync::mpsc, time::Instant};
use tokio_stream::{StreamExt, wrappers::ReceiverStream};

use crate::{
    chat,
    collab::{news, speech},
    identity,
    platform::{
        App, Res,
        bus::{Ear, GAP},
        db::{Scope, heads},
        now,
    },
};

const PING: Duration = Duration::from_secs(20);
const COMPARE: Duration = Duration::from_secs(60);
/// A new page gets 30 messages of the 12 newest chats and one of the others.
const RECENT_CHATS: usize = 12;
const RECENT: i64 = 30;
const LAST: i64 = 1;

pub struct Reader {
    pub user_id: String,
    pub login_id: String,
    pub user_rev: i64,
    pub chat_revs: BTreeMap<String, i64>,
}

struct Page {
    reader: Reader,
    chats: BTreeSet<String>,
    ear: Ear,
    /// The last message sent of each chat, to see how long a new one took.
    last: BTreeMap<String, i64>,
    out: mpsc::Sender<Bytes>,
}

/// The page is gone.
struct Gone;
enum End {
    Gone,
    Failed,
}
impl From<Gone> for End {
    fn from(_: Gone) -> Self {
        Self::Gone
    }
}
impl From<crate::platform::Fail> for End {
    fn from(_: crate::platform::Fail) -> Self {
        Self::Failed
    }
}

impl Page {
    async fn send(&self, kind: &str, mut data: Value) -> Result<(), Gone> {
        data["type"] = json!(kind);
        self.write(&data.to_string()).await
    }
    async fn write(&self, event: &str) -> Result<(), Gone> {
        self.out.send(format!("data: {event}\n\n").into()).await.map_err(|_| Gone)
    }

    /// Listen to new chats before reading them, so nothing falls in between.
    async fn follow(&mut self, app: &App) -> Res<Vec<String>> {
        let chats: BTreeSet<String> = chat::of_user(app, &self.reader.user_id).await?.into_iter().collect();
        let new: Vec<String> = chats.difference(&self.chats).cloned().collect();
        for id in &new {
            self.ear.follow(format!("chat:{id}"));
        }
        for id in self.chats.difference(&chats) {
            self.ear.leave(&format!("chat:{id}"));
            self.reader.chat_revs.remove(id);
        }
        self.chats = chats;
        Ok(new)
    }

    async fn news(&mut self, app: &App, changed: &BTreeSet<String>) -> Result<(), End> {
        let all = changed.contains(GAP);
        let mut due: Vec<String> = changed.iter().filter_map(|key| key.strip_prefix("chat:")).map(str::to_owned).collect();
        if all || changed.iter().any(|key| key.starts_with("user:")) {
            due.extend(self.follow(app).await?);
            let data = news::of_user(app, &self.reader.user_id, self.reader.user_rev).await?;
            let rev = data["rev"].as_i64().unwrap_or(0);
            if rev != self.reader.user_rev {
                self.reader.user_rev = rev;
                self.send("user", data).await?;
            }
        }
        if all {
            let ids: Vec<String> = self.chats.iter().cloned().collect();
            let heads = heads(&app.db, Scope::Chat, &ids).await?;
            due = ids.into_iter().filter(|id| self.reader.chat_revs.get(id) != heads.get(id)).collect();
        }
        due.retain(|id| self.chats.contains(id));
        due.sort();
        due.dedup();
        if due.len() > RECENT_CHATS {
            due = chat::newest_first(app, &due).await?;
        }
        for (i, id) in due.iter().enumerate() {
            let since = self.reader.chat_revs.get(id).copied().unwrap_or(0);
            let first = if i < RECENT_CHATS { RECENT } else { LAST };
            let Some(told) = news::tell_chat(app, id, &self.reader.user_id, since, first).await? else { continue };
            if told.rev != since {
                self.reader.chat_revs.insert(id.clone(), told.rev);
                self.time(app, id, &told);
                self.write(&told.text).await?;
            }
        }
        Ok(())
    }

    fn time(&mut self, app: &App, id: &str, told: &news::Told) {
        if let Some(before) = self.last.insert(id.to_owned(), told.last_seq) {
            for (_, at) in told.messages.iter().filter(|(seq, _)| *seq > before) {
                app.stats.took("messages", now() - at);
            }
        }
    }

    async fn run(mut self, app: App) -> Result<(), End> {
        let _open = app.stats.open();
        let user = &self.reader.user_id;
        let own = [format!("user:{user}"), format!("login:{user}")];
        own.into_iter().for_each(|key| self.ear.follow(key));
        let mut changed = BTreeSet::from([GAP.to_owned()]);
        let mut compared = Instant::now();
        let mut first = true;
        while !app.hub.closing() {
            let mut expires_at = None;
            if changed.iter().any(|key| !key.starts_with("chat:")) {
                let Some(user) = identity::still_here(&app, &self.reader.login_id).await? else {
                    return Ok(self.send("signed_out", json!({})).await?);
                };
                expires_at = Some(user.expires_at);
            }
            self.news(&app, &changed).await?;
            if first {
                self.send(
                    "ready",
                    json!({"lines": identity::lines(&app).await?, "motion": identity::motion(&app).await?, "speech": speech::ready(&app).await?, "expires_at": expires_at}),
                )
                .await?; // everything there was has been sent
                first = false;
            }
            changed = tokio::select! {
                changed = self.ear.wait(PING) => changed,
                () = self.out.closed() => return Ok(()),
            };
            if changed.is_empty() {
                self.out.send(": ping\n\n".into()).await.map_err(|_| Gone)?;
            }
            if compared.elapsed() > COMPARE {
                compared = Instant::now();
                changed.insert(GAP.to_owned());
            }
        }
        Ok(())
    }
}

/// When anything goes wrong the stream just ends: the page connects again and says what it has.
pub fn respond(app: App, reader: Reader) -> Response {
    let (out, lines) = mpsc::channel(16);
    let page = Page { reader, chats: BTreeSet::new(), ear: app.hub.ear(), last: BTreeMap::new(), out };
    tokio::spawn(page.run(app));
    let body = Body::from_stream(ReceiverStream::new(lines).map(Ok::<_, std::convert::Infallible>));
    ([(header::CONTENT_TYPE, "text/event-stream"), (header::HeaderName::from_static("x-accel-buffering"), "no")], body).into_response()
}
