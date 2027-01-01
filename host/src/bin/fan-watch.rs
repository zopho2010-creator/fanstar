//! Started at login. It has no window; it runs `fan-host` beside it and starts it again when it crashed. When `fan-host` has put a
//! new version into `new/`, this program exchanges the files, and takes the old ones back if the new one does not work. Every step
//! can be repeated after a crash or a power cut.
#![cfg_attr(windows, windows_subsystem = "windows")]
use std::{
    env, fs, io,
    path::Path,
    process::{Child, Command, Stdio},
    thread::sleep,
    time::{Duration, Instant, SystemTime},
};

/// A new version that has not reached the gateway by then does not work.
const TRIAL: Duration = Duration::from_secs(5 * 60);

fn main() {
    let Some(folder) = env::current_exe().ok().and_then(|p| p.parent().map(ToOwned::to_owned)) else { return };
    // One is enough.
    let Ok(lock) = fs::File::create(folder.join("watch.lock")) else { return };
    if lock.try_lock().is_err() {
        return;
    }
    let trial = env::var("FAN_TRIAL_SECS").ok().and_then(|s| s.parse().ok()).map_or(TRIAL, Duration::from_secs);
    let mut pause = 1;
    loop {
        if let Err(error) = finish(&folder) {
            let _ = fs::write(folder.join("watch.log"), error.to_string());
        }
        let (begun, trying) = (Instant::now(), folder.join("trial").exists());
        let end = start(&folder)
            .and_then(|mut child| if trying { on_trial(&folder, &mut child, trial) } else { child.wait().map(|s| s.success()) });
        // It ends by itself only when this computer was removed in the page.
        if matches!(end, Ok(true)) {
            return;
        }
        if folder.join("trial").exists() && !folder.join("good").exists() {
            let _ = take_back(&folder);
            pause = 1;
        } else if folder.join("new/ready").exists() || begun.elapsed() > Duration::from_secs(600) {
            pause = 1;
        }
        sleep(Duration::from_secs(pause));
        pause = (pause * 2).min(300);
    }
}

fn start(folder: &Path) -> io::Result<Child> {
    let mut command = Command::new(folder.join(format!("fan-host{}", env::consts::EXE_SUFFIX)));
    command.arg("--background").args(env::args_os().skip(1)).env("FAN_WATCH", "1");
    command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut command, 0x0800_0000); // no window for it either
    command.spawn()
}

/// Watches a new version until it says that it is good. It is ended when it does not.
fn on_trial(folder: &Path, child: &mut Child, long: Duration) -> io::Result<bool> {
    let begun = Instant::now();
    loop {
        if folder.join("good").exists() {
            if let Err(err) = fs::remove_file(folder.join("trial")) {
                let _ = child.kill();
                let _ = child.wait();
                return Err(err);
            }
            return child.wait().map(|s| s.success());
        }
        if let Some(status) = child.try_wait()? {
            // One that ends without a word before it was good is no version to stay with, however it calls its end.
            return Ok(status.success() && folder.join("good").exists());
        }
        if begun.elapsed() > long {
            child.kill()?;
            child.wait()?;
            return Ok(false);
        }
        sleep(Duration::from_millis(200));
    }
}

/// Goes on with an exchange, forwards or back, that is not complete. What is replaced goes into a folder of its own below `old/`:
/// this program itself may be among it, still running, so an older one cannot always be emptied.
fn finish(folder: &Path) -> io::Result<()> {
    if folder.join("back").exists() {
        return take_back(folder);
    }
    let new = folder.join("new");
    if !new.join("ready").exists() {
        return Ok(());
    }
    if !new.join("going").exists() {
        let _ = remove(&folder.join("old"));
        let _ = fs::remove_file(folder.join("good"));
        let since = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default();
        fs::create_dir_all(folder.join("old").join(since.as_millis().to_string()))?;
        note(&new.join("going"), &since.as_millis().to_string())?;
    }
    let stamp = fs::read_to_string(new.join("going"))?;
    let old = folder.join("old").join(&stamp);
    for entry in fs::read_dir(&new)? {
        let name = entry?.file_name();
        if name == "ready" || name == "going" {
            continue;
        }
        let here = folder.join(&name);
        if here.exists() {
            fs::rename(&here, old.join(&name))?; // also possible while it runs
        }
        fs::rename(new.join(&name), &here)?;
    }
    note(&folder.join("trial"), &stamp)?;
    remove(&new)
}

fn take_back(folder: &Path) -> io::Result<()> {
    let (trial, back) = (folder.join("trial"), folder.join("back"));
    if !back.exists() {
        note(&back, &fs::read_to_string(&trial)?)?;
    }
    let stamp = fs::read_to_string(&back)?;
    let (old, bad) = (folder.join("old").join(&stamp), folder.join("old").join(format!("{stamp}-bad")));
    fs::create_dir_all(&bad)?;
    for entry in fs::read_dir(&old)? {
        let name = entry?.file_name();
        let here = folder.join(&name);
        if here.exists() {
            fs::rename(&here, bad.join(&name))?;
        }
        fs::rename(old.join(&name), &here)?;
    }
    fs::write(folder.join("taken_back"), b"")?;
    let _ = fs::remove_file(trial);
    fs::remove_file(back)
}

/// There whole or not at all.
fn note(path: &Path, text: &str) -> io::Result<()> {
    let whole = path.with_extension("part");
    fs::write(&whole, text)?;
    fs::rename(whole, path)
}
fn remove(path: &Path) -> io::Result<()> {
    if path.is_dir() {
        fs::remove_dir_all(path)
    } else if path.exists() {
        fs::remove_file(path)
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all(folder: &Path) -> [String; 2] {
        ["fan-host", "adapters/lock"].map(|f| fs::read_to_string(folder.join(f)).unwrap_or_default())
    }

    /// At whichever file the power goes off, the next start brings it to an end.
    #[test]
    fn an_exchange_can_be_cut_off() {
        let folder = env::temp_dir().join(format!("fan-watch-{}", std::process::id()));
        for cut in 0..3 {
            let _ = fs::remove_dir_all(&folder);
            for (version, place) in [("1", folder.clone()), ("2", folder.join("new"))] {
                fs::create_dir_all(place.join("adapters")).unwrap();
                fs::write(place.join("fan-host"), version).unwrap();
                fs::write(place.join("adapters/lock"), version).unwrap();
            }
            finish(&folder).unwrap();
            assert_eq!(all(&folder), ["1", "1"], "it is not ready yet");
            fs::write(folder.join("new/ready"), b"").unwrap();
            if cut > 0 {
                fs::create_dir_all(folder.join("old/7")).unwrap();
                fs::write(folder.join("new/going"), "7").unwrap();
                fs::rename(folder.join("fan-host"), folder.join("old/7/fan-host")).unwrap();
            }
            if cut > 1 {
                fs::rename(folder.join("new/fan-host"), folder.join("fan-host")).unwrap();
            }
            finish(&folder).unwrap();
            assert!(all(&folder) == ["2", "2"] && folder.join("trial").exists() && !folder.join("new").exists(), "{cut}");

            // And back, cut off in the middle.
            if cut > 0 {
                fs::write(folder.join("back"), "7").unwrap();
                fs::rename(folder.join("fan-host"), folder.join("lost")).unwrap();
                fs::rename(folder.join("old/7/fan-host"), folder.join("fan-host")).unwrap();
                finish(&folder).unwrap();
            } else {
                take_back(&folder).unwrap();
            }
            assert!(all(&folder) == ["1", "1"] && !folder.join("trial").exists() && folder.join("taken_back").exists(), "{cut}");
        }
        fs::remove_dir_all(folder).unwrap();
    }
}
