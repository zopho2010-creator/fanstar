//! `fan-gateway [--host 127.0.0.1] [--port 8800]` serves; `fan-gateway admin NAME` makes an administrator or gives them a new
//! password, read from FAN_ADMIN_PASSWORD.
use std::{env, net::SocketAddr, sync::Arc, time::Duration};

use fan_gateway::{
    api, chat,
    collab::{apis, computers, export, side, solo, team, topics},
    identity, machines, panel,
    platform::{App, Res, bus::Hub, config::Config, db, files::Files, push, share, stats, vault::Vault, words},
};

type Failed = Box<dyn std::error::Error>;

fn report(what: &str, result: Res<()>) {
    if let Err(fail) = result {
        tracing::warn!("{what}: {} {:?}", fail.message, fail.detail);
    }
}

/// These run on every gateway; each step may happen twice without harm.
fn chores(app: &App) {
    let every = |seconds: u64| tokio::time::interval(Duration::from_secs(seconds));
    let (hub, url) = (app.hub.clone(), app.config.database_url.clone());
    tokio::spawn(async move { hub.run(&url).await });
    let own = app.clone();
    tokio::spawn(async move {
        let mut tick = every(3600);
        loop {
            tick.tick().await;
            report("tidy logins", identity::tidy(&own).await);
            report("tidy files", chat::tidy(&own).await);
            report("tidy sidebars", side::tidy(&own).await);
            report("tidy topics", topics::tidy(&own).await);
            report("tidy computers", machines::tidy(&own).await);
            report("tidy notifications", push::tidy(&own).await);
            report("tidy counts", stats::tidy(&own).await);
            report("tidy exports", export::forget(&own, None).await);
        }
    });
    let own = app.clone();
    tokio::spawn(async move {
        let mut tick = every(10);
        loop {
            tick.tick().await;
            report("sweep", team::sweep(&own).await);
            report("reminders", side::remind(&own).await);
            report("counts", own.stats.store(&own.db, own.files.root()).await);
        }
    });
    let own = app.clone();
    tokio::spawn(async move {
        let mut tick = every(10);
        loop {
            tick.tick().await;
            report("keep computers up to date", computers::keep_up_to_date(&own).await);
        }
    });
    let own = app.clone();
    tokio::spawn(async move {
        let mut ear = own.hub.ear();
        ear.follow("export:all".into());
        loop {
            report("export", export::work(&own).await);
            ear.wait(Duration::from_secs(60)).await;
        }
    });
    let own = app.clone();
    tokio::spawn(async move {
        let senders = push::Senders::default();
        let mut ear = own.hub.ear();
        ear.follow("push:all".into());
        loop {
            report("push", push::work(&own, &senders).await);
            ear.wait(Duration::from_secs(20)).await;
        }
    });
}

async fn serve(app: App, address: SocketAddr) -> Result<(), Failed> {
    let listener = tokio::net::TcpListener::bind(address).await?;
    panel::seed(&app).await.map_err(|f| f.message)?;
    report("the APIs that were shared", apis::settle_grants(&app).await);
    chores(&app);
    let solo = tokio::spawn(solo::serve(app.clone()));
    tracing::info!("listening on http://{}", listener.local_addr()?);
    // Whoever looks after us holds our input open: a program without a window cannot be told in another way, and none stays behind.
    let kept = app.config.keeper.is_some();
    let left_alone = async {
        let _ = tokio::io::copy(&mut tokio::io::stdin(), &mut tokio::io::sink()).await;
    };
    let hub = app.hub.clone();
    let service = api::router(app).into_make_service_with_connect_info::<SocketAddr>();
    let stop = async move {
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {}
            () = left_alone, if kept => {}
        }
        hub.close();
    };
    axum::serve(listener, service).with_graceful_shutdown(stop).await?;
    let _ = solo.await; // what it was answering gets an end
    Ok(())
}

fn main() -> Result<(), Failed> {
    let mut args = env::args().skip(1);
    if args.next().is_some_and(|a| a == words::ARGUMENT) {
        std::process::exit(words::serve(&args.next().unwrap_or_default())); // knows nothing of the rest
    }
    gateway()
}

#[tokio::main]
async fn gateway() -> Result<(), Failed> {
    let filter = tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info,sqlx::postgres::notice=warn".into());
    tracing_subscriber::fmt().with_env_filter(filter).with_writer(std::io::stderr).init();
    let config = Config::load()?;
    let files = Files::open(&config.data_dir)?;
    let db = db::open(&config.database_url, config.connections).await.map_err(|f| f.message)?;
    let vault = Vault::open(&config.data_dir, config.secret_key.as_deref())?;
    let app = App {
        db,
        files,
        config: Arc::new(config),
        hub: Hub::default(),
        stats: stats::Stats::default(),
        vault,
        share: share::Share::default(),
    };

    let args: Vec<String> = env::args().skip(1).collect();
    if args.first().is_some_and(|a| a == "admin") {
        let name = args.get(1).ok_or("fan-gateway admin 账户名")?;
        let password = env::var("FAN_ADMIN_PASSWORD").map_err(|_| "把密码放进环境变量 FAN_ADMIN_PASSWORD")?;
        identity::make_admin(&app, name, &password).await.map_err(|f| f.message)?;
        println!("管理员 {name} 可以登录了");
        return Ok(());
    }
    let given = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1));
    let host = given("--host").map_or("127.0.0.1", String::as_str);
    let port = given("--port").map_or("8800", String::as_str);
    serve(app, format!("{host}:{port}").parse()?).await
}
