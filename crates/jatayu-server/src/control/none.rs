//! No Unix sockets here: nothing answers `jatayu pair`, and nothing is found
//! to ask, so the command says so.

use super::{Answering, Pairing, Request};
use jatayu_service::error::{CommandError, CommandResult, codes};
use serde_json::Value;
use std::path::{Path, PathBuf};

pub(super) async fn serve(_path: PathBuf, _pairing: Pairing) -> CommandResult<Answering> {
    Err(CommandError::new(codes::UNSUPPORTED, "this system has no local sockets"))
}

pub(super) fn ask(_path: &Path, _request: &Request) -> Option<Result<Value, String>> {
    None
}
