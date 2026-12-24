//! The iPhone's audio session, which an app has to set before it may record.
//!
//! iOS starts every app in the `SoloAmbient` category: it plays, and it does
//! not record. cpal opens the microphone through RemoteIO and follows the
//! session's interruptions, but it never chooses a category -- that is the
//! app's to decide -- so without this, talking to the assistant on an iPhone
//! opened a microphone that heard nothing. Android has no such step; its
//! permission is all (`MainActivity.kt`).
//!
//! So while an [`super::super::engine::AudioEngine`] runs, the session is
//! `PlayAndRecord` (or `Playback`, for an engine with only a speaker), on the
//! loudspeaker rather than the earpiece and allowed onto a Bluetooth headset,
//! in the default mode: the echo is cancelled here, by `sonora`, and Apple's
//! voice-chat processing on top of it would be a second canceller fighting the
//! first. When the last engine stops the session is deactivated with the
//! option that tells other apps -- the music it interrupted -- that they may
//! carry on.
//!
//! An active session is also what keeps the app running when the phone locks
//! or another app is in front: `UIBackgroundModes` has `audio` (Info.ios.plist),
//! so iOS leaves the process, and its connection to the computer, alone while
//! the session is active. Once the last engine has stopped and the session is
//! deactivated, iOS may suspend the app as it would any other. A phone call
//! or another app's audio interrupts the session; cpal stops its stream then
//! and, only when the system says it may resume, activates the session again
//! and restarts it -- telling nobody either way. So a conversation's engine
//! watches the microphone itself and opens it again, taking the session
//! again, until it is heard (`engine.rs`, "Failures"); nothing here follows
//! interruptions.
//!
//! The phone's own audio player (`phone::player`) plays through this same
//! session, and says from its first play until it is unloaded, pauses
//! included, that it holds it ([`player_holds_session`]). While it does, the
//! last engine to stop does not deactivate the session, which would stop the
//! player too, but puts its category back to `Playback`.

use std::ptr::null_mut;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use objc2::runtime::{AnyObject, Bool};
use objc2::{class, msg_send};

// `AVAudioSessionCategoryOptions`.
const DEFAULT_TO_SPEAKER: usize = 0x8;
const ALLOW_BLUETOOTH_HFP: usize = 0x4;
const ALLOW_BLUETOOTH_A2DP: usize = 0x20;
// `AVAudioSessionSetActiveOptionNotifyOthersOnDeactivation`.
const NOTIFY_OTHERS_ON_DEACTIVATION: usize = 1;

#[link(name = "AVFAudio", kind = "framework")]
unsafe extern "C" {
    static AVAudioSessionCategoryPlayAndRecord: *const AnyObject;
    static AVAudioSessionCategoryPlayback: *const AnyObject;
    static AVAudioSessionModeDefault: *const AnyObject;
}

/// Called once as the app starts, by the phone's shell. Here, nothing: the
/// session is the whole of it, and `UIBackgroundModes` (Info.ios.plist) lets
/// an active one keep the app going with the screen off.
pub fn install(_app: &tauri::AppHandle) {}

/// Whether an engine left paused gives its [`Hold`] back until it goes on.
pub const RESTS: bool = true;

/// Whether nothing but exact zeros means the microphone was taken. Not here:
/// see `android`.
pub const ZEROS_MEAN_TAKEN: bool = false;

/// How many engines hold the session.
static HELD: Mutex<usize> = Mutex::new(0);

/// Whether the phone's own player holds the session.
static PLAYER: AtomicBool = AtomicBool::new(false);

/// Whether another app was playing when the first engine took the session.
/// The player's hold is then an old one, from a podcast left paused, and it
/// is that app the session goes back to.
static OTHERS: AtomicBool = AtomicBool::new(false);

pub fn player_holds_session(on: bool) {
    PLAYER.store(on, Ordering::SeqCst);
}

/// Whether an engine is using the session, which the player must then leave
/// active as it lets go of its item.
pub fn session_in_use() -> bool {
    *HELD.lock().unwrap_or_else(|e| e.into_inner()) > 0
}

/// The session, held: taken by an engine as it starts, given back as it is
/// dropped -- a start that fails included.
pub struct Hold(());

impl Hold {
    pub fn take(microphone: bool, _speaker: bool) -> Hold {
        begin(microphone);
        Hold(())
    }
}

impl Drop for Hold {
    fn drop(&mut self) {
        end();
    }
}

/// Take the session for an engine: set the category it needs and make it
/// active. A failure is logged and not returned: the device opening after
/// this says what is wrong in terms cpal knows, and a speaker can play in
/// whatever category the session was left in.
fn begin(microphone: bool) {
    let mut held = HELD.lock().unwrap_or_else(|e| e.into_inner());
    *held += 1;
    // SAFETY: AVAudioSession is safe to use from any thread; the constants
    // are NSStrings the framework owns for the life of the process, and the
    // error out-parameter is a local that outlives each call.
    unsafe {
        let session: *mut AnyObject = msg_send![class!(AVAudioSession), sharedInstance];
        if session.is_null() {
            tracing::warn!("audio: no audio session");
            return;
        }
        // Before it is taken, which stops them.
        if *held == 1 {
            let others: Bool = msg_send![session, isOtherAudioPlaying];
            OTHERS.store(others.as_bool(), Ordering::SeqCst);
        }
        let (category, options) = if microphone {
            (
                AVAudioSessionCategoryPlayAndRecord,
                DEFAULT_TO_SPEAKER | ALLOW_BLUETOOTH_HFP | ALLOW_BLUETOOTH_A2DP,
            )
        } else {
            (AVAudioSessionCategoryPlayback, 0)
        };
        let mut error: *mut AnyObject = null_mut();
        let set: Bool = msg_send![
            session,
            setCategory: category,
            mode: AVAudioSessionModeDefault,
            options: options,
            error: &mut error as *mut *mut AnyObject
        ];
        if !set.as_bool() {
            tracing::warn!(microphone, "audio: the session's category could not be set");
        }
        let mut error: *mut AnyObject = null_mut();
        let active: Bool =
            msg_send![session, setActive: Bool::YES, error: &mut error as *mut *mut AnyObject];
        if !active.as_bool() {
            tracing::warn!("audio: the session could not be made active");
        }
    }
}

/// Give the session back when an engine stops; the last one deactivates it,
/// unless the player is using it and no other app was playing before.
fn end() {
    let mut held = HELD.lock().unwrap_or_else(|e| e.into_inner());
    *held = held.saturating_sub(1);
    if *held > 0 {
        return;
    }
    // SAFETY: as in `begin`.
    unsafe {
        let session: *mut AnyObject = msg_send![class!(AVAudioSession), sharedInstance];
        if session.is_null() {
            return;
        }
        let mut error: *mut AnyObject = null_mut();
        if PLAYER.load(Ordering::SeqCst) && !OTHERS.load(Ordering::SeqCst) {
            let set: Bool = msg_send![
                session,
                setCategory: AVAudioSessionCategoryPlayback,
                mode: AVAudioSessionModeDefault,
                options: 0usize,
                error: &mut error as *mut *mut AnyObject
            ];
            if !set.as_bool() {
                tracing::warn!("audio: the session's category could not be put back");
            }
            return;
        }
        let _: Bool = msg_send![
            session,
            setActive: Bool::NO,
            withOptions: NOTIFY_OTHERS_ON_DEACTIVATION,
            error: &mut error as *mut *mut AnyObject
        ];
    }
}
