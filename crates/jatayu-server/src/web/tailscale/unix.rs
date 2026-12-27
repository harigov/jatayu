//! tailscaled over its Unix socket.

use jatayu_service::error::{CommandError, CommandResult};
use std::path::PathBuf;

pub const SUPPORTED: bool = true;

pub(super) fn at(socket: PathBuf) -> CommandResult<reqwest::Client> {
    reqwest::Client::builder()
        .unix_socket(socket)
        .build()
        .map_err(|e| CommandError::new("internal", e.to_string()))
}
