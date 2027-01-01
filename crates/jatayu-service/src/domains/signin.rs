//! Signing in to a mailbox provider over OAuth: the three commands a client
//! calls, thin wrappers over [`crate::signin::SignIns`], which is where the
//! loopback, the token exchange and the waiting actually happen.
//!
//! # What this is not
//!
//! Not account management. There is no `Account` record on this side of the
//! plan yet -- see `docs/plans/mail.md`'s Phase 1 -- so these three commands
//! take a provider's endpoints, a client id, an optional client secret and a
//! scope list as plain arguments, exactly as a caller who has not yet
//! created an account would have them. `save_account`, once it exists, is
//! what turns a finished sign-in into a persisted one: see
//! [`crate::signin::SignIns::claim_tokens`]'s doc for the exact hand-off.
//!
//! # The three calls, in order
//!
//! 1. `begin_oauth_sign_in` opens a loopback port and returns immediately
//!    with a URL to open in a browser and a `sign_in_id` to remember.
//! 2. `await_oauth_sign_in` blocks -- up to
//!    [`crate::signin::SIGN_IN_TIMEOUT`] -- until the browser has come back
//!    and the code has been exchanged, and answers with the same
//!    `sign_in_id` under a name that says what it now means:
//!    `tokens_saved_under`. Safe to call again if a connection drops before
//!    the first answer arrives; it does not consume anything.
//! 3. `cancel_oauth_sign_in` withdraws a sign-in nobody is going to finish --
//!    the person closed the browser tab, or changed their mind.

use std::sync::Arc;

use jatayu_core::host::SignInProvider;
use jatayu_mail::oauth::OAuthClient;
use serde::{Deserialize, Serialize};

use super::Nothing;
use crate::ctx::Ctx;
use crate::error::{CommandError, CommandResult, codes};
use crate::service::Service;
use crate::signin::Named;
use crate::{command, command::Command};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BeginOAuthSignIn {
    pub auth_url: String,
    pub token_url: String,
    pub client_id: String,
    #[serde(default)]
    pub client_secret: Option<String>,
    pub scopes: Vec<String>,
    #[serde(default)]
    pub login_hint: Option<String>,
    /// A return address on the caller's own device's loopback, for a device
    /// that catches the provider's redirect itself and hands the code over
    /// with `deliver_oauth_code`. Absent: this service's own loopback, or the
    /// server's callback.
    #[serde(default)]
    pub redirect: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeliverOAuthCode {
    pub state: String,
    pub code: String,
    /// The service's name for itself (`iss`) in what it sent back; empty when
    /// it gave none. Left out by an app that does not read it.
    #[serde(default)]
    pub iss: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeliveredCode {
    pub delivered: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HouseholdRegistrations {
    pub google: bool,
    pub microsoft: bool,
    /// The household's client ids (never the secrets), so an account signed in
    /// with one can tell its id is the household's and ask for no secret.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub google_client_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub microsoft_client_id: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BegunSignIn {
    pub sign_in_id: String,
    pub url: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SignInRef {
    pub sign_in_id: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AwaitedSignIn {
    /// The `sign_in_id` again, renamed to say what it now means: the key
    /// `save_account`'s claim step will read
    /// [`crate::signin::SignIns::claim_tokens`] with.
    pub tokens_saved_under: String,
}

/// A vault is required and must already be unlocked, for the same reason
/// [`Service::require_unlocked`] exists at all: this call puts a request on
/// the network -- binding a port and, a little later, talking to a token
/// endpoint -- and the lock screen must not be a place from which requests
/// leave the machine. It does not otherwise touch the vault: nothing here
/// is written until `save_account` claims the tokens this produces.
async fn begin_oauth_sign_in(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: BeginOAuthSignIn,
) -> CommandResult<BegunSignIn> {
    let _ = svc.require_unlocked()?;
    let device_redirect =
        args.redirect.as_deref().map(crate::signin::validate_device_redirect).transpose()?;
    // No client id of the person's own: the household's registration for this
    // provider stands in, when the server has one. Its secret never leaves
    // here; `attach_oauth_sign_in` writes it onto the account.
    let (client_id, client_secret, household) = if args.client_id.trim().is_empty() {
        let registration = SignInProvider::for_auth_url(&args.auth_url)
            .and_then(|provider| svc.household_registration(provider))
            .ok_or_else(|| CommandError::new(codes::INVALID, "Give it a client id."))?;
        (registration.client_id.clone(), registration.client_secret.clone(), Some(registration))
    } else {
        // An account added with the household's registration carries its id
        // and no secret of its own: signing in again fills the secret back in.
        let own_secret = args.client_secret.as_deref().is_some_and(|s| !s.trim().is_empty());
        let registration = if own_secret {
            None
        } else {
            SignInProvider::for_auth_url(&args.auth_url)
                .and_then(|provider| svc.household_registration(provider))
                .filter(|r| r.client_id == args.client_id.trim())
        };
        match registration {
            Some(r) => (r.client_id.clone(), r.client_secret.clone(), Some(r)),
            None => (args.client_id, args.client_secret, None),
        }
    };
    let client = OAuthClient {
        client_id,
        client_secret,
        auth_url: args.auth_url,
        token_url: args.token_url,
        scopes: args.scopes,
        // Filled in by `SignIns::begin` itself, once the loopback's ephemeral
        // port is known -- see that function's doc.
        redirect: String::new(),
    };
    let begun = svc
        .sign_ins()
        .begin(client, args.login_hint.as_deref(), device_redirect, svc.clock())
        .await?;
    if let Some(registration) = household {
        svc.sign_ins().note_household(&begun.sign_in_id, registration, svc.now());
    }
    Ok(BegunSignIn { sign_in_id: begun.sign_in_id, url: begun.url })
}

async fn await_oauth_sign_in(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: SignInRef,
) -> CommandResult<AwaitedSignIn> {
    let tokens_saved_under = svc.sign_ins().wait(&args.sign_in_id).await?;
    Ok(AwaitedSignIn { tokens_saved_under })
}

async fn cancel_oauth_sign_in(svc: Arc<Service>, _ctx: Ctx, args: SignInRef) -> CommandResult<()> {
    svc.sign_ins().cancel(&args.sign_in_id);
    Ok(())
}

/// The device caught the provider's redirect and hands the code over. A code
/// is taken once, and only for a `state` this person's own sign-in is waiting
/// on, so a stray or replayed one answers `delivered: false`.
async fn deliver_oauth_code(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: DeliverOAuthCode,
) -> CommandResult<DeliveredCode> {
    let _ = svc.require_unlocked()?;
    let iss = args.iss.as_deref();
    if args.state.len() > 512 || args.code.len() > 4096 || iss.is_some_and(|i| i.len() > 2048) {
        return Err(CommandError::new(codes::INVALID, "that is not a sign-in code"));
    }
    Ok(DeliveredCode {
        delivered: svc.deliver_oauth_code(&args.state, &args.code, Named::from_wire(iss)),
    })
}

/// Which providers the household's server holds a registration for, so the
/// sign-in sheet can leave the client id out. Both false on a personal
/// installation.
async fn household_registrations(
    svc: Arc<Service>,
    _ctx: Ctx,
    _args: Nothing,
) -> CommandResult<HouseholdRegistrations> {
    let _ = svc.require_unlocked()?;
    let google = svc.household_registration(SignInProvider::Google);
    let microsoft = svc.household_registration(SignInProvider::Microsoft);
    Ok(HouseholdRegistrations {
        google: google.is_some(),
        microsoft: microsoft.is_some(),
        google_client_id: google.map(|r| r.client_id),
        microsoft_client_id: microsoft.map(|r| r.client_id),
    })
}

pub static COMMANDS: &[Command] = &[
    command! {
        name: "begin_oauth_sign_in", scope: Accounts, effect: Write,
        // OAuth sign-in. Its writes are entirely inside `crate::signin::SignIns` --
        // a loopback socket, a background task, a map of tokens waiting to be
        // claimed -- none of which is a vault record any list is drawn from. The
        // moment that changes something a list can show is `save_account`, in the
        // accounts domain, and that command names its own `change:`.
        unannounced: true,
        args: BeginOAuthSignIn, returns: "BegunSignIn",
        signature: &[
            ("authUrl", "string", true),
            ("tokenUrl", "string", true),
            ("clientId", "string", true),
            ("clientSecret", "string", false),
            ("scopes", "string[]", true),
            ("loginHint", "string", false),
            ("redirect", "string", false),
        ],
        run: begin_oauth_sign_in,
    },
    command! {
        name: "await_oauth_sign_in", scope: Accounts, effect: Read,
        args: SignInRef, returns: "AwaitedSignIn",
        signature: &[("signInId", "string", true)],
        run: await_oauth_sign_in,
    },
    // A Read, like the await beside it: it changes nothing anybody draws, and
    // a paired phone may hold no more than it does to sign in at all.
    command! {
        name: "deliver_oauth_code", scope: Accounts, effect: Read,
        args: DeliverOAuthCode, returns: "DeliveredCode",
        signature: &[
            ("state", "string", true),
            ("code", "string", true),
            ("iss", "string | null", false),
        ],
        run: deliver_oauth_code,
    },
    command! {
        name: "household_registrations", scope: Accounts, effect: Read,
        args: Nothing, returns: "HouseholdRegistrations", signature: &[],
        run: household_registrations,
    },
    command! {
        name: "cancel_oauth_sign_in", scope: Accounts, effect: Write,
        // Forgets a sign-in held in memory: see `begin_oauth_sign_in`.
        unannounced: true,
        args: SignInRef, returns: "void",
        signature: &[("signInId", "string", true)],
        run: cancel_oauth_sign_in,
    },
];
