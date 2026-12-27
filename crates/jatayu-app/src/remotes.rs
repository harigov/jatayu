//! Where a client remembers the servers it has paired with.
//!
//! Two halves, kept apart on purpose. The *connection* -- a host, a name, and
//! the certificate to pin -- goes in a file beside the application's other
//! settings, because it is configuration and losing it costs a re-pairing. The
//! *token* goes in the operating system's keychain, because it is a bearer
//! credential to an unlocked vault and a file in a home directory is readable
//! by anything running as that user.
//!
//! # When the keychain is not there
//!
//! A Linux session with no secret service, a container, a machine where the
//! user declined. The honest answer is to say so and refuse to connect rather
//! than quietly writing the token to a file the user thinks is settings: the
//! difference between "your token is in your keychain" and "your token is in
//! `~/.config`" is exactly the thing somebody choosing to self-host cares
//! about, and it must not be decided silently.
//!
//! # Android
//!
//! The keychain library reaches no store there. What the keychain buys on a
//! desktop -- a token no other program running as this user can read -- is
//! what Android gives every app's private storage: each app runs as a user of
//! its own, and its data directory is readable by that user alone. So on a
//! phone the token goes in a file there (`tokens.json`, beside
//! `remotes.json`), and nowhere a home directory would put it.

use jatayu_server::client::Connection;
use jatayu_service::error::{CommandError, CommandResult};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::Mutex;

// One token store, picked once: the keychain everywhere but Android, a
// private file there.
#[cfg(not(target_os = "android"))]
mod keyring;
#[cfg(not(target_os = "android"))]
use self::keyring as store;
#[cfg(target_os = "android")]
mod file;
#[cfg(target_os = "android")]
use self::file as store;

use store::{delete_token, put_token};
pub use store::{forget_admin_token, forget_unlock_key, put_unlock_key, token, unlock_key};

const FILE: &str = "remotes.json";

#[derive(Debug, Default, Serialize, Deserialize)]
struct File {
    #[serde(default)]
    connections: Vec<Connection>,
    /// The connections, by id, whose windows here stay open while the person
    /// is signed in to this computer. See [`trusts_login`].
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    trusts_login: BTreeSet<String>,
}

impl File {
    /// Keep `connection`, in place of any row for the same server (see
    /// [`remember`]). Answers the rows it replaced. What was chosen about a
    /// replaced pairing goes with it: the new one is another device on the
    /// server, and is asked again.
    fn pair(&mut self, connection: &Connection) -> Vec<Connection> {
        let (stale, kept): (Vec<_>, Vec<_>) = std::mem::take(&mut self.connections)
            .into_iter()
            .partition(|c| c.id == connection.id || same_server(c, connection));
        self.connections = kept;
        let mut connection = connection.clone();
        if connection.lends_desk.is_none() {
            let same = stale.iter().find(|c| c.id == connection.id);
            connection.lends_desk = same.and_then(|c| c.lends_desk);
        }
        self.connections.push(connection.clone());
        for old in stale.iter().filter(|c| c.id != connection.id) {
            self.trusts_login.remove(&old.id);
        }
        stale
    }

    /// Drop the row `id`, and what was chosen about it. Answers the row.
    fn unpair(&mut self, id: &str) -> Vec<Connection> {
        let (gone, kept): (Vec<_>, Vec<_>) =
            std::mem::take(&mut self.connections).into_iter().partition(|c| c.id == id);
        self.connections = kept;
        self.trusts_login.remove(id);
        gone
    }
}

/// One writer at a time: the file is read, changed and written whole, and a
/// pairing made while a switch is flipped must not undo the other.
static WRITING: Mutex<()> = Mutex::new(());

fn path() -> PathBuf {
    jatayu_vault::config_dir().join(FILE)
}

fn read() -> File {
    std::fs::read_to_string(path())
        .ok()
        .and_then(|text| serde_json::from_str::<File>(&text).ok())
        .unwrap_or_default()
}

pub fn list() -> Vec<Connection> {
    read().connections
}

fn write(file: &File) -> CommandResult<()> {
    let path = path();
    if let Some(parent) = path.parent() {
        jatayu_core::fsutil::create_private_dir(parent)
            .map_err(|e| CommandError::new("io", format!("{}: {e}", parent.display())))?;
    }
    let text = serde_json::to_string_pretty(file)
        .map_err(|e| CommandError::new("internal", e.to_string()))?;
    jatayu_core::fsutil::write_atomic(&path, text.as_bytes(), "remotes")
        .map_err(|e| CommandError::new("io", e.to_string()))
}

/// Record a pairing: the connection to a file, the token to the keychain.
///
/// The token first. A connection saved without one is a row in the picker that
/// cannot be used, and the reverse -- a token with nothing pointing at it -- is
/// merely an unused keychain entry.
pub fn remember(connection: &Connection, token: &str) -> CommandResult<()> {
    put_token(&connection.id, token)?;
    // Pairing again with a computer already paired -- the app set up anew, a
    // link carried over twice -- makes a new device there, with a new id,
    // and here a second row with no way to tell them apart. The new pairing
    // replaces the old one, token and all.
    let stale = {
        let _one = WRITING.lock().unwrap_or_else(|e| e.into_inner());
        let mut file = read();
        let stale = file.pair(connection);
        write(&file)?;
        stale
    };
    if !jatayu_vault::under_test() {
        for old in stale.iter().filter(|c| c.id != connection.id) {
            delete_token(&old.id);
            // This device's half of that pairing's vault key goes with it:
            // the server dropped its half when the old device row went.
            forget_unlock_key(old);
        }
    }
    Ok(())
}

/// The same server: the same certificate, or, where nothing was pinned, the
/// same address. Not the vault's name as well: a pairing is with the
/// server, not with whichever vault it serves -- its device list and its
/// certificate are its installation's, kept beside its settings
/// (`jatayu_server::prepare`), so a token from the older row reaches the
/// very same server, whatever vault it holds now, and nothing is lost by
/// forgetting it. A vault renamed, or another served, keeps its row too.
///
/// On a server holding several people's vaults the pairing is with the
/// server *and the person*: a second person signing in on a shared laptop
/// is not the first one pairing again, and replacing the first's row would
/// delete their token (and their device key) for a server they still use. So
/// the sign-in name is part of the identity; on a personal server it is
/// empty on both sides and nothing changes.
fn same_server(a: &Connection, b: &Connection) -> bool {
    a.user == b.user && same_place(&a.host, &a.fingerprint, &b.host, &b.fingerprint)
}

fn same_place(host_a: &str, print_a: &str, host_b: &str, print_b: &str) -> bool {
    if print_a.is_empty() || print_b.is_empty() { host_a == host_b } else { print_a == print_b }
}

/// The device id this device holds on the server at `host` (pinned to
/// `fingerprint`, when the link had one) for `user`, if it has paired or
/// signed in there before. A sign-in sends it so the server can revoke that
/// row: `remember` drops the old token here, and nothing else would tell the
/// server the row is dead.
pub fn previous_device(host: &str, fingerprint: &str, user: &str) -> Option<String> {
    let user = user.trim().to_lowercase();
    list()
        .into_iter()
        .find(|c| c.user == user && same_place(&c.host, &c.fingerprint, host, fingerprint))
        .map(|c| c.id)
}

pub fn forget(id: &str) -> CommandResult<()> {
    let (gone, connections) = {
        let _one = WRITING.lock().unwrap_or_else(|e| e.into_inner());
        let mut file = read();
        let gone = file.unpair(id);
        write(&file)?;
        (gone, file.connections)
    };
    // Best-effort: the connection is gone from the picker either way, and a
    // token with nothing pointing at it cannot be used from here.
    if jatayu_vault::under_test() {
        return Ok(());
    }
    delete_token(id);
    // The device's half of the vault key too: it names the connection, so it
    // is found by the row that is going.
    for connection in &gone {
        forget_unlock_key(connection);
        // The administrator's token is the server's, not this pairing's: it goes
        // only with the last row that names the server, so forgetting one
        // person on a shared laptop does not cost another their access.
        if !server_still_paired(&connections, connection) {
            forget_admin_token(connection);
        }
    }
    // Whatever else this shell keeps about the connection goes with it.
    crate::remote::forget_connection(id);
    Ok(())
}

/// A test does not reach this computer's keychain; see
/// [`jatayu_vault::under_test`].
fn refuse_under_test() -> CommandResult<()> {
    if jatayu_vault::under_test() {
        return Err(CommandError::new(
            "no_keychain",
            "a test may not use this computer’s keychain",
        ));
    }
    Ok(())
}

// ---- this device's half of the vault key ---------------------------------
//
// For a server that restarted: the device keeps a random key of its own in
// the keychain, the server keeps the vault's key wrapped under it, and the
// device sends its half back when it finds the vault locked. See
// `jatayu_core::vault::device_key`.
//
// Filed beside the token, under the same service, but in an account of its
// own -- `device-unlock:...` -- that cannot be a bare device id's, and so
// cannot collide with a token or with an autounlock `vault-key:` entry. The
// same rule as for the token holds: no keychain, no key; it is never written
// to a settings file. On a phone it goes in the private tokens file, under
// `unlock:<connection id>`.

/// Whether this device keeps a half of `connection`'s vault key.
pub fn has_unlock_key(connection: &Connection) -> bool {
    unlock_key(connection).is_some()
}

// ---- signing in to this computer as the lock ------------------------------
//
// A window on a vault elsewhere hides itself when left alone and asks for the
// vault's password to come back. What that guards is the screen, not the
// vault: the token that reads the vault is in this computer's keychain,
// which signing in here opens, and quitting and starting the app again goes
// straight back in while the vault is open on the other computer. So the
// person may say that their login here is the lock, and the window then does
// not lock itself on a timer -- the same thing the local switch (`autounlock`)
// does for a vault on this computer.
//
// A choice about this computer, not a secret: it goes in the file, beside the
// connection it is about, and with it when the connection is forgotten. The
// vault on the other computer is not told and nothing there changes.

/// Whether windows on `id` stay open while the person is signed in here.
pub fn trusts_login(id: &str) -> bool {
    read().trusts_login.contains(id)
}

/// Say whether windows on the connection `id` stay open while the person is
/// signed in here. A connection this computer does not know is refused, so a
/// choice never outlives the pairing it was about.
#[cfg_attr(mobile, allow(dead_code))] // A phone has the app lock instead.
pub fn set_trusts_login(id: &str, on: bool) -> CommandResult<()> {
    let _one = WRITING.lock().unwrap_or_else(|e| e.into_inner());
    let mut file = read();
    if !file.connections.iter().any(|c| c.id == id) {
        return Err(CommandError::new("not_found", "this computer isn’t paired with that vault"));
    }
    let changed =
        if on { file.trusts_login.insert(id.to_string()) } else { file.trusts_login.remove(id) };
    if changed { write(&file) } else { Ok(()) }
}

// ---- being used by the other computer -------------------------------------------
//
// Jatayu on the computer holding the vault can open apps here, see this screen
// and use its mouse and keyboard only when the person at *this* computer has
// said so. The answer is kept on the connection's row, so it goes when the
// pairing does, and it is read where the request arrives: the other computer's
// word for it counts for nothing.

/// Whether the person lets Jatayu on the connection `id` use this computer.
/// Never asked is a no.
#[cfg_attr(mobile, allow(dead_code))] // A phone has no desk to lend.
pub fn lends_desk(id: &str) -> bool {
    read().connections.iter().any(|c| c.id == id && c.lends_desk == Some(true))
}

/// Keep the person's answer for the connection `id`.
pub fn set_lends_desk(id: &str, on: bool) -> CommandResult<()> {
    let _one = WRITING.lock().unwrap_or_else(|e| e.into_inner());
    let mut file = read();
    let Some(connection) = file.connections.iter_mut().find(|c| c.id == id) else {
        return Err(CommandError::new("not_found", "this computer isn’t paired with that vault"));
    };
    connection.lends_desk = Some(on);
    write(&file)
}

/// `connection` with the answer as it is kept now: a client holds the row as it
/// was when it connected.
pub fn as_kept(mut connection: Connection) -> Connection {
    if let Some(kept) = list().into_iter().find(|c| c.id == connection.id) {
        connection.lends_desk = kept.lends_desk;
    }
    connection
}

// ---- the administrator's token --------------------------------------------------
//
// On a server holding several people's vaults the administrator may use the
// Server page of Settings from a person's own connection, by pasting a token
// `jatayu admin token` printed on the server. The token is a bearer credential
// to every administrator's route, so it is kept as the device token is: in the
// keychain, never in a settings file, never in the webview after it has been
// pasted. It is filed under the *server* -- its certificate, or its address where
// nothing was pinned -- and not under a connection id or a person, because it
// belongs to the server's administration: two people on one laptop share it, and
// forgetting one of them keeps it ([`forget`]).
//
// An account of its own, `admin-token:...`, that cannot be a bare device id's,
// `vault-key:...` or `device-unlock:...`. On a phone it goes in the private tokens
// file under `admin:<server>`.

/// The server `connection` is to: the certificate it pinned, or where nothing
/// was pinned, its address.
fn server_of(connection: &Connection) -> &str {
    if connection.fingerprint.is_empty() { &connection.host } else { &connection.fingerprint }
}

/// Whether some row in `remaining` is still paired with `gone`'s server.
fn server_still_paired(remaining: &[Connection], gone: &Connection) -> bool {
    remaining.iter().any(|c| server_of(c) == server_of(gone))
}

/// Keep the administrator's token for `connection`'s server.
#[cfg_attr(mobile, allow(dead_code))] // The admin page is the desktop's.
pub fn put_admin_token(connection: &Connection, token: &str) -> CommandResult<()> {
    store::put_admin_token(connection, token)
}

/// The administrator's token for `connection`'s server, when this device
/// keeps one.
pub fn admin_token(connection: &Connection) -> Option<String> {
    store::admin_token(connection)
}

/// Whether this device keeps an administrator's token for `connection`'s
/// server.
#[cfg_attr(mobile, allow(dead_code))] // The admin page is the desktop's.
pub fn has_admin_token(connection: &Connection) -> bool {
    admin_token(connection).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paired(id: &str, name: &str, host: &str, fingerprint: &str) -> Connection {
        Connection {
            id: id.into(),
            name: name.into(),
            host: host.into(),
            fingerprint: fingerprint.into(),
            cert_pem: String::new(),
            paired: jiff::Timestamp::UNIX_EPOCH,
            user: String::new(),
            lends_desk: None,
        }
    }

    #[test]
    fn pairing_the_same_server_again_is_the_same_pairing() {
        let first = paired("a", "Journal", "10.0.0.2:7397", "ab12");
        // A new device id, and the computer reached at another address.
        assert!(same_server(&first, &paired("b", "Journal", "100.64.0.9:7397", "ab12")));
        // The same server holding another vault: its device list is the
        // server's, so the older token would reach it all the same.
        assert!(same_server(&first, &paired("b", "Work", "10.0.0.2:7397", "ab12")));
        // Nothing pinned: the address is all there is to go by.
        assert!(same_server(
            &paired("a", "Journal", "10.0.0.2:7397", ""),
            &paired("b", "Journal", "10.0.0.2:7397", "")
        ));
    }

    #[test]
    fn another_person_on_the_same_server_is_another_pairing() {
        let mut first = paired("a", "Home", "10.0.0.2:7397", "ab12");
        first.user = "alma".into();
        let mut second = paired("b", "Home", "10.0.0.2:7397", "ab12");
        second.user = "rafa".into();
        // A shared laptop: signing in as Rafa must not replace Alma's row.
        assert!(!same_server(&first, &second));
        // The same person signing in again is the same pairing.
        second.user = "alma".into();
        assert!(same_server(&first, &second));
        // A personal pairing and a person's on one address are not the same.
        assert!(!same_server(&first, &paired("c", "Home", "10.0.0.2:7397", "ab12")));
    }

    #[cfg(not(target_os = "android"))]
    #[test]
    fn the_device_key_account_names_server_person_and_device() {
        let mut c = paired("dev1", "Home", "10.0.0.2:7397", "ab12");
        c.user = "alma".into();
        assert_eq!(super::keyring::unlock_account(&c), "device-unlock:ab12:alma:dev1");
        // Nothing pinned: the address stands in for the certificate.
        c.fingerprint.clear();
        assert_eq!(super::keyring::unlock_account(&c), "device-unlock:10.0.0.2:7397:alma:dev1");
        // Never the account a token or an autounlock key is filed under.
        assert_ne!(super::keyring::unlock_account(&c), c.id);
        assert!(!super::keyring::unlock_account(&c).starts_with("vault-key:"));
    }

    #[test]
    fn trusting_the_login_is_kept_beside_the_pairing_and_goes_with_it() {
        let mut file = File::default();
        file.pair(&paired("a", "Journal", "10.0.0.2:7397", "ab12"));
        file.pair(&paired("w", "Work", "10.0.0.3:7397", "cd34"));
        file.trusts_login.insert("a".into());
        file.trusts_login.insert("w".into());

        // Written and read back, with the connections beside it.
        let text = serde_json::to_string(&file).unwrap();
        let read: File = serde_json::from_str(&text).unwrap();
        assert_eq!(read.trusts_login, file.trusts_login);
        assert_eq!(read.connections.len(), 2);

        // Pairing the same server again is another device there: the choice
        // was about the old one, and is asked again.
        let stale = file.pair(&paired("b", "Journal", "100.64.0.9:7397", "ab12"));
        assert_eq!(stale.len(), 1);
        assert!(!file.trusts_login.contains("a"));
        assert!(!file.trusts_login.contains("b"));
        // ...and the other server's is untouched.
        assert!(file.trusts_login.contains("w"));

        // Forgetting a pairing forgets the choice.
        assert_eq!(file.unpair("w").len(), 1);
        assert!(file.trusts_login.is_empty());
        assert_eq!(file.connections.len(), 1);
    }

    #[test]
    fn the_same_pairing_kept_again_keeps_its_choice() {
        let mut file = File::default();
        let a = paired("a", "Journal", "10.0.0.2:7397", "ab12");
        file.pair(&a);
        file.trusts_login.insert("a".into());
        file.pair(&a);
        assert!(file.trusts_login.contains("a"));
        assert_eq!(file.connections.len(), 1);
    }

    #[test]
    fn a_file_from_before_the_switch_reads_as_off_and_is_written_as_it_was() {
        let old = r#"{ "connections": [] }"#;
        let file: File = serde_json::from_str(old).unwrap();
        assert!(file.trusts_login.is_empty());
        // Nothing new appears in the file while nobody has turned it on.
        let written = serde_json::to_value(&file).unwrap();
        assert!(written.get("trusts_login").is_none());
    }

    #[test]
    fn being_used_is_asked_again_of_a_new_pairing_and_kept_for_the_same_one() {
        let mut file = File::default();
        let mut a = paired("a", "Journal", "10.0.0.2:7397", "ab12");
        a.lends_desk = Some(true);
        file.pair(&a);

        // The same pairing kept again, by something that carries no answer.
        file.pair(&paired("a", "Journal", "10.0.0.2:7397", "ab12"));
        assert_eq!(file.connections[0].lends_desk, Some(true));

        // Paired again, it is another device there, and is asked again.
        file.pair(&paired("b", "Journal", "10.0.0.2:7397", "ab12"));
        assert_eq!(file.connections.len(), 1);
        assert_eq!(file.connections[0].lends_desk, None);
    }

    #[test]
    fn a_connection_saved_before_the_question_was_never_asked() {
        let old = r#"{ "connections": [ { "id": "a", "name": "Journal",
            "host": "10.0.0.2:7397", "fingerprint": "ab12", "certPem": "",
            "paired": "2026-01-01T00:00:00Z" } ] }"#;
        let file: File = serde_json::from_str(old).unwrap();
        assert_eq!(file.connections[0].lends_desk, None);
        let written = serde_json::to_value(&file).unwrap();
        assert!(written["connections"][0].get("lendsDesk").is_none());
    }

    #[test]
    fn another_computer_is_another_pairing() {
        let first = paired("a", "Journal", "10.0.0.2:7397", "ab12");
        // Another computer whose vault has the default name too.
        assert!(!same_server(&first, &paired("b", "Journal", "10.0.0.3:7397", "cd34")));
        assert!(!same_server(
            &paired("a", "Journal", "10.0.0.2:7397", ""),
            &paired("b", "Journal", "10.0.0.3:7397", "")
        ));
    }

    #[cfg(not(target_os = "android"))]
    #[test]
    fn the_admin_token_is_filed_under_the_server_and_not_a_person_or_a_device() {
        let mut alma = paired("dev1", "Home", "10.0.0.2:7397", "ab12");
        alma.user = "alma".into();
        let mut rafa = paired("dev2", "Home", "100.64.0.9:7397", "ab12");
        rafa.user = "rafa".into();
        // Two people on one laptop, reaching one server: one token.
        assert_eq!(super::keyring::admin_account(&alma), "admin-token:ab12");
        assert_eq!(super::keyring::admin_account(&alma), super::keyring::admin_account(&rafa));
        // Nothing pinned: the address stands in for the certificate.
        let unpinned = paired("dev3", "Home", "10.0.0.2:7397", "");
        assert_eq!(super::keyring::admin_account(&unpinned), "admin-token:10.0.0.2:7397");
        // Never the account a device token, a vault key or a device's half of one
        // is filed under.
        for other in
            [super::keyring::admin_account(&alma), super::keyring::admin_account(&unpinned)]
        {
            assert_ne!(other, alma.id);
            assert!(!other.starts_with("vault-key:"));
            assert!(!other.starts_with("device-unlock:"));
        }
    }

    #[test]
    fn forgetting_one_person_keeps_the_servers_token_until_the_last_row_goes() {
        let mut alma = paired("dev1", "Home", "10.0.0.2:7397", "ab12");
        alma.user = "alma".into();
        let mut rafa = paired("dev2", "Home", "10.0.0.2:7397", "ab12");
        rafa.user = "rafa".into();
        let elsewhere = paired("dev3", "Work", "10.0.0.9:7397", "cd34");
        // Rafa's row is still there when Alma's goes.
        assert!(server_still_paired(&[rafa.clone(), elsewhere.clone()], &alma));
        // Only another server's row is left.
        assert!(!server_still_paired(&[elsewhere], &rafa));
        assert!(!server_still_paired(&[], &rafa));
    }

    #[test]
    fn no_administrator_token_is_held_under_test() {
        let c = paired("dev1", "Home", "10.0.0.2:7397", "ab12");
        assert!(admin_token(&c).is_none());
        assert!(!has_admin_token(&c));
        assert_eq!(put_admin_token(&c, "x").unwrap_err().code, "no_keychain");
    }
}
