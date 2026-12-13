//! A Mac describes its monitors in points.

use super::{Rect, Screen};

impl Screen {
    /// A monitor on a Mac, where the platform gives each monitor's rectangle
    /// in its own physical pixels -- points times that monitor's scale -- so
    /// that a 2x screen beside a 1x one overlap, and no one place can be
    /// worked out across them. Points are the Mac's one space for the whole
    /// desktop, so the monitor is described in those, at a scale of 1, and
    /// the window is placed in them.
    pub fn in_points(monitor: Rect, work: Rect, scale: f64) -> Screen {
        let scale = if scale.is_finite() && scale > 0.0 { scale } else { 1.0 };
        let points = |(x, y, width, height): Rect| -> Rect {
            let at = |n: f64| (n / scale).round() as i32;
            let size = |n: u32| (f64::from(n) / scale).round() as u32;
            (at(f64::from(x)), at(f64::from(y)), size(width), size(height))
        };
        Screen::new(points(monitor), points(work), 1.0)
    }
}
