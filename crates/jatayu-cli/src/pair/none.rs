//! No Unix sockets here, so no process to ask.

use super::PairOptions;
use crate::args::Cli;
use jatayu_core::{Error, Result};
use serde_json::Value;

pub(super) fn invitation(_cli: &Cli, options: &PairOptions<'_>) -> Result<Value> {
    // What is asked is not looked at: nothing here could be asked.
    let PairOptions { desktop, host, .. } = options;
    let _ = (desktop, host);
    Err(Error::Unsupported(
        "`jatayu pair` needs a Unix system; add a device from Settings, Vault, Sharing instead",
    ))
}
