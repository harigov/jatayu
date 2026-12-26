//! A pairing link on demand, for `jatayu pair`, and the list of paired
//! devices, for `jatayu devices`.
//!
//! The desktop app makes pairing links from its sharing pane; `jatayu serve
//! --pair` prints one as it starts. Neither helps somebody at a terminal who
//! wants a link for a vault that is *already* being served -- by the app, or
//! by a `jatayu serve` that has been running since last week. The command
//! line cannot open the vault to make one: the process serving it holds the
//! writer's lock and the pairing codes live in its memory. So whatever is
//! serving a vault also answers here, and `jatayu pair` asks.
//!
//! # What this socket can do
//!
//! Mint a pairing code and hand back the link, list the paired devices and
//! remove one, and say it is there. Nothing else: it is not the vault's router
//! (see [`crate::serve_socket`] for that), so nothing that connects here reads
//! or writes a record. What a code buys
//! is the chance to *try* to pair, and since pairing asks for the vault's
//! password ([`crate::host::Host::confirm_pairing_password`]), a code is not
//! a way in on its own.
//!
//! # Who can reach it
//!
//! A socket in a directory only this user can enter, made owner-only once it
//! exists -- the same two locks as [`crate::serve_socket`]'s -- and a third:
//! the peer's user id is checked on every connection before a byte is read,
//! so a directory whose mode somebody loosened by hand still lets nobody else
//! in. Unix only; where there are no Unix sockets nothing is served and
//! nothing is found.
//!
//! # The exchange
//!
//! One line of JSON in (a [`Request`]), one line out:
//! `{"ok":true,"data":…}` or `{"ok":false,"error":"…"}` -- the shape the
//! multi-user server's control socket already answers in.

use crate::pairing::Invitation;
use crate::routes::Server;
use jatayu_service::error::CommandResult;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;

#[cfg(unix)]
mod unix;
#[cfg(unix)]
use unix as platform;
#[cfg(not(unix))]
mod none;
#[cfg(not(unix))]
use none as platform;

/// Where the control socket for `vault` lives: beside its local socket, in
/// the same owner-only directory.
///
/// Named after the vault's canonical path, so `--vault Vault` run from the
/// home directory, `--vault ~/Vault/` and a path through a symlink all find
/// the same server -- the directory is a hash of the path, and the server and
/// `jatayu pair` are each handed the path however somebody typed it.
pub fn socket_path(vault: &Path) -> PathBuf {
    crate::socket_path(&canonical(vault)).with_file_name("control.sock")
}

fn canonical(vault: &Path) -> PathBuf {
    std::fs::canonicalize(vault).unwrap_or_else(|_| vault.to_path_buf())
}

/// Every place a server of `vault` may have put its control socket, the one
/// this process would use first.
///
/// Two, because where a socket goes depends on the environment of the
/// process that made it: the runtime directory when it has one, the
/// temporary directory when it has not. A `jatayu serve` run as a system
/// service has no runtime directory, and the shell somebody then logs in to
/// in order to run `jatayu pair` does -- so asking only where this process
/// would have put it would find nothing.
pub fn socket_paths(vault: &Path) -> Vec<PathBuf> {
    let mut paths = vec![socket_path(vault)];
    let spare = std::env::temp_dir()
        .join(crate::socket::socket_dir_name(&canonical(vault)))
        .join("control.sock");
    if !paths.contains(&spare) {
        paths.push(spare);
    }
    paths
}

/// What `jatayu pair` and `jatayu devices` ask.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "camelCase")]
pub enum Request {
    /// Is anybody there?
    Ping,
    /// Every paired device of the one vault's owner.
    Devices,
    /// Unpair one, and whatever hangs off it.
    RemoveDevice { id: String },
    /// Offer to pair, for the next five minutes, and answer with the link.
    Pair {
        /// For another desktop of the person's own -- see
        /// `Registry::new_pairing_code_as` -- rather than a phone.
        #[serde(default)]
        desktop: bool,
        /// The `host:port` to put in the link, when the one this machine
        /// would pick is not the one the other device can reach.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        host: Option<String>,
    },
}

/// Called with each invitation made here, so a window showing the sharing
/// pane can show it too, and withdraw it.
pub type OnInvite = Arc<dyn Fn(&Invitation) + Send + Sync>;

/// What answering needs: the server whose codes these are, and where it is
/// listening, for the link.
#[derive(Clone)]
pub struct Pairing {
    pub server: Arc<Server>,
    pub listen: SocketAddr,
    pub on_invite: Option<OnInvite>,
}

/// A control socket being answered. Dropping it stops answering, as
/// [`Answering::stop`] does; [`Answering::stop_and_wait`] also waits until
/// the socket is gone, for a caller about to answer at the same path.
pub struct Answering {
    stop: tokio::sync::watch::Sender<bool>,
    done: tokio::task::JoinHandle<()>,
}

impl Answering {
    pub fn stop(self) {
        let _ = self.stop.send(true);
    }

    pub async fn stop_and_wait(self) {
        let _ = self.stop.send(true);
        let _ = self.done.await;
    }
}

/// Answer on `path` until told to stop.
///
/// Refused when something is already answering there: one vault has one
/// process serving it, and a second -- one that opened the vault read-only
/// beside it, say -- must not take `jatayu pair` over from the first. A
/// socket nobody answers on is one left by a process that went away, and is
/// replaced. Waits a moment before deciding, because the one answering may
/// be this process's own, on its way out of a restart.
pub async fn serve(path: PathBuf, pairing: Pairing) -> CommandResult<Answering> {
    platform::serve(path, pairing).await
}

/// Ask whatever is serving on `path`. `None` when nothing is: no socket, or
/// one left behind by a process that has gone.
///
/// A socket is only asked when it is this user's, in a directory nobody else
/// can enter: one of the places looked in is the shared temporary directory
/// ([`socket_paths`]), and a socket somebody else planted there could hand
/// out a link to a server of theirs -- which the device would then send the
/// vault's password to. Anything else is treated as nobody answering.
pub fn ask(path: &Path, request: &Request) -> Option<Result<Value, String>> {
    platform::ask(path, request)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn requests_read_the_way_the_command_line_writes_them() {
        let pair: Request = serde_json::from_str(r#"{"op":"pair","desktop":true}"#).unwrap();
        assert!(matches!(pair, Request::Pair { desktop: true, host: None }));
        let bare: Request = serde_json::from_str(r#"{"op":"pair"}"#).unwrap();
        assert!(matches!(bare, Request::Pair { desktop: false, host: None }));
        let ping: Request = serde_json::from_str(r#"{"op":"ping"}"#).unwrap();
        assert!(matches!(ping, Request::Ping));
        let remove: Request = serde_json::from_str(r#"{"op":"removeDevice","id":"abc"}"#).unwrap();
        assert!(matches!(remove, Request::RemoveDevice { id } if id == "abc"));
        let written = serde_json::to_value(Request::Pair {
            desktop: false,
            host: Some("100.70.65.114:7397".into()),
        })
        .unwrap();
        assert_eq!(
            written,
            json!({ "op": "pair", "desktop": false, "host": "100.70.65.114:7397" })
        );
    }

    #[test]
    fn the_control_socket_sits_beside_the_local_one() {
        let vault = Path::new("/home/someone/vault");
        assert_eq!(socket_path(vault).parent(), crate::socket_path(vault).parent());
        assert_eq!(socket_path(vault).file_name().unwrap(), "control.sock");
        // ...and the temporary directory is looked in too, once.
        let all = socket_paths(vault);
        assert_eq!(all[0], socket_path(vault));
        assert!(all.iter().any(|p| p.starts_with(std::env::temp_dir())));
        let mut unique = all.clone();
        unique.dedup();
        assert_eq!(unique, all);
    }
}
