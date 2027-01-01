//! The connection a computer keeps open. Everything it needs is in the database, so it may be connected to any gateway, and the
//! connection may break at any moment: both sides then tell each other again how things are.
use std::{collections::BTreeMap, time::Duration};

use axum::{
    extract::{
        Path, State, WebSocketUpgrade,
        ws::{Message, WebSocket},
    },
    http::HeaderMap,
    response::Response,
};
use fan_protocol::{Awake, Held, SILENCE_SECS, ToGateway, ToHost};
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::time::{Instant, timeout, timeout_at};

use super::{
    routes::{relay_held, send_file},
    web::{Body, Caller, Done, reply, secret, within},
};
use crate::{
    chat,
    collab::{
        apis, team,
        work::{self, Doer},
    },
    identity, library,
    machines::{self, Greeting, Machine, Pairing},
    platform::{App, Fail, MINUTE, Res, new_id, not_found},
    runs,
};

/// A file read from a computer comes in one message.
const BIGGEST: usize = 40 << 20;
const COMPARE: Duration = Duration::from_secs(30);

#[derive(Deserialize)]
pub struct Pair {
    credential_hash: String,
    name: String,
    platform: String,
    device: Option<String>,
}
/// The computer asks to belong to somebody. It connects as soon as its owner has entered the code.
pub async fn pair(State(app): State<App>, Caller(client): Caller, Body(b): Body<Pair>) -> Done {
    identity::limit(&app, &format!("machine-pair:{}", client.ip), 30, 10 * MINUTE).await?;
    within(&b.name, 60)?;
    within(&b.platform, 60)?;
    within(b.device.as_deref().unwrap_or_default(), 64)?;
    let row = Pairing { credential_hash: b.credential_hash, name: b.name, platform: b.platform, ip: client.ip, device: b.device };
    let code = machines::pair(&app, &row).await?;
    reply(json!({"code": code, "minutes": 10}))
}

pub(super) async fn known(app: &App, headers: &HeaderMap) -> Res<Machine> {
    let machine = machines::by_credential(app, &secret(headers)).await?.ok_or_else(|| Fail::new(401, "not_paired", "该电脑尚未配对"))?;
    if !identity::exists(app, &machine.owner_id).await? {
        return Err(Fail::new(403, "owner_disabled", "账户已停用"));
    }
    Ok(machine)
}

/// A file of a message this computer works on.
pub async fn file(State(app): State<App>, headers: HeaderMap, Path(id): Path<String>) -> Res<Response> {
    let (machine, file) = (known(&app, &headers).await?, chat::file(&app, &id).await?);
    let message = file.message_id.ok_or_else(not_found)?;
    if !runs::machine_works_on(&app, &machine.id, &message).await? {
        return Err(not_found());
    }
    if let (Some(from), Some(held)) = (&file.machine_id, &file.held) {
        return relay_held(&app, from, held, "file", "application/octet-stream", true).await;
    }
    send_file(&app, &file.blob, "application/octet-stream", "no-store", None).await
}
/// The copies of sent files it has to keep.
pub async fn sent(State(app): State<App>, headers: HeaderMap) -> Done {
    let machine = known(&app, &headers).await?;
    let mut all = chat::held_on(&app, &machine.id).await?;
    all.extend(runs::pictures_on(&app, &machine.id).await?);
    reply(json!(all))
}

pub async fn connect(State(app): State<App>, headers: HeaderMap, upgrade: WebSocketUpgrade) -> Res<Response> {
    let machine = known(&app, &headers).await?;
    Ok(upgrade.max_message_size(BIGGEST).max_frame_size(BIGGEST).on_upgrade(move |socket| async move {
        let conn = new_id("conn");
        let mut link = Link { app, machine, conn, socket, sent: BTreeMap::new(), awake: None };
        if let Err(end) = link.serve().await {
            tracing::info!("computer {} disconnected: {end}", link.machine.id);
        }
        // Another connection of the same computer may have taken over: then this changes nothing.
        if let Err(fail) = team::disconnected(&link.app, &link.machine, Some(&link.conn)).await {
            tracing::warn!("{}", fail.message);
        }
    }))
}

struct Link {
    app: App,
    machine: Machine,
    conn: String,
    socket: WebSocket,
    /// The version of each run this connection has passed on.
    sent: BTreeMap<String, i64>,
    /// What it was told about going to sleep.
    awake: Option<Awake>,
}

type End = String;

impl Link {
    async fn send(&mut self, message: &ToHost) -> Result<(), End> {
        let text = serde_json::to_string(message).map_err(|e| e.to_string())?;
        let sending = self.socket.send(Message::Text(text.into()));
        timeout(Duration::from_secs(30), sending).await.map_err(|_| "it does not take what is sent")?.map_err(|e| e.to_string())
    }

    async fn serve(&mut self) -> Result<(), End> {
        let hello = timeout(Duration::from_secs(15), self.socket.recv()).await.map_err(|_| "no greeting")?;
        let Some(Ok(Message::Text(text))) = hello else { return Err("no greeting".into()) };
        let Ok(ToGateway::Hello { protocol, version, journal_id, platform, harnesses, runs, build, update, device, files, screen }) =
            serde_json::from_str(&text)
        else {
            return Err("strange greeting".into());
        };
        let mut ear = self.app.hub.ear();
        ear.follow(format!("machine:{}", self.machine.id));
        let greeting = Greeting {
            conn: &self.conn,
            protocol: protocol.into(),
            version: &version,
            journal_id: &journal_id,
            platform: &platform,
            harnesses: &harnesses,
            build: &build,
            update: update.as_ref(),
            device: device.as_deref(),
            files: &files,
            screen,
        };
        team::connected(&self.app, &self.machine, &greeting).await.map_err(|f| f.message)?;
        self.compare(&runs).await?;

        let silence = Duration::from_secs(SILENCE_SECS);
        let mut last = Instant::now();
        let (mut look, mut looked) = (true, Instant::now());
        while !self.app.hub.closing() {
            if look {
                self.pass_on().await?;
                looked = Instant::now();
            }
            look = tokio::select! {
                message = timeout_at(last + silence, self.socket.recv()) => {
                    last = Instant::now();
                    match message.map_err(|_| "silent")? {
                        Some(Ok(Message::Text(text))) => self.take(&text).await?,
                        Some(Ok(Message::Close(_))) | None => return Ok(()),
                        Some(Ok(_)) => {}
                        Some(Err(error)) => return Err(error.to_string()),
                    }
                    false
                }
                // Counted from the last look: its beats come more often than that.
                _ = ear.wait(COMPARE.saturating_sub(looked.elapsed())) => true,
            };
        }
        Ok(())
    }

    /// Runs the computer still holds: those that are over are dropped there, of the others it learns what is stored.
    async fn compare(&mut self, held: &[Held]) -> Result<(), End> {
        for held in held {
            let run = runs::get(&self.app, &held.run_id).await.map_err(|f| f.message)?;
            let run_id = held.run_id.clone();
            let answer = match run.filter(|r| Doer::Machine(&self.machine.id).does(r) && r.is_active()) {
                Some(run) => ToHost::Got { run_id, ver: run.ver },
                None => ToHost::Forget { run_id },
            };
            self.send(&answer).await?;
        }
        Ok(())
    }

    /// Whatever the computer has not been told on this connection.
    async fn pass_on(&mut self) -> Result<(), End> {
        let machine = machines::get(&self.app, &self.machine.id).await.map_err(|f| f.message)?;
        if machine.removed {
            self.send(&ToHost::Removed).await?;
            return Err("removed".into());
        }
        if machine.conn.as_deref() != Some(&self.conn) {
            return Err("connected again elsewhere".into());
        }
        if !identity::exists(&self.app, &machine.owner_id).await.map_err(|f| f.message)? {
            return Err("its owner is switched off".into());
        }
        let awake = machine.awake();
        if self.awake != Some(awake) {
            self.send(&ToHost::You { machine_id: machine.id.clone(), awake }).await?;
            self.awake = Some(awake);
        }
        for (wanted, mut order) in apis::orders(&self.app, &self.machine.id, &self.sent).await.map_err(|f| f.message)? {
            if let ToHost::Run { spec, secrets, .. } = &mut order {
                *secrets = library::secrets(&self.app, &machine.owner_id, &spec.kit).await.map_err(|f| f.message)?;
            }
            self.send(&order).await?;
            if let ToHost::Run { run_id, trace, .. } = order {
                tracing::info!(run = run_id, trace, computer = self.machine.id, "passed on");
                self.sent.insert(run_id, wanted);
            }
        }
        for (id, op, args, trace) in machines::take_asks(&self.app, &self.machine.id).await.map_err(|f| f.message)? {
            tracing::info!(trace, computer = self.machine.id, "asked: {op}");
            self.send(&ToHost::Ask { id, op, args, trace }).await?;
        }
        Ok(())
    }

    async fn take(&mut self, text: &str) -> Result<(), End> {
        // A newer computer program may say things this gateway does not know yet.
        let mut value: Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
        super::web::clean(&mut value);
        let message = match serde_json::from_value(value) {
            Ok(message) => message,
            Err(error) => {
                tracing::warn!("computer {} said something strange: {error}", self.machine.id);
                return Ok(());
            }
        };
        let done = match message {
            ToGateway::Beat => match machines::beat(&self.app, &self.machine.id, &self.conn).await {
                Ok(true) => return self.send(&ToHost::Beat).await,
                Ok(false) => return Err("connected again elsewhere or removed".into()),
                Err(fail) => Err(fail),
            },
            ToGateway::Report(report) => {
                let run_id = report.run_id.clone();
                match work::report(&self.app, Doer::Machine(&self.machine.id), report).await {
                    Ok(answer) => {
                        if matches!(answer, ToHost::Forget { .. }) {
                            self.sent.remove(&run_id);
                        }
                        return self.send(&answer).await;
                    }
                    Err(fail) => Err(fail), // not confirmed: it comes again
                }
            }
            ToGateway::Reply { id, result, error } => machines::answered(&self.app, &self.machine.id, &id, &result, error.as_ref()).await,
            ToGateway::Harnesses { harnesses, update } => team::harnesses(&self.app, &self.machine, &harnesses, update.as_ref()).await,
            ToGateway::Behind { tasks } => work::behind(&self.app, &self.machine.id, &tasks).await,
            ToGateway::Hello { .. } => Ok(()),
        };
        if let Err(fail) = done {
            tracing::warn!("computer {}: {} {:?}", self.machine.id, fail.message, fail.detail);
        }
        Ok(())
    }
}
