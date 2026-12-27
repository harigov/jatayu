//! A folder the person picked through the system, as a backup destination:
//! Android's document tree (Google Drive, the phone's own storage, a USB
//! stick). The backup's [`crate::backup::target`] reaches it through
//! [`FolderAccess`], which the phone shell hands in at start; no other host
//! has one, and `Destination::PhoneFolder` is refused where there is none.
//!
//! `uri` is the tree the person picked (`content://…`), as the destination
//! stores it. The backup writes one file a name, never a `/`
//! (`chunks%2F3f%2F3f9a…`). A `name` with `/` in it is a path through folders
//! a computer made (`chunks/3f/3f9a…`), only ever got or listed, and a folder
//! missing on the way down is a missing object.

use std::sync::{Arc, RwLock};

use bytes::Bytes;
use futures::future::BoxFuture;

/// Why a folder operation failed, in the backup's terms (see
/// `backup::target::TargetErrorKind`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FolderError {
    /// The permission to the folder is gone: it was revoked, or the folder
    /// was deleted. The person has to choose it again.
    Denied(String),
    /// The provider behind the folder could not be reached (Google Drive,
    /// offline).
    Unreachable(String),
    Other(String),
}

impl std::fmt::Display for FolderError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Denied(m) | Self::Unreachable(m) | Self::Other(m) => f.write_str(m),
        }
    }
}

/// A file in a folder: its name, and its length where the folder says.
pub type Listed = (String, Option<u64>);

/// Four verbs on named files under a picked folder. See the module doc.
pub trait FolderAccess: Send + Sync + 'static {
    /// Write `body` as `name`, replacing what was there.
    fn put(
        &self,
        uri: String,
        name: String,
        body: Bytes,
    ) -> BoxFuture<'static, Result<(), FolderError>>;
    /// `name`'s bytes, or `None` when there is no such file.
    fn get(
        &self,
        uri: String,
        name: String,
    ) -> BoxFuture<'static, Result<Option<Bytes>, FolderError>>;
    /// The name of every file in the folder that starts with `prefix`
    /// (empty for all of them), in no particular order, each with its length
    /// where the folder says. A `prefix` with no `/` is matched as plain text
    /// against the files at the top; one with a `/` is looked for in the
    /// folders it names and below, and the names come back as paths. A folder
    /// that could not be read whole is an error, never a shorter list.
    fn list(
        &self,
        uri: String,
        prefix: String,
    ) -> BoxFuture<'static, Result<Vec<Listed>, FolderError>>;
    /// Remove `name`; removing one that is not there is not an error.
    fn delete(&self, uri: String, name: String) -> BoxFuture<'static, Result<(), FolderError>>;
}

static FOLDERS: RwLock<Option<Arc<dyn FolderAccess>>> = RwLock::new(None);

/// Hand in the host's folders. The phone shell's `setup`, on Android.
pub fn set_folder_access(access: Arc<dyn FolderAccess>) {
    *FOLDERS.write().unwrap_or_else(|e| e.into_inner()) = Some(access);
}

/// The host's folders, if it has any.
pub fn folder_access() -> Option<Arc<dyn FolderAccess>> {
    FOLDERS.read().unwrap_or_else(|e| e.into_inner()).clone()
}
