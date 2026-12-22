//! A Mac: a window knows where it is. In points, the one space its whole
//! desktop is measured in -- physical pixels are each monitor's own there, and
//! two monitors of different scales overlap in them (`panel::place::points`).
//! Which Space a window was on, no program is told.

use tauri::{AppHandle, LogicalPosition, WebviewWindow};

use super::{Bounds, Look, Put};

pub(super) fn places_itself(_app: &AppHandle) -> bool {
    true
}

pub(super) fn hears_moves(_app: &AppHandle) -> bool {
    true
}

pub(super) async fn look(app: &AppHandle) -> Look {
    let frames = super::frames(app, |window| {
        // The scale tao made physical pixels of them with.
        let scale = window.scale_factor()?;
        let at = window.outer_position()?.to_logical::<f64>(scale);
        let size = window.outer_size()?.to_logical::<f64>(scale);
        let whole = |n: f64| n.round() as i32;
        Ok(Bounds {
            x: whole(at.x),
            y: whole(at.y),
            width: whole(size.width),
            height: whole(size.height),
        })
    });
    Look { monitors: super::monitors(app).await, frames }
}

pub(super) fn set_position(window: &WebviewWindow, (x, y): (i32, i32)) {
    let _ = window.set_position(LogicalPosition::new(f64::from(x), f64::from(y)));
}

pub(super) async fn ask_to_place(_app: &AppHandle, _title: &str, _put: &Put) -> bool {
    false
}
