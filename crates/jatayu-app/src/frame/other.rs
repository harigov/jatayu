//! No title bar: the interface draws its own controls.

use tauri::{Manager, Runtime, WebviewWindowBuilder};

pub(super) fn frame<'a, R: Runtime, M: Manager<R>>(
    builder: WebviewWindowBuilder<'a, R, M>,
) -> WebviewWindowBuilder<'a, R, M> {
    builder.decorations(false)
}
