//! Nothing started here outlives this program, and stopping a Harness ends everything it started.
use serde::{Deserialize, Serialize};

/// A program by its number and when it started: numbers are used again, both together are not.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Proc {
    pub pid: u32,
    pub started: u64,
}

/// Programs without a window of their own.
pub fn hidden(command: &mut tokio::process::Command) -> &mut tokio::process::Command {
    #[cfg(windows)]
    command.creation_flags(0x0800_0000);
    #[cfg(unix)]
    command.process_group(0);
    command.stdin(std::process::Stdio::null()).kill_on_drop(true)
}

/// Starts it. A virus scanner can hold this up for half a minute, and nothing else waits for it.
pub async fn start(mut command: tokio::process::Command) -> std::io::Result<tokio::process::Child> {
    tokio::task::spawn_blocking(move || command.spawn()).await.map_err(std::io::Error::other)?
}

/// Ends a program and everything it started as soon as nobody needs it any more.
pub struct Tree(pub u32);
impl Drop for Tree {
    fn drop(&mut self) {
        let pid = self.0;
        // Looking through all programs takes a moment.
        match tokio::runtime::Handle::try_current() {
            Ok(runtime) => drop(runtime.spawn_blocking(move || kill_tree(pid))),
            Err(_) => kill_tree(pid),
        }
    }
}

/// In the browser of this user. `url` holds nothing a shell or Windows would take for something else.
pub fn open_page(url: &str) {
    #[cfg(windows)]
    let _ = std::process::Command::new("rundll32.exe").args(["url.dll,FileProtocolHandler", url]).spawn();
    #[cfg(not(windows))]
    let _ = std::process::Command::new("xdg-open").arg(url).spawn();
}

/// End a program and everything below it. A second look catches what was started meanwhile.
pub fn kill_tree(pid: u32) {
    if pid == 0 {
        return;
    }
    for _ in 0..2 {
        let below = descendants(pid);
        kill(pid);
        below.iter().for_each(|p| kill(p.pid));
        if below.is_empty() {
            break;
        }
    }
}

/// What a crash left behind: programs from the Microsoft Store leave the job, so they are noted while work is under way.
pub fn end_leftovers(noted: &[Proc]) {
    for p in noted.iter().filter(|p| started(p.pid) == Some(p.started)) {
        tracing::info!("ending program {} left over from before", p.pid);
        kill_tree(p.pid);
    }
}

#[cfg(windows)]
mod os {
    use std::{collections::HashMap, mem, path::PathBuf, time::SystemTime};

    use windows_sys::Win32::{
        Foundation::{CloseHandle, FILETIME, INVALID_HANDLE_VALUE},
        System::{
            Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS},
            Registry::{HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RRF_SUBKEY_WOW6464KEY, RegGetValueW},
            SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX},
            Threading::{
                GetProcessTimes, OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE,
                QueryFullProcessImageNameW, TerminateProcess,
            },
        },
    };

    use super::Proc;

    /// Put this program into a job that ends every descendant when it ends, however it ends.
    pub fn end_together() -> Result<(), String> {
        let mut limits = win32job::ExtendedLimitInfo::new();
        limits.limit_kill_on_job_close();
        let job = win32job::Job::create_with_limit_info(&limits).map_err(|e| e.to_string())?;
        job.assign_current_process().map_err(|e| e.to_string())?;
        mem::forget(job); // open as long as this program lives
        Ok(())
    }

    pub fn started(pid: u32) -> Option<u64> {
        // SAFETY: the handle is checked and closed; the four times are plain memory of the right size.
        unsafe {
            let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if handle.is_null() {
                return None;
            }
            let mut times: [FILETIME; 4] = mem::zeroed();
            let [born, exit, kernel, user] = &mut times;
            let ok = GetProcessTimes(handle, born, exit, kernel, user);
            CloseHandle(handle);
            let ended = times[1].dwLowDateTime != 0 || times[1].dwHighDateTime != 0;
            (ok != 0 && !ended).then(|| (u64::from(times[0].dwHighDateTime) << 32) | u64::from(times[0].dwLowDateTime))
        }
    }

    /// The present, as `started` counts it.
    pub fn now() -> u64 {
        let since = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default();
        u64::try_from(since.as_nanos() / 100).unwrap_or(0) + 116_444_736_000_000_000
    }
    pub const SECOND: u64 = 10_000_000;

    /// Bytes of memory nobody uses.
    pub fn free_memory() -> Option<u64> {
        // SAFETY: the structure is plain memory and carries its size as the call demands.
        unsafe {
            let mut status: MEMORYSTATUSEX = mem::zeroed();
            status.dwLength = mem::size_of::<MEMORYSTATUSEX>() as u32;
            (GlobalMemoryStatusEx(&mut status) != 0).then_some(status.ullAvailPhys)
        }
    }

    /// The number Windows gave itself when it was installed.
    pub fn system_id() -> Option<String> {
        registered(HKEY_LOCAL_MACHINE, r"SOFTWARE\Microsoft\Cryptography", "MachineGuid")
    }
    /// A text in the registry, with the variables in it filled in.
    fn registered(root: HKEY, key: &str, value: &str) -> Option<String> {
        let wide = |text: &str| text.encode_utf16().chain([0]).collect::<Vec<u16>>();
        let (key, value, mut out) = (wide(key), wide(value), vec![0u16; 32768]);
        let mut size = mem::size_of_val(&out[..]) as u32;
        let flags = RRF_RT_REG_SZ | RRF_SUBKEY_WOW6464KEY;
        // SAFETY: both names end with a zero, and `size` is the size of `out` in bytes.
        let failed =
            unsafe { RegGetValueW(root, key.as_ptr(), value.as_ptr(), flags, std::ptr::null_mut(), out.as_mut_ptr().cast(), &mut size) };
        // With variables filled in, the size covers more than the text: it ends at its zero.
        let text = String::from_utf16_lossy(out.split(|c| *c == 0).next()?);
        Some(text).filter(|t| failed == 0 && !t.is_empty())
    }
    /// PATH as it is now for what is started anew.
    pub fn added_to_path() -> Vec<PathBuf> {
        let machine = registered(HKEY_LOCAL_MACHINE, r"SYSTEM\CurrentControlSet\Control\Session Manager\Environment", "Path");
        let user = registered(HKEY_CURRENT_USER, "Environment", "Path");
        [machine, user].into_iter().flatten().flat_map(|p| std::env::split_paths(&p).collect::<Vec<_>>()).collect()
    }

    pub fn family(root: u32) -> Vec<(Proc, u32)> {
        let mut below: HashMap<u32, Vec<u32>> = HashMap::new();
        // SAFETY: the snapshot is checked and closed; the entry carries its size as the call demands.
        unsafe {
            let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
            if snapshot == INVALID_HANDLE_VALUE {
                return vec![];
            }
            let mut entry: PROCESSENTRY32W = mem::zeroed();
            entry.dwSize = mem::size_of::<PROCESSENTRY32W>() as u32;
            let mut more = Process32FirstW(snapshot, &mut entry);
            while more != 0 {
                below.entry(entry.th32ParentProcessID).or_default().push(entry.th32ProcessID);
                more = Process32NextW(snapshot, &mut entry);
            }
            CloseHandle(snapshot);
        }
        let Some(root_started) = (root != 0).then(|| started(root)).flatten() else {
            return vec![];
        };
        let (mut out, mut look) = (Vec::new(), vec![(root, root_started)]);
        while let Some((parent, since)) = look.pop() {
            for pid in below.remove(&parent).unwrap_or_default() {
                // A child is younger than its parent; otherwise the number of the parent is used again.
                if let Some(born) = started(pid).filter(|born| *born >= since) {
                    out.push((Proc { pid, started: born }, parent));
                    look.push((pid, born));
                }
            }
        }
        out
    }

    /// The file a program was started from.
    pub fn image(pid: u32) -> Option<PathBuf> {
        let mut name = [0u16; 2048];
        let mut size = name.len() as u32;
        // SAFETY: the handle is checked and closed, and `size` is the length of `name`.
        let ok = unsafe {
            let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if handle.is_null() {
                return None;
            }
            let ok = QueryFullProcessImageNameW(handle, PROCESS_NAME_WIN32, name.as_mut_ptr(), &mut size);
            CloseHandle(handle);
            ok != 0
        };
        ok.then(|| PathBuf::from(String::from_utf16_lossy(&name[..size as usize])))
    }

    pub fn kill(pid: u32) {
        // SAFETY: the handle is checked and closed.
        unsafe {
            let handle = OpenProcess(PROCESS_TERMINATE, 0, pid);
            if !handle.is_null() {
                TerminateProcess(handle, 1);
                CloseHandle(handle);
            }
        }
    }
}

/// Every Harness is a process group of its own. What it starts stays findable by the group even when the program in between is gone.
/// Nothing ends them together with this program when it is killed: the service it runs in does (`KillMode=control-group`), and
/// what is noted in the journal is ended at the next start.
#[cfg(not(windows))]
mod os {
    use std::{collections::HashSet, fs, path::PathBuf};

    use super::Proc;

    /// Where installers put programs for one user. A service is started without them in its PATH.
    pub fn added_to_path() -> Vec<std::path::PathBuf> {
        let home = crate::setup::home();
        let own = [".local/bin", "bin", ".npm-global/bin", ".bun/bin", ".cargo/bin"].map(|f| home.join(f));
        own.into_iter().chain(["/usr/local/bin", "/opt/homebrew/bin"].map(Into::into)).filter(|f| f.is_dir()).collect()
    }

    /// The number the system got when it was installed.
    pub fn system_id() -> Option<String> {
        let id = std::fs::read_to_string("/etc/machine-id").ok()?.trim().to_owned();
        (!id.is_empty()).then_some(id)
    }

    pub fn end_together() -> Result<(), String> {
        Ok(())
    }

    struct Seen {
        proc: Proc,
        parent: u32,
        group: u32,
    }
    /// `/proc/<pid>/stat`: the name is in brackets and may contain anything, so what follows the last bracket is read.
    fn read(stat: &str) -> Option<Seen> {
        let (pid, _) = stat.split_once(' ')?;
        let rest: Vec<&str> = stat.rsplit_once(')')?.1.split_whitespace().collect();
        if matches!(*rest.first()?, "Z" | "X") {
            return None; // it has ended, only nobody has asked how
        }
        let number = |i: usize| rest.get(i)?.parse::<u64>().ok();
        let proc = Proc { pid: pid.parse().ok()?, started: number(19)? };
        Some(Seen { proc, parent: number(1)? as u32, group: number(2)? as u32 })
    }
    fn look(pid: u32) -> Option<Seen> {
        read(&fs::read_to_string(format!("/proc/{pid}/stat")).ok()?)
    }

    pub fn started(pid: u32) -> Option<u64> {
        look(pid).map(|s| s.proc.started)
    }
    /// The present, as `started` counts it: ticks since the computer was started.
    pub fn now() -> u64 {
        let uptime = fs::read_to_string("/proc/uptime").unwrap_or_default();
        uptime.split(' ').next().and_then(|s| s.parse::<f64>().ok()).map_or(0, |s| (s * SECOND as f64) as u64)
    }
    pub const SECOND: u64 = 100;

    /// Bytes of memory that can be had without swapping.
    pub fn free_memory() -> Option<u64> {
        let info = fs::read_to_string("/proc/meminfo").ok()?;
        let line = info.lines().find_map(|l| l.strip_prefix("MemAvailable:"))?;
        Some(line.trim().trim_end_matches("kB").trim().parse::<u64>().ok()? * 1024)
    }

    pub fn family(root: u32) -> Vec<(Proc, u32)> {
        let names = fs::read_dir("/proc").into_iter().flatten().flatten().filter_map(|e| e.file_name().to_str()?.parse().ok());
        below(names.filter_map(look).collect(), root, std::process::id())
    }
    fn below(mut rest: Vec<Seen>, root: u32, me: u32) -> Vec<(Proc, u32)> {
        let (mut known, mut out) = (HashSet::from([root]), Vec::new());
        rest.retain(|s| s.proc.pid != root && s.proc.pid != me);
        loop {
            // The group of this program may hold others that were not started here.
            let is_below = |s: &Seen| known.contains(&s.parent) || (s.group != me && known.contains(&s.group));
            let (found, others): (Vec<Seen>, Vec<Seen>) = rest.into_iter().partition(is_below);
            if found.is_empty() {
                return out;
            }
            known.extend(found.iter().map(|s| s.proc.pid));
            out.extend(found.into_iter().map(|s| (s.proc, s.parent)));
            rest = others;
        }
    }

    pub fn image(pid: u32) -> Option<PathBuf> {
        fs::read_link(format!("/proc/{pid}/exe")).ok()
    }

    pub fn kill(pid: u32) {
        if let Ok(pid @ 2..) = i32::try_from(pid) {
            // SAFETY: only a number goes in.
            unsafe { libc::kill(pid, libc::SIGKILL) };
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn who_belongs_to_whom() {
            let stat = |pid: u32, state: &str, parent: u32, group: u32| {
                format!("{pid} (a) (b) c) {state} {parent} {group} 1 0 -1 0 0 0 0 0 0 0 0 0 20 0 1 0 {} 0 0", pid * 10)
            };
            let seen = |line: String| read(&line);
            let all = [
                stat(10, "S", 5, 10),
                stat(11, "S", 10, 10),
                stat(12, "S", 1, 10),
                stat(13, "Z", 10, 10),
                stat(20, "S", 1, 20),
                stat(6, "S", 5, 5),
            ];
            let below = below(all.into_iter().filter_map(seen).collect(), 10, 5);
            assert_eq!(below, [(Proc { pid: 11, started: 110 }, 10), (Proc { pid: 12, started: 120 }, 1)]);
            assert!(started(std::process::id()).is_some() && now() > 0 && free_memory().is_some());
        }
    }
}

/// Everything below a program, each with the number of the one that started it.
pub use os::family;
use os::kill;
pub fn descendants(root: u32) -> Vec<Proc> {
    family(root).into_iter().map(|(p, _)| p).collect()
}
pub use os::{SECOND, added_to_path, end_together, free_memory, image, now, started, system_id};

#[cfg(all(test, windows))]
mod tests {
    /// A single wrong character in it and nothing could be started any more.
    #[test]
    fn the_path_of_new_programs() {
        let all = super::added_to_path();
        assert!(!all.is_empty() && all.iter().all(|p| !p.to_string_lossy().contains('\0')));
    }
}
