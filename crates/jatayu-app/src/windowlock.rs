//! The lock over Jatayu's windows on this computer: Ctrl+L, the idle timer
//! and the Lock button. It is one for every window, so that an app opened from
//! its own icon opens on the lock screen too.
//!
//! This is neither the vault's lock nor the computer's ([`crate::screenlock`]).
//! It hides Jatayu's windows and no more: the vault stays open behind it, and
//! no command is refused under it.
//!
//! What is under it is written down, by vault, or quitting and pressing an
//! icon would get past it wherever the keychain opens the vault. A vault with
//! no password has nothing to prove the person with, and is never written.
//!
//! The shell lifts it, when it has itself seen a password or recovery code
//! accepted ([`proves`]), and never on a page's word.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use jatayu_core::VaultStatus;
use jatayu_service::error::CommandResult;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State, Window};

use crate::state::AppState;
use crate::{machine_config, windows};

/// Told to every window when the lock is set or lifted; the payload says which.
pub const EVENT: &str = "jatayu://windows-locked";

/// The vaults under the lock.
const FILE: &str = "window-lock.json";

/// Which vault was last looked at.
const LOOKED_AT: &str = "last-looked.json";

/// The keys of the vaults under the lock. See [`key_for`].
type Locked = BTreeSet<String>;

#[derive(Default)]
pub struct WindowLock {
    /// Read from the disk the first time it is wanted, and held while it is
    /// written, so that the two never part.
    locked: Mutex<Option<Locked>>,
    /// Whether each vault has a password, as it last said, for when it is too
    /// slow to say again.
    passwords: Mutex<BTreeMap<String, bool>>,
    /// The windows a lock is waiting for, by label. See [`window_hidden`].
    writing: Mutex<BTreeSet<String>>,
}

impl WindowLock {
    fn read<T>(&self, look: impl FnOnce(&Locked) -> T) -> T {
        let mut kept = self.locked.lock().unwrap_or_else(PoisonError::into_inner);
        look(kept.get_or_insert_with(|| machine_config::load(FILE)))
    }

    /// Put `key` under the lock or take it out, in memory and then on disk.
    /// Answers whether that changed anything.
    fn set(&self, key: &str, on: bool) -> bool {
        let mut kept = self.locked.lock().unwrap_or_else(PoisonError::into_inner);
        let locked = kept.get_or_insert_with(|| machine_config::load(FILE));
        let changed = change(locked, key, on);
        // A lock is written again even when it is held already, in case the
        // last writing of it failed. One that cannot be written still holds
        // for as long as Jatayu runs.
        if (on || changed)
            && let Err(e) = machine_config::save(FILE, locked)
        {
            tracing::warn!(error = %e, "could not write down the windows’ lock");
        }
        changed
    }

    /// Whether the vault `key` has a password: what it says now, or else what it
    /// last said.
    fn has_password(&self, key: &str, says: Option<bool>) -> Option<bool> {
        let mut known = self.passwords.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(says) = says {
            known.insert(key.to_string(), says);
        }
        known.get(key).copied()
    }

    fn writing(&self) -> MutexGuard<'_, BTreeSet<String>> {
        self.writing.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn change(locked: &mut Locked, key: &str, on: bool) -> bool {
    if on { locked.insert(key.to_string()) } else { locked.remove(key) }
}

/// What a vault is written down as: the connection it is looked at through, or
/// where it is on this computer. `None` when there is neither.
fn key_for(connection: Option<&str>, path: Option<&Path>) -> Option<String> {
    match connection {
        Some(id) => Some(format!("remote:{id}")),
        None => path.map(|path| format!("here:{}", path.display())),
    }
}

/// Whether a vault can be put under the lock: one with no password cannot.
/// `None` is a computer that did not answer, which is locked all the same.
fn lockable(encrypted: Option<bool>) -> bool {
    encrypted != Some(false)
}

/// Whether the vault `key` is under the lock. A vault with no password is not,
/// whatever was written about another that was once in the same place.
fn holds(locked: &Locked, key: &str, encrypted: Option<bool>) -> bool {
    lockable(encrypted) && locked.contains(key)
}

/// How long another computer has to say whether its vault has a password. What
/// is on screen stays there meanwhile.
const ANSWERS_IN: Duration = Duration::from_millis(300);

/// The key of the vault now looked at, and whether it has a password.
async fn looking_at(state: &AppState, lock: &WindowLock) -> Option<(String, Option<bool>)> {
    let session = state.session().as_session();
    let status = match session.connection() {
        Some(_) => tokio::time::timeout(ANSWERS_IN, session.status()).await.ok().flatten(),
        None => session.status().await,
    };
    looked(state, lock, status.as_ref())
}

/// [`looking_at`], given what the vault says of itself.
fn looked(
    state: &AppState,
    lock: &WindowLock,
    status: Option<&VaultStatus>,
) -> Option<(String, Option<bool>)> {
    let connection = state.session().as_session().connection();
    let key =
        key_for(connection.as_ref().map(|c| c.id.as_str()), status.map(|s| s.path.as_path()))?;
    let encrypted = lock.has_password(&key, status.map(|s| s.encrypted));
    Some((key, encrypted))
}

/// [`is_locked`] for a page that is starting, which has the vault's `status`
/// already. What it says of its password is kept for [`lock_windows`].
pub fn is_locked_for(state: &AppState, lock: &WindowLock, status: Option<&VaultStatus>) -> bool {
    looked(state, lock, status)
        .is_some_and(|(key, encrypted)| lock.read(|locked| holds(locked, &key, encrypted)))
}

/// Whether the windows are locked, for the vault now looked at.
pub async fn is_locked(state: &AppState, lock: &WindowLock) -> bool {
    // Nothing anywhere is locked, so another computer need not be asked.
    if lock.read(Locked::is_empty) {
        return false;
    }
    match looking_at(state, lock).await {
        Some((key, encrypted)) => lock.read(|locked| holds(locked, &key, encrypted)),
        None => false,
    }
}

/// Lock every window of Jatayu here. Answers `false`, and writes nothing, for
/// a vault with no password, and when no vault is open. With `wait` it answers
/// once the others have written out what was typed in them, for a caller about
/// to close the vault they write to.
#[tauri::command]
pub async fn lock_windows(
    window: Window,
    state: State<'_, AppState>,
    lock: State<'_, WindowLock>,
    wait: bool,
) -> CommandResult<bool> {
    let app = window.app_handle();
    let Some((key, encrypted)) = looking_at(&state, &lock).await else { return Ok(false) };
    if !lockable(encrypted) {
        return Ok(false);
    }
    // Held before it is told, so that a page that asks on hearing it is told
    // the same.
    lock.set(&key, true);
    if !wait {
        tell(app, true);
        return Ok(true);
    }
    // Before they are told, so that none can answer too soon.
    *lock.writing() = windows::with_pages(app).filter(|label| label != window.label()).collect();
    tell(app, true);
    let deadline = tokio::time::Instant::now() + crate::CLOSE_GRACE;
    while still_writing(app, &lock) && tokio::time::Instant::now() < deadline {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    Ok(true)
}

/// A page's word that it is on its lock screen, with nothing left to write.
#[tauri::command]
pub fn window_hidden(window: Window, lock: State<'_, WindowLock>) {
    lock.writing().remove(window.label());
}

/// Whether a window the lock waits for is still open and has not answered.
fn still_writing(app: &AppHandle, lock: &WindowLock) -> bool {
    lock.writing().iter().any(|label| app.get_webview_window(label).is_some())
}

/// Whether the service command `name`, having succeeded, has shown that the
/// person is who they say: it was given the password or the recovery code.
pub(crate) fn proves(name: &str) -> bool {
    matches!(name, "unlock" | "verify_password" | "reset_password_with_recovery")
}

/// Lift the lock on the vault now looked at, after its password or recovery
/// code was accepted.
pub async fn lift(app: &AppHandle) {
    let lock = app.state::<WindowLock>();
    if lock.read(Locked::is_empty) {
        return;
    }
    let state = app.state::<AppState>();
    let Some((key, _)) = looking_at(&state, &lock).await else { return };
    if lock.set(&key, false) {
        tell(app, false);
    }
}

fn tell(app: &AppHandle, locked: bool) {
    if let Err(e) = app.emit(EVENT, locked) {
        tracing::warn!(error = %e, "could not tell the windows about their lock");
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct LastLooked {
    remote: bool,
}

/// Note which vault was last looked at, for a start from an app's icon:
/// another computer's, or one here.
pub fn looked_at(remote: bool) {
    if let Err(e) = machine_config::save(LOOKED_AT, &LastLooked { remote }) {
        tracing::warn!(error = %e, "could not note which vault was looked at");
    }
}

/// Whether the vault last looked at was another computer's.
pub fn last_was_remote() -> bool {
    machine_config::load::<LastLooked>(LOOKED_AT).remote
}

#[cfg(test)]
mod tests {
    use super::*;

    fn here(path: &str) -> String {
        key_for(None, Some(Path::new(path))).unwrap()
    }

    #[test]
    fn a_vault_is_known_by_its_connection_or_else_by_where_it_is() {
        assert_eq!(here("/home/a/vault"), "here:/home/a/vault");
        // The path another computer gives is its own business.
        assert_eq!(key_for(Some("ab12"), Some(Path::new("/srv"))).unwrap(), "remote:ab12");
        assert_eq!(key_for(Some("ab12"), None).unwrap(), "remote:ab12");
        assert_eq!(key_for(None, None), None);
    }

    #[test]
    fn a_vault_with_no_password_is_never_locked() {
        assert!(!lockable(Some(false)));
        assert!(lockable(Some(true)));
        assert!(lockable(None), "a computer that did not answer keeps its lock");
        let locked = Locked::from([here("/a")]);
        assert!(!holds(&locked, &here("/a"), Some(false)));
        assert!(holds(&locked, &here("/a"), None));
    }

    #[test]
    fn a_vault_too_slow_to_say_goes_by_what_it_last_said() {
        let lock = WindowLock::default();
        assert_eq!(lock.has_password("remote:a", None), None);
        assert_eq!(lock.has_password("remote:a", Some(false)), Some(false));
        assert_eq!(lock.has_password("remote:a", None), Some(false));
        assert_eq!(lock.has_password("remote:b", None), None, "another's is its own");
        assert_eq!(lock.has_password("remote:a", Some(true)), Some(true));
        assert_eq!(lock.has_password("remote:a", None), Some(true));
    }

    #[test]
    fn one_vaults_lock_is_not_anothers() {
        let mut locked = Locked::new();
        assert!(change(&mut locked, &here("/a"), true));
        assert!(holds(&locked, &here("/a"), Some(true)));
        assert!(!holds(&locked, &here("/b"), Some(true)));
        assert!(!holds(&locked, "remote:/a", Some(true)));
        assert!(!change(&mut locked, &here("/b"), false));
        assert!(holds(&locked, &here("/a"), Some(true)));
        assert!(change(&mut locked, &here("/a"), false));
        assert!(!holds(&locked, &here("/a"), Some(true)));
    }

    #[test]
    fn what_is_written_is_the_list_of_locked_vaults() {
        let mut locked = Locked::new();
        change(&mut locked, "remote:ab12", true);
        change(&mut locked, &here("/a"), true);
        change(&mut locked, &here("/a"), true);
        let written = serde_json::to_string(&locked).unwrap();
        assert_eq!(written, r#"["here:/a","remote:ab12"]"#);
        assert_eq!(serde_json::from_str::<Locked>(&written).unwrap(), locked);
        let looked = serde_json::to_string(&LastLooked { remote: true }).unwrap();
        assert_eq!(looked, r#"{"remote":true}"#);
    }

    #[test]
    fn only_a_password_or_a_recovery_code_lifts_it() {
        for name in ["unlock", "verify_password", "reset_password_with_recovery"] {
            assert!(proves(name), "{name}");
            assert!(jatayu_service::command::find(name).is_some(), "{name} is not a command");
        }
        for name in ["lock", "status", "touch", "change_password", "set_recovery_code"] {
            assert!(!proves(name), "{name}");
        }
    }
}
