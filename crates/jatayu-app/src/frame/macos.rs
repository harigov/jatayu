//! The system's title bar, over the interface's top bar.

use tauri::{Manager, Runtime, WebviewWindowBuilder};

pub(super) fn frame<'a, R: Runtime, M: Manager<R>>(
    builder: WebviewWindowBuilder<'a, R, M>,
) -> WebviewWindowBuilder<'a, R, M> {
    builder.decorations(true).title_bar_style(tauri::TitleBarStyle::Overlay).hidden_title(true)
}
