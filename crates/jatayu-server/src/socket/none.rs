//! No Unix sockets here: serving one is refused, in words the caller can show.

use crate::host::Host;
use crate::routes::Server;
use jatayu_service::error::{CommandError, CommandResult, codes};
use std::path::{Path, PathBuf};
use std::sync::Arc;

fn unsupported() -> CommandError {
    CommandError::new(codes::UNSUPPORTED, "this system has no local sockets")
}

pub(super) async fn serve_socket(
    _server: Arc<Server>,
    _path: PathBuf,
) -> CommandResult<tokio::sync::watch::Sender<bool>> {
    Err(unsupported())
}

pub(super) async fn serve_admin_socket_for(
    _host: Arc<Host>,
    _path: &Path,
    _also: &[u32],
) -> CommandResult<tokio::sync::watch::Sender<bool>> {
    Err(unsupported())
}
