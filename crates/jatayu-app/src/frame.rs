//! How this system's windows are framed.
//!
//! Without the system's title bar everywhere but macOS. That bar was a strip
//! of nothing above the interface's own top bar, which already holds the
//! search field and is where the window is dragged from, so the interface
//! draws the minimise, maximise and close buttons at its right end instead --
//! see `ui/src/lib/window.svelte.ts`. macOS keeps its decorations: there the
//! overlay title bar puts the traffic lights over the top bar's left end, with
//! no strip of its own. Resizing an undecorated window by its edges is Tauri's
//! own on Linux and Windows. Applied to the builder rather than switched off
//! after the fact, because a window shown with a bar and then stripped of it
//! flashes the bar at every launch.

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
use macos as platform;
#[cfg(not(target_os = "macos"))]
mod other;
#[cfg(not(target_os = "macos"))]
use other as platform;

use tauri::{Manager, Runtime, WebviewWindowBuilder};

/// `builder`, framed the way this system's windows are.
pub(crate) fn frame<'a, R: Runtime, M: Manager<R>>(
    builder: WebviewWindowBuilder<'a, R, M>,
) -> WebviewWindowBuilder<'a, R, M> {
    platform::frame(builder)
}
