//! A program in a room of Windows: an AppContainer. It has no right to anything of the user but what a folder grants to one of its
//! keys, and none to the network. No administrator and no driver is needed.
use std::{
    ffi::{OsStr, OsString, c_void},
    mem::{size_of, zeroed},
    os::windows::{ffi::OsStrExt, process::CommandExt},
    path::Path,
    process::Command,
    ptr::{null, null_mut},
};

use tokio::net::windows::named_pipe::{NamedPipeServer, ServerOptions};
use windows_sys::Win32::{
    Foundation::{CloseHandle, GetLastError, HANDLE, HANDLE_FLAG_INHERIT, INVALID_HANDLE_VALUE, LocalFree, SetHandleInformation},
    Security::{
        Authorization::{
            ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, ConvertStringSidToSidW, SDDL_REVISION_1,
        },
        DeriveCapabilitySidsFromName,
        Isolation::{CreateAppContainerProfile, DeleteAppContainerProfile, DeriveAppContainerSidFromAppContainerName},
        PSECURITY_DESCRIPTOR, PSID, SECURITY_ATTRIBUTES, SECURITY_CAPABILITIES, SID_AND_ATTRIBUTES,
    },
    System::{
        Console::{GetStdHandle, STD_ERROR_HANDLE, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE},
        Environment::GetCommandLineW,
        JobObjects::{
            AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_ACTIVE_PROCESS, JOB_OBJECT_LIMIT_JOB_MEMORY,
            JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOBOBJECT_BASIC_UI_RESTRICTIONS, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
            JobObjectBasicUIRestrictions, JobObjectExtendedLimitInformation, SetInformationJobObject,
        },
        Threading::{
            CREATE_NO_WINDOW, CREATE_SUSPENDED, CREATE_UNICODE_ENVIRONMENT, CreateProcessW, DeleteProcThreadAttributeList,
            EXTENDED_STARTUPINFO_PRESENT, GetExitCodeProcess, INFINITE, InitializeProcThreadAttributeList,
            PROC_THREAD_ATTRIBUTE_HANDLE_LIST, PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES, PROCESS_INFORMATION, ResumeThread,
            STARTF_USESTDHANDLES, STARTUPINFOEXW, TerminateProcess, UpdateProcThreadAttribute, WaitForSingleObject,
        },
    },
};

use super::Inside;
use crate::setup::{Res, text};

/// `SE_GROUP_ENABLED`: the key counts.
const ENABLED: u32 = 4;
/// More than any of them needs; what runs away stops here and not at the end of the memory of the computer.
const MOST_MEMORY: usize = 4 << 30;
const MOST_PROGRAMS: u32 = 64;

fn wide(text: impl AsRef<OsStr>) -> Vec<u16> {
    text.as_ref().encode_wide().chain([0]).collect()
}
fn failed(what: &str) -> String {
    // SAFETY: only reads a number of this thread.
    format!("{what}: {}", unsafe { GetLastError() })
}

/// A SID as text, which is how it is kept everywhere here.
///
/// # Safety
/// `sid` is a valid SID.
unsafe fn told(sid: PSID) -> Res<String> {
    // SAFETY: the text Windows makes ends with a zero, and is freed after it was copied.
    unsafe {
        let mut out = null_mut();
        if ConvertSidToStringSidW(sid, &mut out) == 0 {
            return Err(failed("sid"));
        }
        let len = (0..).take_while(|n| *out.add(*n) != 0).count();
        let said = String::from_utf16_lossy(std::slice::from_raw_parts(out, len));
        LocalFree(out.cast());
        Ok(said)
    }
}
/// `ERROR_ALREADY_EXISTS`.
const THERE: i32 = 0x800700B7_u32 as i32;

/// Who a room of this name is for Windows. It has to know a room before anything can start in it.
pub fn who(name: &str) -> Res<String> {
    let mut sid = null_mut();
    let known = wide(name);
    // SAFETY: the name ends with a zero. The few bytes of the SID are left to the end of the program.
    unsafe {
        let code = CreateAppContainerProfile(known.as_ptr(), known.as_ptr(), known.as_ptr(), null(), 0, &mut sid);
        if code != 0 && code != THERE {
            return Err(format!("room: {code:#x}"));
        }
        match DeriveAppContainerSidFromAppContainerName(wide(name).as_ptr(), &mut sid) {
            0 => told(sid),
            code => Err(format!("room: {code:#x}")),
        }
    }
}
/// Nothing will start in it any more. Whether that is done.
pub fn forget(name: &str) -> bool {
    // SAFETY: the name ends with a zero.
    unsafe { DeleteAppContainerProfile(wide(name).as_ptr()) == 0 }
}
/// A key as Windows knows it. A room that has it may do what a folder grants to it.
pub fn key(name: &str) -> Res<String> {
    let (mut groups, mut many, mut sids, mut count) = (null_mut(), 0, null_mut(), 0);
    // SAFETY: the name ends with a zero, and the first of the list is there when the call says so.
    unsafe {
        if DeriveCapabilitySidsFromName(wide(name).as_ptr(), &mut groups, &mut many, &mut sids, &mut count) == 0 || count == 0 {
            return Err(failed("key"));
        }
        told(*sids)
    }
}

fn icacls(path: &Path, args: &[&str]) -> Res<String> {
    let windows = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
    let mut command = Command::new(Path::new(&windows).join("System32\\icacls.exe"));
    let done = command.creation_flags(CREATE_NO_WINDOW).arg(path).args(args).output().map_err(text)?;
    let said = String::from_utf8_lossy(&done.stdout).into_owned();
    if done.status.success() { Ok(said) } else { Err(format!("icacls {}: {said}", path.display())) }
}
/// Who has this key may use this file, or this folder with everything in it. Done once, and looked at before every start.
pub fn open(path: &Path, name: &str, write: bool) -> Res<()> {
    let sid = key(name)?;
    if icacls(path, &[])?.contains(&sid) {
        return Ok(());
    }
    let what = match (path.is_dir(), write) {
        (true, true) => "(OI)(CI)(M)",
        (true, false) => "(OI)(CI)(RX)",
        (false, true) => "(M)",
        (false, false) => "(RX)",
    };
    icacls(path, &["/grant", &format!("*{sid}:{what}"), "/Q"]).map(drop)
}

/// Whom a pipe lets in: this user, and one room.
pub struct Guard(PSECURITY_DESCRIPTOR);
// SAFETY: it is only read after it was made.
unsafe impl Send for Guard {}
// SAFETY: as above.
unsafe impl Sync for Guard {}
impl Guard {
    pub fn new(room: &str) -> Res<Self> {
        let rules = wide(format!("D:P(A;;GA;;;OW)(A;;GRGW;;;{room})"));
        let mut made = null_mut();
        // SAFETY: the rules end with a zero, and what is made is freed with this.
        match unsafe { ConvertStringSecurityDescriptorToSecurityDescriptorW(rules.as_ptr(), SDDL_REVISION_1, &mut made, null_mut()) } {
            0 => Err(failed("guard")),
            _ => Ok(Self(made)),
        }
    }
    pub fn pipe(&self, name: &str, first: bool) -> std::io::Result<NamedPipeServer> {
        let length = size_of::<SECURITY_ATTRIBUTES>() as u32;
        let mut rules = SECURITY_ATTRIBUTES { nLength: length, lpSecurityDescriptor: self.0, bInheritHandle: 0 };
        // SAFETY: the rules live longer than the call.
        unsafe { ServerOptions::new().first_pipe_instance(first).create_with_security_attributes_raw(name, (&raw mut rules).cast()) }
    }
}
impl Drop for Guard {
    fn drop(&mut self) {
        // SAFETY: made by the call that wants it freed like this.
        unsafe { LocalFree(self.0) };
    }
}

/// The rest of the command line of this program, word for word: quoting it anew could change it.
fn arguments() -> Vec<u16> {
    // SAFETY: Windows keeps this text, ending with a zero, as long as the program runs.
    let all = unsafe {
        let line = GetCommandLineW();
        std::slice::from_raw_parts(line, (0..).take_while(|n| *line.add(*n) != 0).count())
    };
    let mut quoted = false;
    let end = all.iter().position(|c| {
        quoted ^= *c == u16::from(b'"');
        !quoted && (*c == u16::from(b' ') || *c == u16::from(b'\t'))
    });
    end.map_or(vec![], |end| all[end..].to_vec())
}

/// Starts the program in its room in place of this one, with the same input and output, and ends as it ends. Whoever ends this
/// program ends everything in the room.
pub fn enter(inside: &Inside, env: &[(OsString, OsString)]) -> Res<i32> {
    // SAFETY: every pointer is to something of this function, which outlives the calls; sizes are those of the types.
    unsafe {
        let mut sid: PSID = null_mut();
        if DeriveAppContainerSidFromAppContainerName(wide(&inside.name).as_ptr(), &mut sid) != 0 {
            return Err("room".into());
        }
        let mut keys = Vec::new();
        for name in &inside.keys {
            let mut one: PSID = null_mut();
            if ConvertStringSidToSidW(wide(key(name)?).as_ptr(), &mut one) == 0 {
                return Err(failed("key"));
            }
            keys.push(SID_AND_ATTRIBUTES { Sid: one, Attributes: ENABLED });
        }
        let rights = SECURITY_CAPABILITIES {
            AppContainerSid: sid,
            Capabilities: keys.as_mut_ptr(),
            CapabilityCount: keys.len() as u32,
            Reserved: 0,
        };
        let mut start: STARTUPINFOEXW = zeroed();
        start.StartupInfo.cb = size_of::<STARTUPINFOEXW>() as u32;
        start.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
        let given = [STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE].map(|which| GetStdHandle(which));
        [start.StartupInfo.hStdInput, start.StartupInfo.hStdOutput, start.StartupInfo.hStdError] = given;
        // Only these go along, not whatever else this program may have been left with.
        let mut along: Vec<HANDLE> = given.into_iter().filter(|h| !h.is_null() && *h != INVALID_HANDLE_VALUE).collect();
        along.sort();
        along.dedup();
        for handle in &along {
            SetHandleInformation(*handle, HANDLE_FLAG_INHERIT, HANDLE_FLAG_INHERIT);
        }

        let mut size = 0;
        InitializeProcThreadAttributeList(null_mut(), 2, 0, &mut size);
        let mut list = vec![0u8; size];
        start.lpAttributeList = list.as_mut_ptr().cast();
        let set = |which: u32, what: *const c_void, size: usize| {
            UpdateProcThreadAttribute(start.lpAttributeList, 0, which as usize, what, size, null_mut(), null()) != 0
        };
        let ready = InitializeProcThreadAttributeList(start.lpAttributeList, 2, 0, &mut size) != 0
            && set(PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES, (&raw const rights).cast(), size_of::<SECURITY_CAPABILITIES>())
            && set(PROC_THREAD_ATTRIBUTE_HANDLE_LIST, along.as_ptr().cast(), size_of::<HANDLE>() * along.len());
        if !ready {
            return Err(failed("attributes"));
        }

        let job = CreateJobObjectW(null(), null());
        let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = zeroed();
        limits.BasicLimitInformation.LimitFlags =
            JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE | JOB_OBJECT_LIMIT_ACTIVE_PROCESS | JOB_OBJECT_LIMIT_JOB_MEMORY;
        limits.BasicLimitInformation.ActiveProcessLimit = MOST_PROGRAMS;
        limits.JobMemoryLimit = MOST_MEMORY;
        // All of them: neither the clipboard nor windows of others, no signing out, no other settings of the screen.
        let screen = JOBOBJECT_BASIC_UI_RESTRICTIONS { UIRestrictionsClass: 0xff };
        let (all, some) = (size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>(), size_of::<JOBOBJECT_BASIC_UI_RESTRICTIONS>());
        let limited = !job.is_null()
            && SetInformationJobObject(job, JobObjectExtendedLimitInformation, (&raw const limits).cast(), all as u32) != 0
            && SetInformationJobObject(job, JobObjectBasicUIRestrictions, (&raw const screen).cast(), some as u32) != 0;
        if !limited {
            return Err(failed("job"));
        }

        let mut line: Vec<u16> = wide(format!("\"{}\"", inside.program.display()));
        line.pop();
        line.extend(arguments());
        line.push(0);
        let mut block: Vec<u16> = Vec::new();
        for (name, value) in env {
            block.extend(name.encode_wide().chain([u16::from(b'=')]).chain(value.encode_wide()).chain([0]));
        }
        block.push(0);
        let mut made: PROCESS_INFORMATION = zeroed();
        let flags = EXTENDED_STARTUPINFO_PRESENT | CREATE_SUSPENDED | CREATE_UNICODE_ENVIRONMENT | CREATE_NO_WINDOW;
        let started = CreateProcessW(
            wide(&inside.program).as_ptr(),
            line.as_mut_ptr(),
            null(),
            null(),
            1,
            flags,
            block.as_ptr().cast(),
            null(),
            &raw const start.StartupInfo,
            &mut made,
        );
        if started == 0 {
            return Err(failed("start"));
        }
        DeleteProcThreadAttributeList(start.lpAttributeList);
        // It must not do anything before its limits hold.
        if AssignProcessToJobObject(job, made.hProcess) == 0 {
            TerminateProcess(made.hProcess, 1);
            return Err(failed("limits"));
        }
        ResumeThread(made.hThread);
        CloseHandle(made.hThread);
        // Else whoever reads its output would wait for this program as well.
        for handle in along {
            CloseHandle(handle);
        }
        WaitForSingleObject(made.hProcess, INFINITE);
        let mut code = 1;
        GetExitCodeProcess(made.hProcess, &mut code);
        Ok(code as i32)
    }
}
