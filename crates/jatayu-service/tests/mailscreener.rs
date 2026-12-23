//! Phase 5's service checks for the Screener: its commands, releasing held
//! mail on a decision, blocking, and a held thread let through after sorting.

#[allow(dead_code)]
mod support;

use std::sync::Arc;

use jatayu_core::account::{Account, Provider};
use jatayu_core::id::{AccountId, MailMessageId, MailboxId, PackId, ThreadId};
use jatayu_core::mail::screener::{Verdict, WaitReason};
use jatayu_core::mail::{
    Address, Category, CategorySource, Mailbox, MailboxRole, Message, MessageFlags, SortedBy,
};
use jatayu_core::packstore::PackRef;
use jatayu_core::store::mail::IngestMessage;
use jatayu_service::Service;
use jatayu_service::ctx::Ctx;
use jatayu_service::error::codes;
use jatayu_service::mail::screener::{hold_thread, release_after_filing};
use jiff::{SignedDuration, Timestamp};
use serde_json::{Value, json};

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

fn seed_message(
    svc: &Arc<Service>,
    account: AccountId,
    mailbox: MailboxId,
    uid: u32,
    from: &str,
    name: &str,
    now: Timestamp,
) -> (ThreadId, MailMessageId, Message) {
    let thread = ThreadId::new();
    let message = Message {
        id: MailMessageId::new(),
        account_id: account,
        thread_id: thread,
        message_id_header: format!("<{}@example.com>", uid),
        date: now - SignedDuration::from_mins(5),
        from: Address::new(name, from),
        to: vec![Address::bare("me@example.com")],
        cc: Vec::new(),
        bcc: Vec::new(),
        reply_to: Vec::new(),
        subject: "Hello from a new sender".into(),
        snippet: "hi".into(),
        flags: MessageFlags::default(),
        labels: Vec::new(),
        has_attachments: false,
        size: 128,
        category: None,
        category_source: CategorySource::Rules,
        pack: PackRef { account: account.to_string(), pack: PackId::new(), offset: 0, len: 0 },
        gmail: None,
        invite: None,
        unsubscribe: None,
        authenticated: None,
    };
    svc.get()
        .unwrap()
        .ingest_mail(account, vec![IngestMessage { message: message.clone(), mailbox, uid }])
        .unwrap();
    (thread, message.id, message)
}

#[tokio::test]
async fn screener_settings_and_waiting_view_round_trip() {
    let (svc, _dir) = service();
    let account = seed_account(&svc, "me@example.com");
    let inbox = seed_mailbox(&svc, account);
    let now = Timestamp::now();

    let view = call(&svc, "screener", json!({})).await;
    assert_eq!(view["on"], false);
    assert_eq!(view["letUrgentThrough"], true);
    assert_eq!(view["waiting"].as_array().unwrap().len(), 0);
    assert_eq!(call(&svc, "screener_count", json!({})).await, json!(0));

    call(
        &svc,
        "set_screener",
        json!({
            "on": true,
            "letUrgentThrough": false,
            "publicDomainsAdded": ["Example.ORG"],
            "publicDomainsRemoved": ["gmail.com"],
        }),
    )
    .await;
    let screener = svc.get().unwrap().screener().unwrap();
    assert!(screener.on);
    assert!(!screener.let_urgent_through);
    assert_eq!(screener.public_domains_added, vec!["example.org".to_string()]);
    assert_eq!(screener.public_domains_removed, vec!["gmail.com".to_string()]);
    assert!(screener.since.is_some(), "switching on records when");

    let (thread, _, _) = seed_message(&svc, account, inbox, 1, "hello@acme.com", "Acme", now);
    hold_thread(&svc.get().unwrap(), account, inbox, thread, "hello@acme.com", Some("Acme"), now)
        .unwrap();
    let view = call(&svc, "screener", json!({})).await;
    assert_eq!(view["waiting"].as_array().unwrap().len(), 1);
    let waiting = &view["waiting"][0];
    assert_eq!(waiting["email"], "hello@acme.com");
    assert_eq!(waiting["name"], "Acme");
    assert_eq!(waiting["organisation"], "acme.com");
    assert_eq!(waiting["reason"], "new");
    assert_eq!(waiting["letThrough"], false);
    assert_eq!(waiting["count"], 1);
    assert_eq!(waiting["threads"][0]["id"], thread.to_string());
    assert_eq!(waiting["threads"][0]["subject"], "Hello from a new sender");
    assert_eq!(call(&svc, "screener_count", json!({})).await, json!(1));

    // Turning the settings off and on again resets `since`.
    call(&svc, "set_screener", json!({ "on": false })).await;
    let off = svc.get().unwrap().screener().unwrap();
    assert!(!off.on);
    call(&svc, "set_screener", json!({ "on": true })).await;
    assert!(svc.get().unwrap().screener().unwrap().since.unwrap() >= off.since.unwrap());
}

#[tokio::test]
async fn allow_releases_every_held_thread_and_files_the_sender_when_a_category_is_given() {
    let (svc, _dir) = service();
    let account = seed_account(&svc, "me@example.com");
    let inbox = seed_mailbox(&svc, account);
    let now = Timestamp::now();
    // The sender has two held threads.
    let (one, _, _) = seed_message(&svc, account, inbox, 1, "new@stranger.example", "New", now);
    let (two, _, _) = seed_message(&svc, account, inbox, 2, "new@stranger.example", "New", now);
    for thread in [one, two] {
        hold_thread(
            &svc.get().unwrap(),
            account,
            inbox,
            thread,
            "new@stranger.example",
            Some("New"),
            now,
        )
        .unwrap();
    }
    assert_eq!(svc.get().unwrap().screener_held(Some(account)).unwrap().len(), 2);
    assert!(
        svc.get()
            .unwrap()
            .list_threads(inbox, &Default::default(), None, 10)
            .unwrap()
            .threads
            .is_empty()
    );

    call(
        &svc,
        "screen_sender",
        json!({
            "account": account,
            "email": "new@stranger.example",
            "verdict": "allow",
            "category": "notifications",
        }),
    )
    .await;
    let vault = svc.get().unwrap();
    assert!(vault.screener_held(Some(account)).unwrap().is_empty(), "every held thread released");
    assert_eq!(
        vault.list_threads(inbox, &Default::default(), None, 10).unwrap().threads.len(),
        2,
        "back in the Inbox"
    );
    let screener = vault.screener().unwrap();
    assert!(screener.waiting.is_empty(), "waiting entry removed");
    assert!(matches!(&screener.decisions[0].verdict, Verdict::Allow { .. }));
    assert!(
        vault
            .category_rules(account)
            .unwrap()
            .rules
            .iter()
            .any(|r| r.sort_category.as_deref() == Some("notifications")),
        "allow with a category files the sender's future mail"
    );
}

#[tokio::test]
async fn block_trashes_held_threads_and_allow_organisation_refuses_a_public_domain() {
    let (svc, _dir) = service();
    let account = seed_account(&svc, "me@example.com");
    let inbox = seed_mailbox(&svc, account);
    let now = Timestamp::now();
    let (thread, _, _) = seed_message(&svc, account, inbox, 1, "bad@spam.example", "Bad", now);
    hold_thread(&svc.get().unwrap(), account, inbox, thread, "bad@spam.example", None, now)
        .unwrap();

    let err = svc
        .call(
            Ctx::local(),
            "screen_sender",
            json!({
                "account": account,
                "email": "friend@gmail.com",
                "verdict": "allowOrganisation",
            }),
        )
        .await
        .expect_err("a public domain has no organisation");
    assert_eq!(err.code, codes::INVALID);

    call(
        &svc,
        "screen_sender",
        json!({ "account": account, "email": "bad@spam.example", "verdict": "block" }),
    )
    .await;
    let vault = svc.get().unwrap();
    assert!(vault.screener_held(Some(account)).unwrap().is_empty());
    assert!(
        vault.list_threads(inbox, &Default::default(), None, 10).unwrap().threads.is_empty(),
        "trashed out of the Inbox"
    );
    let ops = vault.ops_for_thread(thread, 10).unwrap();
    assert!(
        ops.iter().any(|op| matches!(&op.kind, jatayu_core::mail::OpKind::Trash)),
        "Trash queued"
    );
    let screener = vault.screener().unwrap();
    assert!(screener.waiting.is_empty());
    assert!(matches!(&screener.decisions.last().unwrap().verdict, Verdict::Block));
}

#[tokio::test]
async fn undoing_a_block_puts_held_mail_back_in_the_screener_and_leaves_an_older_block() {
    let (svc, _dir) = service();
    let account = seed_account(&svc, "me@example.com");
    let inbox = seed_mailbox(&svc, account);
    let now = Timestamp::now();
    let vault = svc.get().unwrap();
    let (held, _, _) = seed_message(&svc, account, inbox, 1, "new@deals.top", "New", now);
    hold_thread(&vault, account, inbox, held, "new@deals.top", Some("New"), now).unwrap();
    let before = call(&svc, "screener", json!({})).await;
    assert_eq!(before["waiting"][0]["count"], 1, "{before}");

    // By the domain, and undone within the window: as though never pressed.
    let block = json!({ "domains": ["deals.top"], "undoSeconds": 30 });
    let ops = call(&svc, "block_senders", block).await;
    assert_eq!(ops.as_array().unwrap().len(), 1, "{ops}");
    assert_eq!(call(&svc, "screener", json!({})).await["waiting"], json!([]));
    assert_eq!(call(&svc, "screener_count", json!({})).await, 0);
    let ids = json!({ "ops": [ops[0]["id"]] });
    call(&svc, "unblock_senders", json!({ "domains": ["deals.top"], "undo": true })).await;
    assert_eq!(call(&svc, "undo_moves", ids).await["undone"], json!([held]));
    assert_eq!(call(&svc, "screener", json!({})).await, before);
    assert!(vault.is_screener_held(held).unwrap());
    let listed = call(&svc, "list_threads", json!({ "mailbox": inbox })).await;
    assert_eq!(listed["threads"], json!([]), "held, not let into the Inbox");

    // Let go by the Screener while its move waits, it does not come back.
    call(&svc, "trash", json!({ "threads": [held], "undoSeconds": 30 })).await;
    assert!(vault.release_screener_thread(held).unwrap());
    let listed = call(&svc, "list_threads", json!({ "mailbox": inbox })).await;
    assert_eq!(listed["threads"], json!([]));

    // Marked as spam before, blocked now: undone, spam they stay.
    let who = json!({ "addresses": ["bad@spam.example"], "spam": true });
    call(&svc, "block_senders", who).await;
    call(&svc, "block_senders", json!({ "addresses": ["bad@spam.example"] })).await;
    let blocked = call(&svc, "screener", json!({})).await["blocked"].clone();
    assert_eq!((blocked.as_array().unwrap().len(), &blocked[0]["spam"]), (1, &json!(false)));
    let undo = json!({ "addresses": ["bad@spam.example"], "undo": true });
    call(&svc, "unblock_senders", undo).await;
    let blocked = call(&svc, "screener", json!({})).await["blocked"].clone();
    assert_eq!((blocked.as_array().unwrap().len(), &blocked[0]["spam"]), (1, &json!(true)));
}

#[tokio::test]
async fn blocking_several_moves_their_held_mail_and_unblocking_leaves_them_as_they_were() {
    let (svc, _dir) = service();
    let account = seed_account(&svc, "me@example.com");
    let inbox = seed_mailbox(&svc, account);
    let now = Timestamp::now();
    let vault = svc.get().unwrap();
    let (held, _, _) = seed_message(&svc, account, inbox, 1, "win@mail.deals.top", "Win", now);
    hold_thread(&vault, account, inbox, held, "win@mail.deals.top", None, now).unwrap();
    let (other, _, _) = seed_message(&svc, account, inbox, 2, "ana@new.example", "Ana", now);
    hold_thread(&vault, account, inbox, other, "ana@new.example", None, now).unwrap();
    call(
        &svc,
        "screen_sender",
        json!({ "account": account, "email": "bob@acme.com", "verdict": "allow" }),
    )
    .await;

    for refused in [
        json!({ "addresses": ["me@example.com"] }),
        json!({ "domains": ["example.com"] }),
        json!({ "domains": ["gmail.com"] }),
        json!({ "addresses": ["bob@acme.com", "nobody"] }),
    ] {
        let err = svc.call(Ctx::local(), "block_senders", refused.clone()).await;
        assert_eq!(err.expect_err("refused").code, codes::INVALID, "{refused}");
    }
    let view = call(&svc, "screener", json!({})).await;
    assert_eq!(view["blocked"], json!([]), "refused whole");

    let ops = call(
        &svc,
        "block_senders",
        json!({
            "addresses": ["Bob+x@acme.com"], "domains": ["deals.top"], "undoSeconds": 10,
        }),
    )
    .await;
    assert_eq!(ops.as_array().unwrap().len(), 1, "only the blocked sender's held thread: {ops}");
    assert_eq!(ops[0]["target"]["id"], json!(held), "{ops}");
    let view = call(&svc, "screener", json!({})).await;
    let mut blocked: Vec<(&str, &str)> = view["blocked"]
        .as_array()
        .unwrap()
        .iter()
        .map(|b| (b["kind"].as_str().unwrap(), b["value"].as_str().unwrap()))
        .collect();
    blocked.sort_unstable();
    assert_eq!(blocked, [("address", "bob@acme.com"), ("domain", "deals.top")]);
    let waiting: Vec<&str> =
        view["waiting"].as_array().unwrap().iter().map(|w| w["email"].as_str().unwrap()).collect();
    assert_eq!(waiting, ["ana@new.example"], "nobody else's wait is touched");
    assert!(vault.is_screener_held(other).unwrap());

    // Marked as spam instead: the same block, going somewhere else.
    let spam = Mailbox::new(account, "Spam", MailboxRole::Spam);
    vault.save_mailbox(&spam).unwrap();
    let ops =
        call(&svc, "block_senders", json!({ "addresses": ["ana@new.example"], "spam": true }))
            .await;
    assert_eq!(ops[0]["kind"], json!({ "type": "move", "to": spam.id }), "{ops}");
    let view = call(&svc, "screener", json!({})).await;
    assert_eq!(view["blocked"][0]["value"], "ana@new.example", "the latest first");
    assert_eq!(view["blocked"][0]["spam"], true);
    assert_eq!(view["blocked"][1]["spam"], false);
    call(&svc, "unblock_senders", json!({ "addresses": ["ana@new.example"] })).await;

    call(
        &svc,
        "unblock_senders",
        json!({ "addresses": ["bob@acme.com"], "domains": ["deals.top"] }),
    )
    .await;
    assert_eq!(call(&svc, "screener", json!({})).await["blocked"], json!([]));
    let screener = vault.screener().unwrap();
    assert!(
        matches!(
            screener.decided("bob@acme.com", now).map(|d| &d.verdict),
            Some(Verdict::Allow { .. })
        ),
        "allowed before the block, and again after it"
    );
}

#[tokio::test]
async fn keep_records_a_running_keep_and_releases_held_mail() {
    let (svc, _dir) = service();
    let account = seed_account(&svc, "me@example.com");
    let inbox = seed_mailbox(&svc, account);
    let now = Timestamp::now();
    let (thread, _, _) = seed_message(&svc, account, inbox, 1, "quiet@list.example", "Quiet", now);
    hold_thread(&svc.get().unwrap(), account, inbox, thread, "quiet@list.example", None, now)
        .unwrap();
    call(
        &svc,
        "screen_sender",
        json!({ "account": account, "email": "quiet@list.example", "verdict": "keep" }),
    )
    .await;
    let vault = svc.get().unwrap();
    let screener = vault.screener().unwrap();
    let decision = screener.decisions.last().unwrap();
    let Verdict::Keep { until } = &decision.verdict else { panic!("Keep recorded") };
    assert!(*until >= now + SignedDuration::from_hours(24 * 179));
    assert!(screener.waiting.is_empty());
    assert!(
        !vault.is_screener_held(thread).unwrap(),
        "keep releases what was held while they waited: no card is left to list it"
    );

    // The decision makes the next message from that sender pass.
    let account_record = vault.account(account).unwrap();
    let facts = jatayu_service::mail::screener::ScreenerFacts::build(&vault, &screener).unwrap();
    assert_eq!(
        facts.judge("quiet@list.example", &account_record, &screener, false, None, now),
        jatayu_core::mail::Judgement::Pass
    );
    let blocked = jatayu_core::mail::screener::ScreenDecision {
        key: jatayu_core::mail::SenderKey::Address("bad@list.example".into()),
        verdict: Verdict::Block,
        at: now,
        spam: false,
    };
    let mut with_block = screener.clone();
    with_block.decisions.push(blocked);
    let facts = jatayu_service::mail::screener::ScreenerFacts::build(&vault, &with_block).unwrap();
    assert_eq!(
        facts.judge("bad@list.example", &account_record, &with_block, false, None, now),
        jatayu_core::mail::Judgement::Trash
    );
}

#[tokio::test]
async fn a_held_receipt_is_released_once_sorted_into_a_notification_category() {
    let (svc, _dir) = service();
    let account = seed_account(&svc, "me@example.com");
    let inbox = seed_mailbox(&svc, account);
    let now = Timestamp::now();
    let (thread, msg_id, msg) =
        seed_message(&svc, account, inbox, 1, "shop@store.example", "Shop", now);
    hold_thread(&svc.get().unwrap(), account, inbox, thread, "shop@store.example", None, now)
        .unwrap();
    let vault = svc.get().unwrap();
    assert!(vault.is_screener_held(thread).unwrap());

    let sorting = vault.mail_sorting().unwrap();
    assert!(
        !jatayu_service::mail::screener::resolved_screens_new_senders(
            &sorting,
            &msg,
            Some("notifications"),
        ),
        "Notifications does not screen new senders by default"
    );
    vault
        .sort_mail_message_by(
            msg_id,
            Category::Notification,
            "notifications",
            SortedBy::Model,
            None,
        )
        .unwrap();
    let msg = vault.mail_message(msg_id).unwrap();
    let own: std::collections::HashSet<String> = Default::default();
    assert!(release_after_filing(&vault, account, &msg, &own, false, now).unwrap());
    assert!(!vault.is_screener_held(thread).unwrap(), "released");
    assert!(
        vault.screener().unwrap().waiting.is_empty(),
        "waiting entry left with its last thread"
    );
    assert_eq!(
        vault.list_threads(inbox, &Default::default(), None, 10).unwrap().threads.len(),
        1,
        "back in the Inbox"
    );
}

#[tokio::test]
async fn urgent_let_through_releases_the_thread_and_keeps_the_waiting_entry_marked() {
    let (svc, _dir) = service();
    let account = seed_account(&svc, "me@example.com");
    let inbox = seed_mailbox(&svc, account);
    let now = Timestamp::now();
    let (thread, msg_id, _) =
        seed_message(&svc, account, inbox, 1, "urgent@person.example", "P", now);
    hold_thread(
        &svc.get().unwrap(),
        account,
        inbox,
        thread,
        "urgent@person.example",
        Some("P"),
        now,
    )
    .unwrap();
    let vault = svc.get().unwrap();
    vault
        .sort_mail_message_by(msg_id, Category::Priority, "needs-you", SortedBy::Model, None)
        .unwrap();
    let msg = vault.mail_message(msg_id).unwrap();
    let own: std::collections::HashSet<String> = Default::default();
    assert!(release_after_filing(&vault, account, &msg, &own, true, now).unwrap());
    assert!(!vault.is_screener_held(thread).unwrap());
    let screener = vault.screener().unwrap();
    let entry = screener.waiting.iter().find(|w| w.email == "urgent@person.example").unwrap();
    assert!(entry.let_through, "decision still asked");
    assert_eq!(entry.reason, WaitReason::New);
}
