//! Keeps one copy of the app running per settings folder.
//!
//! Two copies would show two tray icons and both switch the EQ. A second start asks the first
//! copy to show its window and exits. The check is tied to the settings folder because that is
//! what the copies would fight over.

use std::path::Path;

#[cfg(target_os = "windows")]
mod imp {
    use super::Path;
    use windows_sys::Win32::Foundation::{
        CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE, WAIT_OBJECT_0,
    };
    use windows_sys::Win32::System::Threading::{CreateEventW, SetEvent, WaitForSingleObject};
    use windows_sys::Win32::UI::WindowsAndMessaging::{AllowSetForegroundWindow, ASFW_ANY};

    /// Held for as long as this copy runs; Windows releases it even after a crash.
    pub struct InstanceGuard {
        /// Named event: its existence marks the running copy, its signal means "show yourself".
        event: HANDLE,
    }

    fn event_name(data_dir: &Path) -> Vec<u16> {
        // Names may not contain backslashes and are limited to 260 characters.
        let folder: Vec<char> = data_dir
            .to_string_lossy()
            .to_lowercase()
            .replace('\\', "/")
            .chars()
            .collect();
        let tail: String = folder[folder.len().saturating_sub(200)..].iter().collect();
        format!("Local\\moondrop-hub:{tail}\0")
            .encode_utf16()
            .collect()
    }

    pub fn acquire(data_dir: &Path, show_existing: bool) -> Option<InstanceGuard> {
        let name = event_name(data_dir);
        // SAFETY: `name` is NUL-terminated and outlives the call; the handle is closed on drop.
        unsafe {
            let event = CreateEventW(std::ptr::null(), 0, 0, name.as_ptr());
            // Without an event (`null`) there is nothing to compare with, so just run.
            let already_running = !event.is_null() && GetLastError() == ERROR_ALREADY_EXISTS;
            let guard = InstanceGuard { event };
            if !already_running {
                return Some(guard);
            }
            if show_existing {
                // Lets the first copy come to the front; only this process may right now.
                AllowSetForegroundWindow(ASFW_ANY);
                SetEvent(event);
            }
            None
        }
    }

    impl InstanceGuard {
        /// `true` once for each time another start asked this copy to show its window.
        pub fn take_show_request(&self) -> bool {
            // SAFETY: `event` is a handle this guard owns; a zero timeout never blocks.
            !self.event.is_null() && unsafe { WaitForSingleObject(self.event, 0) } == WAIT_OBJECT_0
        }
    }

    impl Drop for InstanceGuard {
        fn drop(&mut self) {
            if !self.event.is_null() {
                // SAFETY: created by `acquire` and closed only here.
                unsafe { CloseHandle(self.event) };
            }
        }
    }
}

#[cfg(not(target_os = "windows"))]
mod imp {
    use super::Path;

    pub struct InstanceGuard;

    pub fn acquire(_data_dir: &Path, _show_existing: bool) -> Option<InstanceGuard> {
        Some(InstanceGuard)
    }

    impl InstanceGuard {
        pub fn take_show_request(&self) -> bool {
            false
        }
    }
}

pub use imp::InstanceGuard;

/// Claims the settings folder for this copy, or returns `None` when another copy has it. With
/// `show_existing`, that copy is asked to show its window.
pub fn acquire(data_dir: &Path, show_existing: bool) -> Option<InstanceGuard> {
    imp::acquire(data_dir, show_existing)
}

#[cfg(all(test, target_os = "windows"))]
mod tests {
    use super::*;

    #[test]
    fn second_start_yields_and_asks_the_first_to_show() {
        let dir = std::env::temp_dir().join(format!("Moondrop_Single_{}", std::process::id()));
        let first = acquire(&dir, true).expect("nothing is running yet");
        assert!(!first.take_show_request());

        // A silent start, like the one at login, must not pop up the window.
        assert!(acquire(&dir, false).is_none());
        assert!(!first.take_show_request());

        assert!(acquire(&dir, true).is_none());
        assert!(first.take_show_request());
        assert!(!first.take_show_request(), "each request counts once");

        assert!(acquire(&dir.join("other"), true).is_some(), "other folder");

        drop(first);
        assert!(acquire(&dir, true).is_some(), "free again after exit");
    }
}
