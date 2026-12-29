//! What the minute tick looks after whether or not this vault has routines,
//! in the order it does so. A new periodic pass is one function here and one
//! line in [`SWEEPS`].

use crate::domains::sittings::{announce_written, watching_settings};
use crate::events::{Change, Kind, Op};
use crate::service::{Service, blocking};
use futures::future::BoxFuture;
use jatayu_core::Vault;
use jiff::Timestamp;
use std::sync::Arc;
use std::sync::atomic::Ordering;

/// One pass of the tick's. It answers nothing: each logs its own trouble, so
/// that one failing does not cost the tick the rest.
type Sweep = for<'a> fn(&'a Arc<Service>, &'a Arc<Vault>) -> BoxFuture<'a, ()>;

/// Run in this order, one after another, on a vault that is open, unlocked and
/// ours to write. The names are for a reader and for the test that holds the
/// order.
///
/// All of them come before the routines, which may take the rest of the
/// minute. Those that reach a model or a slow server go off on their own
/// rather than hold the tick up.
pub(super) const SWEEPS: &[(&str, Sweep)] = &[
    // Meetings recorded before their figures were kept, or since by a build
    // that did not. See `crate::meeting::past`.
    ("meetings.past", past_meetings),
    // Snoozed threads first back to the inbox, whether or not this vault has
    // routines at all.
    ("mail.snoozes", snoozes),
    // Tasks whose reminder has come round: theirs are sent, the assistant's
    // are started. See `reminders`. Before the routines, which may take the
    // rest of the minute.
    ("tasks.reminders", reminders),
    // Time-sensitive tasks' own reminders as their deadlines come closer. See
    // `deadlines`.
    ("tasks.deadlines", deadlines),
    // New tasks and projects nobody has filed yet, under the person's own
    // projects, goals and areas -- the backstop for those not saved through
    // `save_task`/`save_project`. See `filing`.
    ("tasks.filing", filing),
    // Keeping in touch: tasks ticked off, and the day's pass once it is due,
    // which goes off on its own rather than holding up this tick. See
    // `keepintouch`.
    ("keep-in-touch", keep_in_touch),
    ("daily", daily_pass),
    // Doses coming due, and a phone that has gone quiet. A vault with no
    // health data answers at once. See `health::reminders`.
    ("health.reminders", health_reminders),
    // Beside the snooze release above, on the same reasoning.
    ("proposals", proposals),
    // Sessions left alone for hours are ended where they were left, and long
    // ended ones forgotten. Before the blocks, which settle what this puts on
    // the calendar.
    ("sessions", sessions),
    ("blocks", settle_blocks),
    // Neither this nor the briefs is a routine or needs the assistant, so
    // both run here rather than waiting on `supports_routines`.
    ("meetings.watch", meetings_watch),
    // Briefs for the meetings about to start: gathered and written on tasks
    // of their own, and raised when done. See `crate::meeting::brief`.
    ("meetings.brief", meeting_briefs),
    // What a run nobody watched put on their schedule or moved, said once the
    // run is over and it is not night. See `told`.
    ("schedule.told", schedule_told),
    // What each prompt that learns is owed: told when a day has gone by
    // without a brief, and thought over once a night, beside the tick. See
    // `learning`.
    ("learning", learning),
    // What happened before Activity was kept, written down once, and what is
    // past how long it is kept let go of. See `docs/plans/activity.md`.
    ("activity", activity),
    // Last: started beside the tick, so nothing waits on them.
    ("mail.passes", mail_passes),
];

fn learning<'a>(service: &'a Arc<Service>, vault: &'a Arc<Vault>) -> BoxFuture<'a, ()> {
    Box::pin(crate::learning::sweep(service, vault))
}

/// Neither step needs the assistant. The first time is one call that writes
/// everything, asked again until it says nothing was left; a lock part way
/// through fails it, and a later tick begins again.
fn activity<'a>(service: &'a Arc<Service>, vault: &'a Arc<Vault>) -> BoxFuture<'a, ()> {
    Box::pin(async move {
        if !vault.is_unlocked() || !vault.is_writable() {
            return;
        }
        let vault = vault.clone();
        let service = service.clone();
        let now = service.now();
        let _ = blocking(move || {
            let marks = &service.state.sched;
            if !marks.activity_begun.load(Ordering::Acquire) {
                let begun = loop {
                    match vault.begin_activity(now) {
                        Ok(true) => {}
                        Ok(false) => break Ok(()),
                        Err(e) => break Err(e),
                    }
                };
                match begun {
                    Ok(()) => marks.activity_begun.store(true, Ordering::Release),
                    Err(e) => {
                        tracing::debug!(error = %e, "could not write down what happened before");
                    }
                }
            }
            if marks.activity_purge_due() {
                match vault.purge_old_activity(now) {
                    Ok(0) => {}
                    Ok(purged) => {
                        tracing::info!(rows = purged, "let go of activity kept past its time");
                    }
                    Err(e) => tracing::warn!(error = %e, "could not let go of old activity"),
                }
            }
            Ok(())
        })
        .await;
    })
}

fn schedule_told<'a>(service: &'a Arc<Service>, vault: &'a Arc<Vault>) -> BoxFuture<'a, ()> {
    Box::pin(crate::told::sweep(service, vault))
}

fn past_meetings<'a>(service: &'a Arc<Service>, vault: &'a Arc<Vault>) -> BoxFuture<'a, ()> {
    Box::pin(async move { crate::meeting::past::sweep(service, vault) })
}

/// The minute scheduler's hook `docs/plans/mail.md`'s phase 3 section asks
/// for. A mail-less vault answers `Ok(0)` immediately
/// (`Service::get`/`is_writable` are the only reads it does), and a real
/// failure here should not also cost this tick its routines.
fn snoozes<'a>(service: &'a Arc<Service>, _: &'a Arc<Vault>) -> BoxFuture<'a, ()> {
    Box::pin(async move {
        if let Err(e) = crate::mail::outbox::release_due_snoozes(service).await {
            tracing::warn!(error = %e, "could not release due snoozes");
        }
    })
}

fn reminders<'a>(service: &'a Arc<Service>, _: &'a Arc<Vault>) -> BoxFuture<'a, ()> {
    Box::pin(crate::reminders::sweep(service))
}

fn deadlines<'a>(service: &'a Arc<Service>, _: &'a Arc<Vault>) -> BoxFuture<'a, ()> {
    Box::pin(crate::deadlines::sweep(service))
}

fn filing<'a>(service: &'a Arc<Service>, _: &'a Arc<Vault>) -> BoxFuture<'a, ()> {
    Box::pin(crate::filing::sweep(service))
}

fn keep_in_touch<'a>(service: &'a Arc<Service>, _: &'a Arc<Vault>) -> BoxFuture<'a, ()> {
    Box::pin(crate::keepintouch::sweep(service))
}

/// Once on each of the person's own days (which turns over at 04:00):
/// medication steps that have come due, experiments whose baseline has
/// been collected, plan placeholders for a plan that was not topped up,
/// and a safety net matching sessions to workouts. Marks nothing as done
/// when a step fails, beyond logging it: the next step still gets its run.
fn daily_pass<'a>(service: &'a Arc<Service>, vault: &'a Arc<Vault>) -> BoxFuture<'a, ()> {
    Box::pin(async move {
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
    })
}

fn health_reminders<'a>(service: &'a Arc<Service>, vault: &'a Arc<Vault>) -> BoxFuture<'a, ()> {
    Box::pin(async move { crate::health::reminders::sweep(service, vault, service.now()).await })
}

/// Proposals: the expiry sweep, beside the snooze release and
/// independent of whether this vault has routines at all, on the same
/// reasoning -- a vault without proposals answers `false` immediately
/// (`supports_proposals` is the only read it does), and a real failure
/// here should not also cost this tick its routines.
fn proposals<'a>(service: &'a Arc<Service>, vault: &'a Arc<Vault>) -> BoxFuture<'a, ()> {
    Box::pin(async move {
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
    })
}

/// Close whatever a pending proposal's own clock, or an event only mail can
/// raise, has already decided -- the work of the `proposals` sweep. Returns whether anything closed, so the caller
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
        let Payload::SendMail { draft_id, .. } = &proposal.payload else { continue };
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

/// Sessions under way that have gone quiet, ended -- see
/// `Vault::tidy_sittings` -- and whatever that logged, announced.
fn sessions<'a>(service: &'a Arc<Service>, vault: &'a Arc<Vault>) -> BoxFuture<'a, ()> {
    Box::pin(async move {
        let vault = vault.clone();
        let now = service.now();
        let (tidied, touched) = crate::touched::scope(blocking(move || {
            let lifting = vault.open_sittings()?.iter().any(|s| !s.exercises.is_empty());
            Ok(watching_settings(&vault, lifting, || vault.tidy_sittings(now))?)
        }))
        .await;
        match tidied {
            Ok((_, settings)) => {
                let sink = service.events();
                crate::events::emit_touched(
                    sink.as_ref(),
                    None,
                    &touched,
                    Kind::Sitting,
                    Op::Updated,
                );
                announce_written(service, &touched, settings);
            }
            Err(e) => tracing::warn!(error = %e, "could not tidy sessions"),
        }
    })
}

/// Time blocks that have just ended become time spent -- see
/// `Vault::settle_blocks`. The calendar draws plans and records alike,
/// so this, not a button, is what moves an hour from one to the other.
fn settle_blocks<'a>(service: &'a Arc<Service>, vault: &'a Arc<Vault>) -> BoxFuture<'a, ()> {
    Box::pin(async move {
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
    })
}

/// The meeting notes watcher -- "Take notes for Design sync?" -- and the
/// failed-spool expiry sweep. Neither is a routine and neither needs the
/// assistant, so both run here rather than waiting on
/// `supports_routines` in the tick; both are no-ops, cheaply, on a vault with
/// meeting notes off. See `crate::meeting::watch` and
/// `crate::meeting::spool::expire_failed_tick`.
fn meetings_watch<'a>(service: &'a Arc<Service>, vault: &'a Arc<Vault>) -> BoxFuture<'a, ()> {
    Box::pin(async move {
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
    })
}

fn meeting_briefs<'a>(service: &'a Arc<Service>, vault: &'a Arc<Vault>) -> BoxFuture<'a, ()> {
    Box::pin(crate::meeting::brief::tick(service, vault))
}

/// The two model-assisted mail features that run unasked, on their own
/// schedule rather than a tool call's -- see `crate::mail::ai`'s module
/// docs for why neither is a tool, and why each keeps its own per-minute
/// budget rather than sharing `check_mail_rate_limit`'s. Both are no-ops,
/// cheaply, on every account that has not turned them on.
///
/// Beside the tick rather than in it, because a slow endpoint can spend
/// minutes on them, and the next tick is what the meeting watcher, the
/// reminders and every routine are waiting for: a meeting does not wait,
/// and a reminder that comes late enough never comes at all. One at a time:
/// a tick that finds the last ones still going leaves them to it. A mail
/// sync that stores new mail asks at once, and has them go once more.
fn mail_passes<'a>(service: &'a Arc<Service>, _: &'a Arc<Vault>) -> BoxFuture<'a, ()> {
    Box::pin(async move { service.run_mail_passes(false) })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A sweep added, dropped or moved is a choice: the reasons for the order
    /// are on the list.
    #[test]
    fn the_tick_sweeps_in_this_order() {
        let names: Vec<&str> = SWEEPS.iter().map(|(name, _)| *name).collect();
        assert_eq!(
            names,
            [
                "meetings.past",
                "mail.snoozes",
                "tasks.reminders",
                "tasks.deadlines",
                "tasks.filing",
                "keep-in-touch",
                "daily",
                "health.reminders",
                "proposals",
                "sessions",
                "blocks",
                "meetings.watch",
                "meetings.brief",
                "schedule.told",
                "learning",
                "activity",
                "mail.passes",
            ]
        );
    }
}
