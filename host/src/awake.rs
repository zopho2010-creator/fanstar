//! Whether this computer may go to sleep. Its own power settings stay as they are: Windows is asked, and forgets it when this
//! program ends. The screen goes dark as usual.
use fan_protocol::Awake;

/// On its battery the computer only stays awake for work, or it would be empty in the morning.
pub fn wanted(choice: Awake, at_work: bool, on_battery: bool) -> bool {
    match choice {
        Awake::Off => false,
        Awake::Work => at_work,
        Awake::Always => at_work || !on_battery,
    }
}

#[cfg(windows)]
mod system {
    use std::{mem, ptr};

    use windows_sys::Win32::{
        Foundation::{HANDLE, INVALID_HANDLE_VALUE},
        System::{
            Power::{
                GetPwrCapabilities, GetSystemPowerStatus, PowerClearRequest, PowerCreateRequest, PowerRequestExecutionRequired,
                PowerRequestSystemRequired, PowerSetRequest, SYSTEM_POWER_CAPABILITIES, SYSTEM_POWER_STATUS,
            },
            SystemServices::POWER_REQUEST_CONTEXT_VERSION,
            Threading::{POWER_REQUEST_CONTEXT_SIMPLE_STRING, REASON_CONTEXT, REASON_CONTEXT_0},
        },
        UI::WindowsAndMessaging::{CreateWindowExW, DefWindowProcW, DestroyWindow, SC_MONITORPOWER, WM_SYSCOMMAND},
    };

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain([0]).collect()
    }

    /// What Windows is asked for. It counts as long as this program lives.
    pub struct Hold(HANDLE);
    // SAFETY: a handle belongs to the whole program, not to one thread.
    unsafe impl Send for Hold {}

    impl Hold {
        pub fn new() -> Option<Self> {
            let mut why = wide("繁星：Bot 正在使用这台电脑");
            let context = REASON_CONTEXT {
                Version: POWER_REQUEST_CONTEXT_VERSION,
                Flags: POWER_REQUEST_CONTEXT_SIMPLE_STRING,
                Reason: REASON_CONTEXT_0 { SimpleReasonString: why.as_mut_ptr() },
            };
            // SAFETY: the text outlives the call, which copies it.
            let handle = unsafe { PowerCreateRequest(&context) };
            (!handle.is_null() && handle != INVALID_HANDLE_VALUE).then_some(Self(handle))
        }
        pub fn set(&self, awake: bool) -> bool {
            // SAFETY: the handle is a power request and never closed.
            unsafe {
                if awake {
                    // The second keeps this program going where the computer only dozes; elsewhere it does nothing.
                    PowerSetRequest(self.0, PowerRequestExecutionRequired);
                    PowerSetRequest(self.0, PowerRequestSystemRequired) != 0
                } else {
                    PowerClearRequest(self.0, PowerRequestExecutionRequired);
                    PowerClearRequest(self.0, PowerRequestSystemRequired) != 0
                }
            }
        }
    }

    pub fn on_battery() -> bool {
        // SAFETY: the structure is plain memory.
        unsafe {
            let mut status: SYSTEM_POWER_STATUS = mem::zeroed();
            GetSystemPowerStatus(&mut status) != 0 && status.ACLineStatus == 0
        }
    }

    /// Some computers begin to doze as soon as their screen is dark: there it is left alone.
    pub fn has_screen_switch() -> bool {
        // SAFETY: the structure is plain memory.
        unsafe {
            let mut can: SYSTEM_POWER_CAPABILITIES = mem::zeroed();
            GetPwrCapabilities(&mut can) && !can.AoAc
        }
    }

    /// The mouse or the keyboard switches it on again.
    pub fn screen_off() -> bool {
        // SAFETY: the window is checked, belongs to this thread and is destroyed; it is never shown.
        unsafe {
            let (class, none) = (wide("STATIC"), ptr::null_mut());
            let window = CreateWindowExW(0, class.as_ptr(), ptr::null(), 0, 0, 0, 0, 0, none, none, none, ptr::null());
            if window.is_null() {
                return false;
            }
            DefWindowProcW(window, WM_SYSCOMMAND, SC_MONITORPOWER as usize, 2);
            DestroyWindow(window);
            true
        }
    }
}

#[cfg(not(windows))]
mod system {
    /// Elsewhere it is up to the computer.
    pub struct Hold;
    impl Hold {
        pub fn new() -> Option<Self> {
            None
        }
        pub fn set(&self, _: bool) -> bool {
            false
        }
    }
    pub fn on_battery() -> bool {
        false
    }
    pub fn has_screen_switch() -> bool {
        false
    }
    pub fn screen_off() -> bool {
        false
    }
}

pub use system::{Hold, has_screen_switch, on_battery, screen_off};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn when_it_stays_awake() {
        let at = |choice| [(false, false), (true, false), (false, true), (true, true)].map(|(work, battery)| wanted(choice, work, battery));
        assert_eq!(at(Awake::Off), [false; 4]);
        assert_eq!(at(Awake::Work), [false, true, false, true]);
        assert_eq!(at(Awake::Always), [true, true, false, true]);
    }

    /// By hand: the screen goes dark until the mouse is moved.
    #[cfg(windows)]
    #[test]
    #[ignore = "switches the screen off"]
    fn the_real_screen() {
        assert!(has_screen_switch() && screen_off());
    }

    /// Asked of Windows itself: another program may keep it awake as well, so only that it does is told.
    #[cfg(windows)]
    #[test]
    fn windows_takes_it() {
        use windows_sys::Win32::System::Power::{CallNtPowerInformation, ES_SYSTEM_REQUIRED, SystemExecutionState};
        let hold = Hold::new().expect("a request");
        assert!(hold.set(true));
        let mut state = 0u32;
        // SAFETY: `state` is what this question is answered with.
        let failed = unsafe { CallNtPowerInformation(SystemExecutionState, std::ptr::null(), 0, (&raw mut state).cast(), 4) };
        assert!(failed == 0 && state & ES_SYSTEM_REQUIRED != 0, "{failed} {state:x}");
        assert!(hold.set(false));
    }
}
