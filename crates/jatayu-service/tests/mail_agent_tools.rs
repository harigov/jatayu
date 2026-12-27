//! The mail-tool tests that need a running [`Service`] rather than a bare
//! vault: the confirmation gate on an [`Effect::Outward`] call made through
//! `run_tool` with no chat window to ask in, the rate limiter wired to a
//! real `Service::check_mail_rate_limit`, and the change events `run_tool`
//! now raises for itself (`agent::aftermath::change_of_direct_call`).
//!
//! `crates/jatayu-assistant/tests/mail_tools.rs` covers everything else in
//! `docs/plans/mail.md`'s phase 5 that only needs `tools::dispatch` -- the
//! permissions matrix and the hostile corpus, chiefly.

#[allow(dead_code)]
mod support;

use jatayu_core::account::{Account, Provider};
use jatayu_core::id::{AccountId, MailMessageId, MailboxId, PackId, ThreadId};
use jatayu_core::mail::{
    Address, Category, CategorySource, Draft, Mailbox, MailboxRole, Message, MessageFlags, SortedBy,
};
use jatayu_core::packstore::PackRef;
use jatayu_core::store::mail::IngestMessage;
use jatayu_service::ctx::{Caller, Ctx};
use jatayu_service::error::codes;
use jatayu_service::events::{Change, EventSink, Kind, Op};
use jiff::Timestamp;
use serde_json::json;
use std::sync::Mutex;

/// See the identically-shaped `Collector` in `tests/call.rs`: a sink that
/// remembers every [`Change`] raised on it, for a test to inspect once the
/// call it cares about is over.
#[derive(Default)]
struct Collector {
    changes: Mutex<Vec<Change>>,
}

impl EventSink for Collector {
    fn changed(&self, change: Change) {
        self.changes.lock().unwrap().push(change);
    }
}

fn seed_account(svc: &std::sync::Arc<jatayu_service::Service>) -> Account {
    let vault = svc.get().unwrap();
    let mut account = Account::new(Provider::Custom, "me@example.com");
    account.services.mail = true;
    vault.save_account(&account).unwrap();
    account
}

fn seed_mailbox(
    svc: &std::sync::Arc<jatayu_service::Service>,
    account: AccountId,
    role: MailboxRole,
) -> MailboxId {
    let vault = svc.get().unwrap();
    let mailbox = Mailbox::new(account, role.as_str(), role);
    vault.save_mailbox(&mailbox).unwrap();
    mailbox.id
}

fn seed_thread(
    svc: &std::sync::Arc<jatayu_service::Service>,
    account: AccountId,
    mailbox: MailboxId,
    uid: u32,
) -> ThreadId {
    let vault = svc.get().unwrap();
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
        subject: "A message".into(),
        snippet: String::new(),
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
    vault.ingest_mail(account, vec![IngestMessage { message, mailbox, uid }]).unwrap();
    thread_id
}

/// A thread from `sender` at a chosen time, handing back both its id and its
/// first message's id -- what the category tools' tests need for a thread
/// old enough for a day setting to act on.
fn seed_thread_dated(
    svc: &std::sync::Arc<jatayu_service::Service>,
    account: AccountId,
    mailbox: MailboxId,
    uid: u32,
    sender: &str,
    date: Timestamp,
) -> (ThreadId, MailMessageId) {
    let vault = svc.get().unwrap();
    let thread_id = ThreadId::new();
    let message_id = MailMessageId::new();
    let message = Message {
        id: message_id,
        account_id: account,
        thread_id,
        message_id_header: format!("<{message_id}@example.com>"),
        date,
        from: Address::bare(sender),
        to: vec![Address::bare("me@example.com")],
        cc: Vec::new(),
        bcc: Vec::new(),
        reply_to: Vec::new(),
        subject: "A message".into(),
        snippet: String::new(),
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
    vault.ingest_mail(account, vec![IngestMessage { message, mailbox, uid }]).unwrap();
    (thread_id, message_id)
}

/// As [`seed_thread`], but handing back the whole [`Message`] rather than
/// just its thread id, and letting the caller set `to`, `cc` and `reply_to`
/// -- what the reply-to and reply-all dedupe tests below need to shape a
/// parent message precisely.
#[allow(clippy::too_many_arguments)]
fn seed_message_with_recipients(
    svc: &std::sync::Arc<jatayu_service::Service>,
    account: AccountId,
    mailbox: MailboxId,
    uid: u32,
    from: &str,
    reply_to: Vec<Address>,
    to: Vec<Address>,
    cc: Vec<Address>,
) -> Message {
    let vault = svc.get().unwrap();
    let thread_id = ThreadId::new();
    let message_id = MailMessageId::new();
    let message = Message {
        id: message_id,
        account_id: account,
        thread_id,
        message_id_header: format!("<{message_id}@example.com>"),
        date: Timestamp::now(),
        from: Address::bare(from),
        to,
        cc,
        bcc: Vec::new(),
        reply_to,
        subject: "A message".into(),
        snippet: String::new(),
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
    vault
        .ingest_mail(account, vec![IngestMessage { message: message.clone(), mailbox, uid }])
        .unwrap();
    message
}

fn mcp_caller(client: &str) -> serde_json::Value {
    json!({ "type": "mcp", "client": client })
}

/// A `Ctx` shaped like what `jatayu-server`'s `auth::Registry::authenticate`
/// hands back for a bearer token minted for an MCP client -- device id
/// prefixed with `jatayu_assistant::tools::MCP_DEVICE_ID_PREFIX`, which
/// is what `domains::meta::resolve_caller` actually keys the caller's
/// identity on since the fix for the bypass described in `WireCaller`'s
/// module doc. Built by hand, rather than by pairing a real device, because
/// these tests exercise `jatayu-service` alone and cannot reach
/// `jatayu-server`'s `auth::Registry` at all.
fn mcp_ctx() -> Ctx {
    Ctx {
        caller: Caller::Device(format!(
            "{}test-device",
            jatayu_assistant::tools::MCP_DEVICE_ID_PREFIX
        )),
        ..Ctx::local()
    }
}

// ---- Effect::Outward's confirmation gate, with no chat window -----------

#[test]
fn send_draft_through_run_tool_needs_confirm_destructive_even_for_the_vaults_owner() {
    let (svc, _dir) = support::vault::service(None);
    let account = seed_account(&svc);
    let vault = svc.get().unwrap();
    let mut draft =
        Draft::new(account.id, account.address.clone(), jatayu_core::mail::Origin::Person);
    draft.to = vec![Address::bare("friend@example.com")];
    draft.subject = "hi".into();
    vault.save_draft(&draft).unwrap();

    let rt = tokio::runtime::Runtime::new().unwrap();
    rt.block_on(async {
        let err = svc
            .call(
                Ctx::local(),
                "run_tool",
                json!({ "name": "send_draft", "arguments": { "draft_id": draft.id.to_string() } }),
            )
            .await
            .expect_err("an outward call must stop and ask, exactly like a destructive one");
        assert_eq!(err.code, codes::CONFIRM_REQUIRED, "{err:?}");

        // Confirmed, it goes through and is queued -- never sent on the
        // spot, undo window and all.
        let out = svc
            .call(
                Ctx::local(),
                "run_tool",
                json!({
                    "name": "send_draft",
                    "arguments": { "draft_id": draft.id.to_string() },
                    "confirmDestructive": true,
                }),
            )
            .await
            .expect("confirmed, the send proceeds");
        assert_eq!(out["action"], "queued to send");
    });
}

/// What `VaultHost::call` in `jatayu-server` actually sends for an
/// outward call: `confirmDestructive` always `true`, because MCP has no
/// confirmation UI to ask in and the real gate is the account's own
/// `mcp_access.send` switch. Built here the same way that module builds it,
/// rather than importing it, since `jatayu-service` cannot depend on
/// `jatayu-server`.
#[test]
fn mcp_may_send_once_an_account_turns_it_on_and_is_queued_through_the_undo_window() {
    let (svc, _dir) = support::vault::service(None);
    let mut account = seed_account(&svc);
    account.mcp_access.send = true;
    account.mcp_access.send_unasked = true;
    let vault = svc.get().unwrap();
    vault.save_account(&account).unwrap();

    let mut draft =
        Draft::new(account.id, account.address.clone(), jatayu_core::mail::Origin::Person);
    draft.to = vec![Address::bare("friend@example.com")];
    draft.subject = "hi".into();
    vault.save_draft(&draft).unwrap();

    let rt = tokio::runtime::Runtime::new().unwrap();
    rt.block_on(async {
        let out = svc
            .call(
                mcp_ctx(),
                "run_tool",
                json!({
                    "name": "send_draft",
                    "arguments": { "draft_id": draft.id.to_string() },
                    "confirmDestructive": true,
                    "caller": mcp_caller("client-1"),
                }),
            )
            .await
            .expect("this account allows mcp to send");
        assert_eq!(out["action"], "queued to send");
        assert!(out["note"].as_str().unwrap_or_default().contains("undo window"), "{out:?}");
    });
}

/// The regression for "the draft fingerprint is rejected in normal
/// operation": `send_draft`'s own `draft_fingerprint` argument exists to
/// catch a *recipient* moving between the confirmation card being built and
/// the person answering it, not to catch the outbox's own bookkeeping. The
/// outbox writes to a draft through `Vault::with_draft` for reasons that
/// have nothing to do with anyone changing it -- recording the server copy
/// after an `AppendDraft`, minting the `Message-ID` -- and those writes
/// must not be enough on their own to make a fingerprint captured earlier
/// stop matching.
#[test]
fn a_bookkeeping_only_write_leaves_the_send_fingerprint_stable() {
    let (svc, _dir) = support::vault::service(None);
    let account = seed_account(&svc);
    let vault = svc.get().unwrap();
    let mut draft =
        Draft::new(account.id, account.address.clone(), jatayu_core::mail::Origin::Person);
    draft.to = vec![Address::bare("friend@example.com")];
    draft.subject = "hi".into();
    vault.save_draft(&draft).unwrap();

    let rt = tokio::runtime::Runtime::new().unwrap();
    rt.block_on(async {
        // A read that hands back a fingerprint, the same way a confirmation
        // card would -- `update_draft`'s own result carries one, same as
        // `draft_reply` and `draft_message`.
        let out = svc
            .call(
                Ctx::local(),
                "run_tool",
                json!({
                    "name": "update_draft",
                    "arguments": { "draft_id": draft.id.to_string(), "subject": "hi there" },
                }),
            )
            .await
            .unwrap();
        let fingerprint = out["fingerprint"].as_str().unwrap().to_string();

        // Bookkeeping the outbox performs on this exact draft, none of
        // which is a person or a routine touching the recipients: a
        // recorded server copy from an `AppendDraft`, a minted
        // `Message-ID`, and the `updated_at` bump `Vault::with_draft`
        // always makes on any write at all.
        vault
            .with_draft(draft.id, |d| {
                d.server_copy = Some(jatayu_core::mail::DraftServerCopy {
                    mailbox: "Drafts".into(),
                    uid: 7,
                    uid_validity: 0,
                    message_id: None,
                });
                d.message_id = Some("<abc123@example.com>".into());
                d.updated_at = jiff::Timestamp::now();
                true
            })
            .unwrap();

        let out = svc
            .call(
                Ctx::local(),
                "run_tool",
                json!({
                    "name": "send_draft",
                    "arguments": {
                        "draft_id": draft.id.to_string(),
                        "draft_fingerprint": fingerprint,
                    },
                    "confirmDestructive": true,
                }),
            )
            .await
            .expect(
                "an outbox bookkeeping write must not invalidate a fingerprint nobody's \
                 recipients moved under",
            );
        assert_eq!(out["action"], "queued to send");
    });
}

/// The other half of the fingerprint's job: it must still catch what it was
/// built for. A recipient added after the fingerprint was captured -- the
/// exact race `run_send_draft`'s own comment describes, a scheduled
/// routine's `update_draft` landing while a confirmation card is still on
/// screen -- has to be refused, not waved through because bookkeeping
/// fields were dropped from the hash.
#[test]
fn a_changed_recipient_invalidates_the_send_fingerprint() {
    let (svc, _dir) = support::vault::service(None);
    let account = seed_account(&svc);
    let vault = svc.get().unwrap();
    let mut draft =
        Draft::new(account.id, account.address.clone(), jatayu_core::mail::Origin::Person);
    draft.to = vec![Address::bare("friend@example.com")];
    draft.subject = "hi".into();
    vault.save_draft(&draft).unwrap();

    let rt = tokio::runtime::Runtime::new().unwrap();
    rt.block_on(async {
        let out = svc
            .call(
                Ctx::local(),
                "run_tool",
                json!({
                    "name": "update_draft",
                    "arguments": { "draft_id": draft.id.to_string(), "subject": "hi there" },
                }),
            )
            .await
            .unwrap();
        let fingerprint = out["fingerprint"].as_str().unwrap().to_string();

        svc.call(
            Ctx::local(),
            "run_tool",
            json!({
                "name": "update_draft",
                "arguments": {
                    "draft_id": draft.id.to_string(),
                    "cc": ["someone-else@example.com"],
                },
            }),
        )
        .await
        .unwrap();

        let err = svc
            .call(
                Ctx::local(),
                "run_tool",
                json!({
                    "name": "send_draft",
                    "arguments": {
                        "draft_id": draft.id.to_string(),
                        "draft_fingerprint": fingerprint,
                    },
                    "confirmDestructive": true,
                }),
            )
            .await
            .expect_err("a recipient changed after the fingerprint was captured");
        assert_eq!(err.code, codes::INVALID, "{err:?}");
    });
}

/// `respond_to_invite` is the catalogue's second `Effect::Outward` tool, and
/// carries exactly the same confirmation requirement `send_draft` does --
/// see `must_confirm` in `jatayu_service::agent`, which is not keyed on
/// the tool's *name*. A random, unseeded message id is enough here: the
/// refusal fires before `run_tool` ever reaches the tool's own body, the
/// same way `send_draft`'s equivalent test needs no recipient either.
#[test]
fn respond_to_invite_through_run_tool_needs_confirm_destructive_too() {
    let (svc, _dir) = support::vault::service(None);
    let _account = seed_account(&svc);
    let message_id = MailMessageId::new();

    let rt = tokio::runtime::Runtime::new().unwrap();
    rt.block_on(async {
        let err = svc
            .call(
                Ctx::local(),
                "run_tool",
                json!({
                    "name": "respond_to_invite",
                    "arguments": { "message_id": message_id.to_string(), "response": "accepted" },
                }),
            )
            .await
            .expect_err("an outward call must stop and ask, exactly like send_draft's own");
        assert_eq!(err.code, codes::CONFIRM_REQUIRED, "{err:?}");
    });
}

#[test]
fn mcp_send_is_still_refused_for_an_account_that_has_not_turned_it_on() {
    let (svc, _dir) = support::vault::service(None);
    let account = seed_account(&svc); // mcp_access.send defaults to false
    let vault = svc.get().unwrap();
    let mut draft =
        Draft::new(account.id, account.address.clone(), jatayu_core::mail::Origin::Person);
    draft.to = vec![Address::bare("friend@example.com")];
    vault.save_draft(&draft).unwrap();

    let rt = tokio::runtime::Runtime::new().unwrap();
    rt.block_on(async {
        let err = svc
            .call(
                mcp_ctx(),
                "run_tool",
                json!({
                    "name": "send_draft",
                    "arguments": { "draft_id": draft.id.to_string() },
                    "confirmDestructive": true,
                    "caller": mcp_caller("client-1"),
                }),
            )
            .await
            .expect_err("mcp has not been permitted to send on this account");
        assert!(err.message.to_lowercase().contains("send"), "{err:?}");
    });
}

/// The bypass `WireCaller`'s module doc describes: a request authenticated
/// as an MCP device that simply omits `caller` must not be read as the
/// vault's owner acting directly. Before `domains::meta::resolve_caller`
/// existed, `caller: None` always meant "the owner", regardless of what
/// `Ctx` said about the connection that sent it -- so a client holding
/// nothing but an MCP bearer token could reach `send_draft` on an account
/// whose `mcp_access.send` is off (the default) by simply not mentioning
/// `caller` at all. This calls `run_tool` with an MCP-authenticated `Ctx`
/// (see `mcp_ctx`) and no `caller` in the body whatsoever, and must be
/// refused exactly as if it had truthfully claimed to be MCP.
#[test]
fn a_run_tool_call_with_no_caller_on_an_mcp_token_still_cannot_send() {
    let (svc, _dir) = support::vault::service(None);
    let account = seed_account(&svc); // mcp_access.send defaults to false
    let vault = svc.get().unwrap();
    let mut draft =
        Draft::new(account.id, account.address.clone(), jatayu_core::mail::Origin::Person);
    draft.to = vec![Address::bare("friend@example.com")];
    vault.save_draft(&draft).unwrap();

    let rt = tokio::runtime::Runtime::new().unwrap();
    rt.block_on(async {
        let err = svc
            .call(
                mcp_ctx(),
                "run_tool",
                json!({
                    "name": "send_draft",
                    "arguments": { "draft_id": draft.id.to_string() },
                    "confirmDestructive": true,
                    // No `caller` at all -- the shape of the exploit.
                }),
            )
            .await
            .expect_err(
                "an MCP-authenticated connection must never be read as the vault's owner, \
                 caller or no caller",
            );
        assert!(err.message.to_lowercase().contains("send"), "{err:?}");
    });
}

/// The other half of the same fix: a connection that was *not*
/// authenticated as an MCP device may not simply claim to be one in the
/// body and be believed, since that claim no longer describes anything
/// `resolve_caller` derives from the wire. `Ctx::local()` here stands in
/// for the local window or local socket -- never an MCP client -- so a body
/// claiming `Mcp` on it is a mismatch between the connection and the claim,
/// which is refused rather than silently narrowed or silently granted.
#[test]
fn a_non_mcp_connection_may_not_claim_to_be_mcp() {
    let (svc, _dir) = support::vault::service(None);
    let mut account = seed_account(&svc);
    account.mcp_access.archive = true;
    let vault = svc.get().unwrap();
    vault.save_account(&account).unwrap();
    let inbox = seed_mailbox(&svc, account.id, MailboxRole::Inbox);
    let thread = seed_thread(&svc, account.id, inbox, 1);

    let rt = tokio::runtime::Runtime::new().unwrap();
    rt.block_on(async {
        let err = svc
            .call(
                Ctx::local(),
                "run_tool",
                json!({
                    "name": "archive_thread",
                    "arguments": { "thread_id": thread.to_string() },
                    "caller": mcp_caller("not-really-mcp"),
                }),
            )
            .await
            .expect_err("a local connection claiming to be MCP is a mismatch, not a narrowing");
        assert_eq!(err.code, codes::UNSUPPORTED, "{err:?}");
    });
}

// ---- the rate limit ------------------------------------------------------

/// `docs/plans/mail.md`'s risk table: "the assistant floods the outbox...
/// exceeding it is an error the model reads." Run through the very path an
/// MCP client's rapid archiving takes -- `run_tool`, `Service::
/// check_mail_rate_limit`, the per-minute bucket -- rather than calling the
/// limiter directly, since what phase 5 actually promises is that this
/// path is wired end to end.
#[test]
fn the_rate_limit_trips_after_rapid_archives_from_mcp_and_answers_with_something_the_model_reads() {
    let (svc, _dir) = support::vault::service(None);
    let mut account = seed_account(&svc);
    account.mcp_access.archive = true;
    let vault = svc.get().unwrap();
    vault.save_account(&account).unwrap();
    let inbox = seed_mailbox(&svc, account.id, MailboxRole::Inbox);

    // One more than `Service::check_mail_rate_limit`'s per-minute budget --
    // see that method's own `PER_MINUTE` constant.
    let threads: Vec<ThreadId> =
        (0..65).map(|uid| seed_thread(&svc, account.id, inbox, uid)).collect();

    let rt = tokio::runtime::Runtime::new().unwrap();
    rt.block_on(async {
        let mut refused = None;
        for thread in &threads {
            let outcome = svc
                .call(
                    mcp_ctx(),
                    "run_tool",
                    json!({
                        "name": "archive_thread",
                        "arguments": { "thread_id": thread.to_string() },
                        "caller": mcp_caller("flood-client"),
                    }),
                )
                .await;
            if let Err(e) = outcome {
                refused = Some(e);
                break;
            }
        }
        let err = refused.expect("65 rapid archives from one mcp client must trip the limit");
        assert_eq!(err.code, codes::RATE_LIMITED, "{err:?}");
        assert!(err.message.to_lowercase().contains("mail"), "{err:?}");
    });
}

// ---- the after-write hook (finding 3) -------------------------------------

/// `archive_thread`, called through `run_tool` exactly the way an MCP
/// client's own would be, must wake the account's sync task and invalidate
/// its cached unread counts -- the same two things a person's own archive,
/// through `domains::mail::batch_op`, already does (`Service::
/// notify_mail_write`). Before `ToolContext::after_mail_write` existed, the
/// tools in `jatayu_assistant::tools::mail` wrote straight through the vault and
/// stopped there, so neither ever happened for an assistant's or MCP's own
/// write -- an inbox left open elsewhere would not see the archive, nor its
/// own badge update, until something unrelated happened to refresh either.
#[test]
fn a_tool_archive_wakes_the_outbox_and_invalidates_the_unread_cache() {
    let (svc, _dir) = support::vault::service(None);
    let mut account = seed_account(&svc);
    account.mcp_access.archive = true;
    let vault = svc.get().unwrap();
    vault.save_account(&account).unwrap();
    let inbox = seed_mailbox(&svc, account.id, MailboxRole::Inbox);
    let thread = seed_thread(&svc, account.id, inbox, 1);

    let rt = tokio::runtime::Runtime::new().unwrap();
    rt.block_on(async {
        // Held from before the call, so a `notify_one()` during it leaves a
        // permit this `.notified()` picks up immediately afterwards --
        // `tokio::sync::Notify`'s own contract for a waiter that asks for
        // the handle before the wake happens.
        let notify = svc.outbox_notify(account.id);
        let cache = svc.mail_unread_cache().expect("mail is open for this vault");
        // Prime the cache so there is something for the write to
        // invalidate -- an empty vault's own real count is fine, since only
        // whether this answer got thrown away is under test here.
        let _ = cache.get_or_compute(account.id, || Ok(Vec::new()));

        svc.call(
            mcp_ctx(),
            "run_tool",
            json!({
                "name": "archive_thread",
                "arguments": { "thread_id": thread.to_string() },
                "caller": mcp_caller("client-1"),
            }),
        )
        .await
        .expect("archiving is allowed");

        tokio::time::timeout(std::time::Duration::from_millis(200), notify.notified())
            .await
            .expect("archiving through a tool must wake the account's sync task");

        let recomputed = std::sync::atomic::AtomicU32::new(0);
        let _ = cache.get_or_compute(account.id, || {
            recomputed.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            Ok(Vec::new())
        });
        assert_eq!(
            recomputed.load(std::sync::atomic::Ordering::SeqCst),
            1,
            "archiving through a tool must invalidate the cached unread counts"
        );
    });
}

/// Finding 3's own test: a mail write made through `run_tool` must raise
/// the same [`Change`] event the equivalent direct command
/// (`domains::mail::archive_thread`, `change: Thread/Updated`) would --
/// see `agent::aftermath::change_of_direct_call`'s own doc for why `run_tool`
/// cannot lean on `Command::invoke`'s usual per-row mechanism for this and
/// has to raise it by hand. Before that function existed, an MCP archive
/// left an open window's thread list stale until something unrelated
/// refreshed it.
#[test]
fn a_tool_archive_raises_the_same_change_event_the_direct_command_would() {
    let (svc, _dir) = support::vault::service(None);
    let mut account = seed_account(&svc);
    account.mcp_access.archive = true;
    let vault = svc.get().unwrap();
    vault.save_account(&account).unwrap();
    let inbox = seed_mailbox(&svc, account.id, MailboxRole::Inbox);
    let thread = seed_thread(&svc, account.id, inbox, 1);

    let collector = std::sync::Arc::new(Collector::default());
    svc.set_events(collector.clone());

    let rt = tokio::runtime::Runtime::new().unwrap();
    rt.block_on(async {
        svc.call(
            mcp_ctx(),
            "run_tool",
            json!({
                "name": "archive_thread",
                "arguments": { "thread_id": thread.to_string() },
                "caller": mcp_caller("client-1"),
            }),
        )
        .await
        .expect("archiving is allowed");
    });

    let changes = collector.changes.lock().unwrap();
    let change = changes
        .iter()
        .find(|c| c.kind == Kind::Thread)
        .unwrap_or_else(|| panic!("no Thread change was raised: {changes:?}"));
    assert_eq!(change.op, Op::Updated);
    assert_eq!(change.id.as_deref(), Some(thread.to_string().as_str()));
}

/// The same, for a queued send: `send_draft` through `run_tool` must raise
/// `Draft/Updated`, exactly as `domains::mail::send_draft` (the direct
/// command) does -- this is the change event `jatayu_server::mcp`'s own
/// module doc now rests the undo window's usefulness on.
#[test]
fn a_tool_send_raises_a_draft_updated_change_event() {
    let (svc, _dir) = support::vault::service(None);
    let mut account = seed_account(&svc);
    account.mcp_access.send = true;
    account.mcp_access.send_unasked = true;
    let vault = svc.get().unwrap();
    let mut draft =
        Draft::new(account.id, account.address.clone(), jatayu_core::mail::Origin::Person);
    draft.to = vec![Address::bare("friend@example.com")];
    vault.save_draft(&draft).unwrap();
    vault.save_account(&account).unwrap();

    let collector = std::sync::Arc::new(Collector::default());
    svc.set_events(collector.clone());

    let rt = tokio::runtime::Runtime::new().unwrap();
    rt.block_on(async {
        svc.call(
            mcp_ctx(),
            "run_tool",
            json!({
                "name": "send_draft",
                "arguments": { "draft_id": draft.id.to_string() },
                "confirmDestructive": true,
                "caller": mcp_caller("client-1"),
            }),
        )
        .await
        .expect("this account allows mcp to send");
    });

    let changes = collector.changes.lock().unwrap();
    let change = changes
        .iter()
        .find(|c| c.kind == Kind::Draft)
        .unwrap_or_else(|| panic!("no Draft change was raised: {changes:?}"));
    assert_eq!(change.op, Op::Updated);
    assert_eq!(change.id.as_deref(), Some(draft.id.to_string().as_str()));
}

/// An account that lets another tool send, with no choice made to send
/// without asking: nothing leaves, one notice opens the draft, and the send
/// the person approves is logged as the tool's.
#[test]
fn a_tool_that_has_to_ask_raises_one_notice_that_opens_the_draft() {
    let (svc, _dir) = support::vault::service(None);
    let mut account = seed_account(&svc);
    account.mcp_access.send = true;
    let vault = svc.get().unwrap();
    vault.save_account(&account).unwrap();
    let origin = jatayu_core::mail::Origin::Mcp { client: "client-1".into() };
    let mut draft = Draft::new(account.id, account.address.clone(), origin);
    draft.to = vec![Address::bare("friend@example.com")];
    draft.subject = "hi".into();
    vault.save_draft(&draft).unwrap();

    let collector = std::sync::Arc::new(Collector::default());
    svc.set_events(collector.clone());

    let rt = tokio::runtime::Runtime::new().unwrap();
    rt.block_on(async {
        for _ in 0..2 {
            let out = svc
                .call(
                    mcp_ctx(),
                    "run_tool",
                    json!({
                        "name": "send_draft",
                        "arguments": { "draft_id": draft.id.to_string() },
                        "confirmDestructive": true,
                        "caller": mcp_caller("client-1"),
                    }),
                )
                .await
                .expect("the send is suggested");
            assert_eq!(out["action"], "proposed");
        }
        assert_eq!(vault.draft(draft.id).unwrap().state, jatayu_core::mail::DraftState::Editing);

        let key = format!("mail-ask:{}", draft.id);
        let asked: Vec<_> = svc
            .notices_now()
            .into_iter()
            .filter(|n| n.key.as_deref() == Some(key.as_str()))
            .collect();
        assert_eq!(asked.len(), 1, "{asked:?}");
        assert!(asked[0].answers.is_empty(), "nothing to press or say");
        assert!(asked[0].text.contains("friend@example.com"), "{}", asked[0].text);
        assert!(collector.changes.lock().unwrap().iter().any(|c| c.kind == Kind::Proposal));

        let proposals = vault
            .proposals(&jatayu_core::ProposalQuery::pending_of(
                jatayu_core::proposal::ProposalKind::Mail,
            ))
            .unwrap();
        assert_eq!(proposals.len(), 1);
        svc.call(Ctx::local(), "accept_proposal", json!({ "id": proposals[0].id.to_string() }))
            .await
            .expect("the draft is as it was suggested");

        let open = svc.notices_now().into_iter().any(|n| {
            n.key.as_deref() == Some(key.as_str())
                && n.state == jatayu_core::notice::NoticeState::Open
        });
        assert!(!open, "a sent message is asked about no more");
        let logged = svc
            .call(Ctx::local(), "mail_actions_by_origin", json!({ "kind": "mcp" }))
            .await
            .unwrap()
            .to_string();
        assert!(logged.contains("client-1"), "{logged}");
    });
}

// ---- reply-to and reply-all dedupe (findings 9 and 10) --------------------

/// RFC 5322 §3.6.2: a message's own `Reply-To`, when its sender set one,
/// names where a reply is actually meant to go and takes priority over
/// `From` -- a mailing list, a ticketing system, a `no-reply@` address
/// whose own `Reply-To` names a real mailbox. `draft_reply` through
/// `run_tool` must address the reply there, not at `From`.
#[test]
fn draft_reply_addresses_the_parents_reply_to_when_it_has_one() {
    let (svc, _dir) = support::vault::service(None);
    let account = seed_account(&svc);
    let inbox = seed_mailbox(&svc, account.id, MailboxRole::Inbox);
    let parent = seed_message_with_recipients(
        &svc,
        account.id,
        inbox,
        1,
        "list-bounce@example.com",
        vec![Address::bare("list@example.com")],
        vec![Address::bare("me@example.com")],
        Vec::new(),
    );

    let rt = tokio::runtime::Runtime::new().unwrap();
    let out = rt.block_on(async {
        svc.call(
            Ctx::local(),
            "run_tool",
            json!({
                "name": "draft_reply",
                "arguments": {
                    "message_id": parent.id.to_string(),
                    "body_html": "<p>Sounds good.</p>",
                },
            }),
        )
        .await
        .expect("drafting a reply is unrestricted for the vault's owner")
    });

    let draft_id: jatayu_core::id::DraftId = out["id"].as_str().unwrap().parse().unwrap();
    let vault = svc.get().unwrap();
    let draft = vault.draft(draft_id).unwrap();
    assert_eq!(draft.to.len(), 1, "{:?}", draft.to);
    assert_eq!(draft.to[0].email, "list@example.com", "must reply to Reply-To, not From");
}

/// An assistant-written reply goes to everyone on the parent by default,
/// matching what the interface's own "Write with AI" starts from: only the
/// sender in `To`, the rest of the parent's To and Cc carried along, and the
/// account's own addresses left out.
#[test]
fn draft_reply_addresses_everyone_on_the_parent_by_default() {
    let (svc, _dir) = support::vault::service(None);
    let account = seed_account(&svc);
    let inbox = seed_mailbox(&svc, account.id, MailboxRole::Inbox);
    let parent = seed_message_with_recipients(
        &svc,
        account.id,
        inbox,
        1,
        "sender@example.com",
        Vec::new(),
        vec![Address::bare("me@example.com"), Address::bare("other@example.com")],
        vec![Address::bare("copy@example.com")],
    );

    let rt = tokio::runtime::Runtime::new().unwrap();
    let out = rt.block_on(async {
        svc.call(
            Ctx::local(),
            "run_tool",
            json!({
                "name": "draft_reply",
                "arguments": {
                    "message_id": parent.id.to_string(),
                    "body_html": "<p>Sounds good.</p>",
                },
            }),
        )
        .await
        .expect("drafting a reply is unrestricted for the vault's owner")
    });

    let draft_id: jatayu_core::id::DraftId = out["id"].as_str().unwrap().parse().unwrap();
    let vault = svc.get().unwrap();
    let draft = vault.draft(draft_id).unwrap();
    assert_eq!(draft.to.len(), 1, "{:?}", draft.to);
    assert_eq!(draft.to[0].email, "sender@example.com");
    let cc: Vec<&str> = draft.cc.iter().map(|a| a.email.as_str()).collect();
    assert_eq!(cc, ["other@example.com", "copy@example.com"], "reply all by default");
}

/// A parent that lists the same address in both `to` and `cc` must not
/// produce a reply-all draft with that address twice in `cc` -- one RCPT
/// TO for one recipient. The dedupe has to check `cc` as it fills, not
/// only the fixed `to` field.
#[test]
fn draft_reply_all_never_duplicates_an_address_listed_in_both_to_and_cc() {
    let (svc, _dir) = support::vault::service(None);
    let account = seed_account(&svc);
    let inbox = seed_mailbox(&svc, account.id, MailboxRole::Inbox);
    let parent = seed_message_with_recipients(
        &svc,
        account.id,
        inbox,
        1,
        "sender@example.com",
        Vec::new(),
        vec![Address::bare("me@example.com"), Address::bare("both@example.com")],
        vec![Address::bare("both@example.com"), Address::bare("other@example.com")],
    );

    let rt = tokio::runtime::Runtime::new().unwrap();
    let out = rt.block_on(async {
        svc.call(
            Ctx::local(),
            "run_tool",
            json!({
                "name": "draft_reply",
                "arguments": {
                    "message_id": parent.id.to_string(),
                    "body_html": "<p>Reply all.</p>",
                    "reply_all": true,
                },
            }),
        )
        .await
        .expect("drafting a reply is unrestricted for the vault's owner")
    });

    let draft_id: jatayu_core::id::DraftId = out["id"].as_str().unwrap().parse().unwrap();
    let vault = svc.get().unwrap();
    let draft = vault.draft(draft_id).unwrap();
    let both_count = draft.cc.iter().filter(|a| a.email == "both@example.com").count();
    assert_eq!(both_count, 1, "listed in both to and cc, must appear once in cc: {:?}", draft.cc);
    assert!(
        draft.cc.iter().any(|a| a.email == "other@example.com"),
        "the other cc recipient must still be carried over: {:?}",
        draft.cc
    );
}

// ---- the category list and sender rules ----------------------------------

/// "Make sure sign-in codes are auto-deleted in 3 days" end to end: list
/// finds Sign-in codes, saving the Trash setting is confirmed first, and the
/// service's preview hook counts what it would move to Trash already.
#[test]
fn the_assistant_auto_deletes_sign_in_codes_after_three_days() {
    let (svc, _dir) = support::vault::service(None);
    let account = seed_account(&svc);
    let inbox = seed_mailbox(&svc, account.id, MailboxRole::Inbox);
    let old = Timestamp::now() - jiff::SignedDuration::from_hours(24 * 5);
    let (_thread, message) =
        seed_thread_dated(&svc, account.id, inbox, 1, "login@service.example", old);
    svc.get()
        .unwrap()
        .sort_mail_message_by(message, Category::Notification, "codes", SortedBy::Person, None)
        .unwrap();

    let rt = tokio::runtime::Runtime::new().unwrap();
    rt.block_on(async {
        let listed = svc
            .call(
                Ctx::local(),
                "run_tool",
                json!({ "name": "list_mail_categories", "arguments": {} }),
            )
            .await
            .expect("listing categories works");
        let codes = listed["categories"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["id"] == "codes")
            .expect("Sign-in codes is listed");
        assert_eq!(codes["inbox_count"], 1, "{codes}");

        let err = svc
            .call(
                Ctx::local(),
                "run_tool",
                json!({
                    "name": "save_mail_category",
                    "arguments": { "id": "codes", "trash_after_days": 3 },
                }),
            )
            .await
            .expect_err("a Trash setting must be confirmed");
        assert_eq!(err.code, codes::CONFIRM_REQUIRED, "{err:?}");

        let saved = svc
            .call(
                Ctx::local(),
                "run_tool",
                json!({
                    "name": "save_mail_category",
                    "arguments": { "id": "codes", "trash_after_days": 3 },
                    "confirmDestructive": true,
                }),
            )
            .await
            .expect("saving the setting works");
        assert_eq!(saved["action"], "updated", "{saved}");
        assert_eq!(saved["category"]["settings"]["trash_after_days"], 3, "{saved}");
        assert_eq!(saved["preview"]["trash"], 1, "{saved}");
        assert_eq!(
            svc.get()
                .unwrap()
                .mail_sorting()
                .unwrap()
                .by_id("codes")
                .unwrap()
                .settings
                .trash_after_days,
            Some(3)
        );

        let preview = svc
            .call(
                Ctx::local(),
                "run_tool",
                json!({
                    "name": "preview_mail_category",
                    "arguments": { "id": "codes", "trash_after_days": 3 },
                }),
            )
            .await
            .expect("previewing works");
        assert_eq!(preview["trash"], 1, "{preview}");
    });
}

// ---- screen_sender --------------------------------------------------------

#[test]
fn the_assistant_allows_a_screened_sender_and_files_them_into_a_category() {
    let (svc, _dir) = support::vault::service(None);
    let account = seed_account(&svc);
    let inbox = seed_mailbox(&svc, account.id, MailboxRole::Inbox);
    let now = Timestamp::now();
    let (thread, _) = seed_thread_dated(&svc, account.id, inbox, 1, "new@stranger.example", now);
    let vault = svc.get().unwrap();
    jatayu_service::mail::screener::hold_thread(
        &vault,
        account.id,
        inbox,
        thread,
        "new@stranger.example",
        Some("New"),
        now,
    )
    .unwrap();
    assert!(vault.is_screener_held(thread).unwrap());

    let rt = tokio::runtime::Runtime::new().unwrap();
    rt.block_on(async {
        let out = svc
            .call(
                mcp_ctx(),
                "run_tool",
                json!({
                    "name": "screen_sender",
                    "arguments": {
                        "account_id": account.id.to_string(),
                        "email": "new@stranger.example",
                        "verdict": "allow",
                        "category": "notifications",
                    },
                    "caller": mcp_caller("client-1"),
                }),
            )
            .await
            .expect("this account allows mcp to edit mail");
        assert_eq!(out["action"], "allowed", "{out}");
        assert_eq!(out["verdict"], "allow", "{out}");
        assert_eq!(out["category_id"], "notifications", "{out}");
    });

    assert!(!vault.is_screener_held(thread).unwrap(), "the held thread is released");
    assert_eq!(
        vault.list_threads(inbox, &Default::default(), None, 10).unwrap().threads.len(),
        1,
        "back in the Inbox"
    );
    let screener = vault.screener().unwrap();
    assert!(screener.waiting.is_empty());
    assert!(matches!(
        &screener.decisions[0].verdict,
        jatayu_core::mail::screener::Verdict::Allow { .. }
    ));
    assert!(
        vault
            .category_rules(account.id)
            .unwrap()
            .rules
            .iter()
            .any(|r| r.sort_category.as_deref() == Some("notifications")),
        "allow with a category files the sender's mail under it"
    );
}

#[test]
fn screen_sender_blocking_is_confirmed_first_and_needs_remove_access() {
    let (svc, _dir) = support::vault::service(None);
    let mut account = seed_account(&svc);
    let inbox = seed_mailbox(&svc, account.id, MailboxRole::Inbox);
    let now = Timestamp::now();
    let (thread, _) = seed_thread_dated(&svc, account.id, inbox, 1, "bad@spam.example", now);
    let vault = svc.get().unwrap();
    jatayu_service::mail::screener::hold_thread(
        &vault,
        account.id,
        inbox,
        thread,
        "bad@spam.example",
        None,
        now,
    )
    .unwrap();

    // The card names the sender and what happens to their mail.
    let card_ctx = jatayu_assistant::tools::ToolContext::new(
        &vault,
        jiff::civil::Date::constant(2026, 9, 16),
        "UTC",
    );
    let card = jatayu_assistant::tools::describe(
        &card_ctx,
        "screen_sender",
        &json!({
            "account_id": account.id.to_string(),
            "email": "bad@spam.example",
            "verdict": "block",
        }),
    )
    .expect("blocking a sender is destructive and has a card");
    assert!(card.contains("bad@spam.example"), "{card}");
    assert!(card.contains("Trash"), "{card}");

    // Edit is on but Remove is off: blocking is refused, naming the switch.
    account.mcp_access.remove = false;
    vault.save_account(&account).unwrap();

    let rt = tokio::runtime::Runtime::new().unwrap();
    rt.block_on(async {
        let err = svc
            .call(
                mcp_ctx(),
                "run_tool",
                json!({
                    "name": "screen_sender",
                    "arguments": {
                        "account_id": account.id.to_string(),
                        "email": "bad@spam.example",
                        "verdict": "block",
                    },
                    "confirmDestructive": true,
                    "caller": mcp_caller("client-1"),
                }),
            )
            .await
            .expect_err("blocking needs the remove switch");
        assert!(err.message.to_lowercase().contains("remove"), "{err:?}");
    });

    account.mcp_access.remove = true;
    vault.save_account(&account).unwrap();

    rt.block_on(async {
        let unconfirmed = svc
            .call(
                mcp_ctx(),
                "run_tool",
                json!({
                    "name": "screen_sender",
                    "arguments": {
                        "account_id": account.id.to_string(),
                        "email": "bad@spam.example",
                        "verdict": "block",
                    },
                    "caller": mcp_caller("client-1"),
                }),
            )
            .await
            .expect_err("blocking must be confirmed");
        assert_eq!(unconfirmed.code, codes::CONFIRM_REQUIRED, "{unconfirmed:?}");

        svc.call(
            mcp_ctx(),
            "run_tool",
            json!({
                "name": "screen_sender",
                "arguments": {
                    "account_id": account.id.to_string(),
                    "email": "bad@spam.example",
                    "verdict": "block",
                },
                "confirmDestructive": true,
                "caller": mcp_caller("client-1"),
            }),
        )
        .await
        .expect("blocking is allowed with remove access and confirmation");
    });

    assert!(!vault.is_screener_held(thread).unwrap());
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
    assert!(matches!(
        &screener.decisions.last().unwrap().verdict,
        jatayu_core::mail::screener::Verdict::Block
    ));
}
