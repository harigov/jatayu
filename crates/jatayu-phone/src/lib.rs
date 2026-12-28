//! The phone's own half of Jatayu: what only the phone can see or do.
//!
//! The phone app is a remote client (see `docs/mobile.md`): the vault, its
//! Screen time and its Health app live on the computer it paired with. A few
//! things only the phone itself can do, and this plugin is how the app shell
//! reaches them. Each has a module of its own, with the shapes it sends and
//! the methods on [`Phone`] that ask for it:
//!
//! - `status`: what the phone can do and has been allowed to, and asking
//!   for a permission.
//! - `usage`: **app usage.** Which apps were in front, and from when to
//!   when. Android reads it from `UsageStatsManager`'s events; iOS from
//!   Screen Time's activity data (iOS 26.4 and a person who allowed the app
//!   to read it). The shell sends what it reads to the computer as
//!   screen-time heartbeats.
//! - `guard`: **the focus guard.** Screen time's limits, kept on the phone.
//!   Android runs a foreground service that sees which app comes to the front
//!   and covers one that is out of time with a screen saying why; iOS hands
//!   the limits to Screen Time itself (FamilyControls, ManagedSettings and
//!   DeviceActivity), which shields the apps chosen on the iPhone.
//! - `health`: **health data.** Health Connect on Android, HealthKit on
//!   iOS, read incrementally and sent to the computer's Health app.
//! - `appearance`: **light or dark** for the status bar (iOS).
//! - `badge`: the number on the app's icon (iOS).
//! - `calendars`: **the calendars already on the phone**, read through
//!   EventKit on an iPhone and `CalendarContract` on Android, with the
//!   person's permission.
//! - `contacts`: **the people on the phone**, read through `CNContactStore`
//!   on an iPhone and `ContactsContract` on Android, with the person's
//!   permission.
//! - `notify`: **notifications.** The system's own, in front or behind: asking
//!   to show them, showing one, hearing that one was tapped, and registering
//!   with Apple or Google for pushes. The computer's pushes arrive through
//!   Apple on an iPhone and Google's FCM on Android, and the system shows
//!   them without this plugin (calls as a full-screen ring, the rest as
//!   ordinary notifications).
//! - `calls`: **ringing calls.** The PushKit VoIP token an iPhone registers
//!   with Apple, and the answer or end the person pressed on the system's
//!   call screen.
//! - `speech`: **speech** (Android only). The phone's own recogniser and
//!   voices, so that what is said and heard stays on the phone. iPhones do
//!   the same through the `jatayu-apple-speech` crate, not this one.
//! - `audio`: **sound with the phone locked** (Android). A foreground service
//!   that keeps the microphone and the speaker while a conversation, a
//!   reading or a dictation goes on. An iPhone does it with a background
//!   mode and its audio session, which need nothing from here.
//! - `player`: **the phone's own audio player**, for podcasts and recordings:
//!   what plays with the phone locked and answers the headphones.
//! - `live`: **a conversation shown live** outside the app: a Live Activity
//!   in the Dynamic Island and on the Lock Screen (iPhone), a Live Update in
//!   the status bar and its ongoing notification (Android). Its state, never
//!   its words; Mute and End come back through a channel.
//! - `sitting`: **a session done step by step** on the Lock Screen (iPhone)
//!   or an ongoing notification (Android), with what is pressed there queued
//!   until the shell has applied it.
//! - `workout`: **a workout written to Apple Health** (iPhone): recorded there
//!   as it goes on, or saved when it ends.
//! - `keyboard`: **the custom keyboard's connection**, stored where the
//!   keyboard process can read it -- the App Group and its keychain on an
//!   iPhone, an app-private file on Android.
//! - `lock`: **the app lock.** Asking who is holding the phone, with the
//!   system's own prompt, and noting how long the app was out of sight.
//! - `scan`: **scanning a code** with the camera: the QR code another
//!   computer shows for pairing.
//! - `pages`: **pages drawn and printed** by the phone's own web view, under
//!   locks: no page scripts, no network.
//! - `reader`: **somebody else's page, read** in a web view nobody sees, which
//!   reaches the internet only through the app's own proxy and keeps nothing.
//! - `vault_key`: **the key of a vault kept on the phone**, in the Keychain
//!   or wrapped by the AndroidKeyStore, so it opens by itself.
//! - `background`: **time in the background** the system hands out, and
//!   asking for more.
//! - `folders`: **a folder the person picked** (Android), a backup target.
//! - `share`: **files given out** through the system's share sheet.
//!
//! The native code is in `android/` (Kotlin) and `ios/` (Swift). Nothing here
//! talks to the computer: the shell (`jatayu-app/src/phone`) does that over
//! its existing connection, and asks this plugin only to read and to apply.
//! The shapes in the modules are the JSON both sides agree on;
//! `docs/plans/phone.md` is the contract in prose.
//!
//! On a desktop the crate builds (it is a workspace member, and `cargo
//! clippy --workspace` reaches it) but [`init`] registers nothing and every
//! call answers [`Error::Unsupported`].

mod appearance;
mod audio;
mod auth;
mod background;
mod badge;
mod calendars;
mod calls;
mod contacts;
mod folders;
mod guard;
mod health;
mod keyboard;
mod live;
mod lock;
mod native;
mod notify;
mod pages;
mod player;
mod reader;
mod scan;
mod share;
mod sitting;
mod speech;
mod status;
mod usage;
mod vault_key;
mod workout;

pub use background::{BackgroundEvent, Wake};
pub use calendars::{CalendarAccess, CalendarKind, DeviceCalendar, DeviceCalendars};
pub use calls::{CallAction, VoipToken};
pub use contacts::ContactsAccess;
pub use folders::PickedFolder;
pub use guard::GuardConfig;
pub use health::HealthRead;
pub use keyboard::{KeyboardConfig, KeyboardState};
pub use live::{LivePhase, LivePress, LiveVoice};
pub use lock::{LockAnswer, LockMethod, LockOutcome, LockStatus};
pub use notify::{Later, NotifyPermission, NotifyStatus, Post, PushKeys, PushToken};
pub use pages::{DrawPage, DrawnPage, PrintPage};
pub use player::{MAX_READ, PlayerBytes, PlayerEvent, PlayerFailure, PlayerLoad};
pub use reader::{ReadAnswer, ReadPage};
pub use sitting::{SittingPress, SittingPressKind};
pub use speech::{SpeechAvailability, SpeechSegment, SpeechStatus, SpeechVoice, SpokenSamples};
pub use status::{NativeStatus, Permission, Platform};
pub use usage::{UsageRead, UsageRun};
pub use workout::{
    EndWorkout, FollowWorkout, WorkoutAccess, WorkoutEnded, WorkoutState, WorkoutStatus,
};

use serde::{Serialize, de::DeserializeOwned};
use tauri::{
    Manager, Runtime,
    plugin::{Builder, TauriPlugin},
};

/// The plugin's name: the `links` key without `tauri-plugin-`.
pub const NAME: &str = "jatayu-phone";

#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// Not on this platform, or not on this phone (no Health Connect, an iOS
    /// too old for what was asked).
    #[error("{0}")]
    Unsupported(String),
    /// The native side said no: a permission missing, a read that failed.
    #[error("{0}")]
    Native(String),
    /// The phone is locked, so its Health store (or keychain) cannot be read
    /// now: a background wake skips quietly and retries later.
    #[error("{0}")]
    Locked(String),
}

pub type Result<T> = std::result::Result<T, Error>;

// ---- the plugin --------------------------------------------------------------

/// The arguments of a command that takes none: an empty object, never
/// `null`. The native side gets the payload as JSON text, and both sides'
/// readers of a command's arguments expect an object -- Tauri's Swift
/// `Invoke.getArgs` force-casts what it parsed to a dictionary, and its
/// Kotlin one builds a `JSObject` from the text, so `null` would crash the
/// one and throw in the other as soon as a command looked at its arguments.
/// What the page's own `invoke()` sends for no arguments is `{}` too.
const NO_ARGS: EmptyArgs = EmptyArgs {};

/// Serialises as `{}`.
#[derive(Serialize)]
struct EmptyArgs {}

/// The phone's half, reached from the app shell. Held in the app's state by
/// [`init`]; [`PhoneExt::phone`] hands it out.
pub struct Phone<R: Runtime> {
    native: native::Native<R>,
}

impl<R: Runtime> Phone<R> {
    /// Ask the native side for `command`.
    async fn run<T: DeserializeOwned>(&self, command: &str, payload: impl Serialize) -> Result<T> {
        self.native.run(command, payload).await
    }

    /// A command only an Android phone has: an iPhone has its own speech
    /// crate, and a computer has no phone.
    async fn run_android<T: DeserializeOwned>(
        &self,
        command: &str,
        payload: impl Serialize,
    ) -> Result<T> {
        if native::THIS != Some(Platform::Android) {
            return Err(Error::Unsupported(format!("{command} is for an Android phone")));
        }
        self.run(command, payload).await
    }
}

/// `app.phone()`, for anything that can reach the app's state.
pub trait PhoneExt<R: Runtime> {
    fn phone(&self) -> &Phone<R>;
}

impl<R: Runtime, T: Manager<R>> PhoneExt<R> for T {
    fn phone(&self) -> &Phone<R> {
        self.state::<Phone<R>>().inner()
    }
}

/// The plugin, for `tauri::Builder::plugin`.
pub fn init<R: Runtime>() -> TauriPlugin<R> {
    Builder::new(NAME)
        .setup(|app, api| {
            app.manage(Phone { native: native::register(api)? });
            Ok(())
        })
        .build()
}
