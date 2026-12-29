//! Telling the person what was scheduled or moved for them.
//!
//! A run working unasked puts time on the calendar and moves what will not
//! happen, without asking first (`docs/plans/doing-not-asking.md`). This is
//! the other half: once the run is over, one notification says what is
//! scheduled now and when, and opens it, so that it can be changed. Each
//! change can also be undone in "What Jatayu did".
//!
//! One notification a run, not one a change, and none at night: what a dream
//! did is said in the morning. A run already told of has a notice under its
//! key in the log, which is what stops it being told again.

use crate::service::{Service, blocking};
use jatayu_core::Vault;
use jatayu_core::agent::changes::{Change, ChangeArea, ChangeQuery, RecordRef};
use jatayu_core::id::RoutineRunId;
use jatayu_core::notice::{CHANGES, Notice, Urgency, item_address};
use jiff::{SignedDuration, Timestamp};
use std::collections::HashSet;
use std::sync::Arc;
use std::sync::atomic::Ordering;

/// How far back a run may have ended and still be told of: last night's,
/// after a day away. Older than that it is history.
const TOLD_WITHIN: SignedDuration = SignedDuration::from_hours(36);

/// How many changes the notification's detail lists.
const LISTED: usize = 12;

/// The key one run's notification is known by.
fn key(run: RoutineRunId) -> String {
    format!("schedule:{run}")
}

/// Look at the next chance: a run that may have changed something is over.
pub(crate) fn look(service: &Service) {
    service.state.sched.told.store(false, Ordering::Release);
}

/// One pass: every run over since the last one, once it is not night. Does
/// nothing at all unless [`look`] asked, which it does as a vault opens too.
pub(crate) async fn sweep(service: &Arc<Service>, vault: &Arc<Vault>) {
    if service.state.sched.told.load(Ordering::Acquire) {
        return;
    }
    let now = service.now();
    let told: HashSet<String> = service.notices_now().into_iter().filter_map(|n| n.key).collect();
    // Marked first, so that a run ending while this looks is looked at next.
    service.state.sched.told.store(true, Ordering::Release);
    let found = blocking({
        let vault = vault.clone();
        move || Ok(untold(&vault, &told, now)?)
    })
    .await;
    match found {
        // Night: asked again next minute, until it is morning.
        Ok(None) => look(service),
        Ok(Some(notices)) => {
            for notice in notices {
                service.notice(notice);
            }
        }
        Err(e) => {
            look(service);
            tracing::warn!(error = %e.message, "could not look for schedule changes to tell of");
        }
    }
}

/// The notifications owed, oldest run first; `None` while it is night.
fn untold(
    vault: &Vault,
    told: &HashSet<String>,
    now: Timestamp,
) -> jatayu_core::Result<Option<Vec<Notice>>> {
    let settings = vault.agent_settings().unwrap_or_default();
    if settings.night().contains(&now.to_zoned(settings.zone())) {
        return Ok(None);
    }
    let mut changes = vault.changes(&ChangeQuery {
        since: Some(now - TOLD_WITHIN),
        area: Some(ChangeArea::Schedule),
        ..ChangeQuery::default()
    })?;
    // Listed newest first; told in the order they were made.
    changes.reverse();
    let mut runs: Vec<(RoutineRunId, Vec<Change>)> = Vec::new();
    for change in changes {
        // One made in no run was made in a turn that says so itself.
        let Some(run) = change.run_id else { continue };
        match runs.iter_mut().find(|(id, _)| *id == run) {
            Some((_, made)) => made.push(change),
            None => runs.push((run, vec![change])),
        }
    }
    Ok(Some(
        runs.into_iter()
            .filter(|(run, _)| !told.contains(&key(*run)))
            // One still going may change more, and asks again when it is over.
            .filter(|(run, _)| vault.run(*run).is_ok_and(|r| r.finished_at.is_some()))
            .map(|(run, made)| telling(run, &made, now))
            .collect(),
    ))
}

/// Where a tap goes for one change: what it is about.
fn opens(change: &Change) -> String {
    match change.records().first() {
        Some(RecordRef::Task(id)) => item_address("todo", &id.to_string()),
        Some(RecordRef::Block(id)) => item_address("calendar", &format!("block:{id}")),
        Some(RecordRef::Event(id)) => item_address("calendar", &format!("event:{id}")),
        _ => CHANGES.to_string(),
    }
}

/// Whose words these are, so that only a reader allowed all of them has them:
/// an event's name is the calendar's, a task's and a planned hour's are the
/// tasks'.
fn domain(made: &[Change]) -> &'static str {
    match (made.iter().any(Change::touches_events), made.iter().all(Change::touches_events)) {
        (false, _) => "tasks",
        (true, true) => "calendars",
        (true, false) => "all",
    }
}

/// One run's notification: what it did, in the words the change log has.
fn telling(run: RoutineRunId, made: &[Change], now: Timestamp) -> Notice {
    let (title, text, opens) = match made {
        [one] => {
            let title = if one.only_made() { "Scheduled for you" } else { "Rescheduled for you" };
            (title.to_string(), one.summary.clone(), opens(one))
        }
        many => {
            let more = many.len() - 1;
            let first = many.first().map(|c| c.summary.as_str()).unwrap_or_default();
            (
                format!("{} changes to your schedule", many.len()),
                format!("{first}, and {more} more"),
                CHANGES.to_string(),
            )
        }
    };
    let mut lines: Vec<String> = made
        .iter()
        .take(LISTED)
        .map(|c| match c.why.trim() {
            "" => format!("- {}", c.summary),
            why => format!("- {}: {why}", c.summary),
        })
        .collect();
    if made.len() > LISTED {
        lines.push(format!("- and {} more", made.len() - LISTED));
    }
    let mut notice = Notice::new(
        "schedule",
        title,
        format!("{}. Tell Jatayu if another time is better.", text.trim_end_matches('.')),
        Urgency::Normal,
        now,
    )
    .with_detail(lines.join("\n"))
    .with_key(key(run))
    .with_domain(Some(domain(made)))
    .with_opens(opens);
    notice.run = Some(run);
    notice
}

#[cfg(test)]
mod tests {
    use super::*;
    use jatayu_core::agent::changes::{Before, ChangeDraft, EventChange};
    use jatayu_core::calendar::{EventDraft, EventScope};
    use jatayu_core::id::{BlockId, CalendarId, ChangeId, EventId, TaskId};
    use jatayu_core::routine::{Outcome, Routine, RoutineRun, Trigger};
    use jatayu_core::task::Task;

    fn made(summary: &str, before: Vec<Before>, created: Vec<RecordRef>) -> Change {
        Change {
            id: ChangeId::new(),
            at: Timestamp::UNIX_EPOCH,
            run_id: None,
            tool: String::new(),
            area: ChangeArea::Schedule,
            summary: summary.into(),
            why: String::new(),
            before,
            created,
            after: Vec::new(),
            event: None,
            undone_at: None,
        }
    }

    /// An event added to a calendar, or moved on it.
    fn on_a_calendar(id: Option<EventId>, moved: bool) -> Change {
        let after = EventDraft {
            title: "Gym".into(),
            description: String::new(),
            location: String::new(),
            start: Timestamp::UNIX_EPOCH,
            end: Timestamp::UNIX_EPOCH + SignedDuration::from_hours(1),
            all_day: false,
            tz: "UTC".into(),
            attendees: Vec::new(),
            recurrence: None,
        };
        let event = EventChange {
            calendar_id: CalendarId::new(),
            event_id: id,
            before: moved.then(|| after.clone()),
            after,
            scope: EventScope::Occurrence,
        };
        Change { event: Some(Box::new(event)), ..made("Gym", Vec::new(), Vec::new()) }
    }

    #[test]
    fn one_change_says_what_and_when_and_opens_it() {
        let run = RoutineRunId::new();
        let block = BlockId::new();
        let said = "Planned \u{201c}Gym\u{201d} on Monday 28 December at 07:00, 1 h";
        let mut one = made(said, Vec::new(), vec![RecordRef::Block(block)]);
        one.why = "You asked for three sessions a week".into();
        let n = telling(run, &[one], Timestamp::UNIX_EPOCH);
        assert_eq!(n.title, "Scheduled for you");
        assert!(n.text.starts_with(said), "{}", n.text);
        assert!(n.text.ends_with("Tell Jatayu if another time is better."), "{}", n.text);
        assert!(n.detail.contains("three sessions a week"), "{}", n.detail);
        assert_eq!(n.key, Some(format!("schedule:{run}")));
        assert_eq!(n.run, Some(run));
        assert_eq!(n.domain.as_deref(), Some("tasks"));
        assert_eq!(n.address(), item_address("calendar", &format!("block:{block}")));
    }

    #[test]
    fn a_moved_task_and_event_open_where_they_are_now() {
        let task = Task::new("Draft the plan");
        let id = task.id;
        let n = telling(
            RoutineRunId::new(),
            &[made("Moved it", vec![Before::Task(Box::new(task))], Vec::new())],
            Timestamp::UNIX_EPOCH,
        );
        assert_eq!(n.title, "Rescheduled for you");
        assert_eq!(n.address(), item_address("todo", &id.to_string()));

        let event = EventId(uuid::Uuid::now_v7());
        let n = telling(
            RoutineRunId::new(),
            &[on_a_calendar(Some(event), false)],
            Timestamp::UNIX_EPOCH,
        );
        assert_eq!(n.title, "Scheduled for you");
        assert_eq!(n.domain.as_deref(), Some("calendars"));
        assert_eq!(n.address(), item_address("calendar", &format!("event:{event}")));

        // Not back from its calendar yet: still the calendar's, and there is
        // the list to open.
        let n = telling(RoutineRunId::new(), &[on_a_calendar(None, true)], Timestamp::UNIX_EPOCH);
        assert_eq!(n.title, "Rescheduled for you");
        assert_eq!(n.domain.as_deref(), Some("calendars"));
        assert_eq!(n.address(), CHANGES);
    }

    #[test]
    fn only_a_reader_of_both_hears_of_a_task_and_an_event_together() {
        let task = made("Moved it", Vec::new(), vec![RecordRef::Task(TaskId::new())]);
        let event = on_a_calendar(Some(EventId(uuid::Uuid::now_v7())), false);
        assert_eq!(domain(std::slice::from_ref(&task)), "tasks");
        assert_eq!(domain(std::slice::from_ref(&event)), "calendars");
        assert_eq!(domain(&[task, event]), "all");
    }

    /// Told once, in the morning, when the run is over, and not of what was
    /// undone since or of what a chat had said itself.
    #[test]
    fn a_run_is_told_of_once_when_it_is_over_and_it_is_not_night() {
        let (_dir, vault) = crate::mail::sync::wiring::tests::test_vault();
        let mut settings = vault.agent_settings().unwrap();
        settings.timezone = Some("UTC".into());
        vault.save_agent_settings(&settings).unwrap();
        // A change is stamped when it is made, so the clock is moved, not it.
        let today = Timestamp::now().to_zoned(jiff::tz::TimeZone::UTC).date();
        let at = |hour: i8| {
            let day = today.tomorrow().unwrap().at(hour, 0, 0, 0);
            day.to_zoned(jiff::tz::TimeZone::UTC).unwrap().timestamp()
        };
        let routine = Routine::new("Overnight", "Think.", Trigger::Manual);
        let mut run = RoutineRun::new(&routine, None);
        vault.save_run(&run).unwrap();
        let moved = |run: Option<RoutineRunId>, title: &str| {
            let task = Task::new(title);
            vault.save_task(&task).unwrap();
            let draft = ChangeDraft {
                tool: "update_task".into(),
                area: ChangeArea::Schedule,
                summary: format!("Moved {title}"),
                why: String::new(),
                before: vec![Before::Task(Box::new(task))],
                created: Vec::new(),
                event: None,
            };
            vault.record_change(run, draft).unwrap()
        };
        moved(Some(run.id), "the long run");
        let undone = moved(Some(run.id), "the swim");
        vault.undo_change(undone.id).unwrap();
        moved(None, "the dentist");
        let nobody = HashSet::new();

        let owed = untold(&vault, &nobody, at(9)).unwrap().unwrap();
        assert!(owed.is_empty(), "it may still change more: {owed:?}");

        run.finish(Outcome::Done, "Done.");
        vault.save_run(&run).unwrap();
        assert!(untold(&vault, &nobody, at(3)).unwrap().is_none(), "not at three in the morning");
        let owed = untold(&vault, &nobody, at(9)).unwrap().unwrap();
        let [notice] = owed.as_slice() else { panic!("one run, one notification: {owed:?}") };
        assert_eq!(notice.title, "Rescheduled for you");
        assert!(notice.text.starts_with("Moved the long run. "), "{}", notice.text);

        let told = HashSet::from([notice.key.clone().unwrap()]);
        assert!(untold(&vault, &told, at(9)).unwrap().unwrap().is_empty(), "once");
        let later = at(9) + SignedDuration::from_hours(48);
        assert!(untold(&vault, &nobody, later).unwrap().unwrap().is_empty(), "by then it is old");
    }

    #[test]
    fn several_are_one_notification_that_opens_the_list() {
        let task = || made("Moved it", Vec::new(), vec![RecordRef::Task(TaskId::new())]);
        let many: Vec<Change> = (0..15).map(|_| task()).collect();
        let n = telling(RoutineRunId::new(), &many, Timestamp::UNIX_EPOCH);
        assert_eq!(n.title, "15 changes to your schedule");
        assert!(n.text.starts_with("Moved it, and 14 more."), "{}", n.text);
        assert_eq!(n.detail.lines().count(), LISTED + 1);
        assert!(n.detail.ends_with("and 3 more"), "{}", n.detail);
        assert_eq!(n.address(), CHANGES);
    }
}
