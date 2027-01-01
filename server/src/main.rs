//! `fan-server run [--data FOLDER] [--beside FOLDER]` makes this computer the server: it fetches the programs once, looks after a
//! database of its own and the gateway, makes backups and brings them up to date. It has no window; the client starts it and asks
//! how it is (`state.json`). `fan-server stop [--data FOLDER]` ends it in good order
//! (`--forget`: nobody wants it after all; `--leave`: it is being uninstalled). It knows nothing about chats.
#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(windows)]
#[path = "../../host/src/awake.rs"]
#[allow(dead_code, unused_imports)]
mod awake;
#[cfg(windows)]
mod backup;
#[cfg(windows)]
mod control;
#[cfg(windows)]
mod database;
#[cfg(windows)]
mod gateway;
#[cfg(windows)]
mod keep;
#[cfg(windows)]
mod place;
#[cfg(windows)]
mod programs;
#[cfg(windows)]
mod tailscale;

/// Another one looks after this folder already.
#[cfg(windows)]
const THERE_IS_ONE: u8 = 3;

#[cfg(windows)]
#[tokio::main]
async fn main() -> std::process::ExitCode {
    use std::process::ExitCode;
    let args: Vec<String> = std::env::args().skip(1).collect();
    let given = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).map(std::path::PathBuf::from);
    let place = place::Place::new(given("--data"));
    match args.first().map(String::as_str) {
        Some("run") => {
            let Some(_alone) = place.alone() else { return ExitCode::from(THERE_IS_ONE) };
            keep::run(place, given("--beside")).await;
            std::process::exit(0) // without waiting for a file that is still being unpacked
        }
        Some("stop") => {
            control::stop(&place).await;
            if args.iter().any(|a| a == "--forget") {
                keep::forget(&place);
            }
            if args.iter().any(|a| a == "--leave") {
                keep::leave(&place).await;
            }
            ExitCode::SUCCESS
        }
        _ => ExitCode::from(2),
    }
}

#[cfg(not(windows))]
fn main() {
    eprintln!("Windows only. Elsewhere: docs/self-host.md");
}
