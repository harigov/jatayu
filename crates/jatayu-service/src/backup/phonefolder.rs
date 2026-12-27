//! A folder the person picked on their phone, as a backup destination: an
//! Android document tree (Google Drive, a USB stick, the phone's own
//! storage). The phone shell hands in the means to reach it
//! ([`folder_access`]); this turns the backup's names into names the tree can
//! hold, and the tree's failures into the words a person needs to read.
//!
//! The phone does not make folders in the tree, so a name such as
//! `chunks/3f/3f9a…` is stored as one file, `chunks%2F3f%2F3f9a…`, and a
//! listing decodes the names it finds the same way. A repository a computer
//! made, in folders, is read as it is and never written to ([`super::flat`]).

use std::sync::Arc;

use bytes::Bytes;
use tokio::sync::OnceCell;

use super::flat::{Holds, flat_name, is_flat_object, plain_name, refused};
use super::target::{TargetError, TargetErrorKind, TargetResult};
use crate::host::folders::{FolderAccess, FolderError, folder_access};

/// A backup repository in the folder the person picked, at the tree `uri`.
pub struct PhoneFolderTarget {
    uri: String,
    /// The host's folders, asked for at each use when `None`.
    access: Option<Arc<dyn FolderAccess>>,
    /// What the folder held when this first looked.
    holds: OnceCell<Holds>,
}

impl PhoneFolderTarget {
    pub fn new(uri: String) -> Self {
        Self { uri, access: None, holds: OnceCell::new() }
    }

    /// Store `body` as `name`, replacing anything there.
    pub async fn put(&self, name: &str, body: Bytes) -> TargetResult<()> {
        self.may_write().await?;
        let access = self.reach()?;
        access.put(self.uri.clone(), flat_name(name), body).await.map_err(map_error)
    }

    /// The object stored as `name`, or `None` if there is none.
    pub async fn get(&self, name: &str) -> TargetResult<Option<Bytes>> {
        let stored = if self.in_folders().await? { name.to_string() } else { flat_name(name) };
        let access = self.reach()?;
        access.get(self.uri.clone(), stored).await.map_err(map_error)
    }

    /// Every name that starts with `prefix`.
    pub async fn list(&self, prefix: &str) -> TargetResult<Vec<String>> {
        Ok(self.list_sized(prefix).await?.into_iter().map(|(name, _)| name).collect())
    }

    /// [`PhoneFolderTarget::list`], with how long each file is where the
    /// folder's provider says. In a flat folder the tree is asked for the
    /// encoded prefix, and the names it gives back are decoded and kept only
    /// when they start with the prefix the backup asked for.
    pub async fn list_sized(&self, prefix: &str) -> TargetResult<Vec<(String, Option<u64>)>> {
        let mut found = if self.in_folders().await? {
            if prefix.contains('/') {
                self.stored(prefix).await?
            } else {
                // The files at the top, and what is in the two folders.
                let mut all = self.stored("").await?;
                all.extend(self.stored("chunks/").await?);
                all.extend(self.stored("snapshots/").await?);
                all
            }
        } else {
            self.stored(&flat_name(prefix))
                .await?
                .into_iter()
                .filter_map(|(name, size)| Some((plain_name(&name)?, size)))
                .collect()
        };
        found.retain(|(name, _)| name.starts_with(prefix));
        Ok(found)
    }

    /// Delete `name`. One that is already gone is not an error.
    pub async fn delete(&self, name: &str) -> TargetResult<()> {
        self.may_write().await?;
        let access = self.reach()?;
        access.delete(self.uri.clone(), flat_name(name)).await.map_err(map_error)
    }

    /// Nothing to make: the person chose the folder, so it is there.
    pub async fn create_root(&self) -> TargetResult<()> {
        Ok(())
    }

    /// The phone's folders, or a refusal for a host that has none.
    fn reach(&self) -> TargetResult<Arc<dyn FolderAccess>> {
        self.access.clone().or_else(folder_access).ok_or_else(|| {
            TargetError::new(
                TargetErrorKind::Unreachable,
                "This device can’t write to a folder on the phone.",
            )
        })
    }

    /// The tree's own names that start with `prefix`.
    async fn stored(&self, prefix: &str) -> TargetResult<Vec<(String, Option<u64>)>> {
        let access = self.reach()?;
        access.list(self.uri.clone(), prefix.to_string()).await.map_err(map_error)
    }

    async fn holds(&self) -> TargetResult<Holds> {
        self.holds.get_or_try_init(|| self.look()).await.copied()
    }

    /// Which layouts are in the tree.
    async fn look(&self) -> TargetResult<Holds> {
        let flat = self.stored("").await?.iter().any(|(name, _)| is_flat_object(name));
        let nested = !self.stored("snapshots/").await?.is_empty()
            || !self.stored("chunks/").await?.is_empty();
        Ok(Holds { flat, nested })
    }

    /// Whether what is here to read is a computer's, in folders.
    async fn in_folders(&self) -> TargetResult<bool> {
        let holds = self.holds().await?;
        Ok(holds.nested && !holds.flat)
    }

    async fn may_write(&self) -> TargetResult<()> {
        if self.holds().await?.nested { Err(refused("a computer")) } else { Ok(()) }
    }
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

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use futures::future::BoxFuture;

    use super::*;
    use crate::backup::folder::FolderTarget;

    /// The phone's folders over a real one, listing as the phone does: the
    /// files at the top for a prefix with no `/`, and what is below for one
    /// with.
    struct OnDisk(PathBuf);

    fn below(dir: &Path, prefix: &str, deep: bool, out: &mut Vec<(String, Option<u64>)>) {
        for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let name = format!("{prefix}{}", entry.file_name().to_string_lossy());
            if entry.path().is_dir() {
                if deep {
                    below(&entry.path(), &format!("{name}/"), deep, out);
                }
            } else {
                out.push((name, None));
            }
        }
    }

    impl FolderAccess for OnDisk {
        fn put(
            &self,
            _uri: String,
            name: String,
            body: Bytes,
        ) -> BoxFuture<'static, Result<(), FolderError>> {
            assert!(!name.contains('/'), "a phone writes no folders: {name}");
            let path = self.0.join(name);
            Box::pin(async move {
                std::fs::write(path, body).map_err(|e| FolderError::Other(e.to_string()))
            })
        }

        fn get(
            &self,
            _uri: String,
            name: String,
        ) -> BoxFuture<'static, Result<Option<Bytes>, FolderError>> {
            let path = self.0.join(name);
            Box::pin(async move { Ok(std::fs::read(path).ok().map(Bytes::from)) })
        }

        fn list(
            &self,
            _uri: String,
            prefix: String,
        ) -> BoxFuture<'static, Result<Vec<(String, Option<u64>)>, FolderError>> {
            let mut out = Vec::new();
            below(&self.0, "", prefix.contains('/'), &mut out);
            out.retain(|(name, _)| name.starts_with(&prefix));
            Box::pin(async move { Ok(out) })
        }

        fn delete(
            &self,
            _uri: String,
            name: String,
        ) -> BoxFuture<'static, Result<(), FolderError>> {
            let _ = std::fs::remove_file(self.0.join(name));
            Box::pin(async { Ok(()) })
        }
    }

    fn phone(dir: &Path) -> PhoneFolderTarget {
        PhoneFolderTarget {
            access: Some(Arc::new(OnDisk(dir.to_path_buf()))),
            ..PhoneFolderTarget::new("content://tree".into())
        }
    }

    fn rt() -> tokio::runtime::Runtime {
        tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap()
    }

    const OBJECTS: [&str; 3] =
        ["jatayu-backup.json", "chunks/ab/ab12", "snapshots/2026-11-14T030000Z.snapshot"];

    fn sorted(mut names: Vec<String>) -> Vec<String> {
        names.sort();
        names
    }

    #[test]
    fn a_computer_reads_a_phones_folder_and_will_not_write_to_it() {
        let dir = tempfile::tempdir().unwrap();
        rt().block_on(async {
            let writing = phone(dir.path());
            for name in OBJECTS {
                writing.put(name, Bytes::from_static(b"x")).await.unwrap();
            }
            let computer = FolderTarget::new(dir.path().to_path_buf());
            assert_eq!(
                sorted(computer.list("").await.unwrap()),
                sorted(OBJECTS.map(String::from).into())
            );
            assert_eq!(computer.list("chunks/").await.unwrap(), ["chunks/ab/ab12"]);
            assert_eq!(computer.get("chunks/ab/ab12").await.unwrap().unwrap(), &b"x"[..]);
            let err = computer.put("chunks/cd/cd34", Bytes::new()).await.unwrap_err();
            assert!(err.message.contains("an Android phone"), "{err}");
            assert!(computer.delete("chunks/ab/ab12").await.is_err());
        });
    }

    #[test]
    fn a_phone_reads_a_computers_folder_and_will_not_write_to_it() {
        let dir = tempfile::tempdir().unwrap();
        rt().block_on(async {
            let computer = FolderTarget::new(dir.path().to_path_buf());
            for name in OBJECTS {
                computer.put(name, Bytes::from_static(b"x")).await.unwrap();
            }
            let reading = phone(dir.path());
            assert_eq!(
                sorted(reading.list("").await.unwrap()),
                sorted(OBJECTS.map(String::from).into())
            );
            assert_eq!(reading.list("chunks/").await.unwrap(), ["chunks/ab/ab12"]);
            assert_eq!(reading.get("chunks/ab/ab12").await.unwrap().unwrap(), &b"x"[..]);
            let err = reading.put("jatayu-backup.json", Bytes::new()).await.unwrap_err();
            assert!(err.message.contains("a computer"), "{err}");
            assert!(reading.delete("chunks/ab/ab12").await.is_err());
        });
    }
}
