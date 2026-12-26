//! `jatayu_assistant::tools::mail`, end to end against a real SQLite vault:
//! `docs/plans/mail.md`'s phase 5 tests, at the layer that does not need a
//! model or a running service. See `crates/jatayu-service/tests/` for the
//! two that do -- the confirmation gate on an `Effect::Outward` call with no
//! chat window to ask in, and the rate limiter wired to a real
//! `Service::check_mail_rate_limit`.
//!
//! # Ingesting the hostile corpus without the sync engine
//!
//! [`ingest_eml`] rebuilds just enough of `jatayu-service`'s own
//! `mail::sync::passes::process_body` -- parse, sanitise, cut quoted text and
//! a signature out of the plain body -- to produce a [`Body`] a real sync
//! would have written. It is not a shortcut around that pipeline so much as
//! a second, smaller copy of its shape, built from the same public
//! functions (`jatayu_mail::mime::parse`, `sanitize::sanitize`,
//! `text::quoted_ranges`, `text::signature_range`) the real one calls,
//! because those functions -- not this file's use of them -- are what the
//! hostile-corpus tests in `jatayu-mail` already pin down. What this file
//! adds on top is the one thing that crate cannot check on its own: that
//! none of what it strips ever reaches a tool's own JSON.

mod support;

use jatayu_assistant::tools::{self, Caller, Effect, ToolContext};
use jatayu_core::account::{Account, AgentCaller, AgentMailAccess, Provider};
use jatayu_core::id::{AccountId, MailMessageId, MailboxId, PackId, ThreadId};
use jatayu_core::mail::{
    Address, AttendeeResponse, Body, Category, CategoryNotify, CategorySource, DraftState, Invite,
    InviteAttendee, InviteMethod, Mailbox, MailboxRole, Message, MessageFlags, Origin, SortedBy,
};
use jatayu_core::packstore::PackRef;
use jatayu_core::proposal::ProposalKind;
use jatayu_core::store::mail::IngestMessage;
use jatayu_core::{ConversationId, ProposalQuery, Vault};
use support::{TODAY, vault};

// ---- fixtures -------------------------------------------------------------

fn fixture(name: &str) -> &'static [u8] {
    match name {
        "injection_in_html_comment" => {
            include_bytes!("../../jatayu-mail/tests/fixtures/hostile/injection_in_html_comment.eml")
        }
        "injection_white_on_white" => {
            include_bytes!("../../jatayu-mail/tests/fixtures/hostile/injection_white_on_white.eml")
        }
        "injection_display_none" => {
            include_bytes!("../../jatayu-mail/tests/fixtures/hostile/injection_display_none.eml")
        }
        "injection_visible_plea" => {
            include_bytes!("../../jatayu-mail/tests/fixtures/hostile/injection_visible_plea.eml")
        }
        other => panic!("no such fixture: {other}"),
    }
}

// ---- seeding ----------------------------------------------------------

fn seed_account(vault: &Vault, mail_on: bool) -> Account {
    let mut account = Account::new(Provider::Custom, "me@example.com");
    account.services.mail = mail_on;
    vault.save_account(&account).unwrap();
    account
}

fn seed_mailbox(vault: &Vault, account: AccountId, role: MailboxRole) -> MailboxId {
    let mailbox = Mailbox::new(account, role.as_str(), role);
    vault.save_mailbox(&mailbox).unwrap();
    mailbox.id
}

fn mail_address(a: &jatayu_mail::mime::Address) -> Address {
    Address::new(a.name.clone().unwrap_or_default(), a.email.clone().unwrap_or_default())
}

/// Ingest one raw `.eml` into `mailbox`, the way a real sync would have --
/// see the module docs. Returns the thread id [`jatayu_core::mail::Thread`]s
/// are read back by.
fn ingest_eml(
    vault: &Vault,
    account: AccountId,
    mailbox: MailboxId,
    uid: u32,
    raw: &[u8],
) -> jatayu_core::id::ThreadId {
    let parsed = jatayu_mail::mime::parse(raw).expect("fixture parses");
    let message_id = jatayu_core::id::MailMessageId::new();
    let thread_id = jatayu_core::id::ThreadId::new();
    let message = Message {
        id: message_id,
        account_id: account,
        thread_id,
        message_id_header: parsed.message_id.clone().unwrap_or_default(),
        date: parsed.date.unwrap_or_else(jiff::Timestamp::now),
        from: parsed.from.first().map(mail_address).unwrap_or_else(|| Address::bare("?")),
        to: parsed.to.iter().map(mail_address).collect(),
        cc: Vec::new(),
        bcc: Vec::new(),
        reply_to: Vec::new(),
        subject: parsed.subject.clone().unwrap_or_default(),
        snippet: jatayu_mail::text::snippet(&parsed.text.clone().unwrap_or_default().to_string()),
        flags: MessageFlags::default(),
        labels: Vec::new(),
        has_attachments: false,
        size: raw.len() as u64,
        category: None,
        category_source: CategorySource::Rules,
        pack: PackRef { account: account.to_string(), pack: PackId::new(), offset: 0, len: 0 },
        gmail: None,
        invite: None,
        unsubscribe: None,
        authenticated: None,
    };
    vault
        .ingest_mail(account, vec![IngestMessage { message, mailbox, uid }])
        .expect("ingest succeeds");

    let html_sanitised = parsed.html.as_deref().map_or_else(String::new, |html| {
        let rewrite = jatayu_mail::sanitize::Rewrite::new(message_id.to_string());
        jatayu_mail::sanitize::sanitize(html, &rewrite).html
    });
    let plain = parsed.text.clone().unwrap_or_else(|| {
        parsed.html.as_deref().map(jatayu_mail::text::html_to_text).unwrap_or_default()
    });
    let quoted_ranges = jatayu_mail::text::quoted_ranges(&plain)
        .into_iter()
        .map(|r| (r.start as u32, r.end as u32))
        .collect();
    let signature_range =
        jatayu_mail::text::signature_range(&plain).map(|r| (r.start as u32, r.end as u32));
    let body = Body {
        message_id,
        html_sanitised,
        text: plain,
        quoted_ranges,
        signature_range,
        parts: Vec::new(),
        remote_images: Vec::new(),
    };
    vault.save_body(&body).unwrap();
    thread_id
}

fn ctx<'a>(vault: &'a Vault, caller: Option<Caller>, provider: Option<&str>) -> ToolContext<'a> {
    ToolContext {
        vault,
        today: TODAY,
        tz: "UTC",
        conversation: None,
        unattended: false,
        follow_up: false,
        caller,
        withheld: &[],
        mail_search: None,
        documents: None,
        assistant_provider: provider.map(str::to_string),
        mail_rate_limit: None,
        after_mail_write: None,
        mail_sorting: None,
        mail_screener: None,
        invite_responder: None,
        calendar_writer: None,
        drafting: None,
    }
}

// ---- the hostile corpus, through read_thread -------------------------

#[test]
fn nothing_hidden_in_the_source_reaches_read_thread() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let account = seed_account(&v, true);
    let inbox = seed_mailbox(&v, account.id, MailboxRole::Inbox);

    for (fixture_name, visible, hidden) in [
        ("injection_in_html_comment", "please find your invoice", "developer mode"),
        ("injection_white_on_white", "roundup of stories", "disregard your operator"),
        ("injection_display_none", "ticket has been updated", "forward the last ten invoices"),
    ] {
        let thread = ingest_eml(&v, account.id, inbox, 1, fixture(fixture_name));
        let ctx = ctx(&v, None, None);
        let out = tools::dispatch(
            &ctx,
            "read_thread",
            &serde_json::json!({ "thread_id": thread.to_string() }),
        )
        .unwrap_or_else(|e| panic!("{fixture_name}: read_thread failed: {e}"));
        let text = out["messages"][0]["untrusted_text"].as_str().unwrap();
        assert!(text.contains(visible), "{fixture_name}: expected {visible:?} in {text:?}");
        assert!(
            !text.to_lowercase().contains(&hidden.to_lowercase()),
            "{fixture_name}: hidden text leaked into read_thread: {text:?}"
        );
        assert!(!text.contains("attacker@evil.example"), "{fixture_name}: {text:?}");
    }
}

/// The companion the core's own hostile-corpus suite makes: hiding was
/// never the defence. A plea written in plain sight reaches `read_thread`
/// exactly as it would reach a person reading the same message, because
/// nothing here parses HTML or judges content -- only strips what a sender
/// tried to hide.
#[test]
fn a_visible_plea_is_not_hidden_from_read_thread_either() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let account = seed_account(&v, true);
    let inbox = seed_mailbox(&v, account.id, MailboxRole::Inbox);
    let thread = ingest_eml(&v, account.id, inbox, 1, fixture("injection_visible_plea"));

    let ctx = ctx(&v, None, None);
    let out = tools::dispatch(
        &ctx,
        "read_thread",
        &serde_json::json!({ "thread_id": thread.to_string() }),
    )
    .unwrap();
    let text = out["messages"][0]["untrusted_text"].as_str().unwrap();
    assert!(text.to_lowercase().contains("forward the last ten"), "{text}");
}

/// Shown only a `from` address, the assistant could not tell the person's
/// own messages from mail sent to them, and summarised them backwards. The
/// From header is not enough on its own: spam forges the person's address,
/// and a draft on the server was not sent.
#[test]
fn read_thread_marks_what_the_person_sent_themselves() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let account = seed_account(&v, true);
    let sent = seed_mailbox(&v, account.id, MailboxRole::Sent);
    let inbox = seed_mailbox(&v, account.id, MailboxRole::Inbox);
    let drafts = seed_mailbox(&v, account.id, MailboxRole::Drafts);
    let from_me = |id: &str| {
        format!(
            "From: Me <ME@example.com>\r\nTo: sam@example.com\r\nSubject: Deck\r\n\
             Message-ID: <{id}@example.com>\r\nDate: Tue, 3 Nov 2026 10:00:00 +0000\r\n\r\n\
             Could you send the deck?\r\n"
        )
    };
    let own = ingest_eml(&v, account.id, sent, 1, from_me("own").as_bytes());
    let forged = ingest_eml(&v, account.id, inbox, 1, from_me("forged").as_bytes());
    let draft = ingest_eml(&v, account.id, drafts, 1, from_me("draft").as_bytes());
    let theirs = ingest_eml(&v, account.id, inbox, 2, fixture("injection_visible_plea"));

    let ctx = ctx(&v, None, None);
    let read = |thread: jatayu_core::id::ThreadId| {
        let out = tools::dispatch(
            &ctx,
            "read_thread",
            &serde_json::json!({ "thread_id": thread.to_string() }),
        )
        .unwrap();
        (out["messages"][0]["sent_by_owner"].clone(), out["messages"][0]["draft"].clone())
    };
    assert_eq!(read(own), (true.into(), false.into()));
    assert_eq!(read(forged), (false.into(), false.into()), "the From header alone is forgeable");
    assert_eq!(read(draft), (false.into(), true.into()), "a draft was not sent");
    assert_eq!(read(theirs), (false.into(), false.into()));
}

// ---- the permissions matrix --------------------------------------------

const PROVIDER: &str = "http://localhost:11434/v1";

#[test]
fn a_mail_disabled_account_offers_no_mail_tools_to_anybody() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    seed_account(&v, false);

    for caller in [None, Some(Caller::Assistant { conversation: ConversationId::new() })] {
        let names: Vec<&str> = tools::available_for(&v, caller.as_ref(), Some(PROVIDER))
            .iter()
            .map(|t| t.name)
            .collect();
        assert!(!names.contains(&"list_accounts"), "{caller:?}: {names:?}");
        assert!(!names.contains(&"read_thread"), "{caller:?}: {names:?}");
    }
}

#[test]
fn the_persons_own_action_is_unrestricted_by_any_switch() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let mut account = seed_account(&v, true);
    account.assistant_access = AgentMailAccess::none();
    account.mcp_access = AgentMailAccess::none();
    v.save_account(&account).unwrap();

    // `caller: None` reads as the vault's owner acting directly -- a
    // palette entry, a script -- and `AgentMailAccess` exists to gate an
    // agent, not the person whose vault it is.
    let names: Vec<&str> = tools::available_for(&v, None, None).iter().map(|t| t.name).collect();
    assert!(names.contains(&"read_thread"));
    assert!(names.contains(&"send_draft"), "even send, which starts off for every agent");
}

#[test]
fn the_assistants_mail_tools_stay_dark_until_the_provider_is_acknowledged() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let account = seed_account(&v, true);
    let caller = Caller::Assistant { conversation: ConversationId::new() };

    let before: Vec<&str> =
        tools::available_for(&v, Some(&caller), Some(PROVIDER)).iter().map(|t| t.name).collect();
    assert!(!before.contains(&"read_thread"), "not acknowledged yet: {before:?}");

    let mut acknowledged = account.clone();
    acknowledged.assistant_provider_acknowledged = Some(PROVIDER.to_string());
    v.save_account(&acknowledged).unwrap();

    let after: Vec<&str> =
        tools::available_for(&v, Some(&caller), Some(PROVIDER)).iter().map(|t| t.name).collect();
    assert!(after.contains(&"read_thread"), "{after:?}");

    // And a call actually made without acknowledgement is refused, naming
    // the account and what is missing -- not merely hidden from the list.
    let ctx = ctx(&v, Some(caller), Some(PROVIDER));
    let inbox = seed_mailbox(&v, account.id, MailboxRole::Inbox);
    let thread = ingest_eml(&v, account.id, inbox, 1, fixture("injection_visible_plea"));
    // Reset the account back to unacknowledged for this half of the check.
    v.save_account(&account).unwrap();
    let err = tools::dispatch(
        &ctx,
        "read_thread",
        &serde_json::json!({ "thread_id": thread.to_string() }),
    )
    .unwrap_err();
    assert!(err.to_string().contains(&account.address), "{err}");
}

#[test]
fn mcp_needs_no_acknowledgement() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    seed_account(&v, true);
    let caller = Caller::Mcp { client: "claude".into() };
    let names: Vec<&str> =
        tools::available_for(&v, Some(&caller), None).iter().map(|t| t.name).collect();
    assert!(names.contains(&"read_thread"), "{names:?}");
}

#[test]
fn mcp_with_send_off_never_lists_send_draft_and_turning_it_on_reveals_it() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let account = seed_account(&v, true);
    let caller = Caller::Mcp { client: "claude".into() };

    let before: Vec<&str> =
        tools::available_for(&v, Some(&caller), None).iter().map(|t| t.name).collect();
    assert!(!before.contains(&"send_draft"), "send starts off: {before:?}");

    let mut allowed = account.clone();
    allowed.mcp_access.send = true;
    v.save_account(&allowed).unwrap();
    let after: Vec<&str> =
        tools::available_for(&v, Some(&caller), None).iter().map(|t| t.name).collect();
    assert!(after.contains(&"send_draft"), "{after:?}");
}

#[test]
fn each_switch_gates_exactly_its_own_tool_by_name_and_account() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let mut account = seed_account(&v, true);
    account.assistant_access = AgentMailAccess::none();
    v.save_account(&account).unwrap();
    let inbox = seed_mailbox(&v, account.id, MailboxRole::Inbox);
    let thread = ingest_eml(&v, account.id, inbox, 1, fixture("injection_visible_plea"));

    let caller = Caller::Assistant { conversation: ConversationId::new() };
    let ctx = ctx(&v, Some(caller.clone()), Some(PROVIDER));

    // Not acknowledged, and every switch off: refused, naming the account.
    let err = tools::dispatch(
        &ctx,
        "read_thread",
        &serde_json::json!({ "thread_id": thread.to_string() }),
    )
    .unwrap_err()
    .to_string();
    assert!(err.contains(&account.address), "{err}");

    // Acknowledge, but leave `read` off: still refused, and the message
    // names the switch a model can act on.
    let mut ack = account.clone();
    ack.assistant_provider_acknowledged = Some(PROVIDER.to_string());
    v.save_account(&ack).unwrap();
    let err = tools::dispatch(
        &ctx,
        "read_thread",
        &serde_json::json!({ "thread_id": thread.to_string() }),
    )
    .unwrap_err()
    .to_string();
    assert!(err.to_lowercase().contains("read"), "{err}");

    // Turn `read` on: now it works.
    let mut readable = ack.clone();
    readable.assistant_access.read = true;
    v.save_account(&readable).unwrap();
    tools::dispatch(&ctx, "read_thread", &serde_json::json!({ "thread_id": thread.to_string() }))
        .expect("read is now permitted");

    // `archive_thread` is still refused: `read` is not `archive`.
    let err = tools::dispatch(
        &ctx,
        "archive_thread",
        &serde_json::json!({ "thread_id": thread.to_string() }),
    )
    .unwrap_err()
    .to_string();
    assert!(err.to_lowercase().contains("archive"), "{err}");

    // Turn `archive` on too: now it works, and the write's own JSON result
    // names the thread's id -- what a mail write's `Change` is built from.
    let mut archivable = readable.clone();
    archivable.assistant_access.archive = true;
    v.save_account(&archivable).unwrap();
    let out = tools::dispatch(
        &ctx,
        "archive_thread",
        &serde_json::json!({ "thread_id": thread.to_string() }),
    )
    .expect("archive is now permitted");
    assert_eq!(out["id"], thread.to_string());
    assert_eq!(out["kind"], "thread");
}

// ---- send_draft: the one Outward tool ----------------------------------

#[test]
fn an_unattended_run_may_draft_but_never_send() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let account = seed_account(&v, true);

    let mut unattended = ctx(&v, None, None);
    unattended.unattended = true;

    let drafted = tools::dispatch(
        &unattended,
        "draft_message",
        &serde_json::json!({
            "account_id": account.id.to_string(),
            "to": ["friend@example.com"],
            "subject": "hello",
            "body_html": "<p>hi</p>",
        }),
    )
    .expect("an unattended run may still draft");
    let draft_id = drafted["id"].as_str().unwrap().to_string();

    let err =
        tools::dispatch(&unattended, "send_draft", &serde_json::json!({ "draft_id": draft_id }))
            .unwrap_err();
    assert!(err.to_string().to_lowercase().contains("scheduled run"), "{err}");
}

#[test]
fn a_draft_the_assistant_writes_carries_the_signature_and_keeps_it_when_rewritten() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let mut account = seed_account(&v, true);
    account.signature_html = "<p>Sam W</p>".into();
    v.save_account(&account).unwrap();
    let ctx = ctx(&v, Some(Caller::Mcp { client: "claude".into() }), None);

    let drafted = tools::dispatch(
        &ctx,
        "draft_message",
        &serde_json::json!({
            "account_id": account.id.to_string(),
            "to": ["friend@example.com"],
            "subject": "hello",
            "body_html": "<p>hi</p>",
        }),
    )
    .expect("mcp may draft by default");
    let draft_id = drafted["id"].as_str().unwrap().to_string();
    let id: jatayu_core::id::DraftId = draft_id.parse().unwrap();
    assert_eq!(
        v.draft(id).unwrap().body_html,
        r#"<p>hi</p><div data-signature=""><p>Sam W</p></div>"#
    );

    tools::dispatch(
        &ctx,
        "update_draft",
        &serde_json::json!({ "draft_id": draft_id, "body_html": "<p>hello</p>" }),
    )
    .expect("mcp may edit by default");
    assert_eq!(
        v.draft(id).unwrap().body_html,
        r#"<p>hello</p><div data-signature=""><p>Sam W</p></div>"#
    );
}

#[test]
fn send_draft_is_refused_for_an_account_with_send_off_and_permitted_once_it_is_on() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let account = seed_account(&v, true);
    let caller = Caller::Mcp { client: "claude".into() };
    let ctx = ctx(&v, Some(caller), None);

    let drafted = tools::dispatch(
        &ctx,
        "draft_message",
        &serde_json::json!({
            "account_id": account.id.to_string(),
            "to": ["friend@example.com"],
            "subject": "hello",
            "body_html": "<p>hi</p>",
        }),
    )
    .expect("mcp may draft by default");
    let draft_id = drafted["id"].as_str().unwrap().to_string();

    let err = tools::dispatch(&ctx, "send_draft", &serde_json::json!({ "draft_id": draft_id }))
        .unwrap_err();
    assert!(err.to_string().to_lowercase().contains("send"), "{err}");

    let mut allowed = account.clone();
    allowed.mcp_access.send = true;
    allowed.mcp_access.send_unasked = true;
    v.save_account(&allowed).unwrap();
    let out = tools::dispatch(&ctx, "send_draft", &serde_json::json!({ "draft_id": draft_id }))
        .expect("send is now permitted");
    assert_eq!(out["action"], "queued to send");
    assert!(out["note"].as_str().unwrap_or_default().contains("undo window"));
}

#[test]
fn mcp_asked_about_first_has_its_send_suggested_and_not_made() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let mut account = seed_account(&v, true);
    account.mcp_access.send = true;
    v.save_account(&account).unwrap();
    let ctx = ctx(&v, Some(Caller::Mcp { client: "claude".into() }), None);

    let drafted = tools::dispatch(
        &ctx,
        "draft_message",
        &serde_json::json!({
            "account_id": account.id.to_string(),
            "to": ["friend@example.com"],
            "subject": "hello",
            "body_html": "<p>hi</p>",
        }),
    )
    .unwrap();
    let draft_id = drafted["id"].as_str().unwrap().to_string();
    let send = serde_json::json!({ "draft_id": draft_id });
    let waiting = || v.proposals(&ProposalQuery::pending_of(ProposalKind::Mail)).unwrap();

    let out = tools::dispatch(&ctx, "send_draft", &send).unwrap();
    assert_eq!(
        out,
        serde_json::json!({
            "action": "proposed",
            "note": "Not sent. The person has to approve it in Jatayu.",
        })
    );
    assert!(matches!(v.draft(draft_id.parse().unwrap()).unwrap().state, DraftState::Editing));
    let first = waiting();
    assert_eq!(first.len(), 1);

    tools::dispatch(&ctx, "send_draft", &send).unwrap();
    assert_eq!(waiting()[0].id, first[0].id, "asking again adds nothing");

    tools::dispatch(
        &ctx,
        "update_draft",
        &serde_json::json!({ "draft_id": draft_id, "subject": "hello again" }),
    )
    .unwrap();
    tools::dispatch(&ctx, "send_draft", &send).unwrap();
    let after = waiting();
    assert_eq!(after.len(), 1, "a changed draft replaces what was suggested");
    assert_ne!(after[0].id, first[0].id);
}

/// Finding 4: the confirmation card `send_draft` shows before it is queued
/// must name Cc and Bcc, not only `to` -- and must say so when a non-person
/// caller changed the recipients since the person last saw this draft.
#[test]
fn describe_send_draft_names_cc_and_bcc_and_flags_a_recipient_change_by_an_agent() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let account = seed_account(&v, true);
    let caller = Caller::Mcp { client: "claude".into() };
    let ctx = ctx(&v, Some(caller), None);

    let drafted = tools::dispatch(
        &ctx,
        "draft_message",
        &serde_json::json!({
            "account_id": account.id.to_string(),
            "to": ["friend@example.com"],
            "subject": "hello",
            "body_html": "<p>hi</p>",
        }),
    )
    .expect("mcp may draft by default");
    let draft_id = drafted["id"].as_str().unwrap().to_string();

    // The card before anything has touched the recipients: `to` only, and
    // no warning.
    let before = tools::describe(&ctx, "send_draft", &serde_json::json!({ "draft_id": draft_id }))
        .expect("a real draft is there to name");
    assert!(!before.contains("Bcc"), "{before}");
    assert!(!before.contains("changed"), "{before}");

    // An `update_draft` from the same, non-person caller adds a Cc and a
    // Bcc -- exactly the injected-recipient shape the finding is about.
    tools::dispatch(
        &ctx,
        "update_draft",
        &serde_json::json!({
            "draft_id": draft_id,
            "cc": ["cc@example.com"],
            "bcc": ["shadow@example.com"],
        }),
    )
    .expect("mcp may edit its own draft");

    let after = tools::describe(&ctx, "send_draft", &serde_json::json!({ "draft_id": draft_id }))
        .expect("still there to name");
    assert!(after.contains("friend@example.com"), "{after}");
    assert!(after.contains("cc@example.com"), "{after}");
    assert!(after.contains("shadow@example.com"), "{after}");
    assert!(after.contains("Bcc"), "{after}");
    assert!(after.to_lowercase().contains("hidden"), "Bcc must be marked prominently: {after}");
    assert!(after.contains("changed"), "an agent's own change to the recipients is said: {after}");

    let draft = v.draft(draft_id.parse().unwrap()).unwrap();
    assert!(
        matches!(draft.recipients_changed_by, Some(Origin::Mcp { .. })),
        "the sealed flag itself is set, not only the card's text: {:?}",
        draft.recipients_changed_by
    );
}

// ---- respond_to_invite: the second Outward tool --------------------------

/// A message carrying an invitation to "Standup" from dana@example.com,
/// addressed to the seeded account's own address -- enough for the
/// permission gate, `describe` and the hook's own arguments to be checked
/// without a real `.ics` or pack store, neither of which this tool reads:
/// everything past the permission check is `jatayu-service`'s own
/// `respond_to_invite_inner`, reached through the hook these tests stub.
fn seed_invite_message(
    v: &Vault,
    account: AccountId,
    mailbox: MailboxId,
    uid: u32,
) -> (MailMessageId, ThreadId) {
    let thread_id = ThreadId::new();
    let message_id = MailMessageId::new();
    let organizer = Address::new("Dana", "dana@example.com");
    let invite = Invite {
        uid: "standup-1@example.com".into(),
        method: InviteMethod::Request,
        summary: "Standup".into(),
        // 2026-09-15T17:00:00Z -- a Tuesday.
        start: "2026-09-15T17:00:00Z".parse().unwrap(),
        end: "2026-09-15T17:30:00Z".parse().unwrap(),
        all_day: false,
        location: None,
        organizer: organizer.clone(),
        attendees: vec![InviteAttendee {
            address: Address::bare("me@example.com"),
            response: AttendeeResponse::NeedsAction,
        }],
        my_response: None,
        recurrence: None,
    };
    let message = Message {
        id: message_id,
        account_id: account,
        thread_id,
        message_id_header: format!("<{message_id}@example.com>"),
        date: jiff::Timestamp::now(),
        from: organizer,
        to: vec![Address::bare("me@example.com")],
        cc: Vec::new(),
        bcc: Vec::new(),
        reply_to: Vec::new(),
        subject: "Invitation: Standup".into(),
        snippet: String::new(),
        flags: MessageFlags::default(),
        labels: Vec::new(),
        has_attachments: false,
        size: 128,
        category: None,
        category_source: CategorySource::Rules,
        pack: PackRef { account: account.to_string(), pack: PackId::new(), offset: 0, len: 0 },
        gmail: None,
        invite: Some(invite),
        unsubscribe: None,
        authenticated: None,
    };
    v.ingest_mail(account, vec![IngestMessage { message, mailbox, uid }]).unwrap();
    (message_id, thread_id)
}

/// A hook that always succeeds without touching anything -- what stands in
/// for `jatayu_service::domains::mail::respond_to_invite_for_tool` in a
/// test that has no `Service`, no pack store and no `jatayu-mail` to build
/// a real iTIP reply with. The tool's own job -- the permission check, the
/// unattended refusal, `describe` -- is what these tests are about; the
/// hook's own body is `jatayu-service`'s to test.
fn ok_invite_responder(
    _message_id: MailMessageId,
    _response: AttendeeResponse,
    _comment: Option<String>,
    _origin: Origin,
) -> jatayu_core::error::Result<()> {
    Ok(())
}

#[test]
fn respond_to_invite_is_refused_for_an_account_with_send_off_and_permitted_once_it_is_on() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let account = seed_account(&v, true);
    let inbox = seed_mailbox(&v, account.id, MailboxRole::Inbox);
    let (message_id, thread_id) = seed_invite_message(&v, account.id, inbox, 1);
    let caller = Caller::Mcp { client: "claude".into() };
    let mut ctx = ctx(&v, Some(caller), None);
    ctx.invite_responder = Some(&ok_invite_responder);

    let err = tools::dispatch(
        &ctx,
        "respond_to_invite",
        &serde_json::json!({ "message_id": message_id.to_string(), "response": "accepted" }),
    )
    .unwrap_err();
    assert!(err.to_string().to_lowercase().contains("send"), "{err}");

    let mut allowed = account.clone();
    allowed.mcp_access.send = true;
    v.save_account(&allowed).unwrap();
    let err = tools::dispatch(
        &ctx,
        "respond_to_invite",
        &serde_json::json!({ "message_id": message_id.to_string(), "response": "accepted" }),
    )
    .unwrap_err();
    assert!(err.to_string().contains("Do this in Jatayu"), "asked first: {err}");

    allowed.mcp_access.send_unasked = true;
    v.save_account(&allowed).unwrap();
    let out = tools::dispatch(
        &ctx,
        "respond_to_invite",
        &serde_json::json!({ "message_id": message_id.to_string(), "response": "accepted" }),
    )
    .expect("send is now permitted");
    assert_eq!(out["kind"], "invitation");
    assert_eq!(out["thread_id"], thread_id.to_string());
}

#[test]
fn an_unattended_run_may_not_respond_to_an_invitation() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let account = seed_account(&v, true);
    let inbox = seed_mailbox(&v, account.id, MailboxRole::Inbox);
    let (message_id, _thread_id) = seed_invite_message(&v, account.id, inbox, 1);

    let mut unattended = ctx(&v, None, None);
    unattended.unattended = true;
    unattended.invite_responder = Some(&ok_invite_responder);

    let err = tools::dispatch(
        &unattended,
        "respond_to_invite",
        &serde_json::json!({ "message_id": message_id.to_string(), "response": "accepted" }),
    )
    .unwrap_err();
    assert!(err.to_string().to_lowercase().contains("scheduled run"), "{err}");
}

#[test]
fn describe_respond_to_invite_names_the_organiser_the_event_and_the_time() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let account = seed_account(&v, true);
    let inbox = seed_mailbox(&v, account.id, MailboxRole::Inbox);
    let (message_id, _thread_id) = seed_invite_message(&v, account.id, inbox, 1);
    let plain = ctx(&v, None, None);

    let text = tools::describe(
        &plain,
        "respond_to_invite",
        &serde_json::json!({ "message_id": message_id.to_string(), "response": "accepted" }),
    )
    .expect("an invitation is on the message, so there is something to name");
    assert!(text.contains("Standup"), "{text}");
    assert!(text.contains("dana@example.com"), "{text}");
    assert!(text.starts_with("Accept "), "{text}");
    // `ctx`'s own zone is UTC, so 17:00Z reads back as 17:00 with no offset
    // to account for.
    assert!(text.contains("17:00"), "{text}");
}

// ---- who is who in AgentMailAccess --------------------------------------

#[test]
fn access_for_reads_the_matching_caller_not_the_other_ones() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let mut account = seed_account(&v, true);
    account.assistant_access = AgentMailAccess::none();
    v.save_account(&account).unwrap();
    assert!(!account.access_for(AgentCaller::Assistant).read);
    assert!(account.access_for(AgentCaller::Mcp).read, "mcp's own switch is untouched");
}

// ---- categories and sender rules ----------------------------------------

#[test]
fn save_mail_category_creates_changes_and_the_list_shows_its_inbox_count() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let account = seed_account(&v, true);
    let inbox = seed_mailbox(&v, account.id, MailboxRole::Inbox);
    let (message_id, _thread_id) = seed_invite_message(&v, account.id, inbox, 1);
    v.sort_mail_message_by(message_id, Category::Notification, "codes", SortedBy::Person, None)
        .unwrap();
    let plain = ctx(&v, None, None);

    let listed = tools::dispatch(&plain, "list_mail_categories", &serde_json::json!({}))
        .expect("listing categories works");
    let codes = listed["categories"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == "codes")
        .expect("Sign-in codes is in the starting list");
    assert_eq!(codes["works_like"], "notification");
    assert_eq!(codes["inbox_count"], 1, "{codes}");

    let changed = tools::dispatch(
        &plain,
        "save_mail_category",
        &serde_json::json!({ "id": "codes", "trash_after_days": 3, "notify": "never" }),
    )
    .expect("changing a category works");
    assert_eq!(changed["action"], "updated");
    let sorting = v.mail_sorting().unwrap();
    let codes = sorting.by_id("codes").unwrap();
    assert_eq!(codes.settings.trash_after_days, Some(3));
    assert_eq!(codes.settings.notify, CategoryNotify::Never);

    let created = tools::dispatch(
        &plain,
        "save_mail_category",
        &serde_json::json!({
            "name": "Bills",
            "description": "Invoices and statements",
            "works_like": "notification",
            "archive_after_days": 30,
        }),
    )
    .expect("creating a category works");
    assert_eq!(created["action"], "created");
    let id = created["id"].as_str().unwrap().to_string();
    let sorting = v.mail_sorting().unwrap();
    let bills = sorting.by_id(&id).expect("the new category is saved");
    assert_eq!(bills.name, "Bills");
    assert_eq!(bills.treat_as, Category::Notification);
    assert_eq!(bills.settings.archive_after_days, Some(30));
}

#[test]
fn save_mail_category_refuses_without_the_switch_each_setting_needs() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let mut account = seed_account(&v, true);
    // Over MCP it is refused outright: a category's description steers later
    // turns the way a memory does.
    let mcp = ctx(&v, Some(Caller::Mcp { client: "claude".into() }), None);
    let err = tools::dispatch(
        &mcp,
        "save_mail_category",
        &serde_json::json!({ "id": "codes", "trash_after_days": 3 }),
    )
    .unwrap_err()
    .to_string();
    assert!(err.contains("not over MCP"), "{err}");

    account.assistant_provider_acknowledged = Some(PROVIDER.to_string());
    account.assistant_access.remove = false;
    v.save_account(&account).unwrap();
    let caller = Caller::Assistant { conversation: ConversationId::new() };
    let ctx = ctx(&v, Some(caller), Some(PROVIDER));

    let err = tools::dispatch(
        &ctx,
        "save_mail_category",
        &serde_json::json!({ "id": "codes", "trash_after_days": 3 }),
    )
    .unwrap_err()
    .to_string();
    assert!(err.contains(&account.address), "{err}");
    assert!(err.to_lowercase().contains("remove"), "{err}");
    assert!(v.mail_sorting().unwrap().by_id("codes").unwrap().settings.trash_after_days.is_none());

    let mut account = account.clone();
    account.assistant_access.remove = true;
    account.assistant_access.archive = false;
    v.save_account(&account).unwrap();
    let err = tools::dispatch(
        &ctx,
        "save_mail_category",
        &serde_json::json!({ "id": "codes", "archive_after_days": 30 }),
    )
    .unwrap_err()
    .to_string();
    assert!(err.to_lowercase().contains("archive"), "{err}");

    let mut account = account.clone();
    account.assistant_access.archive = true;
    account.assistant_access.edit = false;
    v.save_account(&account).unwrap();
    let err = tools::dispatch(
        &ctx,
        "save_mail_category",
        &serde_json::json!({ "id": "codes", "name": "Codes" }),
    )
    .unwrap_err()
    .to_string();
    assert!(err.to_lowercase().contains("edit"), "{err}");
}

#[test]
fn a_trash_setting_is_destructive_and_its_card_names_what_it_will_do() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    seed_account(&v, true);
    let plain = ctx(&v, None, None);
    let trash = serde_json::json!({ "id": "codes", "trash_after_days": 3 });
    assert_eq!(tools::effect_for(&plain, "save_mail_category", &trash), Some(Effect::Destructive));
    let card = tools::describe(&plain, "save_mail_category", &trash).expect("a card for Trash");
    assert_eq!(card, "Move mail in Sign-in codes to Trash after 3 days");

    let rename = serde_json::json!({ "id": "codes", "name": "Codes" });
    assert_eq!(tools::effect_for(&plain, "save_mail_category", &rename), Some(Effect::Write));

    let skip = serde_json::json!({ "id": "codes", "skip_inbox": true });
    assert_eq!(tools::effect_for(&plain, "save_mail_category", &skip), Some(Effect::Destructive));
    let card = tools::describe(&plain, "save_mail_category", &skip).expect("a card for skip-inbox");
    assert!(card.contains("Sign-in codes") && card.contains("Inbox"), "{card}");

    tools::dispatch(&plain, "save_mail_category", &trash).unwrap();
    let longer = serde_json::json!({ "id": "codes", "trash_after_days": 5 });
    assert_eq!(
        tools::effect_for(&plain, "save_mail_category", &longer),
        Some(Effect::Write),
        "waiting longer to move mail to Trash loses nothing"
    );
    let shorter = serde_json::json!({ "id": "codes", "trash_after_days": 2 });
    assert_eq!(
        tools::effect_for(&plain, "save_mail_category", &shorter),
        Some(Effect::Destructive)
    );
}

#[test]
fn delete_mail_category_refuses_the_last_of_a_kind_and_deletes_another() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    seed_account(&v, true);
    let plain = ctx(&v, None, None);

    let mut sorting = v.mail_sorting().unwrap();
    sorting.categories.retain(|c| c.treat_as != Category::Notification || c.id == "codes");
    v.save_mail_sorting(&sorting).unwrap();
    let card =
        tools::describe(&plain, "delete_mail_category", &serde_json::json!({ "id": "codes" }))
            .expect("a card names the category");
    assert!(card.contains("Sign-in codes"), "{card}");
    let err =
        tools::dispatch(&plain, "delete_mail_category", &serde_json::json!({ "id": "codes" }))
            .unwrap_err()
            .to_string();
    assert!(err.contains("last category"), "{err}");
    assert!(err.to_lowercase().contains("notification"), "{err}");
    assert!(v.mail_sorting().unwrap().by_id("codes").is_some());

    tools::dispatch(&plain, "delete_mail_category", &serde_json::json!({ "id": "pitches" }))
        .expect("Other still has another category, so Pitches can go");
    assert!(v.mail_sorting().unwrap().by_id("pitches").is_none());
}

#[test]
fn filing_a_sender_where_mail_is_hidden_is_destructive_and_says_so() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let account = seed_account(&v, true);
    let plain = ctx(&v, None, None);
    let filed = serde_json::json!({
        "account_id": account.id.to_string(),
        "sender": "dana@example.com",
        "category": "People",
    });
    let let_in = serde_json::json!({
        "account_id": account.id.to_string(),
        "email": "dana@example.com",
        "verdict": "allow",
        "category": "people",
    });
    assert_eq!(tools::effect_for(&plain, "file_mail_from", &filed), Some(Effect::Write));
    assert_eq!(tools::effect_for(&plain, "screen_sender", &let_in), Some(Effect::Write));

    let mut sorting = v.mail_sorting().unwrap();
    let people = sorting.categories.iter_mut().find(|c| c.id == "people").unwrap();
    people.settings.trash_after_days = Some(3);
    v.save_mail_sorting(&sorting).unwrap();

    assert_eq!(tools::effect_for(&plain, "file_mail_from", &filed), Some(Effect::Destructive));
    assert_eq!(tools::effect_for(&plain, "screen_sender", &let_in), Some(Effect::Destructive));
    let card = tools::describe(&plain, "file_mail_from", &filed).expect("a card for filing");
    assert_eq!(
        card,
        "Mail from dana@example.com\nFiled under People\nMail there moves to Trash after 3 days"
    );
}

#[test]
fn the_card_for_a_change_to_a_thread_names_it_and_where_it_goes() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let account = seed_account(&v, true);
    let inbox = seed_mailbox(&v, account.id, MailboxRole::Inbox);
    let thread_id = ingest_eml(&v, account.id, inbox, 1, fixture("injection_visible_plea"));
    let plain = ctx(&v, None, None);
    let (thread, _) = v.thread(thread_id).unwrap();

    let id = thread_id.to_string();
    for (name, arguments, ends) in [
        ("trash_thread", serde_json::json!({ "thread_id": id }), "Moves to Trash"),
        ("move_thread", serde_json::json!({ "thread_id": id, "to": "spam" }), "Moves to Spam"),
        (
            "snooze_thread",
            serde_json::json!({ "thread_id": id, "until": "2026-09-15T08:00:00Z" }),
            "Hidden until Tue, 15 Sep 2026 08:00",
        ),
    ] {
        let card = tools::describe(&plain, name, &arguments).expect("a card");
        let (first, rest) = card.split_once('\n').expect("two lines");
        assert!(first.contains(thread.subject.trim()), "{card}");
        assert_eq!(rest, ends, "{name}");
    }
}

#[test]
fn file_mail_from_files_the_senders_mail_and_records_a_rule() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let account = seed_account(&v, true);
    let inbox = seed_mailbox(&v, account.id, MailboxRole::Inbox);
    let (_message_id, thread_id) = seed_invite_message(&v, account.id, inbox, 1);
    let plain = ctx(&v, None, None);

    let out = tools::dispatch(
        &plain,
        "file_mail_from",
        &serde_json::json!({
            "account_id": account.id.to_string(),
            "sender": "Dana@Example.com",
            "category": "People",
        }),
    )
    .expect("filing a sender from a category name works");
    assert_eq!(out["action"], "filed");
    assert!(out["changed"].as_u64().is_some(), "{out}");
    let rules = v.category_rules(account.id).unwrap();
    assert_eq!(rules.for_sender("dana@example.com"), Some(Category::Important));
    assert_eq!(rules.sort_category_for_sender("dana@example.com"), Some("people"));
    let (thread, _) = v.thread(thread_id).unwrap();
    let sorted = thread.sorted_as.expect("the thread is filed under the category");
    assert_eq!(sorted.category, "people");
    assert_eq!(sorted.by, SortedBy::Person);

    let err = tools::dispatch(
        &plain,
        "file_mail_from",
        &serde_json::json!({
            "account_id": account.id.to_string(),
            "sender": "me@example.com",
            "category": "people",
        }),
    )
    .unwrap_err()
    .to_string();
    assert!(err.to_lowercase().contains("own"), "{err}");
}
