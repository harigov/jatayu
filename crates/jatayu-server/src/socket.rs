//! The local sockets: the one for processes of this user, and the
//! administrator's on a server of several people.
//!
//! Where a system has no Unix sockets they are not served, and asking says so.

use crate::host::Host;
use crate::routes::Server;
use jatayu_service::error::CommandResult;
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

#[cfg(unix)]
pub(crate) use unix::refuse_a_shared_directory;

/// Serve the local socket as well, for processes belonging to this user.
///
/// No TLS and no token: the operating system already vouched for the peer, and
/// a socket in the user's own runtime directory is not reachable by anybody
/// else. This is how the command-line tool writes through a running app, and how
/// a browser-extension host will reach a vault that is not shared at all.
///
/// Answers `unsupported` where there are no Unix sockets.
pub async fn serve_socket(
    server: Arc<Server>,
    path: PathBuf,
) -> CommandResult<tokio::sync::watch::Sender<bool>> {
    platform::serve_socket(server, path).await
}

/// Serve the administrator's socket on a server holding several people's
/// vaults: [`crate::admin::admin_router`] and nothing else, to a peer the
/// operating system says may be the administrator.
///
/// Never the router people use -- see [`serve_socket`], which a shared server
/// does not run -- so nothing that connects here can reach anybody's vault,
/// whatever it is. What it can do is what the admin routes do: the people,
/// their devices, the server's settings and models, backups. The peer's
/// credentials are checked at accept time, before a byte is read from it. The
/// socket sits in a directory only its owner can enter, as [`serve_socket`]'s
/// does, so this is a second lock on a door that is already shut; it is there
/// because a directory's mode is the one thing an operator can change by
/// accident.
///
/// Allows root and the user the directory belongs to -- the one this process
/// runs as -- and nobody else. To let a separate administrator account in,
/// use [`serve_admin_socket_for`].
pub async fn serve_admin_socket(
    host: Arc<Host>,
    path: &Path,
) -> CommandResult<tokio::sync::watch::Sender<bool>> {
    serve_admin_socket_for(host, path, &[]).await
}

/// [`serve_admin_socket`], also allowing the user ids in `also` -- the
/// invoking administrator's, when it is not the one this process runs as.
pub async fn serve_admin_socket_for(
    host: Arc<Host>,
    path: &Path,
    also: &[u32],
) -> CommandResult<tokio::sync::watch::Sender<bool>> {
    platform::serve_admin_socket_for(host, path, also).await
}

/// Where this user's local socket for `vault` lives.
///
/// In a directory of its own -- named after the vault path's hash, so two
/// vaults open at once do not collide -- under the runtime directory where
/// there is one, because that is the directory the operating system already
/// restricts to this user and clears on logout, and under the temporary one
/// where there is not (a service started outside a login session; macOS).
/// `serve_socket` makes that directory owner-only and refuses to use one that
/// is not, so the socket is never somewhere anybody else could reach it,
/// whatever its parent is. Short, too: macOS allows a socket path 104 bytes,
/// and its temporary directory alone is half of that.
pub fn socket_path(vault: &Path) -> PathBuf {
    let base =
        std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    base.join(socket_dir_name(vault)).join("vault.sock")
}

/// The name of the directory [`socket_path`] puts `vault`'s sockets in,
/// under whichever base it chose.
pub(crate) fn socket_dir_name(vault: &Path) -> String {
    let key = blake3::hash(vault.to_string_lossy().as_bytes()).to_hex();
    format!("jatayu-{}", &key[..16])
}
