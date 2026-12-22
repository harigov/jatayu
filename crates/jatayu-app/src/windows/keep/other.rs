//! Windows: a window knows where it is, in physical pixels of the whole
//! desktop.

use tauri::{AppHandle, PhysicalPosition, WebviewWindow};

use super::{Look, Put};

pub(super) fn places_itself(_app: &AppHandle) -> bool {
    true
}

pub(super) fn hears_moves(_app: &AppHandle) -> bool {
    true
}

pub(super) async fn look(app: &AppHandle) -> Look {
    Look { monitors: super::monitors(app).await, frames: super::frames(app, super::physical_frame) }
}

pub(super) fn set_position(window: &WebviewWindow, (x, y): (i32, i32)) {
    let _ = window.set_position(PhysicalPosition::new(x, y));
}

pub(super) async fn ask_to_place(_app: &AppHandle, _title: &str, _put: &Put) -> bool {
    false
}
