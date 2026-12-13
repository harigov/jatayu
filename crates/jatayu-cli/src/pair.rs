//! `jatayu pair`: a pairing link for a vault that is already being served.
//!
//! This command opens no vault. The process serving one holds its writer's
//! lock and keeps its pairing codes in memory, so a code minted anywhere else
//! would be a link to nothing. It asks that process instead, over the control
//! socket it answers on: the desktop app while sharing is on, `jatayu serve`,
//! or -- with `--user` -- a server holding several people's vaults. See
//! `jatayu_server::control`.

use crate::args::Cli;
use jatayu_core::{Error, Result};
use serde_json::Value;

#[cfg(unix)]
mod unix;
#[cfg(unix)]
use unix as platform;
#[cfg(not(unix))]
mod none;
#[cfg(not(unix))]
use none as platform;

/// What `jatayu pair` was asked for.
pub(crate) struct PairOptions<'a> {
    pub user: Option<&'a str>,
    pub desktop: bool,
    pub host: Option<&'a str>,
    pub link_only: bool,
}

pub(crate) fn pair(cli: &Cli, options: PairOptions<'_>) -> Result<()> {
    let invitation: Value = platform::invitation(cli, &options)?;
    let url = invitation
        .get("url")
        .and_then(Value::as_str)
        .ok_or_else(|| Error::Invalid("the server answered without a link".into()))?;
    if options.link_only {
        println!("{url}");
        return Ok(());
    }
    println!("{}", crate::serve::terminal_qr(url));
    println!("{url}");
    println!();
    match options.user {
        Some(handle) => println!(
            "Good once, for five minutes. The device adds {}'s vault once their password is \
             entered on it.",
            handle.trim().to_lowercase()
        ),
        None => println!(
            "Good once, for five minutes. The device adds this vault once its password is \
             entered on it."
        ),
    }
    Ok(())
}
