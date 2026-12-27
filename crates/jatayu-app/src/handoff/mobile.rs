//! A phone has no save dialog: what is given out is written into a private
//! folder of the app's cache and handed to the system's share sheet.

use jatayu_phone::PhoneExt;
use jatayu_service::Ctx;
use jatayu_service::error::{CommandError, CommandResult, codes};
use jatayu_service::host::pages::{PageRenderer, Sheet};
use std::path::PathBuf;
use std::sync::OnceLock;
use std::time::Duration;
use tauri::{AppHandle, Manager};

use super::{outgoing, runs_a_program};
use crate::phone::native::{ask, native_error};

/// The first word of "… 2 of 3 files", when the rest failed.
pub(super) const GOT: &str = "Got";

/// How long what was shared is left for whatever it was shared with to read.
pub(crate) const LINGER: Duration = Duration::from_secs(10 * 60);

/// Where what is shared is written. Under the app's cache folder by the
/// platform's own account of it, which is what Android's file provider and the
/// native side's check go by.
static ROOT: OnceLock<PathBuf> = OnceLock::new();

/// As the app starts: note where the folder is, and clear what a run that
/// ended left in it.
pub(crate) fn start(app: &AppHandle) {
    match app.path().app_cache_dir() {
        Ok(cache) => {
            let _ = ROOT.set(cache.join("share"));
        }
        Err(error) => tracing::warn!(%error, "no cache folder to share files from"),
    }
    sweep(Duration::ZERO);
}

/// Remove the copies written `older_than` ago or longer.
pub(crate) fn sweep(older_than: Duration) {
    if let Some(root) = ROOT.get() {
        outgoing::sweep(root, older_than);
    }
}

pub(super) fn ctx_for(_label: &str) -> Ctx {
    Ctx::local()
}

fn fresh() -> CommandResult<PathBuf> {
    let root = ROOT
        .get()
        .ok_or_else(|| CommandError::new(codes::IO, "there is no folder to share files from"))?;
    Ok(outgoing::fresh(root)?)
}

pub(super) async fn ask_file(
    _app: &AppHandle,
    _title: &str,
    name: &str,
    _filter: Option<(&str, &[&str])>,
) -> CommandResult<Option<PathBuf>> {
    Ok(Some(fresh()?.join(name)))
}

pub(super) async fn ask_dir(_app: &AppHandle, _title: &str) -> CommandResult<Option<PathBuf>> {
    Ok(Some(fresh()?))
}

/// Put up the share sheet. Never "saved": the sheet is its own answer.
pub(super) async fn hand_over(app: &AppHandle, paths: &[PathBuf]) -> CommandResult<bool> {
    // Whether "open in another app" may be offered: never for what would run.
    let open =
        !paths.iter().any(|p| p.file_name().is_some_and(|n| runs_a_program(&n.to_string_lossy())));
    let paths = paths.to_vec();
    // No limit: it may wait on the person.
    ask(app, None, move |app| async move { app.phone().share_files(&paths, open).await })
        .await
        .map_err(native_error)?;
    tauri::async_runtime::spawn(async {
        tokio::time::sleep(LINGER).await;
        sweep(LINGER);
    });
    Ok(false)
}

/// `html` as a PDF, by the phone's own page printer. On A4, which the print
/// sheet fits to whatever paper there is.
pub(super) async fn page_pdf(app: &AppHandle, html: String) -> CommandResult<Vec<u8>> {
    let sheet = Sheet { paper_mm: (210.0, 297.0), margin_mm: 15.0, page_numbers: false };
    crate::phone::pages::PhoneRenderer::new(app.clone()).print(html, sheet).await
}
