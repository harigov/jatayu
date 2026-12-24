//! The service's half of a tool call: everything a [`ToolContext`] borrows
//! that only a running service can give it.
//!
//! The chat turn's `run_tool` and the `run_tool` command both run a tool
//! for real, so both build theirs here. A hook added here reaches both, and
//! cannot be given to chat and forgotten for MCP. The contexts that only
//! describe or judge a call are smaller on purpose and do not come through
//! here.

use std::sync::Arc;

use jatayu_assistant::tools::ToolContext;
use jatayu_core::Vault;
use jatayu_core::mail::Origin as MailOrigin;
use jiff::civil::Date;

use crate::documents::ToolDocuments;
use crate::domains::calendars::ToolCalendarWriter;
use crate::domains::mailscreener::ToolMailScreener;
use crate::domains::mailsorting::ToolMailSorting;
use crate::error::mail_rate_limit_error;
use crate::service::Service;

pub(crate) struct ToolHost {
    service: Arc<Service>,
    /// Held so a context's `mail_search` can borrow from it --
    /// `Service::mail_index` hands back an `Arc`, not a reference, and the
    /// `Arc` has to outlive the context.
    mail_index: Option<Arc<dyn jatayu_core::MailSearch>>,
    /// Likewise the documents' cache and index, for the document tools.
    documents: Option<ToolDocuments>,
    /// See `jatayu_assistant::tools::CalendarWriter`: the same functions a
    /// click in the calendar calls, for `create_event` and its siblings to
    /// reach an account's server through.
    calendar_writer: ToolCalendarWriter,
    /// See `jatayu_assistant::tools::MailSortingHook`: the service's
    /// tidy-pass preview and post-save re-sort work, for the mail category
    /// tools.
    mail_sorting: ToolMailSorting,
    /// See `jatayu_assistant::tools::ScreenerHook`: the same
    /// `screen_sender` work the command wraps, for the assistant's tool.
    mail_screener: ToolMailScreener,
    /// What the per-turn send limit counts this call under.
    rate_turn: String,
}

impl ToolHost {
    /// Called from a blocking thread of the runtime, which the calendar
    /// writer and the screener take their handle from.
    pub(crate) fn new(service: &Arc<Service>, vault: &Arc<Vault>, rate_turn: String) -> Self {
        Self {
            service: service.clone(),
            mail_index: service.mail_index(),
            documents: service
                .documents()
                .ok()
                .map(|state| ToolDocuments::new(service, state, vault.clone())),
            calendar_writer: ToolCalendarWriter::new(service.clone()),
            mail_sorting: ToolMailSorting::new(service.clone()),
            mail_screener: ToolMailScreener::new(service.clone()),
            rate_turn,
        }
    }

    /// Hand `f` a context with every hook wired. The caller adds only what is
    /// its own: who is asking, what is withheld, whether anybody is watching.
    pub(crate) fn context<R>(
        &self,
        vault: &Vault,
        today: Date,
        zone: &str,
        f: impl FnOnce(ToolContext<'_>) -> R,
    ) -> R {
        let rate_limit = |origin: &MailOrigin| -> jatayu_core::error::Result<()> {
            self.service
                .check_mail_rate_limit(origin, &self.rate_turn)
                .map_err(mail_rate_limit_error)
        };
        // See `ToolContext::after_mail_write`'s own doc: the one door a
        // successful mail write here shares with a person's own click
        // through `domains::mail` -- wakes the account's sync task and
        // drops its cached unread counts, so an assistant's, a script's or an
        // MCP client's archive or send is seen exactly as promptly as a
        // person's own.
        let after_mail_write = |account: jatayu_core::id::AccountId| {
            self.service.notify_mail_write(account);
        };
        // See `jatayu_assistant::tools::mail`'s `respond_to_invite` and
        // `jatayu_assistant::tools::InviteResponder`'s own doc: the
        // core cannot build an iTIP reply itself, so this closure is the
        // one gate that lets it, calling straight back into the same
        // function the `respond_to_invite` command wraps. See
        // `domains::mail::respond_to_invite_for_tool`'s doc for why
        // `Change::origin` is `None` from here.
        let invite_responder = |message_id: jatayu_core::id::MailMessageId,
                                response: jatayu_core::mail::AttendeeResponse,
                                comment: Option<String>,
                                origin: MailOrigin|
         -> jatayu_core::error::Result<()> {
            crate::domains::mail::respond_to_invite_for_tool(
                &self.service,
                message_id,
                response,
                comment,
                origin,
            )
        };
        f(ToolContext::new(vault, today, zone)
            .with_mail_search(self.mail_index.as_deref())
            .with_documents(
                self.documents.as_ref().map(|d| d as &dyn jatayu_core::documents::Documents),
            )
            .with_mail_rate_limit(&rate_limit)
            .with_after_mail_write(&after_mail_write)
            .with_mail_sorting(&self.mail_sorting)
            .with_mail_screener(&self.mail_screener)
            .with_invite_responder(&invite_responder)
            .with_calendar_writer(&self.calendar_writer))
    }
}
