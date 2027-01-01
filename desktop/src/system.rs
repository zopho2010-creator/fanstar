//! The few things asked of Windows itself.
use std::{
    fs::File,
    path::{Path, PathBuf},
    ptr, thread,
    time::Duration,
};

use windows_sys::Win32::{
    Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE, WAIT_OBJECT_0},
    System::{
        Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS},
        Threading::{
            CreateEventW, INFINITE, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE,
            QueryFullProcessImageNameW, SetEvent, TerminateProcess, WaitForSingleObject,
        },
    },
    UI::{
        Shell::ShellExecuteW,
        WindowsAndMessaging::{IDOK, MB_ICONWARNING, MB_OK, MB_OKCANCEL, MB_SETFOREGROUND, MessageBoxW, SW_SHOWNORMAL},
    },
};

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// Only one of us per folder. Whoever comes second asks the first to show its window.
pub struct Alone {
    _lock: File,
    event: isize,
}
impl Alone {
    pub fn take(data: &Path) -> Option<Self> {
        std::fs::create_dir_all(data).ok()?;
        // A name for all of this user's programs; the folder is part of it.
        let folder: String = data.to_string_lossy().to_lowercase().chars().map(|c| if c.is_alphanumeric() { c } else { '-' }).collect();
        // SAFETY: the name ends with a zero and outlives the call.
        let event = unsafe { CreateEventW(ptr::null(), 0, 0, wide(&format!("Local\\fanxing{folder}")).as_ptr()) };
        let lock = File::create(data.join("window.lock")).ok()?;
        for _ in 0..20 {
            if lock.try_lock().is_ok() {
                return Some(Self { _lock: lock, event: event as isize });
            }
            // SAFETY: an event that was opened above, or null, which does nothing.
            unsafe { SetEvent(event) };
            // One that makes room for a newer version needs a moment.
            thread::sleep(Duration::from_millis(100));
            if self_is_only_guest() {
                break;
            }
        }
        None
    }
    /// Calls `shown` whenever another start asks for the window.
    pub fn listen(&self, shown: impl Fn() + Send + 'static) {
        let event = self.event;
        thread::spawn(move || {
            // SAFETY: the event stays open as long as this program lives.
            while unsafe { WaitForSingleObject(event as HANDLE, INFINITE) } == WAIT_OBJECT_0 {
                shown();
            }
        });
    }
}
/// Started by a person, one signal is enough. Started by ourselves (`FAN_AGAIN`), the one before is about to end.
fn self_is_only_guest() -> bool {
    std::env::var_os("FAN_AGAIN").is_none()
}

/// Ends the programs of these names that were started from this folder; others of the same name are none of our business.
pub fn stop_in(folder: &Path, names: &[&str]) {
    let folder = std::fs::canonicalize(folder).unwrap_or_else(|_| folder.to_owned());
    let me = std::process::id();
    // Twice: the one that looks after another may have started it again meanwhile.
    for _ in 0..2 {
        for (pid, name) in running() {
            if pid == me || !names.iter().any(|n| n.eq_ignore_ascii_case(&name)) {
                continue;
            }
            // SAFETY: the handle is checked and closed; the buffer is as long as is said.
            unsafe {
                let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_TERMINATE | PROCESS_SYNCHRONIZE, 0, pid);
                if process.is_null() {
                    continue;
                }
                let (mut path, mut length) = ([0u16; 1024], 1024u32);
                if QueryFullProcessImageNameW(process, 0, path.as_mut_ptr(), &mut length) != 0 {
                    let path = PathBuf::from(String::from_utf16_lossy(&path[..length as usize]));
                    if path.parent().and_then(|p| std::fs::canonicalize(p).ok()).is_some_and(|p| p == folder) {
                        TerminateProcess(process, 0);
                        WaitForSingleObject(process, 5000);
                    }
                }
                CloseHandle(process);
            }
        }
    }
}
fn running() -> Vec<(u32, String)> {
    let mut found = vec![];
    // SAFETY: the snapshot is checked and closed; the entry says its own size, as is asked for.
    unsafe {
        let all = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if all == INVALID_HANDLE_VALUE {
            return found;
        }
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = size_of::<PROCESSENTRY32W>() as u32;
        let mut more = Process32FirstW(all, &mut entry);
        while more != 0 {
            let name = entry.szExeFile.split(|c| *c == 0).next().unwrap_or_default();
            found.push((entry.th32ProcessID, String::from_utf16_lossy(name)));
            more = Process32NextW(all, &mut entry);
        }
        CloseHandle(all);
    }
    found
}

/// In the browser of this user, and only what a browser opens.
pub fn open_page(url: &str) {
    if ["https://", "http://", "mailto:"].iter().any(|s| url.to_lowercase().starts_with(s)) {
        // SAFETY: both texts end with a zero and outlive the call.
        unsafe { ShellExecuteW(ptr::null_mut(), wide("open").as_ptr(), wide(url).as_ptr(), ptr::null(), ptr::null(), SW_SHOWNORMAL) };
    }
}

/// True for “确定”.
pub fn ask(text: &str) -> bool {
    message(text, MB_OKCANCEL)
}
pub fn tell(text: &str) {
    message(text, MB_OK);
}
fn message(text: &str, buttons: u32) -> bool {
    // SAFETY: both texts end with a zero and outlive the call.
    unsafe {
        MessageBoxW(ptr::null_mut(), wide(text).as_ptr(), wide("繁星").as_ptr(), buttons | MB_ICONWARNING | MB_SETFOREGROUND) == IDOK
    }
}
