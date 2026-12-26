//! The records a backup is made of: the settings, the last run's outcome,
//! one copy's report, and what a store hands over to be copied.
//!
//! Apart from the keys in [`super`], which need the vault's header, so that
//! the storage traits can name these without depending on the vault.

use crate::error::{Error, Result};
use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[cfg(doc)]
use super::BackupKeys;

/// How often a backup may be asked for, in hours. Settings offers exactly
/// these; anything else is refused rather than rounded.
pub const FREQUENCIES: [u32; 4] = [1, 6, 24, 168];

/// The most copies a destination is asked to keep.
pub const MAX_KEEP: u32 = 100;

/// Owner kind the access keys for an S3 destination are sealed under in the
/// per-record secret store, when they were pasted in rather than read from
/// this computer -- see [`S3Credentials::Stored`]. One per vault.
pub const BACKUP_SECRET_OWNER_KIND: &str = "backup";
pub const BACKUP_SECRET_OWNER_ID: &str = "s3";

/// Everything Settings → Backup decides.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", default)]
pub struct BackupSettings {
    /// Whether backups are made on their own. "Back up now" works either
    /// way, once there is somewhere to put one.
    pub enabled: bool,
    /// Where copies go. `None` until somebody has chosen.
    pub destination: Option<Destination>,
    /// Hours between backups: one of [`FREQUENCIES`].
    pub every_hours: u32,
    /// How many copies the destination keeps, newest first: `1..=MAX_KEEP`.
    pub keep: u32,
    /// Also copy this computer's own settings -- the folder beside the
    /// vault that holds the paired devices, the server's certificate, the
    /// MCP token. On by default: they are what makes a restored machine the
    /// same machine, and they travel sealed like everything else.
    pub include_config: bool,
}

impl Default for BackupSettings {
    fn default() -> Self {
        Self { enabled: false, destination: None, every_hours: 24, keep: 7, include_config: true }
    }
}

impl BackupSettings {
    pub fn validate(&self) -> Result<()> {
        if !FREQUENCIES.contains(&self.every_hours) {
            return Err(Error::Invalid(format!(
                "a backup can be made every {} hours; {} isn’t one of them",
                FREQUENCIES.map(|h| h.to_string()).join(", "),
                self.every_hours
            )));
        }
        if !(1..=MAX_KEEP).contains(&self.keep) {
            return Err(Error::Invalid(format!("keep between 1 and {MAX_KEEP} copies")));
        }
        if let Some(d) = &self.destination {
            d.validate()?;
        }
        if self.enabled && self.destination.is_none() {
            return Err(Error::Invalid("choose where backups go before turning them on".into()));
        }
        Ok(())
    }
}

/// Where a backup goes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Destination {
    /// A folder on this computer: another disk, a mounted share, a synced
    /// folder.
    Folder { path: String },
    /// An S3 bucket -- Amazon's, or anything that speaks its API (R2, B2,
    /// MinIO, Wasabi, and Google Cloud Storage with HMAC keys).
    S3 {
        bucket: String,
        /// Folder inside the bucket, without leading or trailing slashes.
        #[serde(default)]
        prefix: String,
        /// `None` reads the profile's region, then `AWS_REGION`, then
        /// `us-east-1`.
        #[serde(default)]
        region: Option<String>,
        /// For a service that is not Amazon's: its base URL. Addressed
        /// path-style (`https://host/bucket/key`), which every such service
        /// accepts.
        #[serde(default)]
        endpoint: Option<String>,
        /// Which profile in `~/.aws` to read, when credentials come from
        /// this computer. `None` is `AWS_PROFILE`, then `default`.
        #[serde(default)]
        profile: Option<String>,
        #[serde(default)]
        credentials: S3Credentials,
    },
    /// A Google Cloud Storage bucket, signed in with this computer's own
    /// Google credentials.
    Gcs {
        bucket: String,
        #[serde(default)]
        prefix: String,
        /// A service account or user credentials file to use instead of the
        /// application default credentials.
        #[serde(default)]
        credentials_file: Option<String>,
    },
    /// A folder the person picked on their phone: an Android document tree
    /// (Google Drive, a USB stick, the phone's own storage). `uri` is the
    /// tree's `content://` address, which the phone keeps permission to
    /// reach; `label` is what the folder is called to the person.
    PhoneFolder { uri: String, label: String },
}

/// Where an S3 destination's credentials come from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum S3Credentials {
    /// What this computer already has: the `AWS_*` environment, the
    /// profile's keys in `~/.aws/credentials`, or whatever the AWS CLI can
    /// export for it (SSO, an assumed role, a credential process). Nothing
    /// is stored.
    #[default]
    ThisComputer,
    /// An access key pasted into Settings, sealed in the vault -- for
    /// services whose keys are not kept in `~/.aws`.
    Stored,
}

/// An access key for an S3 destination, as [`S3Credentials::Stored`] keeps
/// it. Never sent to the interface.
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct S3Keys {
    pub access_key_id: String,
    pub secret_access_key: String,
}

impl std::fmt::Debug for S3Keys {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("S3Keys")
            .field("access_key_id", &self.access_key_id)
            .field("secret_access_key", &"<redacted>")
            .finish()
    }
}

impl Destination {
    /// How Settings and the status line name it: a path, `s3://bucket/prefix`
    /// or `gs://bucket/prefix`.
    pub fn label(&self) -> String {
        fn join(scheme: &str, bucket: &str, prefix: &str) -> String {
            if prefix.is_empty() {
                format!("{scheme}://{bucket}")
            } else {
                format!("{scheme}://{bucket}/{prefix}")
            }
        }
        match self {
            Self::Folder { path } => path.clone(),
            Self::S3 { bucket, prefix, endpoint: None, .. } => join("s3", bucket, prefix),
            Self::S3 { bucket, prefix, endpoint: Some(e), .. } => {
                format!("{} ({})", join("s3", bucket, prefix), e.trim_end_matches('/'))
            }
            Self::Gcs { bucket, prefix, .. } => join("gs", bucket, prefix),
            Self::PhoneFolder { uri, label } => {
                if label.is_empty() {
                    uri.clone()
                } else {
                    label.clone()
                }
            }
        }
    }

    /// The same place, spelled the same way however it was typed: prefixes
    /// without stray slashes, blanks as `None`, the endpoint without a
    /// trailing slash.
    pub fn normalized(&self) -> Self {
        fn prefix(p: &str) -> String {
            p.trim().trim_matches('/').to_string()
        }
        fn opt(o: &Option<String>) -> Option<String> {
            o.as_deref().map(str::trim).filter(|s| !s.is_empty()).map(str::to_string)
        }
        match self {
            Self::Folder { path } => Self::Folder { path: path.trim().to_string() },
            Self::S3 { bucket, prefix: p, region, endpoint, profile, credentials } => Self::S3 {
                bucket: bucket.trim().to_string(),
                prefix: prefix(p),
                region: opt(region),
                endpoint: opt(endpoint).map(|e| e.trim_end_matches('/').to_string()),
                profile: opt(profile),
                credentials: *credentials,
            },
            Self::Gcs { bucket, prefix: p, credentials_file } => Self::Gcs {
                bucket: bucket.trim().to_string(),
                prefix: prefix(p),
                credentials_file: opt(credentials_file),
            },
            // The tree's address and its name are the phone's to choose, and
            // are kept exactly as the person picked them.
            Self::PhoneFolder { .. } => self.clone(),
        }
    }

    pub fn validate(&self) -> Result<()> {
        match self {
            Self::PhoneFolder { uri, .. } => {
                if uri.starts_with("content://") {
                    Ok(())
                } else {
                    Err(Error::Invalid(
                        "Choose the folder again in Settings \u{2192} Backup.".into(),
                    ))
                }
            }
            Self::Folder { path } => {
                let path = path.trim();
                if path.is_empty() {
                    return Err(Error::Invalid("choose a folder for backups".into()));
                }
                if !std::path::Path::new(path).is_absolute() {
                    return Err(Error::Invalid(format!(
                        "{path} isn’t a full path; choose the folder again"
                    )));
                }
                Ok(())
            }
            Self::S3 { bucket, prefix, endpoint, .. } => {
                check_bucket(bucket)?;
                check_prefix(prefix)?;
                if let Some(e) = endpoint.as_deref().map(str::trim).filter(|e| !e.is_empty()) {
                    if !e.starts_with("https://") && !e.starts_with("http://") {
                        return Err(Error::Invalid(
                            "the address must start with https:// or http://".into(),
                        ));
                    }
                    if e.starts_with("http://") && !crate::llm::is_loopback(e) {
                        return Err(Error::Invalid(
                            "use an https:// address, so your access key is protected on the way"
                                .into(),
                        ));
                    }
                    if e.contains(char::is_whitespace) {
                        return Err(Error::Invalid("the address can’t contain spaces".into()));
                    }
                }
                Ok(())
            }
            Self::Gcs { bucket, prefix, .. } => {
                check_bucket(bucket)?;
                check_prefix(prefix)
            }
        }
    }
}

impl Destination {
    /// Refuse a folder destination that is, holds or sits inside one of
    /// `places`, each given with what a person calls it: folders that are
    /// being copied, which would then take in their own copies, or the disk
    /// that is meant to be survived. Links are followed, so a shortcut to a
    /// folder is that folder. A bucket, and a phone's folder, are never one of
    /// these.
    pub fn check_apart(&self, places: &[(&str, &Path)]) -> Result<()> {
        let Self::Folder { path } = self else { return Ok(()) };
        let here = real_path(Path::new(path.trim()));
        for (what, place) in places {
            if place.as_os_str().is_empty() {
                continue;
            }
            let place = real_path(place);
            if here.starts_with(&place) || place.starts_with(&here) {
                return Err(Error::Invalid(format!(
                    "Backups can’t go in {path}: it overlaps {what}. Choose a folder somewhere \
                     else."
                )));
            }
        }
        Ok(())
    }
}

/// `path` as the disk has it: links followed as far as it exists, and the
/// rest of it, not made yet, as written.
pub fn real_path(path: &Path) -> PathBuf {
    let mut rest = Vec::new();
    let mut at = path;
    loop {
        if let Ok(real) = at.canonicalize() {
            return rest.iter().rev().fold(real, |whole, name| whole.join(name));
        }
        match (at.parent(), at.file_name()) {
            (Some(parent), Some(name)) => {
                rest.push(name);
                at = parent;
            }
            _ => return path.to_path_buf(),
        }
    }
}

/// Bucket names, as both providers allow them: 3 to 63 characters of
/// lowercase letters, digits, dots, dashes and (Google only) underscores.
fn check_bucket(bucket: &str) -> Result<()> {
    let b = bucket.trim();
    let ok = (3..=222).contains(&b.len())
        && b.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "-._".contains(c))
        && b.starts_with(|c: char| c.is_ascii_alphanumeric());
    if ok {
        Ok(())
    } else {
        Err(Error::Invalid(format!(
            "{b:?} isn’t a bucket name: lowercase letters, digits, dots and dashes"
        )))
    }
}

fn check_prefix(prefix: &str) -> Result<()> {
    let p = prefix.trim().trim_matches('/');
    if p.split('/').any(|part| part == ".." || part == ".") || p.contains("//") {
        return Err(Error::Invalid(format!("{p:?} isn’t a folder name inside a bucket")));
    }
    if p.chars().any(|c| c.is_control()) {
        return Err(Error::Invalid("the folder name can’t contain control characters".into()));
    }
    Ok(())
}

/// What became of the last backup, and of the one before it that worked.
///
/// Written by every run, and only by runs: the other half of the singleton
/// the settings are in, so a save from Settings and a run finishing cannot
/// overwrite one another.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", default)]
pub struct BackupStatus {
    /// [`Destination::label`] of where this is about. A status about a
    /// destination that is no longer the chosen one is not shown, and a new
    /// destination starts with a backup due at once.
    pub destination: Option<String>,
    pub last_attempt: Option<Timestamp>,
    pub last_success: Option<Timestamp>,
    /// Why the last attempt failed. Cleared by the next one that works.
    pub last_error: Option<String>,
    /// When the failures that are still going on began.
    pub failing_since: Option<Timestamp>,
    pub last_report: Option<BackupReport>,
    /// When somebody last stopped a backup to here. The schedule then waits
    /// a whole interval rather than starting the same backup again at its
    /// next look.
    pub stopped_at: Option<Timestamp>,
    /// Every destination ([`Destination::label`]) a backup has ever been
    /// made to, kept across changes of destination. A scheduled backup to
    /// one of these that finds nothing there has found a disk that is not
    /// plugged in, not a new place -- see `jatayu_service::backup::repo`.
    pub used: Vec<String>,
}

/// The most destinations [`BackupStatus::used`] remembers.
const USED_REMEMBERED: usize = 32;

impl BackupStatus {
    /// The status as it applies to `destination`: itself if it is about the
    /// same place, or a fresh one if it is about somewhere else -- keeping
    /// the destinations ever used, whichever it is.
    pub fn for_destination(&self, destination: &Destination) -> Self {
        let label = destination.label();
        if self.destination.as_deref() == Some(label.as_str()) {
            self.clone()
        } else {
            Self { destination: Some(label), used: self.used.clone(), ..Self::default() }
        }
    }

    /// Whether a backup has ever been made to `destination`.
    pub fn has_used(&self, destination: &Destination) -> bool {
        let label = destination.label();
        self.used.contains(&label)
            || (self.destination.as_deref() == Some(label.as_str()) && self.last_success.is_some())
    }

    /// Remember that a backup was made to `destination`.
    pub fn mark_used(&mut self, destination: &Destination) {
        let label = destination.label();
        self.used.retain(|l| *l != label);
        self.used.push(label);
        if self.used.len() > USED_REMEMBERED {
            self.used.remove(0);
        }
    }
}

/// What one backup did.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", default)]
pub struct BackupReport {
    /// The copy this made, as the destination names it: see
    /// [`snapshot_name`].
    pub snapshot: String,
    pub files: u64,
    /// Everything the copy holds, before chunks are shared with other copies.
    pub bytes: u64,
    /// What actually had to be sent: chunks no earlier copy had.
    pub uploaded_bytes: u64,
    pub uploaded_chunks: u64,
    /// Older copies let go of, to keep [`BackupSettings::keep`].
    pub removed_snapshots: u32,
    pub removed_chunks: u64,
    pub seconds: f64,
    /// Files that went away between being listed and being read -- an
    /// attachment collected, a pack compacted -- named so a gap is never
    /// silent.
    pub skipped: Vec<String>,
    /// The files folder is set up and was not usable -- an encrypted volume
    /// that is locked, a drive that is not mounted -- so this copy carries
    /// the previous copy's `files/` forward unchanged instead of recording
    /// the folder empty. Said in Settings, because it means the files in
    /// this copy are as old as that one's: a few runs during a locked volume
    /// would otherwise push every real copy of them out of "keep N".
    pub files_folder_unavailable: bool,
    /// When the oldest copy still kept was made, this one included: how far
    /// back there is anything to restore. Absent in a report written before
    /// it was.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub oldest: Option<Timestamp>,
}

/// One copy at a destination, as Settings lists them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct SnapshotInfo {
    pub name: String,
    pub created: Timestamp,
}

/// The name a backup made at `at` is stored under: `2026-11-14T030512Z`. A
/// date stamp, in UTC, with no colons in it -- a folder on a FAT disk or a
/// Windows share refuses them -- and in an order that sorts as it reads.
pub fn snapshot_name(at: Timestamp) -> String {
    at.strftime("%Y-%m-%dT%H%M%SZ").to_string()
}

/// The moment [`snapshot_name`] stamped into `name`, or `None` for a name it
/// did not make.
pub fn parse_snapshot_name(name: &str) -> Option<Timestamp> {
    let stamp = name.strip_suffix('Z')?;
    let dt = jiff::civil::DateTime::strptime("%Y-%m-%dT%H%M%S", stamp).ok()?;
    dt.to_zoned(jiff::tz::TimeZone::UTC).ok().map(|z| z.timestamp())
}

/// One file a backup copies, as the vault hands it over: where it goes in
/// the copy, and where to read it from now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StagedFile {
    /// Where it lives inside the vault directory, `/`-separated:
    /// `store/jatayu.db`, `store/media/ab/…`, `spool/recordings/…`.
    pub path: String,
    /// Where to read it from: the live file, or for a database a consistent
    /// copy of it made for this backup.
    pub source: std::path::PathBuf,
    pub size: u64,
    /// Last modified, in nanoseconds since the epoch, when the platform
    /// says. A file whose size and time match the previous copy's is not
    /// read again. `None` for a database copy, which is always new.
    pub modified_ns: Option<i64>,
    /// A database, cut into small chunks: one page changing must not cost a
    /// megabyte. See `jatayu_service::backup`.
    pub database: bool,
}

/// A store's half of a backup: given an empty staging directory on the same
/// disk as the vault, copy every database into it and list every file the
/// backup should read, with paths relative to the vault directory. See
/// [`crate::store::JournalStore::backup_job`].
pub type BackupJob = Box<dyn FnOnce(&std::path::Path) -> Result<Vec<StagedFile>> + Send>;

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(path: &Path) -> Destination {
        Destination::Folder { path: path.display().to_string() }
    }

    #[test]
    fn a_folder_that_holds_or_sits_inside_a_copied_one_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let files = dir.path().join("files");
        std::fs::create_dir_all(&files).unwrap();
        let places = [("your Files folder", files.as_path())];

        for bad in [files.clone(), files.join("backups/new"), dir.path().to_path_buf()] {
            let refused = folder(&bad).check_apart(&places).unwrap_err();
            assert!(refused.to_string().contains("your Files folder"), "{refused}");
        }
        // Beside it is fine, a name that only begins the same included.
        assert!(folder(&dir.path().join("files-backup")).check_apart(&places).is_ok());
        let bucket =
            Destination::Gcs { bucket: "b".into(), prefix: String::new(), credentials_file: None };
        assert!(bucket.check_apart(&places).is_ok());
    }

    #[cfg(unix)]
    #[test]
    fn a_link_into_a_copied_folder_is_the_folder() {
        let dir = tempfile::tempdir().unwrap();
        let files = dir.path().join("files");
        std::fs::create_dir_all(&files).unwrap();
        let link = dir.path().join("elsewhere");
        std::os::unix::fs::symlink(&files, &link).unwrap();
        let places = [("your Files folder", files.as_path())];
        assert!(folder(&link.join("new")).check_apart(&places).is_err());
    }
}
