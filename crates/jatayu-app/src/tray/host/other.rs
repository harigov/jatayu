//! Windows and macOS: the taskbar and the menu bar are always there.

use tauri::AppHandle;

pub(crate) fn present() -> bool {
    true
}

pub(crate) fn watch(_: &AppHandle) {}
