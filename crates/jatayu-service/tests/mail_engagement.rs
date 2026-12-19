//! The service half of per-sender reading: the ninety-day walk, Trash and
//! drafts left out, own replies counted as answers, the six-hour cache, and
//! the vault-backed exemptions.

#[allow(dead_code)]
mod support;

use std::sync::Arc;

use jatayu_core::account::{Account, Identity, Provider};
use jatayu_core::id::{AccountId, MailboxId, PackId, ThreadId};
use jatayu_core::keepintouch::FACT_EMAIL;
use jatayu_core::library::{CONTACT_SLUG, Item};
use jatayu_core::mail::{
    Address, Category, CategorySource, ContactBook, MailContact, Mailbox, MailboxRole, Message,
    MessageFlags,
};
use jatayu_core::packstore::PackRef;
use jatayu_core::store::mail::IngestMessage;
use jatayu_service::Service;
use jatayu_service::mail::engagement::{EngagementCache, base_exemptions, readings, readings_for};
use jiff::{SignedDuration, Timestamp};

fn service() -> (Arc<Service>, tempfile::TempDir) {
    support::vault::service(None)
}

fn seed_account(svc: &Arc<Service>, address: &str) -> AccountId {
    let mut account = Account::new(Provider::Custom, address);
    account.services.mail = true;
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
fn seed_message(
    svc: &Arc<Service>,
    thread: ThreadId,
    account: AccountId,
    mailbox: MailboxId,
    uid: u32,
    name: &str,
    from: &str,
    date: Timestamp,
    flags: MessageFlags,
    category: Option<Category>,
) {
    let id = jatayu_core::id::MailMessageId::new();
    let message = Message {
        id,
        account_id: account,
        thread_id: thread,
        message_id_header: format!("<{id}@example.com>"),
        date,
        from: Address::new(name, from),
        to: vec![Address::bare("me@example.com")],
        cc: Vec::new(),
        bcc: Vec::new(),
        reply_to: Vec::new(),
        subject: "A message".into(),
        snippet: String::new(),
        flags,
        labels: Vec::new(),
        has_attachments: false,
        size: 128,
        category,
        category_source: CategorySource::Rules,
        pack: PackRef { account: account.to_string(), pack: PackId::new(), offset: 0, len: 0 },
        gmail: None,
        invite: None,
        unsubscribe: None,
        authenticated: None,
    };
    svc.get()
        .unwrap()
        .ingest_mail(account, vec![IngestMessage { message, mailbox, uid }])
        .unwrap();
}

fn seen() -> MessageFlags {
    MessageFlags { seen: true, ..MessageFlags::default() }
}

fn draft() -> MessageFlags {
    MessageFlags { draft: true, ..MessageFlags::default() }
}

#[tokio::test]
async fn readings_walk_the_window_and_leave_out_trash_spam_drafts_and_you() {
    let (svc, _dir) = service();
    let start = Timestamp::from_second(1_790_000_000).unwrap();
    let clock = Arc::new(support::clock::FakeClock::at(start));
    svc.set_clock(clock.clone());
    let account = seed_account(&svc, "me@example.com");
    let other = seed_account(&svc, "me@work.example");
    let inbox = seed_mailbox(&svc, account, "INBOX", MailboxRole::Inbox);
    let drafts = seed_mailbox(&svc, account, "Drafts", MailboxRole::Drafts);
    let trash = seed_mailbox(&svc, account, "Trash", MailboxRole::Trash);
    let spam = seed_mailbox(&svc, account, "Spam", MailboxRole::Spam);
    let other_inbox = seed_mailbox(&svc, other, "INBOX", MailboxRole::Inbox);
    let ago = |days: i64| start - SignedDuration::from_hours(24 * days);

    let answered_thread = ThreadId::new();
    seed_message(
        &svc,
        answered_thread,
        account,
        inbox,
        1,
        "Old News",
        "news@example.com",
        ago(40),
        seen(),
        Some(Category::Newsletter),
    );
    seed_message(
        &svc,
        answered_thread,
        account,
        inbox,
        2,
        "Me",
        "me@example.com",
        ago(35),
        MessageFlags::default(),
        Some(Category::Other),
    );
    for (uid, days) in [(3, 20), (4, 5), (5, 1)] {
        seed_message(
            &svc,
            ThreadId::new(),
            account,
            inbox,
            uid,
            "",
            "news@example.com",
            ago(days),
            MessageFlags::default(),
            Some(Category::Newsletter),
        );
    }
    // A draft of yours is not a reply.
    let slow_thread = ThreadId::new();
    seed_message(
        &svc,
        slow_thread,
        account,
        inbox,
        6,
        "Slow",
        "slow@example.com",
        ago(6),
        MessageFlags::default(),
        Some(Category::Important),
    );
    seed_message(
        &svc,
        slow_thread,
        account,
        drafts,
        1,
        "Me",
        "me@example.com",
        ago(5),
        draft(),
        Some(Category::Other),
    );
    // Gmail dots and a plus tag are one sender.
    seed_message(
        &svc,
        ThreadId::new(),
        account,
        inbox,
        7,
        "Sam",
        "Sam.Doe+lists@googlemail.com",
        ago(3),
        MessageFlags::default(),
        Some(Category::Other),
    );
    seed_message(
        &svc,
        ThreadId::new(),
        account,
        inbox,
        8,
        "Sam",
        "samdoe@gmail.com",
        ago(2),
        MessageFlags::default(),
        Some(Category::Other),
    );
    seed_message(
        &svc,
        ThreadId::new(),
        account,
        trash,
        1,
        "Binned",
        "trashed@example.com",
        ago(1),
        MessageFlags::default(),
        Some(Category::Other),
    );
    seed_message(
        &svc,
        ThreadId::new(),
        account,
        spam,
        1,
        "Spam",
        "spam@example.com",
        ago(1),
        MessageFlags::default(),
        Some(Category::Other),
    );
    seed_message(
        &svc,
        ThreadId::new(),
        other,
        other_inbox,
        1,
        "News",
        "news@example.com",
        ago(2),
        MessageFlags::default(),
        Some(Category::Newsletter),
    );

    let cache = EngagementCache::new();
    let all = readings(&svc, &cache).await.unwrap();
    assert_eq!(
        all.iter().filter(|r| r.account == account).count(),
        3,
        "news, slow and Sam; not me, trash or spam: {all:?}"
    );
    let news = all.iter().find(|r| r.account == account && r.email == "news@example.com").unwrap();
    assert_eq!(news.name, "Old News", "the newest message that carried a name");
    assert_eq!(news.received, 4);
    assert_eq!(news.opened, 1);
    assert_eq!(news.answered, 1, "only the thread with the person's reply after it");
    assert_eq!(news.last_14_days, 2);
    assert_eq!(news.before_14_days, 2);
    assert_eq!(news.unread_streak, 3, "three newest unopened, then the opened one");
    assert_eq!(news.kind, Category::Newsletter);

    let slow = all.iter().find(|r| r.account == account && r.email == "slow@example.com").unwrap();
    assert_eq!(slow.answered, 0, "the person's draft does not answer it");

    let sam = all.iter().find(|r| r.account == account && r.email == "samdoe@gmail.com").unwrap();
    assert_eq!(sam.received, 2, "gmail dots and a plus tag are one mailbox key");
    assert_eq!(sam.name, "Sam");

    assert!(all.iter().all(|r| r.email != "me@example.com"));
    assert!(all.iter().all(|r| r.email != "trashed@example.com"));
    assert!(all.iter().all(|r| r.email != "spam@example.com"));
    assert_eq!(
        all.iter().filter(|r| r.account == other && r.email == "news@example.com").count(),
        1,
        "the same sender in another account is a reading of its own"
    );
}

#[tokio::test]
async fn readings_are_cached_for_six_hours_and_read_again_after() {
    let (svc, _dir) = service();
    let start = Timestamp::from_second(1_790_000_000).unwrap();
    let clock = Arc::new(support::clock::FakeClock::at(start));
    svc.set_clock(clock.clone());
    let account = seed_account(&svc, "me@example.com");
    let inbox = seed_mailbox(&svc, account, "INBOX", MailboxRole::Inbox);
    let ago = |days: i64| start - SignedDuration::from_hours(24 * days);
    let cache = EngagementCache::new();

    seed_message(
        &svc,
        ThreadId::new(),
        account,
        inbox,
        1,
        "",
        "news@example.com",
        ago(2),
        MessageFlags::default(),
        Some(Category::Newsletter),
    );
    let first = readings_for(&svc, &cache, account).await.unwrap();
    assert_eq!(first[0].received, 1);

    seed_message(
        &svc,
        ThreadId::new(),
        account,
        inbox,
        2,
        "",
        "news@example.com",
        ago(1),
        MessageFlags::default(),
        Some(Category::Newsletter),
    );
    let cached = readings_for(&svc, &cache, account).await.unwrap();
    assert_eq!(cached[0].received, 1, "the second message arrives inside the cache window");

    clock.set(start + SignedDuration::from_secs(6 * 3600 - 1));
    let still = readings_for(&svc, &cache, account).await.unwrap();
    assert_eq!(still[0].received, 1, "just under six hours is still cached");

    clock.set(start + SignedDuration::from_secs(6 * 3600 + 1));
    let fresh = readings_for(&svc, &cache, account).await.unwrap();
    assert_eq!(fresh[0].received, 2, "past six hours the walk runs again");
}

#[tokio::test]
async fn base_exemptions_take_written_addresses_contacts_and_own_organisations() {
    let (svc, _dir) = service();
    let mut account = Account::new(Provider::Custom, "me@acme.example");
    account.services.mail = true;
    account.identities.push(Identity {
        name: String::new(),
        address: "me@other.example".into(),
        signature_html: String::new(),
    });
    let vault = svc.get().unwrap();
    vault.save_account(&account).unwrap();

    let book = ContactBook {
        contacts: vec![
            MailContact {
                address: "Writer@Example.com".into(),
                name: "Writer".into(),
                sent_to: 2,
                received_from: 1,
            },
            MailContact {
                address: "heard-only@example.com".into(),
                name: "Heard".into(),
                sent_to: 0,
                received_from: 5,
            },
        ],
        backfilled: true,
    };
    vault.save_mail_contacts(&book).unwrap();

    vault.seed_library().unwrap();
    let shelf = vault.kinds().unwrap().into_iter().find(|k| k.slug == CONTACT_SLUG).unwrap();
    let mut rafa = Item::new(shelf.id, "Rafa Ali");
    rafa.facts.insert(FACT_EMAIL.into(), "rafa@example.com, R.Ali+tag@gmail.com".into());
    vault.save_item(&rafa).unwrap();

    let exemptions = base_exemptions(&vault).unwrap();
    assert!(exemptions.written_to.contains("writer@example.com"));
    assert!(!exemptions.written_to.contains("heard-only@example.com"));
    assert!(exemptions.contacts.contains("rafa@example.com"));
    assert!(exemptions.contacts.contains("rali@gmail.com"));
    assert!(exemptions.own_organisations.contains("acme.example"));
    assert!(exemptions.own_organisations.contains("other.example"));
}
