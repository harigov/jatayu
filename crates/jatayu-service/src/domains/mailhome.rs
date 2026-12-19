//! The mail home's commands: what the reading pane shows when nothing is
//! open, and putting one of its suggestions away.

use std::sync::Arc;

use jatayu_core::id::AccountId;
use serde::Deserialize;

use crate::command;
use crate::ctx::Ctx;
use crate::error::{CommandError, CommandResult, codes};
use crate::mail::home::MailHome;
use crate::service::{Service, blocking};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MailHomeArgs {
    /// Only these accounts' mail, or every mail account when omitted.
    #[serde(default)]
    pub accounts: Option<Vec<AccountId>>,
}

async fn mail_home(svc: Arc<Service>, _ctx: Ctx, args: MailHomeArgs) -> CommandResult<MailHome> {
    crate::mail::home::mail_home(&svc, args.accounts).await
}

/// The longest suggestion id taken: the ids `mail_home` makes are a kind,
/// a category id, an account id and an address at most.
const MAX_ID_LEN: usize = 512;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DismissMailRecommendationArgs {
    pub id: String,
}

async fn dismiss_mail_recommendation(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: DismissMailRecommendationArgs,
) -> CommandResult<()> {
    let id = args.id.trim().to_string();
    if id.is_empty() || id.len() > MAX_ID_LEN {
        return Err(CommandError::new(codes::INVALID, "name a suggestion to dismiss"));
    }
    let vault = svc.require()?;
    let now = svc.now();
    blocking(move || {
        vault.update_mail_home(|state| state.dismiss(&id, now))?;
        Ok(())
    })
    .await
}

pub static COMMANDS: &[crate::command::Command] = &[
    command! {
        name: "mail_home", scope: Mail, effect: Read,
        args: MailHomeArgs, returns: "MailHome",
        signature: &[("accounts", "AccountId[] | null", false)],
        run: mail_home,
    },
    command! {
        name: "dismiss_mail_recommendation", scope: Mail, effect: Write,
        change: Settings / Updated,
        args: DismissMailRecommendationArgs, returns: "void",
        signature: &[("id", "string", true)],
        run: dismiss_mail_recommendation,
    },
];
