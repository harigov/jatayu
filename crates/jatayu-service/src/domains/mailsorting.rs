//! Settings → Mail: the categories a decision model sorts mail
//! into, and asking it to sort mail older than it reaches unasked.
//!
//! See [`jatayu_core::mail::sorting`] for the categories and
//! [`crate::mail::sort`] for the pass that uses them.

use crate::command;
use crate::ctx::Ctx;
use crate::error::{CommandError, CommandResult, codes};
use crate::mail::followup::FollowUpStatus;
use crate::mail::sort::OlderSortView;
use crate::service::{Service, blocking};
use jatayu_core::Vault;
use jatayu_core::agent::tools::{MailCategoryPreview, MailSortingHook};
use jatayu_core::id::AccountId;
use jatayu_core::mail::{MailAiFeature, MailSorting, SortCategory};
use jiff::SignedDuration;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

use super::Nothing;

/// What every command here answers. Mirrors the TS `MailSortingView`.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MailSortingView {
    pub sorting: MailSorting,
    /// The decision model sorting runs on, as `model at address`, or
    /// `model on this computer` -- `None` when none is switched on, in which
    /// case the categories wait and the small model sorts into the five tabs
    /// as before.
    pub decision_model: Option<String>,
    /// Asked-for sorts of older mail still running.
    pub older: Vec<OlderSortView>,
    /// Whether follow-ups can run, on which model, and what the pass has done
    /// for each account since the app started -- so that an Inbox with no
    /// list at its top can say whether nothing is waiting or nothing looked.
    pub follow_ups: FollowUpStatus,
}

fn view(svc: &Service, vault: &Vault) -> jatayu_core::Result<MailSortingView> {
    let sorting = vault.mail_sorting()?;
    let decision_model = vault.model_settings()?.decision.map(|d| match d.endpoint() {
        Some(endpoint) => format!("{} at {endpoint}", d.model.trim()),
        None => match d.local_model() {
            // Said here, since nothing is sorted until it can be asked.
            Some(m) => match crate::local::decide::not_ready(m) {
                Some(why) => format!("{} on this computer ({why})", m.name()),
                None => format!("{} on this computer", m.name()),
            },
            None => format!("{} on this computer", d.model.trim()),
        },
    });
    let mut older: Vec<OlderSortView> =
        svc.mail_older_sorts().iter().map(|(a, s)| OlderSortView::of(*a, s)).collect();
    older.sort_by_key(|o| o.account_id.to_string());
    let follow_ups = crate::mail::followup::status(svc, vault, &sorting)?;
    Ok(MailSortingView { sorting, decision_model, older, follow_ups })
}

async fn mail_sorting(
    svc: Arc<Service>,
    _ctx: Ctx,
    _args: Nothing,
) -> CommandResult<MailSortingView> {
    let vault = svc.require()?;
    let s = svc.clone();
    blocking(move || Ok(view(&s, &vault)?)).await
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveMailSorting {
    pub sorting: MailSorting,
}

/// The work that follows saving the category list, shared by the settings
/// command and the assistant's `save_mail_category` tool: reset both full
/// looks, and when a category was added start the asked-for older sort over
/// the window so existing mail can land in it.
pub(crate) fn after_save(
    svc: &Service,
    vault: &Vault,
    previous: &MailSorting,
    saved: &MailSorting,
) -> jatayu_core::Result<()> {
    let added =
        saved.categories.iter().any(|c| !previous.categories.iter().any(|old| old.id == c.id));
    // A longer window reaches mail the last full look stopped short of --
    // sorting's, and the follow-ups', which have a window of their own.
    if vault.supports_accounts() {
        for account in vault.accounts()? {
            svc.set_mail_sort_full_look(account.id, None);
            svc.set_mail_follow_up_full_look(account.id, None);
        }
    }
    if added && let Ok(decision) = vault.decision_access() {
        let ready = decision
            .config
            .local_model()
            .is_none_or(|model| crate::local::decide::not_ready(model).is_none());
        if ready {
            let since = svc
                .now()
                .checked_sub(SignedDuration::from_hours(24 * i64::from(saved.window_days)))
                .ok();
            for account in vault.accounts()?.into_iter().filter(|a| a.services.mail) {
                if decision.mail_allowed(&account, MailAiFeature::Categorize).is_ok() {
                    crate::mail::sort::start_older_sort(svc, account.id, since, true);
                }
            }
        }
    }
    Ok(())
}

async fn save_mail_sorting(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: SaveMailSorting,
) -> CommandResult<MailSortingView> {
    let vault = svc.require()?;
    let s = svc.clone();
    blocking(move || {
        let previous = vault.mail_sorting()?;
        vault.save_mail_sorting(&args.sorting)?;
        after_save(&s, &vault, &previous, &args.sorting)?;
        Ok(view(&s, &vault)?)
    })
    .await
}

/// The service's implementation of [`MailSortingHook`], handed to the mail
/// category tools through `ToolContext::with_mail_sorting`.
pub(crate) struct ToolMailSorting {
    svc: Arc<Service>,
}

impl ToolMailSorting {
    pub(crate) fn new(svc: Arc<Service>) -> Self {
        Self { svc }
    }

    fn vault(&self) -> jatayu_core::Result<Arc<Vault>> {
        self.svc.get().ok_or(jatayu_core::Error::Unsupported("the vault is not open right now"))
    }
}

impl MailSortingHook for ToolMailSorting {
    fn preview(&self, category: &SortCategory) -> jatayu_core::Result<MailCategoryPreview> {
        let vault = self.vault()?;
        let counts = crate::mail::tidy::preview_category(&vault, category, self.svc.now())?;
        Ok(MailCategoryPreview {
            archive: counts.archive,
            trash: counts.trash,
            keep_newest: counts.keep_newest,
        })
    }

    fn after_save(&self, previous: &MailSorting, saved: &MailSorting) -> jatayu_core::Result<()> {
        let vault = self.vault()?;
        after_save(&self.svc, &vault, previous, saved)
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SortOlderMail {
    /// One account, or every account that allows sorting.
    #[serde(default)]
    pub account: Option<AccountId>,
    /// How many days back; absent for all of it.
    #[serde(default)]
    pub days: Option<u32>,
    /// Ask again about threads already sorted, for after the categories
    /// changed.
    #[serde(default)]
    pub again: bool,
}

/// Start sorting older mail, a few pages a minute in the background. Needs
/// the decision model, and an account that allows sorting -- refused,
/// saying which is missing, rather than accepted and never done.
async fn sort_older_mail(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: SortOlderMail,
) -> CommandResult<MailSortingView> {
    let vault = svc.require()?;
    let s = svc.clone();
    blocking(move || {
        let decision = vault.decision_access().map_err(|e| {
            CommandError::new(
                codes::INVALID,
                format!("sorting older mail needs a decision model: {e}"),
            )
        })?;
        if let Some(model) = decision.config.local_model()
            && let Some(why) = crate::local::decide::not_ready(model)
        {
            return Err(CommandError::new(
                codes::INVALID,
                format!("sorting older mail needs {}, which is {why}", model.name()),
            ));
        }
        let accounts = match args.account {
            Some(id) => vec![vault.account(id)?],
            None => vault.accounts()?,
        };
        let allowed: Vec<_> = accounts
            .into_iter()
            .filter(|a| a.services.mail)
            .filter(|a| decision.mail_allowed(a, MailAiFeature::Categorize).is_ok())
            .collect();
        if allowed.is_empty() {
            return Err(CommandError::new(
                codes::FORBIDDEN,
                "no account allows its mail to be sorted by the models; switch on sorting under \
                 Settings → AI features → Mail",
            ));
        }
        let since = args
            .days
            .map(|d| s.now().checked_sub(SignedDuration::from_hours(24 * i64::from(d))))
            .transpose()
            .map_err(|e| CommandError::new(codes::INVALID, e.to_string()))?;
        for account in &allowed {
            crate::mail::sort::start_older_sort(&s, account.id, since, args.again);
        }
        Ok(view(&s, &vault)?)
    })
    .await
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StopSortingOlderMail {
    #[serde(default)]
    pub account: Option<AccountId>,
}

async fn stop_sorting_older_mail(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: StopSortingOlderMail,
) -> CommandResult<MailSortingView> {
    let vault = svc.require()?;
    let s = svc.clone();
    blocking(move || {
        match args.account {
            Some(id) => s.set_mail_older_sort(id, None),
            None => {
                for (id, _) in s.mail_older_sorts() {
                    s.set_mail_older_sort(id, None);
                }
            }
        }
        Ok(view(&s, &vault)?)
    })
    .await
}

pub static COMMANDS: &[crate::command::Command] = &[
    command! {
        name: "mail_sorting", scope: Mail, effect: Read,
        args: Nothing, returns: "MailSortingView", signature: &[],
        run: mail_sorting,
    },
    command! {
        name: "save_mail_sorting", scope: Mail, effect: Write,
        change: Settings / Updated,
        args: SaveMailSorting, returns: "MailSortingView",
        signature: &[("sorting", "MailSorting", true)],
        run: save_mail_sorting,
    },
    command! {
        name: "sort_older_mail", scope: Mail, effect: Write,
        // Starting or stopping a sort of older mail writes session state
        // (`Service::set_mail_older_sort`), not a record; the pane that asked has the
        // answer, and the threads it later files raise `Thread` from the pass that
        // files them. See `crate::mail::sort`.
        unannounced: true,
        args: SortOlderMail, returns: "MailSortingView",
        signature: &[
            ("account", "AccountId | null", false),
            ("days", "number | null", false),
            ("again", "boolean", false),
        ],
        run: sort_older_mail,
    },
    command! {
        name: "stop_sorting_older_mail", scope: Mail, effect: Write,
        // Session state, not a record: see `sort_older_mail`.
        unannounced: true,
        args: StopSortingOlderMail, returns: "MailSortingView",
        signature: &[("account", "AccountId | null", false)],
        run: stop_sorting_older_mail,
    },
];
