//! Asking the process that serves, over its control socket.

use crate::args::Cli;
use jatayu_core::{Error, Result};
use jatayu_server::control::{Request, ask, socket_paths};
use jatayu_server::wire::MyDevice;
use serde_json::{Value, json};

pub(super) fn list(cli: &Cli, user: Option<&str>) -> Result<Vec<MyDevice>> {
    let answer = match user {
        Some(handle) => {
            for_a_person(cli, json!({ "op": "devices", "handle": handle_of(handle)? }))?
        }
        None => for_this_vault(cli, &Request::Devices)?,
    };
    serde_json::from_value(answer)
        .map_err(|_| Error::Invalid("the server's answer was not understood".into()))
}

pub(super) fn remove(cli: &Cli, user: Option<&str>, id: &str) -> Result<()> {
    match user {
        Some(handle) => for_a_person(
            cli,
            json!({ "op": "removeDevice", "handle": handle_of(handle)?, "id": id }),
        )?,
        None => for_this_vault(cli, &Request::RemoveDevice { id: id.to_string() })?,
    };
    Ok(())
}

fn handle_of(handle: &str) -> Result<String> {
    let handle = handle.trim().to_lowercase();
    if handle.is_empty() {
        return Err(Error::Invalid("--user needs the person's sign-in name".into()));
    }
    Ok(handle)
}

/// A server holding several people's vaults: asked while it runs, its files
/// read and written while it does not.
fn for_a_person(cli: &Cli, op: Value) -> Result<Value> {
    let layout = crate::users::server_layout(cli.root.as_deref(), cli.runtime.as_deref())?;
    crate::users::run(&layout, op)
}

/// The personal case: whichever process is serving the vault this command
/// would otherwise open.
fn for_this_vault(cli: &Cli, request: &Request) -> Result<Value> {
    if cli.root.is_some() {
        return Err(Error::Invalid(
            "--root names a server holding several people's vaults: say whose devices these are \
             with --user"
                .into(),
        ));
    }
    let candidates = match &cli.vault {
        Some(named) => vec![named.clone()],
        None => [jatayu_vault::last_vault(), Some(jatayu_vault::default_vault_dir())]
            .into_iter()
            .flatten()
            .collect(),
    };
    for vault in &candidates {
        for socket in socket_paths(vault) {
            if let Some(answer) = ask(&socket, request) {
                return answer.map_err(Error::Invalid);
            }
        }
    }
    let shown = candidates.first().map(|p| p.display().to_string()).unwrap_or_default();
    Err(Error::Invalid(format!(
        "nothing is serving the vault at {shown}. Turn sharing on in Jatayu (Settings, \
         Devices) or start `jatayu serve`, then run this again."
    )))
}
