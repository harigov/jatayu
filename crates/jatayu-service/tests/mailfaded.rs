//! Phase 7b's service checks for the Screener's weekly faded-sender look:
//! a faded sender is added once a week, a Keep holds for 180 days, and their
//! new mail stays held while they wait.

#[allow(dead_code)]
mod support;

use std::sync::Arc;

use jatayu_core::account::{Account, Provider};
use jatayu_core::id::{AccountId, MailMessageId, MailboxId, PackId, ThreadId};
use jatayu_core::mail::screener::{Judgement, SenderKey, Verdict, WaitReason};
use jatayu_core::mail::{
    Address, Category, CategorySource, ContactBook, MailContact, Mailbox, MailboxRole, Message,
    MessageFlags,
};
use jatayu_core::packstore::PackRef;
use jatayu_core::store::mail::IngestMessage;
use jatayu_service::Service;
use jatayu_service::ctx::Ctx;
use jatayu_service::mail::screener::{ScreenAction, ScreenerFacts, faded_tick, screen_ingest};
use jiff::{SignedDuration, Timestamp};
use serde_json::json;

fn service() -> (Arc<Service>, tempfile::TempDir) {
    support::vault::service(None)
}

fn seed_account(svc: &Arc<Service>, address: &str) -> AccountId {
    let mut account = Account::new(Provider::Custom, address);
    account.services.mail = true;
    svc.get().unwrap().save_account(&account).unwrap();
    account.id
}

fn seed_mailbox(svc: &Arc<Service>, account: AccountId) -> MailboxId {
    let mailbox = Mailbox::new(account, "INBOX", MailboxRole::Inbox);
    svc.get().unwrap().save_mailbox(&mailbox).unwrap();
    mailbox.id
}

async fn screener_on(svc: &Arc<Service>) {
    svc.call(Ctx::local(), "set_screener", json!({ "on": true })).await.unwrap();
}

fn message(
    account: AccountId,
    thread: ThreadId,
    uid: u32,
    from: &str,
    name: &str,
    date: Timestamp,
) -> Message {
    Message {
        id: MailMessageId::new(),
        account_id: account,
        thread_id: thread,
        message_id_header: format!("<{uid}@example.com>"),
        date,
        from: Address::new(name, from),
        to: vec![Address::bare("me@example.com")],
        cc: Vec::new(),
        bcc: Vec::new(),
        reply_to: Vec::new(),
        subject: "A quiet newsletter".into(),
        snippet: "hi".into(),
        flags: MessageFlags::default(),
        labels: Vec::new(),
        has_attachments: false,
        size: 128,
        category: Some(Category::Other),
        category_source: CategorySource::Rules,
        pack: PackRef { account: account.to_string(), pack: PackId::new(), offset: 0, len: 0 },
        gmail: None,
        invite: None,
        unsubscribe: None,
        authenticated: None,
    }
}

/// Ten unopened messages in the last ten days from `digest@letters.example`.
fn seed_faded(
    svc: &Arc<Service>,
    account: AccountId,
    inbox: MailboxId,
    first_uid: u32,
    now: Timestamp,
) {
    let mut messages = Vec::new();
    for day in 1..=10i64 {
        let uid = first_uid + u32::try_from(day).unwrap() - 1;
        let msg = message(
            account,
            ThreadId::new(),
            uid,
            "digest@letters.example",
            "Digest",
            now - SignedDuration::from_hours(24 * day),
        );
        messages.push(IngestMessage { message: msg, mailbox: inbox, uid });
    }
    svc.get().unwrap().ingest_mail(account, messages).unwrap();
}

#[tokio::test]
async fn a_faded_sender_is_added_once_and_not_again_within_the_week() {
    let (svc, _dir) = service();
    let start = Timestamp::from_second(1_790_000_000).unwrap();
    let clock = Arc::new(support::clock::FakeClock::at(start));
    svc.set_clock(clock.clone());
    let account = seed_account(&svc, "me@example.com");
    let inbox = seed_mailbox(&svc, account);
    screener_on(&svc).await;
    seed_faded(&svc, account, inbox, 1, start);

    faded_tick(&svc).await;
    let vault = svc.get().unwrap();
    let screener = vault.screener().unwrap();
    assert_eq!(screener.waiting.len(), 1, "{:?}", screener.waiting);
    let entry = &screener.waiting[0];
    assert_eq!(entry.account, account);
    assert_eq!(entry.email, "digest@letters.example");
    assert_eq!(entry.since, start);
    assert!(!entry.let_through);
    let WaitReason::Faded(stats) = &entry.reason else { panic!("a faded reason") };
    assert_eq!(stats.received, 10);
    assert_eq!(stats.opened, 0);
    assert_eq!(stats.days, 90);
    assert_eq!(screener.faded_checked_at, Some(start));

    faded_tick(&svc).await;
    assert_eq!(vault.screener().unwrap().waiting.len(), 1, "not added twice");

    clock.set(start + SignedDuration::from_hours(24 * 3));
    faded_tick(&svc).await;
    let screener = vault.screener().unwrap();
    assert_eq!(screener.waiting.len(), 1);
    assert_eq!(screener.faded_checked_at, Some(start), "inside the week it does not look again");

    let later = start + SignedDuration::from_hours(24 * 8);
    clock.set(later);
    faded_tick(&svc).await;
    let screener = vault.screener().unwrap();
    assert_eq!(screener.waiting.len(), 1, "already waiting, so still not added again");
    assert_eq!(screener.faded_checked_at, Some(later), "a week later it did look");
}

#[tokio::test]
async fn keep_holds_a_faded_sender_for_180_days() {
    let (svc, _dir) = service();
    let start = Timestamp::from_second(1_790_000_000).unwrap();
    let clock = Arc::new(support::clock::FakeClock::at(start));
    svc.set_clock(clock.clone());
    let account = seed_account(&svc, "me@example.com");
    let inbox = seed_mailbox(&svc, account);
    screener_on(&svc).await;
    seed_faded(&svc, account, inbox, 1, start);
    faded_tick(&svc).await;
    let vault = svc.get().unwrap();
    assert_eq!(vault.screener().unwrap().waiting.len(), 1);

    svc.call(
        Ctx::local(),
        "screen_sender",
        json!({ "account": account, "email": "digest@letters.example", "verdict": "keep" }),
    )
    .await
    .unwrap();
    let screener = vault.screener().unwrap();
    assert!(screener.waiting.is_empty(), "Keep clears the waiting entry");
    let decision = screener
        .decisions
        .iter()
        .find(|d| matches!(&d.key, SenderKey::Address(a) if a.as_str() == "digest@letters.example"))
        .expect("Keep recorded");
    let Verdict::Keep { until } = decision.verdict else { panic!("Keep recorded") };
    assert!(until >= start + SignedDuration::from_hours(24 * 179));
    assert!(until <= start + SignedDuration::from_hours(24 * 181));

    let day179 = start + SignedDuration::from_hours(24 * 179);
    clock.set(day179);
    seed_faded(&svc, account, inbox, 100, day179);
    faded_tick(&svc).await;
    let screener = vault.screener().unwrap();
    assert!(screener.waiting.is_empty(), "a running Keep exempts: {:?}", screener.waiting);
    assert_eq!(screener.faded_checked_at, Some(day179));

    let day187 = start + SignedDuration::from_hours(24 * 187);
    clock.set(day187);
    seed_faded(&svc, account, inbox, 200, day187);
    faded_tick(&svc).await;
    let screener = vault.screener().unwrap();
    assert_eq!(screener.waiting.len(), 1, "the expired Keep no longer exempts");
    assert!(matches!(&screener.waiting[0].reason, WaitReason::Faded(_)));
}

#[tokio::test]
async fn new_mail_from_a_faded_sender_is_held_while_they_wait() {
    let (svc, _dir) = service();
    let start = Timestamp::from_second(1_790_000_000).unwrap();
    let clock = Arc::new(support::clock::FakeClock::at(start));
    svc.set_clock(clock.clone());
    let account = seed_account(&svc, "me@example.com");
    let inbox = seed_mailbox(&svc, account);
    screener_on(&svc).await;
    seed_faded(&svc, account, inbox, 1, start);
    faded_tick(&svc).await;

    let vault = svc.get().unwrap();
    let screener = vault.screener().unwrap();
    assert!(matches!(screener.waiting.first().map(|w| &w.reason), Some(WaitReason::Faded(_))));
    // Make the sender otherwise known: the person has written to them. New
    // mail from them would pass, except that they are waiting as faded.
    vault
        .save_mail_contacts(&ContactBook {
            contacts: vec![MailContact {
                address: "digest@letters.example".into(),
                name: "Digest".into(),
                sent_to: 2,
                received_from: 10,
            }],
            backfilled: true,
        })
        .unwrap();
    let account_record = vault.account(account).unwrap();
    let mut without_waiting = screener.clone();
    without_waiting.waiting.clear();
    let plain = ScreenerFacts::build(&vault, &without_waiting).unwrap();
    assert_eq!(
        plain.judge(
            "digest@letters.example",
            &account_record,
            &without_waiting,
            false,
            None,
            start
        ),
        Judgement::Pass,
        "written to, so without the faded wait it would pass"
    );
    let facts = ScreenerFacts::build(&vault, &screener).unwrap();
    assert_eq!(
        facts.judge("digest@letters.example", &account_record, &screener, false, None, start),
        Judgement::Hold,
        "waiting as faded holds it"
    );

    let incoming =
        message(account, ThreadId::new(), 500, "digest@letters.example", "Digest", start);
    let action = screen_ingest(
        &account_record,
        &screener,
        &facts,
        &incoming,
        None,
        true,
        true,
        true,
        false,
        false,
        start,
    );
    assert_eq!(action, ScreenAction::Hold);
}
