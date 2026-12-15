//! Changing what a file holds, from bytes in memory: what the assistant does
//! when it changes a document it made, or one it was asked to change.
//!
//! Two calls, used together. [`Vault::keep_earlier_version`] puts what the
//! file held in the Files trash under a name that says so, where it can be
//! put back from for as long as the trash keeps anything. Then
//! [`Vault::replace_file_bytes`] puts the new bytes under the same file --
//! same id, caption, tags, albums and folder -- if the file still holds what
//! was read, so an edit the person made in the meantime is never written
//! over: they get [`Error::Conflict`] instead, and the call is made again
//! from the file as it is now.

use super::Vault;
use crate::error::{Error, Result};
use crate::files::{FileEntry, ImportOptions, disk};
use crate::id::FileId;

impl Vault {
    /// Put `bytes` under file `id` in place of what it holds, if it holds
    /// what `base_hash` names -- see [`Vault::replace_file`], which this
    /// stages an upload for. A plain file is compared as it is on disk then,
    /// so a save made in another program since it was read is not written
    /// over, whether or not the catalog has seen it yet. The upload is let go
    /// of whatever happens.
    pub fn replace_file_bytes(
        &self,
        id: FileId,
        bytes: &[u8],
        base_hash: &str,
    ) -> Result<FileEntry> {
        self.writable()?;
        let entry = self.file(id)?;
        let opts = ImportOptions {
            dir: entry.dir().map(str::to_string),
            name: None,
            origin: entry.origin,
            encrypted: Some(entry.is_sealed()),
        };
        let ticket = self.begin_upload(&entry.name, bytes.len() as u64, &opts)?;
        let replaced = self
            .upload_chunk(&ticket.upload, 0, bytes)
            .and_then(|_| self.replace_file_against(id, &ticket.upload, base_hash, true));
        if replaced.is_err() {
            let _ = self.cancel_upload(&ticket.upload);
        }
        replaced
    }

    /// Keep `bytes` -- what file `of` held before a change -- in the Files
    /// trash, as `<name> (before <date> <time>).<ext>` in the same folder (or
    /// sealed, for a sealed file), so the change can be undone by putting it
    /// back. Answers the trashed copy.
    pub fn keep_earlier_version(&self, of: &FileEntry, bytes: &[u8]) -> Result<FileEntry> {
        self.writable()?;
        let when = jiff::Timestamp::now().to_zoned(self.zone()).strftime("%Y-%m-%d %H.%M");
        let (stem, ext) = match of.name.rsplit_once('.') {
            Some((stem, ext)) if !stem.is_empty() => (stem, format!(".{ext}")),
            _ => (of.name.as_str(), String::new()),
        };
        // A name already near the longest a name may be gives up some of its
        // own length to make room for saying when.
        let said = format!(" (before {when})");
        let room = crate::files::MAX_NAME_LEN.saturating_sub(said.len() + ext.len());
        let name = format!("{}{said}{ext}", disk::truncate(stem, room));
        let opts = ImportOptions {
            dir: of.dir().map(str::to_string),
            name: Some(name.clone()),
            origin: of.origin,
            encrypted: Some(of.is_sealed()),
        };
        let kept = self.import_bytes(bytes, &name, &opts)?;
        let trashed = self.trash_files(&[kept.id])?;
        trashed.into_iter().next().ok_or_else(|| {
            Error::Invalid(format!("the earlier version of {} could not be kept", of.name))
        })
    }

    /// The hash to give [`Vault::replace_file_bytes`] for a file read as
    /// `bytes`: worked out from those bytes, the way the catalog works it
    /// out, and never taken from the catalog. A catalog that has not yet
    /// caught up with an edit made in the folder then disagrees, and the
    /// replace is refused as a conflict rather than writing over the edit.
    pub fn content_hash(&self, bytes: &[u8]) -> Result<String> {
        Ok(disk::hash_reader(bytes)?.1)
    }
}
