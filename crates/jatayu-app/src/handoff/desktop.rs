//! A computer gives a file by asking where it should go.

use jatayu_service::error::CommandResult;
use std::path::PathBuf;
use tauri::AppHandle;
use tauri_plugin_dialog::DialogExt;

pub(super) use crate::windows::ctx_for;

/// The first word of "… 2 of 3 files", when the rest failed.
pub(super) const GOT: &str = "Saved";

/// Where to write one file: the save dialog's answer, `None` when dismissed.
pub(super) async fn ask_file(
    app: &AppHandle,
    title: &str,
    name: &str,
    filter: Option<(&str, &[&str])>,
) -> CommandResult<Option<PathBuf>> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    let mut dialog = app.dialog().file().set_title(title).set_file_name(name);
    if let Some((label, extensions)) = filter {
        dialog = dialog.add_filter(label, extensions);
    }
    dialog.save_file(move |path| {
        let _ = tx.send(path);
    });
    Ok(rx.await.ok().flatten().and_then(|p| p.into_path().ok()))
}

/// Where to write several.
pub(super) async fn ask_dir(app: &AppHandle, title: &str) -> CommandResult<Option<PathBuf>> {
    Ok(crate::files::ask_folder(app, title).await)
}

/// It is where they asked for it: saved, and the page may say so.
pub(super) async fn hand_over(_app: &AppHandle, _paths: &[PathBuf]) -> CommandResult<bool> {
    Ok(true)
}
