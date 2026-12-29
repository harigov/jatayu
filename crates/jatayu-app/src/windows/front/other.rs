//! Windows and macOS: Tauri's own three calls, in the order that answers a
//! minimise, a hide and a window behind another.

use tauri::{AppHandle, Manager};

pub(super) fn bring(app: &AppHandle, label: &str, _token: Option<String>) {
    let Some(window) = app.get_webview_window(label) else { return };
    let _ = window.unminimize();
    let _ = window.show();
    let _ = window.set_focus();
}
