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
//! Fn they are told that one went down, and [`Watch`] is told only that:
//! which key it was is not kept, or looked at for anything but being Fn.
//!
//! While Settings is recording a shortcut there is one more, in this
//! application only, which needs no such permission: Fn pressed and let go
//! with nothing between is what was chosen ([`record`]).
//!
//! All of it happens on the main thread, so that a press and the release after
//! it are carried out in the order they came.

use std::cell::{Cell, RefCell};
use std::ptr::NonNull;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{class, msg_send};
use tauri::AppHandle;

use super::super::fn_watch::{GRACE, Input, Output, Watch};
use super::super::{Binding, activate, is_recording, take_back, tell_pressed};

/// `NSEventTypeKeyDown`, `NSEventTypeFlagsChanged` and
/// `NSEventTypeSystemDefined`, and the mask for the three.
const KEY_DOWN: usize = 10;
const FLAGS_CHANGED: usize = 12;
const SYSTEM_DEFINED: usize = 14;
const MASK: u64 = (1 << KEY_DOWN) | (1 << FLAGS_CHANGED) | (1 << SYSTEM_DEFINED);

/// `NX_SUBTYPE_AUX_CONTROL_BUTTONS`: the system-defined events that are the
/// volume, brightness and media keys. The others are not keys.
const MEDIA_KEYS: i16 = 8;

/// `kVK_Function`.
const FN_KEY_CODE: u16 = 63;
/// `NSEventModifierFlagFunction`.
const FN_FLAG: usize = 1 << 23;
/// Shift, Control, Option and Command, of `NSEventModifierFlags`.
const OTHER_FLAGS: usize = (1 << 17) | (1 << 18) | (1 << 19) | (1 << 20);

/// How often to ask whether Accessibility is allowed: until it is, and then in
/// case it is taken away and given again, which leaves the monitors deaf.
const ASK_AGAIN: Duration = Duration::from_secs(3);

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
    /// The one that is there while a shortcut is being recorded.
    static RECORDER: RefCell<Option<Retained<AnyObject>>> = const { RefCell::new(None) };
}

/// Listen for Fn on its own in this application's window, to be recorded as a
/// shortcut, or stop.
pub fn record(app: &AppHandle, on: bool) {
    let handle = app.clone();
    let done = app.run_on_main_thread(move || {
        if let Some(monitor) = RECORDER.take() {
            remove(&monitor);
        }
        if !on {
            return;
        }
        // Fn is down, and nothing else has been since.
        let alone = Cell::new(false);
        let block = RcBlock::new(move |event: NonNull<AnyObject>| -> *mut AnyObject {
            // SAFETY: AppKit hands the block a live NSEvent.
            match input(unsafe { event.as_ref() }) {
                Some(Input::Down { alone: only }) => alone.set(only),
                Some(Input::Up) if alone.replace(false) && is_recording(&handle) => {
                    tell_pressed(&handle, "Fn");
                }
                Some(_) => alone.set(false),
                None => {}
            }
            event.as_ptr()
        });
        // SAFETY: as in `add_monitors`.
        let monitor: Option<Retained<AnyObject>> = unsafe {
            msg_send![
                class!(NSEvent),
                addLocalMonitorForEventsMatchingMask: MASK,
                handler: &*block
            ]
        };
        RECORDER.set(monitor);
    });
    if let Err(e) = done {
        tracing::warn!(error = %e, "the Fn key could not be listened for");
    }
}

/// Make Fn `binding`'s, asking for Accessibility if it has not been allowed.
/// Listening begins at once, or as soon as it is.
pub fn claim(app: &AppHandle, binding: Binding) {
    let mut allowed = ax::trusted(true);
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
    if allowed {
        listen(app, id);
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        loop {
            tokio::time::sleep(ASK_AGAIN).await;
            if !claimed_as(id) {
                return;
            }
            let now = ax::trusted(false);
            if now && !allowed {
                listen(&app, id);
            }
            allowed = now;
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
        remove(&monitor);
    }
}

/// Remove a monitor AppKit gave, once. On the main thread.
fn remove(monitor: &AnyObject) {
    // SAFETY: a monitor AppKit gave for one of the two calls here, and its
    // only owner has just let go of it.
    let _: () = unsafe { msg_send![class!(NSEvent), removeMonitor: monitor] };
}

/// A key went down or the modifiers changed, here or in another application.
/// On the main thread, as everything that reaches [`tell`] is.
fn heard(event: &AnyObject) {
    if let Some(input) = input(event) {
        tell(input, None);
    }
}

/// What an event is to Fn, if it is anything.
fn input(event: &AnyObject) -> Option<Input> {
    // The paste and the copy this process presses are nobody's second key.
    if own::posted(event) {
        return None;
    }
    // SAFETY: an NSEvent answers these for every event.
    let (kind, flags): (usize, usize) =
        unsafe { (msg_send![event, type], msg_send![event, modifierFlags]) };
    Some(match kind {
        KEY_DOWN => Input::Other,
        FLAGS_CHANGED => {
            // SAFETY: a flags-changed event has the key code of its modifier.
            let code: u16 = unsafe { msg_send![event, keyCode] };
            match (code == FN_KEY_CODE, flags & FN_FLAG != 0) {
                (true, true) => Input::Down { alone: flags & OTHER_FLAGS == 0 },
                (true, false) => Input::Up,
                // Another modifier, going down or up.
                (false, _) => Input::Other,
            }
        }
        SYSTEM_DEFINED => {
            // SAFETY: a system-defined event has a subtype, a `short`.
            let subtype: i16 = unsafe { msg_send![event, subtype] };
            if subtype != MEDIA_KEYS {
                return None;
            }
            Input::Other
        }
        _ => return None,
    })
}

/// Tell the watch, and do what it says. `only` is the claim a wait was for.
fn tell(input: Input, only: Option<u64>) {
    let (output, app, binding, id) = {
        let mut inner = INNER.lock().expect("fn key lock");
        let Some(claim) = inner.claim.as_mut().filter(|c| only.is_none_or(|id| c.id == id)) else {
            return;
        };
        let output = claim.watch.hear(input, Instant::now());
        (output, claim.app.clone(), claim.binding, claim.id)
    };
    let edge = |pressed, at| activate(&app, binding, pressed, None, None, at);
    match output {
        Output::Nothing => {}
        Output::Wait(press) => {
            tauri::async_runtime::spawn(async move {
                tokio::time::sleep(GRACE).await;
                let _ = app.run_on_main_thread(move || tell(Input::Waited(press), Some(id)));
            });
        }
        Output::Press { since } => edge(true, since),
        Output::Release => edge(false, Instant::now()),
        Output::Tap { since } => {
            edge(true, since);
            edge(false, Instant::now());
        }
        Output::TakeBack { since } => take_back(&app, binding, since),
    }
}

/// Whether an event was posted by this very process.
mod own {
    use objc2::encode::{Encoding, RefEncode};
    use objc2::msg_send;
    use objc2::runtime::AnyObject;

    #[repr(C)]
    struct CGEvent {
        _opaque: [u8; 0],
    }

    // SAFETY: how AppKit's `CGEvent` property encodes a `CGEventRef`.
    unsafe impl RefEncode for CGEvent {
        const ENCODING_REF: Encoding = Encoding::Pointer(&Encoding::Struct("__CGEvent", &[]));
    }

    /// `kCGEventSourceUnixProcessID`.
    const SOURCE_PROCESS: u32 = 41;

    #[link(name = "ApplicationServices", kind = "framework")]
    unsafe extern "C" {
        fn CGEventGetIntegerValueField(event: *const CGEvent, field: u32) -> i64;
    }

    pub fn posted(event: &AnyObject) -> bool {
        // SAFETY: the CGEvent is the NSEvent's own, alive as long as it is, or
        // null, which is not asked anything.
        unsafe {
            let event: *const CGEvent = msg_send![event, CGEvent];
            !event.is_null()
                && CGEventGetIntegerValueField(event, SOURCE_PROCESS)
                    == i64::from(std::process::id())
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
