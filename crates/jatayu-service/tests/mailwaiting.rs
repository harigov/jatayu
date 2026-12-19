//! Phase 4's service checks: what leaves "Waiting on you" when it is acted on
//! elsewhere -- a reply arriving by sync, an invitation answered in another
//! mail client, and one answered in a calendar -- and what never gets drafted.

#[allow(dead_code)]
mod support;

use std::sync::Arc;

use jatayu_core::account::{Account, MailNotify, Provider};
use jatayu_core::calendar::Calendar;
use jatayu_core::id::{AccountId, MailMessageId, MailboxId, PackId, ThreadId};
use jatayu_core::mail::{
    Address, AttendeeResponse, CategorySource, FollowUp, FollowUpKind, FollowUpMark, Invite,
    InviteAttendee, InviteMethod, Mailbox, MailboxRole, Message, MessageFlags,
};
use jatayu_core::packstore::PackRef;
use jatayu_core::store::mail::IngestMessage;
use jatayu_service::Service;
use jiff::{SignedDuration, Timestamp};

fn service() -> (Arc<Service>, tempfile::TempDir) {
    support::vault::service(None)
}

fn seed_account(svc: &Arc<Service>, address: &str) -> AccountId {
    let mut account = Account::new(Provider::Custom, address);
    account.services.mail = true;
    account.mail_notify = MailNotify::All;
    svc.get().unwrap().save_account(&account).unwrap();
    account.id
}

fn seed_mailbox(
    svc: &Arc<Service>,
    account: AccountId,
    name: &str,
    role: MailboxRole,
) -> MailboxId {
    let mailbox = Mailbox::new(account, name, role);
    svc.get().unwrap().save_mailbox(&mailbox).unwrap();
    mailbox.id
}

#[allow(clippy::too_many_arguments)]
fn message(
    account: AccountId,
    thread: ThreadId,
    from: &str,
    date: Timestamp,
    subject: &str,
    invite: Option<Invite>,
) -> Message {
    let id = MailMessageId::new();
    Message {
        id,
        account_id: account,
        thread_id: thread,
        message_id_header: format!("<{id}@example.com>"),
        date,
        from: Address::bare(from),
        to: vec![Address::bare("me@example.com")],
        cc: Vec::new(),
        bcc: Vec::new(),
        reply_to: Vec::new(),
        subject: subject.into(),
        snippet: String::new(),
        flags: MessageFlags::default(),
        labels: Vec::new(),
        has_attachments: false,
        size: 128,
        category: None,
        category_source: CategorySource::Rules,
        pack: PackRef { account: account.to_string(), pack: PackId::new(), offset: 0, len: 0 },
        gmail: None,
        invite,
        unsubscribe: None,
        authenticated: None,
    }
}

fn request(now: Timestamp, uid: &str) -> Invite {
    Invite {
        uid: uid.into(),
        method: InviteMethod::Request,
        summary: "Design review".into(),
        start: now + SignedDuration::from_hours(24),
        end: now + SignedDuration::from_hours(25),
        all_day: false,
        location: None,
        organizer: Address::bare("ada@example.com"),
        attendees: vec![
            InviteAttendee {
                address: Address::bare("ada@example.com"),
                response: AttendeeResponse::Accepted,
            },
            InviteAttendee {
                address: Address::bare("me@example.com"),
                response: AttendeeResponse::NeedsAction,
            },
        ],
        my_response: Some(AttendeeResponse::NeedsAction),
        recurrence: None,
    }
}

#[tokio::test]
async fn a_reply_arriving_by_sync_clears_the_follow_up() {
    let (svc, _dir) = service();
    let vault = svc.get().unwrap();
    let account = seed_account(&svc, "me@example.com");
    let inbox = seed_mailbox(&svc, account, "INBOX", MailboxRole::Inbox);
    let sent = seed_mailbox(&svc, account, "Sent", MailboxRole::Sent);
    let thread = ThreadId::new();
    let now = Timestamp::now();
    let asked = message(
        account,
        thread,
        "ada@example.com",
        now - SignedDuration::from_hours(24),
        "Dinner?",
        None,
    );
    vault
        .ingest_mail(
            account,
            vec![IngestMessage { message: asked.clone(), mailbox: inbox, uid: 1 }],
        )
        .unwrap();
    vault
        .set_thread_follow_up(
            thread,
            FollowUpMark { message: asked.id, message_count: 1, at: now },
            Some(FollowUp { kind: FollowUpKind::Reply, message: asked.id, since: asked.date }),
        )
        .unwrap();
    let (before, _) = vault.thread(thread).unwrap();
    assert!(before.follow_up.is_some());

    // The answer is sent from another mail client; it reaches this vault as
    // an ordinary Sent message from sync, not through the outbox.
    let answer = message(account, thread, "me@example.com", now, "Re: Dinner?", None);
    vault
        .ingest_mail(account, vec![IngestMessage { message: answer, mailbox: sent, uid: 1 }])
        .unwrap();
    let (after, _) = vault.thread(thread).unwrap();
    assert_eq!(after.follow_up, None, "the reply from elsewhere answers it");
    assert!(
        jatayu_service::mail::followup::follow_ups(&svc, None)
            .await
            .unwrap()
            .iter()
            .all(|t| t.id != thread),
        "and it leaves the follow-up list"
    );
}

#[tokio::test]
async fn a_reply_ingested_from_another_client_answers_the_thread_invite() {
    let (svc, _dir) = service();
    let vault = svc.get().unwrap();
    let account = seed_account(&svc, "me@example.com");
    let inbox = seed_mailbox(&svc, account, "INBOX", MailboxRole::Inbox);
    let sent = seed_mailbox(&svc, account, "Sent", MailboxRole::Sent);
    let now = Timestamp::now();
    let thread = ThreadId::new();
    let ask = message(
        account,
        thread,
        "ada@example.com",
        now - SignedDuration::from_hours(2),
        "Design review",
        Some(request(now, "evt-1@example.com")),
    );
    vault
        .ingest_mail(account, vec![IngestMessage { message: ask, mailbox: inbox, uid: 1 }])
        .unwrap();
    let (marked, _) = vault.thread(thread).unwrap();
    assert_eq!(
        marked.invite.as_ref().and_then(|i| i.my_response),
        Some(AttendeeResponse::NeedsAction)
    );

    let mut answered = request(now, "evt-1@example.com");
    answered.method = InviteMethod::Reply;
    answered.my_response = None;
    answered.attendees = vec![InviteAttendee {
        address: Address::bare("me@example.com"),
        response: AttendeeResponse::Accepted,
    }];
    let reply =
        message(account, thread, "me@example.com", now, "Accepted: Design review", Some(answered));
    vault
        .ingest_mail(account, vec![IngestMessage { message: reply, mailbox: sent, uid: 1 }])
        .unwrap();
    let (after, _) = vault.thread(thread).unwrap();
    assert_eq!(
        after.invite.as_ref().and_then(|i| i.my_response),
        Some(AttendeeResponse::Accepted),
        "the reply's own attendee status answers the mark"
    );
    let listed = jatayu_service::mail::invites::invites(&svc, Some(account)).await.unwrap();
    assert!(listed.is_empty(), "an answered invite leaves the waiting list");
}

#[tokio::test]
async fn an_answer_in_a_synced_calendar_answers_the_thread_invite() {
    let (svc, _dir) = service();
    let vault = svc.get().unwrap();
    let account = seed_account(&svc, "me@example.com");
    let inbox = seed_mailbox(&svc, account, "INBOX", MailboxRole::Inbox);
    let now = Timestamp::now();
    let thread = ThreadId::new();
    let ask = message(
        account,
        thread,
        "ada@example.com",
        now - SignedDuration::from_hours(2),
        "Design review",
        Some(request(now, "evt-1@example.com")),
    );
    vault
        .ingest_mail(account, vec![IngestMessage { message: ask, mailbox: inbox, uid: 1 }])
        .unwrap();

    // The organiser has moved it a week on since the invitation went out:
    // the calendar's copy is matched by UID, not by date.
    let calendar = Calendar::subscribed("Work", "https://example.com/feed.ics");
    vault.save_calendar(&calendar).unwrap();
    let moved = request(now, "evt-1@example.com").start + SignedDuration::from_hours(24 * 7);
    let stamp = |t: Timestamp| t.strftime("%Y%m%dT%H%M%SZ").to_string();
    let ics = format!(
        "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//t//t//EN\r\n\
BEGIN:VEVENT\r\nUID:evt-1@example.com\r\nDTSTART:{}\r\n\
DTEND:{}\r\nSUMMARY:Design review\r\n\
ATTENDEE;CN=Me;PARTSTAT=ACCEPTED:mailto:me@example.com\r\n\
END:VEVENT\r\nEND:VCALENDAR\r\n",
        stamp(moved),
        stamp(moved + SignedDuration::from_hours(1)),
    );
    let today = now.to_zoned(jiff::tz::TimeZone::UTC).date();
    let range = (today - jiff::Span::new().days(30), today + jiff::Span::new().days(60));
    let report = vault.sync_calendar_from_ics(calendar.id, &ics, range, "UTC").unwrap();
    assert_eq!(report.events, 1);

    assert!(jatayu_service::mail::invites::sync_calendar_answers(&vault).unwrap());
    let (after, _) = vault.thread(thread).unwrap();
    assert_eq!(
        after.invite.and_then(|i| i.my_response),
        Some(AttendeeResponse::Accepted),
        "the calendar's own attendee answer reaches the thread"
    );
    let listed = jatayu_service::mail::invites::invites(&svc, Some(account)).await.unwrap();
    assert!(listed.is_empty());
    assert!(
        !jatayu_service::mail::invites::sync_calendar_answers(&vault).unwrap(),
        "nothing more to change on a second look"
    );
}
