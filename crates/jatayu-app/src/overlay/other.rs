//! Elsewhere GTK's and Windows' always-on-top windows already show over a
//! full-screen app, so there is nothing to do.

pub(super) fn float_over_full_screen(_window: &tauri::WebviewWindow) {}
