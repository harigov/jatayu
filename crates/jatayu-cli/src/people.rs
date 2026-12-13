//! A server holding several people's vaults, and the verbs that run it.

use crate::args::Cli;
use jatayu_core::Result;

#[cfg(unix)]
mod unix;
#[cfg(unix)]
use unix as platform;
#[cfg(not(unix))]
mod none;
#[cfg(not(unix))]
use none as platform;

/// Run `cli`'s command if it is one of those: `serve --multi-user`, `users`
/// or `admin`. `None` for any other command.
///
/// Dispatched before any single vault is looked for: there is none, and that
/// is the point -- each person's vault is theirs, opened when they sign in,
/// never by a command line.
pub(crate) fn dispatch(cli: &Cli) -> Option<Result<()>> {
    platform::dispatch(cli)
}
