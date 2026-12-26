//! A meeting's notes written, and the action items found in them, on the
//! panel: accept or reject each, or let them wait as proposals.
//!
//! The meeting pipeline writes the note, proposes the person's own next steps
//! as tasks, and then announces the note with what it is about, structured
//! ([`NoticeCard::MeetingNotes`]: the note, the first lines of its summary,
//! the proposals' ids). [`offer`] takes that when Settings → Notifications → Devices routes
//! notes to the panel, and puts up `notes:{recordingId}`: the note, and each
//! action item with its due day, to be taken (`accept_proposal`, which makes
//! it a task) or left (`decline_proposal`) with one press, or all taken at
//! once. Once every one is decided the card says so and goes a moment later.
//! Nobody deciding is an answer too: after Settings' time the card goes, and
//! what was not decided stays a proposal, where the main window lists it. A
//! note with no action items is a short card that offers to open it. Under
//! either, where the voices could be told apart, the card says who spoke how
//! much and how loud ([`voice_rows`]).
//!
//! Steps that were not suggested, because of something Jatayu learned, are
//! listed folded under the action items, also when there are none, each to be
//! made a task (`make_left_out_task`).
//!
//! A card that goes without the person having touched it hands the
//! notification it stood in for on to the window then, as it would have gone
//! without the panel: they may have been away, and the desktop's list is
//! where they will look for what happened meanwhile. While the desktop's Do
//! Not Disturb is on no card goes up at all, and the notification goes on
//! at once (`events::desktop_quiet`). Neither goes up once the vault has
//! locked: the card names the meeting and what was said in it.
//!
//! The proposals are read from the service as the JSON it sends, not decoded
//! into this build's records, so a newer server's still read; what the card
//! shows of them is built by plain functions, tested without an app.

use std::sync::LazyLock;

use jatayu_core::meeting::talk::{Voice, VoiceLevel};
use jatayu_service::Ctx;
use jatayu_service::events::{MeetingNotesNotice, NoticeCard, Notification};
use jiff::Timestamp;
use jiff::civil::Date;
use jiff::tz::TimeZone;
use serde_json::{Value, json};
use tauri::{AppHandle, Emitter, Manager};

use crate::panel::held::Cards;
use crate::panel::settings::Route;
use crate::panel::words::{EXPIRE, clip, expiry, sentence};
use crate::panel::{
    self, Action, Block, Decision, Kind, LeftOut, NoteCard, Owner, Panel, Proposal, Tone,
    VoiceShare,
};
use crate::state::AppState;

/// Who the service is told is calling: the panel's own window.
const CALLER: &str = "panel";

/// How long the card stays once every action item is decided.
const SORTED_MS: u64 = 4_000;

/// How long a note with no action items stays up.
const NOTHING_TO_DECIDE_MS: u64 = 30_000;

/// The shortest time the action items stay up, whatever `panel.json` says.
const LEAST_SECONDS: u32 = 10;

/// How much of the summary the card shows.
const EXCERPT_CHARS: usize = 320;

/// How much of a task's notes stands under its title.
const DETAIL_CHARS: usize = 120;

/// The most rows of who spoke: a card is read at a glance.
const MOST_VOICES: usize = 4;

// ---- what this module keeps ---------------------------------------------------

/// One notes card, as this module holds it.
#[derive(Debug, Clone)]
struct Held {
    notice: MeetingNotesNotice,
    /// The notification the card stands in for, handed on to the window if
    /// the card goes before the person did anything with it ([`expire`]).
    notification: Notification,
    /// The action items, as the card shows them, with where each stands.
    items: Vec<Proposal>,
    /// The ones being accepted or declined right now, by proposal id.
    deciding: Vec<String>,
    /// The steps left in the notes and not yet made tasks.
    left: Vec<LeftOut>,
    /// The ones being made into tasks right now.
    making: Vec<String>,
    /// The task last made from one of them.
    added: Option<String>,
    /// The person has decided something on the card, or tried to.
    acted: bool,
    /// Why the last decision failed: under the title.
    trouble: Option<String>,
    /// How long the card stays up undecided, from Settings when it went up.
    seconds: u32,
}

/// Every notes card that is up, by card id. See `mailcard`'s own for why a
/// static.
static CARDS: LazyLock<Cards<Held>> = LazyLock::new(|| Cards::new(Owner::Notes));

fn card_id(recording_id: &str) -> String {
    format!("notes:{recording_id}")
}

// ---- the shell's side -----------------------------------------------------------

/// Notes the service announced (`WindowSink::notify`, a notification carrying
/// `NoticeCard::MeetingNotes`). True if the panel takes it. Never waits: the
/// action items are read, and the card put up, on a task of its own -- which
/// first asks whether the desktop is holding notifications back, and if it
/// is hands the notification on to the window instead, as it would have gone
/// without the panel.
pub fn offer(app: &AppHandle, notification: &Notification) -> bool {
    let Some(NoticeCard::MeetingNotes(notes)) = &notification.card else { return false };
    let settings = crate::panel::settings::get();
    if settings.notes != Route::Panel {
        return false;
    }
    let locks = CARDS.epoch();
    let (app, notes, notification) = (app.clone(), notes.clone(), notification.clone());
    tauri::async_runtime::spawn(async move {
        // GSettings waits on the settings daemon: not on the runtime.
        let quiet = tauri::async_runtime::spawn_blocking(crate::events::desktop_quiet)
            .await
            .unwrap_or(false);
        if quiet {
            hand_on(&app, notification);
            return;
        }
        put_up(&app, notification, notes, settings.notes_seconds, locks).await;
    });
    true
}

/// A press on a notes card.
pub fn on_panel_action(app: &AppHandle, id: &str, action: &str, text: Option<String>) {
    let _ = text;
    if let Some(proposal) = action.strip_prefix("accept:") {
        decide(app, id, vec![proposal.to_string()], true);
        return;
    }
    if let Some(proposal) = action.strip_prefix("reject:") {
        decide(app, id, vec![proposal.to_string()], false);
        return;
    }
    if let Some(step) = action.strip_prefix("make:") {
        make(app, id, step.to_string());
        return;
    }
    if let Some(task) = action.strip_prefix("openTask:") {
        open_task(app, id, task);
        return;
    }
    match action {
        "acceptAll" => {
            let pending = CARDS.lock().get(id).map(undecided).unwrap_or_default();
            decide(app, id, pending, true);
        }
        "open" => open(app, id),
        // Closed: as if its time ran out -- what was not decided is left as
        // proposals, to be decided in the note.
        EXPIRE | panel::DISMISS => expire(app, id),
        other => tracing::debug!(id, action = other, "a notes card does not know this press"),
    }
}

/// The vault locked: take every notes card down, and any being put up stays
/// down (see [`Cards`]).
pub fn on_locked(app: &AppHandle) {
    CARDS.on_locked(app);
}

/// The notification a card stands in for, on to the window as `events.rs`
/// would have sent it without the panel: `notify.svelte.ts` makes it a toast
/// or puts it in the desktop's list, as it does any other.
fn hand_on(app: &AppHandle, notification: Notification) {
    if let Err(e) = app.emit(crate::events::NOTIFY_EVENT, notification) {
        tracing::debug!(error = %e, "a notes notification could not reach the interface");
    }
}

fn session(app: &AppHandle) -> crate::remote::Session {
    app.state::<AppState>().session().as_session()
}

/// Read the action items and put the card up. Reading them failing puts up
/// the note alone: the proposals are still in the main window. Not put up if
/// the vault has locked since it was offered, when the lock count read then,
/// `locks`, is no longer the count.
async fn put_up(
    app: &AppHandle,
    notification: Notification,
    notice: MeetingNotesNotice,
    seconds: u32,
    locks: u64,
) {
    let today = Timestamp::now().to_zoned(TimeZone::system()).date();
    let items = match action_items(&session(app), &notice).await {
        Ok(found) => pick(&found, &notice.proposals, &notice.title, today),
        Err(e) => {
            tracing::debug!(error = %e, "a notes card could not read its action items");
            Vec::new()
        }
    };
    let left = left_out(&session(app), &notice).await;
    let id = card_id(&notice.recording_id);
    let held = Held {
        notice,
        notification,
        items,
        deciding: Vec::new(),
        left,
        making: Vec::new(),
        added: None,
        acted: false,
        trouble: None,
        seconds,
    };
    let drawn = card(&held);
    // A card already up is replaced.
    CARDS.put_up(app, id, held, locks, false, |_| drawn);
}

/// The pending task proposals made from the note: those about it, and any of
/// the ids the notice named that are not (a proposal saved without saying
/// what it is about), each read on its own.
async fn action_items(
    session: &crate::remote::Session,
    notice: &MeetingNotesNotice,
) -> jatayu_service::error::CommandResult<Vec<Value>> {
    let mut found = Vec::new();
    if !notice.note_id.trim().is_empty() {
        let query = json!({ "query": {
            "aboutKind": "note",
            "aboutId": notice.note_id,
            "states": ["pending"],
            "kinds": ["task"],
        }});
        let listed = session.call(Ctx::window(CALLER), "list_proposals", query).await?;
        found = listed.as_array().cloned().unwrap_or_default();
    }
    for wanted in &notice.proposals {
        if found.iter().any(|p| p.get("id").and_then(Value::as_str) == Some(wanted.as_str())) {
            continue;
        }
        if let Ok(one) =
            session.call(Ctx::window(CALLER), "get_proposal", json!({ "id": wanted })).await
        {
            found.push(one);
        }
    }
    Ok(found)
}

/// The steps left in the notes. None where the question cannot be answered --
/// an older server does not know it -- since the note lists them too.
async fn left_out(session: &crate::remote::Session, notice: &MeetingNotesNotice) -> Vec<LeftOut> {
    if notice.note_id.trim().is_empty() {
        return Vec::new();
    }
    let args = json!({ "noteId": notice.note_id });
    match session.call(Ctx::window(CALLER), "left_out_steps", args).await {
        Ok(listed) => listed
            .as_array()
            .map(|all| all.iter().filter_map(left_step).collect())
            .unwrap_or_default(),
        Err(e) => {
            tracing::debug!(error = %e, "a notes card could not read what was left in the notes");
            Vec::new()
        }
    }
}

/// One left-out step as the card shows it.
fn left_step(step: &Value) -> Option<LeftOut> {
    let id = step.get("id")?.as_u64()?.to_string();
    let words = step.get("words")?.as_str()?.trim();
    if words.is_empty() || step.get("made").is_some_and(|m| !m.is_null()) {
        return None;
    }
    let detail = step
        .get("lineText")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(|l| clip(l, DETAIL_CHARS));
    Some(LeftOut { id, words: words.to_string(), detail })
}

/// Change the card `id` as this module holds it, and draw it again. See
/// [`Cards::change`].
fn change(app: &AppHandle, id: &str, edit: impl FnOnce(&mut Held)) -> bool {
    CARDS.change(app, id, edit, card)
}

fn take_down(app: &AppHandle, id: &str) {
    CARDS.remove(app, id);
}

/// The card's time ran out: down it goes, and what was not decided stays a
/// proposal. If the person never touched it -- they may have been away -- the
/// notification it stood in for goes on to the window now ([`hand_on`]), so
/// that the notes are still announced where announcements are kept.
fn expire(app: &AppHandle, id: &str) {
    let held = CARDS.remove(app, id);
    if let Some(held) = held.filter(untouched) {
        hand_on(app, held.notification);
    }
}

/// The note in the main window, and the card down. What was not decided stays
/// a proposal.
fn open(app: &AppHandle, id: &str) {
    let note = CARDS.lock().get(id).map(|held| held.notice.note_id.clone());
    let Some(note) = note else { return };
    if let Err(e) = crate::windows::open_item(app, "note", &note) {
        tracing::debug!(error = %e, "a notes card could not open its note");
    }
    take_down(app, id);
}

/// The new task in the main window, and the card down.
fn open_task(app: &AppHandle, id: &str, task: &str) {
    if let Err(e) = crate::windows::open_item(app, "task", task) {
        tracing::debug!(error = %e, "a notes card could not open its task");
    }
    take_down(app, id);
}

/// Make the left-out step `step` a task. One already being made is left alone.
fn make(app: &AppHandle, id: &str, step: String) {
    let mut note = None;
    change(app, id, |held| {
        if held.left.iter().any(|s| s.id == step) && !held.making.contains(&step) {
            held.making.push(step.clone());
            held.trouble = None;
            held.acted = true;
            note = Some(held.notice.note_id.clone());
        }
    });
    let (Some(note), Ok(number)) = (note, step.parse::<u32>()) else { return };
    let (app, id) = (app.clone(), id.to_string());
    tauri::async_runtime::spawn(async move {
        let args = json!({ "noteId": note, "id": number });
        let answered = session(&app).call(Ctx::window(CALLER), "make_left_out_task", args).await;
        // As for a decision: the main window may not have heard the sink.
        if let Ok(task) = &answered
            && let Some(task) = task.get("id").and_then(Value::as_str)
        {
            for (kind, op, changed) in
                [("task", "created", task), ("recording", "updated", note.as_str())]
            {
                let change = json!({
                    "kind": kind,
                    "op": op,
                    "id": changed,
                    "origin": format!("window:{CALLER}"),
                });
                let _ = app.emit_to(crate::windows::MAIN, crate::events::CHANGED_EVENT, change);
            }
        }
        change(&app, &id, |held| {
            held.making.retain(|s| *s != step);
            match answered {
                Ok(task) => {
                    held.left.retain(|s| s.id != step);
                    held.added = task.get("id").and_then(Value::as_str).map(str::to_string);
                }
                Err(e) => {
                    tracing::debug!(error = %e, "a notes card could not make a task");
                    held.trouble = Some(sentence(&e.message));
                }
            }
        });
    });
}

/// Accept or decline `proposals`, one after another, drawing each answer as it
/// comes. One already decided, or being decided, is left alone.
fn decide(app: &AppHandle, id: &str, proposals: Vec<String>, accept: bool) {
    let mut taken = Vec::new();
    change(app, id, |held| {
        for proposal in proposals {
            let pending = held
                .items
                .iter()
                .any(|item| item.id == proposal && item.state == Decision::Pending);
            if pending && !held.deciding.contains(&proposal) {
                held.deciding.push(proposal.clone());
                taken.push(proposal);
            }
        }
        if !taken.is_empty() {
            held.trouble = None;
            held.acted = true;
        }
    });
    if taken.is_empty() {
        return;
    }
    let (app, id) = (app.clone(), id.to_string());
    tauri::async_runtime::spawn(async move {
        let session = session(&app);
        let (command, state) = if accept {
            ("accept_proposal", Decision::Accepted)
        } else {
            ("decline_proposal", Decision::Rejected)
        };
        for proposal in taken {
            let answered =
                session.call(Ctx::window(CALLER), command, json!({ "id": proposal })).await;
            // The main window hears service changes through the shell's sink;
            // a single window too, addressed directly, in case the main
            // window was not a listener when the sink fired (hidden in the
            // tray, or between windows): an action item accepted here must
            // leave the Needs attention queue and appear in Todo at once.
            if let Ok(value) = &answered {
                let mut changes = vec![json!({
                    "kind": "proposal",
                    "op": "updated",
                    "id": proposal,
                    "origin": format!("window:{CALLER}"),
                })];
                if let Some(saved) = value.pointer("/outcome/savedAs").and_then(Value::as_str) {
                    changes.push(json!({
                        "kind": "task",
                        "op": "created",
                        "id": saved,
                        "origin": format!("window:{CALLER}"),
                    }));
                }
                for change in changes {
                    let _ = app.emit_to(crate::windows::MAIN, crate::events::CHANGED_EVENT, change);
                }
            }
            let up = change(&app, &id, |held| {
                held.deciding.retain(|p| *p != proposal);
                match answered {
                    Ok(_) => {
                        if let Some(item) = held.items.iter_mut().find(|i| i.id == proposal) {
                            item.state = state;
                        }
                    }
                    Err(e) => {
                        tracing::debug!(error = %e, command, "a notes card's decision failed");
                        held.trouble = Some(sentence(&e.message));
                    }
                }
            });
            if !up {
                // The card went (its time, the lock): the rest stay proposals.
                return;
            }
        }
    });
}

// ---- the card, without an app ------------------------------------------------------

/// The ids of the items nobody has decided, in order.
fn undecided(held: &Held) -> Vec<String> {
    held.items.iter().filter(|i| i.state == Decision::Pending).map(|i| i.id.clone()).collect()
}

/// Whether the person has done nothing with the card: nothing decided, or
/// tried to be. Opening the note takes the card down, so it never gets here.
///
/// The hub does not tell owners when a card is held, so one that was read
/// and let go counts as untouched too, and is announced a second time when it
/// goes: the lesser loss beside notes never announced to somebody who was
/// away.
fn untouched(held: &Held) -> bool {
    !held.acted
}

/// The card for `held`, as it should be drawn now.
fn card(held: &Held) -> Panel {
    let notice = &held.notice;
    let title = match notice.title.trim() {
        "" => "Your meeting".to_string(),
        title => title.to_string(),
    };
    let mut panel = Panel::new(
        card_id(&notice.recording_id),
        Owner::Notes,
        Kind::Notes,
        "Meeting notes",
        title.clone(),
    );
    let excerpt = notice
        .summary
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| clip(s, EXCERPT_CHARS));
    panel.blocks.push(Block::Note(NoteCard { title, excerpt, detail: None }));
    let open = Action::new("open", "Open notes").icon("open");
    // Something still to read or make keeps the card as long as a note with
    // nothing to decide.
    let more = !held.left.is_empty() || held.added.is_some();
    if held.items.is_empty() {
        panel.actions = vec![open];
        panel.expires = Some(expiry(NOTHING_TO_DECIDE_MS));
    } else {
        panel.blocks.push(Block::Proposals {
            heading: Some("Action items".into()),
            items: held.items.clone(),
        });
        let left = undecided(held).len();
        if left == 0 {
            let taken = held.items.iter().filter(|i| i.state == Decision::Accepted).count();
            panel.tone = Tone::Success;
            panel.title = "All sorted".into();
            panel.body = match taken {
                0 => None,
                1 => Some("1 added to your tasks".into()),
                n => Some(format!("{n} added to your tasks")),
            };
            panel.actions = vec![open];
            panel.expires = Some(expiry(if more { NOTHING_TO_DECIDE_MS } else { SORTED_MS }));
        } else {
            let all = if left == 1 { "Accept" } else { "Accept all" };
            panel.actions = vec![Action::new("acceptAll", all).primary().icon("check"), open];
            // Only while it waits for the person: a card does not go in the
            // middle of what they asked it to do, or "Accept all" would stop
            // at whichever item the clock ran out on. Once the last answer is
            // in, the full time starts again for what is left.
            if held.deciding.is_empty() {
                panel.expires = Some(expiry(u64::from(held.seconds.max(LEAST_SECONDS)) * 1000));
            }
        }
    }
    if more {
        panel.blocks.push(Block::LeftOut { items: held.left.clone(), added: held.added.clone() });
    }
    // Not taken down while a task is being made.
    if !held.making.is_empty() {
        panel.expires = None;
    }
    let voices = voice_rows(&notice.voices);
    if !voices.is_empty() {
        panel.blocks.push(Block::Voices { heading: Some("Who spoke".into()), voices });
    }
    panel.busy = !held.deciding.is_empty() || !held.making.is_empty();
    if let Some(trouble) = &held.trouble {
        panel.tone = Tone::Trouble;
        panel.body = Some(trouble.clone());
    }
    panel
}

/// The rows of who spoke, from `voices` (most first). With more than
/// [`MOST_VOICES`], the last row is everybody left over, counted together
/// with no level: theirs do not add up to one. The person themself always
/// has a row of their own, taking the last named place if need be, since
/// their own part is what they look for.
fn voice_rows(voices: &[Voice]) -> Vec<VoiceShare> {
    if voices.len() <= MOST_VOICES {
        return voices.iter().map(voice_row).collect();
    }
    let named = MOST_VOICES - 1;
    let mut shown: Vec<usize> = (0..named).collect();
    if let Some(you) = voices.iter().position(|v| v.you).filter(|&i| i >= named) {
        shown[named - 1] = you;
    }
    let mut rows: Vec<VoiceShare> = shown.iter().map(|&i| voice_row(&voices[i])).collect();
    let share = voices
        .iter()
        .enumerate()
        .filter(|(i, v)| !shown.contains(i) && v.share.is_finite())
        .map(|(_, v)| v.share)
        .sum();
    rows.push(VoiceShare {
        name: format!("{} others", voices.len() - named),
        you: false,
        percent: percent(share),
        level: None,
        note: None,
        pace: None,
    });
    rows
}

/// One person's row.
fn voice_row(voice: &Voice) -> VoiceShare {
    let level = voice.level.filter(|l| {
        [l.median_db, l.low_db, l.high_db, l.usual_db.unwrap_or_default()]
            .iter()
            .all(|db| db.is_finite())
    });
    let name = match voice.name.trim() {
        "" => "Unknown",
        name => name,
    };
    VoiceShare {
        name: name.to_string(),
        you: voice.you,
        percent: percent(voice.share),
        level: level.map(|l| level_words(l.median_db)),
        note: level.and_then(|l| level_note(l, voice.you)),
        pace: voice.pace.filter(|p| p.is_finite()).map(|p| format!("{} wpm", p.round())),
    }
}

/// A share of 0 to 1 in whole per cent; nothing for one that is not a number.
fn percent(share: f32) -> u8 {
    // The cast takes NaN to 0.
    (share * 100.0).round().clamp(0.0, 100.0) as u8
}

/// "\u{2212}24 dB": whole decibels, with a true minus sign and never "-0".
fn level_words(db: f32) -> String {
    let db = db.round();
    let sign = if db < 0.0 { "\u{2212}" } else { "" };
    format!("{sign}{} dB", db.abs())
}

/// What a level comes to, in a word or two. The person is set beside their
/// own usual level where there is one; otherwise, as everybody else is, by
/// how far their quiet and loud lines are apart. Never one person's level
/// beside another's: the microphones differ.
fn level_note(level: VoiceLevel, you: bool) -> Option<String> {
    if let Some(usual) = level.usual_db.filter(|_| you) {
        let by = (level.median_db - usual).round();
        return Some(if by.abs() <= 2.0 {
            "as usual".into()
        } else {
            let way = if by > 0.0 { "louder" } else { "quieter" };
            format!("{} dB {way} than usual", by.abs())
        });
    }
    let spread = level.spread_db()?;
    if spread < 6.0 {
        Some("steady".into())
    } else if spread > 12.0 {
        Some("up and down".into())
    } else {
        None
    }
}

/// The action items to show, from the proposals read: in the order the notice
/// named them where it named any, and otherwise as they were read; only
/// pending task proposals, each once.
fn pick(found: &[Value], wanted: &[String], meeting: &str, today: Date) -> Vec<Proposal> {
    let items: Vec<Proposal> =
        found.iter().filter_map(|p| action_item(p, meeting, today)).collect();
    let mut picked: Vec<Proposal> = if wanted.is_empty() {
        items
    } else {
        wanted.iter().filter_map(|id| items.iter().find(|i| i.id == *id).cloned()).collect()
    };
    let mut seen = Vec::new();
    picked.retain(|item| {
        let first = !seen.contains(&item.id);
        seen.push(item.id.clone());
        first
    });
    picked
}

/// One proposal as an action item: a pending proposal to create a task. Its
/// due day in words, and under the title the first line of the task's notes,
/// or why it was proposed where that says more than the meeting's name, which
/// the card already shows.
fn action_item(proposal: &Value, meeting: &str, today: Date) -> Option<Proposal> {
    let id = proposal.get("id")?.as_str()?.trim();
    let pending = proposal.pointer("/outcome/type").and_then(Value::as_str) == Some("pending");
    let record = proposal.pointer("/payload/record")?;
    if id.is_empty() || !pending || record.get("kind")?.as_str()? != "task" {
        return None;
    }
    let task = record.get("value")?;
    let title = task.get("title")?.as_str()?.trim();
    if title.is_empty() {
        return None;
    }
    let due = task
        .get("dueDate")
        .and_then(Value::as_str)
        .and_then(|d| d.parse::<Date>().ok())
        .map(|d| due_words(d, today));
    let notes = task
        .get("notes")
        .and_then(Value::as_str)
        .and_then(|n| n.lines().map(str::trim).find(|l| !l.is_empty()));
    let why =
        proposal.get("why").and_then(Value::as_str).map(str::trim).filter(|w| {
            !w.is_empty() && !w.eq_ignore_ascii_case(&format!("From {}", meeting.trim()))
        });
    Some(Proposal {
        id: id.to_string(),
        title: title.to_string(),
        detail: notes.or(why).map(|d| clip(d, DETAIL_CHARS)),
        due,
        state: Decision::Pending,
    })
}

/// "Today", "Tomorrow", "Yesterday", the weekday within the week ahead
/// ("Fri"), and otherwise the date ("Thu 4 Dec"), with its year when it is
/// not this one's.
fn due_words(due: Date, today: Date) -> String {
    let days = (due - today).get_days();
    match days {
        0 => "Today".into(),
        1 => "Tomorrow".into(),
        -1 => "Yesterday".into(),
        2..=6 => due.strftime("%a").to_string(),
        _ if due.year() == today.year() => due.strftime("%a, %b %-d").to_string(),
        _ => due.strftime("%b %-d, %Y").to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn notice() -> MeetingNotesNotice {
        MeetingNotesNotice {
            recording_id: "r1".into(),
            note_id: "n1".into(),
            title: "Design sync".into(),
            summary: Some("We agreed the new layout.".into()),
            proposals: vec!["p1".into(), "p2".into()],
            voices: Vec::new(),
        }
    }

    fn proposal(id: &str, title: &str, due: Option<&str>, why: &str) -> Value {
        let mut task = json!({ "id": format!("task-{id}"), "title": title, "notes": "" });
        if let Some(due) = due {
            task["dueDate"] = json!(due);
        }
        json!({
            "id": id,
            "kind": "task",
            "payload": { "type": "create", "record": { "kind": "task", "value": task } },
            "caption": title,
            "why": why,
            "outcome": { "type": "pending" },
        })
    }

    fn item(id: &str, state: Decision) -> Proposal {
        Proposal { id: id.into(), title: format!("Do {id}"), detail: None, due: None, state }
    }

    fn held(items: Vec<Proposal>) -> Held {
        let notification = Notification::new(
            jatayu_service::events::Level::Info,
            "Notes from Design sync are ready",
        )
        .card(NoticeCard::MeetingNotes(notice()));
        Held {
            notice: notice(),
            notification,
            items,
            deciding: Vec::new(),
            left: Vec::new(),
            making: Vec::new(),
            added: None,
            acted: false,
            trouble: None,
            seconds: 120,
        }
    }

    fn ids(panel: &Panel) -> Vec<&str> {
        panel.actions.iter().map(|a| a.id.as_str()).collect()
    }

    fn today() -> Date {
        // A Wednesday.
        jiff::civil::date(2026, 11, 25)
    }

    #[test]
    fn notes_with_action_items_offer_each_to_take_or_leave() {
        let panel = card(&held(vec![item("p1", Decision::Pending), item("p2", Decision::Pending)]));
        assert_eq!(panel.id, "notes:r1");
        assert_eq!(panel.owner, Owner::Notes);
        assert_eq!(panel.kind, Kind::Notes);
        assert_eq!(panel.kicker, "Meeting notes");
        assert_eq!(panel.title, "Design sync");
        assert_eq!(
            panel.blocks[0],
            Block::Note(NoteCard {
                title: "Design sync".into(),
                excerpt: Some("We agreed the new layout.".into()),
                detail: None,
            })
        );
        let Block::Proposals { items, .. } = &panel.blocks[1] else { panic!("{:?}", panel.blocks) };
        assert_eq!(items.len(), 2);
        assert_eq!(ids(&panel), ["acceptAll", "open"]);
        assert!(panel.actions[0].primary);
        assert_eq!(panel.actions[0].label, "Accept all");
        assert_eq!(panel.expires, Some(expiry(120_000)));
    }

    #[test]
    fn once_every_item_is_decided_the_card_says_so_and_goes() {
        let mut some = held(vec![item("p1", Decision::Accepted), item("p2", Decision::Pending)]);
        let panel = card(&some);
        assert_eq!(panel.actions[0].label, "Accept", "one left");
        assert_eq!(panel.tone, Tone::Neutral);

        some.items[1].state = Decision::Rejected;
        let panel = card(&some);
        assert_eq!(panel.tone, Tone::Success);
        assert_eq!(panel.title, "All sorted");
        assert_eq!(panel.body.as_deref(), Some("1 added to your tasks"));
        assert_eq!(ids(&panel), ["open"]);
        assert_eq!(panel.expires, Some(expiry(SORTED_MS)));

        let none_taken = held(vec![item("p1", Decision::Rejected)]);
        assert_eq!(card(&none_taken).body, None);
    }

    #[test]
    fn a_note_with_nothing_to_decide_offers_to_open_it_for_a_while() {
        let mut quiet = held(Vec::new());
        quiet.notice.summary = None;
        let panel = card(&quiet);
        assert_eq!(panel.blocks.len(), 1);
        assert_eq!(ids(&panel), ["open"]);
        assert_eq!(panel.expires, Some(expiry(NOTHING_TO_DECIDE_MS)));
        let Block::Note(note) = &panel.blocks[0] else { panic!() };
        assert_eq!(note.excerpt, None);
    }

    #[test]
    fn steps_left_in_the_notes_are_listed_even_with_nothing_suggested() {
        let step = json!({ "id": 1, "words": "Thank Sam", "lineText": "You leave out courtesies" });
        let mut quiet = held(Vec::new());
        quiet.left = vec![left_step(&step).unwrap()];
        let panel = card(&quiet);
        let Block::LeftOut { items, added } = &panel.blocks[1] else {
            panic!("{:?}", panel.blocks)
        };
        assert_eq!(items[0].id, "1");
        assert_eq!(items[0].detail.as_deref(), Some("You leave out courtesies"));
        assert_eq!(*added, None);

        quiet.making.push("1".into());
        assert_eq!(card(&quiet).expires, None);

        let made = json!({ "id": 2, "words": "Done already", "made": "t-1" });
        assert!(left_step(&made).is_none());
    }

    #[test]
    fn a_decision_under_way_and_one_that_failed_show() {
        let mut busy = held(vec![item("p1", Decision::Pending)]);
        busy.deciding.push("p1".into());
        assert!(card(&busy).busy);
        busy.deciding.clear();
        busy.trouble = Some("That suggestion has expired".into());
        let panel = card(&busy);
        assert!(!panel.busy);
        assert_eq!(panel.tone, Tone::Trouble);
        assert_eq!(panel.body.as_deref(), Some("That suggestion has expired"));
        assert_eq!(undecided(&busy), ["p1"]);
    }

    #[test]
    fn the_card_does_not_go_while_its_decisions_are_under_way() {
        let mut busy = held(vec![
            item("p1", Decision::Pending),
            item("p2", Decision::Pending),
            item("p3", Decision::Pending),
        ]);
        busy.deciding = vec!["p1".into(), "p2".into(), "p3".into()];
        let panel = card(&busy);
        assert_eq!(panel.expires, None, "Accept all is not cut short by the clock");
        assert_eq!(ids(&panel), ["acceptAll", "open"]);

        // The first answer in: still deciding the rest.
        busy.items[0].state = Decision::Accepted;
        busy.deciding.remove(0);
        assert_eq!(card(&busy).expires, None);

        // A failed one leaves an item pending and nothing under way: the
        // time starts again for it.
        busy.deciding.clear();
        busy.trouble = Some("That suggestion has expired".into());
        assert_eq!(card(&busy).expires, Some(expiry(120_000)));

        // Nothing to decide is no reason to keep the card.
        let mut none = held(Vec::new());
        none.deciding.push("p1".into());
        assert_eq!(card(&none).expires, Some(expiry(NOTHING_TO_DECIDE_MS)));
    }

    #[test]
    fn only_a_card_nobody_touched_is_announced_when_it_goes() {
        let mut card = held(vec![item("p1", Decision::Pending)]);
        assert!(untouched(&card));
        card.acted = true;
        assert!(!untouched(&card), "something decided, or tried: nothing to announce");
        assert!(untouched(&held(Vec::new())), "a note with nothing to decide, left alone");
    }

    #[test]
    fn the_settings_time_has_a_floor() {
        let mut short = held(vec![item("p1", Decision::Pending)]);
        short.seconds = 1;
        assert_eq!(card(&short).expires, Some(expiry(u64::from(LEAST_SECONDS) * 1000)));
    }

    #[test]
    fn a_proposal_reads_as_an_action_item() {
        let mut with_notes =
            proposal("p1", " Send Ada the deck ", Some("2026-11-27"), "From Design sync");
        with_notes["payload"]["record"]["value"]["notes"] = json!("\n  Both versions\nand more");
        let got = action_item(&with_notes, "Design sync", today()).unwrap();
        assert_eq!(got.id, "p1");
        assert_eq!(got.title, "Send Ada the deck");
        assert_eq!(got.due.as_deref(), Some("Fri"));
        assert_eq!(got.detail.as_deref(), Some("Both versions"));
        assert_eq!(got.state, Decision::Pending);

        let plain = proposal("p2", "Book the room", None, "From Design sync");
        let got = action_item(&plain, "Design sync", today()).unwrap();
        assert_eq!(got.due, None);
        assert_eq!(got.detail, None, "the meeting's name the card already shows");

        let because = proposal("p3", "Call Grace", None, "Grace asked for it by Friday");
        assert_eq!(
            action_item(&because, "Design sync", today()).unwrap().detail.as_deref(),
            Some("Grace asked for it by Friday")
        );

        let mut decided = proposal("p4", "Old", None, "");
        decided["outcome"] = json!({ "type": "accepted", "at": "2026-11-25T10:00:00Z" });
        assert!(action_item(&decided, "Design sync", today()).is_none());

        let mut memory = proposal("p5", "Remember", None, "");
        memory["payload"]["record"]["kind"] = json!("memory");
        assert!(action_item(&memory, "Design sync", today()).is_none());
        assert!(action_item(&json!({ "id": "p6" }), "Design sync", today()).is_none());
    }

    #[test]
    fn the_items_are_those_the_notice_named_in_its_order() {
        let found = vec![
            proposal("p2", "Second", None, ""),
            proposal("other", "Not this note's", None, ""),
            proposal("p1", "First", None, ""),
            proposal("p1", "First again", None, ""),
        ];
        let wanted = vec!["p1".to_string(), "p2".to_string(), "gone".to_string()];
        let picked = pick(&found, &wanted, "Design sync", today());
        let titles: Vec<&str> = picked.iter().map(|p| p.title.as_str()).collect();
        assert_eq!(titles, ["First", "Second"]);

        let any = pick(&found[..2], &[], "Design sync", today());
        assert_eq!(any.len(), 2, "the notice named none: what is about the note");
    }

    #[test]
    fn due_days_are_said_as_a_person_would() {
        let today = today();
        let on = |m: i8, d: i8| jiff::civil::date(2026, m, d);
        assert_eq!(due_words(on(11, 25), today), "Today");
        assert_eq!(due_words(on(11, 26), today), "Tomorrow");
        assert_eq!(due_words(on(11, 24), today), "Yesterday");
        assert_eq!(due_words(on(11, 27), today), "Fri");
        assert_eq!(due_words(on(12, 1), today), "Tue");
        assert_eq!(due_words(on(12, 4), today), "Fri, Dec 4");
        assert_eq!(due_words(on(11, 2), today), "Mon, Nov 2");
        assert_eq!(due_words(jiff::civil::date(2027, 1, 8), today), "Jan 8, 2027");
    }

    fn voice(name: &str, share: f32) -> Voice {
        Voice { key: 0, name: name.into(), you: false, words: 100, share, level: None, pace: None }
    }

    fn level(median_db: f32, low_db: f32, high_db: f32, usual_db: Option<f32>) -> VoiceLevel {
        VoiceLevel { median_db, low_db, high_db, lines: 9, usual_db }
    }

    fn row(you: bool, level: VoiceLevel) -> VoiceShare {
        voice_row(&Voice { you, level: Some(level), ..voice("Ada", 0.5) })
    }

    #[test]
    fn a_line_or_two_is_not_called_steady() {
        let few = VoiceLevel { lines: 1, ..level(-24.0, -24.0, -24.0, None) };
        let row = row(false, few);
        assert_eq!((row.level.as_deref(), row.note), (Some("\u{2212}24 dB"), None));
    }

    #[test]
    fn a_pace_is_said_in_whole_words_a_minute_or_not_at_all() {
        let said = |pace| voice_row(&Voice { pace, ..voice("Ada", 0.5) }).pace;
        assert_eq!(said(Some(141.6)).as_deref(), Some("142 wpm"));
        assert_eq!(said(None), None);
        assert_eq!(said(Some(f32::NAN)), None);
        assert_eq!(said(Some(f32::INFINITY)), None);

        let mut voices = vec![voice("A", 0.4), voice("B", 0.3), voice("C", 0.15), voice("D", 0.1)];
        voices.push(voice("E", 0.05));
        for v in &mut voices {
            v.pace = Some(150.0);
        }
        let rows = voice_rows(&voices);
        assert_eq!(rows[0].pace.as_deref(), Some("150 wpm"));
        assert_eq!(rows[3].pace, None, "several people have no one pace");
    }

    fn names(rows: &[VoiceShare]) -> Vec<&str> {
        rows.iter().map(|r| r.name.as_str()).collect()
    }

    #[test]
    fn who_spoke_stands_under_the_note_and_the_action_items() {
        let mut spoken = held(vec![item("p1", Decision::Pending)]);
        spoken.notice.voices = vec![voice("Ada", 0.6), voice("Grace", 0.4)];
        let block = Block::Voices {
            heading: Some("Who spoke".into()),
            voices: voice_rows(&spoken.notice.voices),
        };
        let panel = card(&spoken);
        assert_eq!(panel.blocks.len(), 3);
        assert_eq!(panel.blocks[2], block);

        spoken.items[0].state = Decision::Accepted;
        assert_eq!(card(&spoken).blocks[2], block, "all sorted");
        spoken.trouble = Some("That suggestion has expired".into());
        assert_eq!(card(&spoken).blocks[2], block, "trouble");

        spoken.items.clear();
        assert_eq!(card(&spoken).blocks[1], block, "nothing to decide");
    }

    #[test]
    fn there_is_no_block_for_voices_that_could_not_be_told_apart() {
        let panel = card(&held(vec![item("p1", Decision::Pending)]));
        assert!(!panel.blocks.iter().any(|b| matches!(b, Block::Voices { .. })));
    }

    #[test]
    fn four_voices_each_have_a_row_and_more_are_counted_together() {
        let mut voices = vec![voice("A", 0.4), voice("B", 0.3), voice("C", 0.15), voice("D", 0.1)];
        assert_eq!(names(&voice_rows(&voices)), ["A", "B", "C", "D"]);

        voices.push(Voice { level: Some(level(-20.0, -30.0, -10.0, None)), ..voice("E", 0.05) });
        let rows = voice_rows(&voices);
        assert_eq!(names(&rows), ["A", "B", "C", "2 others"]);
        assert_eq!(rows[3].percent, 15);
        assert_eq!((&rows[3].level, &rows[3].note, rows[3].you), (&None, &None, false));
    }

    #[test]
    fn the_person_keeps_a_row_of_their_own() {
        let mut voices = vec![
            voice("A", 0.4),
            voice("B", 0.3),
            voice("C", 0.15),
            voice("D", 0.1),
            voice("Me", 0.05),
        ];
        voices[4].you = true;
        let rows = voice_rows(&voices);
        assert_eq!(names(&rows), ["A", "B", "Me", "2 others"]);
        assert!(rows[2].you);
        assert_eq!(rows[3].percent, 25, "the third joins the others");

        voices[4].you = false;
        voices[1].you = true;
        assert_eq!(names(&voice_rows(&voices)), ["A", "B", "C", "2 others"]);
    }

    #[test]
    fn a_voice_reads_as_a_name_and_a_whole_percentage() {
        assert_eq!(voice_row(&voice("  Ada ", 0.426)).name, "Ada");
        assert_eq!(voice_row(&voice("  ", 0.426)).name, "Unknown");
        assert_eq!(voice_row(&voice("Ada", 0.426)).percent, 43);
        assert_eq!(percent(1.7), 100);
        assert_eq!(percent(-0.2), 0);
        assert_eq!(percent(f32::NAN), 0);
    }

    #[test]
    fn levels_are_whole_decibels_with_a_true_minus() {
        assert_eq!(level_words(-23.6), "\u{2212}24 dB");
        assert_eq!(level_words(-0.4), "0 dB");
        assert_eq!(level_words(3.2), "3 dB");
    }

    #[test]
    fn the_person_is_set_beside_their_own_usual_level() {
        let said = |median| row(true, level(median, -40.0, -10.0, Some(-24.0))).note;
        assert_eq!(said(-22.0).as_deref(), Some("as usual"));
        assert_eq!(said(-26.0).as_deref(), Some("as usual"));
        assert_eq!(said(-21.0).as_deref(), Some("3 dB louder than usual"));
        assert_eq!(said(-28.0).as_deref(), Some("4 dB quieter than usual"));
    }

    #[test]
    fn otherwise_a_level_is_said_to_be_steady_or_up_and_down() {
        let spread = |you, high, usual| row(you, level(-24.0, -30.0, high, usual)).note;
        assert_eq!(spread(false, -25.0, None).as_deref(), Some("steady"));
        assert_eq!(spread(false, -24.0, None), None);
        assert_eq!(spread(false, -18.0, None), None);
        assert_eq!(spread(false, -17.0, None).as_deref(), Some("up and down"));
        assert_eq!(spread(true, -25.0, None).as_deref(), Some("steady"), "no usual yet");
        assert_eq!(
            spread(false, -25.0, Some(-10.0)).as_deref(),
            Some("steady"),
            "a usual level is only the person's own"
        );
    }

    #[test]
    fn without_a_level_that_is_a_number_nothing_is_said_about_it() {
        let silent = voice_row(&voice("Ada", 0.5));
        assert_eq!((silent.level, silent.note), (None, None));
        for broken in [
            level(f32::NAN, -30.0, -20.0, None),
            level(-24.0, f32::NEG_INFINITY, -20.0, None),
            level(-24.0, -30.0, f32::NAN, None),
            level(-24.0, -30.0, -20.0, Some(f32::NAN)),
        ] {
            let got = row(true, broken);
            assert_eq!((got.level, got.note), (None, None), "{broken:?}");
        }
    }

    #[test]
    fn errors_and_long_text_read_well() {
        assert_eq!(sentence("proposal is no longer pending"), "Proposal is no longer pending");
        assert_eq!(sentence(""), "Something went wrong");
        assert_eq!(clip("abc", 5), "abc");
        assert_eq!(clip("abc def", 4), "abc\u{2026}");
    }
}
