//! The client for Windows. It shows the pages of the user's own server in a window of its own, keeps a sign beside the clock, and
//! looks after `fan-host`, which does the work of this computer whether a window is open or not. It knows nothing about chats.
#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(any(windows, test))]
mod address;
#[cfg(windows)]
mod computer;
#[cfg(windows)]
mod local;
#[cfg(windows)]
mod renamed;
#[cfg(windows)]
mod server;
#[cfg(windows)]
mod system;
#[cfg(windows)]
mod window;

/// `fanstar [--tray] [--from NAME-OF-THE-INSTALLER] [--beside ITS-FOLDER] [--data FOLDER]`, or `fanstar --stop FOLDER` for the installer.
#[cfg(windows)]
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let given = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned();
    if let Some(folder) = given("--stop") {
        let folder = std::path::Path::new(&folder);
        system::stop_in(folder, &[renamed::NAME, renamed::OLD]); // it would start the others again
        server::stop_in(folder);
        system::stop_in(folder, &[renamed::NAME, renamed::OLD, "fan-server.exe", "fan-watch.exe", "fan-host.exe"]);
        return;
    }
    if renamed::goes_on() {
        return;
    }
    let computer = computer::Computer::new(given("--data"), given("--from").and_then(|name| address::from_installer(&name)));
    let server = server::Server::new(computer.bin.clone(), given("--data").as_deref(), given("--beside"));
    let tidying = renamed::tidy(&computer.bin);
    let quiet = args.iter().any(|a| a == "--tray");
    // Started with Windows, but there is nothing to do in the background.
    let wanted = if server.is_here() { server.starts_with_windows() } else { computer.is_paired() };
    if quiet && !wanted {
        drop(tidying.map(std::thread::JoinHandle::join));
        return;
    }
    let Some(alone) = system::Alone::take(&computer.data) else { return };
    window::run(computer, server, alone, !quiet);
}

#[cfg(not(windows))]
fn main() {
    eprintln!("Windows only. Elsewhere: fan-host");
}
