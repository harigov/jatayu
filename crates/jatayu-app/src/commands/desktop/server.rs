//! Other computers' servers: finding them nearby, and administering one from a
//! person's own connection to it.

use jatayu_server::admin::wire::AdminOp;
use jatayu_server::client::Connection;
use jatayu_service::error::{CommandError, CommandResult};
use jatayu_service::service::blocking;
use serde::Serialize;
use serde_json::Value;
use std::sync::Arc;
use tauri::State;

use crate::commands::this_remote;
use crate::remote::Remote;
use crate::remotes;
use crate::state::AppState;

/// Jatayu servers nearby: announced on this network, or answering on the
/// tailnet. Lists only -- connecting still needs a code or a password. See
/// `jatayu_server::discovery`.
#[tauri::command]
pub async fn find_servers() -> CommandResult<Vec<jatayu_server::discovery::FoundServer>> {
    Ok(jatayu_server::discovery::find(std::time::Duration::from_secs(3)).await)
}

// ---- administering the server -----------------------------------------------------
//
// On a server holding several people's vaults the administrator may run the
// Server page from a person's own connection, with a token `jatayu admin token`
// printed on the server. The token goes from the page to the keychain once
// (`set_admin_token`) and is never given back: after that the page asks the
// shell to make a request (`admin_call`) and the shell adds the token. The page
// cannot name a path -- `AdminOp` is a closed set of requests, each of a fixed
// method and route -- so there is one place that decides what the page may ask,
// and one place (`guard::desktop::confirm_admin`) that asks the person about the ones that
// matter. Nothing here reaches a vault: these are the server's own routes, and
// they see names, sizes, dates and devices.

/// Whether this window can administer a server, and whether this computer holds
/// the token to.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AdminStatus {
    /// This window is on a person's vault on a server holding several.
    pub supported: bool,
    /// This computer keeps an administrator's token for that server.
    pub held: bool,
}

/// What the Server page needs to know before it shows anything. No request is
/// made: the answer is from the connection and the keychain.
#[tauri::command]
pub async fn admin_status(state: State<'_, AppState>) -> CommandResult<AdminStatus> {
    let crate::state::SessionHandle::Remote(remote) = state.session() else {
        return Ok(AdminStatus { supported: false, held: false });
    };
    let connection = remote.client.connection().clone();
    if connection.user.is_empty() {
        return Ok(AdminStatus { supported: false, held: false });
    }
    // The keychain is a blocking call.
    let held = blocking(move || Ok(remotes::has_admin_token(&connection))).await?;
    Ok(AdminStatus { supported: true, held })
}

/// The remote this window is on, if its server can be administered.
fn this_admin_remote(state: &AppState) -> CommandResult<Arc<Remote>> {
    let remote = this_remote(state).map_err(|_| {
        CommandError::new(
            jatayu_service::error::codes::UNSUPPORTED,
            "a server is administered from a window that looks at a vault on it",
        )
    })?;
    if remote.client.connection().user.is_empty() {
        return Err(CommandError::new(
            jatayu_service::error::codes::UNSUPPORTED,
            "only a server holding several people’s vaults has an administrator’s page",
        ));
    }
    Ok(remote)
}

/// Keep an administrator's token for this connection's server.
///
/// The server is asked who the token is *first*, and the token is stored only if
/// it is good, so a mistyped one never replaces one that works. Answers what the
/// server said (its name and version, whose token it is); the token is not
/// echoed, logged, or kept anywhere the page can read.
#[tauri::command]
pub async fn set_admin_token(state: State<'_, AppState>, token: String) -> CommandResult<Value> {
    let remote = this_admin_remote(&state)?;
    let token = token.trim().to_string();
    if token.is_empty() || token.len() > 512 || token.chars().any(char::is_control) {
        return Err(CommandError::new(
            jatayu_service::error::codes::INVALID,
            "that isn’t an administrator’s token",
        ));
    }
    let client = Arc::new(remote.client.admin(token.clone()));
    let who = client.send(&AdminOp::Whoami).await?;
    let connection = remote.client.connection().clone();
    blocking(move || remotes::put_admin_token(&connection, &token)).await?;
    remote.set_admin(client);
    Ok(who)
}

/// Forget this computer's administrator's token for this connection's server.
#[tauri::command]
pub async fn clear_admin_token(state: State<'_, AppState>) -> CommandResult<()> {
    let remote = this_admin_remote(&state)?;
    let connection = remote.client.connection().clone();
    blocking(move || {
        remotes::forget_admin_token(&connection);
        Ok(())
    })
    .await?;
    remote.clear_admin();
    Ok(())
}

/// Make one of the administrator's requests and answer the server's JSON
/// unchanged. Asks the person first about the ones that give somebody a way in,
/// take one away, or move where everybody's model traffic goes
/// ([`crate::guard::desktop::admin_prompt`]).
#[tauri::command]
pub async fn admin_call(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    op: AdminOp,
) -> CommandResult<Value> {
    let remote = this_admin_remote(&state)?;
    crate::guard::desktop::confirm_admin(&app, &op, &remote).await?;
    let client = remote.admin().await?;
    let mut answer = client.send(&op).await?;
    if let AdminOp::Invite { host, .. } | AdminOp::Reinvite { host, .. } = &op {
        word_invitation(&mut answer, host.as_deref(), remote.client.connection());
    }
    Ok(answer)
}

/// Put the link and its QR code in an invitation's answer, from the address
/// the one inviting said people reach the server by, or else the one this
/// computer reached it by.
///
/// The server cannot do it: it does not know its own public address, and what
/// it guesses (its listen address, an interface) is often a name nobody else
/// can reach. The certificate to pin is the one this connection pinned. An
/// answer with no code to put in a link is left as the server sent it.
fn word_invitation(answer: &mut Value, host: Option<&str>, connection: &Connection) {
    let text = |key: &str| answer.get(key).and_then(Value::as_str).map(str::to_string);
    let (Some(code), Some(handle)) = (text("code"), text("handle")) else { return };
    let host = host.map(str::trim).filter(|h| !h.is_empty()).unwrap_or(&connection.host);
    let invitation = jatayu_server::pairing::enroll_invitation(
        host,
        &connection.fingerprint,
        &code,
        &handle,
        &connection.name,
    );
    if let Some(object) = answer.as_object_mut() {
        object.insert("link".into(), Value::String(invitation.url));
        object.insert("qrSvg".into(), Value::String(invitation.qr_svg));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn connection() -> Connection {
        Connection {
            id: "c1".into(),
            name: "Home server".into(),
            host: "100.64.0.9:7397".into(),
            fingerprint: "ab12".into(),
            cert_pem: String::new(),
            paired: jiff::Timestamp::UNIX_EPOCH,
            user: "admin".into(),
            lends_desk: None,
        }
    }

    /// The link is the shell's: from the address typed, or the one this
    /// computer connected by, and it reads back as the invitation it is.
    #[test]
    fn an_invitation_is_worded_from_the_address_it_is_reached_by() {
        let answer = || serde_json::json!({ "handle": "alma", "code": "CODE 1", "link": "x" });
        let mut said = answer();
        word_invitation(&mut said, None, &connection());
        let invite =
            jatayu_server::pairing::parse_server_link(said["link"].as_str().unwrap()).unwrap();
        assert_eq!(invite.host, "100.64.0.9:7397");
        assert_eq!(invite.fingerprint, "ab12");
        assert_eq!((invite.code.as_str(), invite.user.as_str()), ("CODE 1", "alma"));
        assert!(said["qrSvg"].as_str().unwrap().starts_with("<svg"));

        let mut typed = answer();
        word_invitation(&mut typed, Some(" box.tail.ts.net:7397 "), &connection());
        assert!(typed["link"].as_str().unwrap().contains("host=box.tail.ts.net:7397&"));

        // Nothing to put in a link: the answer is left as the server sent it.
        let mut bare = serde_json::json!({ "handle": "alma", "link": "x" });
        word_invitation(&mut bare, None, &connection());
        assert_eq!(bare, serde_json::json!({ "handle": "alma", "link": "x" }));
    }
}
