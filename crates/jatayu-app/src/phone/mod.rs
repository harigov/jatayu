//! The phone's own half: what only the phone can see or do, sent to the
//! computer it is paired with.
//!
//! The phone app is a remote client (`docs/mobile.md`): the vault, its
//! Screen time and its Health app are on the computer. Four things are not,
//! because only the phone has them, and this module is the shell's side of
//! them -- the native side is the `jatayu-phone` plugin, Kotlin on Android and
//! Swift on iOS, which reads and applies and never talks to the computer:
//!
//! - **App usage**, read from the phone and sent to Screen time as heartbeats
//!   from a device named after the phone (`beats`, and the sync's first step).
//! - **The focus guard**, Screen time's limits kept on the phone. The sync
//!   fetches the limits and hands them to the native side, which enforces
//!   them by itself -- a foreground service on Android, Screen Time itself on
//!   an iPhone -- whether this process runs or not.
//! - **Health data**, Health Connect's or HealthKit's, read a batch at a time
//!   and sent to the Health app as a source of the phone's own (`health`).
//! - **The calendars already on the phone**, those the person ticked,
//!   sent to the Calendar when something on one changed (`calendars`, and the
//!   sync's next step).
//! - **The people already on the phone**, sent to the Contacts shelf when the
//!   person turned that on and one of them changed (`contacts`, and the sync's
//!   last step).
//!
//! Only Rust talks to the computer, over the connection the app already holds
//! ([`crate::remote`]): no second HTTP client, and no copy of the token or the
//! pinned certificate anywhere native code could reach. What the person
//! chose here, and where each feature had got to, is `phone.json`
//! ([`config`]); what the settings page is shown is [`status`]. The sync runs
//! at most one at a time, shortly after start, every ten minutes while the
//! process lives, and whenever the interface comes back to the front and asks
//! (`phone_sync`). See `docs/plans/phone.md`, which is the contract.
//!
//! A phone can also keep a vault of its own (`docs/plans/phone-own-vault.md`):
//! `local` opens it and keeps its key, `background` runs the service in the
//! time the system hands out, and `pages`, `folders` and `reader` are how the
//! service draws, prints, writes backups and reads a site that refuses a plain
//! request, through the phone's own system.
//!
//! The parts, one file each: `config` is the settings file, `beats` cuts
//! usage into heartbeats, `health` cuts a health read into calls, `calendars`
//! is which of the phone's calendars were chosen, `contacts`
//! whether its contacts are sent, `workout` when a workout an iPhone records in
//! Apple Health is over, `status`
//! is what the settings page shows, `notify` is the rules for the phone's
//! notifications, and on the phone alone `sync` is the
//! sync, `commands` the settings page's way in, `calendars_shell` the
//! calendars' commands and their step of the sync, `contacts_shell` the same for
//! the contacts, `badge` the icon's number,
//! `notify_shell` the notifications' commands and their registration with the
//! computer, `calls` answering and ending the calls that ring the phone
//! natively, `sitting` a session under way on the lock screen, `workout_shell`
//! the same session told to Apple Health, `keyboard` the
//! phone's keyboard kept connected to the computer,
//! `native` the one way every call reaches the plugin, and
//! `platform` what this phone is called and says on each system
//! (`platform/android.rs`, `platform/ios.rs`).
//!
//! The pure parts -- the settings file, runs cut into heartbeats, a health
//! read cut into calls, the shape of the status -- are compiled into the
//! desktop's tests as well, which is where they are tested; everything that
//! touches Tauri, the plugin or the connection is the phone's alone.

pub(crate) mod beats;
pub(crate) mod calendars;
pub(crate) mod config;
pub(crate) mod contacts;
pub(crate) mod health;
pub(crate) mod notify;
pub(crate) mod plan;
pub(crate) mod player;
pub(crate) mod status;
pub(crate) mod workout;

#[cfg(mobile)]
pub(crate) mod background;
#[cfg(mobile)]
pub(crate) mod badge;
#[cfg(mobile)]
pub(crate) mod calendars_shell;
#[cfg(mobile)]
pub(crate) mod calls;
#[cfg(mobile)]
pub(crate) mod commands;
#[cfg(mobile)]
pub(crate) mod contacts_shell;
#[cfg(all(mobile, target_os = "android"))]
pub(crate) mod folders;
#[cfg(mobile)]
pub(crate) mod keyboard;
#[cfg(mobile)]
pub(crate) mod local;
#[cfg(mobile)]
pub(crate) mod native;
#[cfg(mobile)]
pub(crate) mod network;
#[cfg(mobile)]
pub(crate) mod notify_shell;
#[cfg(mobile)]
pub(crate) mod pages;
#[cfg(mobile)]
mod platform;
#[cfg(mobile)]
pub(crate) mod reader;
#[cfg(mobile)]
pub(crate) mod sitting;
#[cfg(mobile)]
pub(crate) mod sync;
#[cfg(mobile)]
pub(crate) mod workout_shell;

#[cfg(mobile)]
pub(crate) use sync::start;
