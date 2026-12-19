//! The Screener at ingest: a stranger's new mail is held out of the Inbox
//! and not announced; somebody at an organisation the person writes to
//! passes when the message authenticated; a held thread stays held when
//! more mail arrives on it.

use jatayu_core::account::MailNotify;
use jatayu_core::mail::{Category, ContactBook};
use jatayu_mail::session::Flags;
use jiff::Timestamp;

use super::fixtures::*;

const DATE: &str = "01 Jan 2024 09:00:00 +0000";

fn screener_on(env: &TestEnv) {
    env.vault
        .update_screener(|s| {
            s.on = true;
            s.since = Some(Timestamp::from_second(0).unwrap());
        })
        .unwrap();
}

fn raw_authenticated(message_id: &str, from: &str, results: &str) -> Vec<u8> {
    format!(
        "{results}\
         Message-ID: <{message_id}>\r\n\
         From: {from}\r\n\
         To: me@example.com\r\n\
         Subject: Hello\r\n\
         Date: {date}\r\n\
         Content-Type: text/plain\r\n\r\n\
         Hello.\r\n",
        date = DATE
    )
    .into_bytes()
}

/// An account past its first fill, so a new message in the Inbox is news,
/// with notifications on for everything.
async fn ready_env() -> (TestEnv, std::sync::Arc<std::sync::Mutex<FakeServer>>) {
    let env = TestEnv::new();
    let mut account = env.vault.account(env.account_id).unwrap();
    account.mail_notify = MailNotify::All;
    env.vault.save_account(&account).unwrap();
    let server = plain_server();
    let mut session = FakeMailSession::new(server.clone());
    env.sync(&mut session).await;
    (env, server)
}

#[tokio::test]
async fn a_new_senders_mail_is_held_and_not_announced() {
    let (env, server) = ready_env().await;
    screener_on(&env);
    server.lock().unwrap().append(
        "INBOX",
        raw_message(
            "stranger-1@example.com",
            None,
            "stranger@elsewhere.example",
            "Hello",
            DATE,
            "hi",
        ),
        Flags::NONE,
        None,
    );
    let mut session = FakeMailSession::new(server.clone());
    env.sync(&mut session).await;

    let msg = env
        .vault
        .message_by_message_id_header(env.account_id, "stranger-1@example.com")
        .unwrap()
        .expect("stored");
    assert!(env.vault.is_screener_held(msg.thread_id).unwrap(), "held");
    let inbox = env.vault.mail_inbox(env.account_id).unwrap().unwrap();
    assert!(
        env.vault.list_threads(inbox, &Default::default(), None, 10).unwrap().threads.is_empty(),
        "hidden from the Inbox list"
    );
    let screener = env.vault.screener().unwrap();
    assert_eq!(screener.waiting.len(), 1);
    assert_eq!(screener.waiting[0].email, "stranger@elsewhere.example");
    let (_, total) = env.statuses.take_new_mail(env.account_id);
    assert_eq!(total, 0, "not announced as it arrived");

    // New mail on the held thread keeps it held, with one waiting entry.
    server.lock().unwrap().append(
        "INBOX",
        raw_message(
            "stranger-2@example.com",
            Some("stranger-1@example.com"),
            "stranger@elsewhere.example",
            "Re: Hello",
            DATE,
            "again",
        ),
        Flags::NONE,
        None,
    );
    env.sync(&mut session).await;
    assert!(env.vault.is_screener_held(msg.thread_id).unwrap(), "still held");
    assert!(
        env.vault.list_threads(inbox, &Default::default(), None, 10).unwrap().threads.is_empty(),
        "still hidden"
    );
    assert_eq!(env.vault.screener().unwrap().waiting.len(), 1, "one waiting entry");
    let (_, total) = env.statuses.take_new_mail(env.account_id);
    assert_eq!(total, 0, "still not announced");
}

#[tokio::test]
async fn a_colleague_of_a_written_to_organisation_passes_when_authenticated() {
    let (env, server) = ready_env().await;
    screener_on(&env);
    let mut book = ContactBook::default();
    book.record_sent_to("alice@acme.com", "Alice");
    env.vault.save_mail_contacts(&book).unwrap();

    server.lock().unwrap().append(
        "INBOX",
        raw_authenticated(
            "colleague@example.com",
            "new@acme.com",
            "Authentication-Results: mx.example.net; dmarc=pass header.from=acme.com\r\n",
        ),
        Flags::NONE,
        None,
    );
    let mut session = FakeMailSession::new(server);
    env.sync(&mut session).await;

    let msg = env
        .vault
        .message_by_message_id_header(env.account_id, "colleague@example.com")
        .unwrap()
        .expect("stored");
    assert!(!env.vault.is_screener_held(msg.thread_id).unwrap(), "a colleague passes");
    let inbox = env.vault.mail_inbox(env.account_id).unwrap().unwrap();
    assert_eq!(
        env.vault.list_threads(inbox, &Default::default(), None, 10).unwrap().threads.len(),
        1
    );
    assert!(env.vault.screener().unwrap().waiting.is_empty());
}

#[tokio::test]
async fn a_spoofed_colleague_is_held() {
    let (env, server) = ready_env().await;
    screener_on(&env);
    let mut book = ContactBook::default();
    book.record_sent_to("alice@acme.com", "Alice");
    env.vault.save_mail_contacts(&book).unwrap();
    server.lock().unwrap().append(
        "INBOX",
        raw_message("spoof@example.com", None, "new@acme.com", "Hello", DATE, "hi"),
        Flags::NONE,
        None,
    );
    let mut session = FakeMailSession::new(server);
    env.sync(&mut session).await;
    let msg = env
        .vault
        .message_by_message_id_header(env.account_id, "spoof@example.com")
        .unwrap()
        .unwrap();
    assert!(env.vault.is_screener_held(msg.thread_id).unwrap(), "no authentication, held");
}

#[tokio::test]
async fn a_notification_category_is_not_screened() {
    let (env, server) = ready_env().await;
    screener_on(&env);
    server.lock().unwrap().append(
        "INBOX",
        raw_message(
            "receipt@example.com",
            None,
            "noreply@shop.example",
            "Your receipt",
            DATE,
            "Order 42",
        ),
        Flags::NONE,
        None,
    );
    let mut session = FakeMailSession::new(server);
    env.sync(&mut session).await;
    let msg = env
        .vault
        .message_by_message_id_header(env.account_id, "receipt@example.com")
        .unwrap()
        .unwrap();
    assert_eq!(msg.category, Some(Category::Notification));
    assert!(!env.vault.is_screener_held(msg.thread_id).unwrap(), "machine mail skips the Screener");
}

#[tokio::test]
async fn a_blocked_senders_next_mail_is_trashed() {
    let (env, server) = ready_env().await;
    let now = Timestamp::now();
    env.vault
        .update_screener(|s| {
            s.on = true;
            s.since = Some(Timestamp::from_second(0).unwrap());
            s.decisions.push(jatayu_core::mail::ScreenDecision {
                key: jatayu_core::mail::SenderKey::Address(jatayu_core::mail::mailbox_key(
                    "bad@spam.example",
                )),
                verdict: jatayu_core::mail::Verdict::Block,
                at: now,
            });
        })
        .unwrap();
    server.lock().unwrap().append(
        "INBOX",
        raw_message("bad-1@example.com", None, "bad@spam.example", "Buy now", DATE, "hi"),
        Flags::NONE,
        None,
    );
    let mut session = FakeMailSession::new(server);
    env.sync(&mut session).await;
    let msg = env
        .vault
        .message_by_message_id_header(env.account_id, "bad-1@example.com")
        .unwrap()
        .unwrap();
    assert!(!env.vault.is_screener_held(msg.thread_id).unwrap());
    let inbox = env.vault.mail_inbox(env.account_id).unwrap().unwrap();
    assert!(
        env.vault.list_threads(inbox, &Default::default(), None, 10).unwrap().threads.is_empty(),
        "trashed out of the Inbox"
    );
    assert!(
        env.vault
            .ops_for_thread(msg.thread_id, 10)
            .unwrap()
            .iter()
            .any(|op| matches!(op.kind, jatayu_core::mail::OpKind::Trash)),
        "Trash op queued"
    );
    assert!(env.vault.screener().unwrap().waiting.is_empty());
    let (_, total) = env.statuses.take_new_mail(env.account_id);
    assert_eq!(total, 0, "not announced");
}
