//! Health on this machine: importing an Apple Health export, and cleaning up
//! tokens left by the retired Health Auto Export push.
//!
//! # Importing an export
//!
//! The export is on *this* computer, wherever the vault is. A vault in this
//! process is told its path; one on another computer is sent the file --
//! sealed, in the Health origin, so it is never in the clear in a folder
//! there -- and then asked to read it from the catalog and trash it after.
//!
//! # Legacy Health Auto Export tokens
//!
//! `health.json`, beside `mcp.json` in the configuration directory, listed
//! each source's push token by its registry device id. The push endpoint and
//! setup are gone; at startup any token still in the device list under that
//! name with only `HealthIngest` is revoked, and `health.json` is removed.

use std::collections::BTreeSet;
use std::path::Path;

use jatayu_service::Scope;
use jatayu_service::ctx::Ctx;
use jatayu_service::error::{CommandError, CommandResult, codes};
use serde::Deserialize;
use serde_json::{Value, json};
use tauri::{AppHandle, Manager};
use tauri_plugin_dialog::DialogExt;

use crate::state::AppState;

/// `health.json`, in the configuration directory.
const CONFIG_FILE: &str = "health.json";

/// What the token was called in Settings → Sharing's device list.
const TOKEN_NAME: &str = "Health Auto Export";

/// `health.json`. Every field defaults, so a file from an older build, or
/// none at all, reads as "no source has a token".
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
struct LegacyPushConfig {
    /// Health source id → the registry device id of its push token.
    sources: std::collections::BTreeMap<String, String>,
}

impl LegacyPushConfig {
    fn load(dir: &Path) -> Self {
        let path = dir.join(CONFIG_FILE);
        match std::fs::read_to_string(&path) {
            Ok(text) => serde_json::from_str(&text).unwrap_or_else(|e| {
                tracing::warn!(path = %path.display(), error = %e, "health: config unreadable");
                Self::default()
            }),
            Err(_) => Self::default(),
        }
    }
}

/// Revoke tokens minted for the retired Health Auto Export push: both the
/// ids listed in legacy `health.json` and any device row under that name
/// with only `HealthIngest`. Called once at desktop startup. Best effort:
/// a registry error leaves the file for the next start.
pub(crate) fn cleanup_legacy_tokens(app: &AppHandle) {
    let dir = jatayu_vault::config_dir();
    let mut ids: BTreeSet<String> = LegacyPushConfig::load(&dir).sources.into_values().collect();
    let registry = match app.state::<AppState>().registry() {
        Ok(registry) => registry,
        Err(e) => {
            tracing::debug!(code = %e.code, "health: device list unavailable for legacy token cleanup");
            return;
        }
    };
    for device in registry.devices() {
        if device.name == TOKEN_NAME
            && !device.scopes.is_empty()
            && device.scopes.iter().all(|s| *s == Scope::HealthIngest)
        {
            ids.insert(device.id);
        }
    }
    let mut clean = true;
    for id in &ids {
        if let Err(e) = registry.revoke(id) {
            clean = false;
            tracing::warn!(code = %e.code, "health: could not revoke a legacy push token");
        }
    }
    if clean {
        let path = dir.join(CONFIG_FILE);
        if let Err(e) = std::fs::remove_file(&path)
            && e.kind() != std::io::ErrorKind::NotFound
        {
            tracing::warn!(error = %e, "health: could not remove legacy health.json");
        }
    }
}

/// Ask for an `export.zip` and start importing it (`import_apple_health`).
/// Answers the import's status, or `None` when nothing was picked. The
/// path never touches the webview, as an archive import's does not.
#[tauri::command]
pub async fn health_import_apple(app: AppHandle) -> CommandResult<Option<Value>> {
    let Some(path) = ask_which(&app).await else { return Ok(None) };
    let session = app.state::<AppState>().session().as_session();
    if !session.is_remote() {
        let path = path.to_str().ok_or_else(|| {
            CommandError::new(codes::INVALID, "that file's name cannot be read by this app")
        })?;
        let status =
            session.call(Ctx::local(), "import_apple_health", json!({ "path": path })).await?;
        return Ok(Some(status));
    }

    // A vault on another computer cannot read this one's path: send it the
    // file, sealed and in Health's own origin, then have it read the upload
    // and put it in the trash when the import ends.
    let placement = crate::remote::Placement {
        dir: None,
        origin: Some(jatayu_core::files::FileOrigin::Health),
        encrypted: Some(true),
    };
    let uploaded = session.import_paths(Ctx::local(), &[path], &placement).await?;
    let file = uploaded
        .first()
        .map(|entry| entry.id)
        .ok_or_else(|| CommandError::new(codes::INTERNAL, "the export did not arrive"))?;
    let args = json!({ "file": file, "trashAfter": true });
    match session.call(Ctx::local(), "import_apple_health_file", args).await {
        Ok(status) => Ok(Some(status)),
        Err(e) => {
            // It was uploaded only to be read; do not leave it behind.
            let ids = json!({ "ids": [file] });
            let _ = session.call(Ctx::local(), "trash_files", ids).await;
            Err(e)
        }
    }
}

async fn ask_which(app: &AppHandle) -> Option<std::path::PathBuf> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    app.dialog()
        .file()
        .set_title("Choose your Apple Health export")
        .add_filter("Apple Health export", &["zip"])
        .pick_file(move |path| {
            let _ = tx.send(path);
        });
    rx.await.ok().flatten().and_then(|p| p.into_path().ok())
}
