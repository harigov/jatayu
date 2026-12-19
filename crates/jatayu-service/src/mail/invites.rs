//! Calendar invitations waiting for an answer at the top of the Inbox: what
//! `mail_invites` lists, and the one-off backfill that gives threads stored
//! before the thread mark existed their mark.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use jatayu_core::Vault;
use jatayu_core::calendar::Event;
use jatayu_core::id::{AccountId, ThreadId};
use jatayu_core::mail::{AttendeeResponse, InviteMethod, Thread, ThreadInvite};
use jatayu_core::store::calendars::EventQuery;
use jatayu_core::store::mail::ThreadFilter;
use jiff::{SignedDuration, Timestamp};

use crate::error::CommandResult;
use crate::mail::address::{is_own, own_mailboxes};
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
            found.extend(waiting_inbox(&vault, a.id, now)?);
        }
        found.sort_by_key(|thread| std::cmp::Reverse(thread.last_date));
        found.truncate(MAX_SHOWN);
        Ok(found)
    })
    .await
}

/// The Inbox threads of `account` whose invitation is still waiting for an
/// answer, newest first.
fn waiting_inbox(
    vault: &Vault,
    account: AccountId,
    now: Timestamp,
) -> jatayu_core::Result<Vec<Thread>> {
    let Some(mailbox) = vault.mail_inbox(account)? else { return Ok(Vec::new()) };
    let filter = ThreadFilter { snoozed: Some(false), ..ThreadFilter::default() };
    let mut cursor: Option<String> = None;
    let mut found = Vec::new();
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
    found.sort_by_key(|thread| std::cmp::Reverse(thread.last_date));
    Ok(found)
}

/// Whether `thread` carries an invitation still waiting for an answer.
fn waiting(thread: &Thread, now: Timestamp) -> bool {
    let Some(invite) = &thread.invite else { return false };
    invite.method == InviteMethod::Request
        && matches!(invite.my_response, None | Some(AttendeeResponse::NeedsAction))
        && now < ends_at(invite)
}

/// Record answers given in a calendar: every pending Inbox invitation whose
/// iCalendar UID matches a synced event gets the person's own attendee
/// response on the thread mark, when it is no longer `NeedsAction`. Answers
/// whether any thread changed.
///
/// Only the days the waiting invitations cover are read from the calendar,
/// and nothing at all when none is waiting -- this runs after every
/// calendar's sync.
pub fn sync_calendar_answers(vault: &Vault) -> jatayu_core::Result<bool> {
    let now = Timestamp::now();
    let accounts = vault.accounts()?;
    let mut waiting = Vec::new();
    for account in accounts.iter().filter(|a| a.services.mail) {
        let own = own_mailboxes(account);
        for thread in waiting_inbox(vault, account.id, now)? {
            if let Some(mark) = thread.invite.clone() {
                waiting.push((own.clone(), thread.id, mark));
            }
        }
    }
    let (Some(first), Some(last)) = (
        waiting.iter().map(|(_, _, mark)| mark.start).min(),
        waiting.iter().map(|(_, _, mark)| mark.end).max(),
    ) else {
        return Ok(false);
    };
    // Wide of the invitations' own dates: the calendar may hold the event
    // somewhere else by now -- moved after the mail went out, or a series
    // whose next occurrence is the one on file -- and the match is by UID,
    // not by date. Still a window, so years of history aren't read.
    let utc = jiff::tz::TimeZone::UTC;
    let from = first.min(now) - SignedDuration::from_hours(24 * 30);
    let to = last.max(now) + SignedDuration::from_hours(24 * 366);
    let events = vault.events(&EventQuery {
        from: Some(from.to_zoned(utc.clone()).date()),
        to: Some(to.to_zoned(utc).date()),
        ..EventQuery::default()
    })?;
    if events.is_empty() {
        return Ok(false);
    }
    let mut changed = false;
    for (own, thread, mark) in waiting {
        let Ok(mark_message) = vault.mail_message(mark.message) else { continue };
        let Some(uid) = mark_message.invite.as_ref().map(|i| i.uid.as_str()) else { continue };
        let Some(response) = answer_in_events(&events, uid, &own) else { continue };
        if mark.my_response == Some(response) {
            continue;
        }
        let mut updated = mark;
        updated.my_response = Some(response);
        if let Err(e) = vault.set_thread_invite(thread, Some(updated)) {
            tracing::warn!(
                error = %e,
                %thread,
                "could not record a calendar answer on a thread's invitation"
            );
            continue;
        }
        changed = true;
    }
    Ok(changed)
}

/// The person's own non-`NeedsAction` answer on a synced event matching the
/// invitation's iCalendar UID, if there is one.
fn answer_in_events(
    events: &[Event],
    uid: &str,
    own: &HashSet<String>,
) -> Option<AttendeeResponse> {
    for event in events {
        if !event_matches_uid(event, uid) {
            continue;
        }
        for guest in &event.guests {
            if !is_own(&guest.email, own) {
                continue;
            }
            if let Some(response) = guest.response
                && response != AttendeeResponse::NeedsAction
            {
                return Some(response);
            }
        }
    }
    None
}

/// Whether a synced event carries `uid` -- either its own identifier, the
/// provider's iCalendar UID kept in `series` (Google and Graph, where the
/// event id is not one), or the base of a per-occurrence uid (a feed's
/// `<uid>@<start>`, CalDAV's `<href>#<start>`).
fn event_matches_uid(event: &Event, uid: &str) -> bool {
    if uid.is_empty() {
        return false;
    }
    if event.uid == uid || event.series.as_deref() == Some(uid) {
        return true;
    }
    if let Some((base, _)) = event.uid.rsplit_once('#') {
        let tail = base.rsplit('/').next().unwrap_or(base);
        if base == uid || tail == uid || tail == format!("{uid}.ics") {
            return true;
        }
    }
    if let Some((base, suffix)) = event.uid.rsplit_once('@')
        && base == uid
        && suffix.as_bytes().first().is_some_and(u8::is_ascii_digit)
    {
        return true;
    }
    false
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
