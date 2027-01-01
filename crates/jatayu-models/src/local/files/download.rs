//! The download engine, the same for every kind of model: which downloads are
//! running, their progress and cancelling, streaming and extracting, and the
//! marker that says a model is whole.

use super::decision::DECISION_MODEL_FILE;
use super::{ModelFile, ModelSpec, Source, spec};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;
use tokio::io::AsyncWriteExt;

// ---------------------------------------------------------------------------
// The marker: install-once, stat-thereafter.
// ---------------------------------------------------------------------------

#[derive(Debug, serde::Serialize, serde::Deserialize)]
struct Marker {
    /// `(dest, bytes)` for every file this model installs, as verified the
    /// moment the download that wrote them finished.
    files: Vec<(String, u64)>,
}

fn marker_path(dir: &Path) -> PathBuf {
    dir.join(".installed.json")
}

/// Files their publisher has since replaced in place, by the model's id,
/// `dest` and the size of the copy published before: a copy downloaded and
/// verified then is still a good copy, and is still installed. Without
/// this, sherpa-onnx re-publishing its files (Nov 2026: the
/// speaker-embedding model one byte larger, Parakeet's archive with a new
/// encoder and decoder) made every copy downloaded before it "not
/// installed" -- and with it meeting notes, voice typing, voice mode and the
/// wake word, all refused until the model was fetched again.
///
/// A pin moved in [`CATALOGUE`](super::CATALOGUE) must leave its old size
/// here, or everybody who downloaded the model before loses it.
const EARLIER_RELEASES: &[(&str, &str, u64)] = &[
    ("speechKit", "speaker-embedding.onnx", 26_485_263),
    ("parakeetV3", "encoder.int8.onnx", 652_184_281),
    ("parakeetV3", "decoder.int8.onnx", 11_845_275),
    // d3-nano's 8-bit copy from ggml-org, before its 4-bit one (Dec 2026).
    ("d3Nano", DECISION_MODEL_FILE, 2_552_358_496),
];

/// Whether a file of `bytes` is model `id`'s `file` as published now, or as
/// published before (see [`EARLIER_RELEASES`]).
fn published_size(id: &str, file: &ModelFile, bytes: u64) -> bool {
    bytes == file.bytes
        || EARLIER_RELEASES
            .iter()
            .any(|&(model, dest, b)| model == id && dest == file.dest && b == bytes)
}

pub(super) fn is_installed(spec: &ModelSpec) -> bool {
    installed_in(spec, &spec.dir())
}

/// [`is_installed`] for the model's files in `dir`: the marker the download
/// left lists every file, each at a size its publisher put out, and each
/// file on disk is the size the marker recorded.
fn installed_in(spec: &ModelSpec, dir: &Path) -> bool {
    let Ok(text) = std::fs::read_to_string(marker_path(dir)) else { return false };
    let Ok(marker) = serde_json::from_str::<Marker>(&text) else { return false };
    let expected = spec.files();
    if marker.files.len() != expected.len() {
        return false;
    }
    expected.iter().all(|file| {
        marker.files.iter().any(|(dest, bytes)| {
            dest == file.dest
                && published_size(spec.id, file, *bytes)
                && std::fs::metadata(dir.join(file.dest)).is_ok_and(|m| m.len() == *bytes)
        })
    })
}

// ---------------------------------------------------------------------------
// The download manager.
// ---------------------------------------------------------------------------

/// One model's in-flight or most-recently-failed download.
struct Download {
    total: u64,
    done: AtomicU64,
    cancelled: AtomicBool,
    /// Cleared the moment the task ends, whichever way. What's left after
    /// that -- an entry that stays in [`registry`] only when it failed -- is
    /// what [`last_error`] reads.
    running: AtomicBool,
    error: Mutex<Option<String>>,
}

fn registry() -> &'static Mutex<HashMap<&'static str, Arc<Download>>> {
    static REGISTRY: OnceLock<Mutex<HashMap<&'static str, Arc<Download>>>> = OnceLock::new();
    REGISTRY.get_or_init(|| Mutex::new(HashMap::new()))
}

/// `(done, total)` bytes, while `id`'s download is running. `None` once it
/// has finished, successfully or not -- see [`last_error`] for why.
pub fn progress(id: &str) -> Option<(u64, u64)> {
    let map = registry().lock().unwrap();
    let dl = map.get(id)?;
    if dl.running.load(Ordering::SeqCst) {
        Some((dl.done.load(Ordering::SeqCst), dl.total))
    } else {
        None
    }
}

/// Why `id`'s last download failed, until the next [`start_download`] for it.
/// `None` while it is running, and `None` again once a fresh attempt starts
/// or a deliberate [`cancel_download`] ends it -- a cancel is not a failure.
pub fn last_error(id: &str) -> Option<String> {
    registry().lock().unwrap().get(id)?.error.lock().unwrap().clone()
}

/// Whether `id` is installed, its progress if a download is running, and its
/// last error if the last one failed -- everything the `speech_models` and
/// `decision_models` commands read to build one `LocalModelInfo`. `None`
/// when `id` is not in the catalogue.
pub struct Status {
    pub installed: bool,
    pub progress: Option<(u64, u64)>,
    pub error: Option<String>,
}

pub fn status(id: &str) -> Option<Status> {
    let spec = spec(id)?;
    Some(Status { installed: is_installed(spec), progress: progress(id), error: last_error(id) })
}

/// Check whether `id` already has a download running and, if not, register
/// a fresh [`Download`] for it and return that -- one lock acquisition, not
/// two, which is what makes this the atomic "start unless already started"
/// [`start_download`] needs. Two lock acquisitions -- check under one,
/// insert under a second -- would let two overlapping callers both see
/// nothing running and both register their own `Download`, so two downloads
/// of the same model run at once, each streaming into the same `.partial`
/// files. `None` means a download for `id` is already running and the
/// caller has nothing more to do.
fn register_download(id: &'static str, total: u64) -> Option<Arc<Download>> {
    let mut map = registry().lock().unwrap();
    if map.get(id).is_some_and(|dl| dl.running.load(Ordering::SeqCst)) {
        return None;
    }
    let dl = Arc::new(Download {
        total,
        done: AtomicU64::new(0),
        cancelled: AtomicBool::new(false),
        running: AtomicBool::new(true),
        error: Mutex::new(None),
    });
    map.insert(id, dl.clone());
    Some(dl)
}

/// Held by whoever is changing a model's folder. Jatayu and a model server can be
/// pointed at the same models, and two downloads of one would write into the same
/// `.partial` files. The system lets go of it when the program ends, however it
/// ends.
struct Folder(#[allow(dead_code)] Option<std::fs::File>);

impl Folder {
    /// `None` while another has it. On a disk that cannot lock files, nobody does
    /// and everybody goes ahead, as before there was a lock.
    fn try_hold(spec: &ModelSpec) -> Option<Self> {
        let models = super::models_dir();
        let _ = std::fs::create_dir_all(&models);
        Self::try_hold_in(&models, spec.id)
    }

    fn try_hold_in(models: &Path, id: &str) -> Option<Self> {
        let path = models.join(format!(".{id}.lock"));
        let open = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(path);
        let Ok(file) = open else { return Some(Self(None)) };
        match file.try_lock() {
            Ok(()) => Some(Self(Some(file))),
            Err(std::fs::TryLockError::WouldBlock) => None,
            Err(std::fs::TryLockError::Error(_)) => Some(Self(None)),
        }
    }
}

/// Start `id` downloading in the background. A no-op if it is already
/// installed, or already downloading.
pub fn start_download(id: &str) -> Result<(), String> {
    if !crate::capabilities::capabilities().local_models {
        return Err("A model can’t run on this device.".into());
    }
    let spec = spec(id).ok_or_else(|| format!("there is no such model: {id}"))?;
    if spec.sources.is_empty() {
        return Err(format!("{} is not published for this kind of computer", spec.name));
    }
    if is_installed(spec) {
        return Ok(());
    }
    let Some(dl) = register_download(spec.id, spec.bytes()) else {
        return Ok(());
    };

    tokio::spawn(async move {
        let outcome = download_alone(spec, dl.clone()).await;
        dl.running.store(false, Ordering::SeqCst);
        match outcome {
            Ok(()) => {
                registry().lock().unwrap().remove(spec.id);
            }
            Err(Outcome::Cancelled) => {
                registry().lock().unwrap().remove(spec.id);
            }
            Err(Outcome::Failed(message)) => {
                *dl.error.lock().unwrap() = Some(message);
            }
        }
    });
    Ok(())
}

/// Ask `id`'s download to stop, if one is running. Takes effect at the next
/// chunk boundary; [`progress`] and [`last_error`] both go back to `None`
/// once it has.
pub fn cancel_download(id: &str) {
    if let Some(dl) = registry().lock().unwrap().get(id) {
        dl.cancelled.store(true, Ordering::SeqCst);
    }
}

/// Remove `id`'s files, cancelling a running download first and waiting a little
/// for it to stop. Blocking.
///
/// The model's own files go first and the marker last, so a file that will
/// not go -- one still open on Windows -- leaves the model installed and
/// whole, rather than a marker gone and gigabytes left behind it.
pub fn delete(id: &str) -> Result<(), String> {
    let spec = spec(id).ok_or_else(|| format!("there is no such model: {id}"))?;
    cancel_download(id);
    let dir = spec.dir();
    if !dir.exists() {
        return Ok(());
    }
    let asked = std::time::Instant::now();
    let _folder = loop {
        match Folder::try_hold(spec) {
            Some(folder) => break folder,
            None if asked.elapsed() > Duration::from_secs(5) => {
                return Err(format!(
                    "{} is still being downloaded; try again in a moment",
                    spec.name
                ));
            }
            None => std::thread::sleep(Duration::from_millis(100)),
        }
    };
    for file in spec.files() {
        let path = dir.join(file.dest);
        match std::fs::remove_file(&path) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(format!("could not remove {}: {e}", path.display())),
        }
    }
    std::fs::remove_dir_all(&dir).map_err(|e| format!("could not remove {}: {e}", dir.display()))
}

#[derive(Debug)]
enum Outcome {
    Cancelled,
    Failed(String),
}

/// [`run_download`], once no other program is fetching the same model; when one
/// was, there may be nothing left to do.
async fn download_alone(spec: &'static ModelSpec, dl: Arc<Download>) -> Result<(), Outcome> {
    let _folder = loop {
        if dl.cancelled.load(Ordering::SeqCst) {
            return Err(Outcome::Cancelled);
        }
        match Folder::try_hold(spec) {
            Some(folder) => break folder,
            None => tokio::time::sleep(Duration::from_millis(500)).await,
        }
    };
    if is_installed(spec) {
        return Ok(());
    }
    run_download(spec, dl).await
}

async fn run_download(spec: &'static ModelSpec, dl: Arc<Download>) -> Result<(), Outcome> {
    let dir = spec.dir();
    std::fs::create_dir_all(&dir)
        .map_err(|e| Outcome::Failed(format!("could not create {}: {e}", dir.display())))?;

    let mut installed_files: Vec<(String, u64)> = Vec::new();
    let mut base_offset = 0u64;
    for source in spec_sources(spec) {
        if dl.cancelled.load(Ordering::SeqCst) {
            return Err(Outcome::Cancelled);
        }
        match source {
            Source::File { url, file } => {
                let dest = dir.join(file.dest);
                let partial = dir.join(format!("{}.partial", file.dest));
                stream_download(url, &partial, file.bytes, file.sha256, &dl, base_offset).await?;
                std::fs::rename(&partial, &dest)
                    .map_err(|e| Outcome::Failed(format!("could not finish {}: {e}", file.dest)))?;
                installed_files.push((file.dest.to_string(), file.bytes));
                base_offset += file.bytes;
            }
            Source::Gzip { url, sha256, bytes, file } => {
                let gzipped = dir.join(format!("{}.gz.partial", file.dest));
                stream_download(url, &gzipped, *bytes, sha256, &dl, base_offset).await?;
                base_offset += bytes;
                // As with an archive below: the download is not wanted once
                // unpacking it has ended, however it ended.
                let unpacked = unpack(&gzipped, &dir, *file).await;
                let _ = std::fs::remove_file(&gzipped);
                unpacked?;
                installed_files.push((file.dest.to_string(), file.bytes));
            }
            Source::Archive { url, sha256, bytes, members } => {
                let archive_partial = dir.join(".partial-archive");
                stream_download(url, &archive_partial, *bytes, sha256, &dl, base_offset).await?;
                base_offset += bytes;
                // Whatever `extract_members` answers, the archive itself is
                // no longer wanted -- including on `Cancelled` or `Failed`,
                // when it would otherwise sit in the model's directory as
                // an orphaned partial output, up to hundreds of megabytes,
                // until the next successful install overwrites it.
                let extracted = extract_members(&archive_partial, &dir, members, dl.clone()).await;
                let _ = std::fs::remove_file(&archive_partial);
                extracted?;
                for (_, file) in *members {
                    installed_files.push((file.dest.to_string(), file.bytes));
                }
            }
        }
    }

    finalize_install(&dir, &dl, installed_files)
}

/// Commit the install: write the marker recording every file this model now
/// has, so future calls skip straight to [`is_installed`]'s cheap `stat`.
/// Checked here, not only at the top of each source's pass through
/// [`run_download`]'s own loop, because a cancel can land after every byte
/// has already arrived and every checksum has already passed -- the last
/// gap left once [`extract_members`] started checking between members too.
/// Without this, that race would silently finish installing a model the
/// person had just told this module to stop fetching.
fn finalize_install(
    dir: &Path,
    dl: &Download,
    installed_files: Vec<(String, u64)>,
) -> Result<(), Outcome> {
    if dl.cancelled.load(Ordering::SeqCst) {
        return Err(Outcome::Cancelled);
    }
    let marker = Marker { files: installed_files };
    let text = serde_json::to_string(&marker)
        .map_err(|e| Outcome::Failed(format!("could not record the install: {e}")))?;
    std::fs::write(marker_path(dir), text)
        .map_err(|e| Outcome::Failed(format!("could not record the install: {e}")))?;
    Ok(())
}

fn spec_sources(spec: &'static ModelSpec) -> &'static [Source] {
    spec.sources
}

/// Longest a model download may go without receiving a byte. Not a limit
/// on the whole download: a decision model is several gigabytes, and on a
/// slow link that is still a download somebody asked for, not one that
/// should be timed out from under them the way an ordinary fetch in
/// `crate::http` is. A server that has stopped sending is caught by this
/// instead.
const STALL_TIMEOUT: Duration = Duration::from_secs(2 * 60);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);

/// This module's own client, separate from [`crate::http::client`]. That one
/// exists for calendar subscriptions, search and remote images -- all small,
/// all expected back in seconds -- and its doc is explicit that a second
/// caller's own caution belongs beside that caller, not folded into the
/// shared settings. A model archive is hundreds of megabytes and a download
/// somebody asked for once; the shared client's thirty-second timeout would
/// abort it long before it could finish.
fn download_client() -> Result<&'static reqwest::Client, String> {
    static CLIENT: OnceLock<Result<reqwest::Client, String>> = OnceLock::new();
    CLIENT
        .get_or_init(|| {
            reqwest::Client::builder()
                .connect_timeout(CONNECT_TIMEOUT)
                .read_timeout(STALL_TIMEOUT)
                .user_agent(crate::http::USER_AGENT)
                .build()
                .map_err(|e| e.to_string())
        })
        .as_ref()
        .map_err(|e| format!("could not start the downloader: {e}"))
}

/// Stream `url` to `dest` (a `.partial` path the caller renames into place),
/// checking the byte count and the SHA-256 as they arrive. `base_offset` is
/// how much of `dl.total` earlier sources in the same model already account
/// for, so progress is cumulative across a multi-source model like the
/// speech kit rather than resetting at each file.
async fn stream_download(
    url: &str,
    dest: &Path,
    expected_bytes: u64,
    expected_sha256: &str,
    dl: &Download,
    base_offset: u64,
) -> Result<(), Outcome> {
    let client = download_client().map_err(Outcome::Failed)?;
    let response = client.get(url).send().await.map_err(|e| {
        Outcome::Failed(format!("download failed: {}", crate::http::strip_url(&e.to_string())))
    })?;
    if !response.status().is_success() {
        return Err(Outcome::Failed(format!(
            "download failed: the server answered {}",
            response.status()
        )));
    }

    let mut response = response;
    let mut file = tokio::fs::File::create(dest)
        .await
        .map_err(|e| Outcome::Failed(format!("could not write {}: {e}", dest.display())))?;
    let mut hasher = Sha256::new();
    let mut got: u64 = 0;

    loop {
        if dl.cancelled.load(Ordering::SeqCst) {
            drop(file);
            let _ = tokio::fs::remove_file(dest).await;
            return Err(Outcome::Cancelled);
        }
        let chunk = response.chunk().await.map_err(|e| {
            Outcome::Failed(format!("download failed: {}", crate::http::strip_url(&e.to_string())))
        })?;
        let Some(chunk) = chunk else { break };
        got += chunk.len() as u64;
        if got > expected_bytes {
            drop(file);
            let _ = tokio::fs::remove_file(dest).await;
            return Err(Outcome::Failed(
                "download failed: the server sent more than expected".into(),
            ));
        }
        hasher.update(&chunk);
        file.write_all(&chunk)
            .await
            .map_err(|e| Outcome::Failed(format!("could not write {}: {e}", dest.display())))?;
        dl.done.store(base_offset + got, Ordering::SeqCst);
    }
    file.flush()
        .await
        .map_err(|e| Outcome::Failed(format!("could not write {}: {e}", dest.display())))?;
    drop(file);

    if got != expected_bytes {
        let _ = tokio::fs::remove_file(dest).await;
        return Err(Outcome::Failed(format!(
            "download failed: expected {expected_bytes} bytes, got {got}"
        )));
    }
    let digest = jatayu_core::hex::encode(&hasher.finalize());
    if !digest.eq_ignore_ascii_case(expected_sha256) {
        let _ = tokio::fs::remove_file(dest).await;
        return Err(Outcome::Failed("download failed: the checksum did not match".into()));
    }
    Ok(())
}

/// Extract `members` from the `.tar.bz2` at `archive`, each checked against
/// its own SHA-256, into `dir`. Off the async runtime: decompressing and
/// copying half a gigabyte is real CPU and disk work, not something to run
/// on a thread also driving other downloads' network reads.
///
/// # Path safety
///
/// This never writes to a path the archive names. Every entry's *own* path
/// is only ever compared for equality against the fixed strings in
/// `members` -- decided by this module, not by whoever built the archive --
/// and the file it becomes is `dir.join(file.dest)`, `dest` likewise fixed
/// in this module's own catalogue. An entry whose path is absolute, or
/// carries a `..` component, is skipped like any other entry this call was
/// not asked for; it is never joined onto `dir` or opened for writing.
///
/// # Cancellation
///
/// `dl` is checked between every entry the tar reader hands back --
/// including the ones this call skips -- so a cancel lands within one
/// member's worth of latency rather than waiting for the whole archive
/// (the biggest of these, `whisperTurbo`'s encoder, is 674 MB on its own).
/// Because the check runs *before* a member's own `.partial` file is
/// created, a cancel never has to clean one up: extraction has either not
/// started writing the next member yet, or it already finished the one it
/// was on -- there is no half-written file in between for it to leave.
async fn extract_members(
    archive: &Path,
    dir: &Path,
    members: &'static [(&'static str, ModelFile)],
    dl: Arc<Download>,
) -> Result<(), Outcome> {
    let archive = archive.to_path_buf();
    let dir = dir.to_path_buf();
    tokio::task::spawn_blocking(move || extract_members_blocking(&archive, &dir, members, &dl))
        .await
        .map_err(|e| Outcome::Failed(format!("extraction failed: {e}")))?
}

/// Unpack the gzipped download at `gzipped` into `dir` as `file`, checked
/// against its own SHA-256. Off the async runtime, as [`extract_members`] is.
async fn unpack(gzipped: &Path, dir: &Path, file: ModelFile) -> Result<(), Outcome> {
    let gzipped = gzipped.to_path_buf();
    let dir = dir.to_path_buf();
    tokio::task::spawn_blocking(move || unpack_blocking(&gzipped, &dir, &file))
        .await
        .map_err(|e| Outcome::Failed(format!("unpacking failed: {e}")))?
}

fn unpack_blocking(gzipped: &Path, dir: &Path, file: &ModelFile) -> Result<(), Outcome> {
    let from = std::fs::File::open(gzipped)
        .map_err(|e| Outcome::Failed(format!("could not open {}: {e}", gzipped.display())))?;
    write_checked(&mut flate2::read::MultiGzDecoder::new(from), dir, file)
}

/// Write what `from` yields into `dir` as `file`: under another name until
/// its SHA-256 has been checked, so that a file that did not arrive as
/// published is never left where a finished one is expected.
fn write_checked(
    from: &mut impl std::io::Read,
    dir: &Path,
    file: &ModelFile,
) -> Result<(), Outcome> {
    let partial = dir.join(format!("{}.partial", file.dest));
    let mut out = std::fs::File::create(&partial)
        .map_err(|e| Outcome::Failed(format!("could not write {}: {e}", file.dest)))?;
    let mut hasher = Sha256::new();
    std::io::copy(from, &mut HashingWriter { inner: &mut out, hasher: &mut hasher })
        .map_err(|e| Outcome::Failed(format!("could not extract {}: {e}", file.dest)))?;
    drop(out);

    let digest = jatayu_core::hex::encode(&hasher.finalize());
    if !digest.eq_ignore_ascii_case(file.sha256) {
        let _ = std::fs::remove_file(&partial);
        return Err(Outcome::Failed(format!(
            "{}: the checksum did not match after extraction",
            file.dest
        )));
    }
    std::fs::rename(&partial, dir.join(file.dest))
        .map_err(|e| Outcome::Failed(format!("could not finish {}: {e}", file.dest)))
}

/// Whether an archive entry's own path is safe to even consider: relative,
/// and with no `..` component. Checked independently of, and before, the
/// exact-match lookup against `members` -- see [`extract_members_blocking`]'s
/// doc on why a malicious entry cannot escape `dir` even without this check,
/// and why this one exists anyway.
fn is_safe_member_path(path: &Path) -> bool {
    !path.is_absolute() && !path.components().any(|c| matches!(c, std::path::Component::ParentDir))
}

fn extract_members_blocking(
    archive: &Path,
    dir: &Path,
    members: &'static [(&'static str, ModelFile)],
    dl: &Download,
) -> Result<(), Outcome> {
    let file = std::fs::File::open(archive)
        .map_err(|e| Outcome::Failed(format!("could not open {}: {e}", archive.display())))?;
    let mut tar = tar::Archive::new(bzip2::read::BzDecoder::new(file));
    let entries =
        tar.entries().map_err(|e| Outcome::Failed(format!("could not read the archive: {e}")))?;

    let mut remaining: std::collections::HashSet<&str> =
        members.iter().map(|(path, _)| *path).collect();
    for entry in entries {
        if dl.cancelled.load(Ordering::SeqCst) {
            return Err(Outcome::Cancelled);
        }
        let mut entry =
            entry.map_err(|e| Outcome::Failed(format!("could not read the archive: {e}")))?;
        let Ok(path) = entry.path() else { continue };
        // Skip anything that is not a plain relative path -- see this
        // function's doc. Nothing below ever uses `path` to name a file on
        // disk; this is a second, independent reason a malicious entry
        // could not escape `dir`, not the only one.
        if !is_safe_member_path(&path) {
            continue;
        }
        let Some(path_str) = path.to_str() else { continue };
        let Some((_, model_file)) =
            members.iter().find(|(member_path, _)| *member_path == path_str)
        else {
            continue;
        };
        remaining.remove(path_str);
        write_checked(&mut entry, dir, model_file)?;
    }

    if !remaining.is_empty() {
        return Err(Outcome::Failed(format!("the archive did not contain: {remaining:?}")));
    }
    Ok(())
}

/// Forwards every write to `inner` and folds the same bytes into `hasher`,
/// so extracting a member and hashing it is one pass rather than two.
struct HashingWriter<'a, W> {
    inner: W,
    hasher: &'a mut Sha256,
}

impl<W: std::io::Write> std::io::Write for HashingWriter<'_, W> {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        let n = self.inner.write(buf)?;
        self.hasher.update(&buf[..n]);
        Ok(n)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.inner.flush()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::local::files::ModelKind;

    /// The bug `register_download` exists to close: `start_download` used to
    /// check "is one already running?" under one lock acquisition and
    /// insert the fresh `Download` under a second, separate one. Two
    /// threads racing that gap could both see nothing running and both
    /// register their own `Download` for the same model id, so two
    /// downloads of it would run at once. Many real threads, lined up on a
    /// `Barrier` so they all call in at effectively the same instant, is
    /// what actually exercises that interleaving -- a sequential "call it
    /// twice" test would pass whether or not the race was closed, since
    /// there would be no genuine concurrency for it to catch.
    ///
    /// Run across several distinct ids, each with its own set of threads,
    /// since one round passing is not proof the race is closed -- only that
    /// this particular scheduling happened not to hit it.
    #[test]
    fn register_download_lets_only_one_caller_through_per_id_under_real_contention() {
        const THREADS: usize = 16;
        for round in 0..20 {
            let id: &'static str =
                Box::leak(format!("__test_race_model_{round}__").into_boxed_str());
            let barrier = Arc::new(std::sync::Barrier::new(THREADS));
            let handles: Vec<_> = (0..THREADS)
                .map(|_| {
                    let barrier = barrier.clone();
                    std::thread::spawn(move || {
                        barrier.wait();
                        register_download(id, 100).is_some()
                    })
                })
                .collect();
            let winners = handles.into_iter().map(|h| h.join().unwrap()).filter(|&won| won).count();
            assert_eq!(winners, 1, "round {round}: exactly one caller should have registered {id}");
        }
    }

    /// Two programs pointed at the same models: the file is locked by the handle, so
    /// two handles in one process stand for two programs.
    #[test]
    fn one_program_at_a_time_changes_a_models_folder() {
        let models = tempfile::tempdir().unwrap();
        let hold = |id| Folder::try_hold_in(models.path(), id);
        let held = hold("turnDetector").expect("nobody has it");
        assert!(hold("turnDetector").is_none());
        assert!(hold("noiseFilter").is_some());
        drop(held);
        assert!(hold("turnDetector").is_some());
    }

    #[test]
    fn the_marker_round_trips_through_a_real_directory() {
        let dir = tempfile::tempdir().unwrap();
        let spec = ModelSpec {
            id: "test-model",
            kind: ModelKind::Speech,
            name: "Test",
            description: "",
            languages: "",
            // A placeholder hash: this test never extracts or verifies
            // anything against it, only round-trips the marker's record of
            // which files, and what size, this spec expects.
            sources: &[Source::File {
                url: "https://example.invalid/one.bin",
                file: ModelFile { dest: "one.bin", sha256: "0", bytes: 3 },
            }],
        };
        // Not installed: no marker, and no file either.
        assert!(!is_installed_at(&spec, dir.path()));

        std::fs::write(dir.path().join("one.bin"), b"abc").unwrap();
        // The file exists, but there is still no marker -- an unverified
        // file on disk is not "installed".
        assert!(!is_installed_at(&spec, dir.path()));

        let marker = Marker { files: vec![("one.bin".to_string(), 3)] };
        std::fs::write(marker_path(dir.path()), serde_json::to_string(&marker).unwrap()).unwrap();
        assert!(is_installed_at(&spec, dir.path()));

        // The marker says 3 bytes; a truncated file is not installed even
        // though the marker is still sitting there claiming it is.
        std::fs::write(dir.path().join("one.bin"), b"ab").unwrap();
        assert!(!is_installed_at(&spec, dir.path()));
    }

    /// [`is_installed`] against an arbitrary directory rather than
    /// `spec.dir()` (which is always under the real [`models_dir`]), so
    /// tests do not have to share a process-wide environment variable to
    /// redirect it.
    fn is_installed_at(spec: &ModelSpec, dir: &Path) -> bool {
        installed_in(spec, dir)
    }

    #[test]
    fn a_copy_of_a_file_since_republished_is_still_installed() {
        let dir = tempfile::tempdir().unwrap();
        let spec = ModelSpec {
            id: "speechKit",
            kind: ModelKind::Speech,
            name: "Test",
            description: "",
            languages: "",
            sources: &[Source::File {
                url: "https://example.invalid/speaker-embedding.onnx",
                file: ModelFile { dest: "speaker-embedding.onnx", sha256: "0", bytes: 26_485_264 },
            }],
        };
        let old = 26_485_263u64;
        let file = std::fs::File::create(dir.path().join("speaker-embedding.onnx")).unwrap();
        file.set_len(old).unwrap();
        let marker = Marker { files: vec![("speaker-embedding.onnx".to_string(), old)] };
        std::fs::write(marker_path(dir.path()), serde_json::to_string(&marker).unwrap()).unwrap();
        assert!(is_installed_at(&spec, dir.path()), "the copy published before still counts");

        // Any other size is still not installed, whatever the marker says.
        file.set_len(old - 1).unwrap();
        assert!(!is_installed_at(&spec, dir.path()));
        let marker = Marker { files: vec![("speaker-embedding.onnx".to_string(), old - 1)] };
        std::fs::write(marker_path(dir.path()), serde_json::to_string(&marker).unwrap()).unwrap();
        assert!(!is_installed_at(&spec, dir.path()));

        // Nor is the old size another model's file of the same name.
        file.set_len(old).unwrap();
        let marker = Marker { files: vec![("speaker-embedding.onnx".to_string(), old)] };
        std::fs::write(marker_path(dir.path()), serde_json::to_string(&marker).unwrap()).unwrap();
        let other = ModelSpec { id: "otherKit", ..spec };
        assert!(!is_installed_at(&other, dir.path()));
    }

    /// Parakeet as downloaded before sherpa-onnx re-published its archive
    /// (Nov 2026), marker and all, as it sits on computers that fetched it
    /// then: still installed.
    #[test]
    fn parakeet_downloaded_before_its_archive_was_republished_is_still_installed() {
        let dir = tempfile::tempdir().unwrap();
        let spec = spec("parakeetV3").unwrap();
        let before = [
            ("encoder.int8.onnx", 652_184_281u64),
            ("decoder.int8.onnx", 11_845_275),
            ("joiner.int8.onnx", 6_355_277),
            ("tokens.txt", 93_939),
        ];
        for (dest, bytes) in before {
            std::fs::File::create(dir.path().join(dest)).unwrap().set_len(bytes).unwrap();
        }
        let files = before.iter().map(|(d, b)| (d.to_string(), *b)).collect();
        std::fs::write(marker_path(dir.path()), serde_json::to_string(&Marker { files }).unwrap())
            .unwrap();
        assert!(is_installed_at(spec, dir.path()));
    }

    #[test]
    fn every_earlier_release_names_a_file_of_a_model_at_another_size() {
        for &(id, dest, bytes) in EARLIER_RELEASES {
            let spec = spec(id).unwrap_or_else(|| panic!("{id} is not in the catalogue"));
            let file = spec.files().into_iter().find(|f| f.dest == dest);
            let file = file.unwrap_or_else(|| panic!("{id} has no file {dest}"));
            assert_ne!(file.bytes, bytes, "{id}/{dest}: the earlier size is the current one");
        }
    }

    /// A [`Download`] in the shape [`extract_members_blocking`] and
    /// [`finalize_install`] expect: not cancelled, with whatever `total` the
    /// test cares about (usually nothing, since these tests check
    /// cancellation, not progress).
    fn fresh_download() -> Download {
        Download {
            total: 0,
            done: AtomicU64::new(0),
            cancelled: AtomicBool::new(false),
            running: AtomicBool::new(true),
            error: Mutex::new(None),
        }
    }

    #[test]
    fn extraction_ignores_members_this_module_did_not_ask_for() {
        let members: &'static [(&'static str, ModelFile)] = leak_members(&[(
            "inner/wanted.bin",
            ModelFile { dest: "wanted.bin", sha256: sha256_hex(b"hello"), bytes: 5 },
        )]);

        let dir = tempfile::tempdir().unwrap();
        let archive_path = dir.path().join("archive.tar.bz2");
        write_test_archive(
            &archive_path,
            &[
                ("inner/wanted.bin", b"hello".as_slice()),
                // Not in `members`: must be skipped, not written anywhere.
                // (A `..`-carrying entry is exercised separately, in
                // `is_safe_member_path_refuses_traversal`: the `tar` crate's
                // own writer refuses to build an archive containing one at
                // all, which is a second, independent reason such an entry
                // could not reach this function's caller in practice.)
                ("inner/unwanted.bin", b"nope!".as_slice()),
            ],
        );

        extract_members_blocking(&archive_path, dir.path(), members, &fresh_download()).unwrap();

        assert_eq!(std::fs::read(dir.path().join("wanted.bin")).unwrap(), b"hello");
        assert!(!dir.path().join("unwanted.bin").exists());
        // Nothing escaped `dir`, and nothing but the one wanted file (and
        // the archive itself) landed inside it.
        let names: std::collections::HashSet<_> =
            std::fs::read_dir(dir.path()).unwrap().map(|e| e.unwrap().file_name()).collect();
        assert_eq!(
            names,
            std::collections::HashSet::from([
                std::ffi::OsString::from("wanted.bin"),
                std::ffi::OsString::from("archive.tar.bz2"),
            ])
        );
    }

    #[test]
    fn extraction_fails_when_a_wanted_member_never_arrives() {
        // A placeholder hash: this test expects extraction to fail before
        // any checksum is even checked, because the member never arrives.
        let members: &'static [(&'static str, ModelFile)] =
            &[("inner/missing.bin", ModelFile { dest: "missing.bin", sha256: "0", bytes: 1 })];
        let dir = tempfile::tempdir().unwrap();
        let archive_path = dir.path().join("archive.tar.bz2");
        write_test_archive(&archive_path, &[("inner/something-else.bin", b"x".as_slice())]);

        let err = extract_members_blocking(&archive_path, dir.path(), members, &fresh_download())
            .unwrap_err();
        assert!(matches!(err, Outcome::Failed(_)));
    }

    #[test]
    fn extraction_fails_when_a_members_checksum_is_wrong() {
        let members: &'static [(&'static str, ModelFile)] = leak_members(&[(
            "inner/wanted.bin",
            ModelFile { dest: "wanted.bin", sha256: sha256_hex(b"not what arrives"), bytes: 5 },
        )]);
        let dir = tempfile::tempdir().unwrap();
        let archive_path = dir.path().join("archive.tar.bz2");
        write_test_archive(&archive_path, &[("inner/wanted.bin", b"hello".as_slice())]);

        let err = extract_members_blocking(&archive_path, dir.path(), members, &fresh_download())
            .unwrap_err();
        assert!(matches!(err, Outcome::Failed(_)));
        assert!(!dir.path().join("wanted.bin").exists());
    }

    /// The bug this exists to catch: without a cancellation check inside
    /// `extract_members_blocking`'s own loop, a cancel set before extraction
    /// starts would still be ignored until the *whole* archive had been
    /// pulled apart -- for a real model, up to a further 674 MB of work
    /// after the person asked this to stop. Setting `cancelled` before
    /// calling in proves the check is live, not merely present in
    /// `run_download`'s outer, once-per-source loop.
    #[test]
    fn extraction_stops_between_members_once_cancelled() {
        let members: &'static [(&'static str, ModelFile)] = leak_members(&[
            (
                "inner/first.bin",
                ModelFile { dest: "first.bin", sha256: sha256_hex(b"one"), bytes: 3 },
            ),
            (
                "inner/second.bin",
                ModelFile { dest: "second.bin", sha256: sha256_hex(b"two"), bytes: 3 },
            ),
        ]);
        let dir = tempfile::tempdir().unwrap();
        let archive_path = dir.path().join("archive.tar.bz2");
        write_test_archive(
            &archive_path,
            &[("inner/first.bin", b"one".as_slice()), ("inner/second.bin", b"two".as_slice())],
        );

        let dl = fresh_download();
        dl.cancelled.store(true, Ordering::SeqCst);
        let err = extract_members_blocking(&archive_path, dir.path(), members, &dl).unwrap_err();

        assert!(matches!(err, Outcome::Cancelled));
        assert!(!dir.path().join("first.bin").exists(), "nothing should have been extracted");
        assert!(!dir.path().join("second.bin").exists());
    }

    #[test]
    fn a_gzipped_file_is_unpacked_and_checked_against_its_own_hash() {
        let dir = tempfile::tempdir().unwrap();
        let gzipped = dir.path().join("model.gz");
        let mut encoder = flate2::write::GzEncoder::new(
            std::fs::File::create(&gzipped).unwrap(),
            flate2::Compression::fast(),
        );
        std::io::Write::write_all(&mut encoder, b"hello").unwrap();
        encoder.finish().unwrap();

        let wrong = ModelFile { dest: "model.bin", sha256: sha256_hex(b"other"), bytes: 5 };
        let err = unpack_blocking(&gzipped, dir.path(), &wrong).unwrap_err();
        assert!(matches!(err, Outcome::Failed(_)));
        assert!(!dir.path().join("model.bin").exists());
        assert!(!dir.path().join("model.bin.partial").exists());

        let right = ModelFile { dest: "model.bin", sha256: sha256_hex(b"hello"), bytes: 5 };
        unpack_blocking(&gzipped, dir.path(), &right).unwrap();
        assert_eq!(std::fs::read(dir.path().join("model.bin")).unwrap(), b"hello");
    }

    #[test]
    fn finalize_install_refuses_to_write_the_marker_once_cancelled() {
        let dir = tempfile::tempdir().unwrap();
        let dl = fresh_download();
        dl.cancelled.store(true, Ordering::SeqCst);

        let err = finalize_install(dir.path(), &dl, vec![("one.bin".to_string(), 3)]).unwrap_err();

        assert!(matches!(err, Outcome::Cancelled));
        assert!(!marker_path(dir.path()).exists(), "a cancelled install must not look installed");
    }

    #[test]
    fn finalize_install_writes_the_marker_when_not_cancelled() {
        let dir = tempfile::tempdir().unwrap();
        let dl = fresh_download();

        finalize_install(dir.path(), &dl, vec![("one.bin".to_string(), 3)]).unwrap();

        assert!(marker_path(dir.path()).exists());
    }

    /// Leaked rather than owned: [`ModelFile::sha256`] is `&'static str`,
    /// which a real [`ModelSpec`] gets for free from being a `const`, and a
    /// test-only one has to fake by leaking -- fine for a test process.
    fn sha256_hex(bytes: &[u8]) -> &'static str {
        Box::leak(jatayu_core::hex::encode(&Sha256::digest(bytes)).into_boxed_str())
    }

    /// Leaked the same way: `members` is `&'static [(&'static str,
    /// ModelFile)]`, and an array literal built from a non-const call (like
    /// [`sha256_hex`]) is not `'static` promotable, unlike one built purely
    /// from literals.
    fn leak_members(members: &[(&'static str, ModelFile)]) -> &'static [(&'static str, ModelFile)] {
        Box::leak(members.to_vec().into_boxed_slice())
    }

    fn write_test_archive(path: &Path, entries: &[(&str, &[u8])]) {
        let file = std::fs::File::create(path).unwrap();
        let encoder = bzip2::write::BzEncoder::new(file, bzip2::Compression::fast());
        let mut builder = tar::Builder::new(encoder);
        for (name, data) in entries {
            let mut header = tar::Header::new_gnu();
            header.set_size(data.len() as u64);
            header.set_mode(0o644);
            header.set_cksum();
            builder.append_data(&mut header, name, *data).unwrap();
        }
        builder.into_inner().unwrap().finish().unwrap();
    }

    #[test]
    fn is_safe_member_path_refuses_traversal_and_absolute_paths() {
        assert!(is_safe_member_path(Path::new("inner/wanted.bin")));
        assert!(is_safe_member_path(Path::new("wanted.bin")));
        assert!(!is_safe_member_path(Path::new("../../etc/passwd")));
        assert!(!is_safe_member_path(Path::new("inner/../../etc/passwd")));
        assert!(!is_safe_member_path(Path::new("/etc/passwd")));
    }

    #[test]
    fn to_hex_matches_a_known_vector() {
        // SHA-256("") -- the standard empty-string test vector.
        assert_eq!(
            jatayu_core::hex::encode(&Sha256::digest(b"")),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
    }
}
