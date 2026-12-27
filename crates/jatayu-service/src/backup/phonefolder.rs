//! A folder the person picked on their phone, as a backup destination: an
//! Android document tree (Google Drive, a USB stick, the phone's own
//! storage). The phone shell hands in the means to reach it
//! ([`folder_access`]); this turns the backup's names into names the tree can
//! hold, and the tree's failures into the words a person needs to read.
//!
//! A document tree is flat as far as the backup is concerned: a name cannot
//! hold a `/`, and a folder cannot be listed by its path. So a name such as
//! `chunks/3f/3f9a…` is stored as one file, `chunks%2F3f%2F3f9a…`, and a
//! listing decodes the names it finds the same way.

use bytes::Bytes;

use super::target::{TargetError, TargetErrorKind, TargetResult};
use crate::host::folders::{FolderAccess, FolderError, folder_access};

/// A backup repository in the folder the person picked, at the tree `uri`.
pub struct PhoneFolderTarget {
    uri: String,
}

impl PhoneFolderTarget {
    pub fn new(uri: String) -> Self {
        Self { uri }
    }

    /// Store `body` as `name`, replacing anything there.
    pub async fn put(&self, name: &str, body: Bytes) -> TargetResult<()> {
        let access = reach()?;
        access.put(self.uri.clone(), encode(name), body).await.map_err(map_error)
    }

    /// The object stored as `name`, or `None` if there is none.
    pub async fn get(&self, name: &str) -> TargetResult<Option<Bytes>> {
        let access = reach()?;
        access.get(self.uri.clone(), encode(name)).await.map_err(map_error)
    }

    /// Every name that starts with `prefix`. The tree is asked for the
    /// encoded prefix, and the names it gives back are decoded and kept only
    /// when they start with the prefix the backup asked for.
    pub async fn list(&self, prefix: &str) -> TargetResult<Vec<String>> {
        Ok(self.list_sized(prefix).await?.into_iter().map(|(name, _)| name).collect())
    }

    /// [`PhoneFolderTarget::list`], with how long each file is where the
    /// folder's provider says.
    pub async fn list_sized(&self, prefix: &str) -> TargetResult<Vec<(String, Option<u64>)>> {
        let access = reach()?;
        let stored = access.list(self.uri.clone(), encode(prefix)).await.map_err(map_error)?;
        Ok(stored
            .iter()
            .filter_map(|(name, size)| Some((decode(name)?, *size)))
            .filter(|(name, _)| name.starts_with(prefix))
            .collect())
    }

    /// Delete `name`. One that is already gone is not an error.
    pub async fn delete(&self, name: &str) -> TargetResult<()> {
        let access = reach()?;
        access.delete(self.uri.clone(), encode(name)).await.map_err(map_error)
    }

    /// Nothing to make: the person chose the folder, so it is there.
    pub async fn create_root(&self) -> TargetResult<()> {
        Ok(())
    }
}

/// The phone's folders, or a refusal for a host that has none.
fn reach() -> TargetResult<std::sync::Arc<dyn FolderAccess>> {
    folder_access().ok_or_else(|| {
        TargetError::new(
            TargetErrorKind::Unreachable,
            "This device can’t write to a folder on the phone.",
        )
    })
}

/// A folder failure in the backup's terms. A revoked permission is the one
/// case the person can fix, so it is the one that says how.
fn map_error(error: FolderError) -> TargetError {
    match error {
        FolderError::Denied(_) => TargetError::new(
            TargetErrorKind::Denied,
            "Jatayu can no longer reach that folder. Choose the folder again in Settings \u{2192} Backup.",
        ),
        FolderError::Unreachable(message) => {
            TargetError::new(TargetErrorKind::Unreachable, message)
        }
        FolderError::Other(message) => TargetError::other(message),
    }
}

/// The name a backup's `name` is stored under. `%` is escaped first, so the
/// `%` that `/` becomes is not escaped again, and the result holds no `/`.
fn encode(name: &str) -> String {
    name.replace('%', "%25").replace('/', "%2F")
}

/// The backup's name for a stored name, or `None` when the stored name is not
/// one [`encode`] would make. Read once from left to right, so `%252F` comes
/// back as `%2F` and not as `/`.
fn decode(stored: &str) -> Option<String> {
    let mut out = String::with_capacity(stored.len());
    let mut rest = stored;
    while let Some(at) = rest.find('%') {
        out.push_str(&rest[..at]);
        let escape = &rest[at..];
        if let Some(after) = escape.strip_prefix("%25") {
            out.push('%');
            rest = after;
        } else {
            rest = escape.strip_prefix("%2F")?;
            out.push('/');
        }
    }
    out.push_str(rest);
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_round_trip_and_never_hold_a_slash() {
        for name in [
            "chunks/3f/3f9a",
            "snapshots/2026-11-14T030512Z.snapshot",
            "jatayu-backup.json",
            "100%",
            "%2F",
            "a%25/b",
            "",
        ] {
            let stored = encode(name);
            assert!(!stored.contains('/'), "{stored}");
            assert_eq!(decode(&stored).as_deref(), Some(name), "{name:?}");
        }
        assert_eq!(encode("chunks/ab"), "chunks%2Fab");
        assert_eq!(encode("%2F"), "%252F");
    }

    #[test]
    fn a_stored_name_this_encoding_would_not_make_is_skipped() {
        assert_eq!(decode("100%2"), None);
        assert_eq!(decode("chunks%20x"), None);
        assert_eq!(decode("plain"), Some("plain".to_string()));
    }
}
