//! Files going out of the app: an export, an attachment, copies of files, a
//! list the page wrote, a page made into a PDF.
//!
//! What is written, and how, is the same on every device and is here. Where it
//! goes is what differs, and is three functions in a file for each shell: a
//! computer asks with a save dialog (`handoff/desktop.rs`); a phone has none,
//! so it writes into a private folder of the app's cache and hands what it
//! wrote to the system's share sheet (`handoff/mobile.rs`).
//!
//! The yes or no, or the count, that these commands answer means "saved
//! somewhere the page may announce". A phone answers no: the share sheet is
//! its own answer.
//!
//! All of them are the shell's own commands, by name, for the reason
//! `open_vault` is: a path is a fact about *this* machine, so a vault on
//! another one must never be the one to name it, and the page names none.
//!
//! # Why the bytes do not go through the webview
//!
//! They could: a browser attached to a paired vault has no shell and does
//! exactly that, assembling the chunks into a `Blob` and downloading it. That
//! works and it costs a copy of the whole archive on the JavaScript heap, plus
//! a base64 string of it on the way. The shell pulls the chunks straight from
//! the session and writes them to the file as they arrive, so a four-gigabyte
//! export costs four megabytes of memory, and it works unchanged when the
//! vault is on another machine.

use base64::Engine;
use jatayu_core::BlobId;
use jatayu_core::files::{FileOrigin, came_from_others, mark_from_internet};
use jatayu_core::id::FileId;
use jatayu_service::ctx::Ctx;
use jatayu_service::error::{CommandError, CommandResult, codes};
use serde_json::{Value, json};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use tauri::State;

use crate::remote::{Remote, Session};
use crate::state::AppState;

#[cfg(desktop)]
mod desktop;
#[cfg(desktop)]
use desktop as platform;
#[cfg(mobile)]
mod mobile;
#[cfg(mobile)]
use mobile as platform;
#[cfg(mobile)]
pub(crate) use mobile::{LINGER, start, sweep};

/// How much of a file goes in one piece of an upload, and comes down in one
/// piece of a copy. Four megabytes: few enough round trips that a film is not
/// a thousand of them, small enough that one is a fraction of a second on a
/// tailnet and the memory held is nothing. Under what a response may be
/// ([`jatayu_core::media::MAX_CHUNK`]) so a download is never answered
/// short.
pub(crate) const CHUNK: usize = 4 * 1024 * 1024;

/// The most text the page may have saved as one file.
const MAX_TEXT: usize = 8 * 1024 * 1024;

// ---- the commands ------------------------------------------------------------

/// Save copies of these files where the person says. Answers how many were
/// saved; `0` when the dialog was dismissed, and on a phone, which shares them.
///
/// Each goes under its own name, or a free one beside it (`report (2).pdf`):
/// never over anything already there. A sealed file is decrypted on the way. A
/// vault on another machine is read by ranges and written here as it arrives,
/// so a film costs a chunk of memory and not the film.
///
/// A file that cannot be saved does not stop the others; what happened is said
/// at the end, with how many did make it.
#[tauri::command]
pub async fn export_files(
    app: tauri::AppHandle,
    webview: tauri::Webview,
    state: State<'_, AppState>,
    ids: Vec<FileId>,
) -> CommandResult<u64> {
    if ids.is_empty() {
        return Ok(0);
    }
    let Some(dir) = platform::ask_dir(&app, "Save copies to").await? else { return Ok(0) };
    let ctx = platform::ctx_for(webview.label());
    let session = state.session().as_session();

    let mut written = Vec::with_capacity(ids.len());
    let mut first_failure: Option<CommandError> = None;
    for id in &ids {
        match download_file(&session, &ctx, *id, &dir, "").await {
            Ok(path) => written.push(path),
            Err(e) => {
                tracing::warn!(%id, error = %e, "could not save a copy of a file");
                if first_failure.is_none() {
                    first_failure = Some(e);
                }
            }
        }
    }
    let saved = written.len() as u64;
    // What was written is handed over even when some of the rest failed.
    let announce = !written.is_empty() && platform::hand_over(&app, &written).await?;
    match first_failure {
        None => Ok(if announce { saved } else { 0 }),
        Some(e) if saved == 0 => Err(e),
        Some(e) => Err(CommandError::new(
            e.code.as_str(),
            format!("{} {saved} of {} files. {}", platform::GOT, ids.len(), e.message),
        )),
    }
}

/// Save an export the service has already built.
///
/// Answers `false` when the dialog was dismissed, which is not an error and
/// must not be drawn as one, and on a phone. The archive is released either
/// way: a person who changed their mind should not leave a copy of their
/// journal resident until the vault locks.
#[tauri::command]
pub async fn save_export(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    handle: String,
    name: String,
) -> CommandResult<bool> {
    let session = state.session().as_session();
    let name = safe_file_name(&name);
    let asked =
        platform::ask_file(&app, "Save your data", &name, Some(("Archive", &["zip"]))).await;
    let path = match asked {
        Ok(Some(path)) => path,
        other => {
            let args = json!({ "handle": handle });
            let _ = session.call(Ctx::local(), "end_export", args).await;
            return other.map(|_| false);
        }
    };

    // Written to a neighbouring file and renamed at the end, so an export
    // interrupted halfway -- a full disk, a lid closing -- cannot be mistaken
    // for a whole one by whoever finds it later.
    let temp = path.with_extension("zip.part");
    let (part, mut file) = Part::create(temp.clone()).map_err(|e| io(&temp, e))?;

    let mut offset: u64 = 0;
    loop {
        let value = session
            .call(Ctx::local(), "read_export", json!({ "handle": handle, "offset": offset }))
            .await?;
        let data = value.get("data").and_then(|d| d.as_str()).unwrap_or_default();
        let bytes = base64::engine::general_purpose::STANDARD.decode(data).map_err(|e| {
            CommandError::new(codes::INTERNAL, format!("a chunk wasn’t readable: {e}"))
        })?;
        file.write_all(&bytes).map_err(|e| io(&temp, e))?;
        offset = value.get("offset").and_then(Value::as_u64).unwrap_or(offset);
        if value.get("done").and_then(Value::as_bool).unwrap_or(false) {
            break;
        }
        if bytes.is_empty() {
            // Neither done nor making progress. Better to stop with a part
            // file than to spin.
            return Err(CommandError::new(codes::INTERNAL, "the export stopped part way through"));
        }
    }
    file.sync_all().map_err(|e| io(&temp, e))?;
    drop(file);
    part.finish(&path).map_err(|e| io(&path, e))?;
    platform::hand_over(&app, &[path]).await
}

/// Save one part of a message where the person says.
///
/// A plain link to an `jatayu:` address cannot do this. Following one in the
/// webview, as a click or from its context menu, is a download of a custom
/// scheme, which it has no way to carry out; the file never lands. This goes
/// round the webview altogether, the way [`save_export`] does and for the same
/// reason: the path belongs to this machine, so the shell chooses it and writes
/// to it, whichever machine the vault is on.
///
/// Answers `false` when the dialog was dismissed, and on a phone.
#[tauri::command]
pub async fn save_mail_part(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    message_id: String,
    identifier: String,
    name: String,
) -> CommandResult<bool> {
    let session = state.session();
    let name = safe_file_name(&name);
    let Some(path) = platform::ask_file(&app, "Save attachment", &name, None).await? else {
        return Ok(false);
    };
    let bytes = crate::protocol::mail_part_bytes(session, &message_id, &identifier).await?;
    write_beside(&path, &bytes)?;
    platform::hand_over(&app, &[path]).await
}

/// Save text the page made -- a list of subscriptions, say -- as a file.
#[tauri::command]
pub async fn save_text(app: tauri::AppHandle, name: String, text: String) -> CommandResult<bool> {
    if text.len() > MAX_TEXT {
        return Err(CommandError::new(
            codes::INVALID,
            "That is too much text to save as one file.",
        ));
    }
    let name = safe_file_name(&name);
    let Some(path) = platform::ask_file(&app, "Save a file", &name, None).await? else {
        return Ok(false);
    };
    write_beside(&path, text.as_bytes())?;
    platform::hand_over(&app, &[path]).await
}

/// Save a blob -- an attachment of an entry or a note from before files --
/// where the person says, wherever the vault is.
#[tauri::command]
pub async fn save_blob(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    blob: String,
    name: String,
) -> CommandResult<bool> {
    let id = BlobId::parse(&blob)
        .map_err(|_| CommandError::new(codes::INVALID, "that isn’t an attachment"))?;
    let session = state.session();
    let name = safe_file_name(&name);
    let Some(path) = platform::ask_file(&app, "Save attachment", &name, None).await? else {
        return Ok(false);
    };
    let temp = neighbour(&path);
    let file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temp)
        .map_err(|e| io(&temp, e))?;
    let written = crate::protocol::blob_to(session, id, &file)
        .await
        .and_then(|()| file.sync_all().map_err(|e| io(&temp, e)));
    drop(file);
    settle(&temp, &path, written)?;
    platform::hand_over(&app, &[path]).await
}

/// Make `html` a PDF and hand it to the share sheet, which is where a phone
/// prints from. A computer prints from the page itself, so this is a phone's
/// command alone.
#[cfg(mobile)]
#[tauri::command]
pub async fn share_page_as_pdf(
    app: tauri::AppHandle,
    title: String,
    html: String,
) -> CommandResult<bool> {
    let name = format!("{}.pdf", safe_file_name(&title.replace(['/', '\\'], " ")));
    let pdf = platform::page_pdf(&app, html).await?;
    let Some(path) = platform::ask_file(&app, "Share", &name, None).await? else {
        return Ok(false);
    };
    write_beside(&path, &pdf)?;
    platform::hand_over(&app, &[path]).await
}

// ---- writing -----------------------------------------------------------------

/// Write `bytes`, which somebody else may have sent, to `path` by way of a
/// neighbouring file, so a full disk cannot leave half an attachment where
/// somebody expects a whole one. It is marked as from the internet before it
/// takes its name.
fn write_beside(path: &Path, bytes: &[u8]) -> CommandResult<()> {
    let temp = neighbour(path);
    let written = (|| {
        let mut file = std::fs::OpenOptions::new().write(true).create_new(true).open(&temp)?;
        file.write_all(bytes)?;
        file.sync_all()
    })();
    settle(&temp, path, written.map_err(|e| io(path, e)))
}

/// A file beside `path` to write into first. Its name owes nothing to the
/// file's. A file name here comes from a stranger, and one built from it could
/// be somebody's own `report.part`, or the one another save in that folder is
/// writing right now, and `create_new` refuses to touch anything already there.
fn neighbour(path: &Path) -> PathBuf {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    path.with_file_name(format!(".jatayu-{}-{n}.part", std::process::id()))
}

/// Give a whole `temp` its name, or remove it when it did not get that far.
fn settle(temp: &Path, path: &Path, written: CommandResult<()>) -> CommandResult<()> {
    let settled = written.and_then(|()| {
        mark_from_internet(temp);
        std::fs::rename(temp, path).map_err(|e| io(path, e))
    });
    if settled.is_err() {
        let _ = std::fs::remove_file(temp);
    }
    settled
}

/// An export while it is being written: its owner's alone, being everything
/// in the vault in the clear, and removed unless it was finished.
struct Part {
    path: PathBuf,
    finished: bool,
}

impl Part {
    fn create(path: PathBuf) -> std::io::Result<(Self, std::fs::File)> {
        // One a killed run left behind would keep the access it was made with.
        if let Err(e) = std::fs::remove_file(&path)
            && e.kind() != std::io::ErrorKind::NotFound
        {
            return Err(e);
        }
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        let file = jatayu_os::file::owner_only(&mut options).open(&path)?;
        Ok((Self { path, finished: false }, file))
    }

    /// Give it the name that was asked for.
    fn finish(mut self, to: &std::path::Path) -> std::io::Result<()> {
        std::fs::rename(&self.path, to)?;
        self.finished = true;
        Ok(())
    }
}

impl Drop for Part {
    fn drop(&mut self) {
        if !self.finished {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

/// A sender's idea of a file name, as something to offer in a save dialog. Only
/// ever a suggestion, since the person sees it and answers the dialog, but it
/// should not arrive reaching into another folder.
fn safe_file_name(name: &str) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or_default();
    let clean: String = base.chars().filter(|c| !c.is_control()).collect();
    let trimmed = clean.trim().trim_start_matches('.');
    if trimmed.is_empty() { "attachment".to_string() } else { trimmed.to_string() }
}

// ---- reading a file out of the vault -----------------------------------------

/// A copy of file `id` in `dir`, wherever the vault is, under its
/// own name or a free one beside it, never over anything. `name_hint` is what
/// the caller already knows it is called; empty for the catalog's name.
pub(crate) async fn download_file(
    session: &Session,
    ctx: &Ctx,
    id: FileId,
    dir: &Path,
    name_hint: &str,
) -> CommandResult<PathBuf> {
    match session {
        Session::Local(service) => {
            let vault = service.require_unlocked()?;
            let dir = dir.to_path_buf();
            jatayu_service::blocking(move || {
                let entry = vault.file(id)?;
                let dest = free_name(&dir, &entry.name);
                vault.export_file(id, &dest)?;
                Ok(dest)
            })
            .await
        }
        Session::Remote(remote) => {
            let (name, origin) = remote_entry(session, ctx, id).await?;
            let name = if name_hint.is_empty() { name } else { name_hint.to_string() };
            download(remote, id, dir, &name, origin).await
        }
    }
}

/// What a vault on another computer says of a file: its name, and where it
/// came from. `None` for an origin this copy of Jatayu does not know.
pub(crate) async fn remote_entry(
    session: &Session,
    ctx: &Ctx,
    id: FileId,
) -> CommandResult<(String, Option<FileOrigin>)> {
    let detail = session.call(ctx.clone(), "get_file", json!({ "id": id })).await?;
    let name = detail
        .pointer("/file/name")
        .and_then(Value::as_str)
        .map(str::to_string)
        .ok_or_else(|| CommandError::new(codes::NOT_FOUND, "there is no such file"))?;
    let origin = detail
        .pointer("/file/origin")
        .and_then(|origin| serde_json::from_value(origin.clone()).ok());
    Ok((name, origin))
}

/// Whether opening a file by name would start a program rather than show a
/// document: the kinds Windows runs when they are opened, the scripts and
/// shortcuts every desktop will, and installers. The files catalog holds what
/// strangers sent -- a mail attachment, a picture's cousin from a chat -- and
/// "open" on one of these is the oldest way there is to run something somebody
/// else chose. Showing it in its folder is still there for the person who means
/// it.
///
/// Also the kinds that are documents in name only. A web page, an SVG and an
/// MHT archive are opened by the browser, which runs their scripts from a
/// `file://` page that can read other local files; a macro-enabled Office
/// file or add-in, a compiled help file and a disk image ask to be run or
/// mounted; a `.url`, `.webloc` or `.lnk` is a shortcut to somewhere else; and
/// a console, sandbox, remote desktop, search, library or settings file has
/// the system act on what is written in it. A list of what is dangerous is
/// never complete, so this one is only as long as what has been seen to be.
///
/// The extension is the last one, in any case, read after what a system or
/// [`export_name`] would leave off the end of the name.
pub(crate) fn runs_a_program(name: &str) -> bool {
    const PROGRAMS: &[&str] = &[
        // Run by Windows, or by any desktop.
        "exe",
        "com",
        "bat",
        "cmd",
        "msi",
        "msp",
        "msix",
        "scr",
        "pif",
        "lnk",
        "url",
        "website",
        "cpl",
        "msc",
        "reg",
        "ps1",
        "psm1",
        "psd1",
        "ps1xml",
        "vbs",
        "vbe",
        "js",
        "jse",
        "mjs",
        "cjs",
        "wsf",
        "wsh",
        "wsc",
        "hta",
        "jar",
        "jnlp",
        "app",
        "command",
        "tool",
        "sh",
        "bash",
        "zsh",
        "ksh",
        "csh",
        "fish",
        "run",
        "desktop",
        "appimage",
        "deb",
        "rpm",
        "pkg",
        "dmg",
        "apk",
        "appx",
        "appinstaller",
        "scpt",
        "workflow",
        "action",
        "inf",
        "gadget",
        "application",
        "appref-ms",
        "diagcab",
        "xll",
        // What has the system go somewhere or change how it is set up.
        "wsb",
        "rdp",
        "library-ms",
        "searchconnector-ms",
        "search-ms",
        "settingcontent-ms",
        "fileloc",
        "inetloc",
        "webloc",
        "mobileconfig",
        "terminal",
        // Scripts for the languages an interpreter is usually installed for.
        "py",
        "pyw",
        "pyz",
        "pyc",
        "pl",
        "pm",
        "rb",
        "php",
        "phtml",
        "lua",
        "tcl",
        // Pages and images a browser runs scripts in.
        "html",
        "htm",
        "xhtml",
        "xht",
        "shtml",
        "mht",
        "mhtml",
        "svg",
        "svgz",
        // Documents that carry macros, and what asks to be mounted or run.
        "docm",
        "dotm",
        "xla",
        "xlsm",
        "xltm",
        "xlam",
        "xlsb",
        "pptm",
        "potm",
        "ppam",
        "ppsm",
        "sldm",
        "chm",
        "iqy",
        "slk",
        "iso",
        "img",
        "vhd",
        "vhdx",
    ];
    let name: String = name.chars().filter(|c| !c.is_control()).collect();
    let name = name.trim_end_matches(|c: char| c == '.' || c.is_whitespace());
    name.rsplit_once('.').is_some_and(|(_, e)| PROGRAMS.iter().any(|p| e.eq_ignore_ascii_case(p)))
}

/// Copy a file from the vault on the other end of `remote` into `dir`, a range
/// at a time, by way of a neighbouring file that is renamed once it is whole, so
/// a connection lost half way cannot leave half a film under the film's name.
/// Marked as from the internet unless its `origin` says it is the person's own.
pub(crate) async fn download(
    remote: &Remote,
    id: FileId,
    dir: &Path,
    name: &str,
    origin: Option<FileOrigin>,
) -> CommandResult<PathBuf> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    // `create_new`: whatever is already called this is somebody's, not ours.
    let temp = dir.join(format!(".jatayu-{}-{n}.part", std::process::id()));
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temp)
        .map_err(|e| io(&temp, e))?;

    let copied = copy_down(remote, &id.to_string(), &mut file, &temp).await;
    let synced = copied.and_then(|()| file.sync_all().map_err(|e| io(&temp, e)));
    drop(file);
    let finished = synced.and_then(|()| {
        // Before it has its name, so it is never under that name unmarked.
        if origin.is_none_or(came_from_others) {
            mark_from_internet(&temp);
        }
        // The name is chosen now, not when the copy began: another file may
        // have taken it in the time a film takes to arrive.
        let dest = free_name(dir, name);
        std::fs::rename(&temp, &dest).map_err(|e| io(&dest, e))?;
        Ok(dest)
    });
    if finished.is_err() {
        let _ = std::fs::remove_file(&temp);
    }
    finished
}

pub(crate) async fn copy_down(
    remote: &Remote,
    id: &str,
    file: &mut std::fs::File,
    temp: &Path,
) -> CommandResult<()> {
    let mut start = 0u64;
    loop {
        let range = format!("bytes={start}-{}", start + CHUNK as u64 - 1);
        let served = remote.client.file_range(id, Some(&range)).await?;
        // A part that begins somewhere else means the file was replaced
        // between two requests: carrying on would join two files.
        if served.start != start {
            return Err(CommandError::new(
                codes::IO,
                "that file changed while it was being copied",
            ));
        }
        file.write_all(&served.bytes).map_err(|e| io(temp, e))?;
        start += served.bytes.len() as u64;
        if start >= served.total {
            return Ok(());
        }
        if served.bytes.is_empty() {
            // Neither done nor making progress. Better to stop with an error
            // than to ask for the same nothing for ever.
            return Err(CommandError::new(codes::IO, "that file stopped part way through"));
        }
    }
}

/// A file name a copy may be saved under: the last part of what the catalog
/// calls it, with nothing in it that could reach into another folder or
/// confuse a file system. The catalog's names come from the folder or from a
/// sender, and this is where they meet somebody else's disk.
fn export_name(name: &str) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or_default();
    let clean: String = base
        .chars()
        .filter(|c| !c.is_control())
        // Windows refuses some characters in a name; a copy of a file from
        // somewhere that does not should still be savable there.
        .map(|c| if jatayu_os::file::refuses_character(c) { '_' } else { c })
        .collect();
    let clean = clean.trim();
    if matches!(clean, "" | "." | "..") { "file".to_string() } else { clean.to_string() }
}

/// `name` in `dir` if nothing is there, else `name (2)`, `name (3)` and so on
/// before the extension: never a path that is already taken, so saving a copy
/// cannot replace anything.
fn free_name(dir: &Path, name: &str) -> PathBuf {
    let name = export_name(name);
    let taken = |path: &Path| std::fs::symlink_metadata(path).is_ok();
    let first = dir.join(&name);
    if !taken(&first) {
        return first;
    }
    let path = Path::new(&name);
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or(&name);
    let extension = path.extension().and_then(|e| e.to_str()).map(|e| format!(".{e}"));
    (2..=u32::MAX)
        .map(|n| dir.join(format!("{stem} ({n}){}", extension.as_deref().unwrap_or(""))))
        .find(|candidate| !taken(candidate))
        .unwrap_or(first)
}

fn io(path: &Path, e: std::io::Error) -> CommandError {
    CommandError::new(codes::IO, format!("{}: {e}", path.display()))
}

/// The folders a phone writes what it is about to share into, one a time so
/// that two never meet. What is in them is in the clear, sealed files and
/// whole exports included, so they are kept no longer than sharing needs.
#[cfg(any(mobile, test))]
mod outgoing {
    use std::path::{Path, PathBuf};
    use std::time::{Duration, SystemTime};

    /// A new private folder under `root`.
    pub(super) fn fresh(root: &Path) -> jatayu_core::Result<PathBuf> {
        let dir = root.join(jatayu_core::fsutil::unique_tag());
        jatayu_core::fsutil::create_private_dir(root)?;
        jatayu_core::fsutil::create_private_dir(&dir)?;
        Ok(dir)
    }

    /// Remove what under `root` was last written `older_than` ago or longer;
    /// everything, when that is nothing.
    pub(super) fn sweep(root: &Path, older_than: Duration) {
        let Ok(entries) = std::fs::read_dir(root) else { return };
        let now = SystemTime::now();
        for entry in entries.flatten() {
            let path = entry.path();
            let old = older_than.is_zero()
                || now.duration_since(written(&path)).is_ok_and(|age| age >= older_than);
            if !old {
                continue;
            }
            if let Err(error) = std::fs::remove_dir_all(&path) {
                tracing::debug!(%error, "could not remove a shared copy");
            }
        }
    }

    /// When anything in `folder` was last written: a long download grows a
    /// file without touching the folder it is in.
    fn written(folder: &Path) -> SystemTime {
        let modified = |path: &Path| std::fs::metadata(path).and_then(|m| m.modified()).ok();
        let inside = std::fs::read_dir(folder)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|entry| modified(&entry.path()));
        modified(folder).into_iter().chain(inside).max().unwrap_or(SystemTime::UNIX_EPOCH)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_copy_never_takes_a_name_that_is_taken() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(free_name(dir.path(), "report.pdf"), dir.path().join("report.pdf"));

        std::fs::write(dir.path().join("report.pdf"), b"somebody's own").unwrap();
        assert_eq!(free_name(dir.path(), "report.pdf"), dir.path().join("report (2).pdf"));

        std::fs::write(dir.path().join("report (2).pdf"), b"and another").unwrap();
        assert_eq!(free_name(dir.path(), "report.pdf"), dir.path().join("report (3).pdf"));

        // The extension is the last one, and a name with none is still numbered.
        std::fs::write(dir.path().join("a.tar.gz"), b"x").unwrap();
        std::fs::write(dir.path().join("notes"), b"x").unwrap();
        assert_eq!(free_name(dir.path(), "a.tar.gz"), dir.path().join("a.tar (2).gz"));
        assert_eq!(free_name(dir.path(), "notes"), dir.path().join("notes (2)"));
    }

    /// The FileProvider refuses a file in a folder its list does not name, and
    /// the camera then quietly stops being offered.
    #[test]
    fn the_file_provider_names_each_cache_folder_it_is_asked_for() {
        let paths = include_str!("../gen/android/app/src/main/res/xml/file_paths.xml");
        let chooser = include_str!("../../../vendor/wry/src/android/kotlin/RustWebChromeClient.kt");
        assert!(chooser.contains(r#"File(activity.cacheDir, "camera")"#));
        for folder in ["share", "camera"] {
            let entry = format!(r#"<cache-path name="{folder}" path="{folder}/" />"#);
            assert!(paths.contains(&entry), "{folder}");
        }
    }

    #[test]
    fn a_name_from_the_catalog_cannot_reach_into_another_folder() {
        for (given, want) in [
            ("invoice.pdf", "invoice.pdf"),
            ("../../.config/autostart/x.desktop", "x.desktop"),
            ("..\\..\\evil.exe", "evil.exe"),
            ("/etc/passwd", "passwd"),
            (".bashrc", ".bashrc"),
            ("a\u{0}b\n.txt", "ab.txt"),
            ("  spaced.txt  ", "spaced.txt"),
            ("", "file"),
            ("..", "file"),
            ("folder/", "file"),
        ] {
            assert_eq!(export_name(given), want, "{given:?}");
        }
    }

    #[test]
    fn opening_a_program_is_refused_and_opening_a_document_is_not() {
        for program in [
            "setup.exe",
            "SETUP.EXE",
            "run.sh",
            "x.desktop",
            "a.b.bat",
            "link.lnk",
            // What a browser or an interpreter runs, and what carries macros.
            "page.html",
            "PAGE.HTM",
            "a.xhtml",
            "logo.svg",
            "saved.mht",
            "saved.mhtml",
            "tool.py",
            "tool.pyw",
            "tool.pl",
            "tool.rb",
            "index.php",
            "app.js",
            "app.mjs",
            "run.vbs",
            "run.ps1",
            "budget.docm",
            "budget.xlsm",
            "deck.pptm",
            "help.chm",
            "disk.iso",
            "disk.img",
            "app.jnlp",
            "x.desktop",
            "x.AppImage",
            "bundle.jar",
            "site.url",
            "site.webloc",
            "a.lnk",
            "x.scr",
            "x.msi",
            "x.hta",
            "x.reg",
            "x.command",
            "x.tool",
            // What has the system act on what is written in it.
            "Invoice.msc",
            "add.xll",
            "add.xla",
            "add.xlam",
            "box.wsb",
            "a.library-ms",
            "a.searchConnector-ms",
            "a.search-ms",
            "server.rdp",
            "a.msix",
            "a.appx",
            "a.appinstaller",
            "a.settingcontent-ms",
            "a.website",
            "a.fileloc",
            "a.inetloc",
            "a.mobileconfig",
            "a.terminal",
            "a.workflow",
            "disk.vhd",
            "disk.vhdx",
            "disk.dmg",
            // In any case, and whatever a system leaves off the end.
            "INVOICE.MSC",
            "setup.exe.",
            "setup.exe . . ",
            "setup.ex\u{1}e",
            ".msc",
        ] {
            assert!(runs_a_program(program), "{program}");
        }
        for document in [
            "photo.jpg",
            "film.mov",
            "paper.pdf",
            "a.tar.gz",
            "notes",
            "x.jsonl",
            "n.txt",
            "sheet.xlsx",
            "memo.docx",
            "deck.pptx",
            "song.mp3",
            "photo.png",
            "data.json",
            "page.html.txt",
            "export.xml",
            "exe",
            "about.msc.txt",
            "paper.pdf.",
        ] {
            assert!(!runs_a_program(document), "{document}");
        }
    }

    #[test]
    fn saving_touches_nothing_but_the_file_asked_for() {
        let dir = tempfile::tempdir().unwrap();
        // Which the old way of naming the neighbour would have written over and
        // then renamed away, saving `report.pdf` beside it.
        std::fs::write(dir.path().join("report.part"), b"somebody's own").unwrap();
        let path = dir.path().join("report.pdf");

        write_beside(&path, b"the attachment").unwrap();
        write_beside(&path, b"saved again").unwrap();

        assert_eq!(std::fs::read(&path).unwrap(), b"saved again");
        assert_eq!(std::fs::read(dir.path().join("report.part")).unwrap(), b"somebody's own");
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 2, "nothing left behind");
    }

    #[test]
    fn an_export_is_its_owners_alone_and_gone_unless_it_was_finished() {
        let dir = tempfile::tempdir().unwrap();
        let temp = dir.path().join("journal.zip.part");
        let (part, file) = Part::create(temp.clone()).unwrap();
        assert!(!jatayu_os::file::open_to_others(&file.metadata().unwrap()));
        drop(file);
        drop(part);
        assert!(!temp.exists());

        let (part, mut file) = Part::create(temp.clone()).unwrap();
        file.write_all(b"archive").unwrap();
        drop(file);
        let path = dir.path().join("journal.zip");
        part.finish(&path).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"archive");
        assert!(!temp.exists());
    }

    #[test]
    fn a_save_that_fails_leaves_nothing_behind() {
        let dir = tempfile::tempdir().unwrap();
        // A folder where the file should go: the write works and the rename cannot.
        let path = dir.path().join("taken");
        std::fs::create_dir(&path).unwrap();
        assert!(write_beside(&path, b"x").is_err());
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1, "only the folder");
    }

    #[test]
    fn a_file_name_cannot_reach_into_another_folder() {
        for (given, want) in [
            ("invoice.pdf", "invoice.pdf"),
            ("../../.config/autostart/x.desktop", "x.desktop"),
            ("..\\..\\evil.exe", "evil.exe"),
            ("/etc/passwd", "passwd"),
            (".bashrc", "bashrc"),
            ("a\u{0}b\n.txt", "ab.txt"),
            ("", "attachment"),
            ("..", "attachment"),
            ("folder/", "attachment"),
        ] {
            assert_eq!(safe_file_name(given), want, "{given:?}");
        }
    }

    #[test]
    fn outgoing_folders_are_distinct_private_and_swept_by_age() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("share");
        let (one, two) = (outgoing::fresh(&root).unwrap(), outgoing::fresh(&root).unwrap());
        assert_ne!(one, two);
        for folder in [&root, &one, &two] {
            assert!(!jatayu_os::file::open_to_others(&std::fs::metadata(folder).unwrap()));
        }
        std::fs::write(one.join(safe_file_name("../../escape.txt")), b"x").unwrap();
        assert!(one.join("escape.txt").exists());

        outgoing::sweep(&root, std::time::Duration::from_secs(3600));
        assert!(one.exists() && two.exists(), "what was just written is kept");
        std::thread::sleep(std::time::Duration::from_millis(30));
        std::fs::write(two.join("still-coming.part"), b"x").unwrap();
        outgoing::sweep(&root, std::time::Duration::from_millis(20));
        assert!(!one.exists() && two.exists(), "a file being written keeps its folder");
        outgoing::sweep(&root, std::time::Duration::ZERO);
        assert!(!two.exists() && root.exists());
    }
}
