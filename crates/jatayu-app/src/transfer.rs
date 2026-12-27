//! What only a desktop asks a person to pick: a folder for backups, and an
//! archive to import.
//!
//! The archive itself is [`jatayu_transfer`]'s, and moving it across the
//! boundary is `domains::transfer`'s. What is left is the part that needs an
//! operating system: choosing which file comes in. It is here for the same
//! reason `open_vault` is -- a path is a fact about *this machine*, and a
//! vault on another one must never be able to name one. Saving one out is
//! `handoff`'s, which a phone does too.

use base64::Engine;
use jatayu_service::ctx::Ctx;
use jatayu_service::error::{CommandError, CommandResult};
use serde::Serialize;
use std::io::Read;
use std::path::PathBuf;
use tauri::State;
use tauri_plugin_dialog::DialogExt;

use crate::state::AppState;

/// What a picked file turned out to be.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Picked {
    pub handle: String,
    pub name: String,
    pub bytes: u64,
}

/// Ask for a folder, for Settings → Backup. Answers the path, or `None`
/// when the dialog was dismissed.
///
/// Only a path crosses back, and only one the person just picked: the
/// folder is not read or written here. Whether it will do is the service's
/// question, asked by `check_backup_destination`.
#[tauri::command]
pub async fn pick_folder(app: tauri::AppHandle, title: String) -> CommandResult<Option<String>> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    app.dialog().file().set_title(title).pick_folder(move |path| {
        let _ = tx.send(path);
    });
    Ok(rx
        .await
        .ok()
        .flatten()
        .and_then(|p| p.into_path().ok())
        .map(|p| p.to_string_lossy().into_owned()))
}

/// Pick an archive and hand it to the service, chunk by chunk.
///
/// Answers `None` when the dialog was dismissed. What comes back is the handle
/// the interface then inspects and imports with -- nothing has been read into
/// the vault at this point, and nothing will be until `run_import`.
#[tauri::command]
pub async fn open_import(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> CommandResult<Option<Picked>> {
    let Some(path) = ask_which(&app).await else { return Ok(None) };
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "archive.zip".into());
    let file = std::fs::File::open(&path).map_err(|e| io(&path, e))?;
    let total = file.metadata().map_err(|e| io(&path, e))?.len();

    let session = state.session().as_session();
    let started = session
        .call(Ctx::local(), "start_import", serde_json::json!({ "name": name, "bytes": total }))
        .await?;
    let handle = started
        .get("handle")
        .and_then(|h| h.as_str())
        .ok_or_else(|| CommandError::new("internal", "the vault gave no handle"))?
        .to_string();
    let chunk = started.get("chunk").and_then(serde_json::Value::as_u64).unwrap_or(4 << 20);

    let mut reader = std::io::BufReader::new(file);
    let mut buffer = vec![0u8; chunk as usize];
    let mut offset: u64 = 0;
    loop {
        let read = fill(&mut reader, &mut buffer).map_err(|e| io(&path, e))?;
        if read == 0 {
            break;
        }
        let data = base64::engine::general_purpose::STANDARD.encode(&buffer[..read]);
        session
            .call(
                Ctx::local(),
                "write_import",
                serde_json::json!({ "handle": handle, "offset": offset, "data": data }),
            )
            .await?;
        offset += read as u64;
    }
    Ok(Some(Picked { handle, name, bytes: offset }))
}

/// Read until the buffer is full or the file ends.
///
/// `Read::read` is allowed to return fewer bytes than asked for at any time,
/// and a chunked upload that treated a short read as end-of-file would send a
/// truncated archive and blame the archive.
fn fill(reader: &mut impl Read, buffer: &mut [u8]) -> std::io::Result<usize> {
    let mut filled = 0;
    while filled < buffer.len() {
        match reader.read(&mut buffer[filled..])? {
            0 => break,
            n => filled += n,
        }
    }
    Ok(filled)
}

async fn ask_which(app: &tauri::AppHandle) -> Option<PathBuf> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    app.dialog()
        .file()
        .set_title("Choose what to import")
        .add_filter("Archive", &["zip"])
        .pick_file(move |path| {
            let _ = tx.send(path);
        });
    rx.await.ok().flatten().and_then(|p| p.into_path().ok())
}

fn io(path: &std::path::Path, e: std::io::Error) -> CommandError {
    CommandError::new("io", format!("{}: {e}", path.display()))
}
