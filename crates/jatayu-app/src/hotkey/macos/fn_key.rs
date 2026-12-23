//! The Fn key (the globe key) on a Mac, on its own.
//!
//! The plugin registers hotkeys with the system, which has none for Fn: it is
//! a modifier, and says nothing but that the modifiers changed. So AppKit is
//! asked for the keyboard's events instead: from every other application with
//! a global monitor, from this one with a local monitor, since neither hears
//! the other's. macOS gives them only to an application allowed Accessibility,
//! which is what pasting already needs.
//!
//! The monitors are up only while Fn is somebody's shortcut. Of every key but
//! Fn they are told that one went down, and [`fn_watch`] is told only that:
//! which key it was is never read.

use std::cell::RefCell;
use std::ptr::NonNull;
use std::sync::Mutex;
use std::time::Duration;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{class, msg_send};
use tauri::AppHandle;

use super::super::fn_watch::{GRACE, Input, Output, Watch};
use super::super::{Binding, activate};

/// `NSEventTypeKeyDown` and `NSEventTypeFlagsChanged`, and the masks for them.
const KEY_DOWN: usize = 10;
const FLAGS_CHANGED: usize = 12;
const MASK: u64 = (1 << KEY_DOWN) | (1 << FLAGS_CHANGED);

/// `kVK_Function`.
const FN_KEY_CODE: u16 = 63;
/// `NSEventModifierFlagFunction`.
const FN_FLAG: usize = 1 << 23;
/// Shift, Control, Option and Command, of `NSEventModifierFlags`.
const OTHER_FLAGS: usize = (1 << 17) | (1 << 18) | (1 << 19) | (1 << 20);

/// How often to ask whether Accessibility has been allowed yet.
const ASK_AGAIN: Duration = Duration::from_secs(2);

/// Who has Fn, and what it has done.
struct Claim {
    app: AppHandle,
    binding: Binding,
    watch: Watch,
    /// Tells this claim from a later one, for what outlives it.
    id: u64,
}

struct Inner {
    claim: Option<Claim>,
    claims: u64,
}

static INNER: Mutex<Inner> = Mutex::new(Inner { claim: None, claims: 0 });

thread_local! {
    /// The monitors, on the main thread, where AppKit gave them.
    static MONITORS: RefCell<Vec<Retained<AnyObject>>> = const { RefCell::new(Vec::new()) };
}

/// Make Fn `binding`'s, asking for Accessibility if it has not been allowed.
/// Listening begins at once, or as soon as it is.
pub fn claim(app: &AppHandle, binding: Binding) {
    let id = {
        let mut inner = INNER.lock().expect("fn key lock");
        if inner.claim.as_ref().is_some_and(|c| c.binding == binding) {
            return;
        }
        inner.claims += 1;
        let id = inner.claims;
        inner.claim = Some(Claim { app: app.clone(), binding, watch: Watch::default(), id });
        id
    };
    let app = app.clone();
    if ax::trusted(true) {
        listen(&app, id);
        return;
    }
    tauri::async_runtime::spawn(async move {
        while claimed_as(id) {
            if ax::trusted(false) {
                listen(&app, id);
                return;
            }
            tokio::time::sleep(ASK_AGAIN).await;
        }
    });
}

/// Give Fn back.
pub fn release(app: &AppHandle) {
    INNER.lock().expect("fn key lock").claim = None;
    let done = app.run_on_main_thread(|| {
        // Claimed again before this ran: that claim's monitors are these.
        if INNER.lock().expect("fn key lock").claim.is_none() {
            remove_monitors();
        }
    });
    if let Err(e) = done {
        tracing::warn!(error = %e, "the Fn key could not be given back");
    }
}

/// Why Fn is not heard, if it is not.
pub fn problem() -> Option<String> {
    (!ax::trusted(false)).then(|| {
        "to hear Fn, allow Jatayu in System Settings → Privacy & Security → Accessibility".into()
    })
}

fn claimed_as(id: u64) -> bool {
    INNER.lock().expect("fn key lock").claim.as_ref().is_some_and(|c| c.id == id)
}

fn listen(app: &AppHandle, id: u64) {
    let asked = app.run_on_main_thread(move || {
        if claimed_as(id) {
            remove_monitors();
            add_monitors();
        }
    });
    if let Err(e) = asked {
        tracing::warn!(error = %e, "the Fn key could not be listened for");
    }
}

/// On the main thread.
fn add_monitors() {
    let elsewhere = RcBlock::new(|event: NonNull<AnyObject>| {
        // SAFETY: AppKit hands the block a live NSEvent.
        heard(unsafe { event.as_ref() });
    });
    let here = RcBlock::new(|event: NonNull<AnyObject>| -> *mut AnyObject {
        // SAFETY: as above.
        heard(unsafe { event.as_ref() });
        // Passed on as it came.
        event.as_ptr()
    });
    // SAFETY: both are class methods of NSEvent taking an `NSEventMask`, which
    // is an `unsigned long long`, and a block of the type made above, which
    // AppKit copies. They answer an autoreleased object, or nil.
    let monitors: [Option<Retained<AnyObject>>; 2] = unsafe {
        [
            msg_send![
                class!(NSEvent),
                addGlobalMonitorForEventsMatchingMask: MASK,
                handler: &*elsewhere
            ],
            msg_send![
                class!(NSEvent),
                addLocalMonitorForEventsMatchingMask: MASK,
                handler: &*here
            ],
        ]
    };
    MONITORS.with_borrow_mut(|kept| kept.extend(monitors.into_iter().flatten()));
}

/// On the main thread.
fn remove_monitors() {
    for monitor in MONITORS.take() {
        // SAFETY: one of the monitors `add_monitors` was given, removed once.
        let _: () = unsafe { msg_send![class!(NSEvent), removeMonitor: &*monitor] };
    }
}

/// A key went down or the modifiers changed, here or in another application.
fn heard(event: &AnyObject) {
    // SAFETY: an NSEvent answers these for every event, and `keyCode` for the
    // two kinds the monitors ask for.
    let (kind, flags): (usize, usize) =
        unsafe { (msg_send![event, type], msg_send![event, modifierFlags]) };
    let input = if kind == KEY_DOWN {
        Input::Other
    } else {
        // SAFETY: as above.
        let code: u16 = unsafe { msg_send![event, keyCode] };
        match (code == FN_KEY_CODE, flags & FN_FLAG != 0) {
            (true, true) => Input::Down { alone: flags & OTHER_FLAGS == 0 },
            (true, false) => Input::Up,
            // Another modifier, going down or up.
            (false, _) => Input::Other,
        }
    };
    tell(input, None);
}

/// Tell the watch, and do what it says. `only` is the claim a wait was for.
fn tell(input: Input, only: Option<u64>) {
    let (output, app, binding, id) = {
        let mut inner = INNER.lock().expect("fn key lock");
        let Some(claim) = inner.claim.as_mut().filter(|c| only.is_none_or(|id| c.id == id)) else {
            return;
        };
        (claim.watch.hear(input), claim.app.clone(), claim.binding, claim.id)
    };
    match output {
        Output::Nothing => {}
        Output::Wait(press) => {
            tauri::async_runtime::spawn(async move {
                tokio::time::sleep(GRACE).await;
                tell(Input::Waited(press), Some(id));
            });
        }
        Output::Press => activate(&app, binding, true, None, None),
        Output::Release => activate(&app, binding, false, None, None),
        Output::Tap => {
            activate(&app, binding, true, None, None);
            activate(&app, binding, false, None, None);
        }
    }
}

/// Whether macOS lets this application hear the keyboard.
mod ax {
    use objc2::rc::Retained;
    use objc2::runtime::AnyObject;
    use objc2::{class, msg_send};

    #[link(name = "ApplicationServices", kind = "framework")]
    unsafe extern "C" {
        static kAXTrustedCheckOptionPrompt: *const AnyObject;
        fn AXIsProcessTrustedWithOptions(options: *const AnyObject) -> u8;
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        static kCFBooleanTrue: *const AnyObject;
    }

    /// `ask` puts up the system's own dialog if it does not.
    pub fn trusted(ask: bool) -> bool {
        if !ask {
            // SAFETY: no options is allowed, and asks nothing.
            return unsafe { AXIsProcessTrustedWithOptions(std::ptr::null()) } != 0;
        }
        // SAFETY: the two constants are a CFString and a CFBoolean, objects to
        // Foundation too, and so is the NSDictionary a CFDictionary; it lives
        // until the call is over.
        unsafe {
            let options: Retained<AnyObject> = msg_send![
                class!(NSDictionary),
                dictionaryWithObject: kCFBooleanTrue,
                forKey: kAXTrustedCheckOptionPrompt
            ];
            AXIsProcessTrustedWithOptions(Retained::as_ptr(&options)) != 0
        }
    }
}
