//! macOS: a click on the Dock's icon opens the window that was closed. After Aeri (GPL-3.0),
//! src/macos.rs at 730d6a0.

use std::sync::OnceLock;

use objc2::rc::Retained;
use objc2::runtime::NSObjectProtocol;
use objc2::{MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_foundation::{NSAppleEventDescriptor, NSAppleEventManager, NSObject};

use crate::window::{Wake, Waker};

/// Whom the Dock tells.
static DOCK: OnceLock<Waker> = OnceLock::new();

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "LyrivoDock"]
    struct Dock;

    unsafe impl NSObjectProtocol for Dock {}

    impl Dock {
        #[unsafe(method(reopen:reply:))]
        fn reopen(&self, _event: &NSAppleEventDescriptor, _reply: &NSAppleEventDescriptor) {
            if let Some(wake) = DOCK.get() {
                wake(Wake::Show(None));
            }
        }
    }
);

/// winit owns the program's delegate, so the event is taken where it comes in.
pub fn hear_dock(wake: Waker) {
    const CORE: u32 = u32::from_be_bytes(*b"aevt");
    const REOPEN: u32 = u32::from_be_bytes(*b"rapp");
    let Some(main) = MainThreadMarker::new() else { return };
    if DOCK.set(wake).is_err() {
        return;
    }
    // SAFETY: a plain `init` of NSObject, and a selector this class has with these arguments.
    unsafe {
        let dock: Retained<Dock> = msg_send![super(Dock::alloc(main).set_ivars(())), init];
        let events = NSAppleEventManager::sharedAppleEventManager();
        let () = msg_send![&events, setEventHandler: &*dock, andSelector: sel!(reopen:reply:), forEventClass: CORE, andEventID: REOPEN];
        // The manager does not keep it, and it is needed as long as the program runs.
        std::mem::forget(dock);
    }
}
