//! Calendar invitations waiting for an answer at the top of the Inbox: what
//! `mail_invites` lists, and the one-off backfill that gives threads stored
//! before the thread mark existed their mark.

use std::collections::HashMap;
use std::sync::Arc;

use jatayu_core::Vault;
use jatayu_core::id::{AccountId, ThreadId};
use jatayu_core::mail::{AttendeeResponse, InviteMethod, Thread, ThreadInvite};
use jatayu_core::store::mail::ThreadFilter;
use jiff::{SignedDuration, Timestamp};

use crate::error::CommandResult;
use crate::service::{Service, blocking};

/// Threads read per page.
const PAGE: u32 = 50;
/// The most pages read of one Inbox, matching the follow-ups' own window.
const WINDOW_PAGES: usize = 40;
/// The most invitations listed.
const MAX_SHOWN: usize = 50;
/// The one-off backfill's name in `mail_backfills`.
pub const BACKFILL: &str = "thread_invites";

/// Inbox threads whose newest invitation is still waiting for an answer:
/// a request with no answer or `NeedsAction`, whose event has not ended.
/// `account`'s Inbox, or every mail account's Inbox for "All inboxes".
pub async fn invites(
    service: &Arc<Service>,
    account: Option<AccountId>,
) -> CommandResult<Vec<Thread>> {
    let vault = service.require()?;
    let now = service.now();
    blocking(move || {
        let accounts = vault.accounts()?;
        let mut found = Vec::new();
        for a in accounts.iter().filter(|a| a.services.mail && account.is_none_or(|id| id == a.id))
        {
            let Some(mailbox) = vault.mail_inbox(a.id)? else { continue };
            let filter = ThreadFilter { snoozed: Some(false), ..ThreadFilter::default() };
            let mut cursor: Option<String> = None;
            for _ in 0..WINDOW_PAGES {
                let page = vault.list_threads(mailbox, &filter, cursor.as_deref(), PAGE)?;
                for thread in page.threads {
                    if waiting(&thread, now) {
                        found.push(thread);
                    }
                }
                match page.next_cursor {
                    None => break,
                    Some(next) => cursor = Some(next),
                }
            }
        }
        found.sort_by_key(|thread| std::cmp::Reverse(thread.last_date));
        found.truncate(MAX_SHOWN);
        Ok(found)
    })
    .await
}

/// Whether `thread` carries an invitation still waiting for an answer.
fn waiting(thread: &Thread, now: Timestamp) -> bool {
    let Some(invite) = &thread.invite else { return false };
    invite.method == InviteMethod::Request
        && matches!(invite.my_response, None | Some(AttendeeResponse::NeedsAction))
        && now < ends_at(invite)
}

/// When an invitation's event has ended. An all-day event's end is the
/// exclusive midnight of the following date in UTC; one that somehow names
/// no later instant still counts until the end of its own day.
pub(crate) fn ends_at(invite: &ThreadInvite) -> Timestamp {
    if !invite.all_day {
        return invite.end;
    }
    let day_end = invite.start + SignedDuration::from_hours(24);
    std::cmp::max(invite.end, day_end)
}

/// Give every thread stored before the mark existed the newest request or
/// cancellation among its last sixty days' messages, once per vault. Returns
/// whether it ran.
pub fn backfill(vault: &Vault) -> jatayu_core::Result<bool> {
    if vault.mail_backfill_done(BACKFILL)? {
        return Ok(false);
    }
    let now = Timestamp::now();
    let from = now - SignedDuration::from_hours(24 * 60);
    let to = now + SignedDuration::from_secs(1);
    for account in vault.accounts()? {
        if !account.services.mail {
            continue;
        }
        let mut newest: HashMap<ThreadId, (Timestamp, ThreadInvite)> = HashMap::new();
        for message in vault.mail_between(account.id, from, to)? {
            let Some(invite) = &message.invite else { continue };
            let Some(mark) = ThreadInvite::from_invite(message.id, invite) else { continue };
            match newest.get(&message.thread_id) {
                Some((date, _)) if *date > message.date => {}
                _ => {
                    newest.insert(message.thread_id, (message.date, mark));
                }
            }
        }
        for (thread_id, (_, mark)) in newest {
            let Ok((thread, _)) = vault.thread(thread_id) else { continue };
            if thread.invite.is_some() {
                continue;
            }
            if let Err(e) = vault.set_thread_invite(thread_id, Some(mark)) {
                tracing::warn!(
                    error = %e,
                    thread = %thread_id,
                    "could not record a thread's invitation mark"
                );
            }
        }
    }
    vault.mark_mail_backfill_done(BACKFILL)?;
    Ok(true)
}
