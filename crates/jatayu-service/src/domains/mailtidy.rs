//! The tidy pass's commands: what it did, undoing one run, and previewing
//! what one category's settings would do now.

use std::sync::Arc;

use jatayu_core::mail::{OpKind, Origin, SortCategory};
use jiff::Timestamp;
use serde::Deserialize;

use crate::command;
use crate::ctx::Ctx;
use crate::error::{CommandError, CommandResult, codes};
use crate::mail::tidy::{PreviewCounts, TidyRunView};
use crate::service::{Service, blocking};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TidyRunsArgs {
    /// Only runs at or after this instant.
    #[serde(default)]
    pub since: Option<Timestamp>,
}

async fn tidy_runs(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: TidyRunsArgs,
) -> CommandResult<Vec<TidyRunView>> {
    let vault = svc.require()?;
    blocking(move || {
        let sorting = vault.mail_sorting()?;
        let runs = vault.tidy_runs(args.since)?;
        Ok(runs.iter().map(|run| TidyRunView::of(run, &sorting)).collect())
    })
    .await
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UndoTidyArgs {
    pub run: String,
}

async fn undo_tidy(svc: Arc<Service>, _ctx: Ctx, args: UndoTidyArgs) -> CommandResult<()> {
    let vault = svc.require()?;
    let account = blocking(move || {
        let Some(run) = vault.tidy_run(&args.run)? else {
            return Err(CommandError::new(
                codes::INVALID,
                format!("there is no tidy run called {:?}", args.run),
            ));
        };
        if run.undone {
            return Ok(run.account);
        }
        let Some(inbox) = vault.mail_inbox(run.account)? else {
            return Err(CommandError::new(
                codes::INVALID,
                "this account has no Inbox to move the threads back to",
            ));
        };
        if !run.threads.is_empty() {
            vault.apply_thread_ops(&run.threads, OpKind::Move { to: inbox }, Origin::Person)?;
        }
        // Out of Trash, mail that was archived before goes back to the
        // archive rather than filling the Inbox.
        if !run.outside_inbox.is_empty() {
            vault.apply_thread_ops(&run.outside_inbox, OpKind::Archive, Origin::Person)?;
        }
        vault.mark_tidy_run_undone(&run.id)?;
        Ok(run.account)
    })
    .await?;
    svc.notify_mail_write(account);
    Ok(())
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewCategoryArgs {
    pub category: SortCategory,
}

async fn preview_category(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: PreviewCategoryArgs,
) -> CommandResult<PreviewCounts> {
    let vault = svc.require()?;
    let now = svc.now();
    blocking(move || Ok(crate::mail::tidy::preview_category(&vault, &args.category, now)?)).await
}

pub static COMMANDS: &[crate::command::Command] = &[
    command! {
        name: "tidy_runs", scope: Mail, effect: Read,
        args: TidyRunsArgs, returns: "TidyRunView[]",
        signature: &[("since", "string | null", false)],
        run: tidy_runs,
    },
    command! {
        name: "undo_tidy", scope: Mail, effect: Write,
        change: Thread/Updated,
        records: Says("Undid a tidy of the Inbox"),
        args: UndoTidyArgs, returns: "void",
        signature: &[("run", "string", true)],
        run: undo_tidy,
    },
    command! {
        name: "preview_category", scope: Mail, effect: Read,
        args: PreviewCategoryArgs, returns: "PreviewCounts",
        signature: &[("category", "SortCategory", true)],
        run: preview_category,
    },
];
