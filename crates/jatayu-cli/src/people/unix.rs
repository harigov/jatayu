//! The multi-user server, its people and its administrator's verbs.

use crate::args::{Cli, Command};
use jatayu_core::Result;

pub(super) fn dispatch(cli: &Cli) -> Option<Result<()>> {
    match &cli.command {
        Command::Serve { multi_user: true, .. } => Some(crate::serve_multi::serve_from_cli(cli)),
        Command::Users(cmd) => Some(crate::users::users(cli, cmd)),
        Command::Admin(cmd) => Some(crate::users::admin(cli, cmd)),
        _ => None,
    }
}
