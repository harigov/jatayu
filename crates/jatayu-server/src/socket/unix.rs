//! Unix sockets, with the peer's credentials to go by.

use crate::host::Host;
use crate::routes::{Server, Transport};
use jatayu_service::error::{CommandError, CommandResult};
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub(super) async fn serve_socket(
    server: Arc<Server>,
    path: PathBuf,
) -> CommandResult<tokio::sync::watch::Sender<bool>> {
    // A socket left behind by a process that crashed would refuse to bind. It
    // is ours to remove: the path is derived from this user's runtime directory
    // and the vault, and a live server would still be holding it.
    let _ = std::fs::remove_file(&path);
    if let Some(parent) = path.parent() {
        jatayu_core::fsutil::create_private_dir(parent)
            .map_err(|e| CommandError::new("io", format!("{}: {e}", parent.display())))?;
        refuse_a_shared_directory(parent)?;
    }
    let listener = tokio::net::UnixListener::bind(&path)
        .map_err(|e| CommandError::new("io", format!("could not bind {}: {e}", path.display())))?;
    restrict_socket(&path);

    let (shutdown, mut rx) = tokio::sync::watch::channel(false);
    let router = crate::routes::router(server, Transport::Socket);
    tokio::spawn(async move {
        let shutdown = async move {
            let _ = rx.wait_for(|stop| *stop).await;
        };
        if let Err(e) =
            axum::serve(listener, router.into_make_service()).with_graceful_shutdown(shutdown).await
        {
            tracing::warn!(error = %e, "the local socket stopped");
        }
        let _ = std::fs::remove_file(&path);
    });
    Ok(shutdown)
}

pub(super) async fn serve_admin_socket_for(
    host: Arc<Host>,
    path: &Path,
    also: &[u32],
) -> CommandResult<tokio::sync::watch::Sender<bool>> {
    use std::os::unix::fs::MetadataExt;
    let _ = std::fs::remove_file(path);
    let Some(parent) = path.parent() else {
        return Err(CommandError::new(
            "invalid",
            format!("{} has no directory to put a socket in", path.display()),
        ));
    };
    jatayu_core::fsutil::create_private_dir(parent)
        .map_err(|e| CommandError::new("io", format!("{}: {e}", parent.display())))?;
    refuse_a_shared_directory(parent)?;
    // The directory is ours -- it was just made private by this process, or
    // was already and `refuse_a_shared_directory` agreed -- so its owner is
    // the user this process runs as.
    let owner = std::fs::symlink_metadata(parent)
        .map_err(|e| CommandError::new("io", format!("{}: {e}", parent.display())))?
        .uid();
    let mut allowed = vec![owner];
    allowed.extend_from_slice(also);

    let listener = tokio::net::UnixListener::bind(path)
        .map_err(|e| CommandError::new("io", format!("could not bind {}: {e}", path.display())))?;
    restrict_socket(path);

    let (shutdown, mut rx) = tokio::sync::watch::channel(false);
    // Marked as the administrator's own: the peer was checked at accept.
    let router = crate::admin::admin_socket_router(host);
    let listener = CredentialedListener { inner: listener, allowed };
    let path = path.to_path_buf();
    tokio::spawn(async move {
        let shutdown = async move {
            let _ = rx.wait_for(|stop| *stop).await;
        };
        if let Err(e) =
            axum::serve(listener, router.into_make_service()).with_graceful_shutdown(shutdown).await
        {
            tracing::warn!(error = %e, "the administrator's socket stopped");
        }
        let _ = std::fs::remove_file(&path);
    });
    Ok(shutdown)
}

/// May a peer running as `uid` talk to the administrator's socket? Root, and
/// anybody in `allowed`.
fn peer_allowed(uid: u32, allowed: &[u32]) -> bool {
    uid == 0 || allowed.contains(&uid)
}

/// A Unix listener that hands on only the peers [`peer_allowed`] says may
/// come in. A peer that may not is closed on without being served, and one
/// whose credentials cannot be read is treated the same way: fail closed.
struct CredentialedListener {
    inner: tokio::net::UnixListener,
    allowed: Vec<u32>,
}

impl axum::serve::Listener for CredentialedListener {
    type Io = tokio::net::UnixStream;
    type Addr = tokio::net::unix::SocketAddr;

    async fn accept(&mut self) -> (Self::Io, Self::Addr) {
        loop {
            match self.inner.accept().await {
                Ok((stream, addr)) => match stream.peer_cred() {
                    Ok(cred) if peer_allowed(cred.uid(), &self.allowed) => return (stream, addr),
                    Ok(cred) => {
                        tracing::warn!(
                            uid = cred.uid(),
                            "refused a peer on the administrator's socket"
                        );
                    }
                    Err(e) => {
                        tracing::warn!(error = %e, "could not read a peer's credentials; refused");
                    }
                },
                Err(e) => {
                    tracing::warn!(error = %e, "the administrator's socket could not accept");
                    // As the standard listener does: a resource limit that
                    // would otherwise spin.
                    tokio::time::sleep(std::time::Duration::from_secs(1)).await;
                }
            }
        }
    }

    fn local_addr(&self) -> std::io::Result<Self::Addr> {
        self.inner.local_addr()
    }
}

/// Refuse to put the socket in a directory anybody but its owner can reach
/// into.
///
/// Nothing that connects to the socket shows a token -- the directory it is
/// in is what keeps other users out -- and the socket's own mode is only set
/// once it exists, a moment after anybody who can reach it could connect.
/// A directory with no group or other permissions that this process could
/// create a socket in is this user's: anybody else's would have refused the
/// bind. One with more -- a directory somebody else made at the expected path
/// in the shared temporary one, say -- is refused here, before anything is
/// listening in it.
pub(crate) fn refuse_a_shared_directory(dir: &Path) -> CommandResult<()> {
    let meta = std::fs::symlink_metadata(dir)
        .map_err(|e| CommandError::new("io", format!("{}: {e}", dir.display())))?;
    if !meta.is_dir() || jatayu_os::file::open_to_others(&meta) {
        return Err(CommandError::new(
            "io",
            format!(
                "{} can be reached by other users, so the local socket was not put there",
                dir.display()
            ),
        ));
    }
    Ok(())
}

fn restrict_socket(path: &Path) {
    if let Err(e) = jatayu_os::file::restrict(path) {
        tracing::warn!(error = %e, "could not restrict the local socket's permissions");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn root_and_the_listed_users_may_reach_the_administrators_socket_and_nobody_else() {
        assert!(peer_allowed(0, &[]), "root is the administrator of last resort");
        assert!(peer_allowed(1000, &[1000]));
        assert!(peer_allowed(1001, &[1000, 1001]));
        assert!(!peer_allowed(1002, &[1000, 1001]));
        assert!(!peer_allowed(1000, &[]));
    }

    /// A peer this process itself is: the real thing the accept loop asks,
    /// on a socket pair, so the credentials read are the operating
    /// system's and not a stand-in.
    #[tokio::test]
    async fn a_listener_serves_a_peer_that_is_allowed_and_skips_one_that_is_not() {
        use axum::serve::Listener;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("admin.sock");
        let inner = tokio::net::UnixListener::bind(&path).unwrap();
        // This test process's own user: found from its own connection.
        let probe = tokio::net::UnixStream::connect(&path).await.unwrap();
        let (accepted, _) = inner.accept().await.unwrap();
        let me = accepted.peer_cred().unwrap().uid();
        drop((probe, accepted));

        // Allowed: handed on.
        let mut listener = CredentialedListener { inner, allowed: vec![me] };
        let _client = tokio::net::UnixStream::connect(&path).await.unwrap();
        let (stream, _) = listener.accept().await;
        assert_eq!(stream.peer_cred().unwrap().uid(), me);

        // Not allowed (unless this test runs as root, which is allowed
        // whatever the list says): never handed on.
        if me != 0 {
            listener.allowed = vec![me.wrapping_add(1)];
            let _second = tokio::net::UnixStream::connect(&path).await.unwrap();
            let waited =
                tokio::time::timeout(std::time::Duration::from_millis(300), listener.accept())
                    .await;
            assert!(waited.is_err(), "a peer that was not on the list was served");
        }
    }
}
