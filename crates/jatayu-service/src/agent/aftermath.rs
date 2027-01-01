//! What follows an assistant's write: the change events that tell open
//! windows, and the workers that are rung.
//!
//! The assistant's tools write the vault directly, past the command table,
//! so nothing there can do either. Two doors reach the tools -- a turn, and
//! the `run_tool` command -- and they do not do the same things. Both are
//! written down here, so the differences can be read in one place.
//!
//! When each thing happens stays with the caller. This says what happens.

use super::*;
use crate::events::{Change, Op};
use std::pin::Pin;

/// The change that tells windows about records of `kind` that a turn wrote.
/// One or the other of `id` and `ids`, never both -- see [`Change`]'s own
/// contract.
pub(crate) fn change_for(kind: Kind, ids: Vec<String>, origin: Option<String>) -> Change {
    let (id, ids) = match ids.len() {
        1 => (ids.into_iter().next(), Vec::new()),
        _ => (None, ids),
    };
    Change { kind, op: Op::Updated, id, ids, origin }
}

// ---- what a turn wrote ----

/// One [`Kind`] per domain the tools in `ran` wrote to, paired with every id
/// those writes named themselves, in no order and without repeats.
///
/// A representative kind rather than the exact record: a tool knows which
/// domain it belongs to and not which table it touched, and the interface
/// routes a change to an *app* anyway -- `Kind::Task` and `Kind::Project` both
/// reload the todo app. So one per domain is all the precision there is to
/// have for the *kind*; the ids beside it are exact, because
/// `docs/plans/mail.md`'s phase 5 asks specifically for a mail write's
/// `Change` to carry them, so a thread the assistant archived leaves an open
/// list immediately rather than only on the next full reload.
///
/// Reads only the tools that write. A turn that spent ten steps reading is not
/// a reason to reload anything.
pub(super) fn written(ran: &[Ran]) -> Vec<(Kind, Vec<String>)> {
    let mut out: Vec<(Kind, Vec<String>)> = Vec::new();
    let mut add = |kind: Kind, ids: &[String]| match out.iter_mut().find(|(k, _)| *k == kind) {
        Some((_, have)) => have.extend(ids.iter().cloned()),
        None => out.push((kind, ids.to_vec())),
    };
    for entry in ran {
        let Some(tool) = tools::find(&entry.call.name) else { continue };
        if !tool.effect.is_write() {
            continue;
        }
        // Answering a proposal changes the list of proposals, and accepting
        // one saves a record of the proposal's own kind -- a task, a note --
        // which `Domain::Agent` would misreport as a memory and leave the
        // app that draws it stale.
        if matches!(entry.call.name.as_str(), "accept_proposal" | "decline_proposal") {
            add(Kind::Proposal, &[]);
            let saved = entry.saved_kind.as_deref().and_then(ProposalKind::parse);
            if let Some(kind) = saved.and_then(|k| Kind::try_from(RecordKind::from(k)).ok()) {
                add(kind, &entry.ids);
            }
            continue;
        }
        let kind = match entry.call.name.as_str() {
            // `Domain::Agent` holds more than memories now; these are the
            // writes in it that are not one.
            "create_skill" | "update_skill" | "delete_skill" => Kind::Skill,
            // An event on this computer is a time block; on an account's
            // calendar it is an event. The tool's own answer says which.
            "create_event" | "update_event" | "delete_event" => {
                if entry.saved_kind.as_deref() == Some("time block") {
                    Kind::Block
                } else {
                    Kind::Event
                }
            }
            // What `save_profile`'s own command row raises, and the mail
            // category list -- one shared record Settings → Mail
            // draws from.
            "update_profile" | "save_mail_category" | "delete_mail_category" => Kind::Settings,
            // A page of cards the assistant arranged.
            "arrange_board" => Kind::Board,
            // It may have put the card on a page as well: whoever hears of a
            // custom card reads the pages again.
            "save_custom_card" => Kind::CustomCard,
            // Filing a sender's mail into a category moves threads too, as
            // does deciding about a screened sender.
            "file_mail_from" | "screen_sender" => Kind::Thread,
            // The Feed's two writes to a source rather than a story.
            "follow_source" | "unfollow_source" | "follow_podcast" => Kind::NewsSource,
            // Up Next is its own list, drawn by the player and the Feed.
            "add_to_up_next" | "remove_from_up_next" => Kind::Queue,
            // Money's budget lives on its category. A rule is run over the
            // transactions already there the moment it is saved, so the
            // interface reloads its transaction list on a rule's change too.
            "set_budget" => Kind::MoneyCategory,
            "create_money_rule" => Kind::MoneyRule,
            "mark_subscription" => Kind::Subscription,
            "save_stock" | "remove_stock" => Kind::Stock,
            // Health's writes that are not a meal -- see `Domain::Health` below.
            "log_dose" => Kind::Dose,
            "log_health_reading" => Kind::HealthSample,
            "add_lab_result" => Kind::LabResult,
            "log_meditation" => Kind::HealthSample,
            "log_mood" | "log_pain" | "set_injury" => Kind::HealthEntry,
            "check_in_body" => Kind::BodyCheckin,
            // A session of sets. An own exercise it saved along the way is in
            // Health's settings, which a workout's reload reads again too.
            "log_sets" => Kind::Workout,
            "start_session" | "session_step" | "change_session" => Kind::Sitting,
            "save_session" => Kind::SavedSession,
            _ => match tool.domain {
                tools::Domain::Journals => Kind::Entry,
                tools::Domain::Notes => Kind::Note,
                tools::Domain::Tasks => Kind::Task,
                tools::Domain::Calendars => Kind::Block,
                tools::Domain::Library => Kind::Item,
                tools::Domain::Trackers => Kind::Reading,
                tools::Domain::Purpose => Kind::Goal,
                tools::Domain::Routines => Kind::Routine,
                tools::Domain::Jobs => Kind::Job,
                tools::Domain::Agent => Kind::Memory,
                tools::Domain::Mail => Kind::Thread,
                // Read-only today -- `jatayu_assistant::tools::meetings` starts and ends
                // at `list_meeting_notes`/`get_transcript` -- but the match has
                // to cover the type, not just the tools that currently write.
                // A meeting note is a note (`docs/plans/meeting-notes.md`'s
                // Phase 3), so this is the same `Kind` a write through
                // `update_note` would already report for the same row.
                tools::Domain::Meetings => Kind::Note,
                tools::Domain::News => Kind::Story,
                tools::Domain::Money => Kind::Txn,
                // Read-only: the match covers the type, not the tools.
                tools::Domain::ScreenTime => Kind::ScreenApp,
                tools::Domain::Files => Kind::File,
                // What the health tools write most: a meal or a dose. The
                // tools that write something else name it above.
                tools::Domain::Health => Kind::Meal,
                // A card, a case or an answer to one: all of them are items.
                tools::Domain::Practice => Kind::PracticeItem,
            },
        };
        add(kind, &entry.ids);
        if saves_settings_too(&entry.call.name, &entry.call.arguments) {
            add(Kind::Settings, &[]);
        }
    }
    out
}

/// Whether this call saves Health's settings beside the record its tool
/// writes: a session told to be in pounds puts every weight in them.
pub(crate) fn saves_settings_too(name: &str, arguments: &serde_json::Value) -> bool {
    name == "change_session" && arguments["unit"].is_string()
}

/// [`written`], and the settings if this turn changed them without a tool
/// from the catalogue, which [`written`] reads: an "always allow"
/// saved a website to the safe list -- the gate writes that itself
/// ([`ConfirmGate::always_allow`]), which no tool call in `ran` shows -- or
/// [`REMEMBER_PRONUNCIATION`], declared here, kept how a word is said.
/// Without this an open Settings pane -- or another window -- would go on
/// showing the lists as they were. Not twice when a tool already reported the
/// settings.
pub(super) fn written_in_turn(ran: &[Ran], site_trusted: &AtomicBool) -> Vec<(Kind, Vec<String>)> {
    let mut wrote = written(ran);
    let pronounced = ran
        .iter()
        .any(|r| r.call.name == REMEMBER_PRONUNCIATION && matches!(r.outcome, Some(Ok(_))));
    if (site_trusted.load(Ordering::Acquire) || pronounced)
        && !wrote.iter().any(|(kind, _)| *kind == Kind::Settings)
    {
        wrote.push((Kind::Settings, Vec::new()));
    }
    // Unfollowing company results turns them off on every stock.
    if ran.iter().any(|r| r.call.name == "unfollow_source" && matches!(r.outcome, Some(Ok(_))))
        && !wrote.iter().any(|(kind, _)| *kind == Kind::Stock)
    {
        wrote.push((Kind::Stock, Vec::new()));
    }
    // What was measured in a meeting goes with its note, whether a tool deleted
    // it or an accepted proposal may have.
    if ran.iter().any(|r| {
        matches!(r.outcome, Some(Ok(_)))
            && (r.call.name == "delete_note"
                || (r.call.name == "accept_proposal" && r.saved_kind.as_deref() == Some("note")))
    }) {
        wrote.push((Kind::Observation, Vec::new()));
    }
    // A step of a session may be a subtask, and finishing one leaves what came
    // of it wherever such a thing goes. A ready-made one is kept as it starts.
    let stepped = ran.iter().any(|r| r.call.name == "session_step" && succeeded(r));
    let finished = ran.iter().any(|r| r.call.name == "session_step" && logged(r));
    let started = ran.iter().any(|r| r.call.name == "start_session" && succeeded(r));
    let mut also = |kinds: &[Kind]| {
        for kind in kinds {
            if !wrote.iter().any(|(have, _)| have == kind) {
                wrote.push((*kind, Vec::new()));
            }
        }
    };
    if stepped {
        also(&[Kind::Task]);
    }
    if started || finished {
        also(&[Kind::SavedSession, Kind::Settings]);
    }
    if finished {
        also(&[Kind::Workout, Kind::Block, Kind::Entry, Kind::Reading, Kind::Goal]);
    }
    wrote
}

fn succeeded(ran: &Ran) -> bool {
    matches!(ran.outcome, Some(Ok(_)))
}

/// Whether the call finished a session and said what it left.
fn logged(ran: &Ran) -> bool {
    let Some(Ok(answer)) = &ran.outcome else { return false };
    serde_json::from_str::<serde_json::Value>(answer).is_ok_and(|v| v.get("logged").is_some())
}

// ---- what a direct call wrote ----

/// The `(Kind, Op)` equivalent, for a mail tool run through
/// [`run_tool`](crate::domains::meta), to
/// what the matching direct command in `domains::mail` declares on its own
/// row via `change:` -- see [`crate::command::Command::change`]'s own doc
/// for what that ordinarily does and why `run_tool` cannot lean on the same
/// mechanism: `Command::invoke` reads a `(Kind, Op)` fixed per row and an id
/// out of that row's own *arguments*, both fixed at compile time, whereas
/// `run_tool` is one row for the whole tool catalogue, each tool shaped
/// differently. This is `run_tool`'s own copy of the fact this function
/// pairs with [`crate::events::emit_touched`], which reads the touched
/// record's id back out of what the tool's own dispatch collected, the
/// same collector every other write in this application now goes through.
///
/// Before this existed, a mail write made through `run_tool` -- an MCP
/// archive, a scheduled auto-draft, `send_draft`'s own queued send --
/// raised nothing on [`Service::events`] at all, despite `run_tool` being
/// listed in `command`'s own `a_command_that_writes_says_what_it_touched`
/// test as an intentional exception on the theory that "its effect is
/// whatever tool it ran, which announces its own" -- a claim that was not
/// true until this function made it true. `jatayu_server::mcp`'s module
/// doc rests its whole account of the undo window on exactly this: a change
/// event a window could act on the moment an MCP send is queued.
///
/// `None` for a read, for `respond_to_invite` (whose direct command
/// counterpart declares no `change:` of its own either -- an invitation's
/// reply lives on the message a thread already re-reads, not on a
/// [`Kind`] any list is drawn from), and for anything this table simply
/// does not yet name.
pub(crate) fn change_of_direct_call(name: &str) -> Option<(Kind, Op)> {
    match name {
        "draft_reply" | "draft_message" => Some((Kind::Draft, Op::Created)),
        "update_draft" | "send_draft" | "discard_draft" => Some((Kind::Draft, Op::Updated)),
        "mark_read" | "mark_unread" | "star_thread" | "unstar_thread" | "label_thread"
        | "move_thread" | "snooze_thread" | "unsnooze_thread" | "archive_thread"
        | "trash_thread" | "file_mail_from" | "screen_sender" => Some((Kind::Thread, Op::Updated)),
        "save_mail_category" | "delete_mail_category" => Some((Kind::Settings, Op::Updated)),
        "arrange_board" => Some((Kind::Board, Op::Updated)),
        "save_custom_card" => Some((Kind::CustomCard, Op::Updated)),
        "start_session" | "session_step" | "change_session" => Some((Kind::Sitting, Op::Updated)),
        "save_session" => Some((Kind::SavedSession, Op::Updated)),
        "save_stock" => Some((Kind::Stock, Op::Updated)),
        "remove_stock" => Some((Kind::Stock, Op::Deleted)),
        "mark_subscription" => Some((Kind::Subscription, Op::Updated)),
        "add_practice_cards"
        | "make_practice_set"
        | "add_practice_case"
        | "record_practice_answer" => Some((Kind::PracticeItem, Op::Updated)),
        _ => None,
    }
}

// ---- what a tool leaves to be done ----

/// How a tool was reached.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Door {
    /// Called by the model in a turn: the chat, a routine, a job, a watch.
    Turn,
    /// The `run_tool` command: an MCP client, the palette, a script.
    Direct,
}

/// Something done after a tool's write, beside the change events for what it
/// wrote.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FollowUp {
    /// Ring the job worker and the watch loops (`Service::wake_jobs` rings
    /// them all).
    WakeJobs,
    /// Ask for the episodes Up Next holds and has not downloaded.
    UpNextDownloads,
    /// Ask for the stocks' prices and bring the Feed's company results into
    /// line.
    StockPrices,
    /// Wake the scheduler for a run that was queued.
    WakeScheduler,
    /// Have the questions of a new practice card written.
    PracticeQuestions,
    /// Raise a change for the stocks.
    AnnounceStocks,
    /// Look up how the steps of a session are done.
    StepHelp,
}

/// The follow-ups a turn leaves for its end, in the order they are done, each
/// once however many calls asked for it. `WakeJobs` is not one: it is rung
/// inside the call, as soon as the call has answered. A row of
/// [`follow_ups`] for a turn with anything else in it has to be here too, or
/// it is never done; a test below holds them together.
pub(crate) const AT_TURN_END: [FollowUp; 4] =
    [FollowUp::UpNextDownloads, FollowUp::StockPrices, FollowUp::WakeScheduler, FollowUp::StepHelp];

// Where the two doors differ. Each is how things are, not how they should be:
//
// - `start_watch`, `start_project` and `update_job` ring the job worker from a
//   turn only.
// - `add_to_up_next` asks for the episode from a turn only.
// - `run_routine` wakes the scheduler from a turn only.
// - `unfollow_source` changes the stocks too. A turn says so with what it
//   wrote ([`written_in_turn`]), with the turn's origin; a direct call says so
//   here, with none.
// - A practice card's questions: a direct call rings for a writing tool of
//   Practice, inside the call. A turn has no row here, because it rings when it
//   is announced, for the kind written ([`wakes_practice`]) -- which includes
//   an accepted proposal of a card. A job's or a routine's turn is announced
//   another way and does not ring.
// - The stocks' prices: a turn sets the request running, a direct call waits
//   for it.
// - Change events: a turn raises one for every kind it wrote, as `Updated`
//   ([`written`]). A direct call raises them only for the tools
//   [`change_of_direct_call`] names, with that table's `Op`.
/// What `tool` leaves to be done when a call of it through `door` has worked.
/// None is done for a call that failed.
pub(crate) fn follow_ups(tool: &str, door: Door) -> &'static [FollowUp] {
    match (tool, door) {
        // The catalogue's `start_research` only writes the queued record -- it has
        // no worker to ring. A job queued from a script or an MCP client is
        // picked up now, the way one the rail's assistant starts is, rather
        // than at the worker's next fallback look.
        (START_RESEARCH, _) => &[FollowUp::WakeJobs],
        // The other two that start a job -- a project is queued for the worker,
        // a watch is asleep and due for the watch loop -- and `update_job`,
        // which can say `look_now`, or shorten a watch's wait, or move its
        // end: a watch loop that slept until its old `wake_at` would answer
        // "look now" half an hour late. Ringing for a call that changed nothing
        // costs nothing, which is why this does not ask what the call did.
        // `cancel_job` is not here: a cancelled job is noticed by the worker
        // that holds it, and a sleeping watch that was cancelled needs nothing
        // done at all.
        (START_WATCH | START_PROJECT | UPDATE_JOB, Door::Turn) => &[FollowUp::WakeJobs],
        (START_WATCH | START_PROJECT | UPDATE_JOB, Door::Direct) => &[],
        // The catalogue's `add_to_up_next` can only write the vault; an episode it
        // queued that has not been downloaded is asked for, as the interface's
        // own Add would have.
        ("add_to_up_next", Door::Turn) => &[FollowUp::UpNextDownloads],
        ("add_to_up_next", Door::Direct) => &[],
        // A stock added, changed or removed -- see `after_stock_write`.
        ("save_stock" | "remove_stock", _) => &[FollowUp::StockPrices],
        // A run the assistant queued ("make one now") starts at once, as the
        // interface's Run now does, rather than at the scheduler's next tick.
        ("run_routine", Door::Turn) => &[FollowUp::WakeScheduler],
        ("run_routine", Door::Direct) => &[],
        // Unfollowing company results turns them off on every stock.
        ("unfollow_source", Door::Direct) => &[FollowUp::AnnounceStocks],
        // A session with steps nobody has looked up yet, as the commands that
        // start, change and save one do themselves.
        ("start_session" | "change_session" | "save_session", _) => &[FollowUp::StepHelp],
        // Likewise the questions of a card a tool has added. Asked of the
        // tool's domain and effect, so a tool added to Practice is covered.
        (_, Door::Direct)
            if tools::find(tool).is_some_and(|tool| {
                tool.domain == tools::Domain::Practice && tool.effect != tools::Effect::Read
            }) =>
        {
            &[FollowUp::PracticeQuestions]
        }
        _ => &[],
    }
}

/// Whether announcing a turn that wrote `kind` rings for practice questions: a
/// card the assistant added has its questions still to be written.
pub(crate) fn wakes_practice(kind: Kind) -> bool {
    kind == Kind::PracticeItem
}

/// A follow-up that goes to the network, for the caller to wait for or to set
/// running.
pub(crate) type Network = Pin<Box<dyn Future<Output = ()> + Send>>;

/// Carry one follow-up out. A bell is rung, or an event raised, before this
/// returns; what needs the network is handed back and has not started.
pub(crate) fn carry_out(service: &Arc<Service>, follow_up: FollowUp) -> Option<Network> {
    match follow_up {
        FollowUp::WakeJobs => service.wake_jobs(),
        FollowUp::WakeScheduler => service.wake_scheduler(),
        FollowUp::PracticeQuestions => crate::practice::task::wake(service),
        FollowUp::StepHelp => crate::how_to::ahead::look_up_recent(service),
        FollowUp::AnnounceStocks => {
            service.events().changed(Change::new(Kind::Stock, Op::Updated));
        }
        FollowUp::UpNextDownloads => {
            let service = service.clone();
            return Some(Box::pin(async move {
                if let Err(e) = crate::news::queue::request_missing(&service).await {
                    tracing::warn!(
                        target: "jatayu_service::agent::turn",
                        error = %e.message,
                        "could not ask for Up Next's episodes"
                    );
                }
            }));
        }
        FollowUp::StockPrices => {
            let service = service.clone();
            return Some(Box::pin(async move { after_stock_write(&service).await }));
        }
    }
    None
}

/// What follows a tool's change to the stocks, wherever it ran: the tool can
/// only write the vault, so ask for the price and bring the Feed's company
/// results into line, as the interface's own save does.
async fn after_stock_write(service: &Arc<Service>) {
    crate::money::stocks::wake(service);
    if let Err(e) = crate::news::earnings::sync_source(service).await {
        tracing::warn!(
            target: "jatayu_service::agent::turn",
            error = %e.message,
            "could not bring company results up to date"
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every tool in the catalogue with a follow-up through `door`, by name.
    fn table(door: Door) -> Vec<(&'static str, &'static [FollowUp])> {
        let mut rows: Vec<_> = tools::catalog()
            .iter()
            .map(|tool| (tool.name, follow_ups(tool.name, door)))
            .filter(|(_, follow_ups)| !follow_ups.is_empty())
            .collect();
        rows.sort_by_key(|(name, _)| *name);
        rows
    }

    #[test]
    fn what_a_turn_leaves_to_be_done() {
        use FollowUp::*;
        let wanted: [(&str, &[FollowUp]); 11] = [
            ("add_to_up_next", &[UpNextDownloads]),
            ("change_session", &[StepHelp]),
            ("remove_stock", &[StockPrices]),
            ("run_routine", &[WakeScheduler]),
            ("save_session", &[StepHelp]),
            ("save_stock", &[StockPrices]),
            ("start_project", &[WakeJobs]),
            ("start_research", &[WakeJobs]),
            ("start_session", &[StepHelp]),
            ("start_watch", &[WakeJobs]),
            ("update_job", &[WakeJobs]),
        ];
        assert_eq!(table(Door::Turn), wanted);
    }

    #[test]
    fn everything_a_turn_leaves_is_done_in_the_call_or_at_its_end() {
        for (tool, follow_ups) in table(Door::Turn) {
            for follow_up in follow_ups {
                assert!(
                    *follow_up == FollowUp::WakeJobs || AT_TURN_END.contains(follow_up),
                    "{tool} leaves {follow_up:?}, which no turn carries out"
                );
            }
        }
    }

    #[test]
    fn what_a_direct_call_leaves_to_be_done() {
        use FollowUp::*;
        let wanted: [(&str, &[FollowUp]); 11] = [
            ("add_practice_cards", &[PracticeQuestions]),
            ("add_practice_case", &[PracticeQuestions]),
            ("change_session", &[StepHelp]),
            ("make_practice_set", &[PracticeQuestions]),
            ("record_practice_answer", &[PracticeQuestions]),
            ("remove_stock", &[StockPrices]),
            ("save_session", &[StepHelp]),
            ("save_stock", &[StockPrices]),
            ("start_research", &[WakeJobs]),
            ("start_session", &[StepHelp]),
            ("unfollow_source", &[AnnounceStocks]),
        ];
        assert_eq!(table(Door::Direct), wanted);
    }

    #[test]
    fn a_change_names_one_record_by_id_and_more_by_ids() {
        let of = |ids: &[&str]| {
            let ids = ids.iter().map(|id| id.to_string()).collect();
            let change = change_for(Kind::Task, ids, Some("assistant".to_string()));
            assert_eq!(change.kind, Kind::Task);
            assert_eq!(change.op, Op::Updated);
            assert_eq!(change.origin.as_deref(), Some("assistant"));
            (change.id, change.ids)
        };
        assert_eq!(of(&[]), (None, Vec::new()));
        assert_eq!(of(&["a"]), (Some("a".to_string()), Vec::new()));
        assert_eq!(of(&["a", "b"]), (None, vec!["a".to_string(), "b".to_string()]));
    }
}
