//! The program on a user's computer. One connection to the gateway, the Harnesses that are installed here, and a journal.
mod accounts;
mod acp;
mod adding;
mod aside;
mod awake;
mod contents;
mod files;
mod git;
mod harness;
mod history;
mod journal;
mod kit;
mod link;
mod look;
mod modes;
mod proc;
mod range;
mod remembered;
mod room;
mod runs;
mod scan;
mod sent;
mod session;
mod setup;
mod tools;
mod tree;
mod upkeep;
mod work;

use std::{fs, process::ExitCode, sync::Arc};

use setup::{Res, Setup, text};

/// Everything it has to say goes to `host.log`; a window shows only what the user has to do.
fn write_log(setup: &Setup) -> Res<()> {
    let file = setup.data.join("host.log");
    if fs::metadata(&file).is_ok_and(|m| m.len() > 5 << 20) {
        let _ = fs::rename(&file, setup.data.join("host.old.log"));
    }
    let log = fs::File::options().create(true).append(true).open(file).map_err(text)?;
    let filter = tracing_subscriber::EnvFilter::try_from_env("FAN_LOG").unwrap_or_else(|_| "info".into());
    tracing_subscriber::fmt().with_env_filter(filter).with_ansi(false).with_writer(std::sync::Mutex::new(log)).init();
    Ok(())
}

/// `fan-host pair [--server URL] [--no-page]`, once, by the installer. `--window`: for the window of this computer, which shows it.
async fn pair(args: &[String]) -> Res<()> {
    let has = |name: &str| args.iter().any(|a| a == name);
    let told = if has("--window") { link::Told::Window } else { link::Told::Person { page: !has("--no-page") } };
    loop {
        let setup = Setup::read(args)?;
        let (journal, secret) = (journal::Journal::open(&setup.data)?, setup.credential()?);
        if link::pair(&runs::Host::new(setup, journal, secret)?, &told).await? {
            return Ok(());
        }
    }
}

/// Without `pair` it works. `--background`: nobody would see a code, so a computer that belongs to nobody has nothing to do.
async fn run(args: &[String]) -> Res<()> {
    let setup = Setup::read(args)?;
    if args.iter().any(|a| a == "--background") && !setup.is_paired() {
        return Ok(());
    }
    write_log(&setup)?;
    proc::end_together()?;
    let journal = journal::Journal::open(&setup.data)?;
    let secret = setup.credential()?;
    let host = Arc::new(runs::Host::new(setup, journal, secret)?);
    let _ = fs::remove_dir_all(host.setup.data.join("kits")); // fetched again when needed
    room::open::tidy(&host.setup.data);
    tracing::info!("fan-host {} for {}", env!("CARGO_PKG_VERSION"), host.setup.server);
    tokio::spawn(host.clone().look_after());
    tokio::spawn(host.clone().fetch_translators());
    tokio::spawn(host.clone().tidy_sent());
    let scanning = host.clone();
    tokio::spawn(async move {
        scanning.scan(None).await;
        scanning.keep_reading().await;
    });
    tokio::select! {
        end = link::keep_up(host) => end,
        _ = tokio::signal::ctrl_c() => Ok(()),
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    #[cfg(windows)]
    if let Ok(told) = std::env::var(room::ROOM) {
        std::process::exit(room::open::enter(&told).unwrap_or_else(|why| {
            eprintln!("{why}");
            1
        }));
    }
    // Asked before there are threads: on some systems it is not known afterwards.
    let ahead = time::UtcOffset::current_local_offset().map_or(0, time::UtcOffset::whole_minutes);
    let runtime = match tokio::runtime::Builder::new_multi_thread().enable_all().build() {
        Ok(runtime) => runtime,
        Err(error) => {
            eprintln!("{error}");
            return ExitCode::FAILURE;
        }
    };
    let end = runtime.block_on(async {
        match args.first().map(String::as_str) {
            Some("pair") => pair(&args).await,
            Some("tools") => tools::serve(ahead).await,
            #[cfg(windows)]
            Some("relay") => room::open::relay(args.get(1).map_or("", String::as_str)).await,
            _ => run(&args).await,
        }
    });
    // Whatever still runs ends with this program; nothing is waited for.
    runtime.shutdown_background();
    match end {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("{why}");
            ExitCode::FAILURE
        }
    }
}
