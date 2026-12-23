//! Phase 8's service checks for `mail_home`: its counts, the suggestions it
//! offers (and the cap of four), dismissing one, and "worth a look".

#[allow(dead_code)]
mod support;

use std::sync::Arc;

use jatayu_core::account::{Account, Provider};
use jatayu_core::id::{AccountId, MailMessageId, MailboxId, PackId, ThreadId};
use jatayu_core::mail::screener::{WaitReason, WaitingSender};
use jatayu_core::mail::{
    Address, Category, CategorySource, InviteMethod, ListUnsubscribe, Mailbox, MailboxRole,
    Message, MessageFlags, OpKind, Origin, ThreadInvite, TidyAction, TidyRun,
};
use jatayu_core::packstore::PackRef;
use jatayu_core::store::mail::IngestMessage;
use jatayu_service::Service;
use jatayu_service::ctx::Ctx;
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
    svc.get().unwrap().save_account(&account).unwrap();
    account.id
}

fn seed_mailbox(svc: &Arc<Service>, account: AccountId) -> MailboxId {
    let mailbox = Mailbox::new(account, "INBOX", MailboxRole::Inbox);
    svc.get().unwrap().save_mailbox(&mailbox).unwrap();
    mailbox.id
}

#[allow(clippy::too_many_arguments)]
fn seed_message(
    svc: &Arc<Service>,
    account: AccountId,
    inbox: MailboxId,
    uid: u32,
    from: &str,
    name: &str,
    subject: &str,
    date: Timestamp,
    category: Option<Category>,
    unsubscribe: Option<ListUnsubscribe>,
) -> (ThreadId, MailMessageId) {
    let thread = ThreadId::new();
    let id = MailMessageId::new();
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
        subject: subject.into(),
        snippet: "hello".into(),
        flags: MessageFlags::default(),
        labels: Vec::new(),
        has_attachments: false,
        size: 128,
        category,
        category_source: CategorySource::Rules,
        pack: PackRef { account: account.to_string(), pack: PackId::new(), offset: 0, len: 0 },
        gmail: None,
        invite: None,
        unsubscribe,
        authenticated: None,
    };
    svc.get()
        .unwrap()
        .ingest_mail(account, vec![IngestMessage { message, mailbox: inbox, uid }])
        .unwrap();
    (thread, id)
}

fn kind_type(rec: &Value) -> &str {
    rec["kind"]["type"].as_str().unwrap_or("")
}

#[tokio::test]
async fn mail_home_counts_suggestions_and_dismissals() {
    let (svc, _dir) = service();
    let now = Timestamp::now();
    let clock = Arc::new(support::clock::FakeClock::at(now));
    svc.set_clock(clock);
    let account = seed_account(&svc, "me@example.com");
    let inbox = seed_mailbox(&svc, account);

    // Twenty old promotions in the Inbox: ArchiveOld.
    for i in 0..20u32 {
        seed_message(
            &svc,
            account,
            inbox,
            1 + i,
            "shop@offers.example",
            "Offers",
            &format!("Promotion {i}"),
            now - SignedDuration::from_hours(24 * 10),
            Some(Category::Promotion),
            None,
        );
    }

    // Six recent unopened newsletters from one list, with a way out:
    // Unsubscribe.
    let list = ListUnsubscribe {
        links: vec!["https://news.example/unsubscribe".into()],
        one_click: false,
        asked_at: None,
    };
    for i in 1..=6i32 {
        seed_message(
            &svc,
            account,
            inbox,
            30 + i as u32,
            "news@letter.example",
            "The Letter",
            &format!("Issue {i}"),
            now - DAY * i,
            Some(Category::Newsletter),
            Some(list.clone()),
        );
    }

    // Four threads filed under Newsletters and archived by hand: the
    // "you archived these by hand" suggestion.
    for i in 0..4u32 {
        let (thread, message) = seed_message(
            &svc,
            account,
            inbox,
            50 + i,
            "bulk@shop.example",
            "Shop",
            &format!("Bulk {i}"),
            now - DAY * 5,
            Some(Category::Newsletter),
            None,
        );
        let vault = svc.get().unwrap();
        vault.sort_mail_message(message, Category::Newsletter, "newsletters").unwrap();
        vault.apply_thread_ops(&[thread], OpKind::Archive, Origin::Person).unwrap();
    }

    // One old sign-in code in the Inbox: ClearCodes.
    let (codes_thread, codes_message) = seed_message(
        &svc,
        account,
        inbox,
        60,
        "login@service.example",
        "Service",
        "Your sign-in code",
        now - DAY * 2,
        Some(Category::Notification),
        None,
    );
    svc.get().unwrap().sort_mail_message(codes_message, Category::Notification, "codes").unwrap();

    // One past invitation still in the Inbox: ArchiveInvites.
    let (past_invite, past_message) = seed_message(
        &svc,
        account,
        inbox,
        61,
        "host@example.com",
        "Host",
        "Last week's meeting",
        now - DAY * 3,
        None,
        None,
    );
    svc.get()
        .unwrap()
        .set_thread_invite(
            past_invite,
            Some(ThreadInvite {
                message: past_message,
                method: InviteMethod::Request,
                start: now - DAY * 4,
                end: now - DAY * 2,
                all_day: false,
                my_response: None,
            }),
        )
        .unwrap();

    // One invitation still waiting for an answer: counted, not suggested for
    // archiving.
    let (waiting_invite, waiting_message) = seed_message(
        &svc,
        account,
        inbox,
        62,
        "host@example.com",
        "Host",
        "Tomorrow's meeting",
        now,
        None,
        None,
    );
    svc.get()
        .unwrap()
        .set_thread_invite(
            waiting_invite,
            Some(ThreadInvite {
                message: waiting_message,
                method: InviteMethod::Request,
                start: now + DAY,
                end: now + DAY * 2,
                all_day: false,
                my_response: None,
            }),
        )
        .unwrap();

    // One unread recent Important thread: worth a look.
    let (important, _) = seed_message(
        &svc,
        account,
        inbox,
        63,
        "ada@friend.example",
        "Ada",
        "Can you look at this?",
        now - SignedDuration::from_hours(3),
        Some(Category::Important),
        None,
    );

    // One sender waiting in the Screener, and the Screener off.
    svc.get()
        .unwrap()
        .update_screener(|screener| {
            screener.waiting.push(WaitingSender {
                account,
                email: "stranger@example.com".into(),
                name: Some("Stranger".into()),
                reason: WaitReason::New,
                since: now,
                let_through: false,
            });
        })
        .unwrap();

    // One tidy run today, for the Tidied line.
    let run =
        TidyRun::new(now, account, Some("people".into()), TidyAction::Archive, vec![important]);
    svc.get().unwrap().save_tidy_run(&run).unwrap();
    let _ = codes_thread;

    let home = call(&svc, "mail_home", json!({})).await;
    let counts = &home["counts"];
    assert_eq!(counts["replies"], 0, "no model can ask about replies here");
    assert_eq!(counts["nudges"], 0);
    assert_eq!(counts["invites"], 1);
    assert_eq!(counts["screener"], 1);
    assert_eq!(
        counts["inboxThreads"], 30,
        "twenty promotions, six newsletters, a code, two invites and one important"
    );
    assert_eq!(counts["inboxUnread"], 30);
    assert_eq!(home["days"].as_array().unwrap().len(), 14);
    assert_eq!(home["tidied"]["today"], 1);
    assert_eq!(home["tidied"]["lastRun"], json!(run.id));
    assert_eq!(home["worthALook"].as_array().unwrap().len(), 1);
    assert_eq!(home["worthALook"][0]["subject"], "Can you look at this?");
    assert_eq!(home["worthALook"][0]["from"]["email"], "ada@friend.example");

    let recs = home["recommendations"].as_array().unwrap();
    assert_eq!(recs.len(), 4, "at most four at once");
    assert_eq!(
        recs.iter().map(kind_type).collect::<Vec<_>>(),
        ["archiveOld", "archiveAutomatically", "unsubscribe", "clearCodes"]
    );
    assert_eq!(recs[0]["kind"]["category"], "promotions");
    assert_eq!(recs[0]["kind"]["count"], 20);
    assert_eq!(recs[1]["kind"]["category"], "newsletters");
    assert_eq!(recs[1]["kind"]["byHand"], 4);
    assert_eq!(recs[2]["kind"]["email"], "news@letter.example");
    assert_eq!(recs[2]["kind"]["unopened"], 6);
    assert_eq!(recs[3]["kind"]["category"], "codes");
    assert_eq!(recs[3]["kind"]["count"], 1);

    for rec in recs {
        let id = rec["id"].as_str().unwrap().to_string();
        call(&svc, "dismiss_mail_recommendation", json!({ "id": id })).await;
    }
    let next = call(&svc, "mail_home", json!({})).await;
    let recs = next["recommendations"].as_array().unwrap();
    assert_eq!(
        recs.iter().map(kind_type).collect::<Vec<_>>(),
        ["archiveInvites", "turnOnScreener"],
        "dismissed suggestions give way to the next ones"
    );
    assert_eq!(recs[0]["kind"]["count"], 1);

    for rec in recs {
        let id = rec["id"].as_str().unwrap().to_string();
        call(&svc, "dismiss_mail_recommendation", json!({ "id": id })).await;
    }
    let empty = call(&svc, "mail_home", json!({})).await;
    assert_eq!(empty["recommendations"].as_array().unwrap().len(), 0);
}

/// The noisy senders' addresses, noisiest first.
async fn noisy(svc: &Arc<Service>) -> Vec<String> {
    let home = call(svc, "mail_home", json!({})).await;
    home["noisy"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["email"].as_str().unwrap().to_string())
        .collect()
}

#[tokio::test]
async fn a_noisy_sender_acted_on_makes_way_for_the_next() {
    let (svc, _dir) = service();
    let now = Timestamp::now();
    let clock = Arc::new(support::clock::FakeClock::at(now));
    svc.set_clock(clock);
    let account = seed_account(&svc, "me@example.com");
    let inbox = seed_mailbox(&svc, account);
    let vault = svc.get().unwrap();
    let mut uid = 0;
    let mut sends = |from: &str, many: i32, asked_at: Option<Timestamp>| -> Vec<ThreadId> {
        (1..=many)
            .map(|i| {
                uid += 1;
                let header = ListUnsubscribe {
                    links: vec!["https://list.example/u".into()],
                    one_click: false,
                    asked_at,
                };
                let at = now - SignedDuration::from_hours(i64::from(i));
                let bulk = Some(Category::Promotion);
                seed_message(&svc, account, inbox, uid, from, "", "Sale", at, bulk, Some(header)).0
            })
            .collect()
    };
    let archived = sends("a@shop.example", 9, None);
    sends("b@shop.example", 8, None);
    sends("c@shop.example", 7, None);
    sends("d@shop.example", 6, Some(now));
    // Asked to stop last week, and writing all the same.
    sends("e@shop.example", 5, Some(now - DAY * 8));
    let kept = sends("f@shop.example", 4, None);

    let home = call(&svc, "mail_home", json!({})).await;
    assert_eq!(
        noisy(&svc).await,
        ["a@shop.example", "b@shop.example", "c@shop.example", "e@shop.example", "f@shop.example"],
        "d was just asked to stop, so it is given the time to"
    );
    assert_eq!(home["noisy"][3]["ignoredUnsubscribe"], true);
    assert_eq!(home["noisy"][0].get("ignoredUnsubscribe"), None);
    assert_eq!(home["noisy"][4]["threads"].as_array().unwrap().len(), kept.len());

    // Archived, though the server has yet to move any of it.
    vault.apply_thread_ops(&archived, OpKind::Archive, Origin::Person).unwrap();
    call(&svc, "block_senders", json!({ "addresses": ["b@shop.example"] })).await;
    let id = format!("noisy:{account}:c@shop.example");
    call(&svc, "dismiss_mail_recommendation", json!({ "id": id })).await;
    assert_eq!(noisy(&svc).await, ["e@shop.example", "f@shop.example"]);

    // Put away is not for good: what comes after counts again.
    vault
        .update_mail_home(|state| {
            state.dismissed.clear();
            state.dismiss(&id, now - SignedDuration::from_mins(150));
        })
        .unwrap();
    let home = call(&svc, "mail_home", json!({})).await;
    let again = home["noisy"].as_array().unwrap();
    assert_eq!(again.last().unwrap()["email"], "c@shop.example");
    assert_eq!(again.last().unwrap()["count"], 2, "only the two since");
}
