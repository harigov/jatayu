//! A system where an app window stays a window of Jatayu.

use tauri::WebviewWindow;

pub(super) const TOLD: bool = false;

pub(super) fn give(_window: &WebviewWindow, _id: &str) {}

pub(super) fn take(_window: &WebviewWindow) {}

pub(super) fn process() {}
