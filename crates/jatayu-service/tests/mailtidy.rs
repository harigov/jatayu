//! Phase 3's service checks: `file_threads`, the tidy pass, its log, undo,
//! `preview_category`, skip-inbox and per-category notification settings.

#[allow(dead_code)]
mod support;

use std::sync::Arc;

use jatayu_core::account::{Account, MailNotify, Provider};
use jatayu_core::id::{AccountId, MailMessageId, MailboxId, PackId, ThreadId};
use jatayu_core::mail::{
    Address, AttendeeResponse, Category, CategorySource, FollowUp, FollowUpKind, FollowUpMark,
    InviteMethod, Mailbox, MailboxRole, Message, MessageFlags, OpKind, Origin, SortCategory,
    SortedBy, ThreadInvite,
};
use jatayu_core::packstore::PackRef;
use jatayu_core::store::mail::{IngestMessage, ThreadFilter};
use jatayu_service::Service;
use jatayu_service::ctx::Ctx;
use jatayu_service::mail::tidy::tidy_tick;
use jiff::{SignedDuration, Timestamp};
use serde_json::{Value, json};

const DAY: SignedDuration = SignedDuration::from_hours(24);

fn service() -> (Arc<Service>, tempfile::TempDir) {
    support::vault::service(None)
}

async fn call(svc: &Arc<Service>, name: &str, args: Value) -> Value {
    svc.call(Ctx::local(), name, args).await.unwrap_or_else(|e| panic!("{name}: {e}"))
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
fn seed_message(
    svc: &Arc<Service>,
    thread: ThreadId,
    account: AccountId,
    mailbox: MailboxId,
    uid: u32,
    from: &str,
    date: Timestamp,
    category: Option<Category>,
    flags: MessageFlags,
) -> MailMessageId {
    let id = MailMessageId::new();
    let message = Message {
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
    svc.get().unwrap().ingest_mail(account, vec![IngestMessage { message, mailbox, uid }]).unwrap();
    id
}

fn seed_thread(
    svc: &Arc<Service>,
    account: AccountId,
    mailbox: MailboxId,
    uid: u32,
    from: &str,
    date: Timestamp,
    category: Category,
) -> (ThreadId, MailMessageId) {
    let thread = ThreadId::new();
    let msg = seed_message(
        svc,
        thread,
        account,
        mailbox,
        uid,
        from,
        date,
        Some(category),
        MessageFlags::default(),
    );
    (thread, msg)
}

fn sorted_category(svc: &Arc<Service>) -> jatayu_core::mail::MailSorting {
    svc.get().unwrap().mail_sorting().unwrap()
}

fn category_with(
    svc: &Arc<Service>,
    id: &str,
    tweak: impl FnOnce(&mut SortCategory),
) -> SortCategory {
    let mut sorting = sorted_category(svc);
    let cat = sorting.categories.iter_mut().find(|c| c.id == id).unwrap();
    tweak(cat);
    let out = cat.clone();
    svc.get().unwrap().save_mail_sorting(&sorting).unwrap();
    out
}

#[tokio::test]
async fn file_threads_files_a_thread_and_a_senders_future_mail() {
    let (svc, _dir) = service();
    let account = seed_account(&svc, "me@example.com");
    let inbox = seed_mailbox(&svc, account, "INBOX", MailboxRole::Inbox);
    let now = Timestamp::now();

    let (one, msg) =
        seed_thread(&svc, account, inbox, 1, "news@example.com", now - DAY, Category::Newsletter);
    let two = ThreadId::new();
    seed_message(
        &svc,
        two,
        account,
        inbox,
        2,
        "news@example.com",
        now - DAY,
        Some(Category::Newsletter),
        MessageFlags::default(),
    );

    call(
        &svc,
        "file_threads",
        json!({ "threads": [one, two], "category": "codes", "scope": "thread" }),
    )
    .await;
    let thread = svc.get().unwrap().thread(one).unwrap().0;
    assert_eq!(thread.category, Some(Category::Notification));
    let sorted = thread.sorted_as.expect("filed under its own category");
    assert_eq!((sorted.category.as_str(), sorted.by), ("codes", SortedBy::Person));
    assert_eq!(sorted.message, msg);
    assert_eq!(
        svc.get().unwrap().mail_message(msg).unwrap().category_source,
        CategorySource::Person
    );
    assert!(svc.get().unwrap().category_rules(account).unwrap().rules.is_empty());
    let counts = call(&svc, "sort_counts", json!({ "mailbox": inbox })).await;
    assert_eq!(counts[0]["category"], "codes", "{counts}");
    assert_eq!(counts[0]["threads"], 2, "{counts}");

    // Sender scope stores the rule and files their other threads too.
    let (three, _) =
        seed_thread(&svc, account, inbox, 3, "bills@example.com", now - DAY, Category::Other);
    let four = ThreadId::new();
    seed_message(
        &svc,
        four,
        account,
        inbox,
        4,
        "bills@example.com",
        now - DAY,
        Some(Category::Other),
        MessageFlags::default(),
    );
    call(
        &svc,
        "file_threads",
        json!({ "threads": [three], "category": "promotions", "scope": "sender" }),
    )
    .await;
    let rules = svc.get().unwrap().category_rules(account).unwrap();
    assert_eq!(rules.for_sender("bills@example.com"), Some(Category::Promotion));
    assert_eq!(rules.sort_category_for_sender("bills@example.com"), Some("promotions"));
    for thread_id in [three, four] {
        let thread = svc.get().unwrap().thread(thread_id).unwrap().0;
        assert_eq!(thread.category, Some(Category::Promotion));
        let sorted = thread.sorted_as.expect("filed by sender rule");
        assert_eq!((sorted.category.as_str(), sorted.by), ("promotions", SortedBy::Person));
    }

    // A sender named, in a conversation a colleague answered last: the rule
    // is for the sender, and nothing is said about the colleague.
    let (five, theirs) =
        seed_thread(&svc, account, inbox, 5, "list@noise.example", now - DAY, Category::Other);
    seed_message(
        &svc,
        five,
        account,
        inbox,
        6,
        "ana@acme.com",
        now,
        Some(Category::Other),
        MessageFlags::default(),
    );
    call(
        &svc,
        "file_threads",
        json!({
            "threads": [five], "category": "promotions", "scope": "sender",
            "senders": ["List@noise.example"],
        }),
    )
    .await;
    let rules = svc.get().unwrap().category_rules(account).unwrap();
    assert_eq!(rules.for_sender("list@noise.example"), Some(Category::Promotion));
    assert_eq!(rules.for_sender("ana@acme.com"), None);
    let filed = svc.get().unwrap().mail_message(theirs).unwrap();
    assert_eq!(filed.category, Some(Category::Promotion));
}

#[tokio::test]
async fn tidy_archives_trashes_keeps_newest_and_leaves_guards_alone() {
    let (svc, _dir) = service();
    let clock = Arc::new(support::clock::FakeClock::at(Timestamp::now()));
    svc.set_clock(clock.clone());
    let now = svc.now();
    let account = seed_account(&svc, "me@example.com");
    let inbox = seed_mailbox(&svc, account, "INBOX", MailboxRole::Inbox);
    let sent = seed_mailbox(&svc, account, "Sent", MailboxRole::Sent);
    let _trash = seed_mailbox(&svc, account, "Trash", MailboxRole::Trash);
    let archive = seed_mailbox(&svc, account, "Archive", MailboxRole::Archive);

    let promotions = category_with(&svc, "promotions", |c| {
        c.settings.archive_after_days = Some(30);
        c.settings.trash_after_days = Some(60);
    });
    let archive_old = seed_thread(
        &svc,
        account,
        inbox,
        1,
        "shop@example.com",
        now - DAY * 40,
        Category::Promotion,
    )
    .0;
    let trash_old = seed_thread(
        &svc,
        account,
        inbox,
        2,
        "shop@example.com",
        now - DAY * 70,
        Category::Promotion,
    )
    .0;
    // Long since archived: a Trash run takes it from the archive.
    let archived_old = seed_thread(
        &svc,
        account,
        archive,
        1,
        "shop@example.com",
        now - DAY * 80,
        Category::Promotion,
    )
    .0;
    for thread in [archive_old, trash_old, archived_old] {
        let (_, messages) = svc.get().unwrap().thread(thread).unwrap();
        svc.get()
            .unwrap()
            .sort_mail_message_by(
                messages[0].id,
                Category::Promotion,
                "promotions",
                SortedBy::Model,
                None,
            )
            .unwrap();
    }

    // Protected threads matching the same setting.
    let starred = seed_thread(
        &svc,
        account,
        inbox,
        3,
        "star@example.com",
        now - DAY * 40,
        Category::Promotion,
    )
    .0;
    svc.get().unwrap().apply_thread_ops(&[starred], OpKind::Star, Origin::Person).unwrap();
    let wrote = ThreadId::new();
    seed_message(
        &svc,
        wrote,
        account,
        inbox,
        4,
        "someone@example.com",
        now - DAY * 40,
        Some(Category::Promotion),
        MessageFlags::default(),
    );
    seed_message(
        &svc,
        wrote,
        account,
        sent,
        1,
        "me@example.com",
        now - DAY * 39,
        Some(Category::Promotion),
        MessageFlags::default(),
    );
    let followed = seed_thread(
        &svc,
        account,
        inbox,
        5,
        "follow@example.com",
        now - DAY * 40,
        Category::Promotion,
    );
    let follow_msg = followed.1;
    svc.get()
        .unwrap()
        .set_thread_follow_up(
            followed.0,
            FollowUpMark { message: follow_msg, message_count: 1, at: now },
            Some(FollowUp { kind: FollowUpKind::Reply, message: follow_msg, since: now }),
        )
        .unwrap();
    let snoozed = seed_thread(
        &svc,
        account,
        inbox,
        6,
        "snoozed@example.com",
        now - DAY * 40,
        Category::Promotion,
    )
    .0;
    svc.get()
        .unwrap()
        .apply_thread_ops(&[snoozed], OpKind::Snooze { until: now + DAY }, Origin::Person)
        .unwrap();
    for thread in [starred, wrote, followed.0, snoozed] {
        let (_, messages) = svc.get().unwrap().thread(thread).unwrap();
        let newest = messages.iter().max_by_key(|m| m.date).unwrap();
        if newest.category_source != CategorySource::Person {
            svc.get()
                .unwrap()
                .sort_mail_message_by(
                    newest.id,
                    Category::Promotion,
                    "promotions",
                    SortedBy::Model,
                    None,
                )
                .unwrap();
        }
    }

    // Keep newest 1 from each sender in letters.
    category_with(&svc, "newsletters", |c| c.settings.keep_newest = Some(1));
    let mut letters = Vec::new();
    for uid in 10..13u32 {
        let (thread, msg) = seed_thread(
            &svc,
            account,
            inbox,
            uid,
            "letter@example.com",
            now - DAY * (14 - i32::try_from(uid).unwrap()),
            Category::Newsletter,
        );
        svc.get()
            .unwrap()
            .sort_mail_message_by(msg, Category::Newsletter, "newsletters", SortedBy::Model, None)
            .unwrap();
        letters.push(thread);
    }

    let preview = call(&svc, "preview_category", json!({ "category": promotions })).await;
    assert_eq!(preview["archive"], 1, "{preview}");
    assert_eq!(preview["trash"], 2, "{preview}");
    let letters_preview = call(
        &svc,
        "preview_category",
        json!({ "category": sorted_category(&svc).by_id("newsletters").unwrap() }),
    )
    .await;
    assert_eq!(letters_preview["keepNewest"], 2, "{letters_preview}");

    tidy_tick(&svc).await;

    let listed: Vec<ThreadId> = svc
        .get()
        .unwrap()
        .list_threads(inbox, &ThreadFilter::default(), None, 100)
        .unwrap()
        .threads
        .iter()
        .map(|t| t.id)
        .collect();
    assert!(!listed.contains(&archive_old), "old promotional thread archived");
    assert!(!listed.contains(&trash_old), "older promotional thread trashed");
    assert!(listed.contains(&starred), "starred left alone");
    assert!(listed.contains(&wrote), "written-in left alone");
    assert!(listed.contains(&followed.0), "follow-up left alone");
    assert!(listed.contains(&snoozed), "snoozed left alone");
    assert!(listed.contains(&letters[2]), "newest letter kept");
    assert!(
        !listed.contains(&letters[0]) && !listed.contains(&letters[1]),
        "older letters archived"
    );

    let runs = call(&svc, "tidy_runs", json!({})).await;
    let runs = runs.as_array().unwrap();
    assert!(!runs.is_empty());
    assert!(
        runs.iter().any(|r| r["categoryName"] == "Promotions"
            && r["action"] == "archive"
            && r["count"] == 1)
    );
    assert!(
        runs.iter().any(|r| r["categoryName"] == "Promotions"
            && r["action"] == "trash"
            && r["count"] == 2)
    );
    assert!(runs.iter().any(|r| r["categoryName"] == "Newsletters"
        && r["action"] == "archive"
        && r["count"] == 2));

    // Undo the archive run: the thread is back in the Inbox.
    let archive_run = runs
        .iter()
        .find(|r| r["categoryName"] == "Promotions" && r["action"] == "archive")
        .unwrap();
    call(&svc, "undo_tidy", json!({ "run": archive_run["id"] })).await;
    let after: Vec<ThreadId> = svc
        .get()
        .unwrap()
        .list_threads(inbox, &ThreadFilter::default(), None, 100)
        .unwrap()
        .threads
        .iter()
        .map(|t| t.id)
        .collect();
    assert!(after.contains(&archive_old), "undo puts the archived thread back");
    let undo_run = call(&svc, "undo_tidy", json!({ "run": archive_run["id"] })).await;
    assert!(undo_run.is_null());
    let runs = call(&svc, "tidy_runs", json!({})).await;
    assert!(
        runs.as_array()
            .unwrap()
            .iter()
            .any(|r| r["id"] == archive_run["id"] && r["undone"] == true)
    );

    // An hour on, the next pass leaves what was undone where it is.
    clock.set(now + SignedDuration::from_hours(2));
    tidy_tick(&svc).await;
    let later: Vec<ThreadId> = svc
        .get()
        .unwrap()
        .list_threads(inbox, &ThreadFilter::default(), None, 100)
        .unwrap()
        .threads
        .iter()
        .map(|t| t.id)
        .collect();
    assert!(later.contains(&archive_old), "an undone run's threads stay put");

    // The Trash run knows which of its threads were not in the Inbox, and
    // its Undo archives those again rather than leaving them in it.
    let trash_run = runs
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["categoryName"] == "Promotions" && r["action"] == "trash")
        .unwrap()
        .clone();
    let recorded = svc.get().unwrap().tidy_run(trash_run["id"].as_str().unwrap()).unwrap().unwrap();
    assert_eq!(recorded.outside_inbox, vec![archived_old]);
    call(&svc, "undo_tidy", json!({ "run": trash_run["id"] })).await;
    let ops = svc.get().unwrap().ops_for_thread(archived_old, 10).unwrap();
    assert!(
        ops.iter().any(|op| op.kind == OpKind::Archive && op.origin == Origin::Person),
        "archived again: {ops:?}"
    );
    let ops = svc.get().unwrap().ops_for_thread(trash_old, 10).unwrap();
    assert!(
        !ops.iter().any(|op| op.kind == OpKind::Archive && op.origin == Origin::Person),
        "one that was in the Inbox stays there: {ops:?}"
    );
}

#[tokio::test]
async fn tidy_respects_the_cap_and_preview_counts_past_it() {
    let (svc, _dir) = service();
    let clock = Arc::new(support::clock::FakeClock::at(Timestamp::now()));
    svc.set_clock(clock.clone());
    let now = svc.now();
    let account = seed_account(&svc, "me@example.com");
    let inbox = seed_mailbox(&svc, account, "INBOX", MailboxRole::Inbox);
    let promotions = category_with(&svc, "promotions", |c| c.settings.archive_after_days = Some(7));

    let n = 510u32;
    let old = now - DAY * 10;
    let mut batch = Vec::with_capacity(n as usize);
    let mut ids = Vec::with_capacity(n as usize);
    for i in 0..n {
        let thread = ThreadId::new();
        let id = MailMessageId::new();
        ids.push(id);
        batch.push(IngestMessage {
            message: Message {
                id,
                account_id: account,
                thread_id: thread,
                message_id_header: format!("<cap-{i}@example.com>"),
                date: old,
                from: Address::bare(format!("sender{i}@example.com")),
                to: Vec::new(),
                cc: Vec::new(),
                bcc: Vec::new(),
                reply_to: Vec::new(),
                subject: "sale".into(),
                snippet: String::new(),
                flags: MessageFlags::default(),
                labels: Vec::new(),
                has_attachments: false,
                size: 128,
                category: Some(Category::Promotion),
                category_source: CategorySource::Model,
                pack: PackRef {
                    account: account.to_string(),
                    pack: PackId::new(),
                    offset: 0,
                    len: 0,
                },
                gmail: None,
                invite: None,
                unsubscribe: None,
                authenticated: None,
            },
            mailbox: inbox,
            uid: i + 1,
        });
    }
    svc.get().unwrap().ingest_mail(account, batch).unwrap();
    for id in ids {
        svc.get()
            .unwrap()
            .sort_mail_message_by(id, Category::Promotion, "promotions", SortedBy::Model, None)
            .unwrap();
    }
    let _ = promotions;
    let preview = call(
        &svc,
        "preview_category",
        json!({ "category": sorted_category(&svc).by_id("promotions").unwrap() }),
    )
    .await;
    assert_eq!(preview["archive"], 510, "the preview counts everything that matches: {preview}");
    assert_eq!(preview["spread"], true, "and says it takes more than one pass: {preview}");
    tidy_tick(&svc).await;
    let runs = call(&svc, "tidy_runs", json!({})).await;
    let archived: u64 = runs
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["action"] == "archive")
        .map(|r| r["count"].as_u64().unwrap())
        .sum();
    assert_eq!(archived, 500, "the pass stops at its cap");
}

#[tokio::test]
async fn tidy_archives_cancelled_expired_and_answered_invites() {
    let (svc, _dir) = service();
    let clock = Arc::new(support::clock::FakeClock::at(Timestamp::now()));
    svc.set_clock(clock.clone());
    let now = svc.now();
    let account = seed_account(&svc, "me@example.com");
    let inbox = seed_mailbox(&svc, account, "INBOX", MailboxRole::Inbox);
    let thread =
        |uid: u32, start: Timestamp, method: InviteMethod, response: Option<AttendeeResponse>| {
            let (thread, msg) = seed_thread(
                &svc,
                account,
                inbox,
                uid,
                "organiser@example.com",
                start,
                Category::Notification,
            );
            svc.get()
                .unwrap()
                .set_thread_invite(
                    thread,
                    Some(ThreadInvite {
                        message: msg,
                        method,
                        start,
                        end: start + DAY,
                        all_day: false,
                        my_response: response,
                    }),
                )
                .unwrap();
            thread
        };
    let cancelled = thread(1, now + DAY, InviteMethod::Cancel, None);
    let past = thread(2, now - DAY * 3, InviteMethod::Request, Some(AttendeeResponse::NeedsAction));
    let answered = thread(3, now + DAY, InviteMethod::Request, Some(AttendeeResponse::Accepted));
    let waiting = thread(4, now + DAY, InviteMethod::Request, Some(AttendeeResponse::NeedsAction));

    tidy_tick(&svc).await;
    let listed: Vec<ThreadId> = svc
        .get()
        .unwrap()
        .list_threads(inbox, &ThreadFilter::default(), None, 100)
        .unwrap()
        .threads
        .iter()
        .map(|t| t.id)
        .collect();
    assert!(!listed.contains(&cancelled), "a cancelled invite is archived");
    assert!(!listed.contains(&past), "an invite ended over a day ago is archived");
    assert!(!listed.contains(&answered), "an answered invite is archived");
    assert!(listed.contains(&waiting), "a waiting future invite stays");
    let runs = call(&svc, "tidy_runs", json!({})).await;
    assert!(
        runs.as_array()
            .unwrap()
            .iter()
            .any(|r| r["category"].is_null() && r["action"] == "archive" && r["count"] == 3)
    );
}
