//! Writing help's commands -- thin doors onto [`crate::mail::write`], where
//! the gate, the voice and the model calls all live.
//!
//! The ones that ask a model are `effect: Read`, on `summarize_thread`'s own
//! reasoning (`domains::mail`'s own module docs): reaching a model is not a
//! write to the vault, and nothing a person did is changed by one -- a
//! suggestion is only ever written into a draft once a person has picked it,
//! through `save_draft`, which announces its own `change:`. Two write what is
//! derived, not what anybody did. `suggest_replies` keeps what it offered in
//! the learning record (`crate::mail::voicelearn::remember_offered`), which
//! nothing draws. `needs_reply`, and `suggest_replies` when it asks the same,
//! may keep the decision model's answer as the thread's follow-up -- the very
//! record the follow-up pass writes on its own about the same message, so
//! the top of the Inbox agrees with what was offered. That is asked once a
//! message: a second call, a retried one included, reads the answer back and
//! writes nothing, and `set_thread_follow_up` refuses a thread that moved
//! meanwhile. It announces the thread itself, by name, as the pass does,
//! rather than every call declaring a `change:`. Settings → Mail writing is
//! here too, being what they are all told.

use std::sync::Arc;

use jatayu_core::id::{AccountId, DraftId, MailMessageId, ThreadId};
use jatayu_core::mail::{Address, MailWriting};
use serde::{Deserialize, Serialize};

use crate::command;
use crate::ctx::Ctx;
use crate::error::CommandResult;
use crate::mail::check::DraftCheckReport;
use crate::mail::write::{ImproveMode, ReplySuggestion, WrittenText};
use crate::service::{Service, blocking};

use super::Nothing;

// ---- suggested replies ------------------------------------------------------

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SuggestRepliesArgs {
    pub id: ThreadId,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReplySuggestions {
    pub suggestions: Vec<ReplySuggestion>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NeedsReply {
    pub needed: bool,
}

/// Whether a thread waits on the person's reply -- `crate::mail::write::needs_reply`,
/// which may ask the decision model and keep its answer as the thread's
/// follow-up, announcing that itself as the follow-up pass does.
async fn needs_reply(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: SuggestRepliesArgs,
) -> CommandResult<NeedsReply> {
    let needed = crate::mail::write::needs_reply(&svc, args.id).await?;
    Ok(NeedsReply { needed })
}

/// `suggest_replies`'s whole body is `crate::mail::write::suggest_replies` --
/// the eligibility check, the gate, the cache and the model call all live
/// there.
async fn suggest_replies(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: SuggestRepliesArgs,
) -> CommandResult<ReplySuggestions> {
    let suggestions = crate::mail::write::suggest_replies(&svc, args.id).await?;
    Ok(ReplySuggestions { suggestions })
}

// ---- a draft from a few words ----------------------------------------------

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DraftWithAiArgs {
    pub account: AccountId,
    #[serde(default)]
    pub in_reply_to: Option<MailMessageId>,
    pub instruction: String,
    #[serde(default)]
    pub current_text: Option<String>,
    /// The address it is being written from, when that is not the account's own.
    #[serde(default)]
    pub identity: Option<String>,
    /// The instruction was dictated, not typed: it may be longer, and the model
    /// is told to read it as machine-transcribed speech.
    #[serde(default)]
    pub spoken: bool,
    /// Who the new message is addressed to, when the compose sheet knows:
    /// lets the prompt reason about the relationship and tone.
    #[serde(default)]
    pub recipients: Vec<Address>,
}

async fn draft_with_ai(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: DraftWithAiArgs,
) -> CommandResult<WrittenText> {
    crate::mail::write::draft_with_ai(
        &svc,
        args.account,
        args.in_reply_to,
        args.instruction,
        args.current_text,
        args.identity,
        args.spoken,
        args.recipients,
    )
    .await
}

// ---- improving what was written --------------------------------------------

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImproveWritingArgs {
    pub account: AccountId,
    pub text: String,
    pub mode: ImproveMode,
    #[serde(default)]
    pub instruction: Option<String>,
}

async fn improve_writing(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: ImproveWritingArgs,
) -> CommandResult<WrittenText> {
    crate::mail::write::improve_writing(&svc, args.account, args.text, args.mode, args.instruction)
        .await
}

// ---- Settings → Mail writing -----------------------------------------------

async fn mail_writing(svc: Arc<Service>, _ctx: Ctx, _args: Nothing) -> CommandResult<MailWriting> {
    let vault = svc.require()?;
    blocking(move || Ok(vault.mail_writing()?)).await
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveMailWriting {
    pub writing: MailWriting,
}

/// Saves the pane as they left it, all but `learn`: whether replies are learned
/// from is switched on the What Jatayu has learned page now, the field is no
/// longer read, and the stored value is left as it was.
async fn save_mail_writing(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: SaveMailWriting,
) -> CommandResult<MailWriting> {
    let vault = svc.require()?;
    let saved = {
        let vault = vault.clone();
        blocking(move || {
            let mut writing = args.writing;
            writing.learn = vault.mail_writing()?.learn;
            vault.save_mail_writing(&writing)?;
            Ok(vault.mail_writing()?)
        })
        .await?
    };
    crate::mail::ai::ready::forget_all(&svc, &vault).await;
    Ok(saved)
}

// ---- checks before sending ---------------------------------------------------

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CheckDraftArgs {
    pub id: DraftId,
}

/// The checks Settings → Mail writing lists, put to a model about a draft as
/// stored -- `crate::mail::check::check_draft`. Asked by compose when Send is
/// pressed; what it says only ever warns.
async fn check_draft(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: CheckDraftArgs,
) -> CommandResult<DraftCheckReport> {
    crate::mail::check::check_draft(&svc, args.id).await
}

pub static COMMANDS: &[crate::command::Command] = &[
    command! {
        name: "mail_writing", scope: Mail, effect: Read,
        args: Nothing, returns: "MailWriting", signature: &[],
        run: mail_writing,
    },
    command! {
        name: "save_mail_writing", scope: Mail, effect: Write,
        change: Settings / Updated,
        args: SaveMailWriting, returns: "MailWriting",
        signature: &[("writing", "MailWriting", true)],
        run: save_mail_writing,
    },
    command! {
        name: "check_draft", scope: Mail, effect: Read,
        args: CheckDraftArgs, returns: "DraftCheckReport",
        signature: &[("id", "DraftId", true)],
        run: check_draft,
    },
    command! {
        name: "needs_reply", scope: Mail, effect: Read,
        args: SuggestRepliesArgs, returns: "NeedsReply",
        signature: &[("id", "ThreadId", true)],
        run: needs_reply,
    },
    command! {
        name: "suggest_replies", scope: Mail, effect: Read,
        args: SuggestRepliesArgs, returns: "ReplySuggestions",
        signature: &[("id", "ThreadId", true)],
        run: suggest_replies,
    },
    command! {
        name: "draft_with_ai", scope: Mail, effect: Read,
        args: DraftWithAiArgs, returns: "WrittenText",
        signature: &[
            ("account", "AccountId", true),
            ("inReplyTo", "MailMessageId | null", false),
            ("instruction", "string", true),
            ("currentText", "string | null", false),
            ("identity", "string | null", false),
            ("spoken", "boolean", false),
            ("recipients", "MailAddress[]", false),
        ],
        run: draft_with_ai,
    },
    command! {
        name: "improve_writing", scope: Mail, effect: Read,
        args: ImproveWritingArgs, returns: "WrittenText",
        signature: &[
            ("account", "AccountId", true),
            ("text", "string", true),
            ("mode", "ImproveMode", true),
            ("instruction", "string | null", false),
        ],
        run: improve_writing,
    },
];
