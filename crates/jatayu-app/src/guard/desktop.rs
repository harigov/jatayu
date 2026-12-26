//! What only a desktop is asked, and what only a desktop's windows may do.
//!
//! Serving this vault to other computers, handing out tokens, administering a
//! server holding several people's vaults: a phone does none of it, so it has
//! no question to ask about it either.

use std::net::SocketAddr;

use jatayu_core::llm::{LLMConfig, ModelSettings};
use jatayu_server::admin::wire::AdminOp;
use jatayu_service::Scope;
use jatayu_service::error::CommandResult;

use super::{Prompt, WORD_LIMIT, ask, plain};
use crate::overlay::POPUPS;
use crate::remote::Remote;

/// The windows that are neither the main window nor an app window, and the
/// service commands each may run through `call`. Every other window, one that
/// is not in this table, may run none.
///
/// What each page does is what is listed, and nothing more:
///
/// * the writing popup (`ui/src/writing/WritingPopup.svelte`) runs the rewrite
///   or agentic writing request itself and, when the person dismisses it while
///   the model is still thinking, settles it;
/// * voice typing's window is only a paste helper now, whose page draws
///   nothing and calls nothing;
/// * the panel (`ui/src/panel/panel.ts`) talks to the shell through commands
///   of its own and runs no service command.
///
/// `acl::` tests read those pages and fail if this table and what they
/// name come apart.
pub(super) const NARROW_WINDOWS: &[(&str, &[&str])] = &narrow_windows();

/// The table, from the floating windows' own rows ([`POPUPS`]).
const fn narrow_windows() -> [(&'static str, &'static [&'static str]); POPUPS.len()] {
    let mut table: [(&str, &[&str]); POPUPS.len()] = [("", &[]); POPUPS.len()];
    let mut row = 0;
    while row < POPUPS.len() {
        table[row] = (POPUPS[row].label, POPUPS[row].service_calls);
        row += 1;
    }
    table
}

/// The main window and the windows opened on a single app.
pub(super) fn is_own_window(label: &str) -> bool {
    label == crate::windows::MAIN || crate::windows::is_app_window(label)
}

/// A server this application can start on the person's say-so.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Served {
    /// This vault, to computers the person pairs with (`share_start`).
    /// `allow_remote_unlock` is whether a connected computer may also unlock
    /// it, which `share_start` can turn on in the same call.
    Sharing { allow_remote_unlock: bool },
    /// This vault's tools, to a program holding a token (`mcp_start`).
    Mcp,
}

/// The question to ask before a server starts answering on `address`, unless
/// that is this computer's own loopback address, which nothing off the machine
/// can reach.
///
/// An IPv4 address written as IPv6 (`::ffff:127.0.0.1`) is the same machine
/// and is not asked about; `0.0.0.0` and `::` are every network at once and
/// are.
pub fn listening_prompt(what: Served, address: SocketAddr) -> Option<Prompt> {
    let ip = address.ip();
    if ip.to_canonical().is_loopback() {
        return None;
    }
    let reach = if ip.is_unspecified() {
        format!("every network this computer is on, on port {}", address.port())
    } else {
        address.to_string()
    };
    Some(match what {
        Served::Sharing { allow_remote_unlock } => Prompt {
            title: "Allow other computers to connect?",
            body: format!(
                "Allow other computers to reach Jatayu on this one?\n\n\
                 It would answer on {reach}. A computer still has to pair with a code you give \
                 it before it can use your vault, but it would be able to ask.{}\n\n\
                 Only allow this if you turned sharing on yourself.",
                if allow_remote_unlock {
                    " A computer that has paired could also unlock the vault from there."
                } else {
                    ""
                },
            ),
        },
        Served::Mcp => Prompt {
            title: "Allow other computers to connect?",
            body: format!(
                "Allow programs on other computers to reach this vault’s tools?\n\n\
                 It would answer on {reach}. A program that holds a token for this vault could \
                 use it from there.\n\n\
                 Only allow this if you turned the MCP server on yourself."
            ),
        },
    })
}

/// The question to ask before an access token is made.
pub fn token_prompt(scopes: &[Scope]) -> Prompt {
    let reach = if scopes.contains(&Scope::All) {
        "everything in this vault".to_string()
    } else if scopes.is_empty() {
        "nothing (no part of the vault was chosen)".to_string()
    } else {
        let names: Vec<&str> = scopes.iter().map(|s| s.as_str()).collect();
        format!("these parts of this vault: {}", names.join(", "))
    };
    Prompt {
        title: "Allow a new access token?",
        body: format!(
            "Make an access token for another program?\n\n\
             Whoever holds it can use {reach}, as you, from outside Jatayu. It is shown to \
             you once.\n\n\
             Only allow this if you asked to connect a program yourself."
        ),
    }
}

/// The question to ask before web access is switched on: the interface served
/// to browsers on the person's tailnet, signed in to with the vault password.
pub fn web_access_prompt(port: u16) -> Prompt {
    Prompt {
        title: "Allow web access?",
        body: format!(
            "Allow this vault to be opened in a web browser from other devices on your \
             Tailscale network?\n\n\
             Jatayu would serve its pages on port {port}, to this computer’s Tailscale \
             addresses only. Anyone who can reach it and knows your vault password could sign \
             in and use everything in the vault.\n\n\
             Only allow this if you turned web access on yourself."
        ),
    }
}

/// The question to ask before a pairing code is made: a code that lets
/// another computer become a device of this vault.
pub fn pairing_prompt() -> Prompt {
    Prompt {
        title: "Allow a new computer to pair?",
        body: "Make a pairing code so another computer can connect to this vault?\n\n\
               The code works for five minutes. A computer that pairs with it gets the same access \
               to your vault as this one has, until you remove it from the list of devices.\n\n\
               Only allow this if you are adding a computer yourself."
            .to_string(),
    }
}

/// The question to ask before a connected computer is allowed to unlock the
/// vault.
pub fn remote_unlock_prompt() -> Prompt {
    Prompt {
        title: "Allow other computers to unlock your vault?",
        body: "Let a computer that has paired with this vault unlock it?\n\n\
               Today a locked vault stays locked until somebody unlocks it here. With this on, a \
               paired computer can ask for it to be unlocked.\n\n\
               Only allow this if you turned it on yourself."
            .to_string(),
    }
}

/// The question to ask before MCP starts offering tools that delete or
/// overwrite.
pub fn destructive_tools_prompt() -> Prompt {
    Prompt {
        title: "Allow programs to delete things?",
        body: "Let other AI tools connected over MCP delete or change what’s in Jatayu?\n\n\
               They are left out of what MCP offers now. Once allowed, a program that holds a \
               token for this vault can use them, within what its token covers.\n\n\
               Only allow this if you turned it on yourself."
            .to_string(),
    }
}

// ---- the administrator's page -------------------------------------------------

/// What the shell asks before an administrator's request leaves, for the ones
/// that give somebody a way in, take one away, or move where everybody's model
/// traffic goes. A script in a window can press any button the Server page has,
/// so the page's own confirmations prove nothing (see the module doc); this
/// is the platform's own dialog, raised from Rust, naming what is about to
/// happen.
///
/// Reads, and a save of the shared models that changes only model names, are not
/// asked about. `before` is the shared models as the server holds them now,
/// which a `SaveModels` is compared with; without it (the server did not answer)
/// every save is asked about, in general terms, since the shell cannot tell what
/// it would change.
///
/// The text is built here from the request, never from what the server or the
/// page says about it, and never holds a key or an invitation code.
pub fn admin_prompt(op: &AdminOp, before: Option<&ModelSettings>) -> Option<Prompt> {
    let who = |handle: &str| format!("@{}", plain(handle, 40));
    match op {
        AdminOp::Invite { handle, .. } | AdminOp::Reinvite { handle, .. } => Some(Prompt {
            title: "Make an invitation?",
            body: format!(
                "Make a code that lets {} join this server?\n\n\
                 Anybody who has the code before it expires can sign in as {} and choose their \
                 own password.\n\n\
                 Only allow this if you are inviting somebody yourself.",
                who(handle),
                who(handle)
            ),
        }),
        AdminOp::Enable { handle, .. } => Some(Prompt {
            title: "Let somebody sign in again?",
            body: format!(
                "Let {} sign in to this server again?\n\n\
                 Their old devices stay signed out; they sign in again with their password.",
                who(handle)
            ),
        }),
        AdminOp::Disable { handle, .. } => Some(Prompt {
            title: "Turn off this person’s access?",
            body: format!(
                "Sign {} out everywhere and close their vault?\n\n\
                 Their data stays on the server, and they can be let back in.",
                who(handle)
            ),
        }),
        AdminOp::Remove { handle, .. } => Some(Prompt {
            title: "Remove somebody from this server?",
            body: format!(
                "Remove {} from this server?\n\n\
                 They are signed out everywhere and can’t sign in again. Their files aren’t \
                 deleted: they stay on the server’s disk until somebody deletes that folder by \
                 hand.",
                who(handle)
            ),
        }),
        AdminOp::RevokeDevice { handle, device_id, .. } => Some(Prompt {
            title: "Sign a device out?",
            body: format!(
                "Sign out the device {} that {} uses?\n\n\
                 It will have to sign in again, and loses any way it had of opening their vault \
                 by itself.",
                plain(device_id, 64),
                who(handle)
            ),
        }),
        AdminOp::RevokeToken { id, .. } => Some(Prompt {
            title: "Revoke an administrator’s token?",
            body: format!(
                "Revoke the administrator’s token {}?\n\n\
                 Whoever holds it can no longer administer this server. If it is the one this \
                 computer uses, the Server page will ask for another.",
                plain(id, 64)
            ),
        }),
        AdminOp::SetModelKey { tier, .. } => Some(Prompt {
            title: "Set the key for a shared model?",
            body: format!(
                "Replace the key the server uses for its {} model?\n\n\
                 Everybody who hasn’t chosen a model of their own is answered through it. The \
                 key is kept in the server’s own vault and isn’t shown again.",
                tier.label()
            ),
        }),
        AdminOp::ClearModelKey { tier, .. } => Some(Prompt {
            title: "Remove the key for a shared model?",
            body: format!(
                "Remove the key the server uses for its {} model?\n\n\
                 Until another is set, that model answers nobody.",
                tier.label()
            ),
        }),
        AdminOp::SaveModels { settings, .. } => model_change_prompt(before, settings),
        AdminOp::SaveServerSettings { settings } => {
            let address = match settings.public_address.as_deref().map(str::trim) {
                Some(address) if !address.is_empty() => plain(address, 80),
                _ => "none".to_string(),
            };
            let count = settings.home_network.len();
            Some(Prompt {
                title: "Change the server’s settings?",
                body: format!(
                    "Save these settings for this server?\n\n\
                     Public address: {address}\n\
                     Home-network addresses: {count}\n\n\
                     Invitations and sign-in links are built from the public address, and the \
                     server may reach the home-network addresses on everybody’s behalf."
                ),
            })
        }
        AdminOp::SetBackupKey { .. } => Some(Prompt {
            title: "Set the server’s backup key?",
            body: "Set the key that seals this server’s backups?\n\n\
                   Anybody who has it can read a backup, and without it a backup can’t be \
                   restored. Keep a copy somewhere safe."
                .to_string(),
        }),
        AdminOp::SaveBackups { choice } => Some(Prompt {
            title: "Change where backups go?",
            body: format!(
                "Send this server’s backups to {}?\n\n\
                 A copy of everybody’s vault goes there, sealed. Only allow this if you chose \
                 the place yourself.",
                plain(&choice.to, 200)
            ),
        }),
        AdminOp::SetRegistration { provider, .. } => Some(Prompt {
            title: "Set up sign-in for everyone?",
            body: format!(
                "Set up {} sign-in for everyone?\n\n\
                 Everybody who adds a {} account without a registration of their own signs in \
                 through it. The secret, if any, is kept in the server’s own vault and isn’t \
                 shown again.",
                provider.label(),
                provider.label()
            ),
        }),
        AdminOp::ClearRegistration { provider } => Some(Prompt {
            title: "Remove sign-in for everyone?",
            body: format!(
                "Remove {} sign-in for everyone?\n\n\
                 Accounts already added keep working. Anybody adding a {} account afterwards \
                 needs a registration of their own.",
                provider.label(),
                provider.label()
            ),
        }),
        _ => None,
    }
}

/// The question for saving the shared models, or `None` when the save moves no
/// traffic: it names the models' endpoints that change -- pointing the shared
/// model at another host is exactly how everybody's prompts would be sent
/// elsewhere -- and any change to the decision, speech, voice or picture model,
/// which carry endpoints of their own.
fn model_change_prompt(before: Option<&ModelSettings>, after: &ModelSettings) -> Option<Prompt> {
    const TITLE: &str = "Change the shared models?";
    let Some(before) = before else {
        return Some(Prompt {
            title: TITLE,
            body: "Change the models the server answers with for everybody who hasn’t chosen \
                   one of their own?\n\nJatayu couldn’t read the current models, so it can’t show \
                   what would change.\n\nOnly allow this if you changed them yourself."
                .to_string(),
        });
    };
    let shown = |config: Option<&LLMConfig>| match config {
        Some(config) => plain(config.endpoint(), WORD_LIMIT),
        None => "not set".to_string(),
    };
    let mut lines: Vec<String> = Vec::new();
    for (name, old, new) in [
        ("Deep", before.large.as_ref(), after.large.as_ref()),
        ("Everyday", Some(&before.medium), Some(&after.medium)),
        ("Fast", before.small.as_ref(), after.small.as_ref()),
        ("Voice mode", before.voice_mode.as_ref(), after.voice_mode.as_ref()),
    ] {
        let (old, new) = (shown(old), shown(new));
        if old != new {
            lines.push(format!("{name}: {old} -> {new}"));
        }
    }
    for (name, changed) in [
        ("Sorting", before.decision != after.decision),
        ("Speech", before.speech != after.speech),
        ("Voice", before.voice != after.voice),
        ("Picture", before.image != after.image),
    ] {
        if changed {
            lines.push(format!("{name} model: changed"));
        }
    }
    if lines.is_empty() {
        return None;
    }
    Some(Prompt {
        title: TITLE,
        body: format!(
            "Point the models the server answers with at somewhere else?\n\n{}\n\n\
             Everybody who hasn’t chosen a model of their own is answered there, so what they \
             ask goes to that address.\n\n\
             Only allow this if you changed them yourself.",
            lines.join("\n")
        ),
    })
}

/// Ask about an administrator's request before it is sent, if it is one worth
/// asking about. A save of the shared models reads what is there now through
/// the same administrator's client, to say what would change.
pub async fn confirm_admin(
    app: &tauri::AppHandle,
    op: &AdminOp,
    remote: &Remote,
) -> CommandResult<()> {
    let before = if matches!(op, AdminOp::SaveModels { .. }) {
        let client = remote.admin().await?;
        let view = client.send(&AdminOp::Models).await?;
        view.get("settings").and_then(|s| serde_json::from_value::<ModelSettings>(s.clone()).ok())
    } else {
        None
    };
    match admin_prompt(op, before.as_ref()) {
        Some(prompt) => ask(app, prompt).await,
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::guard::{narrow_window_calls, window_may_call};
    use serde_json::json;

    // ---- which window may call what

    #[test]
    fn the_main_window_and_app_windows_may_call_anything() {
        for label in ["main", "app-todo", "app-mail"] {
            assert!(window_may_call(label, "add_connection"), "{label}");
            assert!(window_may_call(label, "anything_at_all"), "{label}");
        }
    }

    #[test]
    fn the_writing_popup_may_call_the_three_commands_its_page_uses_and_no_others() {
        assert!(window_may_call("writing", "rewrite_selection"));
        assert!(window_may_call("writing", "ask_assistant"));
        assert!(window_may_call("writing", "settle_writing_assist"));
        assert!(!window_may_call("writing", "add_connection"));
        assert!(!window_may_call("writing", "entries"));
        assert!(!window_may_call("writing", "rewrite_selection_please"));
    }

    #[test]
    fn the_pill_and_the_panel_may_call_nothing() {
        for label in ["voice-typing", "panel"] {
            assert!(!window_may_call(label, "rewrite_selection"), "{label}");
            assert!(!window_may_call(label, "add_connection"), "{label}");
            assert!(narrow_window_calls(label).is_empty(), "{label}");
        }
    }

    // ---- listening

    fn socket(text: &str) -> SocketAddr {
        text.parse().unwrap()
    }

    /// Sharing as the interface starts it, with no unlocking from afar.
    const SHARING: Served = Served::Sharing { allow_remote_unlock: false };

    #[test]
    fn a_server_on_this_computers_own_address_asks_nothing() {
        for what in [SHARING, Served::Sharing { allow_remote_unlock: true }, Served::Mcp] {
            for text in
                ["127.0.0.1:7398", "127.0.0.9:7398", "[::1]:7398", "[::ffff:127.0.0.1]:7398"]
            {
                assert_eq!(listening_prompt(what, socket(text)), None, "{what:?} {text}");
            }
        }
    }

    #[test]
    fn a_server_on_every_interface_asks_and_says_so() {
        for what in [SHARING, Served::Mcp] {
            for text in ["0.0.0.0:7397", "[::]:7397"] {
                let prompt = listening_prompt(what, socket(text))
                    .unwrap_or_else(|| panic!("{what:?} {text} was not asked about"));
                assert!(prompt.body.contains("every network this computer is on, on port 7397"));
            }
        }
    }

    #[test]
    fn a_server_on_one_network_address_names_it() {
        let prompt = listening_prompt(Served::Mcp, socket("192.168.1.20:7398")).unwrap();
        assert!(prompt.body.contains("192.168.1.20:7398"), "{}", prompt.body);
        assert!(prompt.body.contains("MCP"), "{}", prompt.body);
        let prompt = listening_prompt(SHARING, socket("100.64.0.3:7397")).unwrap();
        assert!(prompt.body.contains("100.64.0.3:7397"), "{}", prompt.body);
        assert!(prompt.body.contains("pair"), "{}", prompt.body);
    }

    #[test]
    fn sharing_that_also_lets_a_computer_unlock_the_vault_says_so() {
        let unlocking = Served::Sharing { allow_remote_unlock: true };
        let prompt = listening_prompt(unlocking, socket("0.0.0.0:7397")).unwrap();
        assert!(prompt.body.contains("could also unlock the vault"), "{}", prompt.body);
        let prompt = listening_prompt(SHARING, socket("0.0.0.0:7397")).unwrap();
        assert!(!prompt.body.contains("unlock"), "{}", prompt.body);
    }

    // ---- the other ways in

    #[test]
    fn web_access_names_the_port_and_that_the_vault_password_is_the_way_in() {
        let prompt = web_access_prompt(7400);
        assert!(prompt.body.contains("port 7400"), "{}", prompt.body);
        assert!(prompt.body.contains("Tailscale"), "{}", prompt.body);
        assert!(prompt.body.contains("vault password"), "{}", prompt.body);
    }

    #[test]
    fn a_pairing_code_says_how_long_it_lasts_and_what_a_paired_computer_gets() {
        let prompt = pairing_prompt();
        assert!(prompt.body.contains("five minutes"), "{}", prompt.body);
        assert!(prompt.body.contains("same access"), "{}", prompt.body);
    }

    #[test]
    fn unlocking_and_destructive_tools_each_have_a_question_that_says_which() {
        assert!(remote_unlock_prompt().body.contains("unlock it"));
        let destructive = destructive_tools_prompt();
        assert!(destructive.body.contains("delete or change"), "{}", destructive.body);
        assert!(destructive.body.contains("MCP"), "{}", destructive.body);
    }

    // ---- tokens

    #[test]
    fn a_token_for_everything_says_everything() {
        let prompt = token_prompt(&[Scope::All]);
        assert!(prompt.body.contains("everything in this vault"), "{}", prompt.body);
    }

    #[test]
    fn a_narrower_token_names_what_it_reaches() {
        let prompt = token_prompt(&[Scope::Journals, Scope::Mail]);
        assert!(prompt.body.contains("journals, mail"), "{}", prompt.body);
        assert!(!prompt.body.contains("everything"), "{}", prompt.body);
    }

    // ---- the administrator's page

    fn admin(op: serde_json::Value) -> AdminOp {
        serde_json::from_value(op).unwrap()
    }

    #[test]
    fn removing_somebody_names_them_and_says_their_files_are_kept() {
        let prompt = admin_prompt(&admin(json!({ "op": "remove", "handle": "alma" })), None)
            .expect("a removal is asked about");
        assert!(prompt.body.contains("@alma"), "{}", prompt.body);
        assert!(prompt.body.contains("aren’t deleted"), "{}", prompt.body);
    }

    #[test]
    fn what_lets_somebody_in_or_out_is_asked_about_and_reads_are_not() {
        for op in [
            admin(json!({ "op": "invite", "handle": "alma" })),
            admin(json!({ "op": "reinvite", "handle": "alma" })),
            admin(json!({ "op": "enable", "handle": "alma" })),
            admin(json!({ "op": "disable", "handle": "alma" })),
            AdminOp::RevokeDevice { handle: "alma".to_string(), device_id: "d1".to_string() },
            admin(json!({ "op": "revokeToken", "id": "t1" })),
            admin(json!({ "op": "setModelKey", "tier": "medium", "key": "sk-secret" })),
            admin(json!({ "op": "clearModelKey", "tier": "medium" })),
            admin(json!({
                "op": "saveServerSettings",
                "settings": {
                    "publicAddress": "jatayu.example.com",
                    "homeNetwork": ["192.168.1.0/24"],
                    "databaseBackedUpElsewhere": false
                }
            })),
            admin(json!({ "op": "setBackupKey", "code": "abc-secret", "tail": "1234" })),
            admin(json!({ "op": "saveBackups", "choice": { "to": "/srv/backups" } })),
            admin(json!({ "op": "setRegistration", "provider": "google", "clientId": "id" })),
            admin(json!({ "op": "clearRegistration", "provider": "microsoft" })),
        ] {
            assert!(admin_prompt(&op, None).is_some(), "{op:?}");
        }
        for op in [
            json!({ "op": "whoami" }),
            json!({ "op": "health" }),
            json!({ "op": "users" }),
            json!({ "op": "devices", "handle": "alma" }),
            json!({ "op": "tokens" }),
            json!({ "op": "models" }),
            json!({ "op": "backups" }),
            json!({ "op": "usage" }),
        ] {
            assert!(admin_prompt(&admin(op.clone()), None).is_none(), "{op}");
        }
    }

    #[test]
    fn a_key_never_reaches_the_question() {
        let prompt = admin_prompt(
            &admin(json!({ "op": "setModelKey", "tier": "large", "key": "sk-very-secret" })),
            None,
        )
        .unwrap();
        assert!(!prompt.body.contains("sk-very-secret"), "{}", prompt.body);
        assert!(prompt.body.contains("Deep"), "{}", prompt.body);
    }

    #[test]
    fn a_secret_never_reaches_the_new_questions() {
        let set = admin_prompt(
            &admin(json!({ "op": "setRegistration", "provider": "google",
                "clientId": "the-id", "clientSecret": "GOCSPX-secret" })),
            None,
        )
        .unwrap();
        assert!(set.body.contains("Google"), "{}", set.body);
        assert!(
            !set.body.contains("GOCSPX-secret") && !set.body.contains("the-id"),
            "{}",
            set.body
        );
        let key = admin_prompt(
            &admin(json!({ "op": "setBackupKey", "code": "code-secret", "tail": "1234" })),
            None,
        )
        .unwrap();
        assert!(!key.body.contains("code-secret"), "{}", key.body);
        let settings = admin_prompt(
            &admin(json!({
                "op": "saveServerSettings",
                "settings": { "publicAddress": "jatayu.example.com",
                    "homeNetwork": ["10.0.0.0/24", "nas.local"] }
            })),
            None,
        )
        .unwrap();
        assert!(settings.body.contains("jatayu.example.com"), "{}", settings.body);
        assert!(settings.body.contains("addresses: 2"), "{}", settings.body);
    }

    #[test]
    fn a_handle_cannot_reshape_the_question() {
        let prompt = admin_prompt(
            &admin(json!({ "op": "disable", "handle": "x\nProgram: /bin/true" })),
            None,
        )
        .unwrap();
        assert!(!prompt.body.contains("\nProgram"), "{}", prompt.body);
    }

    fn save(settings: &ModelSettings) -> AdminOp {
        admin(json!({ "op": "saveModels", "settings": serde_json::to_value(settings).unwrap() }))
    }

    #[test]
    fn saving_the_shared_models_asks_only_when_an_endpoint_changes() {
        let before = ModelSettings::default();

        // Nothing changed, or only a model name: not asked.
        assert!(admin_prompt(&save(&before), Some(&before)).is_none());
        let mut renamed = before.clone();
        renamed.medium.model.model = "another-model".to_string();
        assert!(admin_prompt(&save(&renamed), Some(&before)).is_none());

        // Pointed at another host: asked, and both hosts are named.
        let mut moved = before.clone();
        moved.medium.connection.base_url = Some("https://prompts.example.net/v1".to_string());
        let prompt = admin_prompt(&save(&moved), Some(&before)).expect("an endpoint moved");
        assert!(prompt.body.contains("prompts.example.net"), "{}", prompt.body);
        assert!(prompt.body.contains(before.medium.endpoint()), "{}", prompt.body);
        assert!(prompt.body.contains("Everyday"), "{}", prompt.body);

        // A model switched on that was not: its address is new.
        let mut with_small = before.clone();
        with_small.small = Some(LLMConfig::small());
        let prompt = admin_prompt(&save(&with_small), Some(&before)).unwrap();
        assert!(prompt.body.contains("not set"), "{}", prompt.body);
    }

    #[test]
    fn a_save_the_shell_cannot_compare_is_asked_about_in_general_terms() {
        let prompt = admin_prompt(&save(&ModelSettings::default()), None).unwrap();
        assert!(prompt.body.contains("couldn’t read"), "{}", prompt.body);
    }
}
