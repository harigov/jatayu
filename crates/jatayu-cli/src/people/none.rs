//! The multi-user server is Unix only: its sockets and its separate users are.

use crate::args::{Cli, Command};
use jatayu_core::{Error, Result};

pub(super) fn dispatch(cli: &Cli) -> Option<Result<()>> {
    matches!(
        &cli.command,
        Command::Serve { multi_user: true, .. } | Command::Users(_) | Command::Admin(_)
    )
    .then(|| {
        Err(Error::Unsupported("a server holding several people's vaults needs a Unix system"))
    })
}
