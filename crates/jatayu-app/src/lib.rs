//! The Jatayu app: one program with two shells, the desktop's (`desktop`) and
//! the phone's (`mobile`), which share what is below them.
//!
//! This crate is deliberately thin, and is thinner than it was. It owns the
//! window, the tray, the media protocol and eleven commands; everything a vault
//! can be asked to do lives in [`jatayu_service`], which knows nothing about
//! Tauri. That split is what lets the same commands back this window, a server
//! answering other machines, and a mobile shell later -- and it is why the entry
//! point is a library: Tauri builds iOS and Android targets from `run()` rather
//! than from `main`.
//!
//! Code that differs by operating system lives in a module of its own per
//! system, chosen once, rather than in `#[cfg]` arms through a feature's
//! logic: `desk/{linux,macos}`, `micwatch/{linux,macos}` and `notice/linux`
//! here, `jatayu-focus` beside this crate, and `jatayu-os` below them all for
//! what several crates ask. The feature's own file keeps what is the same
//! everywhere and the one place that picks. The two shells are done the same
//! way: a feature that both have is its shared file, with a `desktop` file and
//! a `mobile` file beside it, picked once, as `commands`, `guard`, `state`,
//! `events`, `remote`, `voice`, `listen` and `dictation` are. See "Platforms: the convention" in
//! `docs/plans/architecture-review.md`.

// The modules marked `cfg(desktop)` are the desktop's alone: the tray, the
// OS-wide keys, the small windows that work over other applications, the
// microphone and speakers, serving this vault, screen time. The phone shell
// is `mobile`, and is built from the rest.
//
// Only tests: the ones that keep `build.rs`, `invoke_handler` and the capability
// files in step. See the module's own doc.
#[cfg(test)]
mod acl;
// The desktop's voice transport, which a phone uses too. What serves only
// the desktop -- the talk key's and the wake word's own conversations, a
// recording's last seconds -- is compiled and unused there.
#[cfg_attr(mobile, allow(dead_code))]
mod audio;
#[cfg(desktop)]
mod badge;
#[cfg(desktop)]
pub mod capture;
#[cfg(desktop)]
mod clipboard;
mod commands;
#[cfg(desktop)]
mod desk;
#[cfg(desktop)]
mod desktop;
mod device_name;
mod device_speech;
// Reading aloud and dictating, which a phone does too. What serves only the
// desktop -- closing a window -- is compiled and unused there.
#[cfg_attr(mobile, allow(dead_code))]
mod dictation;
// A test script's way into a window: `--features drive` only. See `drive`.
#[cfg(feature = "drive")]
mod drive;
mod events;
#[cfg(desktop)]
mod fanout;
#[cfg(desktop)]
mod files;
#[cfg(desktop)]
mod frame;
#[cfg(target_os = "linux")]
mod gnome;
// The browser extension's folder, kept up to date. See `browserext`.
#[cfg(desktop)]
mod browserext;
// The assistant's questions on the panel. See `askcard`.
#[cfg(desktop)]
mod askcard;
// Each app's own icon on this computer. See `appicons`.
#[cfg(desktop)]
mod appicons;
// Who is holding this phone, asked before anything is shown. What it decides
// is in the desktop's tests too, as `phone`'s pure parts are. See `applock`.
#[cfg(any(mobile, test))]
#[cfg_attr(not(mobile), allow(dead_code))]
mod applock;
#[cfg(desktop)]
mod going;
mod guard;
// Files going out: saved where the person says, or shared from a phone.
mod handoff;
#[cfg(desktop)]
mod health;
#[cfg(desktop)]
mod hotkey;
// How this process was started, and what a second start asks. See `launch`.
#[cfg(desktop)]
mod launch;
#[cfg_attr(mobile, allow(dead_code))]
mod listen;
#[cfg(desktop)]
mod listener;
mod logging;
#[cfg(desktop)]
mod login;
// The scheduler, the jobs loop and the mail supervisor, which both shells
// start for a vault of their own. See `loops`.
mod loops;
mod machine_config;
// New mail and invitations on the panel. See `mailcard`.
#[cfg(desktop)]
mod mailcard;
#[cfg(desktop)]
mod mcp;
#[cfg(desktop)]
mod microphone;
// `pub`: `meeting::begin_headless` is the window-free core of
// `meeting_start` -- see its own doc -- and an E2E test
// (`tests/meeting_e2e.rs`) drives a recording through it with no Tauri
// window at all. Everything else in this module stays private.
#[cfg(desktop)]
pub mod meeting;
#[cfg(desktop)]
mod micwatch;
#[cfg(desktop)]
mod mirror;
// Where this computer's models run, and its other programs using them. See
// `modelserver`.
#[cfg(mobile)]
mod mobile;
#[cfg(desktop)]
mod modelserver;
mod navigation;
mod notice;
// The device's half of an OAuth sign-in: a loopback to catch the code, and the
// provider's page shown where this device does it best.
mod oauth_catch;
#[cfg(desktop)]
mod presence;
// A meeting's notes and action items on the panel. See `notescard`.
#[cfg(desktop)]
mod notescard;
#[cfg(desktop)]
mod offers;
// The windows over other applications, over full-screen ones too. See `overlay`.
#[cfg(desktop)]
mod overlay;
#[cfg(desktop)]
mod panel;
// The phone's own half: its app usage, the focus guard, its health data. Its
// pure parts -- the settings file, runs cut into heartbeats, the status's
// shape -- are in the desktop's tests too, which is where they are tested,
// and used by nothing else there.
#[cfg(any(mobile, test))]
#[cfg_attr(not(mobile), allow(dead_code))]
mod phone;
#[cfg(desktop)]
mod player;
#[cfg(target_os = "linux")]
mod portal;
mod protocol;
// A meeting being recorded, on the panel. See `recordcard`.
#[cfg(desktop)]
mod recordcard;
mod remote;
mod remotes;
#[cfg(desktop)]
mod screen;
#[cfg(desktop)]
mod screenlock;
#[cfg(desktop)]
mod screentime;
#[cfg(desktop)]
mod sharing;
mod state;
#[cfg(desktop)]
mod talk;
#[cfg(desktop)]
mod transfer;
#[cfg(desktop)]
mod tray;
// New versions of the app. A phone has a store for that. See `updates`.
#[cfg(desktop)]
mod updates;
// The desktop's voice transport, which a phone uses too. What serves only
// the desktop -- the talk key's and the wake word's own conversations, a
// recording's last seconds -- is compiled and unused there.
#[cfg_attr(mobile, allow(dead_code))]
mod voice;
#[cfg(desktop)]
mod voicetyping;
#[cfg(desktop)]
mod wake;
#[cfg(desktop)]
mod web;
// What no page in any window may do. See `webview_locks`.
mod webview_locks;
// The lock over Jatayu's windows on this computer. See `windowlock`.
#[cfg(desktop)]
mod windowlock;
#[cfg(desktop)]
mod windows;
#[cfg(desktop)]
mod writing;

// Re-exported, not the whole (otherwise private) `state` module: the one
// piece of it `meeting::begin_headless`'s public signature needs a test to
// be able to name. See that function's own doc.
pub use state::SessionHandle;

// The shell this build is: the desktop's, or the phone's. Each has the same
// `before_logging`, run before anything else, logging included, and `run`.
#[cfg(desktop)]
use desktop as shell;
#[cfg(mobile)]
use mobile as shell;

// The desktop shell's own, under the names the rest of the crate and its
// tests know them by.
#[cfg(desktop)]
pub(crate) use desktop::CLOSE_GRACE;
#[cfg(desktop)]
pub use desktop::SAVE_AND_CLOSE;

/// The main window's label, from `tauri.conf.json`: the desktop's main window
/// and the phone's one window alike (`windows::MAIN`, `mobile::MAIN`), so the
/// interface and `capabilities/` need not tell them apart.
pub(crate) const MAIN_WINDOW: &str = "main";

/// Entry point shared by the desktop binary and the mobile harnesses.
#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    shell::before_logging();
    logging::init();
    shell::run();
}
