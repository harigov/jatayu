//! `search_mail` and `suggest_addresses`, end to end through the command
//! layer against a real vault, its real (if tiny) search index and its
//! real contact index.

use std::sync::Arc;

use jatayu_core::MailDoc;
use jatayu_core::account::{Account, Provider};
use jatayu_core::id::{AccountId, MailMessageId, PackId, ThreadId};
use jatayu_core::mail::{
    Address, CategorySource, Invite, InviteMethod, Mailbox, MailboxRole, Message, MessageFlags,
};
use jatayu_core::packstore::PackRef;
use jatayu_core::store::mail::IngestMessage;
use jatayu_service::Service;
use jatayu_service::ctx::Ctx;
use jiff::Timestamp;
use serde_json::{Value, json};

#[allow(dead_code)]
mod support;

fn service() -> (Arc<Service>, tempfile::TempDir) {
    support::vault::service(None)
}

async fn call(svc: &Arc<Service>, name: &str, args: Value) -> Value {
    svc.call(Ctx::local(), name, args).await.unwrap_or_else(|e| panic!("{name}: {e}"))
}

fn seed_account(svc: &Arc<Service>) -> AccountId {
    let vault = svc.get().unwrap();
    let account = Account::new(Provider::Custom, "me@example.com");
    let id = account.id;
    vault.save_account(&account).unwrap();
    id
}

/// One thread, one message, one mailbox row -- and the matching [`MailDoc`]
/// indexed and committed, so both `vault.thread` and `search_mail`'s own
/// index lookup find the same thing. Returns the thread id.
fn seed_searchable_thread(
    svc: &Arc<Service>,
    account: AccountId,
    subject: &str,
    body_text: &str,
) -> ThreadId {
    seed_searchable_thread_in(svc, account, subject, body_text, MailboxRole::Inbox)
}

/// [`seed_searchable_thread`], filed in a mailbox of `role` instead.
fn seed_searchable_thread_in(
    svc: &Arc<Service>,
    account: AccountId,
    subject: &str,
    body_text: &str,
    role: MailboxRole,
) -> ThreadId {
    seed_searchable_thread_with(svc, account, subject, body_text, role, None)
}

/// [`seed_searchable_thread_in`], its one message carrying `invite`.
fn seed_searchable_thread_with(
    svc: &Arc<Service>,
    account: AccountId,
    subject: &str,
    body_text: &str,
    role: MailboxRole,
    invite: Option<Invite>,
) -> ThreadId {
    let vault = svc.get().unwrap();
    let mailbox = Mailbox::new(account, role.as_str().to_uppercase(), role);
    vault.save_mailbox(&mailbox).unwrap();

    let thread_id = ThreadId::new();
    let message_id = MailMessageId::new();
    let message = Message {
        id: message_id,
        account_id: account,
        thread_id,
        message_id_header: format!("<{message_id}@example.com>"),
        date: Timestamp::now(),
        from: Address::bare("sender@example.com"),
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
    };
    vault
        .ingest_mail(
            account,
            vec![IngestMessage { message: message.clone(), mailbox: mailbox.id, uid: 1 }],
        )
        .unwrap();

    let index = svc.mail_index().unwrap();
    index
        .index(&[MailDoc {
            message_key: message_id.to_string(),
            thread_key: thread_id.to_string(),
            account: account.to_string(),
            mailboxes: vec![mailbox.id.to_string()],
            from: "sender@example.com".into(),
            to: "me@example.com".into(),
            cc: String::new(),
            subject: subject.to_string(),
            body_text: body_text.to_string(),
            labels: Vec::new(),
            date: message.date,
            has_attachment: false,
            unread: true,
            starred: false,
        }])
        .unwrap();
    index.commit().unwrap();

    thread_id
}

#[tokio::test]
async fn search_mail_finds_a_thread_by_body_text() {
    let (svc, _dir) = service();
    let account = seed_account(&svc);
    let thread_id =
        seed_searchable_thread(&svc, account, "Quarterly report", "the marmalade figures are in");

    let result = call(&svc, "search_mail", json!({ "query": "marmalade" })).await;
    let threads = result["threads"].as_array().unwrap();
    assert_eq!(threads.len(), 1, "{result}");
    assert_eq!(threads[0]["id"], thread_id.to_string());
}

/// Results run by the date of what matched, so a row says that date, whatever
/// else has happened in the thread since: going by the thread's own date put a
/// row under a heading that was not its own.
#[tokio::test]
async fn a_search_result_says_the_date_of_what_matched() {
    let (svc, _dir) = service();
    let account = seed_account(&svc);
    let thread_id =
        seed_searchable_thread(&svc, account, "Quarterly report", "the marmalade figures are in");
    let vault = svc.get().unwrap();
    let matched = vault.thread(thread_id).unwrap().0.last_date;

    let inbox = vault.mailboxes(account).unwrap()[0].id;
    let later = matched + jiff::SignedDuration::from_hours(24);
    let mut newer = vault.thread(thread_id).unwrap().1[0].clone();
    newer.id = MailMessageId::new();
    newer.message_id_header = format!("<{}@example.com>", newer.id);
    newer.date = later;
    vault
        .ingest_mail(account, vec![IngestMessage { message: newer, mailbox: inbox, uid: 2 }])
        .unwrap();
    assert_eq!(vault.thread(thread_id).unwrap().0.last_date, later);

    let result = call(&svc, "search_mail", json!({ "query": "marmalade" })).await;
    let date: Timestamp = result["threads"][0]["lastDate"].as_str().unwrap().parse().unwrap();
    assert!(date < later, "{date} is the thread's newest, not what matched: {result}");
}

/// Re-index a seeded thread with richer metadata, so a test can exercise
/// partial words in the subject, sender and labels the way the UI search box
/// sees them.
fn reindex_with_metadata(
    svc: &Arc<Service>,
    account: AccountId,
    thread_id: ThreadId,
    subject: &str,
    body_text: &str,
    from: &str,
    labels: &[&str],
) {
    let vault = svc.get().unwrap();
    let (_thread, messages) = vault.thread(thread_id).unwrap();
    let message = &messages[0];
    let mailbox = vault.mailboxes(account).unwrap()[0].id;
    let index = svc.mail_index().unwrap();
    index
        .index(&[MailDoc {
            message_key: message.id.to_string(),
            thread_key: thread_id.to_string(),
            account: account.to_string(),
            mailboxes: vec![mailbox.to_string()],
            from: from.to_string(),
            to: "me@example.com".into(),
            cc: String::new(),
            subject: subject.to_string(),
            body_text: body_text.to_string(),
            labels: labels.iter().map(|s| s.to_string()).collect(),
            date: message.date,
            has_attachment: false,
            unread: true,
            starred: false,
        }])
        .unwrap();
    index.commit().unwrap();
}

/// The UI's search box, through `search_mail`, matches prefixes of words in
/// the subject, body and sender, plus metadata like labels -- "deep" finds
/// "DeepSeek" wherever it appears.
#[tokio::test]
async fn search_mail_finds_partial_words_across_subject_body_sender_and_labels() {
    let (svc, _dir) = service();
    let account = seed_account(&svc);
    let thread_id = seed_searchable_thread(&svc, account, "placeholder", "placeholder");
    reindex_with_metadata(
        &svc,
        account,
        thread_id,
        "DeepSeek release notes",
        "the new model is fast",
        "DeepSeek Team <noreply@deepseek.com>",
        &["Project DeepSeek"],
    );

    for query in ["deep", "subject:deep", "from:deep", "from:noreply@deep"] {
        let result = call(&svc, "search_mail", json!({ "query": query })).await;
        let threads = result["threads"].as_array().unwrap();
        assert_eq!(threads.len(), 1, "query {query:?}: {result}");
        assert_eq!(threads[0]["id"], thread_id.to_string());
    }

    // A word in a label is free-text searchable; a partial word in it too.
    for query in ["project", "proj"] {
        let result = call(&svc, "search_mail", json!({ "query": query })).await;
        assert_eq!(result["threads"].as_array().unwrap().len(), 1, "query {query:?}: {result}");
    }

    let miss = call(&svc, "search_mail", json!({ "query": "giraffe" })).await;
    assert!(miss["threads"].as_array().unwrap().is_empty(), "{miss}");
}

/// The assistant's unified `search` reaches mail too -- by kind filter and
/// with an inclusive date range -- and marks the hit as a stranger's words.
#[tokio::test]
async fn the_unified_search_tool_can_search_mail_with_a_date_range() {
    let (svc, _dir) = service();
    let account = seed_account(&svc);
    let thread_id =
        seed_searchable_thread(&svc, account, "DeepSeek release", "the new model is fast");
    let vault = svc.get().unwrap();
    let (_thread, messages) = vault.thread(thread_id).unwrap();
    let day = messages[0].date.to_zoned(jiff::tz::TimeZone::UTC).date().to_string();

    let result = call(
        &svc,
        "run_tool",
        json!({
            "name": "search",
            "arguments": { "query": "deep", "types": ["mail"], "from": day, "to": day }
        }),
    )
    .await;
    assert_eq!(result["count"], 1, "{result}");
    assert_eq!(result["results"][0]["kind"], "mail", "{result}");
    assert_eq!(result["results"][0]["thread_id"], thread_id.to_string(), "{result}");
    assert_eq!(result["results"][0]["origin"], "mail", "{result}");

    let outside = call(
        &svc,
        "run_tool",
        json!({
            "name": "search",
            "arguments": { "query": "deep", "types": ["mail"], "from": "2000-01-01", "to": "2000-01-02" }
        }),
    )
    .await;
    assert_eq!(outside["count"], 0, "{outside}");
}

/// `category:` is not in the index: the search reads it off the threads the
/// index found, by the name (any case) or id of one of the person's own
/// categories.
#[tokio::test]
async fn search_mail_keeps_only_threads_in_the_category_asked_for() {
    let (svc, _dir) = service();
    let account = seed_account(&svc);
    let code = seed_searchable_thread(&svc, account, "Your code", "marmalade one-time code");
    let other = seed_searchable_thread(&svc, account, "Jam news", "marmalade newsletter");
    let vault = svc.get().unwrap();
    let message = vault.thread(code).unwrap().1[0].id;
    vault.sort_mail_message(message, jatayu_core::mail::Category::Notification, "codes").unwrap();

    let ids = |result: &Value| -> Vec<String> {
        result["threads"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["id"].as_str().unwrap().to_string())
            .collect()
    };

    let by_name =
        call(&svc, "search_mail", json!({ "query": "marmalade category:\"sign-in CODES\"" })).await;
    assert_eq!(ids(&by_name), [code.to_string()], "{by_name}");

    let by_id = call(&svc, "search_mail", json!({ "query": "marmalade category:codes" })).await;
    assert_eq!(ids(&by_id), [code.to_string()], "{by_id}");

    let only_category =
        call(&svc, "search_mail", json!({ "query": "category:codes in:inbox" })).await;
    assert_eq!(ids(&only_category), [code.to_string()], "{only_category}");

    let negated =
        call(&svc, "search_mail", json!({ "query": "marmalade -category:\"Sign-in codes\"" }))
            .await;
    assert_eq!(ids(&negated), [other.to_string()], "{negated}");

    let unknown =
        call(&svc, "search_mail", json!({ "query": "marmalade category:nonsense" })).await;
    assert!(ids(&unknown).is_empty(), "{unknown}");

    // Two categories OR'd is one check or the other.
    let either =
        call(&svc, "search_mail", json!({ "query": "category:codes OR category:nonsense" })).await;
    assert_eq!(ids(&either), [code.to_string()], "{either}");

    // OR'd with a group that has no category, the index could not say which
    // side a thread matched: refused, rather than every thread found.
    let mixed = svc
        .call(Ctx::local(), "search_mail", json!({ "query": "category:codes OR marmalade" }))
        .await;
    assert!(mixed.is_err(), "{mixed:?}");
}

/// `has:invite` is not in the index either: the search reads it off the
/// threads the index found, as it does `category:`.
#[tokio::test]
async fn search_mail_keeps_only_threads_with_an_invitation_for_has_invite() {
    let (svc, _dir) = service();
    let account = seed_account(&svc);
    let start = Timestamp::now();
    let invite = Invite {
        uid: "standup@example.com".into(),
        method: InviteMethod::Request,
        summary: "Stand-up".into(),
        start,
        end: start + jiff::SignedDuration::from_mins(15),
        all_day: false,
        location: None,
        organizer: Address::bare("sender@example.com"),
        attendees: Vec::new(),
        my_response: None,
        recurrence: None,
    };
    let invited = seed_searchable_thread_with(
        &svc,
        account,
        "Stand-up",
        "marmalade meeting",
        MailboxRole::Inbox,
        Some(invite),
    );
    let other = seed_searchable_thread(&svc, account, "Jam news", "marmalade newsletter");

    let ids = |result: &Value| -> Vec<String> {
        result["threads"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["id"].as_str().unwrap().to_string())
            .collect()
    };

    let alone = call(&svc, "search_mail", json!({ "query": "has:invite in:inbox" })).await;
    assert_eq!(ids(&alone), [invited.to_string()], "{alone}");

    let with_text = call(&svc, "search_mail", json!({ "query": "marmalade has:invite" })).await;
    assert_eq!(ids(&with_text), [invited.to_string()], "{with_text}");

    let negated = call(&svc, "search_mail", json!({ "query": "marmalade -has:invite" })).await;
    assert_eq!(ids(&negated), [other.to_string()], "{negated}");
}

#[tokio::test]
async fn search_mail_finds_nothing_for_an_unrelated_word() {
    let (svc, _dir) = service();
    let account = seed_account(&svc);
    seed_searchable_thread(&svc, account, "Quarterly report", "the marmalade figures are in");

    let result = call(&svc, "search_mail", json!({ "query": "giraffe" })).await;
    assert!(result["threads"].as_array().unwrap().is_empty(), "{result}");
}

#[tokio::test]
async fn search_mail_honours_an_account_filter() {
    let (svc, _dir) = service();
    let account_a = seed_account(&svc);
    let account_b = {
        let vault = svc.get().unwrap();
        let account = Account::new(Provider::Custom, "someone-else@example.com");
        let id = account.id;
        vault.save_account(&account).unwrap();
        id
    };
    seed_searchable_thread(&svc, account_a, "From account A", "shared word appears here");
    seed_searchable_thread(&svc, account_b, "From account B", "shared word appears here too");

    let all = call(&svc, "search_mail", json!({ "query": "shared" })).await;
    assert_eq!(all["threads"].as_array().unwrap().len(), 2, "{all}");

    let scoped =
        call(&svc, "search_mail", json!({ "query": "shared", "accountIds": [account_a] })).await;
    let scoped_threads = scoped["threads"].as_array().unwrap();
    assert_eq!(scoped_threads.len(), 1, "{scoped}");
}

/// Regression for "`in:<mailbox>` can never match": `jatayu-mailindex`'s
/// query translation matches `Op::In` against the indexed `mailboxes`
/// field as a raw term, and `seed_searchable_thread` indexes under the
/// mailbox's real id -- a bare UUID, exactly like the real sync passes do
/// -- never the role name `"inbox"` a person types. Before
/// `resolve_mailbox_names` existed, `in:inbox` built a query for the
/// literal term `"inbox"`, which nothing was ever indexed as.
#[tokio::test]
async fn search_mail_resolves_in_mailbox_name_to_its_id() {
    let (svc, _dir) = service();
    let account = seed_account(&svc);
    let thread_id =
        seed_searchable_thread(&svc, account, "Quarterly report", "the marmalade figures are in");

    let result = call(&svc, "search_mail", json!({ "query": "in:inbox" })).await;
    let threads = result["threads"].as_array().unwrap();
    assert_eq!(threads.len(), 1, "{result}");
    assert_eq!(threads[0]["id"], thread_id.to_string());
}

/// Trash and Spam stay out of a search unless it asks for them, and every
/// result says where it is filed: a thread found in Trash looked like one gone
/// missing from the Inbox.
#[tokio::test]
async fn trash_and_spam_are_searched_only_when_asked_for() {
    let (svc, _dir) = service();
    let account = seed_account(&svc);
    let inbox = seed_searchable_thread(&svc, account, "Kept", "the marmalade figures");
    let trashed =
        seed_searchable_thread_in(&svc, account, "Thrown", "marmalade again", MailboxRole::Trash);
    seed_searchable_thread_in(&svc, account, "Junk", "cheap marmalade", MailboxRole::Spam);

    let result = call(&svc, "search_mail", json!({ "query": "marmalade" })).await;
    let threads = result["threads"].as_array().unwrap();
    assert_eq!(threads.len(), 1, "{result}");
    assert_eq!(threads[0]["id"], inbox.to_string());
    assert_eq!(result["places"][inbox.to_string()], json!(["inbox"]), "{result}");

    let result = call(&svc, "search_mail", json!({ "query": "marmalade in:trash" })).await;
    let threads = result["threads"].as_array().unwrap();
    assert_eq!(threads.len(), 1, "{result}");
    assert_eq!(threads[0]["id"], trashed.to_string());
    assert_eq!(result["places"][trashed.to_string()], json!(["trash"]), "{result}");
}

/// A name matching no mailbox at all must keep behaving exactly like
/// before this fix -- no matches, not an error a search box would have to
/// explain.
#[tokio::test]
async fn search_mail_in_an_unrecognised_mailbox_name_finds_nothing() {
    let (svc, _dir) = service();
    let account = seed_account(&svc);
    seed_searchable_thread(&svc, account, "Quarterly report", "the marmalade figures are in");

    let result = call(&svc, "search_mail", json!({ "query": "in:not-a-real-mailbox" })).await;
    assert!(result["threads"].as_array().unwrap().is_empty(), "{result}");
}

/// A name matching more than one mailbox -- here, two different accounts'
/// own inboxes -- must reach every one of them, not only the first one
/// resolution happened to find.
#[tokio::test]
async fn search_mail_in_inbox_reaches_every_accounts_own_inbox() {
    let (svc, _dir) = service();
    let account_a = seed_account(&svc);
    let account_b = {
        let vault = svc.get().unwrap();
        let account = Account::new(Provider::Custom, "someone-else@example.com");
        let id = account.id;
        vault.save_account(&account).unwrap();
        id
    };
    seed_searchable_thread(&svc, account_a, "From account A", "shared word appears here");
    seed_searchable_thread(&svc, account_b, "From account B", "shared word appears here too");

    let result = call(&svc, "search_mail", json!({ "query": "in:inbox" })).await;
    assert_eq!(result["threads"].as_array().unwrap().len(), 2, "{result}");
}

#[tokio::test]
async fn suggest_addresses_matches_contacts_by_prefix() {
    let (svc, _dir) = service();
    let contacts = svc.mail_contacts().expect("the contact index opens with the vault");
    contacts.record_sent_to("alice@example.com", "Alice Anderson");
    contacts.persist_if_dirty(&svc.get().unwrap());

    let result = call(&svc, "suggest_addresses", json!({ "prefix": "alic" })).await;
    let suggestions = result.as_array().unwrap();
    assert_eq!(suggestions.len(), 1, "{result}");
    assert_eq!(suggestions[0]["email"], "alice@example.com");
}

#[tokio::test]
async fn suggest_addresses_with_no_prefix_returns_the_most_written_to() {
    let (svc, _dir) = service();
    let vault = svc.get().unwrap();
    let contacts = svc.mail_contacts().unwrap();
    contacts.record_received_from("quiet@example.com", "Quiet");
    contacts.record_sent_to("frequent@example.com", "Frequent");
    contacts.record_sent_to("frequent@example.com", "Frequent");
    contacts.persist_if_dirty(&vault);

    let result = call(&svc, "suggest_addresses", json!({ "prefix": "" })).await;
    let suggestions = result.as_array().unwrap();
    assert_eq!(suggestions[0]["email"], "frequent@example.com", "{result}");
}

/// The plan's own speed budget: "a search: 150ms for the first page."
/// Ignored by default -- it indexes a few thousand synthetic documents
/// first, which is more than an ordinary `cargo test` run should pay for --
/// run explicitly with `cargo test --release -- --ignored`.
#[tokio::test]
#[ignore = "indexes a synthetic corpus; run explicitly to check the 150ms search budget"]
async fn search_mail_meets_the_150ms_budget() {
    let (svc, _dir) = service();
    let account = seed_account(&svc);
    let mailbox = {
        let vault = svc.get().unwrap();
        let mailbox = Mailbox::new(account, "INBOX", MailboxRole::Inbox);
        vault.save_mailbox(&mailbox).unwrap();
        mailbox.id
    };

    let index = svc.mail_index().unwrap();
    const N: usize = 20_000;
    let mut docs = Vec::with_capacity(N);
    for i in 0..N {
        docs.push(MailDoc {
            message_key: MailMessageId::new().to_string(),
            thread_key: ThreadId::new().to_string(),
            account: account.to_string(),
            mailboxes: vec![mailbox.to_string()],
            from: format!("sender{i}@example.com"),
            to: "me@example.com".into(),
            cc: String::new(),
            subject: format!("Report number {i}"),
            body_text: format!("the quarterly marmalade figures for batch {i} are attached"),
            labels: Vec::new(),
            date: Timestamp::now(),
            has_attachment: false,
            unread: i % 3 == 0,
            starred: false,
        });
    }
    for chunk in docs.chunks(1000) {
        index.index(chunk).unwrap();
    }
    index.commit().unwrap();

    // The synthetic docs above are indexed but deliberately never ingested
    // as real `Thread`/`Message` rows (twenty thousand of those would make
    // this bench about vault-write time, not search time) -- so
    // `search_mail`'s own `vault.thread` lookup finds nothing for any of
    // them and every hit is silently dropped. That is fine here: this bench
    // is about `MailSearch::search`'s own latency, which the timing below
    // measures regardless of what the thread-loading step finds afterwards.
    let started = std::time::Instant::now();
    let _ = call(&svc, "search_mail", json!({ "query": "marmalade batch" })).await;
    let elapsed = started.elapsed();
    eprintln!("search_mail over {N} docs took {elapsed:?}");
    assert!(elapsed.as_millis() < 150, "search_mail took {elapsed:?}, over the 150ms budget");
}
