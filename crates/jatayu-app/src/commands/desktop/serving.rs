//! Serving this vault to other machines and programs: pairing computers, MCP
//! clients, and web access over the tailnet.

use jatayu_core::activity::SecurityEvent;
use jatayu_service::error::{CommandError, CommandResult};
use tauri::State;

use crate::state::AppState;

// ---- sharing this vault -------------------------------------------------

/// What the sharing pane draws.
#[tauri::command]
pub async fn share_status(
    state: State<'_, AppState>,
) -> CommandResult<crate::sharing::ShareStatus> {
    let registry = state.registry()?;
    Ok(state.sharing().status(&registry))
}

/// Change whether a connected computer may unlock this vault.
///
/// Its own command rather than an argument to `share_start`, because it is not
/// a reason to restart a server: the interface used to call `share_start`
/// again to flip it, which rebound the port and could fail with "address
/// already in use" -- leaving sharing off because somebody moved a switch.
///
/// Turning it on asks first, in a dialog of the platform's own; see `guard`.
/// Turning it off is never asked about.
#[tauri::command]
pub async fn set_remote_unlock(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    allow: bool,
) -> CommandResult<crate::sharing::ShareStatus> {
    let registry = state.registry()?;
    if allow {
        crate::guard::ask(&app, crate::guard::desktop::remote_unlock_prompt()).await?;
    }
    let was = crate::sharing::Sharing::config().allow_remote_unlock;
    let status = state.sharing().set_remote_unlock(&registry, allow)?;
    if was != allow {
        note(&state, remote_unlock_event(allow), "");
    }
    Ok(status)
}

/// Write down on this computer's vault that somebody at it changed who can get
/// in.
fn note(state: &AppState, event: SecurityEvent, detail: &str) {
    jatayu_service::activity::note_security(
        &state.service(),
        &jatayu_service::Ctx::local(),
        event,
        detail,
        true,
    );
}

fn remote_unlock_event(allow: bool) -> SecurityEvent {
    if allow { SecurityEvent::RemoteUnlockOn } else { SecurityEvent::RemoteUnlockOff }
}

/// Start answering other machines.
///
/// On an address another computer could reach -- which is the default, every
/// interface -- the person is asked first, in a dialog of the platform's own;
/// see `guard`. Sharing on this computer's loopback address alone is not.
#[tauri::command]
pub async fn share_start(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    port: Option<u16>,
    address: Option<String>,
    allow_remote_unlock: Option<bool>,
) -> CommandResult<crate::sharing::ShareStatus> {
    // Sharing a vault this window does not hold would be forwarding, which is
    // a thing nobody has asked for and a good way to build a loop.
    if state.is_remote() {
        return Err(CommandError::new(
            "unsupported",
            "this window is looking at a vault on another computer; share it from there",
        ));
    }
    if state.sink().is_none() {
        return Err(CommandError::new("internal", "the window isn’t ready yet"));
    }

    let mut config = crate::sharing::Sharing::config();
    if let Some(unlock) = allow_remote_unlock {
        config.allow_remote_unlock = unlock;
    }
    let port = port.unwrap_or_else(|| config.listen.port());
    let ip: std::net::IpAddr = match address.as_deref() {
        // Every interface. What somebody on a private network wants, and what
        // makes the certificate cover more than one address.
        None | Some("") | Some("0.0.0.0") => std::net::IpAddr::from([0, 0, 0, 0]),
        Some(other) => other
            .parse()
            .map_err(|_| CommandError::new("invalid", format!("{other} isn’t an address")))?,
    };
    config.listen = std::net::SocketAddr::new(ip, port);

    let served =
        crate::guard::desktop::Served::Sharing { allow_remote_unlock: config.allow_remote_unlock };
    if let Some(prompt) = crate::guard::desktop::listening_prompt(served, config.listen) {
        crate::guard::ask(&app, prompt).await?;
    }
    // What was so before, for Activity: asking again for what is on already
    // changes nothing.
    let (was_on, could_unlock) =
        (state.sharing().is_running(), crate::sharing::Sharing::config().allow_remote_unlock);
    let may_unlock = config.allow_remote_unlock;
    let status = state.sharing().start(state.service(), config, state.registry()?).await?;
    state.recompose_events();
    if !was_on {
        note(&state, SecurityEvent::SharingOn, "");
    }
    if may_unlock != could_unlock {
        note(&state, remote_unlock_event(may_unlock), "");
    }
    Ok(status)
}

/// Stop answering, and remember not to start next time.
#[tauri::command]
pub async fn share_stop(state: State<'_, AppState>) -> CommandResult<crate::sharing::ShareStatus> {
    let registry = state.registry()?;
    let was_on = state.sharing().is_running();
    let status = state.sharing().stop_and_remember(&registry)?;
    state.recompose_events();
    if was_on {
        note(&state, SecurityEvent::SharingOff, "");
    }
    Ok(status)
}

/// Offer to pair, for the next five minutes.
///
/// A code is what turns another computer into a device of this vault, so the
/// person is asked first, in a dialog of the platform's own; see `guard`. Not
/// when sharing is off: there is nothing to pair with then, `invite` says so,
/// and a question that leads only to that refusal is noise.
#[tauri::command]
pub async fn new_pairing_code(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> CommandResult<crate::sharing::ShareStatus> {
    let registry = state.registry()?;
    if state.sharing().status(&registry).sharing {
        crate::guard::ask(&app, crate::guard::desktop::pairing_prompt()).await?;
    }
    state.sharing().invite(&registry)
}

/// Offer to pair another *desktop* of the person's own, for the next five
/// minutes: the same as [`new_pairing_code`], but what pairs is trusted as a
/// desk -- where the person sits -- and lends it to this computer's assistant.
///
/// Asked about first, in the same dialog and for the same reason, and the
/// kind is the one thing a code carries: this is the only way to make one.
#[tauri::command]
pub async fn share_invite_desktop(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> CommandResult<crate::sharing::ShareStatus> {
    let registry = state.registry()?;
    if state.sharing().status(&registry).sharing {
        crate::guard::ask(&app, crate::guard::desktop::pairing_prompt()).await?;
    }
    state.sharing().invite_as(&registry, true)
}

/// Withdraw the offer.
#[tauri::command]
pub async fn cancel_pairing(
    state: State<'_, AppState>,
) -> CommandResult<crate::sharing::ShareStatus> {
    let registry = state.registry()?;
    Ok(state.sharing().cancel_invite(&registry))
}

/// Take a device's access away. It has to pair again to get it back.
#[tauri::command]
pub async fn revoke_device(
    state: State<'_, AppState>,
    id: String,
) -> CommandResult<crate::sharing::ShareStatus> {
    let registry = state.registry()?;
    let name = registry.device(&id).map(|d| d.name);
    let status = state.sharing().revoke(&registry, &id)?;
    // None: there was no such device, so nothing was removed.
    if let Some(name) = name {
        note(&state, SecurityEvent::DeviceRemoved, &name);
    }
    Ok(status)
}

// ---- letting an MCP client use this vault --------------------------------

/// What the MCP pane draws.
#[tauri::command]
pub async fn mcp_status(state: State<'_, AppState>) -> CommandResult<crate::mcp::McpStatus> {
    Ok(state.mcp().status())
}

/// Start answering `POST /mcp`.
///
/// Loopback unless the interface names another address, and another address
/// is asked about first, in a dialog of the platform's own; see `guard`.
#[tauri::command]
pub async fn mcp_start(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    port: Option<u16>,
    address: Option<String>,
) -> CommandResult<crate::mcp::McpStatus> {
    // Serving a vault this window does not hold would be forwarding, which is
    // a thing nobody has asked for -- same guard as `share_start`.
    if state.is_remote() {
        return Err(CommandError::new(
            "unsupported",
            "this window is looking at a vault on another computer; serve it from there",
        ));
    }
    if state.sink().is_none() {
        return Err(CommandError::new("internal", "the window isn’t ready yet"));
    }

    let mut config = crate::mcp::Mcp::config();
    let port = port.unwrap_or_else(|| config.listen.port());
    let ip: std::net::IpAddr = match address.as_deref() {
        // Loopback by default, unlike sharing's "every interface": an MCP
        // server is for an agent on this desk, and the network case is what
        // the address picker is for. See `jatayu_server::mcp`'s module doc.
        None | Some("") => std::net::IpAddr::from([127, 0, 0, 1]),
        Some(other) => other
            .parse()
            .map_err(|_| CommandError::new("invalid", format!("{other} isn’t an address")))?,
    };
    config.listen = std::net::SocketAddr::new(ip, port);

    if let Some(prompt) =
        crate::guard::desktop::listening_prompt(crate::guard::desktop::Served::Mcp, config.listen)
    {
        crate::guard::ask(&app, prompt).await?;
    }
    let was_on = state.mcp().is_running();
    let status = state.mcp().start(state.service(), config, state.registry()?).await?;
    state.recompose_events();
    if !was_on {
        note(&state, SecurityEvent::ToolAccessOn, "");
    }
    Ok(status)
}

/// Stop answering, and remember not to start next time.
#[tauri::command]
pub async fn mcp_stop(state: State<'_, AppState>) -> CommandResult<crate::mcp::McpStatus> {
    let was_on = state.mcp().is_running();
    let status = state.mcp().stop_and_remember()?;
    state.recompose_events();
    if was_on {
        note(&state, SecurityEvent::ToolAccessOff, "");
    }
    Ok(status)
}

// ---- Web access -------------------------------------------------------------
//
// The interface in a browser on this machine's tailnet. See
// `docs/plans/web-access.md` and `crate::web`.

#[tauri::command]
pub async fn web_status(
    state: State<'_, AppState>,
) -> CommandResult<jatayu_server::web::WebStatus> {
    Ok(state.web().status())
}

/// Switch web access on. `port` is remembered for next time.
#[tauri::command]
pub async fn web_start(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    port: Option<u16>,
) -> CommandResult<jatayu_server::web::WebStatus> {
    // Same guard as `share_start`: serving a vault this window does not hold
    // would be forwarding somebody else's.
    if state.is_remote() {
        return Err(CommandError::new(
            "unsupported",
            "this window is looking at a vault on another computer; open it in a browser from there",
        ));
    }
    if state.sink().is_none() {
        return Err(CommandError::new("internal", "the window isn’t ready yet"));
    }
    let mut config = crate::web::WebAccess::config();
    if let Some(port) = port {
        config.port = port;
    }
    // Opens the vault's interface to browsers on the tailnet, signed in to with
    // the vault password: asked about in a dialog of the platform's own, as
    // `share_start` is. See `guard`.
    crate::guard::ask(&app, crate::guard::desktop::web_access_prompt(config.port)).await?;
    let registry = state.registry()?;
    let was_on = state.web().sink().is_some();
    let status = state
        .web()
        .start(state.service(), registry, crate::web::assets(&app), config, true)
        .await?;
    state.recompose_events();
    if !was_on {
        note(&state, SecurityEvent::WebAccessOn, "");
    }
    Ok(status)
}

#[tauri::command]
pub async fn web_stop(state: State<'_, AppState>) -> CommandResult<jatayu_server::web::WebStatus> {
    let was_on = state.web().sink().is_some();
    let status = state.web().stop_and_remember().await?;
    state.recompose_events();
    if was_on {
        note(&state, SecurityEvent::WebAccessOff, "");
    }
    Ok(status)
}

/// Change whether a destructive tool is offered at all. Off by default; see
/// `docs/plans/mcp.md`'s "Destructive tools are absent, not refused".
///
/// Turning it on asks first, in a dialog of the platform's own; see `guard`.
/// Turning it off is never asked about.
#[tauri::command]
pub async fn mcp_set_destructive(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    allow: bool,
) -> CommandResult<crate::mcp::McpStatus> {
    if allow {
        crate::guard::ask(&app, crate::guard::desktop::destructive_tools_prompt()).await?;
    }
    let could = crate::mcp::Mcp::config().allow_destructive;
    let status = state.mcp().set_destructive(state.service(), allow, state.registry()?).await?;
    state.recompose_events();
    if could != allow {
        note(&state, SecurityEvent::ToolMayDelete, if allow { "Allowed" } else { "Not allowed" });
    }
    Ok(status)
}

/// Mint a token for an MCP client, and hand it back once.
///
/// The interface shows it exactly once, with a copy button and a warning
/// that it will not be shown again -- this call is the only moment it exists
/// in plaintext outside `mcp.json`. `scopes` defaults to
/// [`jatayu_service::Scope::All`], matching what a paired desktop is
/// issued and what turning the switch on has always implied; the settings
/// panel offers checkboxes to narrow it, and `Registry::issue` itself is
/// what refuses an empty list rather than silently widening it back to
/// `All` -- see that function's own doc.
///
/// A token is a key to the vault that works from any program that holds it,
/// so the person is asked first, in a dialog of the platform's own that
/// script in a window cannot click; see `guard`. Declined, nothing is made.
#[tauri::command]
pub async fn mcp_issue_token(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    scopes: Option<Vec<jatayu_service::Scope>>,
) -> CommandResult<String> {
    let scopes = scopes.unwrap_or_else(|| vec![jatayu_service::Scope::All]);
    crate::guard::ask(&app, crate::guard::desktop::token_prompt(&scopes)).await?;
    let registry = state.registry()?;
    let token = state.mcp().issue_token(&registry, scopes)?;
    note(&state, SecurityEvent::ToolKeyMade, "");
    Ok(token)
}
