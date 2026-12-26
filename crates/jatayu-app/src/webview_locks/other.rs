//! Nothing to say when the window is made: the script is the whole of it.

use tauri::{Manager, Runtime, WebviewWindowBuilder};

pub(super) fn window<'a, R: Runtime, M: Manager<R>>(
    builder: WebviewWindowBuilder<'a, R, M>,
) -> WebviewWindowBuilder<'a, R, M> {
    builder
}
