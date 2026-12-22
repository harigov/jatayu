//! Linux: on X11 a window knows where it is, and under Wayland only the
//! desktop does. GNOME's is asked, through our extension ([`gnome`]); any
//! other is left to put windows where it likes.

use std::collections::HashMap;

use tauri::{AppHandle, PhysicalPosition, WebviewWindow};

use super::{Look, Monitors, Put};

mod gnome;

pub(super) fn places_itself(app: &AppHandle) -> bool {
    !crate::writing::wayland_session(app)
}

/// Under Wayland a window is told of its size and never of its place.
pub(super) fn hears_moves(app: &AppHandle) -> bool {
    places_itself(app)
}

pub(super) async fn look(app: &AppHandle) -> Look {
    if places_itself(app) {
        let frames = super::frames(app, super::physical_frame);
        return Look { monitors: super::monitors(app).await, frames };
    }
    if !crate::gnome::running() {
        return nothing();
    }
    gnome::look(app).await.unwrap_or_else(nothing)
}

/// From a desktop that says nothing.
fn nothing() -> Look {
    Look { monitors: Monitors { screens: Vec::new(), primary: 0 }, frames: HashMap::new() }
}

pub(super) fn set_position(window: &WebviewWindow, (x, y): (i32, i32)) {
    let _ = window.set_position(PhysicalPosition::new(x, y));
}

/// Have the desktop put the window called `title` where `put` says. False if
/// there is nobody to ask, or nowhere to put it.
pub(super) async fn ask_to_place(app: &AppHandle, title: &str, put: &Put) -> bool {
    let Some(at) = put.at else { return false };
    !places_itself(app) && crate::gnome::running() && gnome::place(title, at, put.maximized).await
}
