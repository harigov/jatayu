//! The windows that float over whatever the person is doing -- the panel's
//! cards, the voice-typing pill, writing help -- over a full-screen app too.
//!
//! Since macOS 10.14 an ordinary window of an app that is not in front cannot
//! appear over another app's full-screen space, however it is flagged: a call
//! offer came up on the desktop and not over the full-screen call it was
//! about, and voice typing's pill and its "set up a model" card never showed
//! over the app being typed into. A panel can -- Spotlight and every launcher
//! like it are panels -- so on a Mac each of these windows, once built,
//! becomes a non-activating `NSPanel`: it floats on every space, full-screen
//! ones included, without bringing the app to the front. (Electron's answer
//! is to hide the Dock icon, which this app, with its badge, does not want.)
//!
//! Tauri builds an `NSWindow` -- tao's `TaoWindow` -- and making it a panel
//! means changing its class, as tauri-nspanel does. The class here is
//! `NSPanel`'s, given tao's `focusable` instance variable and the two methods
//! tao answers from it, so tao keeps working on the window it made; and it is
//! only swapped in when it fits in the memory the window already has.
//! Elsewhere this does nothing: GTK's and Windows' always-on-top windows
//! already show over a full-screen app.
//!
//! A panel made so can still be given the keyboard when the person clicks
//! into a box on it -- a reply on the panel's mail card -- by making it the
//! key window (`make_key`), which a non-activating panel may be while
//! another app stays the active one; and it gives it back to that app when
//! the box is done (`give_back_key`).

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
use macos as platform;
#[cfg(target_os = "macos")]
pub use macos::{give_back_key, make_key, primary_button_down};
#[cfg(not(target_os = "macos"))]
mod other;
#[cfg(not(target_os = "macos"))]
use other as platform;

/// The builder every floating window starts from: a frameless, transparent,
/// shadowless window of a fixed size that stays out of the taskbar, loads one
/// page of the interface and never navigates away from it (see `navigation`).
/// What differs between them -- whether it stays on top, is shown, takes the
/// keyboard -- is the caller's to add; and each calls [`float_over_full_screen`]
/// on what it builds.
pub fn popup_builder<'a>(
    app: &'a tauri::AppHandle,
    label: &str,
    page: &str,
    title: &str,
    (width, height): (f64, f64),
) -> tauri::WebviewWindowBuilder<'a, tauri::Wry, tauri::AppHandle> {
    tauri::WebviewWindowBuilder::new(app, label, tauri::WebviewUrl::App(page.into()))
        .title(title)
        .inner_size(width, height)
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .resizable(false)
        .skip_taskbar(true)
        .on_navigation(crate::navigation::guard(crate::navigation::dev_url(app)))
}

/// Make `window` float over every space, full-screen apps' included. Call
/// once, right after building it; it is done on the main thread.
pub fn float_over_full_screen(window: &tauri::WebviewWindow) {
    platform::float_over_full_screen(window);
}
