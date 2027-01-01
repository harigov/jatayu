//! A recording of this vault's, to be listened to: by the speech model it has
//! chosen, and as a file that can be read. The listening itself is
//! [`jatayu_models::speech::recording`].

use std::path::{Path, PathBuf};
use std::time::Duration;

use jatayu_core::Vault;
use jatayu_core::files::FileEntry;
use jatayu_core::id::FileId;
use jatayu_core::speech::TranscriberConfig;

#[cfg(test)]
pub(crate) use jatayu_models::speech::recording::{
    ATTEMPTS, Batch, Cutter, Turn, ask_with_retries,
};
pub(crate) use jatayu_models::speech::recording::{Hearing, Stretch, listen};

use super::transcribe::build_transcriber_for;
use crate::error::{CommandError, CommandResult, codes};

/// The speech model chosen in Settings → Models, which is refused in a
/// sentence when there is not one -- or when the one chosen cannot be used.
pub(crate) fn configured(vault: &Vault) -> CommandResult<Hearing> {
    let access = vault.speech_access().map_err(|e| match e {
        // A month's share used up has its own sentence, which is shown
        // as it is, and its own code.
        jatayu_core::Error::QuotaReached(_) => CommandError::from(e),
        e => CommandError::new(codes::INVALID, format!("This cannot be transcribed: {e}.")),
    })?;
    let language = access.config.language.clone();
    let label = match &access.config.transcriber {
        TranscriberConfig::Local { model } => model.as_str().to_string(),
        TranscriberConfig::OpenAi { model }
        | TranscriberConfig::Google { model }
        | TranscriberConfig::Compatible { model, .. } => model.clone(),
        TranscriberConfig::Builtin => access.config.transcriber.label(),
    };
    Ok(Hearing::new(build_transcriber_for(access)?, language, label))
}

/// A recording as a file on disk that can be read: its own, when it is
/// plain, and a decrypted copy of this task's own when it is sealed, which is
/// taken away again when this is dropped, however the listening ended.
///
/// Not [`Vault::open_file_copy`]: that is the copy "Open in another program"
/// hands out, one folder to a file, emptied when it is made again and
/// something a person may have open. This one is named for nothing but itself
/// and nobody else is told where it is, so ending it cannot take anything from
/// anybody.
pub(crate) struct PlainCopy {
    pub(crate) path: PathBuf,
    /// A copy made here, to be removed.
    pub(crate) scratch: bool,
}

/// How old a copy left in the scratch place must be before the next
/// transcription takes it for one a crash left: longer than any recording takes
/// to hear.
pub(crate) const STALE_SCRATCH: Duration = Duration::from_secs(12 * 60 * 60);

impl PlainCopy {
    pub(crate) fn of(vault: &Vault, entry: &FileEntry) -> CommandResult<Self> {
        if !entry.is_sealed() {
            return Ok(Self { path: vault.plain_path(entry.id)?, scratch: false });
        }
        let path = scratch_path(vault, &entry.name)?;
        vault.export_file(entry.id, &path)?;
        Ok(Self { path, scratch: true })
    }
}

/// A new name in the private scratch place, with the extension of `name`:
/// the decoder is told the format by it. Somebody else's name never gets
/// further than its last few letters and digits.
fn scratch_path(vault: &Vault, name: &str) -> CommandResult<PathBuf> {
    let dir = scratch_dir(vault);
    let mut builder = std::fs::DirBuilder::new();
    builder.recursive(true);
    // What a recording is called says what somebody listens to, and it is
    // sealed so that it is not left for others to read.
    jatayu_os::file::owner_only_dirs(&mut builder).create(&dir).map_err(|e| {
        CommandError::new(
            codes::IO,
            format!("Could not make room to listen to the recording: {e}."),
        )
    })?;
    clear_stale_scratch(&dir);
    let extension = Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .filter(|e| !e.is_empty() && e.len() <= 8 && e.chars().all(|c| c.is_ascii_alphanumeric()))
        .unwrap_or("audio");
    Ok(dir.join(format!("{}.{extension}", FileId::new())))
}

impl Drop for PlainCopy {
    fn drop(&mut self) {
        if self.scratch {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

/// The folder scratch is made in: the person's own scratch directory on a
/// server holding several people (memory-backed, wiped at lock), and where it
/// always was on a personal installation.
fn scratch_root(vault: &Vault) -> PathBuf {
    match vault.layout() {
        Some(layout) => layout.scratch,
        None => jatayu_core::files::disk::scratch_base(vault.path()),
    }
}

/// Where decrypted recordings are put to be listened to: outside the files
/// folder, which a sync tool may be carrying to every device.
pub(crate) fn scratch_dir(vault: &Vault) -> PathBuf {
    crate::scratch::own(&scratch_root(vault).join(crate::scratch::TRANSCRIPTS))
}

/// Remove what a crash left: copies nobody is reading any more. Only those
/// old enough that no listening of this run can be one.
pub(crate) fn clear_stale_scratch(dir: &Path) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let old = entry
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|at| at.elapsed().ok())
            .is_some_and(|age| age >= STALE_SCRATCH);
        if old {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}
