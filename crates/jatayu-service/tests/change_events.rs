//! Phase 0.4 of `docs/plans/architecture-refactor.md`: the change events
//! each command -- and each assistant tool, and the scheduler's own tick --
//! actually emits, pinned.
//!
//! "The one rule" that plan states is that a refactor may not change "the
//! number, kind, ids or origin of change events". Phase 7 is explicitly
//! named as the risk this net exists to catch: it moves the nine
//! hand-written `events().changed(..)` calls in `domains/`, and the
//! scheduler's own, behind one emitter. That is exactly the kind of change
//! that looks safe and silently drops, doubles or reorders an event -- so
//! this test drives every offline-reachable write, in a fixed order, and
//! snapshots what came out the other side: `(command or tool, [(kind, op, id
//! present?, ids.len, origin), ...])`, in the order it happened.
//!
//! Deliberately *not* what surface.rs's `placeholder` does: a generic value
//! that merely satisfies a type is enough to prove a command's signature
//! agrees with its struct, but it is not enough to make a write actually
//! land -- a `save_task` with a made-up `projectId` fails before anything is
//! touched. So this seeds real records first, mostly through the very
//! `new_*`/`save_*` command pairs the interface itself uses (`new_journal`
//! then `save_journal`, and so on), and only reaches for the vault directly
//! where there is no command that mints the thing a later command needs --
//! a `Thread`, which only exists as the aggregate `MailStore::ingest`
//! computes, or an `Account`, which nothing but a real sign-in otherwise
//! creates.
//!
//! # What is skipped, and why
//!
//! Only a write command that can complete against a plain, unlocked, offline
//! vault is run here. Skipped, each for a reason that would not change by
//! trying harder in this test file, are:
//!
//! - **OAuth**: `begin_oauth_sign_in`, `cancel_oauth_sign_in`,
//!   `attach_oauth_sign_in` -- a loopback redirect to a real provider.
//! - **A real account's own sync**: `sync_account` (starts a supervised sync
//!   task against a real IMAP/Gmail/Graph server).
//! - **A remote calendar**: `sync_calendar`, `sync_due_calendars`,
//!   `subscribe_calendar`, `subscribe_account_calendar` -- each fetches a
//!   feed over the network. (`import_calendar` is *not* skipped: it parses
//!   ICS text the caller already has in hand, no socket involved.)
//! - **Fetching something remote**: `fetch_attachment` (a real synced pack),
//!   `fetch_image` (an HTTP request), `fetch_full_article` (the page a story
//!   links to).
//! - **The Feed over the network**: following a web address or Hacker News
//!   looks the address up and fetches its icon, and refreshing either goes
//!   to the network. `add_news_source` and `refresh_news` are run against a
//!   newsletter source instead, which asks only the mail index; the OPML
//!   import fetches nothing at all.
//! - **Money over the network**: `start_bank_link` and `check_bank_link`
//!   ask Plaid for a Hosted Link session and how it stands, and
//!   `delete_bank_link` and `sync_bank_links` against a real link tell Plaid
//!   to forget it and ask it for transactions. The bank the Money section
//!   renames is seeded straight into the vault instead, as a finished link
//!   stores it, and is never synced or disconnected. (`sync_bank_links` is
//!   *not* skipped: run before any bank exists, it has nothing to ask
//!   Plaid, answers `[]`, and still announces its `change:`.)
//! - **Health, the three that cannot be offline**: `import_apple_health` and
//!   `import_apple_health_file` read an export on a thread of their own and
//!   raise their own changes whenever it ends, which this capture would race,
//!   and `extract_health_document` asks the large model to read the
//!   document. (`cancel_apple_import` is *not*
//!   skipped: with no import running it answers `false` and still announces
//!   its `change:`.)
//! - **`respond_to_invite`**: needs a message carrying a real,
//!   ICS-bearing invite written into the local pack store -- more raw-byte
//!   plumbing than this net is trying to buy -- and its own reply queues an
//!   outbound send.
//! - **A model download**: `download_speech_model` (a real ~40MB fetch),
//!   `download_decision_model` (a real 1-4 GB one), `download_voice_model`
//!   (a real ~130MB fetch) and `download_image_model` (a real multi-GB fetch
//!   of the picture weights, or the inference program).
//!   `cancel_speech_model_download`, `cancel_decision_model_download`,
//!   `cancel_voice_model_download` and `cancel_image_model_download` are
//!   *not* skipped: cancelling a download that was never started is a
//!   harmless, fully local no-op, and its `change:` still fires.
//! - **The meeting-notes pipeline**: `begin_recording` refuses outright
//!   unless the configured transcriber's speech kit is genuinely present on
//!   disk (see `tests/meetings_spool.rs`'s own doc on exactly this).
//!   `finish_recording` and `retry_recording` move a seeded recording into
//!   that same pipeline, which continues as *detached background work* once
//!   the call returns -- driving it deeper here would mean this test's own
//!   event capture racing that background task, which is precisely the
//!   nondeterminism this net must not have. `enrol_voice` needs the speech
//!   kit to turn PCM into an embedding, and `name_speaker` needs a
//!   transcript, which only a finished recording produces.
//!   (`append_recording_chunk` is *not* skipped: it only spools bytes
//!   against an already-`Recording`-stage row seeded directly, the same way
//!   `tests/meetings_spool.rs` does.)
//! - **`answer_job`**: returns at once and spawns the follow-up turn onto the
//!   runtime, which needs a model and raises its own changes whenever it ends
//!   -- a background task this test's capture would race, which is what it
//!   must not do. `tests/jobs_commands.rs` runs it against a scripted model.
//!   (`start_research`, `cancel_job`, `delete_job` and `mark_jobs_seen` are
//!   *not* skipped: they only write records, and the worker that would pick
//!   a queued job up is not running in a test.)
//! - **Helpers on a connection**: `follow_helpers` follows a connection
//!   whose server said it runs helpers (a Paseo daemon), which only checking
//!   a live server learns, and `answer_notice` completes only for a helper's
//!   notice, whose answer goes to that server -- every other notice is
//!   answered where it was asked, and refuses. `tests/notices_commands.rs`
//!   runs both as far as an offline vault lets them. (`mark_notices_seen` is
//!   *not* skipped: it runs against a notice recorded in the router's log,
//!   and announces nothing.)
//! - **`send_message`**: `streams: true`, and therefore unreachable through
//!   `Service::call` at all -- see `tests/call.rs`'s
//!   `a_streaming_command_cannot_be_called_for_a_value`. The assistant's own
//!   write path is still covered here, through `run_tool` and through the
//!   scheduler's execution of a due routine below.
//!
//! Every assistant write *tool* that exists is run, offline: none of the 28
//! need anything this list above does not already avoid.
//!
//! # Determinism
//!
//! Everything here runs on one task, awaited in a fixed order, against a
//! handful of freshly created temp-directory vaults -- there is no timer, no
//! real socket and no background task left uncollected by the time this
//! test's assertions run, which is what makes running it three times in a
//! row byte-identical. Two places background work could race this test's
//! own capture, and both are why this file is careful rather than simpler:
//!
//! - The meeting-notes pipeline past `finish_recording` -- skipped above.
//! - `save_account_password` on a mail-enabled account starts a real sync
//!   task (`crate::mail::sync::wiring::ensure_account_task`). Starting one is
//!   synchronous and harmless -- `Supervisor::start` raises its own
//!   `backgroundTask` change inline, before the task is even spawned -- but
//!   that task's eventual *completion* runs on a separately spawned future
//!   and raises a second `backgroundTask` change whenever the runtime gets
//!   to it, which is not a promise this test can keep pinned to one place
//!   in the order. An earlier version of this file learned that the hard
//!   way: it passed locally and then failed on a bare rerun, with the same
//!   two events present but reordered. The fix is below, not a skip: the
//!   account this test runs `save_account`/`save_account_password`/
//!   `set_agent_access` against never carries mail, and a *second* account
//!   -- seeded straight into the vault, never through a command -- is what
//!   every mail command and mail tool below actually uses. Nothing in this
//!   test ever asks the supervisor to start a sync, so there is nothing
//!   left for it to finish.
//! - `unlock` starts the Feed's refresher (`crate::news::ensure_task`). Its
//!   start is the same synchronous `backgroundTask` change, and is pinned in
//!   the snapshot under `unlock`. It does not finish: its first pass finds no
//!   source to fetch and it then sleeps for up to a minute, far longer than
//!   this test runs -- so the sources the Feed section imports are never
//!   fetched, and nothing it does can land between two of this test's rows.
//!   The files task's start is pinned there too. It is on a vault with no
//!   files folder, so its passes find nothing to do and announce nothing.
//! - A file that is added is read and drawn *after* its command has
//!   answered, on a background job that then announces what it finished.
//!   Those commands run through `run_settled`, which waits for the job
//!   (`jatayu_service::files::settled`) before taking the events, so the
//!   command's own change and the job's come in an order the scheduler has
//!   no say in.
//!
//! To accept a change: `UPDATE_SURFACE=1 cargo test -p jatayu-service
//! --test change_events`.

#[allow(dead_code)]
mod support;

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use base64::Engine;
use jatayu_assistant::tools::Effect;
use jatayu_core::LessonId;
use jatayu_core::account::{Account, Provider};
use jatayu_core::id::{
    AllergyId, BodyCheckinId, DoseId, FoodId, HealthEntryId, HealthSourceId, LabResultId,
    MailMessageId, MailboxId, MealId, MedicationId, NewsSourceId, NoteId, PackId, PracticeItemId,
    StoryId, ThreadId, WorkoutId,
};
use jatayu_core::learning::{Change as LineChange, Learnable, Lesson, LessonChange, Rewrite};
use jatayu_core::library::Kind;
use jatayu_core::mail::{Address, CategorySource, Mailbox, MailboxRole, Message, MessageFlags};
use jatayu_core::meeting::{LeftOutStep, MeetingSettings, Recording, Stage};
use jatayu_core::money::{
    AccessToken, BankLink, CategoryKind, LinkProvider, MoneyCategory, MoneyRule, PlaidEnvironment,
};
use jatayu_core::news::{CriterionSuggestion, Story};
use jatayu_core::packstore::PackRef;
use jatayu_core::practice::{
    CaseMode, GapPart, GapQuestion, PracticeBody, PracticeCase, PracticeContent, PracticeGaps,
    PracticeItem, PracticeOrigin, PracticePhase, PracticeQuestion, PracticeSet, Rung, SetCard,
    SetFrom, SetLine, SetPart, SetStage,
};
use jatayu_core::proposal::{Payload, ProposedRecord};
use jatayu_core::routine::Trigger;
use jatayu_core::screentime::{ScreenApp, ScreenCategory, ScreenTimeSettings, SpanKind};
use jatayu_core::store::mail::IngestMessage;
use jatayu_core::{AgentSettings, Note, Profile, Proposal};
use jatayu_service::Service;
use jatayu_service::command;
use jatayu_service::ctx::Ctx;
use jatayu_service::events::{Change, EventSink};
use jatayu_service::scheduler;
use jatayu_service::supervisor::TaskState;
use jiff::{SignedDuration, Timestamp};
use serde_json::{Value, json};

/// Three lines in force for the day's plan, as version 1.
fn seed_lessons(vault: &jatayu_core::Vault) {
    let now = Timestamp::now();
    let lines: Vec<Lesson> = ["Focus in the morning", "Short sessions", "Nothing after six"]
        .into_iter()
        .map(|text| Lesson {
            id: LessonId::new(),
            text: text.into(),
            why: "You moved them.".into(),
            since: now,
            cases: Vec::new(),
            from: Vec::new(),
        })
        .collect();
    let changes = lines
        .iter()
        .map(|line| LessonChange {
            kind: LineChange::New,
            before: Vec::new(),
            after: Some(line.clone()),
            said: line.text.clone(),
            why: line.why.clone(),
            undone_at: None,
        })
        .collect();
    vault
        .change_learned(Learnable::DayPlan, |learned| {
            learned.offer(Rewrite { lines, changes, same: 0 }, None, now);
            assert!(learned.tell(now, now));
            Ok(())
        })
        .unwrap();
}

/// A meeting with one step left in its notes, and the id of its note.
fn seed_left_out_step(vault: &jatayu_core::Vault) -> NoteId {
    let note = NoteId::new();
    let mut recording = Recording::new("Planning", None, jatayu_core::TemplateId::new());
    recording.note_id = Some(note);
    recording.stage = Stage::Done;
    recording.left_out.push(LeftOutStep {
        id: 1,
        words: "Send the agenda".into(),
        title: "Send the agenda".into(),
        due: None,
        line: LessonId::new(),
        line_text: "Leave agendas in the notes".into(),
        at: Timestamp::now(),
        made: None,
    });
    vault.save_recording(&recording).unwrap();
    note
}

fn snapshot_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("change_events.json")
}

// ── recording ────────────────────────────────────────────────────────────

/// The sink every service in this test shares, so one ordered log covers
/// every vault it is pointed at. Nothing here reads a vault or holds one:
/// it only ever sees what a [`Change`] says, which is the whole point --
/// this is a wire-level net, not a storage one (`0.3` is that one).
#[derive(Default)]
struct Harness {
    /// Events raised since the last [`Harness::take`], by whichever
    /// service this is currently the sink for.
    pending: Mutex<Vec<Value>>,
    commands: Mutex<Vec<Value>>,
    tools: Mutex<Vec<Value>>,
    /// Every write command actually driven through [`run`] or
    /// [`run_tool_call`] (the latter always adds `"run_tool"` itself, since
    /// that is the command a tool call goes through) -- checked at the end
    /// against every `effect: Write` row in [`command::catalog`], so a
    /// command nobody remembered to add here, or to [`SKIPPED_COMMANDS`],
    /// fails the test by name rather than by a silently incomplete
    /// snapshot.
    executed: Mutex<HashSet<String>>,
}

impl EventSink for Harness {
    fn changed(&self, change: Change) {
        // Ids are random every run; only their presence and count are part
        // of the contract this pins. `kind` and `op` serialise through their
        // own `Serialize` impl, the same way `wire_names.rs` reads them, so
        // this can never spell one differently from what a real client sees.
        self.pending.lock().unwrap().push(json!({
            "kind": change.kind,
            "op": change.op,
            "idPresent": change.id.is_some(),
            "idsLen": change.ids.len(),
            "origin": change.origin,
        }));
    }
}

impl Harness {
    fn take(&self) -> Vec<Value> {
        std::mem::take(&mut *self.pending.lock().unwrap())
    }
}

/// Call a write command with a known origin (`Ctx::local`, "local" on the
/// wire), and record what it announced under its own name, in order.
async fn run(svc: &Arc<Service>, h: &Arc<Harness>, name: &str, args: Value) -> Value {
    let result = svc.call(Ctx::local(), name, args).await.unwrap_or_else(|e| panic!("{name}: {e}"));
    let events = h.take();
    h.executed.lock().unwrap().insert(name.to_string());
    h.commands.lock().unwrap().push(json!({ "command": name, "events": events }));
    result
}

/// [`run`] for a command that finishes part of its work in the background --
/// a file added is read, and its thumbnail drawn, after the call has answered
/// -- waiting for that work to be done and announced before the events are
/// taken. See the module doc.
async fn run_settled(svc: &Arc<Service>, h: &Arc<Harness>, name: &str, args: Value) -> Value {
    let result = svc.call(Ctx::local(), name, args).await.unwrap_or_else(|e| panic!("{name}: {e}"));
    jatayu_service::files::settled().await;
    let events = h.take();
    h.executed.lock().unwrap().insert(name.to_string());
    h.commands.lock().unwrap().push(json!({ "command": name, "events": events }));
    result
}

/// [`run`] for a command that starts background tasks -- `unlock` starts
/// every one a vault runs. A task announces its start at once, and again
/// when the runtime first polls it and it is running; on this test's single
/// thread that second change used to land under whichever command next gave
/// the runtime a turn, and which one that was changed from run to run. This
/// waits for every task to have been polled before the events are taken, so
/// both changes are this command's.
async fn run_starting(svc: &Arc<Service>, h: &Arc<Harness>, name: &str, args: Value) -> Value {
    let result = svc.call(Ctx::local(), name, args).await.unwrap_or_else(|e| panic!("{name}: {e}"));
    let supervisor = svc.supervisor();
    let starting = || supervisor.states().iter().any(|(_, s)| *s == TaskState::Starting);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    while starting() {
        assert!(std::time::Instant::now() < deadline, "{name}: a task it started never ran");
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
    let events = h.take();
    h.executed.lock().unwrap().insert(name.to_string());
    h.commands.lock().unwrap().push(json!({ "command": name, "events": events }));
    result
}

/// [`run`] for `add_practice_deck`, which answers at once and brings the deck
/// in afterwards.
async fn run_deck(svc: &Arc<Service>, h: &Arc<Harness>, args: Value) -> Value {
    let name = "add_practice_deck";
    let job = svc.call(Ctx::local(), name, args).await.unwrap_or_else(|e| panic!("{name}: {e}"));
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    let added = loop {
        let asked = json!({ "job": job });
        let at = svc.call(Ctx::local(), "practice_deck_progress", asked).await.unwrap();
        match at["stage"].as_str() {
            Some("done") => break at["added"].clone(),
            Some("failed") => panic!("{name}: {at}"),
            _ => assert!(std::time::Instant::now() < deadline, "{name}: it never finished"),
        }
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    };
    let events = h.take();
    h.executed.lock().unwrap().insert(name.to_string());
    h.commands.lock().unwrap().push(json!({ "command": name, "events": events }));
    added
}

/// [`run`] as another caller than this window: for the commands only a
/// paired device may call, such as a phone binding a health source to
/// itself. Its changes carry that caller's origin, which is part of what is
/// pinned.
async fn run_as(svc: &Arc<Service>, h: &Arc<Harness>, ctx: Ctx, name: &str, args: Value) -> Value {
    let result = svc.call(ctx, name, args).await.unwrap_or_else(|e| panic!("{name}: {e}"));
    let events = h.take();
    h.executed.lock().unwrap().insert(name.to_string());
    h.commands.lock().unwrap().push(json!({ "command": name, "events": events }));
    result
}

/// Call a *read* command -- minting a blank record (`new_journal` and
/// friends), or listing what already exists -- that this test only needs to
/// get a real id to build a write's arguments from. Not logged and not
/// marked executed: `surface.json`'s own `effect` says these are reads, and
/// this snapshot is about writes. (`take` still drains whatever the sink
/// saw, on the off chance a "read" is not one -- `tests/call.rs`'s own
/// `a_read_announces_nothing` is what says that never happens, not an
/// assumption this file repeats.)
async fn call(svc: &Arc<Service>, h: &Arc<Harness>, name: &str, args: Value) -> Value {
    let result = svc.call(Ctx::local(), name, args).await.unwrap_or_else(|e| panic!("{name}: {e}"));
    let leftover = h.take();
    assert!(leftover.is_empty(), "{name}: a read command announced a change: {leftover:?}");
    result
}

/// Run one assistant tool through `run_tool`, with no model in the loop --
/// what a palette entry or a keyboard shortcut does. Recorded under the
/// tool's own name, not `run_tool`'s, since that is the name a reader of
/// this snapshot actually cares about; `run_tool` itself is still marked
/// executed, satisfying the self-check below for that command's own row.
async fn run_tool_call(
    svc: &Arc<Service>,
    h: &Arc<Harness>,
    name: &str,
    arguments: Value,
) -> Value {
    let result = svc
        .call(Ctx::local(), "run_tool", json!({ "name": name, "arguments": arguments }))
        .await
        .unwrap_or_else(|e| panic!("run_tool({name}): {e}"));
    let events = h.take();
    h.executed.lock().unwrap().insert("run_tool".to_string());
    h.tools.lock().unwrap().push(json!({ "tool": name, "events": events }));
    result
}

/// Write commands this test does not, and cannot usefully, run -- see the
/// module doc for the reasoning behind each. Checked for completeness (every
/// `effect: Write` row is here or was run) and for staleness (nothing here
/// was, despite that, actually run) at the bottom of the test.
const SKIPPED_COMMANDS: &[(&str, &str)] = &[
    ("say_in_practice_case", "needs a model to answer; covered by tests/practice.rs"),
    ("ask_about_practice_case", "needs a model to answer; covered by practice/live.rs's tests"),
    ("answer_call", "needs a call ringing a phone, which needs a push service to take it"),
    ("test_push", "sends a real push to a phone's push service"),
    ("refresh_stocks", "fetches prices from Twelve Data; see money::stocks's own tests"),
    ("answer_job", "spawns the follow-up turn in the background, which needs a model"),
    ("attach_oauth_sign_in", "OAuth: attaches a real sign-in's tokens to an account"),
    ("begin_oauth_sign_in", "OAuth: a loopback redirect to a real provider"),
    ("openrouter_connect_finish", "OAuth: exchanges a code with openrouter.ai"),
    ("openrouter_use_everywhere", "reads openrouter.ai's list of models"),
    ("begin_recording", "refuses unless the transcriber's speech kit is genuinely on disk"),
    ("cancel_oauth_sign_in", "OAuth: cancels the sign-in begin_oauth_sign_in above needs"),
    ("check_bank_link", "asks Plaid how a Hosted Link session stands"),
    ("check_receiving", "signs in to the account's real incoming mail server"),
    ("check_sending", "signs in to the account's real outgoing mail server"),
    (
        "connect_health_source",
        "signs in to a connector's service; see health::connectors::fetcher's tests",
    ),
    ("create_event", "writes to an account calendar's server over the network"),
    ("delete_bank_link", "tells Plaid to forget the bank's sign-in before forgetting it here"),
    ("download_decision_model", "a real network download of 1-4 GB"),
    (
        "download_image_model",
        "a real network download of the picture weights or the inference program",
    ),
    ("download_speech_model", "a real ~40MB network download"),
    ("download_voice_model", "a real ~130MB network download"),
    ("edit_thread_draft", "needs a draft's copy synced from a server to carry on writing"),
    ("enrol_voice", "needs the speech/voice model kit to embed real audio"),
    ("extract_health_document", "asks the large model to read the document's pages"),
    ("fetch_attachment", "needs a message's raw bytes from a real synced pack"),
    ("fetch_full_article", "fetches the page a story links to over the network"),
    ("download_episode", "fetches a podcast episode over the network"),
    (
        "transcribe_episode",
        "starts background work that fetches a transcript or needs a speech model",
    ),
    ("transcribe_file", "starts background work that needs a speech model"),
    ("write_article", "starts background work that needs the Medium model"),
    ("find_topics", "starts background work that needs the Small model"),
    ("summarize_story", "starts background work that needs the Medium model"),
    ("render_story_audio", "starts background work that needs a voice"),
    ("remove_episode_download", "needs an episode already downloaded, which needs the network"),
    ("fetch_image", "fetches a remote image over HTTP"),
    ("video_card", "asks YouTube about a video over HTTP"),
    ("how_to_video", "looks for a video on YouTube over HTTP"),
    ("finish_recording", "moves the recording into the transcription pipeline: background work"),
    (
        "import_apple_health",
        "reads the export on a thread of its own, which raises its own changes",
    ),
    (
        "import_apple_health_file",
        "reads the export on a thread of its own, which raises its own changes",
    ),
    ("name_speaker", "needs a transcript, which only a finished recording produces"),
    ("leave_meeting_out", "needs a transcript; see tests/speaking.rs"),
    ("score_eloquence", "asks a model to judge a transcript; see meeting::eloquence's own tests"),
    ("start_eloquence_check", "asks a model in the background; see meeting::eloquence's own tests"),
    ("rate_eloquence", "needs a scored transcript; see meeting::eloquence's own tests"),
    ("trust_eloquence", "needs a check that passed; see meeting::eloquence's own tests"),
    ("respond_to_invite", "needs an ICS-bearing message in the local pack store, and sends"),
    (
        "rewrite_selection",
        "asks the medium model; and announces nothing, since no list shows writing help",
    ),
    (
        "ask_assistant",
        "asks the assistant and its model; and announces nothing, since no list shows writing help",
    ),
    ("dictate", "asks the medium model; and announces nothing, since no list shows writing help"),
    ("retry_recording", "resumes the same background pipeline finish_recording does"),
    ("run_backup", "copies the vault in the background; see backup::tests for what it does"),
    ("check_connection", "connects to an MCP server; see tests/connections_commands.rs"),
    (
        "follow_helpers",
        "needs a connection whose server said it runs helpers, which only a check of a live \
         server learns; see tests/notices_commands.rs",
    ),
    (
        "answer_notice",
        "completes only for a helper's notice, whose answer goes to the helper's server; see \
         tests/notices_commands.rs",
    ),
    ("begin_connection_sign_in", "OAuth: discovers a real server and opens a loopback"),
    ("await_connection_sign_in", "OAuth: waits for a browser to come back"),
    ("save_mail_part_to_files", "needs a message whose attachment is in a real synced pack"),
    (
        "save_reader_position",
        "needs a PDF, EPUB or Markdown file; keeps the place in its properties and, past page \
         one, announces the Feed's record of reading it",
    ),
    ("send_message", "streams: true, unreachable through Service::call at all"),
    ("suggest_criteria", "asks the Small model, which would be asked over the network"),
    ("settle_writing_assist", "needs an assist, which needs a model; announces nothing either"),
    ("sort_older_mail", "refuses without a decision model, which would be asked over the network"),
    ("learn_now", "asks a model, which would be asked over the network"),
    ("stop_send", "needs a send a mail server refused that is waiting to be tried again"),
    ("start_bank_link", "asks Plaid for a Hosted Link session"),
    ("subscribe_account_calendar", "fetches a remote account's calendar over the network"),
    ("subscribe_calendar", "fetches a remote ICS feed over the network"),
    ("sync_account", "starts a supervised sync task against a real mail server"),
    ("sync_calendar", "refreshes one calendar from its remote source"),
    ("sync_due_calendars", "refreshes every subscribed calendar from its remote source"),
    ("sync_health_source", "fetches from a connector's service; see health::connectors::fetcher"),
    ("unsubscribe", "asks a sender's server, or queues mail to them"),
    ("update_event", "writes to an account calendar's server over the network"),
];

fn today() -> String {
    Timestamp::now().to_zoned(jiff::tz::TimeZone::UTC).date().to_string()
}

fn pcm_base64(len: usize) -> String {
    let bytes = vec![0u8; len];
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

// ── the big scripted sequence ───────────────────────────────────────────

/// On a thread of its own, with room: every command run in [`every_write`]
/// takes some of the stack in a build that is not optimised, and there came to
/// be more of them than fit in the two megabytes a test is given.
#[test]
fn every_offline_write_announces_what_was_written_down() {
    let run = || {
        let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        runtime.block_on(every_write());
    };
    let thread = std::thread::Builder::new().stack_size(16 * 1024 * 1024).spawn(run).unwrap();
    if let Err(panic) = thread.join() {
        std::panic::resume_unwind(panic);
    }
}

async fn every_write() {
    let h = Arc::new(Harness::default());
    let (svc, _dir) = support::vault::service(None);
    svc.set_events(h.clone());

    // ---- journals, entries, notes -----------------------------------
    let journals = call(&svc, &h, "list_journals", json!({})).await;
    let journal_id = journals[0]["id"].clone();

    let minted = call(&svc, &h, "new_journal", json!({ "name": "Field notes" })).await;
    run(&svc, &h, "save_journal", json!({ "journal": minted })).await;

    let mut entry = call(&svc, &h, "new_entry", json!({ "journalId": journal_id })).await;
    entry["title"] = json!("Rained all afternoon");
    let entry_id = entry["id"].clone();
    run(&svc, &h, "save_entry", json!({ "entry": entry, "expect": null })).await;

    let mut entry2 = call(&svc, &h, "new_entry", json!({ "journalId": journal_id })).await;
    entry2["title"] = json!("Forced through anyway");
    run(&svc, &h, "save_entry_force", json!({ "entry": entry2 })).await;

    // Plan marks only go on a page in the journal of plans, which the first
    // plan makes; no command makes it on its own.
    let plans = svc.get().unwrap().plans_journal_or_new().unwrap();
    let page = call(&svc, &h, "new_entry", json!({ "journalId": plans.id })).await;
    let page_id = page["id"].clone();
    run(&svc, &h, "save_entry", json!({ "entry": page, "expect": null })).await;
    run(
        &svc,
        &h,
        "mark_entry_plan",
        json!({ "id": page_id, "mark": { "is": "for", "period": "week", "day": "2026-12-21" } }),
    )
    .await;
    run(&svc, &h, "mark_entry_plan", json!({ "id": page_id, "mark": { "is": "agreed" } })).await;

    let mut note = call(&svc, &h, "new_note", json!({})).await;
    note["title"] = json!("Sailing rig notes");
    let note_id = note["id"].clone();
    run(&svc, &h, "save_note", json!({ "note": note, "expect": null })).await;

    let mut note2 = call(&svc, &h, "new_note", json!({})).await;
    note2["title"] = json!("Forced note");
    run(&svc, &h, "save_note_force", json!({ "note": note2 })).await;

    let mut template = call(&svc, &h, "new_template", json!({ "uses": ["journal"] })).await;
    template["name"] = json!("Daily page");
    run(&svc, &h, "save_template", json!({ "template": template })).await;

    run(&svc, &h, "save_profile", json!({ "profile": Profile::default() })).await;
    run(&svc, &h, "save_setup_progress", json!({ "progress": {} })).await;

    // ---- tasks, projects, blocks --------------------------------------
    let project = call(&svc, &h, "new_project", json!({ "name": "Renovate" })).await;
    let project_id = project["id"].clone();
    run(&svc, &h, "save_project", json!({ "project": project })).await;

    let mut task = call(
        &svc,
        &h,
        "new_task",
        json!({ "projectId": project_id, "parentId": null, "status": null }),
    )
    .await;
    task["title"] = json!("Buy paint");
    let task_id = task["id"].clone();
    run(&svc, &h, "save_task", json!({ "task": task })).await;

    let mut task2 = call(
        &svc,
        &h,
        "new_task",
        json!({ "projectId": project_id, "parentId": null, "status": null }),
    )
    .await;
    task2["title"] = json!("Choose colour");
    run(&svc, &h, "save_tasks", json!({ "tasks": [task2] })).await;

    let block = call(
        &svc,
        &h,
        "new_block",
        json!({ "subject": { "type": "adhoc" }, "start": Timestamp::now().to_string(), "minutes": 30 }),
    )
    .await;
    run(&svc, &h, "save_block", json!({ "block": block.clone() })).await;
    run(
        &svc,
        &h,
        "save_block_series",
        json!({ "block": block, "recurrence": { "frequency": "daily", "count": 3 } }),
    )
    .await;

    // ---- purpose: areas and goals ---------------------------------------
    let area = call(&svc, &h, "new_area", json!({ "name": "Homeowner" })).await;
    let area_id = area["id"].clone();
    run(&svc, &h, "save_area", json!({ "area": area })).await;

    let goal =
        call(&svc, &h, "new_goal", json!({ "areaId": area_id, "title": "A tidy house" })).await;
    let goal_id = goal["id"].clone();
    run(&svc, &h, "save_goal", json!({ "goal": goal })).await;

    let mut goal2 =
        call(&svc, &h, "new_goal", json!({ "areaId": area_id, "title": "A tidier house" })).await;
    // The owner's new fields on a goal: why it matters and how much
    // attention the assistant gives it, both carried inside `save_goals`.
    goal2["why"] = json!("So that guests can stay without the clutter.");
    goal2["attention"] = json!("nudge");
    let goal2_id = goal2["id"].clone();
    run(&svc, &h, "save_goals", json!({ "goals": [goal2] })).await;

    // A plan written with its reason, and an experiment started, changed
    // and read with code's numbers.
    run(
        &svc,
        &h,
        "save_goal_plan",
        json!({
            "id": goal2_id.clone(),
            "prose": "Two evenings a week, one room at a time.",
            "guardrails": "No more than two evenings a week.",
            "reason": "First plan."
        }),
    )
    .await;
    let experiment = run(
        &svc,
        &h,
        "start_experiment",
        json!({
            "goal": goal2_id.clone(),
            "draft": {
                "question": "Do two evenings a week make the house tidier?",
                "baseline": { "kind": "collect", "days": 7 },
                "checkBy": "2099-01-01"
            }
        }),
    )
    .await;
    let experiment_id = experiment["id"].clone();
    run(
        &svc,
        &h,
        "update_experiment",
        json!({
            "goal": goal2_id.clone(),
            "experiment": experiment_id.clone(),
            "change": { "checkBy": "2099-02-01" }
        }),
    )
    .await;
    let _ = call(
        &svc,
        &h,
        "experiment_numbers",
        json!({ "goal": goal2_id.clone(), "experiment": experiment_id.clone() }),
    )
    .await;
    let _ = call(&svc, &h, "list_experiments", json!({})).await;

    // A session task, how it went, and unlinking it from a matched workout.
    let mut session =
        call(&svc, &h, "new_task", json!({ "projectId": null, "parentId": null, "status": null }))
            .await;
    session["title"] = json!("Long run");
    session["session"] = json!({ "goalId": goal2_id.clone() });
    let session_id = session["id"].clone();
    run(&svc, &h, "save_task", json!({ "task": session })).await;
    run(&svc, &h, "record_session", json!({ "id": session_id, "effort": 7, "felt": "Felt good." }))
        .await;
    run(&svc, &h, "unlink_session", json!({ "id": session_id })).await;

    // Filing: two tasks waiting on a new goal, one agreed to (which makes the
    // goal, announcing it before the task's own update) and one declined. Saved
    // already marked, so `save_task` has nothing to file in the background.
    for (title, accept) in [("Book a plumber", true), ("Sort the loft", false)] {
        let mut waiting = call(
            &svc,
            &h,
            "new_task",
            json!({ "projectId": null, "parentId": null, "status": null }),
        )
        .await;
        waiting["title"] = json!(title);
        waiting["filed"] = json!({
            "at": Timestamp::now().to_string(),
            "outcome": { "type": "ask", "new": { "kind": "goal", "title": "A working house", "areaId": area_id } },
        });
        let waiting_id = waiting["id"].clone();
        run(&svc, &h, "save_task", json!({ "task": waiting })).await;
        run(
            &svc,
            &h,
            "answer_filing",
            json!({ "record": { "kind": "task", "id": waiting_id }, "accept": accept }),
        )
        .await;
    }

    run(&svc, &h, "seed_areas", json!({})).await;

    // ---- trackers --------------------------------------------------------
    let tracker = call(&svc, &h, "new_tracker", json!({ "name": "Steps", "kind": "check" })).await;
    let tracker_id = tracker["id"].clone();
    run(&svc, &h, "save_tracker", json!({ "tracker": tracker })).await;

    let mut reading = run(
        &svc,
        &h,
        "log_reading",
        json!({ "trackerId": tracker_id, "value": 1, "date": today(), "at": null, "journalId": null, "entryId": null }),
    )
    .await;
    reading["value"] = json!(0);
    run(&svc, &h, "save_reading", json!({ "reading": reading })).await;

    // ---- library: shelves and items --------------------------------------
    let kind = call(&svc, &h, "new_kind", json!({ "name": "Books", "singular": "Book" })).await;
    let kind_id = kind["id"].clone();
    run(&svc, &h, "save_kind", json!({ "kind": kind })).await;

    let added1 =
        run(&svc, &h, "add_item", json!({ "kindId": kind_id, "title": "Dune", "lookup": false }))
            .await;
    let mut item1 = added1["item"].clone();
    let item1_id = item1["id"].clone();
    item1["title"] = json!("Dune (revised)");
    run(&svc, &h, "save_item", json!({ "item": item1 })).await;

    let added2 = run(
        &svc,
        &h,
        "add_item",
        json!({ "kindId": kind_id, "title": "Dune Messiah", "lookup": false }),
    )
    .await;
    run(&svc, &h, "save_items", json!({ "items": [added2["item"]] })).await;

    run(&svc, &h, "set_item_status", json!({ "id": item1_id, "status": "active", "log": false }))
        .await;
    run(
        &svc,
        &h,
        "set_item_progress",
        json!({ "id": item1_id, "position": 10, "total": 100, "log": false }),
    )
    .await;

    let log_entry =
        call(&svc, &h, "new_log", json!({ "itemId": item1_id, "event": "started" })).await;
    run(&svc, &h, "save_log", json!({ "log": log_entry })).await;

    // Keeping in touch: its settings, then a check with the journal left
    // unread, since there is no model here. What needs none still runs.
    let mut touch = call(&svc, &h, "keep_in_touch_status", json!({})).await["settings"].clone();
    touch["enabled"] = json!(true);
    touch["readJournal"] = json!(false);
    run(&svc, &h, "save_keep_in_touch_settings", json!({ "settings": touch })).await;
    run(&svc, &h, "run_keep_in_touch", json!({})).await;

    let rules = json!({ "daysOff": ["sat"], "festivals": ["Diwali"], "first": [], "evenings": [] });
    run(&svc, &h, "save_house_rules", json!({ "rules": rules })).await;
    let tap = json!({ "what": "inHand", "key": "festival:diwali:2026", "on": true });
    run(&svc, &h, "tap_brief", json!({ "tap": tap })).await;

    run(
        &svc,
        &h,
        "apply_metadata",
        json!({ "id": item1_id, "result": { "title": "A better title" }, "overwrite": false }),
    )
    .await;

    // A file chosen as a cover arrives through `put_blob`, like any
    // attachment, and is then made a cover. No record changes, so nothing is
    // announced: the item is saved with the cover's id afterwards.
    let picture = svc.put_blob(&Ctx::local(), b"not a picture: kept as it came".to_vec()).await;
    run(&svc, &h, "shrink_cover", json!({ "blob": picture.unwrap() })).await;

    // A picture for the assistant, the same way: no record changes until the
    // message it goes with is sent, and `send_message` announces the thread.
    let mut png = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgb8(image::RgbImage::new(4, 4))
        .write_to(&mut png, image::ImageFormat::Png)
        .unwrap();
    let picture = svc.put_blob(&Ctx::local(), png.into_inner()).await;
    run(&svc, &h, "prepare_picture", json!({ "blob": picture.unwrap(), "filename": "dot.png" }))
        .await;

    // ---- accounts ---------------------------------------------------------
    //
    // `services.mail` is left off on this one: `save_account_password` would
    // otherwise start a real sync task through `ensure_account_task`, whose
    // *completion* -- not its start, which fires a `backgroundTask` change
    // synchronously and harmlessly inside `Supervisor::start` -- runs on a
    // separately spawned task and lands its own `backgroundTask` change
    // whenever the scheduler gets to it. That raced this very test: the
    // same run produced a different event order from one invocation to the
    // next. So this account exists only to exercise `save_account`,
    // `save_account_password` and `set_agent_access` themselves, and never
    // carries mail -- a second account below carries it instead, seeded
    // straight into the vault, never through a command, so nothing here
    // ever asks the supervisor to start anything.
    let mut account = Account::new(Provider::Custom, "me@example.com");
    account.services.mail = false;
    let account_id = account.id;
    let account_value = serde_json::to_value(&account).unwrap();
    run(&svc, &h, "save_account", json!({ "account": account_value.clone() })).await;
    run(
        &svc,
        &h,
        "save_account_password",
        json!({ "id": account_id.to_string(), "password": "hunter2hunter2" }),
    )
    .await;
    run(
        &svc,
        &h,
        "set_agent_access",
        json!({
            "id": account_id.to_string(),
            "caller": "assistant",
            "access": { "read": true, "draft": true, "edit": true, "remove": true, "archive": true, "send": false },
        }),
    )
    .await;

    // ---- mail: a real thread, seeded directly ------------------------------
    //
    // There is no `new_thread`/`save_thread` command -- a `Thread` is an
    // aggregate `MailStore::ingest` computes from a `Message`, never a row
    // anything mints on its own -- so this reaches for the vault the same
    // way `tests/mail_outbox.rs` and `tests/meetings_spool.rs` seed what a
    // command needs but cannot itself create. The account is seeded the
    // same way, straight into the vault: `jatayu_assistant::tools::mail::account_eligible`
    // requires `services.mail` for the tools section below to see any mail
    // tool at all, and seeding it here rather than through `save_account`
    // is what keeps the supervisor out of this test entirely -- see the
    // comment above.
    let vault = svc.get().unwrap();
    let mut mail_account = Account::new(Provider::Custom, "inbox@example.com");
    mail_account.services.mail = true;
    let mail_account_id = mail_account.id;
    vault.save_account(&mail_account).unwrap();
    let inbox_id = {
        let mailbox = Mailbox::new(mail_account_id, "INBOX", MailboxRole::Inbox);
        let id = mailbox.id;
        vault.save_mailbox(&mailbox).unwrap();
        id
    };
    let archive_id = {
        let mailbox = Mailbox::new(mail_account_id, "Archive", MailboxRole::Archive);
        let id = mailbox.id;
        vault.save_mailbox(&mailbox).unwrap();
        id
    };
    let thread_id = seed_thread(&vault, mail_account_id, inbox_id, 1, "A message");

    run(&svc, &h, "mark_read", json!({ "threads": [thread_id.to_string()] })).await;
    run(&svc, &h, "mark_unread", json!({ "threads": [thread_id.to_string()] })).await;
    run(&svc, &h, "star", json!({ "threads": [thread_id.to_string()] })).await;
    run(&svc, &h, "unstar", json!({ "threads": [thread_id.to_string()] })).await;
    run(&svc, &h, "label", json!({ "threads": [thread_id.to_string()], "label": "Important" }))
        .await;
    run(&svc, &h, "unlabel", json!({ "threads": [thread_id.to_string()], "label": "Important" }))
        .await;
    run(
        &svc,
        &h,
        "set_thread_category",
        json!({ "threads": [thread_id.to_string()], "category": "important" }),
    )
    .await;
    // The same sender and category the line above already filed them under,
    // so nothing moves and the rest of this script sees the thread exactly as
    // before: what is pinned is the bare `Thread/Updated` it announces all
    // the same.
    run(
        &svc,
        &h,
        "set_sender_category",
        json!({
            "senders": [{ "account": mail_account_id.to_string(), "email": "sender@example.com" }],
            "category": "important",
        }),
    )
    .await;
    run(
        &svc,
        &h,
        "file_threads",
        json!({
            "threads": [thread_id.to_string()],
            "category": "people",
            "scope": "thread",
        }),
    )
    .await;
    run(&svc, &h, "set_screener", json!({ "on": true })).await;
    run(
        &svc,
        &h,
        "screen_sender",
        json!({
            "account": mail_account_id.to_string(),
            "email": "sender@example.com",
            "verdict": "allow",
        }),
    )
    .await;
    // A logged tidy run over a thread of its own, undone: the bare
    // `Thread/Updated` a move back to the Inbox announces.
    let tidied = seed_thread(&vault, mail_account_id, inbox_id, 91, "Tidied");
    let tidy_run = jatayu_core::mail::TidyRun::new(
        Timestamp::now(),
        mail_account_id,
        Some("people".into()),
        jatayu_core::mail::TidyAction::Archive,
        vec![tidied],
    );
    vault.save_tidy_run(&tidy_run).unwrap();
    run(&svc, &h, "undo_tidy", json!({ "run": tidy_run.id })).await;
    run(
        &svc,
        &h,
        "set_thread_priority",
        json!({ "threads": [thread_id.to_string()], "priority": true }),
    )
    .await;
    let until = (Timestamp::now() + SignedDuration::from_hours(2)).to_string();
    run(&svc, &h, "snooze", json!({ "threads": [thread_id.to_string()], "until": until })).await;
    run(&svc, &h, "unsnooze", json!({ "threads": [thread_id.to_string()] })).await;
    // Nothing decided it was waiting, so there is nothing to take away; the
    // thread is announced all the same, as a person's dismissal always is.
    run(&svc, &h, "dismiss_follow_up", json!({ "id": thread_id.to_string() })).await;
    run(
        &svc,
        &h,
        "move_to_mailbox",
        json!({ "threads": [thread_id.to_string()], "to": archive_id.to_string() }),
    )
    .await;
    run(&svc, &h, "archive", json!({ "threads": [thread_id.to_string()] })).await;
    run(&svc, &h, "trash", json!({ "threads": [thread_id.to_string()] })).await;
    let trashed = vault.ops_for_thread(thread_id, 1).unwrap()[0].id;
    run(&svc, &h, "undo_moves", json!({ "ops": [trashed] })).await;
    run(&svc, &h, "mark_spam", json!({ "threads": [thread_id.to_string()] })).await;
    run(&svc, &h, "not_spam", json!({ "threads": [thread_id.to_string()] })).await;
    let bad = json!({ "addresses": ["bad@spam.example"] });
    run(&svc, &h, "block_senders", bad.clone()).await;
    run(&svc, &h, "unblock_senders", bad).await;
    let trash_id = {
        let mailbox = Mailbox::new(mail_account_id, "Trash", MailboxRole::Trash);
        let id = mailbox.id;
        vault.save_mailbox(&mailbox).unwrap();
        id
    };
    let trashed = seed_thread(&vault, mail_account_id, trash_id, 1, "Already in Trash");
    run(
        &svc,
        &h,
        "delete_forever",
        json!({ "threads": [trashed.to_string()], "from": [trash_id.to_string()] }),
    )
    .await;
    seed_thread(&vault, mail_account_id, trash_id, 2, "Also in Trash");
    run(&svc, &h, "empty_mailbox", json!({ "mailbox": trash_id.to_string() })).await;

    run(
        &svc,
        &h,
        "allow_remote_images",
        json!({ "sender": "someone@example.com", "domain": null, "messageId": null }),
    )
    .await;
    run(
        &svc,
        &h,
        "revoke_remote_image_allowance",
        json!({ "sender": "someone@example.com", "domain": null }),
    )
    .await;
    run(&svc, &h, "set_automatic_remote_images", json!({ "on": false })).await;
    run(&svc, &h, "set_automatic_remote_images", json!({ "on": true })).await;
    // Judges a sender if nobody has, which keeps a verdict in a book nothing
    // draws; with no model to ask it answers "not allowed" and announces
    // nothing, which is the recording below.
    let probe = seed_thread(&vault, mail_account_id, inbox_id, 90, "A message to vouch for");
    let probe_message = vault.thread(probe).unwrap().1[0].id;
    run(&svc, &h, "vouch_for_sender", json!({ "messageId": probe_message.to_string() })).await;
    // Both real, local sweeps over what is already stored -- neither talks
    // to a server -- and both are `unannounced` in the table: their own
    // `change:` is `None`, so an empty `events` array below is the correct
    // recording, not a gap in one.
    run(&svc, &h, "recategorize_mail", json!({})).await;
    run(&svc, &h, "rebuild_mail_index", json!({ "id": null })).await;
    let sorting = call(&svc, &h, "mail_sorting", json!({})).await;
    run(&svc, &h, "save_mail_sorting", json!({ "sorting": sorting["sorting"] })).await;
    run(&svc, &h, "dismiss_mail_recommendation", json!({ "id": "turnOnScreener" })).await;
    // The pages of cards: one arranged, then put back to its default.
    let card = json!({ "id": "mailCounts:1", "type": "mailCounts", "size": "small", "subject": null, "days": null });
    run(&svc, &h, "save_board", json!({ "board": "mail", "cards": [card] })).await;
    run(&svc, &h, "reset_board", json!({ "board": "mail" })).await;
    // The names of places are given by voice, so one is put there to forget.
    svc.get()
        .unwrap()
        .update_place_names(|names| {
            names.call(jatayu_core::going::named::PlaceName {
                says: "browser".into(),
                app: Some("Paseo".into()),
                stands_for: "browser workspace".into(),
                since: Timestamp::now(),
            })
        })
        .unwrap();
    run(&svc, &h, "forget_place_name", json!({ "says": "browser", "app": "Paseo" })).await;
    let own = run(
        &svc,
        &h,
        "save_custom_card",
        json!({ "name": "Quote", "html": "<p>Be here.</p>", "heading": false }),
    )
    .await;
    run(&svc, &h, "delete_custom_card", json!({ "id": own["card"]["id"] })).await;
    // Sessions: one saved, gone through from start to finish, then deleted.
    let mut session =
        call(&svc, &h, "new_saved_session", json!({ "name": "Tidy up", "look": "checklist" }))
            .await;
    session["steps"] = json!([{ "what": "Clear the desk" }]);
    let session = run(&svc, &h, "save_saved_session", json!({ "session": session })).await;
    let from = json!({ "type": "saved", "id": session["id"] });
    let sitting = run(&svc, &h, "start_sitting", json!({ "from": from })).await;
    let at = Timestamp::now();
    let acts = json!([
        { "op": "done", "at": at, "act": { "type": "done", "step": sitting["steps"][0]["id"] } },
        { "op": "finish", "at": at, "act": { "type": "finish" } },
    ]);
    run(&svc, &h, "act_on_sitting", json!({ "id": sitting["id"], "acts": acts })).await;
    run(&svc, &h, "delete_saved_session", json!({ "id": session["id"] })).await;
    // What a prompt learned, seeded as a pass leaves it once told.
    seed_lessons(&vault);
    let learned = call(&svc, &h, "learned", json!({})).await;
    let day = learned.as_array().unwrap().iter().find(|v| v["prompt"] == "dayPlan").unwrap();
    let (first, second) = (day["lines"][0]["id"].clone(), day["lines"][1]["id"].clone());
    let added = json!({ "prompt": "dayPlan", "text": "Leave Friday afternoons clear" });
    let view = run(&svc, &h, "save_own_line", added).await;
    let own = view["own"][0]["id"].clone();
    let reworded = json!({ "prompt": "dayPlan", "id": own, "text": "Keep Fridays clear" });
    run(&svc, &h, "save_own_line", reworded).await;
    run(&svc, &h, "remove_own_line", json!({ "prompt": "dayPlan", "id": own })).await;
    let changed = json!({ "prompt": "dayPlan", "id": first, "text": "Focus before ten" });
    run(&svc, &h, "change_lesson", changed).await;
    run(&svc, &h, "strike_lesson", json!({ "prompt": "dayPlan", "id": second })).await;
    run(&svc, &h, "unstrike_lesson", json!({ "prompt": "dayPlan", "id": second })).await;
    run(&svc, &h, "undo_lesson", json!({ "prompt": "dayPlan", "version": 1, "change": 2 })).await;
    run(&svc, &h, "switch_learning", json!({ "prompt": "dayPlan", "on": false })).await;
    run(&svc, &h, "switch_learning", json!({ "prompt": "dayPlan", "on": true })).await;
    run(&svc, &h, "forget_learned", json!({ "prompt": "dayPlan" })).await;
    let left = seed_left_out_step(&vault);
    run(&svc, &h, "make_left_out_task", json!({ "noteId": left, "id": 1 })).await;
    let writing = call(&svc, &h, "mail_writing", json!({})).await;
    run(&svc, &h, "save_mail_writing", json!({ "writing": writing })).await;
    // Forgets a sort of older mail that is not running: session state only,
    // announced by nothing.
    run(&svc, &h, "stop_sorting_older_mail", json!({})).await;

    // ---- drafts -----------------------------------------------------------
    let mut draft = run(&svc, &h, "new_draft", json!({ "account": mail_account_id.to_string(), "inReplyTo": null, "forwardOf": null, "replyAll": false })).await;
    draft["to"] = json!([{ "name": "", "email": "someone@example.com" }]);
    let draft_id = draft["id"].clone();
    run(&svc, &h, "save_draft", json!({ "draft": draft })).await;
    run(&svc, &h, "send_draft", json!({ "id": draft_id, "delaySeconds": 120, "sendAt": null }))
        .await;
    run(&svc, &h, "undo_send", json!({ "draftId": draft_id })).await;

    let mut draft2 = run(&svc, &h, "new_draft", json!({ "account": mail_account_id.to_string(), "inReplyTo": null, "forwardOf": null, "replyAll": false })).await;
    draft2["to"] = json!([{ "name": "", "email": "someone-else@example.com" }]);
    let draft2_id = draft2["id"].clone();
    run(&svc, &h, "save_draft", json!({ "draft": draft2.clone() })).await;
    run(&svc, &h, "discard_draft", json!({ "id": draft2_id })).await;
    run(&svc, &h, "restore_draft", json!({ "id": draft2_id })).await;
    run(&svc, &h, "discard_draft", json!({ "id": draft2_id })).await;
    run(&svc, &h, "restore_draft", json!({ "id": draft2_id })).await;
    let moved = run(&svc, &h, "move_draft", json!({ "draft": draft2, "account": mail_account_id.to_string(), "identity": draft2["identity"] })).await;
    run(&svc, &h, "delete_thread_draft", json!({ "draft": moved["id"], "copies": [] })).await;

    // ---- calendars ---------------------------------------------------------
    let ics = "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nBEGIN:VEVENT\r\nUID:e1\r\nDTSTART:20260914T140000Z\r\nDTEND:20260914T150000Z\r\nSUMMARY:Test Event\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n";
    let calendar_info = run(
        &svc,
        &h,
        "import_calendar",
        json!({ "name": "Test Calendar", "label": "work", "color": "#336699", "ics": ics }),
    )
    .await;
    // `CalendarInfo` is `#[serde(flatten)]` over the `Calendar` itself, plus
    // an `events` count beside it -- there is no nested `"calendar"` key.
    let mut calendar = calendar_info.clone();
    calendar.as_object_mut().unwrap().remove("events");
    let calendar_id = calendar["id"].clone();
    calendar["color"] = json!("#112233");
    run(&svc, &h, "save_calendar", json!({ "calendar": calendar })).await;
    // A file calendar cannot take new events, so the default it can be set
    // to here is this computer's own blocks -- the same write either way.
    run(&svc, &h, "set_default_calendar", json!({ "id": null })).await;
    // Switching this computer *off* needs an account calendar to send new
    // events to instead, which this vault has none of; switching it on is
    // the same write, and is always allowed.
    run(&svc, &h, "set_this_computer", json!({ "on": true })).await;

    // ---- the feed -------------------------------------------------------------
    //
    // A newsletter source, because it is the one kind that follows something
    // without a socket: a web address or Hacker News would be looked up and
    // have its icon fetched on the way in, and `refresh_news` for either goes
    // to the network. A source for one sender asks only the mail index, which
    // here has nothing from them -- so the refresh below writes nothing, and
    // an empty `events` array is the correct recording, not a gap.
    let followed = run(
        &svc,
        &h,
        "add_news_source",
        json!({ "source": { "type": "mail", "sender": "Letters@Example.com", "title": "Letters" } }),
    )
    .await;
    let source_id = followed["id"].clone();
    let mut source = followed;
    source["title"] = json!("Letters, weekly");
    run(&svc, &h, "save_news_source", json!({ "source": source })).await;

    // Stories arrive by a refresh, which needs a feed, so they are seeded
    // straight into the vault -- as the thread above is -- and so is the
    // Articles shelf `add_story_to_library` files onto, since the library
    // above already has shelves and the command rightly will not invent one.
    vault.save_kind(&Kind::new("article", "Articles", "Article")).unwrap();
    let source_uuid: NewsSourceId = source_id.as_str().unwrap().parse().unwrap();
    let stories = seed_stories(&vault, source_uuid, 3);
    let (first, second) = (stories[0].to_string(), stories[1].to_string());

    run(&svc, &h, "mark_stories_read", json!({ "ids": [first, second], "read": true })).await;
    run(&svc, &h, "mark_stories_read", json!({ "ids": [first], "read": false })).await;
    run(&svc, &h, "save_stories", json!({ "ids": [first], "saved": true })).await;
    run(
        &svc,
        &h,
        "mark_all_stories_read",
        json!({ "sources": [source_id], "upTo": Timestamp::now().to_string() }),
    )
    .await;
    run(&svc, &h, "refresh_news", json!({ "source": source_id })).await;
    run(&svc, &h, "add_story_to_library", json!({ "id": first })).await;

    // The browser extension's two clips: a link onto that same Articles
    // shelf, then a page kept as a note. A selection is what is sent, so the
    // page needs no article found in it; neither fetches anything.
    run(
        &svc,
        &h,
        "clip_link",
        json!({ "url": "https://clip.example/post", "title": "A post", "author": "Ada" }),
    )
    .await;
    run(
        &svc,
        &h,
        "clip_page",
        json!({
            "url": "https://clip.example/post",
            "title": "A post",
            "selection": "<p>The part that was selected.</p>",
        }),
    )
    .await;

    // Up Next, what was read, and Settings → Feed. A story with no episode,
    // so nothing is downloaded; stopping a download that is not under way
    // and ranking again with no model both change nothing anybody draws.
    let what = json!({ "type": "story", "id": second });
    let queued = run(&svc, &h, "add_to_queue", json!({ "what": what })).await;
    let queued_id = queued["id"].clone();
    run(&svc, &h, "move_in_queue", json!({ "id": queued_id })).await;
    run(&svc, &h, "remove_from_queue", json!({ "ids": [queued_id] })).await;
    run(
        &svc,
        &h,
        "record_progress",
        json!({ "progress": { "what": what, "mode": "read", "progress": 0.4 } }),
    )
    .await;
    let settings = svc.call(Ctx::local(), "feed_settings", json!({})).await.unwrap();
    run(&svc, &h, "save_feed_settings", json!({ "settings": settings })).await;
    // A suggestion is made by the Small model; one is put straight in the
    // vault, as the suggestion pass would, so that declining it can be run.
    vault
        .set_criterion_suggestions(
            vec![CriterionSuggestion {
                id: "s-snapshot".into(),
                text: "about building software with AI".into(),
                weight: 2,
                because: "You finished 6 episodes like this".into(),
            }],
            Timestamp::now(),
        )
        .unwrap();
    run(&svc, &h, "answer_suggestion", json!({ "id": "s-snapshot", "accept": false })).await;
    run(&svc, &h, "set_source_lean", json!({ "source": source_id, "lean": 1 })).await;
    run(&svc, &h, "cancel_download", json!({ "id": second })).await;
    run(&svc, &h, "rerank", json!({})).await;
    run(&svc, &h, "import_opml", json!({ "xml": OPML })).await;
    run(&svc, &h, "delete_news_source", json!({ "id": source_id })).await;

    // ---- money ----------------------------------------------------------------
    //
    // Everything a person can do to Money with Plaid off the line. The keys
    // are saved and cleared again first, so that nothing below could reach
    // Plaid even by mistake; `sync_bank_links` runs before any bank exists,
    // when it has nothing to ask; and the bank `save_bank_link` renames is
    // seeded straight into the vault, the way a finished link stores it,
    // because linking one is Plaid's to do.
    run(
        &svc,
        &h,
        "save_plaid_credentials",
        json!({
            "clientId": "client-id-for-the-snapshot",
            "secret": "not-a-real-secret",
            "environment": "sandbox",
        }),
    )
    .await;
    run(&svc, &h, "clear_plaid_credentials", json!({})).await;
    // A session nobody started: forgetting it is a no-op that still answers.
    run(&svc, &h, "cancel_bank_link", json!({ "session": "0".repeat(64) })).await;
    run(&svc, &h, "sync_bank_links", json!({})).await;

    let bank = BankLink::new(
        LinkProvider::Plaid {
            item_id: "item-for-the-snapshot".into(),
            institution_id: String::new(),
            environment: PlaidEnvironment::Sandbox,
        },
        "Test Bank",
    );
    vault.add_bank_link(&bank, &AccessToken("x".into())).unwrap();
    let mut renamed_bank = serde_json::to_value(&bank).unwrap();
    renamed_bank["name"] = json!("Test Bank, renamed");
    run(&svc, &h, "save_bank_link", json!({ "link": renamed_bank })).await;

    let mut wallet = run(
        &svc,
        &h,
        "create_manual_account",
        json!({ "name": "Wallet", "kind": "cash", "currency": "USD" }),
    )
    .await;
    let wallet_id = wallet["id"].clone();
    wallet["name"] = json!("Wallet, renamed");
    run(&svc, &h, "save_bank_account", json!({ "account": wallet })).await;

    let typed = run(
        &svc,
        &h,
        "add_manual_transaction",
        json!({
            "txn": { "accountId": wallet_id, "date": "2026-10-01", "amount": -450, "payee": "Cafe" },
        }),
    )
    .await;
    run(
        &svc,
        &h,
        "update_transactions",
        json!({ "ids": [typed["id"]], "patch": { "note": "Sam" } }),
    )
    .await;
    run(&svc, &h, "import_transactions", json!({ "accountId": wallet_id, "content": MONEY_CSV }))
        .await;
    run(&svc, &h, "delete_transactions", json!({ "ids": [typed["id"]] })).await;

    // The rule arrives after the imported lines, so applying it has two to
    // sort -- and deleting the category then has two to let go of.
    let coffee = MoneyCategory::new("Coffee", "Food", CategoryKind::Expense);
    run(&svc, &h, "save_money_category", json!({ "category": coffee })).await;
    let mut rule = MoneyRule::new("bakery");
    rule.category = Some(coffee.id);
    run(&svc, &h, "save_money_rule", json!({ "rule": rule })).await;
    run(&svc, &h, "apply_money_rules", json!({})).await;
    run(&svc, &h, "set_money_currency", json!({ "currency": "USD" })).await;
    run(&svc, &h, "delete_money_rule", json!({ "id": rule.id })).await;
    run(&svc, &h, "delete_money_category", json!({ "id": coffee.id })).await;

    // Three equal charges a month apart are a subscription to say something
    // about.
    let newest = Timestamp::now().to_zoned(jiff::tz::TimeZone::UTC).date();
    for months in [2, 1, 0] {
        let date = newest.saturating_sub(jiff::Span::new().months(months));
        run(
            &svc,
            &h,
            "add_manual_transaction",
            json!({
                "txn": {
                    "accountId": wallet_id, "date": date, "amount": -1099, "payee": "Spotify",
                },
            }),
        )
        .await;
    }
    let subscriptions = call(&svc, &h, "money_subscriptions", json!({})).await;
    let key = subscriptions["subscriptions"][0]["key"].clone();
    run(&svc, &h, "mark_subscription", json!({ "key": key, "verdict": "confirmed" })).await;

    // The key is gone again before there is a stock, so no price is asked for.
    run(&svc, &h, "save_prices_key", json!({ "key": "not-a-real-prices-key" })).await;
    run(&svc, &h, "clear_prices_key", json!({})).await;
    run(&svc, &h, "save_results_contact", json!({ "contact": "someone@example.com" })).await;
    let stock = run(&svc, &h, "save_stock", json!({ "stock": { "symbol": "AAPL" } })).await;
    run(&svc, &h, "delete_stock", json!({ "id": stock["id"] })).await;

    // ---- recently deleted -------------------------------------------------
    //
    // The rule just deleted is kept in Recently deleted; putting it back
    // writes it again under its own id.
    let trash = call(&svc, &h, "list_trash", json!({})).await;
    let kept = trash
        .as_array()
        .and_then(|entries| entries.iter().find(|e| e["kind"] == "moneyRule"))
        .map(|e| e["id"].clone())
        .expect("the deleted money rule is in Recently deleted");
    run(&svc, &h, "restore_trash", json!({ "id": kept })).await;
    run(&svc, &h, "delete_bank_account", json!({ "id": wallet_id })).await;

    // ---- screen time ------------------------------------------------------
    //
    // A collector's half first: one batch of heartbeats, a minute old so
    // that no clock check refuses it. Then a person's: listing the
    // categories (a read, which writes the starter ones the first time and
    // announces nothing), a category of their own, a label filing the app
    // under it, the settings, and every way of forgetting -- one item, a
    // range, the label, the category.
    let beat_start = Timestamp::now() - SignedDuration::from_secs(90);
    let beat_end = Timestamp::now() - SignedDuration::from_secs(60);
    run(
        &svc,
        &h,
        "record_screen_time",
        json!({
            "device": "laptop",
            "collector": "gnome",
            "beats": [{
                "kind": "app",
                "app": "org.gnome.Ptyxis",
                "start": beat_start.to_string(),
                "end": beat_end.to_string(),
            }],
        }),
    )
    .await;
    call(&svc, &h, "list_screen_categories", json!({})).await;
    let side_projects = ScreenCategory::new("Side projects, for the snapshot");
    run(&svc, &h, "save_screen_category", json!({ "category": side_projects })).await;
    let mut terminal = ScreenApp::new("app:org.gnome.ptyxis", SpanKind::App);
    terminal.category = Some(side_projects.id);
    run(&svc, &h, "save_screen_app", json!({ "app": terminal })).await;
    let no_titles = ScreenTimeSettings { keep_titles: false, ..Default::default() };
    run(&svc, &h, "save_screen_time_settings", json!({ "settings": no_titles })).await;
    run(&svc, &h, "forget_screen_item", json!({ "key": "app:org.gnome.ptyxis" })).await;
    run(
        &svc,
        &h,
        "delete_screen_time",
        json!({
            "from": (beat_start - SignedDuration::from_secs(3600)).to_string(),
            "to": Timestamp::now().to_string(),
        }),
    )
    .await;
    run(&svc, &h, "delete_screen_app", json!({ "id": terminal.id })).await;
    run(&svc, &h, "delete_screen_category", json!({ "id": side_projects.id })).await;

    // ---- health -----------------------------------------------------------
    //
    // The phone's half first: this app's own phone binding a source to itself
    // and sending one reading in HealthKit's terms, as the phone, since only a
    // paired device may. Then a person's: the
    // settings, the food-lookup key set and cleared, a reading typed in and
    // taken away, and one record of every kind written and deleted -- a
    // workout, a medication and a dose, an allergy, a condition from a
    // template, a lab result, a document from a file already in the blob
    // store with the result read out of it accepted, a food and a meal.
    // Cancelling an import is here, with none running; starting one and the
    // model's reading of a document are not (see SKIPPED_COMMANDS).
    let health_now = Timestamp::now();
    let hour = SignedDuration::from_hours(1);
    let mut health_settings = call(&svc, &h, "health_settings", json!({})).await;
    health_settings["staleHours"] = json!(12);
    run(&svc, &h, "save_health_settings", json!({ "settings": health_settings })).await;

    let snapshot_source = HealthSourceId::new();
    run(
        &svc,
        &h,
        "save_health_source",
        json!({ "source": {
            "id": snapshot_source,
            "connector": "manual",
            "name": "Readings, for the snapshot",
            "createdAt": health_now,
            "updatedAt": health_now,
        }}),
    )
    .await;

    let the_phone = Ctx {
        caller: jatayu_service::ctx::Caller::Device("phone-for-the-snapshot".into()),
        scopes: vec![jatayu_service::ctx::Scope::All],
        proved_at: None,
        request_id: None,
        window: None,
        user: None,
        device_name: None,
    };
    let own = run_as(
        &svc,
        &h,
        the_phone.clone(),
        "connect_phone_health",
        json!({ "connector": "appleHealth", "name": "iPhone, for the snapshot" }),
    )
    .await;
    let walked_at = health_now - hour * 3;
    run_as(
        &svc,
        &h,
        the_phone.clone(),
        "record_phone_health",
        json!({
            "sourceId": own["id"],
            "batch": { "platform": "ios", "records": [{
                "kind": "HKQuantityTypeIdentifierStepCount",
                "start": walked_at,
                "end": walked_at + SignedDuration::from_mins(5),
                "value": 80,
                "unit": "count",
                "source": "iPhone",
            }]},
        }),
    )
    .await;
    run_as(
        &svc,
        &h,
        the_phone.clone(),
        "choose_phone_calendars",
        json!({ "calendars": [{ "remoteId": "EK-1", "name": "Family", "account": "iCloud" }] }),
    )
    .await;
    run_as(
        &svc,
        &h,
        the_phone.clone(),
        "record_phone_events",
        json!({ "remoteId": "EK-1", "events": [] }),
    )
    .await;
    // A phone's contacts go on a shelf the library app makes, which nothing
    // here has opened.
    let contacts = jatayu_core::library::default_kinds()
        .into_iter()
        .find(|k| k.slug == jatayu_core::library::CONTACT_SLUG)
        .unwrap();
    svc.get().unwrap().save_kind(&contacts).unwrap();
    h.take();
    run_as(
        &svc,
        &h,
        the_phone.clone(),
        "record_phone_contacts",
        json!({ "contacts": [{ "id": "C-1", "name": "Somebody On The Phone" }] }),
    )
    .await;
    run_as(&svc, &h, the_phone, "remove_phone_contacts", json!({})).await;
    run(
        &svc,
        &h,
        "import_health_file",
        json!({
            "connector": "libreView",
            "content": "Glucose Data,Generated on,14-12-2026 09:00 UTC,Generated by,Snapshot\n\
                        Device,Serial Number,Device Timestamp,Record Type,Historic Glucose mg/dL\n\
                        FreeStyle Libre 3,SN,14-12-2026 08:15,0,104\n",
            "tz": "UTC",
        }),
    )
    .await;
    run(&svc, &h, "cancel_apple_import", json!({})).await;
    run(&svc, &h, "save_health_keys", json!({ "fdcKey": "key-for-the-snapshot-1234" })).await;
    run(&svc, &h, "clear_health_keys", json!({})).await;
    run(
        &svc,
        &h,
        "save_web_search",
        json!({ "engine": "brave", "braveKey": "key-for-the-snapshot-1234" }),
    )
    .await;
    run(
        &svc,
        &h,
        "add_health_reading",
        json!({ "reading": { "metric": "weight", "at": health_now, "value": 80.5, "unit": "kg" } }),
    )
    .await;
    run(
        &svc,
        &h,
        "delete_health_samples",
        json!({
            "metric": "weight",
            "from": health_now - hour,
            "to": health_now + hour,
            "source": null,
        }),
    )
    .await;

    let workout = WorkoutId::new();
    run(
        &svc,
        &h,
        "save_workout",
        json!({ "workout": {
            "id": workout,
            "activity": "running",
            "name": "Morning run",
            "start": health_now - hour,
            "end": health_now - SignedDuration::from_mins(30),
            "createdAt": health_now,
            "updatedAt": health_now,
        }}),
    )
    .await;
    run(&svc, &h, "delete_workout", json!({ "id": workout })).await;

    let medication = MedicationId::new();
    run(
        &svc,
        &h,
        "save_medication",
        json!({ "medication": {
            "id": medication,
            "name": "Levothyroxine",
            "strength": "50 mcg",
            "started": "2026-01-01",
            "createdAt": health_now,
            "updatedAt": health_now,
        }}),
    )
    .await;
    let dose = DoseId::new();
    run(
        &svc,
        &h,
        "log_dose",
        json!({ "dose": {
            "id": dose,
            "medicationId": medication,
            "at": health_now,
            "status": "taken",
            "createdAt": health_now,
            "updatedAt": health_now,
        }}),
    )
    .await;
    run(&svc, &h, "delete_dose", json!({ "id": dose })).await;
    run(&svc, &h, "delete_medication", json!({ "id": medication })).await;

    let allergy = AllergyId::new();
    run(
        &svc,
        &h,
        "save_allergy",
        json!({ "allergy": {
            "id": allergy,
            "substance": "Penicillin",
            "kind": "drug",
            "severity": "severe",
            "createdAt": health_now,
            "updatedAt": health_now,
        }}),
    )
    .await;
    run(&svc, &h, "delete_allergy", json!({ "id": allergy })).await;

    let condition = run(
        &svc,
        &h,
        "apply_condition_template",
        json!({ "template": "type2Diabetes", "choice": {} }),
    )
    .await;
    let mut reviewed = condition.clone();
    reviewed["notes"] = json!("Reviewed with the clinic.");
    run(&svc, &h, "save_condition", json!({ "condition": reviewed })).await;
    run(&svc, &h, "delete_condition", json!({ "id": condition["id"], "removeTrackers": true }))
        .await;

    let lab = LabResultId::new();
    run(
        &svc,
        &h,
        "save_lab",
        json!({ "lab": {
            "id": lab,
            "name": "TSH",
            "code": "3016-3",
            "value": 2.4,
            "unit": "mIU/L",
            "collected": "2026-11-01",
            "createdAt": health_now,
            "updatedAt": health_now,
        }}),
    )
    .await;
    run(&svc, &h, "delete_lab", json!({ "id": lab })).await;

    let report = b"%PDF-1.4 a lab report, for the snapshot";
    // Added to the files catalog first, sealed as Health's, the way the
    // interface adds a page before it makes a document of it.
    let sealed = jatayu_core::files::ImportOptions {
        encrypted: Some(true),
        ..jatayu_core::files::ImportOptions::new(jatayu_core::files::FileOrigin::Health)
    };
    let page = vault.import_bytes(report, "report.pdf", &sealed).unwrap().id;
    let document = run(
        &svc,
        &h,
        "add_health_document",
        json!({
            "title": "Lab report",
            "kind": "labReport",
            "date": "2026-11-01",
            "files": [page],
        }),
    )
    .await;
    let mut annotated = document.clone();
    annotated["provider"] = json!("The clinic's lab");
    run(&svc, &h, "save_health_document", json!({ "document": annotated })).await;
    run(
        &svc,
        &h,
        "accept_document_labs",
        json!({
            "id": document["id"],
            "labs": [{
                "id": LabResultId::new(),
                "name": "Hemoglobin A1c",
                "code": "4548-4",
                "value": 6.8,
                "unit": "%",
                "collected": "2026-11-01",
                "createdAt": health_now,
                "updatedAt": health_now,
            }],
        }),
    )
    .await;
    run(&svc, &h, "delete_health_document", json!({ "id": document["id"], "deleteLabs": true }))
        .await;

    let oats = FoodId::new();
    let per_100g = json!({ "kcal": 379.0, "proteinG": 13.0, "carbsG": 68.0, "fatG": 6.5 });
    run(
        &svc,
        &h,
        "save_food",
        json!({ "food": {
            "id": oats,
            "name": "Rolled oats",
            "per100g": per_100g,
            "createdAt": health_now,
            "updatedAt": health_now,
        }}),
    )
    .await;
    let breakfast = MealId::new();
    run(
        &svc,
        &h,
        "save_meal",
        json!({ "meal": {
            "id": breakfast,
            "at": health_now,
            "slot": "breakfast",
            "name": "Porridge",
            "items": [{
                "foodId": oats,
                "name": "Rolled oats",
                "amount": 50.0,
                "unit": "g",
                "grams": 50.0,
                "nutrients": { "kcal": 190.0, "proteinG": 6.5, "carbsG": 34.0, "fatG": 3.3 },
            }],
            "createdAt": health_now,
            "updatedAt": health_now,
        }}),
    )
    .await;
    run(&svc, &h, "delete_meal", json!({ "id": breakfast })).await;
    run(&svc, &h, "delete_food", json!({ "id": oats })).await;
    let checkin = BodyCheckinId::new();
    run(
        &svc,
        &h,
        "save_body_checkin",
        json!({ "checkin": {
            "id": checkin,
            "at": health_now,
            "offsetMin": -480,
            "source": "hand",
            "sizes": { "arms": 0.2 },
            "summary": "A starting point.",
            "createdAt": health_now,
            "updatedAt": health_now,
        }}),
    )
    .await;
    run(&svc, &h, "delete_body_checkin", json!({ "id": checkin })).await;
    let mood = HealthEntryId::new();
    run(
        &svc,
        &h,
        "save_health_entry",
        json!({ "entry": {
            "id": mood,
            "at": health_now,
            "kind": { "type": "mood", "valence": 2, "feelings": ["calm"], "about": ["work"] },
            "note": "a good afternoon",
            "createdAt": health_now,
            "updatedAt": health_now,
        }}),
    )
    .await;
    run(&svc, &h, "delete_health_entry", json!({ "id": mood })).await;
    run(&svc, &h, "log_meditation", json!({ "minutes": 10, "at": health_now })).await;
    let own_exercise = run(
        &svc,
        &h,
        "save_own_exercise",
        json!({ "exercise": {
            "name": "Landmine press",
            "primary": ["chest"],
            "secondary": ["triceps"],
            "measure": "weightReps",
            "equipment": "barbell",
        }}),
    )
    .await;
    run(&svc, &h, "delete_own_exercise", json!({ "id": own_exercise["id"] })).await;
    let training_routine = run(
        &svc,
        &h,
        "save_training_routine",
        json!({ "routine": {
            "name": "Push day",
            "items": [{
                "exercise": "Barbell_Bench_Press_-_Medium_Grip",
                "name": "Barbell Bench Press - Medium Grip",
                "sets": 3,
                "reps": 8,
                "weightKg": 80.0,
            }],
        }}),
    )
    .await;
    run(&svc, &h, "delete_training_routine", json!({ "id": training_routine["id"] })).await;
    run(&svc, &h, "delete_health_source", json!({ "id": snapshot_source })).await;

    // ---- meetings -----------------------------------------------------------
    let meeting_settings = MeetingSettings { enabled: false, ..Default::default() };
    run(
        &svc,
        &h,
        "save_meeting_settings",
        json!({ "settings": serde_json::to_value(&meeting_settings).unwrap() }),
    )
    .await;
    run(&svc, &h, "cancel_speech_model_download", json!({ "id": "nonexistent-model" })).await;
    run(&svc, &h, "cancel_decision_model_download", json!({ "id": "d3Lite" })).await;
    run(&svc, &h, "cancel_voice_model_download", json!({ "id": "phonon" })).await;
    run(&svc, &h, "cancel_image_model_download", json!({ "id": "flux2KleinQ4" })).await;
    run(
        &svc,
        &h,
        "dismiss_meeting_offer",
        json!({ "calendarId": calendar_id, "uid": "uid-1", "series": null, "never": true }),
    )
    .await;

    let recording_id = {
        // Taken for a rejoin of an earlier recording, so it can be kept apart
        // below.
        let earlier = Recording::new("Standup", None, jatayu_core::TemplateId::new());
        vault.save_recording(&earlier).unwrap();
        let mut recording = Recording::new("Design sync", None, jatayu_core::TemplateId::new());
        recording.continues = Some(earlier.id);
        let id = recording.id;
        vault.save_recording(&recording).unwrap();
        id
    };
    run(
        &svc,
        &h,
        "append_recording_chunk",
        json!({
            "id": recording_id.to_string(),
            "track": "mic",
            "seq": 0,
            "startMs": 0,
            "pcm": pcm_base64(1_600),
        }),
    )
    .await;
    // A line the person wrote down during the call, on the panel's recording
    // card: a write to the same row, announced as the recording changing.
    run(
        &svc,
        &h,
        "add_recording_note",
        json!({ "id": recording_id.to_string(), "text": "Ask about the budget" }),
    )
    .await;
    // It was not a rejoin: the person keeps it apart, as a note of its own.
    run(
        &svc,
        &h,
        "separate_recording",
        json!({ "id": recording_id.to_string(), "title": "Call on Zoom" }),
    )
    .await;

    // ---- assistant settings and memory --------------------------------------
    let agent_settings = AgentSettings { enabled: false, ..Default::default() };
    run(
        &svc,
        &h,
        "save_agent_settings",
        json!({ "settings": serde_json::to_value(&agent_settings).unwrap() }),
    )
    .await;
    // Reaching the person is the dream's job: a priority and the pauses are
    // the person's own writes into the assistant's book, and a pass asked for
    // by hand only queues a run, as `run_routine` does.
    run(&svc, &h, "set_priority", json!({ "horizon": "week", "text": "Ship the beta" })).await;
    // Feedback is offered by the dream, not by a command, so a note is put
    // in the book directly; the person's answer to it and what they say they
    // are working on are their own writes into the same book.
    let growth_note_id = {
        use jatayu_core::agent::growth::{GrowthSource, NoteDraft};
        let vault = svc.get().unwrap();
        let settings = vault.agent_settings().unwrap();
        let today = jatayu_core::agent::proactive::owner_day(svc.now(), &settings.zone());
        let at = svc.now();
        let (_, note) = vault
            .update_assistant_book(|book| {
                book.growth.offer(
                    NoteDraft {
                        source: GrowthSource::Life,
                        theme: "short replies".into(),
                        observation: "Your last five replies ran long.".into(),
                        suggestion: "Try three lines in the next one.".into(),
                        about: None,
                        focus: None,
                        check_days: None,
                        send_check: None,
                    },
                    &settings.growth,
                    today,
                    at,
                )
            })
            .unwrap();
        note.id
    };
    run(&svc, &h, "respond_growth_note", json!({ "id": growth_note_id, "response": "try" })).await;
    run(&svc, &h, "save_growth_focus", json!({ "focus": ["Shorter replies"] })).await;
    run(
        &svc,
        &h,
        "save_growth_settings",
        json!({ "settings": { "cadence": "fewAWeek", "sources": { "mail": false } } }),
    )
    .await;
    run(
        &svc,
        &h,
        "save_pauses",
        json!({ "pauses": [{ "from": "2026-12-20", "to": "2026-12-27", "why": "Away" }] }),
    )
    .await;
    // Thinking now is refused until the assistant is on and dreaming.
    let dreaming = AgentSettings { enabled: true, dreaming: true, ..Default::default() };
    run(
        &svc,
        &h,
        "save_agent_settings",
        json!({ "settings": serde_json::to_value(&dreaming).unwrap() }),
    )
    .await;
    run(&svc, &h, "think_now", json!({})).await;
    // A site given as an address is listed as its host, and taken off by any
    // spelling of it.
    run(&svc, &h, "trust_site", json!({ "site": "https://www.Docs.example/guide?page=2" })).await;
    run(&svc, &h, "untrust_site", json!({ "site": "docs.example" })).await;
    let read_there = json!({ "site": "https://shop.example/a?b=1" });
    run(&svc, &h, "allow_own_browser_site", read_there).await;
    run(&svc, &h, "forget_own_browser_site", json!({ "site": "shop.example" })).await;
    run(&svc, &h, "set_pronunciation", json!({ "word": "Siobhan", "say": "shiv-AWN" })).await;
    run(&svc, &h, "remove_pronunciation", json!({ "word": "siobhan" })).await;

    // ---- the models -----------------------------------------------------------
    let models = jatayu_core::llm::ModelSettings::default();
    run(
        &svc,
        &h,
        "save_model_settings",
        json!({ "settings": serde_json::to_value(&models).unwrap() }),
    )
    .await;
    run(&svc, &h, "set_model_key", json!({ "tier": "medium", "key": "sk-test-key" })).await;
    run(&svc, &h, "clear_model_key", json!({ "tier": "medium" })).await;

    // ---- backups --------------------------------------------------------------
    //
    // Left switched off, so saving wakes the scheduler for nothing; `run_backup`
    // itself is skipped (it copies the vault in the background), and stopping
    // one that is not running is a no-op that still answers.
    let backups = tempfile::tempdir().unwrap();
    run(
        &svc,
        &h,
        "save_backup_settings",
        json!({ "settings": {
            "enabled": false,
            "destination": { "type": "folder", "path": backups.path() },
            "everyHours": 24,
            "keep": 7,
            "includeConfig": true,
        } }),
    )
    .await;
    run(
        &svc,
        &h,
        "set_backup_keys",
        json!({ "accessKeyId": "AKIDEXAMPLE", "secretAccessKey": "secret" }),
    )
    .await;
    run(&svc, &h, "clear_backup_keys", json!({})).await;
    run(&svc, &h, "cancel_backup", json!({})).await;
    run(&svc, &h, "carry_on_backups", json!({})).await;

    // ---- connections -----------------------------------------------------------
    //
    // Nothing here connects: adding, editing and signing out only write the
    // vault. Checking a connection and signing one in reach a server, and are
    // skipped above.
    {
        let added = run(
            &svc,
            &h,
            "add_connection",
            json!({
                "preset": "github",
                "name": "GitHub",
                "transport": { "type": "http", "url": "https://api.githubcopilot.com/mcp/" },
                "auth": { "type": "bearer" },
            }),
        )
        .await;
        let id = added["connection"]["id"].clone();
        let mut connection = added["connection"].clone();
        connection["name"] = json!("Work GitHub");
        run(&svc, &h, "update_connection", json!({ "connection": connection })).await;
        run(&svc, &h, "set_connection_secrets", json!({ "id": id, "bearer": "ghp_example" })).await;
        run(
            &svc,
            &h,
            "set_connection_tool_policy",
            json!({ "id": id, "tool": "create_issue", "policy": "off" }),
        )
        .await;
        run(&svc, &h, "sign_out_connection", json!({ "id": id })).await;
        run(&svc, &h, "cancel_connection_sign_in", json!({ "signInId": "nothing-pending" })).await;
        run(&svc, &h, "remove_connection", json!({ "id": id })).await;
    }

    // ---- notices ---------------------------------------------------------------
    //
    // The person's half -- standing requests, choices per source, being away
    // -- announces `notice`. Marking notices seen writes only the router's
    // log, which announces nothing (it is `unannounced`); it runs here
    // against a notice recorded the way today's paths record one, through
    // `notice_delivered`, which itself raises nothing. Answering one is
    // skipped above: only a helper's notice takes an answer, and that answer
    // goes to the helper's server.
    {
        let made = run(
            &svc,
            &h,
            "add_standing_request",
            json!({
                "source": "helpers",
                "channel": "voice",
                "until": { "type": "endOfDay" },
                "said": "keep me posted on the agents by voice",
            }),
        )
        .await;
        run(&svc, &h, "end_standing_request", json!({ "id": made["id"] })).await;
        run(
            &svc,
            &h,
            "save_notice_prefs",
            json!({ "prefs": [{ "source": "feed", "muted": true }], "limitPerHour": 6 }),
        )
        .await;
        run(&svc, &h, "set_away", json!({ "said": "out on a hike" })).await;
        run(&svc, &h, "end_away", json!({})).await;

        let notice = jatayu_core::notice::Notice::new(
            "routines",
            "Evening review",
            "Your evening review is ready",
            jatayu_core::notice::Urgency::Normal,
            Timestamp::now(),
        )
        .with_domain(Some("agent"));
        let recorded =
            svc.notice_delivered(notice, &[jatayu_core::notice::Channel::Desktop]).to_string();
        let leftover = h.take();
        assert!(leftover.is_empty(), "recording a notice announced a change: {leftover:?}");
        run(&svc, &h, "mark_notices_seen", json!({ "ids": [recorded] })).await;

        // A phone's notifications: the vault's key, a phone added and taken
        // off again (RFC 8291's example browser keys), and a call that has
        // already ended declined -- none of it reaches the network.
        run(&svc, &h, "push_public_key", json!({})).await;
        let phone = run(
            &svc,
            &h,
            "add_push_phone",
            json!({
                "endpoint": "https://web.push.apple.com/QExampleOnly",
                "p256dh": "BCVxsr7N_eNgVRqvHtD0zTZsEc6-VV-JvLexhqUzORcxaOzi6-AYWXvTBHm4bjyPjs7Vd8pZGH6SRpkNtoIAiw4",
                "auth": "BTBZMqHH6r4Tts7J_aSIgg",
                "label": "iPhone · Safari",
            }),
        )
        .await;
        run(&svc, &h, "set_push_preview", json!({ "id": phone["id"], "preview": "hidden" })).await;
        run(&svc, &h, "remove_push_phone", json!({ "id": phone["id"] })).await;
        // The phone app's address, and the person's own Apple key for it
        // (a throwaway P-256 key made for tests; it signs nothing real).
        run(
            &svc,
            &h,
            "save_apple_push_key",
            json!({
                "key": "-----BEGIN PRIVATE KEY-----\n\
                        MIGHAgEAMBMGByqGSM49AgEGCCqGSM49AwEHBG0wawIBAQQgc4pGBIk5K3JU6y2Q\n\
                        LYReJj4z936n7+fdtBzwETRoQ/uhRANCAASdT61WUOLjqtXXRp+AHozr7M+V1WNb\n\
                        XZG/3RSgAqdb2DiCkew1dG/vLAbK5CBdlYb82iecluGhV+y7hjXez4Cy\n\
                        -----END PRIVATE KEY-----\n",
                "keyId": "ABC123DEFG",
                "teamId": "TEAM123456",
            }),
        )
        .await;
        let app = run(
            &svc,
            &h,
            "add_app_phone",
            json!({
                "token": "a1b2c3d4e5f60718293a4b5c6d7e8f90a1b2c3d4e5f60718293a4b5c6d7e8f90",
                "topic": "app.example.jatayu",
                "sandbox": true,
                "label": "iPhone",
            }),
        )
        .await;
        call(&svc, &h, "apple_push_key", json!({})).await;
        let held = json!([{ "key": "reminder:1", "at": "2030-01-01T09:00:00Z" }]);
        run(
            &svc,
            &h,
            "hold_phone_reminders",
            json!({
                "endpoint": "a1b2c3d4e5f60718293a4b5c6d7e8f90a1b2c3d4e5f60718293a4b5c6d7e8f90",
                "held": held,
            }),
        )
        .await;
        run(&svc, &h, "remove_push_phone", json!({ "id": app["id"] })).await;
        run(&svc, &h, "clear_apple_push_key", json!({})).await;
        run(&svc, &h, "decline_call", json!({ "call": "ended" })).await;
        run(&svc, &h, "hold_call", json!({ "call": "ended" })).await;
    }

    // ---- files -----------------------------------------------------------------
    //
    // A folder of its own in a temporary directory, never `~/Jatayu`. What
    // adds a file is `run_settled`: the call answers when the bytes are in
    // place, and a background job reads the file and announces it after.
    {
        let files_home = tempfile::tempdir().unwrap();
        let files_src = tempfile::tempdir().unwrap();
        let folder = files_home.path().join("Jatayu");
        let now = Timestamp::now();

        run(&svc, &h, "set_up_files_folder", json!({ "path": folder })).await;
        let mut files_settings =
            call(&svc, &h, "files_status", json!({})).await["settings"].clone();
        files_settings["trashDays"] = json!(14);
        run(&svc, &h, "save_files_settings", json!({ "settings": files_settings })).await;
        run(&svc, &h, "create_folder", json!({ "dir": "", "name": "Trips" })).await;

        // Picked: two files copied in by path, each read and drawn after.
        let mut png = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgb8(image::RgbImage::new(8, 8))
            .write_to(&mut png, image::ImageFormat::Png)
            .unwrap();
        let png = png.into_inner();
        let photo = files_src.path().join("photo.png");
        let notes = files_src.path().join("notes.txt");
        std::fs::write(&photo, &png).unwrap();
        std::fs::write(&notes, b"Packed the tent and the stove.").unwrap();
        let imported = run_settled(
            &svc,
            &h,
            "import_files",
            json!({ "paths": [photo, notes], "dir": "Trips", "origin": "files", "encrypted": false }),
        )
        .await;
        let photo_id = imported[0]["id"].clone();
        let notes_id = imported[1]["id"].clone();

        // Uploaded: begun, sent in a chunk -- not a command, its body is bytes
        // -- and finished; and another begun and given up.
        let ticket = run(
            &svc,
            &h,
            "begin_upload",
            json!({ "name": "upload.txt", "size": 11, "dir": "Trips", "origin": "files", "encrypted": false }),
        )
        .await;
        let upload = ticket["upload"].as_str().unwrap().to_string();
        let received = jatayu_service::domains::files::upload_chunk(
            svc.clone(),
            Ctx::local(),
            upload.clone(),
            0,
            b"hello world".to_vec(),
        )
        .await
        .unwrap();
        assert_eq!(received, 11);
        let uploaded = run_settled(&svc, &h, "finish_upload", json!({ "upload": upload })).await;
        let uploaded_id = uploaded["id"].clone();
        // Its content replaced in place, as a desktop's synced folder does:
        // a new upload of the same kind, swapped in only if the file still
        // holds what the desktop last saw.
        let base = uploaded["hash"].as_str().unwrap_or_default().to_string();
        let ticket = run(
            &svc,
            &h,
            "begin_upload",
            json!({ "name": "upload.txt", "size": 11, "dir": "Trips", "origin": "files", "encrypted": false }),
        )
        .await;
        let again = ticket["upload"].as_str().unwrap().to_string();
        jatayu_service::domains::files::upload_chunk(
            svc.clone(),
            Ctx::local(),
            again.clone(),
            0,
            b"hello again".to_vec(),
        )
        .await
        .unwrap();
        run_settled(
            &svc,
            &h,
            "replace_file_content",
            json!({ "id": uploaded_id, "upload": again, "baseHash": base }),
        )
        .await;
        let ticket = run(
            &svc,
            &h,
            "begin_upload",
            json!({ "name": "abandoned.bin", "size": 5, "dir": null, "origin": "files", "encrypted": null }),
        )
        .await;
        run(&svc, &h, "cancel_upload", json!({ "upload": ticket["upload"] })).await;

        // Organised: renamed, moved, a folder renamed and moved with them.
        run(&svc, &h, "rename_file", json!({ "id": photo_id, "name": "holiday.png" })).await;
        run(&svc, &h, "create_folder", json!({ "dir": "Trips", "name": "2026" })).await;
        run(&svc, &h, "move_files", json!({ "ids": [photo_id, notes_id], "dir": "Trips/2026" }))
            .await;
        run(&svc, &h, "rename_folder", json!({ "path": "Trips/2026", "name": "Summer" })).await;
        run(&svc, &h, "move_folder", json!({ "path": "Trips/Summer", "into": "" })).await;

        // Read: the text file made into a library item, and the documents'
        // index emptied to be read again. Neither waits for the index task,
        // which this test never starts.
        run(&svc, &h, "create_item_from_file", json!({ "file": notes_id })).await;
        run(&svc, &h, "reindex_documents", json!({})).await;
        run(
            &svc,
            &h,
            "import_practice_chapter",
            json!({ "fileId": notes_id, "label": "Packing", "make": "cards" }),
        )
        .await;
        // "Read now" on a text file: a document is simply read, which writes
        // nothing and announces nothing (a recording or a picture would be
        // queued for a model).
        run(&svc, &h, "extract_file", json!({ "id": notes_id })).await;
        run(
            &svc,
            &h,
            "update_files",
            json!({ "ids": [photo_id], "update": {
                "caption": "On the beach",
                "addTags": ["trip"],
                "favourite": true,
                "rating": 4,
            } }),
        )
        .await;
        run(&svc, &h, "stack_files", json!({ "top": photo_id, "others": [notes_id] })).await;
        run(&svc, &h, "unstack_files", json!({ "ids": [notes_id] })).await;
        run(&svc, &h, "set_file_encrypted", json!({ "id": notes_id, "encrypted": true })).await;
        run(&svc, &h, "set_file_encrypted", json!({ "id": notes_id, "encrypted": false })).await;
        run(
            &svc,
            &h,
            "set_file_thumbnail",
            json!({ "id": photo_id, "image": base64::engine::general_purpose::STANDARD.encode(&png) }),
        )
        .await;

        // Albums.
        let album = jatayu_core::files::Album {
            id: jatayu_core::id::AlbumId::new(),
            name: "Summer".into(),
            description: String::new(),
            cover: None,
            created_at: now,
            updated_at: now,
        };
        run(&svc, &h, "save_album", json!({ "album": album })).await;
        call(&svc, &h, "list_albums", json!({})).await;
        run(&svc, &h, "add_to_album", json!({ "id": album.id, "files": [photo_id] })).await;
        run(&svc, &h, "remove_from_album", json!({ "id": album.id, "files": [photo_id] })).await;
        run(&svc, &h, "delete_album", json!({ "id": album.id })).await;

        // Found: two files another program put in the folder, which a pass
        // catalogues and reads. Then a backup holds them, they go missing,
        // and one is brought back from it and the other forgotten.
        std::fs::write(folder.join("found.txt"), b"Left by a sync tool.").unwrap();
        std::fs::write(folder.join("gone.txt"), b"About to be lost.").unwrap();
        run(&svc, &h, "rescan_files", json!({})).await;
        let copy = jatayu_service::backup::run(
            vault.clone(),
            jatayu_service::backup::Plan {
                destination: jatayu_core::backup::Destination::Folder {
                    path: backups.path().display().to_string(),
                },
                keep: 7,
                config_dir: None,
                files: true,
                expect_existing: false,
                s3_keys: None,
                cache_dir: None,
                host: "test-host".into(),
                writer: None,
            },
            jatayu_service::backup::Progress::new(true),
        )
        .await
        .unwrap();
        assert!(copy.files > 0);
        // The place that copy went is the one the settings name, so it can be
        // taken over.
        run(&svc, &h, "take_over_backups", json!({})).await;
        std::fs::remove_file(folder.join("found.txt")).unwrap();
        std::fs::remove_file(folder.join("gone.txt")).unwrap();
        run(&svc, &h, "rescan_files", json!({})).await;
        let missing =
            call(&svc, &h, "list_files", json!({ "query": { "status": "missing" } })).await;
        let id_of = |name: &str| {
            missing["files"]
                .as_array()
                .unwrap()
                .iter()
                .find(|f| f["name"] == name)
                .unwrap_or_else(|| panic!("{name} is not among the missing files"))["id"]
                .clone()
        };
        run(&svc, &h, "restore_file_from_backup", json!({ "id": id_of("found.txt") })).await;
        run(&svc, &h, "forget_missing_files", json!({ "ids": [id_of("gone.txt")] })).await;

        // The trash: in, out, in and gone for good; and emptied; and a folder.
        run(&svc, &h, "trash_files", json!({ "ids": [notes_id] })).await;
        run(&svc, &h, "restore_files", json!({ "ids": [notes_id] })).await;
        run(&svc, &h, "trash_files", json!({ "ids": [notes_id] })).await;
        run(&svc, &h, "delete_files_forever", json!({ "ids": [notes_id] })).await;
        run(&svc, &h, "trash_files", json!({ "ids": [uploaded_id] })).await;
        run(&svc, &h, "empty_files_trash", json!({})).await;
        run(&svc, &h, "trash_folder", json!({ "path": "Summer" })).await;
        // No file here came from a note, so this says only that the setting
        // changed; the files it would seal are announced as they are sealed.
        run(&svc, &h, "seal_origin_files", json!({ "origins": ["notes"] })).await;
    }

    run(&svc, &h, "set_quick_ask", json!({ "name": "todo.parse", "on": true })).await;

    let mut memory = call(&svc, &h, "new_memory", json!({})).await;
    memory["text"] = json!("Prefers concise replies.");
    let memory_id = memory["id"].clone();
    run(&svc, &h, "save_memory", json!({ "memory": memory })).await;
    run(
        &svc,
        &h,
        "set_memory_origin",
        // Only a dream may set `inferred` -- `Vault::set_memory_origin`
        // refuses that by hand -- so this exercises the one transition a
        // person actually makes: striking a told memory out.
        json!({ "id": memory_id, "origin": "rejected" }),
    )
    .await;

    // The memory tree: a topic, a memory filed under it, and a change the
    // assistant made on its own put back. The change is written the way a
    // dream's tool writes one -- a memory it made, with its stamp -- because
    // nothing here runs a dream.
    let mut topic = call(&svc, &h, "new_memory_topic", json!({})).await;
    topic["name"] = json!("Habits");
    let topic_id = topic["id"].clone();
    run(&svc, &h, "save_memory_topic", json!({ "topic": topic })).await;
    run(&svc, &h, "file_memory", json!({ "id": memory_id, "topicId": topic_id })).await;
    {
        let vault = svc.get().unwrap();
        let made = jatayu_core::agent::Memory::inferred(
            "Walks after lunch.",
            jiff::civil::date(2026, 12, 10),
        );
        vault.save_memory(&made).unwrap();
        vault
            .record_change(
                None,
                jatayu_core::agent::changes::ChangeDraft {
                    tool: "remember".into(),
                    area: jatayu_core::agent::changes::ChangeArea::Memory,
                    summary: "Remembered that they walk after lunch".into(),
                    why: "Seen on three days.".into(),
                    before: Vec::new(),
                    created: vec![jatayu_core::agent::changes::RecordRef::Memory(made.id)],
                    event: None,
                },
            )
            .unwrap();
    }
    let changes = call(&svc, &h, "list_changes", json!({})).await;
    run(&svc, &h, "undo_change", json!({ "id": changes[0]["id"] })).await;
    // Destructive, so not part of the completeness check below, but its
    // announcement is pinned all the same.
    run(&svc, &h, "delete_memory_topic", json!({ "id": topic_id })).await;

    let mut skill = call(&svc, &h, "new_skill", json!({})).await;
    skill["name"] = json!("Plan a trip");
    skill["description"] = json!("Use when asked to plan a trip or multi-day travel.");
    skill["instructions"] =
        json!("Check the calendar for conflicts, check the weather, propose blocks.");
    run(&svc, &h, "save_skill", json!({ "skill": skill })).await;
    let library = call(&svc, &h, "skill_library", json!({})).await;
    let slug = library[0]["slug"].clone();
    run(&svc, &h, "add_library_skill", json!({ "slug": slug })).await;

    // ---- practice -------------------------------------------------------------
    //
    // Nothing here runs the background pass, so what would leave work behind
    // only writes it down. A round of questions and a case are seeded as the
    // pass would have written them. Saying something in a case and asking
    // about a marked one need a model (see SKIPPED_COMMANDS);
    // `import_practice_chapter` is with the files above, which have a document.
    let mut topic = call(&svc, &h, "new_practice_topic", json!({})).await;
    topic["name"] = json!("Rust");
    let topic = run(&svc, &h, "save_practice_topic", json!({ "topic": topic })).await;
    let topic_id = topic["id"].clone();
    let card =
        run(&svc, &h, "keep_practice_card", json!({ "statement": "A drop runs destructors." }))
            .await;
    let card_id = card["id"].clone();
    run(
        &svc,
        &h,
        "save_practice_card",
        json!({ "id": card_id, "statement": "Dropping runs destructors.", "questions": [] }),
    )
    .await;
    for state in ["retired", "learning"] {
        run(&svc, &h, "set_practice_card_state", json!({ "ids": [card_id], "state": state })).await;
    }
    run(&svc, &h, "move_practice_items", json!({ "ids": [card_id], "topicId": topic_id })).await;
    run(
        &svc,
        &h,
        "answer_practice_card",
        json!({ "id": card_id, "rung": "explain", "grade": "gotIt" }),
    )
    .await;
    run(
        &svc,
        &h,
        "undo_practice_answer",
        json!({ "id": card_id, "memory": null, "misses": 0, "state": "learning" }),
    )
    .await;
    run(&svc, &h, "retry_practice_item", json!({ "id": card_id })).await;
    run(&svc, &h, "seen_practice_item", json!({ "id": card_id })).await;
    run(
        &svc,
        &h,
        "split_practice_card",
        json!({ "id": card_id, "statements": ["A drop runs destructors.", "In reverse order."] }),
    )
    .await;
    let drafts = r#"[{ "ask": "What is the capital of France?", "answer": "Paris." }]"#;
    run(&svc, &h, "import_practice_text", json!({ "text": drafts })).await;

    // A set as the pass would have left it, planned and then written.
    run(&svc, &h, "new_practice_set", json!({ "about": "poker" })).await;
    let set = seed_practice(&svc.get().unwrap(), seeded_set(SetStage::Planned));
    let parts = json!([{ "name": "Odds", "lines": [{ "text": "Nine outs are 35%." }] }]);
    let plan = json!({ "id": set, "title": "Poker", "parts": parts });
    run(&svc, &h, "save_practice_plan", plan).await;
    run(&svc, &h, "replan_practice_set", json!({ "id": set, "wish": "shorter" })).await;
    let set = seed_practice(&svc.get().unwrap(), seeded_set(SetStage::Planned));
    run(&svc, &h, "write_practice_set", json!({ "id": set })).await;
    let set = seed_practice(&svc.get().unwrap(), seeded_set(SetStage::Ready));
    let card = json!({ "id": set, "part": 0, "line": 0, "leftOut": false });
    run(&svc, &h, "save_practice_set_card", card).await;
    let added = run(&svc, &h, "add_practice_set", json!({ "id": set })).await;
    run(&svc, &h, "remove_practice_batch", json!({ "batch": added["batch"], "undo": true })).await;
    let deck = json!({ "source": { "text": "hola\thello" }, "name": "Spanish" });
    let added = run_deck(&svc, &h, deck).await;
    let here = json!({ "batch": added["batch"], "topicId": added["topicId"] });
    run(&svc, &h, "remove_practice_batch", here).await;

    run(&svc, &h, "find_practice_gaps", json!({ "topicId": topic_id })).await;
    let round = seed_practice(&svc.get().unwrap(), seeded_round());
    run(
        &svc,
        &h,
        "answer_practice_gap",
        json!({ "id": round, "part": 0, "question": 0, "grade": "missed" }),
    )
    .await;
    run(&svc, &h, "finish_practice_gaps", json!({ "id": round })).await;
    run(&svc, &h, "take_practice_offers", json!({ "id": round, "offers": [0] })).await;

    run(&svc, &h, "new_practice_case", json!({ "mode": "decide", "about": "pricing" })).await;
    let case = seed_practice(&svc.get().unwrap(), seeded_case());
    run(&svc, &h, "finish_practice_case", json!({ "id": case, "answer": "Decline." })).await;
    run(&svc, &h, "mark_practice_case_yourself", json!({ "id": case })).await;
    run(&svc, &h, "set_practice_mark", json!({ "id": case, "mark": 0, "struck": true })).await;
    run(&svc, &h, "try_practice_case_again", json!({ "id": case })).await;
    run(&svc, &h, "delete_practice_items", json!({ "ids": [case] })).await;
    run(&svc, &h, "delete_practice_topic", json!({ "id": topic_id })).await;

    // ---- routines and runs ---------------------------------------------------
    let mut routine = call(&svc, &h, "new_routine", json!({})).await;
    routine["name"] = json!("Evening review");
    routine["instructions"] = json!("Summarise the day.");
    let routine_id = routine["id"].clone();
    run(&svc, &h, "save_routine", json!({ "routine": routine })).await;

    // `run_routine` only queues -- see its own doc in
    // `domains::routines`: runs happen one at a time, off the scheduler's
    // own tick, never inline in the command. So this is offline and
    // synchronous, with nothing left running once it returns.
    let queued_run = run(&svc, &h, "run_routine", json!({ "id": routine_id })).await;
    let run_id = queued_run["id"].clone();
    run(&svc, &h, "mark_runs_seen", json!({ "ids": [run_id] })).await;

    // A brief: switched on, which makes its routine the first time.
    run(&svc, &h, "set_brief", json!({ "kind": "morning", "on": true })).await;

    // ---- jobs ------------------------------------------------------------------
    //
    // `start_research` only queues -- see `domains::jobs`: the worker picks a
    // job up on its own loop, and nothing in this test starts it, so the job
    // stays exactly where it was put. The thread it is to come back to is
    // saved straight into the vault, since there is no command that mints a
    // conversation without asking a model.
    let asking = jatayu_core::Conversation::new();
    vault.save_conversation(&asking).unwrap();
    let started = run(
        &svc,
        &h,
        "start_research",
        json!({
            "question": "Which heat pumps suit a 1930s semi?",
            "brief": "Solid walls, no loft insulation yet.",
            "conversationId": asking.id.to_string(),
        }),
    )
    .await;
    let job_id = started["id"].clone();
    run(&svc, &h, "mark_jobs_seen", json!({ "ids": [job_id] })).await;
    run(&svc, &h, "cancel_job", json!({ "id": job_id })).await;
    run(&svc, &h, "delete_job", json!({ "id": job_id })).await;

    run(
        &svc,
        &h,
        "rename_conversation",
        json!({ "id": asking.id.to_string(), "title": "Heat pumps" }),
    )
    .await;

    run(
        &svc,
        &h,
        "pin_conversation",
        json!({ "id": asking.id.to_string(), "title": "Heat pumps", "emoji": "\u{1f525}" }),
    )
    .await;
    run(&svc, &h, "unpin_conversation", json!({ "id": asking.id.to_string() })).await;

    // Nothing is parked on this id -- `Pending::answer` says so plainly
    // rather than erroring (see `crate::agent::Pending`'s own unit test),
    // which is what makes this reachable with no in-flight turn at all.
    run(
        &svc,
        &h,
        "confirm_tool_call",
        json!({ "callId": "nonexistent-call-id", "approved": true, "later": false }),
    )
    .await;

    // The same for a stop: nothing is running on a thread nobody has
    // written in, and `Pending::cancel` answers false rather than erroring
    // (see `crate::agent`'s own unit tests). A stop announces nothing of its
    // own -- the turn it stops does, as it winds up.
    run(
        &svc,
        &h,
        "cancel_turn",
        json!({ "conversationId": jatayu_core::ConversationId::new().to_string() }),
    )
    .await;

    // ---- proposals -------------------------------------------------------
    let proposal1 = seed_note_proposal(&vault, "Trip notes");
    run(&svc, &h, "accept_proposal", json!({ "id": proposal1.id.to_string() })).await;

    let proposal2 = seed_note_proposal(&vault, "Second trip");
    run(
        &svc,
        &h,
        "decline_proposal",
        json!({ "id": proposal2.id.to_string(), "reason": { "type": "wrongTime" } }),
    )
    .await;

    let proposal3 = seed_note_proposal(&vault, "Third trip");
    run(&svc, &h, "mark_proposals_seen", json!({ "ids": [proposal3.id.to_string()] })).await;

    // ---- journal housekeeping, none of it lock-state changing ---------------
    run(&svc, &h, "touch", json!({})).await;
    run(&svc, &h, "poll_auto_lock", json!({})).await;
    run(&svc, &h, "set_auto_lock", json!({ "seconds": 900 })).await;
    run(&svc, &h, "set_forget_key", json!({ "seconds": 0 })).await;
    run(&svc, &h, "flush", json!({})).await;

    // ---- the assistant's write tools, through run_tool -----------------------
    //
    // Every one of them, seeded from the records above: none needs the
    // network, an account, a model provider or a microphone. Most do not
    // announce anything at all through this door -- `run_tool`'s own
    // `change_of_direct_call` only names an event for the ten mail tools it
    // lists, which is today's real behaviour and precisely what phase 7 is
    // not allowed to change quietly. That asymmetry, not a mistake in this
    // test, is why most entries below carry an empty `events` array.
    run_tool_call(
        &svc,
        &h,
        "create_entry",
        json!({ "journal_id": journal_id, "body": "Written by a tool." }),
    )
    .await;
    run_tool_call(
        &svc,
        &h,
        "update_entry",
        json!({ "entry_id": entry_id, "title": "Updated by a tool" }),
    )
    .await;
    run_tool_call(&svc, &h, "create_goal", json!({ "area_id": area_id, "title": "A tool's goal" }))
        .await;
    run_tool_call(
        &svc,
        &h,
        "update_goal",
        json!({ "goal_id": goal_id, "title": "A tool's renamed goal" }),
    )
    .await;
    run_tool_call(
        &svc,
        &h,
        "set_purpose",
        json!({ "kind": "task", "id": task_id, "area_id": area_id }),
    )
    .await;
    run_tool_call(
        &svc,
        &h,
        "create_item",
        json!({ "shelf_id": kind_id, "title": "A tool's item" }),
    )
    .await;
    run_tool_call(
        &svc,
        &h,
        "update_item",
        json!({ "item_id": item1_id, "title": "A tool's renamed item" }),
    )
    .await;
    run_tool_call(&svc, &h, "create_note", json!({ "body": "A tool's note." })).await;
    run_tool_call(
        &svc,
        &h,
        "update_note",
        json!({ "note_id": note_id, "title": "A tool's renamed note" }),
    )
    .await;
    let tool_project =
        run_tool_call(&svc, &h, "create_project", json!({ "name": "Tool project" })).await;
    let tool_project_id = tool_project["id"].clone();
    run_tool_call(
        &svc,
        &h,
        "update_project",
        json!({ "project_id": tool_project_id, "name": "Tool project renamed" }),
    )
    .await;
    let tool_task = run_tool_call(
        &svc,
        &h,
        "create_task",
        json!({ "title": "A tool's task", "project_id": project_id }),
    )
    .await;
    let tool_task_id = tool_task["id"].clone();
    run_tool_call(
        &svc,
        &h,
        "update_task",
        json!({ "task_id": tool_task_id, "title": "A tool's renamed task" }),
    )
    .await;
    run_tool_call(
        &svc,
        &h,
        "create_time_block",
        json!({ "date": today(), "start_time": "09:00", "end_time": "09:30", "label": "Focus" }),
    )
    .await;
    run_tool_call(&svc, &h, "log_reading", json!({ "tracker_id": tracker_id, "value": 1 })).await;
    run_tool_call(
        &svc,
        &h,
        "log_sets",
        json!({
            "exercises": [{
                "exercise": "Barbell Squat",
                "sets": [{ "reps": 5, "weight": 100, "unit": "kg" }],
            }],
        }),
    )
    .await;
    let tool_routine = run_tool_call(
        &svc,
        &h,
        "create_routine",
        json!({ "name": "Tool routine", "instructions": "Check the inbox.", "at": "08:30" }),
    )
    .await;
    let tool_routine_id = tool_routine["id"].clone();
    run_tool_call(
        &svc,
        &h,
        "update_routine",
        json!({ "routine_id": tool_routine_id, "name": "Tool routine renamed" }),
    )
    .await;
    run_tool_call(&svc, &h, "run_routine", json!({ "routine_id": tool_routine_id })).await;
    run_tool_call(&svc, &h, "remember", json!({ "fact": "Prefers short summaries." })).await;

    // A second thread and message, kept apart from the mail commands' own
    // above so a tool run here is never the second write to an
    // already-archived-and-trashed thread -- nothing about `apply_thread_ops`
    // requires that separation, but nothing about this test should have to
    // reason about it either.
    let thread2_id = seed_thread(&vault, mail_account_id, inbox_id, 2, "A second message");
    let message2_id = {
        let messages = vault.thread(thread2_id).unwrap().1;
        messages[0].id
    };
    run_tool_call(&svc, &h, "archive_thread", json!({ "thread_id": thread2_id.to_string() })).await;
    run_tool_call(
        &svc,
        &h,
        "mark_read",
        json!({ "thread_id": thread2_id.to_string(), "read": true }),
    )
    .await;
    run_tool_call(
        &svc,
        &h,
        "move_thread",
        json!({ "thread_id": thread2_id.to_string(), "to": "archive" }),
    )
    .await;
    let snooze_until = (Timestamp::now() + SignedDuration::from_hours(2)).to_string();
    run_tool_call(
        &svc,
        &h,
        "snooze_thread",
        json!({ "thread_id": thread2_id.to_string(), "until": snooze_until }),
    )
    .await;
    run_tool_call(
        &svc,
        &h,
        "label_thread",
        json!({ "thread_id": thread2_id.to_string(), "label": "Follow up" }),
    )
    .await;
    run_tool_call(&svc, &h, "trash_thread", json!({ "thread_id": thread2_id.to_string() })).await;
    let drafted = run_tool_call(
        &svc,
        &h,
        "draft_message",
        json!({
            "account_id": mail_account_id.to_string(),
            "to": ["someone@example.com"],
            "subject": "Hi",
            "body_html": "<p>hi</p>",
        }),
    )
    .await;
    let tool_draft_id = drafted["id"].clone();
    run_tool_call(
        &svc,
        &h,
        "update_draft",
        json!({ "draft_id": tool_draft_id, "subject": "Updated subject" }),
    )
    .await;
    run_tool_call(
        &svc,
        &h,
        "draft_reply",
        json!({ "message_id": message2_id.to_string(), "body_html": "<p>reply</p>" }),
    )
    .await;

    // ---- the isolated lock-and-password block -------------------------
    //
    // Its own vault, because `lock`, `unlock` and `change_password` alter
    // exactly the state every command above depends on: run them against
    // the shared vault and every later call would be reasoning about a
    // vault that just changed keys or shut its door.
    {
        let (pw_svc, _pw_dir) = support::vault::service(Some("correct horse"));
        pw_svc.set_events(h.clone());
        run(&pw_svc, &h, "verify_password", json!({ "password": "correct horse" })).await;
        run(
            &pw_svc,
            &h,
            "change_password",
            json!({ "current": "correct horse", "next": "new password stronger" }),
        )
        .await;
        run(&pw_svc, &h, "lock", json!({})).await;
        run_starting(&pw_svc, &h, "unlock", json!({ "password": "new password stronger" })).await;
        // The recovery code: set, used while locked to choose a new password
        // (which answers a fresh code), and taken away.
        let issued =
            run(&pw_svc, &h, "set_recovery_code", json!({ "password": "new password stronger" }))
                .await;
        let code = issued["code"].as_str().expect("a recovery code").to_string();
        run(&pw_svc, &h, "lock", json!({})).await;
        run(
            &pw_svc,
            &h,
            "reset_password_with_recovery",
            json!({ "code": code, "next": "third password strongest" }),
        )
        .await;
        run_starting(&pw_svc, &h, "unlock", json!({ "password": "third password strongest" }))
            .await;
        run(&pw_svc, &h, "clear_recovery_code", json!({ "password": "third password strongest" }))
            .await;
    }

    // ---- the scheduler: one tick, a due routine and an expiring proposal ----
    let scheduler_events = run_scheduler_tick_section().await;

    // ---- completeness: every write command was run, or was named above ----
    let executed = h.executed.lock().unwrap().clone();
    let mut missing = Vec::new();
    for cmd in command::catalog() {
        if cmd.effect != Effect::Write {
            continue;
        }
        let skipped = SKIPPED_COMMANDS.iter().any(|(n, _)| *n == cmd.name);
        if !executed.contains(cmd.name) && !skipped {
            missing.push(cmd.name);
        }
    }
    assert!(
        missing.is_empty(),
        "write commands neither run by this test nor listed in SKIPPED_COMMANDS: {missing:?}"
    );
    for (name, reason) in SKIPPED_COMMANDS {
        assert!(
            !executed.contains(*name),
            "{name} is listed as skipped ({reason}) but this test actually ran it; \
             move it out of SKIPPED_COMMANDS"
        );
    }

    // ---- the snapshot -------------------------------------------------------
    let mut skipped_sorted: Vec<&(&str, &str)> = SKIPPED_COMMANDS.iter().collect();
    skipped_sorted.sort_by_key(|(name, _)| *name);

    let doc = json!({
        "commands": h.commands.lock().unwrap().clone(),
        "skippedCommands": skipped_sorted
            .iter()
            .map(|(name, reason)| json!({ "name": name, "reason": reason }))
            .collect::<Vec<_>>(),
        "tools": h.tools.lock().unwrap().clone(),
        "schedulerTick": scheduler_events,
    });
    let current = format!("{}\n", serde_json::to_string_pretty(&doc).unwrap());

    support::compare(
        &snapshot_path(),
        &current,
        "the change events a write command or assistant tool announces have changed.\n\n\
         This is phase 0.4 of docs/plans/architecture-refactor.md's regression net: a \
         refactor may not change the number, kind, ids or origin of any change event, so a \
         diff here means production behaviour moved, not just this test.",
        "UPDATE_SURFACE=1 cargo test -p jatayu-service --test change_events",
    );
}

/// A list of subscriptions as another reader would export it: one feed in a
/// folder and one without. Nothing here is fetched -- the refresher asks for
/// a source with no fetch state in its own time.
const OPML: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<opml version="2.0">
  <head><title>Subscriptions</title></head>
  <body>
    <outline text="Tech" title="Tech">
      <outline type="rss" text="Example" title="Example" xmlUrl="https://feeds.example.com/a.xml" htmlUrl="https://example.com"/>
    </outline>
    <outline type="rss" text="Other" title="Other" xmlUrl="https://feeds.example.com/b.xml"/>
  </body>
</opml>"#;

/// Two lines a bank's export might hold, both for the rule above to find.
const MONEY_CSV: &str =
    "Date,Payee,Amount\n2026-10-02,Corner Bakery,-3.50\n2026-10-03,Corner Bakery,-4.25\n";

/// `count` stories under `source`, newest first, each an hour apart -- the
/// light half of what a refresh would have stored, which is all a state
/// change needs to find.
fn seed_stories(vault: &jatayu_core::Vault, source: NewsSourceId, count: usize) -> Vec<StoryId> {
    let now = Timestamp::now();
    let (mut stories, mut ids) = (Vec::new(), Vec::new());
    for n in 0..count {
        let key = vault.news_key(&format!("https://letters.example/issue-{n}")).unwrap();
        let published = now - SignedDuration::from_hours(n as i64 + 1);
        let mut story = Story::new(source, key, format!("Issue {n}"), published);
        story.url = format!("https://letters.example/issue-{n}");
        story.author = "A. Writer".into();
        story.summary = format!("What happened in issue {n}.");
        ids.push(story.id);
        stories.push((story, None));
    }
    vault.insert_stories(&stories).unwrap();
    ids
}

/// A real `Thread`, seeded the only way one can be: through
/// `Vault::ingest_mail`, which is what actually computes the aggregate row
/// `apply_thread_ops`-based commands read. `uid` only has to be unique
/// within the mailbox it lands in.
fn seed_thread(
    vault: &jatayu_core::Vault,
    account: jatayu_core::AccountId,
    mailbox: MailboxId,
    uid: u32,
    subject: &str,
) -> ThreadId {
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
        subject: subject.to_string(),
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

/// An item written straight into the vault, as the background pass would have
/// left it.
fn seed_practice(vault: &jatayu_core::Vault, body: PracticeBody) -> PracticeItemId {
    let item = PracticeItem::new(None, PracticeOrigin::Prepared, body, Timestamp::now());
    vault.add_practice_item(&item).unwrap();
    item.id
}

/// A round of two questions, ready to be answered.
fn seeded_round() -> PracticeBody {
    let mut round = PracticeGaps::new("Rust");
    round.phase = PracticePhase::Ready;
    let question = |ask: &str| GapQuestion {
        question: PracticeQuestion {
            rung: Rung::Recall,
            ask: PracticeContent::text(ask),
            answer: PracticeContent::text("The owner."),
            mistakes: Vec::new(),
        },
        statement: "Who frees a value.".into(),
        said: String::new(),
        grade: None,
    };
    round.parts =
        vec![GapPart { name: "Ownership".into(), questions: vec![question("1?"), question("2?")] }];
    PracticeBody::Gaps(round)
}

/// A set of one card.
fn seeded_set(stage: SetStage) -> PracticeBody {
    let card = SetCard {
        statement: "Nine outs are 35%.".into(),
        questions: vec![PracticeQuestion {
            rung: Rung::Recall,
            ask: PracticeContent::text("Nine outs?"),
            answer: PracticeContent::text("35%"),
            mistakes: Vec::new(),
        }],
        ..SetCard::default()
    };
    let card = (stage == SetStage::Ready).then_some(card);
    let line = SetLine { text: "Nine outs are 35%.".into(), card, ..SetLine::default() };
    PracticeBody::Set(PracticeSet {
        title: "Poker".into(),
        stage,
        parts: vec![SetPart { name: "Odds".into(), lines: vec![line], ..SetPart::default() }],
        ..PracticeSet::new("poker", SetFrom::Nothing)
    })
}

/// A decision, ready to be made.
fn seeded_case() -> PracticeBody {
    let mut case = PracticeCase::new(CaseMode::Decide, "selling");
    case.title = "The offer".into();
    case.brief = PracticeContent::text("Somebody wants to buy the company.");
    case.judged_on = vec!["Asks before deciding".into()];
    case.phase = PracticePhase::Ready;
    PracticeBody::Case(case)
}

/// A pending "create a note" proposal, exactly `tests/proposals.rs`'s own
/// `seed_note_proposal`: the shared fixture two test files in this crate
/// both build by hand is where the drift starts, and this one is small
/// enough that copying it beside its sibling was simpler than adding a
/// third crate to `support` for one function three tests use.
fn seed_note_proposal(vault: &jatayu_core::Vault, title: &str) -> Proposal {
    let proposal = Proposal::new(
        Payload::Create { record: ProposedRecord::Note(Note::written(title, "x")) },
        "Create note",
        Timestamp::now(),
        "UTC",
    );
    vault.save_proposal(&proposal).unwrap();
    proposal
}

/// A vault whose assistant is pointed at a scripted local model -- a
/// `TcpListener` on loopback speaking just enough of the Chat Completions
/// shape to answer one turn -- and nothing else, adapted from
/// `tests/routines.rs`'s own `fake_model`/`service`. No key, no real
/// network, no bill; the "provider" this test's own module doc says is
/// fine to depend on is this one, not a real endpoint.
async fn run_scheduler_tick_section() -> Vec<Value> {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let (stop_tx, mut stop_rx) = tokio::sync::watch::channel(false);
    tokio::spawn(async move {
        loop {
            let accepted = tokio::select! {
                r = listener.accept() => r,
                _ = stop_rx.changed() => break,
            };
            let Ok((mut socket, _)) = accepted else { break };
            tokio::spawn(async move {
                use tokio::io::{AsyncReadExt, AsyncWriteExt};
                let mut buf = vec![0u8; 64 * 1024];
                let _ = socket.read(&mut buf).await;
                let body = scripted_reply("Nothing urgent today.");
                let response = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-cache\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = socket.write_all(response.as_bytes()).await;
                let _ = socket.flush().await;
            });
        }
    });
    let endpoint = format!("http://127.0.0.1:{port}/v1");

    let dir = tempfile::tempdir().unwrap();
    let config = jatayu_core::VaultConfig {
        name: "Test".into(),
        backend: "sqlite".into(),
        settings: Default::default(),
        password: None,
        kdf: jatayu_core::crypto::KdfParams::insecure_fast(),
        auto_lock_seconds: 900,
        forget_key_seconds: 0,
    };
    let vault = jatayu_vault::create(dir.path(), config).unwrap();
    vault.save_journal(&jatayu_core::Journal::new("Journal")).unwrap();

    let settings = AgentSettings {
        enabled: true,
        // UTC throughout, on the same reasoning `tests/routines.rs` gives:
        // this is about the scheduler, not about the machine running it.
        timezone: Some("UTC".into()),
        ..Default::default()
    };
    vault.save_agent_settings(&settings).unwrap();
    let mut models = jatayu_core::llm::ModelSettings::default();
    models.medium.connection.base_url = Some(endpoint);
    models.medium.model.model = "scripted".into();
    vault.save_model_settings(&models).unwrap();

    let svc = Arc::new(Service::new());
    let vault = svc.set(vault);
    let h = Arc::new(Harness::default());
    svc.set_events(h.clone());

    // A routine whose moment was a minute ago, so one tick runs it -- the
    // same construction `tests/routines.rs`'s `due_now` uses.
    let now = vault.agent_settings().unwrap().now();
    let then = now.timestamp() - jiff::SignedDuration::from_mins(1);
    let local = then.to_zoned(now.time_zone().clone());
    let mut routine = jatayu_core::Routine::new(
        "Morning brief",
        "Say what is due today.",
        Trigger::Schedule {
            at: jiff::civil::time(local.hour(), local.minute(), 0, 0),
            days: vec![],
            day_of_month: None,
        },
    );
    routine.created_at = then - jiff::SignedDuration::from_hours(1);
    vault.save_routine(&routine).unwrap();

    // A proposal already past its own deadline, exactly
    // `tests/proposals.rs`'s `the_sweep_expires_a_pending_proposal_past_its_own_deadline`.
    let mut proposal = seed_note_proposal(&vault, "Overdue");
    proposal.expires_at = Timestamp::now() - jiff::SignedDuration::from_secs(1);
    vault.save_proposal(&proposal).unwrap();

    scheduler::tick(&svc).await;

    // Nothing left running: `resume` (what a due routine's execution calls)
    // awaits the whole turn before `tick` itself returns, and the proposal
    // sweep above is a synchronous pass over already-loaded rows -- so
    // there is nothing to wait for here, and nothing that could still land
    // an event after this point.
    let _ = stop_tx.send(true);

    h.take()
}

/// One fixed reply, as a stream of Chat Completions chunks -- the harness
/// streams every turn, so a plain JSON body is refused on its content type
/// before anything reads it. Trimmed from `tests/routines.rs`'s own `reply`
/// to the one shape this test needs: a plain answer, no tool call.
fn scripted_reply(text: &str) -> String {
    let mut out = String::new();
    let chunk1 = json!({
        "id": "chatcmpl-test",
        "object": "chat.completion.chunk",
        "created": 0,
        "model": "scripted",
        "choices": [{ "index": 0, "delta": { "role": "assistant", "content": text }, "finish_reason": null }],
    });
    out.push_str(&format!("data: {chunk1}\n\n"));
    let chunk2 = json!({
        "id": "chatcmpl-test",
        "object": "chat.completion.chunk",
        "created": 0,
        "model": "scripted",
        "choices": [{ "index": 0, "delta": {}, "finish_reason": "stop" }],
    });
    out.push_str(&format!("data: {chunk2}\n\n"));
    out.push_str("data: [DONE]\n\n");
    out
}
