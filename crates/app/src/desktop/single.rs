//! Windows: one Lyrivo at a time. The first one makes an event with a name; a second one
//! finds it, sets it, and ends. Then the first one shows its window.

use std::sync::OnceLock;

use windows_sys::Win32::Foundation::{HANDLE, WAIT_OBJECT_0};
use windows_sys::Win32::System::Threading::{INFINITE, WaitForSingleObject};

use crate::window::{Wake, Waker};

/// The event, as a number: a handle is a pointer that threads may not share.
static EVENT: OnceLock<usize> = OnceLock::new();

#[cfg(not(feature = "demo"))]
/// Asks a Lyrivo that is running already to show its window. `false`: this is the first.
pub fn is_running() -> bool {
    use windows_sys::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError};
    use windows_sys::Win32::System::Threading::{CreateEventW, SetEvent};
    use windows_sys::Win32::UI::WindowsAndMessaging::{ASFW_ANY, AllowSetForegroundWindow};

    let name: Vec<u16> = "Local\\io.github.bardiat94.Lyrivo\0".encode_utf16().collect();
    // SAFETY: the name ends with a zero and lives through the call; the handle is only used
    // while the program runs.
    unsafe {
        let event = CreateEventW(std::ptr::null(), 0, 0, name.as_ptr());
        if event.is_null() {
            return false;
        }
        if GetLastError() == ERROR_ALREADY_EXISTS {
            // Only the program somebody just started may put a window in front; it passes that on.
            AllowSetForegroundWindow(ASFW_ANY);
            return SetEvent(event) != 0;
        }
        let _ = EVENT.set(event as usize);
    }
    false
}

/// Waits for later starts, on a thread that does nothing else.
pub fn listen(wake: Waker) {
    let Some(event) = EVENT.get().copied() else { return };
    let wait = move || {
        // SAFETY: the event is never closed.
        while unsafe { WaitForSingleObject(event as HANDLE, INFINITE) } == WAIT_OBJECT_0 {
            wake(Wake::Show(None));
        }
    };
    if let Err(e) = std::thread::Builder::new().name("later starts".into()).spawn(wait) {
        log::warn!("a second start will not show this window: {e}");
    }
}
