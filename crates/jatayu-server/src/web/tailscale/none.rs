//! No Unix sockets here, so no way to speak to tailscaled.

use jatayu_service::error::{CommandError, CommandResult};
use std::path::PathBuf;

pub const SUPPORTED: bool = false;

pub(super) fn at(_socket: PathBuf) -> CommandResult<reqwest::Client> {
    Err(CommandError::new(
        "unsupported",
        "web access over Tailscale needs tailscaled's Unix socket, which this platform does not have",
    ))
}
