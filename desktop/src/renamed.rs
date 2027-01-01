//! Until 2027 this program was called `fanxing.exe`. A computer that has it gets the new version under that name once more; this
//! brings it to its name of today, together with everything in Windows that points at it.
use std::{
    env, fs, io,
    path::{Path, PathBuf},
    process::Command,
    thread::{self, JoinHandle},
    time::Duration,
};

use windows::{
    Win32::{
        Foundation::{ERROR_SUCCESS, MAX_PATH},
        System::{
            Com::{
                CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize,
                IPersistFile, STGM_READWRITE,
            },
            Registry::{HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ, RegGetValueW, RegSetKeyValueW},
        },
        UI::Shell::{
            FOLDERID_Desktop, FOLDERID_Programs, FOLDERID_RoamingAppData, IShellLinkW, KF_FLAG_DEFAULT, SHGetKnownFolderPath, SLGP_RAWPATH,
            ShellLink,
        },
    },
    core::{GUID, HSTRING, Interface, Result, w},
};

pub const NAME: &str = "fanstar.exe";
pub const OLD: &str = "fanxing.exe";
const PINNED: &str = r"Microsoft\Internet Explorer\Quick Launch\User Pinned";

/// Started under the old name: the same program goes on under the new one. True: this one may end.
pub fn goes_on() -> bool {
    let Ok(me) = env::current_exe() else { return false };
    if !me.file_name().is_some_and(|n| n.eq_ignore_ascii_case(OLD)) {
        return false;
    }
    // One that runs cannot be replaced; then it is there already.
    let (now, part) = (me.with_file_name(NAME), me.with_extension("part"));
    let _ = fs::copy(&me, &part).and_then(|_| fs::rename(&part, &now));
    let _ = fs::remove_file(part);
    Command::new(now).args(env::args_os().skip(1)).env("FAN_AGAIN", "1").spawn().is_ok()
}

/// The old one goes as soon as nothing points at it any more. What does not work is tried again at the next start.
pub fn tidy(bin: &Path) -> Option<JoinHandle<()>> {
    let (old, now) = (bin.join(OLD), bin.join(NAME));
    if !old.exists() || !now.exists() {
        return None;
    }
    Some(thread::spawn(move || {
        if entries(&old, &now).and_then(|()| links(&folders(), &old, &now)).is_err() {
            return;
        }
        // The one that started this one needs a moment to end.
        for _ in 0..30 {
            if fs::remove_file(&old).map_or_else(|e| e.kind() == io::ErrorKind::NotFound, |()| true) {
                return;
            }
            thread::sleep(Duration::from_millis(100));
        }
    }))
}

/// The start with Windows, and the picture in the list of installed apps.
fn entries(old: &Path, now: &Path) -> Result<()> {
    for (key, name) in [
        (w!(r"Software\Microsoft\Windows\CurrentVersion\Run"), w!("fan-host")),
        (w!(r"Software\Microsoft\Windows\CurrentVersion\Uninstall\fan-host"), w!("DisplayIcon")),
    ] {
        let (mut text, mut size) = ([0u16; 1024], 2048u32);
        // SAFETY: the size is that of the buffer, in bytes.
        let there =
            unsafe { RegGetValueW(HKEY_CURRENT_USER, key, name, RRF_RT_REG_SZ, None, Some(text.as_mut_ptr().cast()), Some(&mut size)) };
        if there != ERROR_SUCCESS {
            continue; // switched off, or not installed but only unpacked
        }
        let text = String::from_utf16_lossy(text.split(|c| *c == 0).next().unwrap_or_default());
        if let Some(text) = instead(&text, old, now) {
            let text = HSTRING::from(text);
            // SAFETY: the text ends with a zero, which is counted.
            unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, key, name, REG_SZ.0, Some(text.as_ptr().cast()), (text.len() as u32 + 1) * 2) }
                .ok()?;
        }
    }
    Ok(())
}
/// The same text with the new path, if it has the old one. Another installation is none of our business.
fn instead(text: &str, old: &Path, now: &Path) -> Option<String> {
    let old = old.to_string_lossy();
    let at = text.to_ascii_lowercase().find(&old.to_ascii_lowercase())?;
    Some(format!("{}{}{}", &text[..at], now.to_string_lossy(), &text[at + old.len()..]))
}

/// Where people have shortcuts: also those they pinned themselves.
fn folders() -> Vec<PathBuf> {
    let known = |id: &GUID| {
        // SAFETY: the text is copied before it is given back.
        unsafe {
            let path = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?;
            let text = path.to_string().ok();
            CoTaskMemFree(Some(path.0.cast()));
            text.map(PathBuf::from)
        }
    };
    let pinned = known(&FOLDERID_RoamingAppData).map(|f| f.join(PINNED));
    let pinned = ["TaskBar", "StartMenu"].into_iter().filter_map(|n| Some(pinned.as_ref()?.join(n)));
    [known(&FOLDERID_Desktop), known(&FOLDERID_Programs)].into_iter().flatten().chain(pinned).collect()
}
fn links(folders: &[PathBuf], old: &Path, now: &Path) -> Result<()> {
    // SAFETY: ended below, after everything made in between is gone.
    unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.ok()?;
    let files = folders.iter().filter_map(|f| fs::read_dir(f).ok()).flatten().flatten().map(|e| e.path());
    let done = files.filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("lnk"))).try_for_each(|p| link(&p, old, now));
    // SAFETY: begun above, on the same thread.
    unsafe { CoUninitialize() };
    done
}
fn link(file: &Path, old: &Path, now: &Path) -> Result<()> {
    // SAFETY: the buffers are as long as is said, and the texts end with a zero.
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        let kept: IPersistFile = link.cast()?;
        let mut target = [0u16; MAX_PATH as usize];
        // One that cannot be read is not ours.
        if kept.Load(&HSTRING::from(file), STGM_READWRITE).is_err()
            || link.GetPath(&mut target, std::ptr::null_mut(), SLGP_RAWPATH.0 as u32).is_err()
        {
            return Ok(());
        }
        let target = String::from_utf16_lossy(target.split(|c| *c == 0).next().unwrap_or_default());
        if !target.eq_ignore_ascii_case(&old.to_string_lossy()) {
            return Ok(());
        }
        link.SetPath(&HSTRING::from(now))?;
        kept.Save(&HSTRING::from(file), true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_points_at_the_old_one_is_changed() {
        let (old, now) = (Path::new(r"C:\a\bin\fanxing.exe"), Path::new(r"C:\a\bin\fanstar.exe"));
        assert_eq!(instead(r#""C:\A\bin\Fanxing.exe" --tray"#, old, now).unwrap(), r#""C:\a\bin\fanstar.exe" --tray"#);
        assert!(instead(r#""C:\b\bin\fanxing.exe" --tray"#, old, now).is_none());

        let folder = env::temp_dir().join(format!("fan-renamed-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let (old, now, other) = (folder.join(OLD), folder.join(NAME), folder.join("other.exe"));
        for file in [&old, &now, &other] {
            fs::write(file, b"").unwrap();
        }
        let target = |file: &Path, set: Option<&Path>| {
            // SAFETY: as above.
            unsafe {
                CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap();
                let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).unwrap();
                let kept: IPersistFile = link.cast().unwrap();
                if let Some(set) = set {
                    link.SetPath(&HSTRING::from(set)).unwrap();
                    link.SetArguments(w!("--tray")).unwrap();
                    kept.Save(&HSTRING::from(file), true).unwrap();
                }
                kept.Load(&HSTRING::from(file), STGM_READWRITE).unwrap();
                let (mut path, mut args) = ([0u16; 260], [0u16; 260]);
                link.GetPath(&mut path, std::ptr::null_mut(), SLGP_RAWPATH.0 as u32).unwrap();
                link.GetArguments(&mut args).unwrap();
                [path, args].map(|t| String::from_utf16_lossy(t.split(|c| *c == 0).next().unwrap()))
            }
        };
        let (ours, theirs) = (folder.join("繁星.lnk"), folder.join("other.lnk"));
        target(&ours, Some(&old));
        target(&theirs, Some(&other));
        fs::write(folder.join("broken.lnk"), b"no link").unwrap();
        links(&[folder.clone(), folder.join("none")], &old, &now).unwrap();
        let ends = |file: &Path, name: &str| {
            let [path, args] = target(file, None);
            assert!(path.ends_with(name) && args == "--tray", "{path} {args}");
        };
        ends(&ours, NAME);
        ends(&theirs, "other.exe");
        fs::remove_dir_all(folder).unwrap();
    }
}
