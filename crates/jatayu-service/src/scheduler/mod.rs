//! The loop that runs the assistant's routines.
//!
//! The first background task this crate has ever owned, and the reason is
//! worth stating because the crate has been arguing the other way until now.
//! Every periodic thing in the application had been polled by a *window*: the
//! calendar refreshed on a five-minute `setInterval`, the lock timer on a
//! five-second one. The argument was *"so that a locked vault is never fetched
//! into and a window nobody is looking at is never the reason a laptop wakes
//! its radio"*, and it was right for a feature whose only consumer was the
//! window in front of you. (The calendar outgrew it as well once this loop began
//! reading its events; see [`crate::calendar_refresh`].)
//!
//! It cannot be right for this. A routine set for seven in the morning has to
//! run at seven whether or not anybody has opened a window, which means the
//! thing that decides it is due has to live where the vault lives. So: one
//! task, on the runtime the process already has, ticking once a minute.
//!
//! # Rules it keeps
//!
//! **One at a time.** Runs are serial. Two model calls at once would double
//! the bill and race each other for the vault's single writer, and nothing
//! about a morning brief is urgent enough to want either.
//!
//! **Nothing while locked.** A locked vault has no key, so there is nothing to
//! read and no credential to spend. The tick does nothing at all -- not even
//! record a skip, because a vault that is locked at seven and unlocked at nine
//! should produce one honest "missed" row when somebody is there to be told,
//! rather than a row written by a process nobody asked.
//!
//! **A missed slot is recorded.** Past its grace, a routine's moment becomes a
//! skipped run with the reason in it. The question somebody asks the next
//! morning is "why did I not get my brief", and a log line on a machine under
//! a desk is not an answer.
//!
//! **A hung model ends the run.** The provider is reached through rig's own
//! HTTP client rather than `http.rs`, so it does not share that module's
//! timeouts. The whole turn is wrapped in one here instead.

mod announce;
mod dream;
mod routines;
mod run;
mod waiting;

use self::routines::{about, already_about, subjects_for};
use self::run::{
    carry_out_queued, clock_of, execute, pretty_minutes, run_change, skip, stamp, sweep_abandoned,
};
use crate::events::{Change, Kind, Op};
use crate::service::{Service, blocking};
use jatayu_core::Vault;
use jatayu_core::routine::{Due, Outcome, Routine, RoutineRun};
use jatayu_core::store::routines::RunQuery;
use jiff::Timestamp;
use std::sync::Arc;
use std::time::Duration;

/// How often the loop looks at the clock.
///
/// A minute, because a routine's moment is a minute of the day and there is
/// nothing to gain from finer. It is also the granularity the query triggers
/// will want: an event an hour away is still an hour away in thirty seconds.
const TICK: Duration = Duration::from_secs(60);

/// How far back an ordinary tick looks for runs still queued or running.
///
/// The outcome is sealed, so finding the open runs means opening rows, and a
/// brief's row carries the whole digest it was written from. Every run this
/// process starts is begun, carried out and closed within [`RUN_CEILING`], so
/// a tick reads only that far back, with ten minutes to spare. Anything older
/// is left by a process that is gone, which the whole look finds.
const RECENT_RUNS: Duration = Duration::from_secs(2 * 60 * 60 + 10 * 60);

/// How often the whole run log is looked through anyway, besides the first
/// tick after the vault opens. A safety net, not a schedule: nothing this
/// process does leaves a run open past [`RECENT_RUNS`].
const WHOLE_LOOK_EVERY: Duration = Duration::from_secs(30 * 60);

/// How often old changes are let go of. See [`SchedulerMarks::change_purge_due`].
const CHANGE_PURGE_EVERY: Duration = Duration::from_secs(20 * 60 * 60);

/// Have the scheduler take up what somebody has just queued by hand, now
/// rather than at the next tick. Only the queued runs: the clock's passes
/// keep their minute. A wake while a tick is going on is kept, and taken up
/// as soon as it ends.
///
/// It rings this person's own scheduler: each `Service` has one, and a wake
/// that went to somebody else's would leave the run waiting for its minute.
pub fn wake(svc: &Service) {
    svc.state.sched.wake.notify_one();
}

impl Service {
    /// [`wake`], for callers that hold the service.
    pub fn wake_scheduler(&self) {
        wake(self);
    }

    /// Have the scheduler's loop make a whole tick now -- due routines,
    /// reminders, snoozes, as well as the queued runs a [`wake`] takes up --
    /// rather than at the end of its minute. What a phone does with the few
    /// seconds the system gives it in the background, when the loop's own
    /// minute may have passed while the app was frozen. The tick is the
    /// loop's, so runs stay one at a time. Answers a mark to hand
    /// [`Service::scheduler_ticked_since`].
    pub fn tick_scheduler(&self) -> u64 {
        use std::sync::atomic::Ordering;
        let before = self.state.sched.ticks_done.load(Ordering::SeqCst);
        self.state.sched.tick_asked.store(true, Ordering::SeqCst);
        wake(self);
        before
    }

    /// Whether the tick asked for when [`Service::tick_scheduler`] answered
    /// `mark` is over: the loop has taken the ask up, and every tick it has
    /// started since has finished. A tick already going when it was asked
    /// does not count, since it may have read the vault before whatever the
    /// ask was for.
    pub fn scheduler_ticked_since(&self, mark: u64) -> bool {
        use std::sync::atomic::Ordering;
        let sched = &self.state.sched;
        let done = sched.ticks_done.load(Ordering::SeqCst);
        !sched.tick_asked.load(Ordering::SeqCst)
            && done > mark
            && sched.ticks_started.load(Ordering::SeqCst) == done
    }
}

/// Run the scheduler until `stop` says otherwise.
///
/// Must be spawned on the runtime the rest of the process uses. Starting one
/// here would double the blocking pool and, worse, would mean the vault's
/// single-writer rule was being kept by two sets of threads that know nothing
/// about each other -- the rule `jatayu_server::start` already states.
pub async fn run(service: Arc<Service>, mut stop: tokio::sync::watch::Receiver<bool>) {
    use std::sync::atomic::Ordering;
    tracing::info!("the assistant's scheduler is awake");
    // A deadline rather than a sleep per turn, so a wake does not push the
    // next tick back.
    let mut next_tick = tokio::time::Instant::now() + TICK;
    loop {
        let woken = tokio::select! {
            _ = tokio::time::sleep_until(next_tick) => false,
            _ = service.state.sched.wake.notified() => true,
            _ = stop.changed() => break,
        };
        if *stop.borrow() {
            break;
        }
        // Deliberately *not* inside the `select!`. A tick that was cancelled
        // half way through would drop the future carrying a live model turn,
        // which is the one thing this loop must never do: the run's row would
        // be left saying `Running` with nothing to finish it. Stopping is
        // therefore checked between ticks, and whoever asked for it waits.
        // A wake is taken up in the same loop, so runs stay one at a time.
        // A tick asked for (`Service::tick_scheduler`) is a whole one, and a
        // tick of the clock's answers the ask as well.
        let sched = &service.state.sched;
        if woken && !sched.tick_asked.load(Ordering::SeqCst) {
            run_queued_now(&service).await;
            continue;
        }
        // Counted as started before the ask is marked taken up, so nobody
        // waiting on the ask sees it answered while this tick is going.
        sched.ticks_started.fetch_add(1, Ordering::SeqCst);
        sched.tick_asked.store(false, Ordering::SeqCst);
        tick(&service).await;
        sched.ticks_done.fetch_add(1, Ordering::SeqCst);
        next_tick = tokio::time::Instant::now() + TICK;
    }
    // A run waiting on somebody's answer would hold this up for half an
    // hour; told to stop waiting, it finishes with what it has, and is
    // written down like any other.
    service.withdraw_run_questions();
    settle(&service).await;
    tracing::info!("the assistant's scheduler has stopped");
}

/// Wait for every run going on beside the tick -- the ones that may wait on
/// their person's answer -- to finish. Public so a test can see one through.
pub async fn settle(service: &Arc<Service>) {
    service.settle_runs().await;
}

/// One pass. Public so a test can drive it without waiting a minute.
pub async fn tick(service: &Arc<Service>) {
    let Some(vault) = service.get() else { return };

    // A locked vault has no key: nothing to read, nothing to spend. Also the
    // moment to honour the key timeout, which is what lets a machine serving
    // a vault with no window attached forget its key on schedule -- until
    // this existed, nothing polled it.
    if !vault.is_unlocked() {
        // The first tick after it opens again looks through the whole run
        // log, as the first tick of a process does.
        service.state.sched.forget_whole_look();
        service.state.sched.forget_past_meetings();
        return;
    }
    // Under the lock gate, as the lock and unlock commands are: an unlock
    // landing between forgetting the key and `locked()` would otherwise have
    // its freshly started tasks stopped under a live key.
    {
        let _gate = service.lock_gate().await;
        if vault.forget_key_if_idle() {
            service.state.sched.forget_whole_look();
            service.locked().await;
            return;
        }
    }
    // A second copy of the application holds the write claim. Reading is
    // fine and writing is not, and every routine writes something.
    if !vault.is_writable() {
        return;
    }

    // Meetings recorded before their figures were kept, or since by a build
    // that did not. See `crate::meeting::past`.
    crate::meeting::past::sweep(service, &vault);

    // Snoozed threads whose moment has passed, back to the inbox -- the
    // minute scheduler's hook `docs/plans/mail.md`'s phase 3 section asks
    // for, independent of whether this vault has routines at all. Errors are
    // logged rather than propagated: a mail-less vault answers `Ok(0)`
    // immediately (`Service::get`/`is_writable` are the only reads it does),
    // and a real failure here should not also cost this tick its routines.
    if let Err(e) = crate::mail::outbox::release_due_snoozes(service).await {
        tracing::warn!(error = %e, "could not release due snoozes");
    }

    // Tasks whose reminder has come round: theirs are sent, the assistant's
    // are started. See `reminders`. Before the routines, which may take the
    // rest of the minute.
    crate::reminders::sweep(service).await;

    // Time-sensitive tasks' own reminders as their deadlines come closer. See
    // `deadlines`.
    crate::deadlines::sweep(service).await;

    // New tasks and projects nobody has filed yet, under the person's own
    // projects, goals and areas -- the backstop for those not saved through
    // `save_task`/`save_project`. See `filing`.
    crate::filing::sweep(service).await;

    // Keeping in touch: tasks ticked off, and the day's pass once it is due,
    // which goes off on its own rather than holding up this tick. See
    // `keepintouch`.
    crate::keepintouch::sweep(service).await;

    // Once on each of the person's own days (which turns over at 04:00):
    // medication steps that have come due, experiments whose baseline has
    // been collected, plan placeholders for a plan that was not topped up,
    // and a safety net matching sessions to workouts. Marks nothing as done
    // when a step fails, beyond logging it: the next step still gets its run.
    {
        let today = jatayu_core::agent::proactive::owner_day(service.now(), &service.zone());
        if service.state.sched.daily_pass_due(today) {
            let vault = vault.clone();
            let yesterday = today.yesterday().unwrap_or(today);
            let _ = blocking(move || {
                if vault.supports_health()
                    && let Err(e) = vault.apply_dose_steps(today)
                {
                    tracing::warn!(error = %e, "could not apply medication dose steps");
                }
                if vault.supports_purpose() {
                    if let Err(e) = vault.advance_experiments(today) {
                        tracing::warn!(error = %e, "could not advance experiments");
                    }
                    if let Err(e) = vault.write_plan_placeholders(today) {
                        tracing::warn!(error = %e, "could not write plan placeholders");
                    }
                }
                if vault.supports_tasks()
                    && let Err(e) = vault.match_sessions(yesterday, today)
                {
                    tracing::warn!(error = %e, "could not match sessions to workouts");
                }
                Ok(())
            })
            .await;
        }
    }

    // Doses coming due, and a phone that has gone quiet. A vault with no
    // health data answers at once. See `health::reminders`.
    crate::health::reminders::sweep(service, &vault, service.now()).await;

    // Proposals: the expiry sweep, beside the snooze release just above and
    // independent of whether this vault has routines at all, on the same
    // reasoning -- a vault without proposals answers `false` immediately
    // (`supports_proposals` is the only read it does), and a real failure
    // here should not also cost this tick its routines.
    {
        let vault = vault.clone();
        let service = service.clone();
        let now = service.now();
        let _ = blocking(move || {
            if vault.supports_proposals() && sweep_proposals(&vault, now) {
                service.events().changed(Change::new(Kind::Proposal, Op::Updated));
            }
            // What the assistant changed on its own is kept for thirty days,
            // so letting go of the rest is a nightly chore, not a tick's.
            if vault.supports_agent() && service.state.sched.change_purge_due() {
                match vault.purge_changes(now) {
                    Ok(0) => {}
                    Ok(purged) => {
                        tracing::info!(changes = purged, "let go of changes kept past their days");
                    }
                    Err(e) => tracing::warn!(error = %e, "could not let go of old changes"),
                }
            }
            Ok(())
        })
        .await;
    }

    // Time blocks that have just ended become time spent -- see
    // `Vault::settle_blocks`. The calendar draws plans and records alike,
    // so this, not a button, is what moves an hour from one to the other.
    {
        let vault = vault.clone();
        let service = service.clone();
        let now = service.now();
        let _ = blocking(move || {
            if vault.supports_tasks() {
                let this = Arc::as_ptr(&vault) as usize;
                let whole = *service.state.sched.settled_vault.lock().unwrap() != this;
                let since = if whole {
                    None
                } else {
                    let today = now.to_zoned(jiff::tz::TimeZone::UTC).date();
                    today.checked_sub(jiff::Span::new().days(2)).ok()
                };
                match vault.settle_blocks(now, since) {
                    Ok(changed) => {
                        if whole {
                            *service.state.sched.settled_vault.lock().unwrap() = this;
                        }
                        if changed > 0 {
                            service.events().changed(Change::new(Kind::Block, Op::Updated));
                        }
                    }
                    Err(e) => tracing::warn!(error = %e, "could not settle ended time blocks"),
                }
            }
            Ok(())
        })
        .await;
    }

    // The meeting notes watcher -- "Take notes for Design sync?" -- and the
    // failed-spool expiry sweep. Neither is a routine and neither needs the
    // assistant, so both run here rather than waiting on
    // `supports_routines` below; both are no-ops, cheaply, on a vault with
    // meeting notes off. See `crate::meeting::watch` and
    // `crate::meeting::spool::expire_failed_tick`.
    {
        let vault = vault.clone();
        let service = service.clone();
        let _ = blocking(move || {
            crate::meeting::watch::tick(&service, &vault);
            crate::meeting::spool::expire_failed_tick(&service, &vault);
            // "Design sync starts in 10 minutes", at the times its calendar
            // or the reminder settings say -- distinct from the notes offer
            // just above, which comes as a meeting begins. See
            // `crate::arrivals`.
            crate::arrivals::tick_calendars(&service, &vault);
            Ok(())
        })
        .await;
    }

    // Briefs for the meetings about to start: gathered and written on tasks
    // of their own, and raised when done. See `crate::meeting::brief`.
    crate::meeting::brief::tick(service, &vault).await;

    // The two model-assisted mail features that run unasked, on their own
    // schedule rather than a tool call's -- see `crate::mail::ai`'s module
    // docs for why neither is a tool, and why each keeps its own per-minute
    // budget rather than sharing `check_mail_rate_limit`'s. Both are no-ops,
    // cheaply, on every account that has not turned them on.
    //
    // Beside the tick rather than in it, because a slow endpoint can spend
    // minutes on them, and the next tick is what the meeting watcher, the
    // reminders and every routine are waiting for: a meeting does not wait,
    // and a reminder that comes late enough never comes at all. One at a time:
    // a tick that finds the last ones still going leaves them to it. A mail
    // sync that stores new mail asks at once, and has them go once more.
    service.run_mail_passes(false);

    if !vault.supports_routines() {
        return;
    }

    // The two reads share one trip to the blocking pool: if the first fails
    // there is nothing due to compute anyway, and the order -- routines
    // first, then the settings that say what "now" is -- matches what the
    // two separate calls this replaced did.
    let Ok((routines, settings)) = blocking({
        let vault = vault.clone();
        move || Ok((vault.routines()?, vault.agent_settings().unwrap_or_default()))
    })
    .await
    else {
        return;
    };
    let now = settings.now();

    // Oldest first, so a morning where two routines are both due runs them in
    // the order they last ran rather than the order they were created.
    let mut due: Vec<(Routine, Due)> = routines
        .into_iter()
        .map(|r| (r.is_due(&now), r))
        .filter(|(d, _)| !matches!(d, Due::Later))
        .map(|(d, r)| (r, d))
        .collect();
    due.sort_by_key(|(r, _)| r.last_run_at.unwrap_or(r.created_at));

    for (routine, verdict) in due {
        // Its last slot is still being worked on beside the tick, waiting on
        // somebody perhaps. It stamps the slot when it ends; until then the
        // slot is neither due again nor missed.
        if service.routine_in_flight(routine.id) {
            continue;
        }
        match verdict {
            Due::Missed { slot } => {
                let late = pretty_minutes(now.timestamp().as_second() - slot.as_second());
                let reason = format!(
                    "its {} was {late} ago, past the {} minutes it allows",
                    clock_of(slot, &now),
                    routine.grace_minutes
                );
                // Grouped into one trip to the blocking pool: recording the
                // skip and stamping the slot are the same fact about the
                // same routine, and nothing between them needs the async
                // runtime.
                let skipped = blocking({
                    let vault = vault.clone();
                    let routine = routine.clone();
                    move || {
                        let id = skip(&vault, &routine, Some(slot), reason);
                        // Stamped even though nothing ran, or the same slot
                        // is reported missed on every tick for the rest of
                        // the day.
                        stamp(&vault, &routine, slot);
                        Ok(id)
                    }
                })
                .await;
                if let Ok(id) = skipped {
                    service.events().changed(run_change(id));
                }
            }
            Due::Now { slot } => {
                execute(service, &vault, &routine, Some(slot)).await;
            }
            Due::Later => {}
        }
    }

    // The triggers that are questions rather than moments. Evaluated as a
    // query on each tick rather than subscribed to, because the events they
    // are about arrive from somebody else's server on a refresh timer -- there
    // is no moment to compute in advance, and a subscription would have
    // nothing to fire it. Polling on the minute is also what makes a missed
    // window an honest nothing rather than a callback that never came.
    let routines_for_triggers = blocking({
        let vault = vault.clone();
        move || Ok(vault.routines().unwrap_or_default())
    })
    .await
    .unwrap_or_default();
    for routine in routines_for_triggers {
        if !routine.enabled || routine.trigger.is_clock() {
            continue;
        }
        let subjects = blocking({
            let vault = vault.clone();
            let routine = routine.clone();
            let now = now.clone();
            move || Ok(subjects_for(&vault, &routine, &now))
        })
        .await
        .unwrap_or_default();
        // Nothing in its window, which is most minutes: no log to read.
        if subjects.is_empty() {
            continue;
        }
        // Read once for the routine rather than once per subject: the guard
        // is the same set for all of them, and a routine with a hundred
        // subjects in its window would otherwise read its whole log a
        // hundred times.
        let mut done = blocking({
            let vault = vault.clone();
            let routine = routine.clone();
            let now = now.timestamp();
            move || Ok(already_about(&vault, &routine, now))
        })
        .await
        .unwrap_or_default();
        for subject in subjects {
            // Once per meeting, however many ticks it is in the window for.
            // The subject is the whole of that guard, which is why it is the
            // record's id rather than its title: two meetings called "Weekly"
            // are two meetings.
            if !done.insert(subject.key.clone()) {
                continue;
            }
            about(service, &vault, &routine, subject).await;
        }
    }

    // A row still `Running` that no live process claims is one a *previous*
    // process left behind; then whatever somebody asked for by hand. Both
    // from one read: the whole log on the first tick after the vault opens
    // and every so often after that, and otherwise only its recent end --
    // see `RECENT_RUNS`.
    let whole = service.state.sched.whole_look_due(&vault);
    let Some(open) = open_runs(&vault, &[Outcome::Running, Outcome::Queued], whole).await else {
        return;
    };
    if whole {
        service.state.sched.whole_look_done(&vault);
    }
    let (running, queued): (Vec<_>, Vec<_>) =
        open.into_iter().partition(|run| run.outcome == Outcome::Running);
    sweep_abandoned(service, &vault, running).await;
    carry_out_queued(service, &vault, queued).await;

    // The assistant's minute: whether anything happened worth a look. Returns at
    // once while it is off; a look runs beside the tick. See `crate::agent::proactive`.
    crate::agent::proactive::tick(service).await;
}

/// What [`wake`] has the loop do between ticks: the runs somebody has just
/// queued by hand, behind the same checks a tick makes before its routines.
async fn run_queued_now(service: &Arc<Service>) {
    let Some(vault) = service.get() else { return };
    if !vault.is_unlocked() || !vault.is_writable() || !vault.supports_routines() {
        return;
    }
    if let Some(queued) = open_runs(&vault, &[Outcome::Queued], false).await {
        carry_out_queued(service, &vault, queued).await;
    }
}

/// The runs whose outcome is one of `outcomes` -- the open ones, `Running`
/// and `Queued` -- across the whole log when `whole`, otherwise those
/// started within [`RECENT_RUNS`], against the wall clock, which is what a
/// run's start is stamped with. `None` when the log could not be read.
async fn open_runs(
    vault: &Arc<Vault>,
    outcomes: &[Outcome],
    whole: bool,
) -> Option<Vec<RoutineRun>> {
    let since = if whole { None } else { Timestamp::now().checked_sub(RECENT_RUNS).ok() };
    let query = RunQuery { outcomes: outcomes.to_vec(), since, ..Default::default() };
    let vault = vault.clone();
    blocking(move || Ok(vault.runs(&query)?)).await.ok()
}

/// Close whatever a pending proposal's own clock, or an event only mail can
/// raise, has already decided -- called from `tick`, beside
/// `release_due_snoozes`. Returns whether anything closed, so the caller
/// knows whether to raise a `Change`.
///
/// [`jatayu_core::Vault::expire_proposals`] handles every kind's own
/// deadline. A `SendMail` proposal has a second way to go stale that no
/// deadline alone can see -- its draft sent by hand, discarded, or gone
/// altogether -- so that is swept here too, in the same pass. Every failure
/// is logged and skipped rather than propagated: one bad row must not stop
/// the rest of the sweep, the way one routine's trouble does not stop
/// another's in the loop above.
///
/// Then whatever has been kept long enough is deleted, so a proposal nobody
/// accepted is off the screen and out of the database within a week of being
/// made. See [`jatayu_core::Vault::purge_proposals`].
fn sweep_proposals(vault: &Vault, now: Timestamp) -> bool {
    use jatayu_core::proposal::{Payload, ProposalKind};
    use jatayu_core::store::proposals::ProposalQuery;

    let mut closed = false;
    match vault.expire_proposals(now) {
        Ok(ids) => closed |= !ids.is_empty(),
        Err(e) => tracing::warn!(error = %e, "could not expire due proposals"),
    }

    let pending =
        vault.proposals(&ProposalQuery::pending_of(ProposalKind::Mail)).unwrap_or_else(|e| {
            tracing::warn!(error = %e, "could not list pending mail proposals");
            Vec::new()
        });
    for mut proposal in pending {
        let Payload::SendMail { draft_id } = &proposal.payload else { continue };
        let draft_id = *draft_id;
        let stale = match vault.draft(draft_id) {
            Ok(draft) => !matches!(draft.state, jatayu_core::mail::DraftState::Editing),
            // Gone altogether reads the same as no longer editing: either
            // way there is nothing left to send.
            Err(_) => true,
        };
        if !stale {
            continue;
        }
        proposal.close(jatayu_core::proposal::Outcome::Expired { at: now }, now);
        match vault.save_proposal(&proposal) {
            Ok(()) => closed = true,
            Err(e) => tracing::warn!(error = %e, "could not close a stale mail proposal"),
        }
    }
    match vault.purge_proposals(now) {
        Ok(ids) => closed |= !ids.is_empty(),
        Err(e) => tracing::warn!(error = %e, "could not delete old proposals"),
    }
    closed
}

/// One person's scheduler wake and once-in-a-while marks.
///
/// These were `static`s while a process held one vault, which made "one per
/// process" and "one per person" the same thing. With a `Service` per person
/// a shared mark is wrong in the quiet way: the second person's calendar
/// tick finds the first's recent look-ahead and skips its own, their spool
/// expiry waits out the other's hour, and a wake rung for one scheduler is
/// taken up by whichever happens to be waiting. Each person's scheduler now
/// has its own, held in [`crate::userstate::UserState`].
#[derive(Default)]
pub struct SchedulerMarks {
    /// What [`wake`] rings. A spare wake costs one short read of the queued
    /// runs; a wake while a tick runs is kept (`notify_one` stores a permit).
    pub(crate) wake: tokio::sync::Notify,
    /// The vault whose whole history of time blocks has been settled, by
    /// address. Every later tick only looks back two days: nothing older can
    /// have just ended.
    pub(crate) settled_vault: std::sync::Mutex<usize>,
    /// The vault whose whole run log was last looked through for open runs,
    /// and when. Held weakly, which also keeps its address from being handed
    /// to the next vault opened, so a new vault is never taken for one
    /// already seen.
    whole_look: std::sync::Mutex<Option<(std::sync::Weak<Vault>, std::time::Instant)>>,
    /// The vault the pass over past meetings was last started for, held as
    /// `whole_look`'s is.
    past_meetings: std::sync::Mutex<std::sync::Weak<Vault>>,
    /// When the calendar reminder tick last looked a week ahead, in seconds
    /// of the service's clock. Only meaningful once `wide_look_seeded` is set.
    wide_look_at: std::sync::atomic::AtomicI64,
    /// When the spool's failed-recording expiry last ran.
    pub(crate) last_expire_sweep: std::sync::Mutex<Option<std::time::Instant>>,
    /// When the assistant's old changes were last let go: once a night is
    /// enough for something kept thirty days.
    last_change_purge: std::sync::Mutex<Option<std::time::Instant>>,
    /// The owner day the daily pass last ran for. Rolls at 04:00 with the
    /// rest of the assistant's day, so a pass at 03:00 and one at 04:05 are
    /// two days and one at 04:05 and 15:00 the same.
    last_daily_pass: std::sync::Mutex<Option<jiff::civil::Date>>,
    /// Set once `wide_look_at` has been given its "never" value, so the
    /// derived `Default` (which would say 0, a look at the epoch) is not
    /// mistaken for a recent look.
    wide_look_seeded: std::sync::atomic::AtomicBool,
    /// A whole tick was asked for: the next wake makes one rather than only
    /// taking up the queued runs. See [`Service::tick_scheduler`].
    pub(crate) tick_asked: std::sync::atomic::AtomicBool,
    /// How many whole ticks the loop has started, and how many it has
    /// finished.
    pub(crate) ticks_started: std::sync::atomic::AtomicU64,
    pub(crate) ticks_done: std::sync::atomic::AtomicU64,
}

impl SchedulerMarks {
    /// The last wide look, or `None` for never. `Default` leaves the atomic at
    /// 0, so "never" is spelled by `wide_look_seeded` being unset.
    pub(crate) fn last_wide_look(&self) -> Option<i64> {
        use std::sync::atomic::Ordering;
        self.wide_look_seeded
            .load(Ordering::Relaxed)
            .then(|| self.wide_look_at.load(Ordering::Relaxed))
    }

    /// Note a wide look made at `at` seconds.
    pub(crate) fn wide_look_made(&self, at: i64) {
        use std::sync::atomic::Ordering;
        self.wide_look_at.store(at, Ordering::Relaxed);
        self.wide_look_seeded.store(true, Ordering::Relaxed);
    }

    /// Whether this tick should look through the whole run log: the first
    /// tick on this vault, the first after it was seen locked, or
    /// [`WHOLE_LOOK_EVERY`] since the last.
    fn whole_look_due(&self, vault: &Arc<Vault>) -> bool {
        let last = self.whole_look.lock().unwrap();
        !matches!(
            &*last,
            Some((seen, at)) if std::ptr::eq(seen.as_ptr(), Arc::as_ptr(vault))
                && at.elapsed() < WHOLE_LOOK_EVERY
        )
    }

    fn whole_look_done(&self, vault: &Arc<Vault>) {
        *self.whole_look.lock().unwrap() = Some((Arc::downgrade(vault), std::time::Instant::now()));
    }

    fn forget_whole_look(&self) {
        *self.whole_look.lock().unwrap() = None;
    }

    /// Whether the pass over past meetings has yet to start on `vault`.
    /// Taking it marks it started.
    pub(crate) fn past_meetings_due(&self, vault: &Arc<Vault>) -> bool {
        let mut seen = self.past_meetings.lock().unwrap();
        if std::ptr::eq(seen.as_ptr(), Arc::as_ptr(vault)) {
            return false;
        }
        *seen = Arc::downgrade(vault);
        true
    }

    pub(crate) fn forget_past_meetings(&self) {
        *self.past_meetings.lock().unwrap() = std::sync::Weak::new();
    }

    /// The person's vault was closed: forget every mark made against it, so
    /// the next one opened gets its first-tick looks again. The wake is kept;
    /// it belongs to the scheduler, not to a vault.
    pub fn reset(&self) {
        use std::sync::atomic::Ordering;
        *self.settled_vault.lock().unwrap() = 0;
        self.forget_whole_look();
        self.forget_past_meetings();
        self.wide_look_seeded.store(false, Ordering::Relaxed);
        *self.last_expire_sweep.lock().unwrap() = None;
        *self.last_change_purge.lock().unwrap() = None;
        *self.last_daily_pass.lock().unwrap() = None;
    }

    /// Whether the daily pass has yet to run on the owner's day `today`.
    /// Taking it marks the day done.
    fn daily_pass_due(&self, today: jiff::civil::Date) -> bool {
        let mut last = self.last_daily_pass.lock().unwrap();
        if *last == Some(today) {
            return false;
        }
        *last = Some(today);
        true
    }

    /// Whether this tick should let go of changes kept past their thirty
    /// days: the first tick after the vault opened, then once in
    /// [`CHANGE_PURGE_EVERY`]. Taking it marks it done.
    fn change_purge_due(&self) -> bool {
        let mut last = self.last_change_purge.lock().unwrap();
        if last.is_some_and(|at| at.elapsed() < CHANGE_PURGE_EVERY) {
            return false;
        }
        *last = Some(std::time::Instant::now());
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What the loop does around a tick, as `run` does it.
    fn loop_starts(svc: &Service) {
        use std::sync::atomic::Ordering;
        svc.state.sched.ticks_started.fetch_add(1, Ordering::SeqCst);
        svc.state.sched.tick_asked.store(false, Ordering::SeqCst);
    }

    fn loop_finishes(svc: &Service) {
        svc.state.sched.ticks_done.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    }

    #[test]
    fn an_asked_for_tick_is_over_once_the_loop_has_made_one_after_the_ask() {
        let svc = Service::new();
        let mark = svc.tick_scheduler();
        assert!(!svc.scheduler_ticked_since(mark), "not taken up yet");
        loop_starts(&svc);
        assert!(!svc.scheduler_ticked_since(mark), "taken up, still going");
        loop_finishes(&svc);
        assert!(svc.scheduler_ticked_since(mark));
    }

    #[test]
    fn a_tick_already_going_when_one_is_asked_for_does_not_answer_it() {
        let svc = Service::new();
        loop_starts(&svc);
        let mark = svc.tick_scheduler();
        loop_finishes(&svc);
        assert!(!svc.scheduler_ticked_since(mark), "began before the ask");
        loop_starts(&svc);
        assert!(!svc.scheduler_ticked_since(mark));
        loop_finishes(&svc);
        assert!(svc.scheduler_ticked_since(mark));
    }

    #[test]
    fn old_changes_are_let_go_once_in_a_while_not_every_tick() {
        let marks = SchedulerMarks::default();
        assert!(marks.change_purge_due(), "the first tick after a vault opens");
        assert!(!marks.change_purge_due(), "and not the next");
        marks.reset();
        assert!(marks.change_purge_due(), "a vault opened again starts afresh");
    }

    #[test]
    fn the_daily_pass_runs_once_on_each_owner_day() {
        let marks = SchedulerMarks::default();
        let day = jiff::civil::date(2026, 12, 19);
        let next = jiff::civil::date(2026, 12, 20);
        assert!(marks.daily_pass_due(day));
        assert!(!marks.daily_pass_due(day), "a second tick of the same day leaves it be");
        assert!(marks.daily_pass_due(next), "the next day is a new pass");
        marks.reset();
        assert!(marks.daily_pass_due(next), "a vault opened again runs it afresh");
    }
}
