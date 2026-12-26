//! The assembly point.
//!
//! [`jatayu_core`] deliberately knows nothing about which storage backends
//! exist, and the backends know nothing about each other. This crate is
//! where they are introduced, so that both front ends -- the desktop shell
//! and the CLI -- get an identical set of backends, an identical default
//! vault location, and identical open/create semantics.
//!
//! Adding a storage backend means implementing
//! [`jatayu_core::StoreFactory`] and adding one line to [`registry`].

pub mod autounlock;
/// Whether this process serves one person or several: see [`jatayu_core::host`].
pub use jatayu_core::host;
pub mod layout;
pub mod system;
pub mod usage;
pub mod users;

use jatayu_core::store::{BackendInfo, BackendRegistry, BackendSettings, SettingSpec};
use jatayu_core::{Error, Result, Vault, VaultConfig};
use jatayu_store_postgres::PostgresFactory;
use jatayu_store_sqlite::SqliteFactory;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

/// The newest store schema this build reads, which a backup records so that an
/// older build is not handed a copy it cannot open.
pub use jatayu_store_sql::schema::SCHEMA_VERSION;

/// The backend the UI offers first.
pub const DEFAULT_BACKEND: &str = jatayu_store_sqlite::BACKEND_ID;

/// Every storage backend this build knows how to open.
///
/// Registration order is picker order, and it is deliberate: the local
/// database first, because it is the right answer for one person on one
/// machine and needs nothing configured.
pub fn registry() -> Arc<BackendRegistry> {
    let mut reg = BackendRegistry::new();
    reg.register(SqliteFactory).register(PostgresFactory);
    Arc::new(reg)
}

/// What the vault-creation screen needs about each backend.
pub fn available_backends() -> Vec<BackendInfo> {
    registry().describe_all()
}

/// What `backend` must be configured with before it can be opened.
///
/// Empty for a backend that needs only a directory. The interface asks this
/// so it can render the fields for a chosen backend without knowing that
/// Postgres, or anything after it, exists.
pub fn backend_settings(backend: &str) -> Result<Vec<SettingSpec>> {
    registry().settings_for(backend).ok_or_else(|| Error::UnknownBackend(backend.to_string()))
}

/// Reject a backend configuration that would fail at open time.
///
/// Called before a vault is created, so that a missing connection URL is a
/// message on the setup screen rather than a half-made vault directory with
/// a header in it and no database behind it.
pub fn validate_settings(backend: &str, settings: &BackendSettings) -> Result<()> {
    for spec in backend_settings(backend)? {
        if spec.required
            && settings.get(spec.key).is_none()
            && !registry().supplied_by_environment(backend, spec.key)
        {
            return Err(Error::Invalid(format!(
                "the {backend} backend needs {}, and none was given",
                spec.label.to_lowercase()
            )));
        }
    }
    Ok(())
}

/// Where a vault lives when the user has not chosen somewhere else.
///
/// Uses the platform's data directory rather than the document directory:
/// the vault is an opaque store with its own internal layout, not a file the
/// user is expected to open by hand. It is still a real directory wherever
/// the records live -- a Postgres vault keeps its header, its lock and its
/// search index here and only its rows on the server -- so this is the path
/// to point at when someone asks where their journal is.
pub fn default_vault_dir() -> PathBuf {
    data_dir()
}

/// The platform's data directory for this application: the default vault,
/// and beside it whatever is per machine rather than per vault (downloaded
/// models).
pub fn data_dir() -> PathBuf {
    if let Some(sandbox) = test_sandbox() {
        return sandbox.join("data");
    }
    if let Some(dirs) = APP_DIRS.get() {
        return dirs.data.clone();
    }
    project_dirs().map(|d| d.data_dir().to_path_buf()).unwrap_or_else(|| PathBuf::from(".jatayu"))
}

/// Where this machine keeps what is its own rather than a vault's: the
/// models it downloaded.
///
/// [`data_dir`], except in a test binary, which reads the real folder here
/// too: a model is
/// gigabytes, the same for everybody, and the speech tests are written
/// against the copy already installed. Nothing in it is anybody's data.
pub fn machine_data_dir() -> PathBuf {
    if under_test() {
        return project_dirs()
            .map(|d| d.data_dir().to_path_buf())
            .unwrap_or_else(|| PathBuf::from(".jatayu"));
    }
    data_dir()
}

/// The folders a platform hands this application itself, where there is no
/// home directory to derive them from. See [`set_app_dirs`].
struct AppDirs {
    config: PathBuf,
    data: PathBuf,
}

static APP_DIRS: OnceLock<AppDirs> = OnceLock::new();

/// Use these as [`config_dir`] and [`data_dir`] for the rest of the process.
///
/// For a phone: an Android app has no `$HOME`, so the platform directories
/// below come back empty and every setting would land relative to `/`, which
/// it cannot write. Its folders are the app's private storage, which only the
/// platform knows -- Tauri asks it -- so the phone shell sets them once at
/// startup, before anything reads a setting. The first call wins. The
/// files folder offered by default goes in `data` too.
pub fn set_app_dirs(config: PathBuf, data: PathBuf) {
    jatayu_core::files::disk::set_default_parent(data.clone());
    let _ = APP_DIRS.set(AppDirs { config, data });
}

/// This application's platform directories.
/// The platform directories for this application: `~/.config/jatayu` and
/// `~/.local/share/jatayu` on Linux (from the application name alone),
/// `~/Library/Application Support/app.Jatayu-Vault.Jatayu` on macOS and
/// `%APPDATA%\\Jatayu Vault\\Jatayu` on Windows.
///
/// The organisation is "Jatayu Vault", not "Jatayu", for macOS: there the
/// folder is `<qualifier>.<organisation>.<application>`, and `app.Jatayu.Jatayu`
/// would be the very folder Tauri keeps the webview in under the bundle id
/// `app.jatayu.Jatayu` -- the same directory on a case-insensitive disk,
/// which most Macs have.
fn project_dirs() -> Option<directories::ProjectDirs> {
    directories::ProjectDirs::from("app", "Jatayu Vault", "Jatayu")
}

/// Where this application keeps its own settings, as opposed to a vault.
///
/// The pointer to the last vault, the server's configuration and certificate,
/// the list of paired devices, the servers this copy has paired *with*. None of
/// it is vault content and none of it belongs in a vault directory -- which
/// matters most for the two credentials among it, because `jatayu backup`
/// copies a vault and a private key kept there would end up in every backup
/// somebody ever made.
pub fn config_dir() -> PathBuf {
    if let Some(sandbox) = test_sandbox() {
        return sandbox.join("config");
    }
    if let Some(dirs) = APP_DIRS.get() {
        return dirs.config.clone();
    }
    project_dirs()
        .map(|d| d.config_dir().to_path_buf())
        .unwrap_or_else(|| PathBuf::from(".jatayu-config"))
}

/// Is this process a cargo test binary?
///
/// A test must never read or write the person's own vault, settings or
/// keychain, and it cannot be left to each test to remember that -- the
/// pointer to the last vault was overwritten by every test that opened a
/// `Service` for a week before anybody noticed. `cfg(test)` does not reach
/// across crates, so this asks where the running executable is instead --
/// see [`jatayu_core::fsutil::is_test_binary`]. Nothing a person runs
/// lives where cargo keeps its test binaries: `cargo run` and `cargo build`
/// copy a program up to `target/<profile>/`.
pub fn under_test() -> bool {
    jatayu_core::fsutil::under_test()
}

#[cfg(test)]
fn is_test_binary(exe: &std::path::Path) -> bool {
    jatayu_core::fsutil::is_test_binary(exe)
}

/// Where a test binary's "platform" directories are, in place of the real
/// ones. `None` outside a test.
///
/// One fixed directory under the temporary directory rather than one per
/// process, so that running the suite does not leave a directory behind
/// every time; what lands in it is a pointer file and the odd settings file,
/// and no test relies on being alone there.
fn test_sandbox() -> Option<PathBuf> {
    under_test().then(|| std::env::temp_dir().join("jatayu-test-home"))
}

/// Where the shell records the vault it last had open.
///
/// A vault need not live in [`default_vault_dir`] -- someone may keep theirs
/// on an external disk or in a synced folder -- and being sent back to the
/// default location on every launch would make that unusable. This file is a
/// pointer and nothing else: it holds a path, never a key, a password or any
/// entry content. The default location is public knowledge anyway.
fn last_vault_pointer() -> Option<PathBuf> {
    Some(config_dir().join("last-vault"))
}

/// The vault the previous session left open, if one was recorded.
///
/// The path comes back exactly as it was recorded. Whether a vault is still
/// there is the caller's question to ask -- an unplugged drive is not an
/// error here, it just means the default location should be used instead.
pub fn last_vault() -> Option<PathBuf> {
    read_pointer(&last_vault_pointer()?)
}

/// Record `path` as the vault to reopen on the next launch.
pub fn remember_vault(path: &Path) -> Result<()> {
    let file = last_vault_pointer().ok_or_else(|| {
        Error::Invalid("this platform has no config directory to record the vault in".into())
    })?;
    write_pointer(&file, path)
}

/// Where vaults restored from a backup go, each in a folder of its own.
///
/// Beside [`data_dir`], not in it: that folder is the vault being replaced,
/// more often than not, and somebody who clears it away afterwards must not
/// take the new one with it. A phone's app can write only inside its own
/// folder, and nobody clears that by hand, so there it is inside.
pub fn restored_dir() -> PathBuf {
    let data = data_dir();
    match data.file_name() {
        Some(name) if APP_DIRS.get().is_none() => {
            let mut name = name.to_os_string();
            name.push("-restored");
            data.with_file_name(name)
        }
        _ => data.join("restored"),
    }
}

/// A vault on this computer that is not, or was not, the one opened at launch:
/// one a restore took the place of, or one restored and never opened.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OtherVault {
    pub path: PathBuf,
    /// When it was last left for another; `None` for one not opened yet.
    pub until: Option<jiff::Timestamp>,
}

/// The vaults left behind here, the last one first. All of them, not only the
/// last: after two restores the one with the newest work in it is the one
/// before both. Paths, as [`last_vault`]'s is, and as little a promise that
/// anything is there.
pub fn other_vaults() -> Vec<OtherVault> {
    let recorded = std::fs::read_to_string(other_vaults_file()).unwrap_or_default();
    recorded
        .lines()
        .filter_map(|line| {
            let (until, path) = line.split_once(' ')?;
            Some(OtherVault { path: resolve_pointer(path)?, until: until.parse().ok() })
        })
        .collect()
}

/// Record that the vault at `path` was left for another just now, or, with
/// `opened` false, that it is here and has never been opened.
pub fn remember_other_vault(path: &Path, opened: bool) -> Result<()> {
    let until = opened.then(jiff::Timestamp::now);
    let mut all = other_vaults();
    all.retain(|v| v.path != path);
    all.insert(0, OtherVault { path: path.to_path_buf(), until });
    let lines: Vec<String> = all
        .iter()
        .map(|v| {
            let until = v.until.map_or_else(|| "-".to_string(), |t| t.to_string());
            format!("{until} {}", recorded_as(&v.path).display())
        })
        .collect();
    write_record(&other_vaults_file(), &lines.join("\n"))
}

fn other_vaults_file() -> PathBuf {
    config_dir().join("other-vaults")
}

fn read_pointer(file: &Path) -> Option<PathBuf> {
    resolve_pointer(&std::fs::read_to_string(file).ok()?)
}

fn write_pointer(file: &Path, path: &Path) -> Result<()> {
    write_record(file, &recorded_as(path).to_string_lossy())
}

/// The path a record names, if it names one.
fn resolve_pointer(recorded: &str) -> Option<PathBuf> {
    let recorded = recorded.trim();
    if recorded.is_empty() {
        return None;
    }
    Some(match APP_DIRS.get() {
        Some(dirs) => from_the_app(&dirs.data, Path::new(recorded)),
        None => PathBuf::from(recorded),
    })
}

/// `path` as it is recorded: on a phone, from the app's own folder when it is
/// that or inside it, and so the same after an update; elsewhere, whole.
pub fn recorded_as(path: &Path) -> &Path {
    match APP_DIRS.get() {
        Some(dirs) => within_the_app(&dirs.data, path),
        None => path,
    }
}

fn write_record(file: &Path, text: &str) -> Result<()> {
    if let Some(parent) = file.parent() {
        // This directory comes to hold the engines' API keys and the MCP
        // tokens as well as this pointer, and whoever creates it sets its mode,
        // so it is created owner-only. See `fsutil::create_private_dir`.
        jatayu_core::fsutil::create_private_dir(parent)?;
    }
    std::fs::write(file, text.as_bytes()).map_err(|e| Error::io(file, e))
}

/// `path` as a phone records it: from the app's own folder, `data`, when it is
/// that or inside it. An iPhone gives the app a new folder with each update
/// and moves what was in the old one there, so a whole path would point at
/// nothing.
fn within_the_app<'a>(data: &Path, path: &'a Path) -> &'a Path {
    match path.strip_prefix(data) {
        Ok(inside) if inside.as_os_str().is_empty() => Path::new("."),
        Ok(inside) => inside,
        Err(_) => path,
    }
}

/// What [`within_the_app`] recorded, as a path again.
fn from_the_app(data: &Path, recorded: &Path) -> PathBuf {
    if recorded == Path::new(".") { data.to_path_buf() } else { data.join(recorded) }
}

/// Where the folder at `stored`, a whole path inside the folder an iPhone had
/// given this app before an update, is now. `None` when it has not moved, and
/// anywhere but on a phone.
pub fn moved_with_the_app(stored: &Path) -> Option<PathBuf> {
    let now = in_this_container(&APP_DIRS.get()?.data, stored)?;
    (!stored.is_dir() && now.is_dir()).then_some(now)
}

/// `stored` in the app container that holds `data`, when it lies among the
/// documents or the library of another one. An iPhone keeps an app's files
/// under `Containers/Data/Application/<id>`, and the id changes with updates.
fn in_this_container(data: &Path, stored: &Path) -> Option<PathBuf> {
    let (here, _) = app_container(data)?;
    let (there, inside) = app_container(stored)?;
    let kept = inside.starts_with("Documents") || inside.starts_with("Library");
    (kept && here != there).then(|| here.join(inside))
}

/// `path` as the iPhone app container it is in, and the rest of it.
fn app_container(path: &Path) -> Option<(PathBuf, PathBuf)> {
    let parts: Vec<_> = path.components().map(|c| c.as_os_str()).collect();
    let at = parts.windows(3).position(|w| w == ["Containers", "Data", "Application"])?;
    // The three names and the container's own id.
    let end = at + 4;
    (parts.len() >= end).then(|| (parts[..end].iter().collect(), parts[end..].iter().collect()))
}

/// Open the vault at `path`, or report that there is nothing there.
///
/// An encrypted vault comes back **locked**; call
/// [`jatayu_core::Vault::unlock`] with the password.
pub fn open(path: &Path) -> Result<Vault> {
    Vault::open(path, registry())
}

/// Open a vault's header without opening its storage backend.
///
/// For fixing a vault that cannot be opened the ordinary way: a database that
/// has moved, a password that has been rotated. See
/// [`jatayu_core::Vault::open_dormant`].
pub fn open_dormant(path: &Path) -> Result<Vault> {
    Vault::open_dormant(path, registry())
}

/// Create a new vault. Fails if one already exists at `path`.
pub fn create(path: &Path, config: VaultConfig) -> Result<Vault> {
    validate_settings(&config.backend, &config.settings)?;
    Vault::create(path, config, registry())
}

/// Open the vault at `path`, creating it from `config` if absent.
///
/// Returns the vault and whether it was created, so the caller can show a
/// welcome screen rather than a password prompt on first run.
pub fn open_or_create(path: &Path, config: VaultConfig) -> Result<(Vault, bool)> {
    if Vault::exists(path) { Ok((open(path)?, false)) } else { Ok((create(path, config)?, true)) }
}

/// Does a vault exist at `path`?
pub fn exists(path: &Path) -> bool {
    Vault::exists(path)
}

/// Reject a password the user would regret.
///
/// Deliberately minimal: length is the only property that reliably predicts
/// resistance to offline attack, and composition rules mostly push people
/// toward `Password1!`. There is no password recovery in Jatayu -- the
/// data key is wrapped by this password and nothing else -- so the UI must
/// say so loudly rather than lean on a strength meter.
pub fn validate_password(password: &str) -> Result<()> {
    let chars = password.chars().count();
    if chars < 8 {
        return Err(Error::Invalid(format!(
            "password must be at least 8 characters (got {chars})"
        )));
    }
    Ok(())
}

// The rest of this crate's tests moved to `tests/`, split by subject the way
// `jatayu_assistant::tools` is: they are end-to-end tests of a real vault
// over the real SQLite backend, and belong beside the other integration
// tests rather than inside the crate as unit tests. A few stay here because
// they exercise `read_pointer`, `write_pointer` and the other path helpers,
// which are private and therefore unreachable from a test outside this
// module.
#[cfg(test)]
mod tests {
    #[test]
    fn both_of_cargos_test_binary_layouts_are_recognised_and_a_program_is_not() {
        let root = tempfile::tempdir().unwrap();
        let profile = root.path().join("debug");
        // Until Rust 1.100.
        std::fs::create_dir_all(profile.join("deps")).unwrap();
        std::fs::create_dir_all(profile.join(".fingerprint")).unwrap();
        assert!(super::is_test_binary(&profile.join("deps/paths-0123")));
        // From 1.100.
        let unit = profile.join("build/jatayu-vault/1e018f75f4f54a85");
        std::fs::create_dir_all(unit.join("out")).unwrap();
        std::fs::create_dir_all(unit.join("fingerprint")).unwrap();
        assert!(super::is_test_binary(&unit.join("out/paths-1e018f75f4f54a85")));
        // What `cargo run` runs, and a build script's output directory
        // without a unit fingerprint beside it.
        assert!(!super::is_test_binary(&profile.join("jatayu-app")));
        let script = profile.join("build/jatayu-app-0123/out");
        std::fs::create_dir_all(&script).unwrap();
        assert!(!super::is_test_binary(&script.join("jatayu-app")));
    }

    use super::*;

    #[test]
    fn a_recorded_vault_path_round_trips() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("last-vault");
        let vault = dir.path().join("somewhere else/my vault");

        write_pointer(&file, &vault).unwrap();
        assert_eq!(read_pointer(&file), Some(vault));
    }

    #[test]
    fn a_phone_finds_its_vault_after_its_folder_moves() {
        let (before, after) = (Path::new("/apps/one/data"), Path::new("/apps/two/data"));
        let recorded = within_the_app(before, Path::new("/apps/one/data/restored/2026-12-24"));
        assert_eq!(from_the_app(after, recorded), after.join("restored/2026-12-24"));
        assert_eq!(from_the_app(after, within_the_app(before, before)), after);
        // One recorded whole, by an older build or for somewhere else, is as it was.
        assert_eq!(from_the_app(after, before), before);
    }

    #[test]
    fn a_folder_left_in_an_earlier_app_container_is_found_in_this_one() {
        let apps = Path::new("/var/mobile/Containers/Data/Application");
        let data = apps.join("NEW/Library/Application Support/app.jatayu.Jatayu");
        let before = apps.join("OLD/Library/Application Support/app.jatayu.Jatayu/Jatayu");
        assert_eq!(in_this_container(&data, &before), Some(data.join("Jatayu")));
        let documents = apps.join("OLD/Documents/Files");
        assert_eq!(in_this_container(&data, &documents), Some(apps.join("NEW/Documents/Files")));
        // Where it is already, in no app's container, and in one's scratch.
        assert_eq!(in_this_container(&data, &data.join("Jatayu")), None);
        assert_eq!(in_this_container(&data, Path::new("/home/somebody/Jatayu")), None);
        assert_eq!(in_this_container(&data, &apps.join("OLD/tmp/Jatayu")), None);
    }

    #[test]
    fn every_vault_left_behind_is_remembered_the_last_one_first() {
        let dir = tempfile::tempdir().unwrap();
        let [first, second, unopened] = ["first", "second one", "new"].map(|n| dir.path().join(n));
        remember_other_vault(&unopened, false).unwrap();
        remember_other_vault(&first, true).unwrap();
        remember_other_vault(&second, true).unwrap();
        remember_other_vault(&first, true).unwrap();
        // The file is every test's; these paths are only this one's.
        let here: Vec<_> =
            other_vaults().into_iter().filter(|v| v.path.starts_with(dir.path())).collect();
        assert_eq!(here.iter().map(|v| &v.path).collect::<Vec<_>>(), [&first, &second, &unopened]);
        assert_eq!(here.iter().map(|v| v.until.is_some()).collect::<Vec<_>>(), [true, true, false]);
    }

    #[test]
    fn recording_creates_the_config_directory() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("never/made/yet/last-vault");

        write_pointer(&file, Path::new("/tmp/vault")).unwrap();
        assert!(file.exists(), "parent directories should be created");
    }

    #[test]
    fn nothing_recorded_means_no_last_vault() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(read_pointer(&dir.path().join("absent")), None);

        // A truncated or hand-emptied pointer is "nothing recorded", not a
        // vault at the empty path.
        let blank = dir.path().join("blank");
        std::fs::write(&blank, "  \n").unwrap();
        assert_eq!(read_pointer(&blank), None);
    }
}
