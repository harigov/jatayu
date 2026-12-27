//! Backups: where copies of the vault go, how often one is made, how many
//! are kept -- and the key every copy is sealed under.
//!
//! The copying itself is `jatayu_service::backup`'s. What is here is what
//! the vault stores and what both ends of a backup have to agree on: the
//! settings and the last run's outcome (two sealed halves of one singleton,
//! so a run writing its status can never clobber a settings save), and
//! [`BackupKeys`], which a running vault and a restore working from nothing
//! but a header and a password both derive the same way.
//!
//! # A copy is a snapshot, not an archive
//!
//! A vault is tens of gigabytes once mail is in it, and a fresh copy of all
//! of it every day, kept seven times over, is seven times that in a bucket
//! and the whole of it up a home connection every night. So a destination
//! holds a *repository*: every file cut into chunks, each chunk sealed and
//! named by a keyed hash of what is in it, and one sealed, date-stamped
//! manifest per backup listing which chunks make up which file. Each
//! manifest is a whole copy -- restoring one needs nothing from any other --
//! and two copies share every chunk that did not change between them. That
//! is what makes "keep seven" cost about one vault plus a week of changes.
//!
//! # The key is the vault's
//!
//! Chunks and manifests are sealed under subkeys of the vault's own data key
//! (see [`BackupKeys::from_cipher`]), so a backup opens with the vault's
//! password and there is no second secret to lose. The header -- the salt,
//! the KDF parameters and the data key wrapped under the password -- is kept
//! beside the chunks in the clear, exactly as `vault.json` is kept beside a
//! vault: it is what turns the password into the key, and it is worth
//! nothing without the password. Only the latest header is kept, so a
//! password changed since opens every copy and the old one opens none.
//!
//! An unencrypted vault has no key to derive from, and its backups are
//! sealed under a key derived from nothing secret -- as private as the vault
//! itself, which is to say not at all. Settings says so.
//!
//! Names are keyed, never plain hashes: an unkeyed content hash in a bucket
//! listing would let anybody holding a copy of a well-known file check
//! whether you have it too.

pub mod settings;
pub use settings::*;

use crate::crypto::{AeadCipher, Cipher, SecretKey};
use crate::error::{Error, Result};

/// The keys one vault's backups are sealed and named under.
///
/// Two subkeys of the vault's data key, by label: one seals, one names. A
/// chunk's name is a keyed hash of its plaintext, so the same bytes in two
/// copies are stored once, and the name says nothing to anybody without
/// the key.
pub struct BackupKeys {
    seal: AeadCipher,
    name: SecretKey,
    /// The vault's own, unchanging identity -- see [`vault_identity`] --
    /// folded into [`BackupKeys::repository_id`]. For a [`Scheme::Server`]
    /// repository, the person's id.
    identity: String,
    scheme: Scheme,
}

/// Whose key a repository is sealed under, which also decides how its
/// chunks, manifests and header are bound to it.
///
/// `Vault` is every backup there has ever been: sealed under subkeys of the
/// person's own data key, with the labels below, byte for byte as ever.
/// `Server` is a person's backup made by the server for somebody who may be
/// locked, sealed under a key derived from the server's own -- see
/// [`crate::server_backup`]. The two use different labels and different
/// associated data, so a chunk of one never opens as the other's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scheme {
    Vault,
    Server,
}

impl std::fmt::Debug for BackupKeys {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("BackupKeys(<redacted>)")
    }
}

/// What a restore says when the header at the backup's destination claims the
/// vault was never encrypted and the person has not said that is expected.
/// See [`BackupKeys::from_header`].
pub const UNENCRYPTED_BACKUP_REFUSAL: &str = "this backup says it isn’t encrypted, so restoring \
    it would ask for no password. A backup’s header is a plain file that anyone who can write to \
    the folder or bucket could have replaced, and an unencrypted backup is encrypted with a key \
    everybody knows, so anyone with that access could have swapped in a vault of their own \
    making, and nothing here could tell. If this vault really never had a password, run the \
    restore again with --unencrypted; otherwise, don’t restore from this place.";

const SEAL_LABEL: &str = "jatayu.backup.seal.v1";
const NAME_LABEL: &str = "jatayu.backup.name.v1";

/// Hex characters in a chunk's name: 128 bits of a keyed BLAKE3 hash. A
/// collision would need somebody holding the key, and by accident is out of
/// reach for any number of chunks a vault will ever be cut into.
pub const CHUNK_NAME_LEN: usize = 32;

impl BackupKeys {
    /// From the cipher a vault is unlocked with -- see
    /// [`Vault::backup_keys`](crate::Vault::backup_keys).
    ///
    /// `identity` is [`vault_identity`] of the vault's header.
    pub fn from_cipher(cipher: &dyn Cipher, identity: &str) -> Self {
        Self {
            seal: AeadCipher::new(&cipher.derive_subkey(SEAL_LABEL)),
            name: cipher.derive_subkey(NAME_LABEL),
            identity: identity.to_string(),
            scheme: Scheme::Vault,
        }
    }

    /// From a person's key on a server, for a backup made without their
    /// password -- see [`crate::server_backup`]. Sealed and named under
    /// subkeys of `K_u`; the person's id is the repository's identity.
    pub fn from_server_key(key: &crate::server_backup::UserBackupKey) -> Self {
        use crate::server_backup::{SERVER_BACKUP_NAME_LABEL, SERVER_BACKUP_SEAL_LABEL};
        let k = key.secret().expose();
        Self {
            seal: AeadCipher::new(&SecretKey::from_bytes(blake3::derive_key(
                SERVER_BACKUP_SEAL_LABEL,
                k,
            ))),
            name: SecretKey::from_bytes(blake3::derive_key(SERVER_BACKUP_NAME_LABEL, k)),
            identity: key.user().to_string(),
            scheme: Scheme::Server,
        }
    }

    /// Whose key this is: the person's own, or the server's for them.
    pub fn scheme(&self) -> Scheme {
        self.scheme
    }

    /// Seal the header kept beside a [`Scheme::Server`] repository, so that
    /// somebody with only the bucket does not even get the person's wrapped
    /// data key. A vault-keyed repository keeps its header in the clear and
    /// never calls this.
    pub fn seal_header(&self, bytes: &[u8]) -> Result<Vec<u8>> {
        self.require_server()?;
        self.seal.seal(&self.header_aad(), bytes)
    }

    /// Open what [`BackupKeys::seal_header`] sealed.
    pub fn open_header(&self, sealed: &[u8]) -> Result<Vec<u8>> {
        self.require_server()?;
        self.seal.open(&self.header_aad(), sealed)
    }

    fn require_server(&self) -> Result<()> {
        match self.scheme {
            Scheme::Server => Ok(()),
            Scheme::Vault => Err(Error::Unsupported("a sealed header on a vault-keyed backup")),
        }
    }

    fn header_aad(&self) -> Vec<u8> {
        format!("jatayu.server-backup.header.v1:{}", self.identity).into_bytes()
    }

    /// From a vault header and its password, for a restore that has no vault
    /// open -- see [`crate::vault::VaultHeader`]. `None` for an unencrypted
    /// vault, whose header holds no key.
    ///
    /// A header that says the vault is not encrypted is refused unless
    /// `allow_unencrypted` is set, and that is the whole point of the
    /// argument. The header kept beside a backup is plaintext and
    /// unauthenticated, and an unencrypted vault's keys come from nothing
    /// secret: the same all-zero key for every one. So "none" in a header
    /// somebody else could have written is not a statement to act on -- it
    /// skips the password, and with it everything that makes the copy
    /// anybody's own. Anyone able to write to the bucket could put down a
    /// header saying so, a marker computed from that public key, and a whole
    /// repository of their own sealing, and a restore that believed the
    /// header would lay it down as the person's vault. A header that says
    /// the opposite needs no such care: its keys come out of the password,
    /// and a header somebody else wrote for a password they chose opens
    /// nothing of this vault's -- the manifests are sealed under the real
    /// key, which only the real header and the real password produce.
    pub fn from_header(
        header: &crate::vault::VaultHeader,
        password: Option<&str>,
        allow_unencrypted: bool,
    ) -> Result<Self> {
        // A server shared by several people restores no unencrypted vault,
        // whatever was asked for.
        crate::vault::refuse_unencrypted_on_server(header)?;
        if !header.is_encrypted() && !allow_unencrypted {
            return Err(Error::Invalid(UNENCRYPTED_BACKUP_REFUSAL.into()));
        }
        let cipher: Box<dyn Cipher> = match crate::vault::data_key_from(header, password)? {
            Some(dek) => Box::new(AeadCipher::new(&dek)),
            None => Box::new(crate::crypto::NullCipher),
        };
        Ok(Self::from_cipher(cipher.as_ref(), &vault_identity(header)))
    }

    /// From a vault header and the person's recovery code, for a restore by
    /// somebody who has forgotten the password: the data key comes from the
    /// header's recovery slot instead of the password's.
    ///
    /// An unencrypted header is refused -- it has no slot to open, and the
    /// reasons in [`BackupKeys::from_header`] apply with more force to one
    /// that arrives claiming to need no key. A header with no recovery slot,
    /// or a code that does not open it, fails as a wrong password does.
    pub fn from_header_with_recovery(
        header: &crate::vault::VaultHeader,
        code: &str,
    ) -> Result<Self> {
        if !header.is_encrypted() {
            return Err(Error::Invalid(UNENCRYPTED_BACKUP_REFUSAL.into()));
        }
        let dek = crate::vault::data_key_from_recovery(header, code)?;
        let cipher = AeadCipher::new(&dek);
        Ok(Self::from_cipher(&cipher, &vault_identity(header)))
    }

    /// The name a chunk holding `bytes` is stored under.
    pub fn chunk_name(&self, bytes: &[u8]) -> String {
        let hash = blake3::keyed_hash(self.name.expose(), bytes);
        hash.to_hex()[..CHUNK_NAME_LEN].to_string()
    }

    /// Seal `bytes`, which [`BackupKeys::chunk_name`] named `name`.
    pub fn seal_chunk(&self, name: &str, bytes: &[u8]) -> Result<Vec<u8>> {
        self.seal.seal(&chunk_aad(self.scheme, name), bytes)
    }

    /// Open the chunk stored as `name`, and check that what it holds is what
    /// that name says -- a chunk copied over another under its name, or one
    /// sealed by a different vault, is refused rather than restored.
    pub fn open_chunk(&self, name: &str, sealed: &[u8]) -> Result<Vec<u8>> {
        let bytes = self.seal.open(&chunk_aad(self.scheme, name), sealed)?;
        if self.chunk_name(&bytes) != name {
            return Err(Error::Decrypt);
        }
        Ok(bytes)
    }

    /// Seal a manifest stored as `snapshot`. The name is bound in, so one
    /// copy's manifest cannot be passed off under another's date.
    pub fn seal_manifest(&self, snapshot: &str, bytes: &[u8]) -> Result<Vec<u8>> {
        self.seal.seal(&manifest_aad(self.scheme, snapshot), bytes)
    }

    pub fn open_manifest(&self, snapshot: &str, sealed: &[u8]) -> Result<Vec<u8>> {
        self.seal.open(&manifest_aad(self.scheme, snapshot), sealed)
    }

    /// Who a repository belongs to: a keyed hash of the vault's identity,
    /// the same for every backup of one vault and different for every other
    /// vault, and nothing anybody without the key can work back from. A
    /// repository records it when it is made, so a second vault pointed at
    /// the same place is refused rather than mixed in.
    ///
    /// The identity is in it, not only the key, for unencrypted vaults: their
    /// key derives from nothing secret and is the same for all of them, so a
    /// keyed constant alone would let any two share one repository -- and
    /// prune each other's copies.
    pub fn repository_id(&self) -> String {
        let label = match self.scheme {
            Scheme::Vault => "jatayu.backup.repository",
            Scheme::Server => crate::server_backup::SERVER_BACKUP_REPOSITORY_LABEL,
        };
        let mut input = label.as_bytes().to_vec();
        input.push(0);
        input.extend_from_slice(self.identity.as_bytes());
        let hash = blake3::keyed_hash(self.name.expose(), &input);
        hash.to_hex()[..CHUNK_NAME_LEN].to_string()
    }
}

/// What tells one vault from every other for its backups: the moment its
/// header was created, which a password change, a rename or a restore keeps,
/// and which no two vaults share.
pub fn vault_identity(header: &crate::vault::VaultHeader) -> String {
    header.created_at.to_string()
}

fn chunk_aad(scheme: Scheme, name: &str) -> Vec<u8> {
    match scheme {
        Scheme::Vault => format!("jatayu.backup.chunk.v1:{name}").into_bytes(),
        Scheme::Server => format!("jatayu.server-backup.chunk.v1:{name}").into_bytes(),
    }
}

fn manifest_aad(scheme: Scheme, snapshot: &str) -> Vec<u8> {
    match scheme {
        Scheme::Vault => format!("jatayu.backup.snapshot.v1:{snapshot}").into_bytes(),
        Scheme::Server => format!("jatayu.server-backup.snapshot.v1:{snapshot}").into_bytes(),
    }
}

/// Associated data for the two sealed halves of the backup singleton.
pub fn settings_aad() -> Vec<u8> {
    b"jatayu.backup-settings.v1".to_vec()
}

pub fn status_aad() -> Vec<u8> {
    b"jatayu.backup-status.v1".to_vec()
}

/// Every regular file under `dir`, as [`StagedFile`]s read in place, named
/// `prefix/…` with `/` between the parts whatever the platform. Symbolic
/// links are passed over -- a vault's are pointers left by a rename, never
/// data -- and so is anything `skip` says yes to, given the path it would be
/// named by. A file that cannot be looked at is passed over with a warning
/// rather than failing the whole listing; one that vanishes before it is
/// read is the backup's to report.
///
/// In name order, so two listings of the same tree come out the same.
pub fn list_files(
    dir: &std::path::Path,
    prefix: &str,
    skip: &dyn Fn(&str) -> bool,
) -> Result<Vec<StagedFile>> {
    let mut out = Vec::new();
    walk(dir, prefix, skip, &mut out)?;
    Ok(out)
}

fn walk(
    dir: &std::path::Path,
    prefix: &str,
    skip: &dyn Fn(&str) -> bool,
    out: &mut Vec<StagedFile>,
) -> Result<()> {
    let listing = match std::fs::read_dir(dir) {
        Ok(listing) => listing,
        // Gone between being seen and being opened -- a recording written
        // up, a shard emptied. Nothing in it to copy.
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(Error::io(dir, e)),
    };
    let mut entries: Vec<_> = listing
        .filter_map(|e| match e {
            Ok(e) => Some(e),
            Err(e) => {
                tracing::warn!(dir = %dir.display(), error = %e, "backup: passing over an entry");
                None
            }
        })
        .collect();
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        let Some(name) = entry.file_name().to_str().map(str::to_string) else {
            tracing::warn!(path = %entry.path().display(), "backup: passing over a name that is not UTF-8");
            continue;
        };
        let path = if prefix.is_empty() { name } else { format!("{prefix}/{name}") };
        if skip(&path) {
            continue;
        }
        let Ok(kind) = entry.file_type() else { continue };
        if kind.is_symlink() {
            continue;
        }
        if kind.is_dir() {
            // One folder that cannot be read costs that folder, said, not
            // the whole backup.
            if let Err(e) = walk(&entry.path(), &path, skip, out) {
                tracing::warn!(path = %path, error = %e, "backup: passing over a folder");
            }
        } else if kind.is_file() {
            let Ok(meta) = entry.metadata() else { continue };
            out.push(StagedFile {
                path,
                source: entry.path(),
                size: meta.len(),
                modified_ns: modified_ns(&meta),
                database: false,
            });
        }
    }
    Ok(())
}

/// What the computer a copy is restored onto takes as the name of a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NameRules {
    /// Windows's refusals apply: see [`part_is_safe`].
    pub windows: bool,
    /// `A.txt` and `a.txt` are one file.
    pub case_insensitive: bool,
}

impl NameRules {
    /// This computer's.
    pub fn here() -> Self {
        Self {
            windows: jatayu_os::file::WINDOWS_NAMES,
            case_insensitive: jatayu_os::file::CASE_INSENSITIVE,
        }
    }
}

/// The longest name, in bytes, a numbered name is cut to.
const NAME_LIMIT: usize = 255;

/// Characters Windows does not take in a name; `\` and `:` would make it a
/// path or a drive.
fn windows_bad(c: char) -> bool {
    c.is_control() || "<>:\"|?*\\".contains(c)
}

/// Whether Windows keeps `name` for a device, whatever follows its first dot.
fn windows_device(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or(name).trim_end_matches(' ').to_ascii_uppercase();
    matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$")
        || stem.strip_prefix("COM").or_else(|| stem.strip_prefix("LPT")).is_some_and(|port| {
            matches!(
                port,
                "0" | "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
            )
        })
}

/// Whether `part` is the name of one file or folder: a single step down from
/// the folder it is in, and on Windows a name it keeps as it is.
pub fn part_is_safe(part: &str, windows: bool) -> bool {
    let mut components = std::path::Path::new(part).components();
    let one = matches!(components.next(), Some(std::path::Component::Normal(c)) if c == part)
        && components.next().is_none();
    one && !part.contains('\0')
        && !(windows
            && (part.contains(windows_bad) || part.ends_with(['.', ' ']) || windows_device(part)))
}

/// `part` made a name [`part_is_safe`] takes; `None` for one that names
/// nothing.
fn safe_part(part: &str, windows: bool) -> Option<String> {
    if matches!(part, "" | "." | "..") {
        return None;
    }
    let mut name: String = part
        .chars()
        .map(|c| if c == '\0' || (windows && windows_bad(c)) { '_' } else { c })
        .collect();
    if windows {
        let kept = name.trim_end_matches(['.', ' ']).len();
        let cut = name.len() - kept;
        name.truncate(kept);
        name.extend(std::iter::repeat_n('_', cut));
        if windows_device(&name) {
            name.insert(0, '_');
        }
    }
    Some(name)
}

/// `name` with a number on it, before a file's extension: `a (2).txt`.
fn numbered(name: &str, n: u32, file: bool) -> String {
    let (stem, extension) = match name.rfind('.') {
        Some(dot) if file && dot > 0 && name.len() - dot <= 16 => name.split_at(dot),
        _ => (name, ""),
    };
    let end = format!(" ({n}){extension}");
    let mut stem = stem.to_string();
    while stem.len() + end.len() > NAME_LIMIT && stem.pop().is_some() {}
    stem + &end
}

/// Where each of `paths` -- relative, `/` between the parts -- is put on a
/// computer with `rules`, in the same order. A path that fits stays as it is;
/// one with a name the computer cannot keep, or that it would take for another
/// already in the list, gets a name of its own. `None` for one that is not a
/// path to a file under a folder at all.
pub fn restored_names(paths: &[&str], rules: NameRules) -> Vec<Option<String>> {
    let fold = |path: &str| {
        if rules.case_insensitive {
            use unicode_normalization::UnicodeNormalization;
            path.nfc().collect::<String>().to_lowercase()
        } else {
            path.to_string()
        }
    };
    // What is taken: a folded path, the name it is spelled with, and whether
    // it is a folder.
    let mut taken: std::collections::HashMap<String, (String, bool)> = Default::default();
    let mut out = vec![None; paths.len()];
    // Names that need no change go first, so that none of them loses its own
    // to one that does.
    let fits = |path: &str| path.split('/').all(|part| part_is_safe(part, rules.windows));
    let (first, then): (Vec<usize>, Vec<usize>) = (0..paths.len()).partition(|&i| fits(paths[i]));
    for i in first.into_iter().chain(then) {
        let parts: Vec<&str> = paths[i].split('/').collect();
        let Some(parts) =
            parts.iter().map(|p| safe_part(p, rules.windows)).collect::<Option<Vec<_>>>()
        else {
            continue;
        };
        let mut placed = String::new();
        for (at, part) in parts.iter().enumerate() {
            let file = at + 1 == parts.len();
            let mut n = 1;
            placed = loop {
                let name = if n == 1 { part.clone() } else { numbered(part, n, file) };
                let path =
                    if placed.is_empty() { name.clone() } else { format!("{placed}/{name}") };
                match taken.get(&fold(&path)) {
                    None => {
                        taken.insert(fold(&path), (path.clone(), !file));
                        break path;
                    }
                    // A folder already there under this name is the same one.
                    Some((spelled, true)) if !file => break spelled.clone(),
                    Some(_) => n += 1,
                }
            };
        }
        out[i] = Some(placed);
    }
    out
}

/// A file's modification time in nanoseconds since the epoch, where the
/// platform says.
pub fn modified_ns(meta: &std::fs::Metadata) -> Option<i64> {
    let since = meta.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?;
    i64::try_from(since.as_nanos()).ok()
}

/// Whether a file named `path` could be a database at all: one with a
/// database's extension. Only those are opened to look for SQLite's magic --
/// a vault's hundreds of thousands of sealed attachments and mail packs
/// never can be one, and opening each to check would cost a seek apiece on
/// every backup.
pub fn might_be_database(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    let extension = name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase());
    matches!(extension.as_deref(), Some("sqlite" | "sqlite3" | "db" | "db3"))
}

/// Whether the file at `path` is a SQLite database: its first sixteen bytes
/// are SQLite's own magic. A database has to be copied through SQLite to be
/// a consistent copy; read like any other file while something writes to it,
/// it can be torn.
pub fn is_sqlite_file(path: &std::path::Path) -> bool {
    use std::io::Read;
    let mut magic = [0u8; 16];
    std::fs::File::open(path).and_then(|mut f| f.read_exact(&mut magic)).is_ok()
        && &magic == b"SQLite format 3\0"
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::Timestamp;

    fn keys(byte: u8) -> BackupKeys {
        BackupKeys::from_cipher(&AeadCipher::new(&SecretKey::from_bytes([byte; 32])), "vault")
    }

    #[test]
    fn a_chunk_round_trips_and_its_name_is_checked() {
        let k = keys(1);
        let name = k.chunk_name(b"hello");
        assert_eq!(name.len(), CHUNK_NAME_LEN);
        let sealed = k.seal_chunk(&name, b"hello").unwrap();
        assert_eq!(k.open_chunk(&name, &sealed).unwrap(), b"hello");

        // Stored under another chunk's name: the AAD no longer matches.
        let other = k.chunk_name(b"world");
        assert!(k.open_chunk(&other, &sealed).is_err());
    }

    #[test]
    fn names_are_keyed_per_vault() {
        assert_eq!(keys(1).chunk_name(b"x"), keys(1).chunk_name(b"x"));
        assert_ne!(keys(1).chunk_name(b"x"), keys(2).chunk_name(b"x"));
        assert_ne!(keys(1).repository_id(), keys(2).repository_id());
        // Not the plain hash either.
        assert_ne!(keys(1).chunk_name(b"x"), blake3::hash(b"x").to_hex()[..CHUNK_NAME_LEN]);
    }

    #[test]
    fn unencrypted_vaults_do_not_share_a_repository() {
        use crate::crypto::NullCipher;
        let a = BackupKeys::from_cipher(&NullCipher, "2026-01-01T00:00:00Z");
        let b = BackupKeys::from_cipher(&NullCipher, "2026-02-02T00:00:00Z");
        assert_ne!(a.repository_id(), b.repository_id());
    }

    #[test]
    fn a_header_that_says_none_is_not_restored_from_unless_that_was_asked_for() {
        let header: crate::vault::VaultHeader = serde_json::from_str(
            r#"{"format":1,"name":"x","backend":"sqlite","cipher":"none",
                "createdAt":"2026-01-01T00:00:00Z"}"#,
        )
        .unwrap();
        // The password, if one is offered, is no way round it.
        let err = BackupKeys::from_header(&header, Some("anything"), false).unwrap_err();
        assert!(err.to_string().contains("--unencrypted"), "{err}");
        assert!(BackupKeys::from_header(&header, None, false).is_err());
        // Asked for, it is the all-known key it always was.
        let keys = BackupKeys::from_header(&header, None, true).unwrap();
        let null = BackupKeys::from_cipher(&crate::crypto::NullCipher, &vault_identity(&header));
        assert_eq!(keys.repository_id(), null.repository_id());
    }

    #[test]
    fn a_backup_can_be_restored_with_the_recovery_code_instead_of_the_password() {
        use crate::vault::{Vault, VaultConfig};
        let dir = tempfile::tempdir().unwrap();
        let v = Vault::create(
            dir.path(),
            VaultConfig {
                name: "Test".into(),
                backend: "memory".into(),
                settings: Default::default(),
                password: Some("pw".into()),
                kdf: crate::crypto::KdfParams::insecure_fast(),
                auto_lock_seconds: 0,
                forget_key_seconds: 0,
            },
            crate::testing::registry(),
        )
        .unwrap();
        let code = v.set_recovery("pw").unwrap();
        let header: crate::vault::VaultHeader = serde_json::from_slice(
            &std::fs::read(dir.path().join(crate::vault::HEADER_FILENAME)).unwrap(),
        )
        .unwrap();
        let by_password = BackupKeys::from_header(&header, Some("pw"), false).unwrap();
        let by_code = BackupKeys::from_header_with_recovery(&header, &code.display()).unwrap();
        assert_eq!(by_code.repository_id(), by_password.repository_id());
        let sealed = by_password.seal_manifest("2026-11-14T030000Z", b"{}").unwrap();
        assert_eq!(by_code.open_manifest("2026-11-14T030000Z", &sealed).unwrap(), b"{}");
        // Not the password's way in, and not a wrong code.
        assert!(BackupKeys::from_header_with_recovery(&header, "0".repeat(32).as_str()).is_err());
        assert!(BackupKeys::from_header_with_recovery(&header, "pw").is_err());
    }

    #[test]
    fn destinations_used_are_remembered_across_a_change_of_destination() {
        let usb = Destination::Folder { path: "/media/usb".into() };
        let bucket =
            Destination::Gcs { bucket: "b".into(), prefix: String::new(), credentials_file: None };
        let mut status = BackupStatus::default().for_destination(&usb);
        assert!(!status.has_used(&usb));
        status.mark_used(&usb);
        let elsewhere = status.for_destination(&bucket);
        assert!(!elsewhere.has_used(&bucket));
        let back = elsewhere.for_destination(&usb);
        assert!(back.has_used(&usb), "switching away and back does not forget it");
        assert_eq!(back.last_success, None);
    }

    #[test]
    fn only_plausible_databases_are_sniffed() {
        assert!(might_be_database("store/whatever/jatayu.db"));
        assert!(might_be_database("other.sqlite3"));
        assert!(!might_be_database("store/media/ab/abcdef.blob"));
        assert!(!might_be_database("store/mail-packs/acct/0001.pack"));
        assert!(!might_be_database("notes.json"));
    }

    #[test]
    fn another_vaults_key_opens_nothing() {
        let sealed = keys(1).seal_manifest("2026-11-14T030000Z", b"{}").unwrap();
        assert!(keys(2).open_manifest("2026-11-14T030000Z", &sealed).is_err());
        // Nor under another date.
        assert!(keys(1).open_manifest("2026-11-15T030000Z", &sealed).is_err());
        assert_eq!(keys(1).open_manifest("2026-11-14T030000Z", &sealed).unwrap(), b"{}");
    }

    #[test]
    fn snapshot_names_round_trip_and_sort_by_time() {
        let at: Timestamp = "2026-11-14T03:05:12Z".parse().unwrap();
        let name = snapshot_name(at);
        assert_eq!(name, "2026-11-14T030512Z");
        assert_eq!(parse_snapshot_name(&name), Some(at));
        assert!(parse_snapshot_name("not-a-date").is_none());
        let later = snapshot_name("2026-11-14T13:00:00Z".parse().unwrap());
        assert!(later > name);
    }

    #[test]
    fn settings_validate_frequency_keep_and_destination() {
        let mut s = BackupSettings::default();
        s.validate().unwrap();
        s.every_hours = 5;
        assert!(s.validate().is_err());
        s.every_hours = 6;
        s.keep = 0;
        assert!(s.validate().is_err());
        s.keep = 7;
        s.enabled = true;
        assert!(s.validate().is_err(), "on with nowhere to go");
        s.destination = Some(Destination::Folder { path: "relative/path".into() });
        assert!(s.validate().is_err());
        s.destination = Some(Destination::Folder { path: "/mnt/backup".into() });
        s.validate().unwrap();
        s.destination = Some(Destination::S3 {
            bucket: "My Bucket".into(),
            prefix: String::new(),
            region: None,
            endpoint: None,
            profile: None,
            credentials: S3Credentials::ThisComputer,
        });
        assert!(s.validate().is_err());
    }

    #[test]
    fn an_endpoint_off_this_computer_must_be_https() {
        let d = |e: &str| Destination::S3 {
            bucket: "backups".into(),
            prefix: "jatayu".into(),
            region: None,
            endpoint: Some(e.into()),
            profile: None,
            credentials: S3Credentials::Stored,
        };
        assert!(d("http://minio.example.com").validate().is_err());
        d("http://127.0.0.1:9000").validate().unwrap();
        d("https://abc.r2.cloudflarestorage.com").validate().unwrap();
    }

    #[test]
    fn a_phone_folder_is_a_content_tree_named_by_its_label() {
        let picked = Destination::PhoneFolder {
            uri: "content://com.android.externalstorage.documents/tree/primary%3ABackups".into(),
            label: "Backups".into(),
        };
        picked.validate().unwrap();
        assert_eq!(picked.normalized(), picked);
        assert_eq!(picked.label(), "Backups");
        let unnamed =
            Destination::PhoneFolder { uri: "content://tree/x".into(), label: String::new() };
        assert_eq!(unnamed.label(), "content://tree/x");
        let from_a_computer =
            Destination::PhoneFolder { uri: "/home/me/backups".into(), label: "Backups".into() };
        assert!(from_a_computer.validate().is_err());
    }

    #[test]
    fn labels_and_normalising() {
        let d = Destination::Gcs {
            bucket: " backups ".into(),
            prefix: "/jatayu/sam/".into(),
            credentials_file: Some("  ".into()),
        }
        .normalized();
        assert_eq!(d.label(), "gs://backups/jatayu/sam");
        assert_eq!(
            d,
            Destination::Gcs {
                bucket: "backups".into(),
                prefix: "jatayu/sam".into(),
                credentials_file: None
            }
        );
    }

    #[test]
    fn a_status_for_another_destination_starts_fresh() {
        let folder = Destination::Folder { path: "/mnt/a".into() };
        let status = BackupStatus {
            destination: Some(folder.label()),
            last_success: Some(Timestamp::now()),
            ..BackupStatus::default()
        };
        assert_eq!(status.for_destination(&folder), status);
        let other = Destination::Folder { path: "/mnt/b".into() };
        let fresh = status.for_destination(&other);
        assert_eq!(fresh.last_success, None);
        assert_eq!(fresh.destination.as_deref(), Some("/mnt/b"));
    }

    fn server_keys(server: u8, user: &crate::id::UserId) -> BackupKeys {
        let k = crate::server_backup::ServerBackupKey::from_bytes([server; 32]);
        BackupKeys::from_server_key(&k.for_user(user))
    }

    #[test]
    fn a_server_key_opens_only_its_own_users_chunks_manifests_and_header() {
        let (a, b) = (crate::id::UserId::new(), crate::id::UserId::new());
        let ka = server_keys(1, &a);
        assert_eq!(ka.scheme(), Scheme::Server);
        let name = ka.chunk_name(b"hello");
        let sealed = ka.seal_chunk(&name, b"hello").unwrap();
        assert_eq!(ka.open_chunk(&name, &sealed).unwrap(), b"hello");
        let manifest = ka.seal_manifest("2026-11-14T030512Z", b"{}").unwrap();
        assert!(ka.open_manifest("2026-11-14T030512Z", &manifest).is_ok());
        assert!(ka.open_manifest("2026-11-15T030512Z", &manifest).is_err());
        let header = ka.seal_header(b"header").unwrap();
        assert_eq!(ka.open_header(&header).unwrap(), b"header");

        let kb = server_keys(1, &b);
        assert!(kb.open_chunk(&name, &sealed).is_err());
        assert!(kb.open_manifest("2026-11-14T030512Z", &manifest).is_err());
        assert!(kb.open_header(&header).is_err());
        assert_ne!(ka.repository_id(), kb.repository_id());
        assert_ne!(ka.chunk_name(b"x"), kb.chunk_name(b"x"));
        // Another server key is no better.
        assert!(server_keys(2, &a).open_chunk(&name, &sealed).is_err());
        assert_eq!(ka.repository_id(), server_keys(1, &a).repository_id());
    }

    #[test]
    fn a_vault_scheme_chunk_does_not_open_as_a_server_one_nor_the_reverse() {
        // Same key material, different labels and AAD: no overlap.
        let user = crate::id::UserId::new();
        let server = server_keys(3, &user);
        let vault = keys(3);
        let name = vault.chunk_name(b"x");
        let sealed = vault.seal_chunk(&name, b"x").unwrap();
        assert!(server.open_chunk(&name, &sealed).is_err());
        let name = server.chunk_name(b"x");
        let sealed = server.seal_chunk(&name, b"x").unwrap();
        assert!(vault.open_chunk(&name, &sealed).is_err());
        assert_eq!(vault.scheme(), Scheme::Vault);
    }

    #[test]
    fn a_vault_keyed_backup_has_no_sealed_header() {
        assert!(keys(1).seal_header(b"x").is_err());
        assert!(keys(1).open_header(b"x").is_err());
    }

    #[test]
    fn a_name_is_one_step_down_and_windows_keeps_fewer() {
        for name in ["a.jpg", ".hidden", "a b (1)", "console.log"] {
            assert!(part_is_safe(name, false) && part_is_safe(name, true), "{name:?}");
        }
        for name in ["", ".", "..", "a/b", "/a", "a/", "a\0b"] {
            assert!(!part_is_safe(name, false), "{name:?}");
        }
        for name in ["a\\b", "C:", "a:b", "what?", "name.", "name ", "CON", "nul.txt", "Com1 .log"]
        {
            assert!(part_is_safe(name, false), "{name:?}");
            assert!(!part_is_safe(name, true), "{name:?}");
        }
    }

    #[test]
    fn a_name_that_cannot_be_kept_gets_one_of_its_own() {
        let windows = NameRules { windows: true, case_insensitive: true };
        let names = restored_names(&["a_b.txt", "a:b.txt", "CON/x.", "../y", "/z"], windows);
        assert_eq!(
            names,
            [
                Some("a_b.txt".to_string()),
                Some("a_b (2).txt".to_string()),
                Some("_CON/x_".to_string()),
                None,
                None,
            ]
        );
    }

    #[test]
    fn names_that_differ_only_in_case_are_kept_apart_where_the_disk_takes_them_for_one() {
        let paths = ["Photos/a.jpg", "photos/A.jpg", "photos/b.jpg"];
        let folding = NameRules { windows: false, case_insensitive: true };
        let exact = NameRules { windows: false, case_insensitive: false };
        let names: Vec<_> = restored_names(&paths, folding).into_iter().flatten().collect();
        assert_eq!(names, ["Photos/a.jpg", "Photos/A (2).jpg", "Photos/b.jpg"]);
        let names: Vec<_> = restored_names(&paths, exact).into_iter().flatten().collect();
        assert_eq!(names, paths);
    }
}
