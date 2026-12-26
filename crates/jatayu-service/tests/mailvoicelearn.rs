//! Writing help and what is learned from the replies they send, end to end,
//! against a fake model that keeps what it was sent: what was learned reaches
//! the next suggestion, nothing learned leaves the prompt as it was, and what
//! was suggested is kept beside what they sent. Which replies become which
//! case is `mail/voicelearn.rs`'s own tests.

#[allow(dead_code)]
mod support;

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

use jatayu_core::account::{Account, MailAi, Provider};
use jatayu_core::id::{LessonId, MailMessageId, MailboxId, PackId, ThreadId};
use jatayu_core::learning::{Act, CaseSource, Learnable, Lesson};
use jatayu_core::llm::ModelSettings;
use jatayu_core::mail::{
    Address, Body, Category, CategorySource, Mailbox, MailboxRole, Message, MessageFlags,
    OfferedReplies,
};
use jatayu_core::packstore::PackRef;
use jatayu_core::store::mail::IngestMessage;
use jatayu_service::{Ctx, Service};
use jiff::{SignedDuration, Timestamp};
use serde_json::{Value, json};

// ---- a model that remembers ------------------------------------------------
//
// The same fake as `tests/mailwrite.rs`'s: each file in `tests/` is its own
// binary, and `support` is not this file's to grow.

struct FakeModel {
    endpoint: String,
    _shutdown: tokio::sync::watch::Sender<bool>,
    sent: Arc<Mutex<Vec<Value>>>,
}

impl FakeModel {
    /// Requests so far: one a question, since the exchange ends with the call
    /// that answers it.
    fn asked(&self) -> usize {
        self.sent.lock().unwrap().len()
    }

    /// The system and user messages of the `n`th request.
    fn prompt(&self, n: usize) -> (String, String) {
        let sent = self.sent.lock().unwrap();
        let messages = sent[n]["messages"].as_array().unwrap().clone();
        let of = |role: &str| {
            messages
                .iter()
                .filter(|m| m["role"] == role)
                .map(|m| match &m["content"] {
                    Value::String(s) => s.clone(),
                    Value::Array(parts) => {
                        parts.iter().filter_map(|p| p["text"].as_str()).collect::<String>()
                    }
                    _ => String::new(),
                })
                .collect::<Vec<_>>()
                .join("\n")
        };
        (of("system"), of("user"))
    }
}

async fn fake_model(arguments: Value) -> FakeModel {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let (tx, mut rx) = tokio::sync::watch::channel(false);
    let sent = Arc::new(Mutex::new(Vec::new()));
    let sent_for_task = sent.clone();
    let reply = json!({
        "id": "chatcmpl-test",
        "object": "chat.completion",
        "created": 0,
        "model": "scripted",
        "choices": [{
            "index": 0,
            "message": {
                "role": "assistant",
                "content": null,
                "tool_calls": [{
                    "id": "call_1",
                    "type": "function",
                    "function": { "name": "submit", "arguments": arguments.to_string() },
                }],
            },
            "finish_reason": "tool_calls",
        }],
        "usage": { "prompt_tokens": 0, "completion_tokens": 0, "total_tokens": 0 },
    })
    .to_string();

    tokio::spawn(async move {
        loop {
            let accepted = tokio::select! {
                r = listener.accept() => r,
                _ = rx.changed() => break,
            };
            let Ok((mut socket, _)) = accepted else { break };
            let sent = sent_for_task.clone();
            let reply = reply.clone();
            tokio::spawn(async move {
                let mut buf = Vec::new();
                let mut chunk = vec![0u8; 64 * 1024];
                loop {
                    let n = socket.read(&mut chunk).await.unwrap_or(0);
                    if n == 0 {
                        return;
                    }
                    buf.extend_from_slice(&chunk[..n]);
                    let text = String::from_utf8_lossy(&buf);
                    let Some(head_end) = text.find("\r\n\r\n") else { continue };
                    let length = text[..head_end]
                        .lines()
                        .find_map(|l| {
                            let (k, v) = l.split_once(':')?;
                            k.eq_ignore_ascii_case("content-length")
                                .then(|| v.trim().parse::<usize>().ok())
                                .flatten()
                        })
                        .unwrap_or(0);
                    if buf.len() >= head_end + 4 + length {
                        let body = &buf[head_end + 4..head_end + 4 + length];
                        sent.lock().unwrap().push(serde_json::from_slice(body).unwrap());
                        break;
                    }
                }
                let response = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{reply}",
                    reply.len()
                );
                let _ = socket.write_all(response.as_bytes()).await;
                let _ = socket.flush().await;
            });
        }
    });

    FakeModel { endpoint: format!("http://127.0.0.1:{port}/v1"), _shutdown: tx, sent }
}

fn answer() -> Value {
    json!({
        "replies": [
            { "label": "Yes", "body": "Yes, see you there." },
            { "label": "Probably", "body": "Probably, I'll confirm by Friday." },
            { "label": "Ask about the agenda", "body": "What's the agenda?" },
        ],
    })
}

/// A suggestion offered for Dana's message, unlike what was sent.
const OFFER: &str = "Absolutely, I'll have the Q3 numbers over to you by Friday afternoon. \
                     Let me know if you need anything else!";

// ---- fixtures --------------------------------------------------------------

fn now() -> Timestamp {
    "2026-11-05T16:00:00Z".parse().unwrap()
}

fn ago(hours: i64) -> Timestamp {
    now() - SignedDuration::from_hours(hours)
}

const OWN: &str = "sam@example.com";

struct Env {
    svc: Arc<Service>,
    account: Account,
    inbox: MailboxId,
    sent: MailboxId,
    _dir: tempfile::TempDir,
}

/// An account with writing help on and agreed to, an empty Inbox and Sent, and the medium model pointed at `endpoint`.
fn env(endpoint: &str) -> Env {
    let (svc, dir) = support::vault::service(None);
    let clock = Arc::new(support::clock::FakeClock::at(now()));
    svc.set_clock(clock);
    let vault = svc.get().unwrap();
    let mut models = ModelSettings::default();
    models.medium.connection.base_url = Some(endpoint.to_string());
    models.medium.model.model = "scripted".into();
    vault.save_model_settings(&models).unwrap();

    let mut account = Account::new(Provider::Custom, OWN);
    account.services.mail = true;
    account.mail_ai = MailAi { writing: true, ..Default::default() };
    account.assistant_provider_acknowledged = Some(models.acknowledgement_name());
    vault.save_account(&account).unwrap();

    let mailbox = |name: &str, role| {
        let mailbox = Mailbox::new(account.id, name, role);
        vault.save_mailbox(&mailbox).unwrap();
        mailbox.id
    };
    let (inbox, sent) = (mailbox("Inbox", MailboxRole::Inbox), mailbox("Sent", MailboxRole::Sent));
    Env { svc, account, inbox, sent, _dir: dir }
}

static UID: AtomicU32 = AtomicU32::new(1);

/// A message in `thread` from `from` to `to`, `hours` before [`now`].
fn message(e: &Env, thread: ThreadId, from: Address, to: &str, hours: i64) -> Message {
    Message {
        id: MailMessageId::new(),
        account_id: e.account.id,
        thread_id: thread,
        message_id_header: format!("<{}@example.com>", uuid::Uuid::new_v4()),
        date: ago(hours),
        from,
        to: vec![Address::bare(to)],
        cc: Vec::new(),
        bcc: Vec::new(),
        reply_to: Vec::new(),
        subject: "Hello".into(),
        snippet: String::new(),
        flags: MessageFlags::default(),
        labels: Vec::new(),
        has_attachments: false,
        size: 64,
        category: Some(Category::Important),
        category_source: CategorySource::Rules,
        invite: None,
        pack: PackRef { account: e.account.id.to_string(), pack: PackId::new(), offset: 0, len: 1 },
        gmail: None,
        unsubscribe: None,
        authenticated: None,
    }
}

fn store(e: &Env, mailbox: MailboxId, message: &Message, text: &str) {
    let vault = e.svc.get().unwrap();
    let uid = UID.fetch_add(1, Ordering::Relaxed);
    vault
        .ingest_mail(e.account.id, vec![IngestMessage { message: message.clone(), mailbox, uid }])
        .unwrap();
    vault
        .save_body(&Body {
            message_id: message.id,
            html_sanitised: format!("<p>{text}</p>"),
            text: text.to_string(),
            quoted_ranges: Vec::new(),
            signature_range: None,
            parts: Vec::new(),
            remote_images: Vec::new(),
        })
        .unwrap();
}

/// `who` writes `hours` before now and is answered an hour later: the message
/// they got, back.
fn answered(e: &Env, who: Address, theirs: &str, reply: &str, hours: i64) -> Message {
    let thread = ThreadId::new();
    let got = message(e, thread, who.clone(), OWN, hours);
    store(e, e.inbox, &got, theirs);
    let sent = message(e, thread, Address::bare(OWN), &who.email, hours - 1);
    store(e, e.sent, &sent, reply);
    got
}

/// A thread from Pat waiting on a reply.
fn asked_by_pat(e: &Env) -> ThreadId {
    let thread = ThreadId::new();
    let pat = message(e, thread, Address::new("Pat Doe", "pat@example.com"), OWN, 0);
    store(e, e.inbox, &pat, "Are you coming to the offsite?");
    thread
}

/// Suggest replies afresh, and hand back the system prompt they were asked with.
/// Saving Mail writing lets go of what was written before.
async fn suggested(e: &Env, fake: &FakeModel, thread: ThreadId) -> (String, String) {
    let writing = e.svc.get().unwrap().mail_writing().unwrap();
    e.svc
        .call(Ctx::local(), "save_mail_writing", json!({ "writing": writing }))
        .await
        .expect("save_mail_writing");
    let before = fake.asked();
    e.svc
        .call(Ctx::local(), "suggest_replies", json!({ "id": thread }))
        .await
        .expect("suggest_replies");
    fake.prompt(before)
}

fn learn(e: &Env, line: &str) {
    let lesson = Lesson {
        id: LessonId::new(),
        text: line.into(),
        why: String::new(),
        since: now(),
        cases: Vec::new(),
        from: Vec::new(),
    };
    e.svc
        .get()
        .unwrap()
        .change_learned(Learnable::MailReplies, |l| {
            l.lines.push(lesson);
            Ok(())
        })
        .unwrap();
}

fn switch(e: &Env, off: bool) {
    e.svc
        .get()
        .unwrap()
        .change_learned(Learnable::MailReplies, |l| {
            l.off = off;
            Ok(())
        })
        .unwrap();
}

#[tokio::test]
async fn what_was_learned_reaches_the_reply_prompt_and_nothing_learned_changes_nothing() {
    let fake = fake_model(answer()).await;
    let e = env(&fake.endpoint);
    let thread = asked_by_pat(&e);

    let (plain, _) = suggested(&e, &fake, thread).await;
    assert!(!plain.contains("What you have learned about this person"), "{plain}");

    learn(&e, "Says yes in a few words.");
    let (system, user) = suggested(&e, &fake, thread).await;
    let heading = "# What you have learned about this person";
    assert_eq!(system.matches(heading).count(), 1, "{system}");
    assert!(system.contains("- Says yes in a few words."), "{system}");
    assert!(system.find("Never invent a fact") < system.find(heading), "{system}");
    assert!(!user.contains("Says yes in a few words"), "said once, where it carries: {user}");

    switch(&e, true);
    let (off, _) = suggested(&e, &fake, thread).await;
    assert_eq!(off, plain, "switched off, the prompt is what it always was");
}

#[tokio::test]
async fn what_was_sent_is_kept_as_a_case_beside_what_was_offered() {
    let fake = fake_model(answer()).await;
    let e = env(&fake.endpoint);
    let vault = e.svc.get().unwrap();
    let dana = answered(
        &e,
        Address::new("Dana Scully", "dana@example.com"),
        "Could you send the Q3 numbers by Friday?",
        "Yes, will do.",
        30,
    );
    let mut learning = vault.voice_learning().unwrap();
    learning.remember_offered(
        OfferedReplies {
            account: e.account.id,
            thread: dana.thread_id,
            message: dana.id,
            at: ago(30),
            replies: vec![OFFER.into()],
        },
        now(),
    );
    vault.save_voice_learning(&learning).unwrap();

    // The fake answers no pass; the reply is read, and kept, before one is asked.
    let _ = jatayu_service::learning::learn_now(&e.svc, Learnable::MailReplies).await;

    let cases = vault.learning_cases(Learnable::MailReplies, None).unwrap();
    assert_eq!(cases.len(), 1, "{cases:?}");
    assert_eq!(cases[0].act, Act::Changed);
    assert_eq!(cases[0].made, OFFER);
    assert_eq!(cases[0].became, "Yes, will do.");
    let source = CaseSource::Mail { account: e.account.id, message: dana.id };
    assert_eq!(cases[0].source, Some(source));
}
