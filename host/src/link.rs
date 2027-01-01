//! The one connection to the gateway, kept up as long as this program runs. It does nothing slow itself, so its heartbeat never
//! waits for a Harness.
use std::{
    process::exit,
    sync::{Arc, PoisonError},
    time::Duration,
};

use fan_protocol::{Behind, HEARTBEAT_SECS, PROTOCOL, SILENCE_SECS, ToGateway, ToHost};
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio::{
    sync::mpsc,
    time::{Instant, interval, sleep, timeout},
};
use tokio_tungstenite::{
    connect_async_with_config,
    tungstenite::{Error, Message, client::IntoClientRequest, protocol::WebSocketConfig},
};

use crate::{
    runs::{Host, Order},
    setup::{Res, sha256},
};

/// Who is told how the pairing goes.
pub enum Told {
    /// Someone at a command line. `page`: the page that takes the code is opened for them.
    Person { page: bool },
    /// The window of this computer, a line of JSON each.
    Window,
}
impl Told {
    fn say(&self, words: &str, line: Value) {
        match self {
            Self::Person { .. } => println!("{words}"),
            Self::Window => println!("{line}"),
        }
    }
}

enum End {
    /// The gateway does not know this credential.
    Unknown,
    /// The account of the owner is switched off.
    Disabled,
    Broken(String),
}

pub async fn keep_up(host: Arc<Host>) -> Res<()> {
    let mut pause = 1;
    // The code on the screen is good until then.
    let mut shown: Option<Instant> = None;
    loop {
        let begun = Instant::now();
        match connect(&host).await {
            End::Unknown if host.setup.is_paired() => {
                host.setup.forget_credential();
                println!("这台电脑已从繁星移除。如需重新添加，请再次运行。");
                return Ok(());
            }
            End::Unknown => {
                if shown.is_none_or(|until| until < Instant::now()) {
                    shown = Some(Instant::now() + show_code(&host, &Told::Person { page: false }).await.1);
                }
                sleep(Duration::from_secs(2)).await;
                continue;
            }
            End::Disabled => {
                tracing::warn!("the account of the owner is switched off");
                pause = 60;
            }
            End::Broken(why) => tracing::info!("not connected: {why}"),
        }
        if begun.elapsed() > Duration::from_secs(60) {
            pause = 1;
        }
        // Not everybody at the same moment after the gateway comes back.
        let jitter = u64::from(getrandom::u32().unwrap_or(0)) % 1000;
        sleep(Duration::from_millis(pause * 1000 + jitter)).await;
        pause = (pause * 2).min(30);
    }
}

/// `fan-host pair`: shows the code, opens the page that takes it, and ends once this computer belongs to someone.
/// `false`: it had belonged to someone and was removed there; with a new credential it can be paired again.
pub async fn pair(host: &Host, to: &Told) -> Res<bool> {
    let (mut shown, mut told): (Option<Instant>, bool) = (None, false);
    loop {
        match open(host).await {
            Ok(_) => {
                let words = if host.setup.is_paired() { "这台电脑已经添加。" } else { "添加成功。" };
                host.setup.set_paired();
                to.say(words, json!({"paired": true}));
                return Ok(true);
            }
            Err(End::Unknown) if host.setup.is_paired() => {
                host.setup.forget_credential();
                return Ok(false);
            }
            Err(End::Unknown) => {
                if shown.is_none_or(|until| until < Instant::now()) {
                    let first = shown.is_none();
                    let (code, good) = show_code(host, to).await;
                    shown = Some(Instant::now() + good);
                    if let Some(code) =
                        code.filter(|c| matches!(to, Told::Person { page: true }) && first && c.chars().all(|c| c.is_ascii_alphanumeric()))
                    {
                        crate::proc::open_page(&format!("{}/me/machines/new?code={code}", host.setup.server));
                    }
                }
                sleep(Duration::from_secs(2)).await;
            }
            Err(End::Disabled) => return Err("主人的账户已停用".into()),
            Err(End::Broken(why)) => {
                if !told {
                    to.say(&format!("无法连接 {}，正在重试（{why}）", host.setup.server), json!({"offline": why}));
                }
                told = true;
                sleep(Duration::from_secs(5)).await;
            }
        }
    }
}

/// Shows a code for the owner to enter, and says how long to wait before the next one. Only the hash of the credential is sent.
async fn show_code(host: &Host, to: &Told) -> (Option<String>, Duration) {
    let body = json!({"credential_hash": sha256(host.secret.as_bytes()), "name": host.setup.name, "platform": std::env::consts::OS, "device": host.setup.device()});
    let answer = match host.http.post(host.setup.url("pair")).json(&body).send().await {
        Ok(answer) => answer.json::<Value>().await.unwrap_or_default(),
        Err(error) => {
            let why = error.without_url().to_string();
            to.say(&format!("无法连接 {}：{why}", host.setup.server), json!({"offline": why}));
            return (None, Duration::from_secs(10));
        }
    };
    let Some(code) = answer["code"].as_str().filter(|_| answer["minutes"].is_number()) else {
        let why = answer["message"].as_str().unwrap_or("网关拒绝了");
        to.say(&format!("暂时无法配对：{why}"), json!({"refused": why}));
        return (None, Duration::from_secs(30));
    };
    let (front, back) = code.split_at_checked(4).unwrap_or((code, ""));
    let words = format!(
        "\n在繁星的“电脑”里点“添加电脑”，输入配对码：\n\n    {front} {back}\n\n10 分钟内有效。只有这个码正显示在你自己的电脑上，才批准。"
    );
    to.say(&words, json!({"code": code}));
    (Some(code.to_owned()), Duration::from_secs(10 * 60 - 15))
}

type Socket = tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

async fn open(host: &Host) -> Result<Socket, End> {
    let broken = |e: &dyn std::fmt::Display| End::Broken(e.to_string());
    let address = host.setup.url("link").replacen("http", "ws", 1);
    let mut request = match address.into_client_request() {
        Ok(request) => request,
        Err(e) => return Err(broken(&e)),
    };
    if let Ok(value) = format!("Bearer {}", host.secret).parse() {
        request.headers_mut().insert("authorization", value);
    }
    let config = WebSocketConfig::default().max_message_size(Some(16 << 20)).max_frame_size(Some(16 << 20));
    match timeout(Duration::from_secs(20), connect_async_with_config(request, Some(config), true)).await {
        Err(_) => Err(End::Broken("no answer".into())),
        Ok(Err(Error::Http(answer))) if answer.status() == 401 => Err(End::Unknown),
        Ok(Err(Error::Http(answer))) if answer.status() == 403 => Err(End::Disabled),
        Ok(Err(e)) => Err(broken(&e)),
        Ok(Ok((socket, _))) => Ok(socket),
    }
}

async fn connect(host: &Arc<Host>) -> End {
    let socket = match open(host).await {
        Ok(socket) => socket,
        Err(end) => return end,
    };
    if !host.setup.is_paired() {
        host.setup.set_paired();
        println!("添加成功。");
    }
    tracing::info!("connected");
    crate::upkeep::is_good();
    let (mut sink, mut stream) = socket.split();
    let (out, mut messages) = mpsc::channel::<ToGateway>(64);

    // Sending on its own: while a big message is on its way, the other direction goes on.
    let sending = tokio::spawn(async move {
        while let Some(message) = messages.recv().await {
            let Ok(text) = serde_json::to_string(&message) else { continue };
            if !matches!(timeout(Duration::from_secs(60), sink.send(Message::text(text))).await, Ok(Ok(()))) {
                break;
            }
        }
    });
    let telling = tokio::spawn(tell(host.clone(), out.clone()));
    let end = listen(host, &mut stream, &out, &sending).await;
    telling.abort();
    sending.abort();
    host.show_state(false);
    end
}

/// Greets, then reports whatever is new.
async fn tell(host: Arc<Host>, out: mpsc::Sender<ToGateway>) {
    let (mut told, mut update) = (host.found(), host.own_update());
    let hello = ToGateway::Hello {
        protocol: PROTOCOL,
        version: env!("CARGO_PKG_VERSION").into(),
        journal_id: host.journal.id.clone(),
        platform: std::env::consts::OS.into(),
        harnesses: told.clone(),
        runs: host.held(),
        build: host.build.clone(),
        update: update.clone(),
        device: host.setup.device(),
        files: host.files.clone(),
        screen: crate::awake::has_screen_switch(),
    };
    if out.send(hello).await.is_err() {
        return;
    }
    let mut behind: Option<Vec<Behind>> = None;
    let mut beat = interval(Duration::from_secs(HEARTBEAT_SECS));
    let mut again = interval(Duration::from_secs(5));
    loop {
        host.show_state(true);
        let (found, own) = (host.found(), host.own_update());
        if found != told || own != update {
            told.clone_from(&found);
            update.clone_from(&own);
            if out.send(ToGateway::Harnesses { harnesses: found, update: own }).await.is_err() {
                return;
            }
        }
        // Before the reports: when an answer is over, what goes on without it is known already.
        let tasks = host.board.all();
        let plain = tasks.iter().map(|t| Behind { ms: 0, ..t.clone() }).collect();
        if behind.as_ref() != Some(&plain) {
            behind = Some(plain);
            if out.send(ToGateway::Behind { tasks }).await.is_err() {
                return;
            }
        }
        for report in host.due() {
            if out.send(ToGateway::Report(report)).await.is_err() {
                return;
            }
        }
        tokio::select! {
            () = host.news.notified() => {}
            () = host.board.news.notified() => {}
            _ = again.tick() => {}
            _ = beat.tick() => if out.send(ToGateway::Beat).await.is_err() { return },
        }
    }
}

async fn listen<S>(host: &Arc<Host>, stream: &mut S, out: &mpsc::Sender<ToGateway>, sending: &tokio::task::JoinHandle<()>) -> End
where
    S: StreamExt<Item = Result<Message, Error>> + Unpin,
{
    let silence = Duration::from_secs(SILENCE_SECS * 2);
    let mut last = Instant::now();
    loop {
        let message = match timeout(Duration::from_secs(5), stream.next()).await {
            Err(_) if sending.is_finished() => return End::Broken("nothing can be sent".into()),
            Err(_) if last.elapsed() > silence => return End::Broken("silent".into()),
            Err(_) => continue,
            Ok(None) => return End::Broken("closed".into()),
            Ok(Some(Err(e))) => return End::Broken(e.to_string()),
            Ok(Some(Ok(message))) => message,
        };
        last = Instant::now();
        let Message::Text(text) = message else { continue };
        match serde_json::from_str(&text) {
            // A newer gateway may say things this program does not know yet.
            Err(error) => tracing::warn!("not understood: {error}"),
            Ok(ToHost::Run { run_id, spec, inputs, answers, stop, secrets, api, trace }) => {
                tracing::info!(run = run_id, trace, "told how it should be");
                let permission = Some(spec.permission);
                host.order(run_id, *spec, Order { inputs, answers, stop, permission, secrets, api });
            }
            Ok(ToHost::Got { run_id, ver }) => host.got(&run_id, ver),
            Ok(ToHost::Forget { run_id }) => host.forget(&run_id),
            Ok(ToHost::Ask { id, op, args, trace }) => {
                tracing::info!(trace, "asked: {op}");
                let (host, out) = (host.clone(), out.clone());
                tokio::spawn(async move {
                    let (result, error) = match host.ask(&op, args).await {
                        Ok(result) => (result, None),
                        Err(error) => (Value::Null, Some(error)),
                    };
                    let _ = out.send(ToGateway::Reply { id, result, error }).await;
                });
            }
            Ok(ToHost::Beat) => {} // hearing it was all
            Ok(ToHost::You { machine_id, awake }) => {
                host.set_awake(awake);
                *host.me.lock().unwrap_or_else(PoisonError::into_inner) = Some(machine_id);
                host.show_state(true);
            }
            Ok(ToHost::Removed) => {
                host.setup.forget_credential();
                host.show_state(false);
                println!("这台电脑已从繁星移除，正在运行的任务已停止。文件已保留。");
                exit(0); // the job ends every Harness with it
            }
        }
    }
}
