//! Undoing an event the assistant made or moved on its own.
//!
//! What it changes in the vault, the vault undoes by itself
//! ([`jatayu_core::Vault::undo_change`]). An event is on its account's
//! server, so it is put back there first, the way every other change to one
//! is made, and the vault's copy follows from the sync.
//!
//! It is refused when the event is no longer as the change left it
//! ([`EventChange::after`]), as its server has it now: one the person has
//! moved, renamed, written in or invited somebody to since is theirs.

use crate::error::{CommandError, CommandResult, codes};
use crate::service::{Service, blocking};
use jatayu_core::Vault;
use jatayu_core::agent::changes::{Change, EventChange};
use jatayu_core::calendar::{Event, EventDraft, EventScope};
use jatayu_core::recurrence::Recurrence;
use std::sync::Arc;

fn refuse(why: &str) -> CommandError {
    CommandError::new(codes::INVALID, why)
}

/// Whether two descriptions say the same. A server may end lines its own way
/// or drop the space at the end.
fn same_words(a: &str, b: &str) -> bool {
    a.split_whitespace().eq(b.split_whitespace())
}

/// Whether two drafts are at the same time. An all-day event is the days it is
/// on, which each server writes in a zone of its own.
fn same_time(a: &EventDraft, b: &EventDraft) -> bool {
    a.all_day == b.all_day
        && if a.all_day {
            a.start_date() == b.start_date() && a.end_date_exclusive() == b.end_date_exclusive()
        } else {
            a.start == b.start && a.end == b.end
        }
}

/// Whether two rules repeat alike, going by what every server keeps as it was
/// written.
fn same_rule(a: Option<&Recurrence>, b: Option<&Recurrence>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(a), Some(b)) => (a.frequency, a.interval) == (b.frequency, b.interval),
        _ => false,
    }
}

/// Refuses an event that is not as the change left it.
fn as_left(left: &EventDraft, now: &EventDraft) -> CommandResult<()> {
    if !now.attendees.is_empty() {
        return Err(refuse(
            "somebody has been invited to this event since, and undoing it would write to them. \
             Change it in Calendar instead",
        ));
    }
    if !same_time(left, now) {
        return Err(refuse("this event has been moved since, so it was left where it is"));
    }
    let same = left.title.trim() == now.title.trim()
        && left.location.trim() == now.location.trim()
        && same_words(&left.description, &now.description)
        && same_rule(left.recurrence.as_ref(), now.recurrence.as_ref());
    if !same {
        return Err(refuse("this event has been changed since, so it was left as it is"));
    }
    Ok(())
}

/// Refuses what cannot be put back from here, whatever the event is like now.
fn can_put_back(done: &EventChange) -> CommandResult<()> {
    let Some(was) = &done.before else { return Ok(()) };
    if done.scope == EventScope::Series {
        // The times of a series are its first occurrence's, and the one that
        // was picked may be any of them.
        return Err(refuse(
            "this changed every time the event repeats. Change it back in Calendar",
        ));
    }
    if !was.attendees.is_empty() {
        return Err(refuse(
            "undoing this would write to the people invited. Change it back in Calendar",
        ));
    }
    Ok(())
}

/// The vault's copy of the event a change made or moved: by the id it had, or
/// by what it was left as, for one that was not back from its server yet or
/// has another id since.
fn copy_of(vault: &Vault, done: &EventChange) -> jatayu_core::Result<Option<Event>> {
    if let Some(event) = done.event_id.and_then(|id| vault.event(id).ok()) {
        return Ok(Some(event));
    }
    vault.event_starting(done.calendar_id, done.after.start, &done.after.title)
}

/// Undo `change` on the calendar its event is on, then mark it undone.
pub(crate) async fn undo_event_change(svc: &Arc<Service>, change: Change) -> CommandResult<Change> {
    if change.undone_at.is_some() {
        return Err(refuse("this has already been undone"));
    }
    let Some(done) = change.event else { return Err(refuse("this change names no event")) };
    can_put_back(&done)?;
    let vault = svc.require()?;
    let look = || {
        let (vault, done) = (vault.clone(), done.clone());
        blocking(move || Ok(copy_of(&vault, &done)?))
    };
    let mut event = look().await?;
    if event.is_none() {
        super::resync_after_write(svc, &vault, done.calendar_id).await;
        event = look().await?;
    }
    let event = event.ok_or_else(|| {
        refuse("this event has been moved or deleted since, so there is nothing to undo")
    })?;
    // Against what the server has now, not the vault's copy of it, which may
    // be from before the change.
    let now = super::load_event(svc, &vault, &event).await?.draft;
    as_left(&done.after, &now)?;
    match &done.before {
        None => super::restore::delete_event_keeping(svc, &vault, &event, done.scope).await?,
        Some(was) => super::update_event(svc, &vault, &event, was, done.scope).await?,
    }
    let id = change.id;
    svc.on_vault(move |vault| vault.mark_change_undone(id)).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use jatayu_core::calendar::Attendee;
    use jatayu_core::id::CalendarId;
    use jatayu_core::recurrence::Frequency;

    fn draft(start: &str) -> EventDraft {
        let start: jiff::Timestamp = start.parse().unwrap();
        EventDraft {
            title: "Gym".into(),
            description: "Bring the shoes.\nLocker 12".into(),
            location: "Main St".into(),
            start,
            end: start + jiff::SignedDuration::from_hours(1),
            all_day: false,
            tz: "UTC".into(),
            attendees: Vec::new(),
            recurrence: None,
        }
    }

    fn weekly() -> Recurrence {
        serde_json::from_value(serde_json::json!({ "frequency": "weekly" })).unwrap()
    }

    #[test]
    fn an_event_is_as_it_was_left_however_its_server_writes_it() {
        let left = draft("2026-12-28T09:00:00Z");
        assert!(as_left(&left, &left).is_ok());
        let wire = EventDraft {
            description: "Bring the shoes.\r\nLocker 12\r\n".into(),
            tz: "Etc/UTC".into(),
            ..left.clone()
        };
        assert!(as_left(&left, &wire).is_ok());

        // The same day, from midnight in another zone.
        let day = EventDraft {
            all_day: true,
            start: "2026-12-28T00:00:00Z".parse().unwrap(),
            end: "2026-12-29T00:00:00Z".parse().unwrap(),
            ..left.clone()
        };
        let there = EventDraft {
            start: "2026-12-28T08:00:00Z".parse().unwrap(),
            end: "2026-12-29T08:00:00Z".parse().unwrap(),
            tz: "America/Los_Angeles".into(),
            ..day.clone()
        };
        assert!(as_left(&day, &there).is_ok());

        // A server may write out the day a weekly event is on.
        let mut spelled = weekly();
        assert_eq!(spelled.frequency, Frequency::Weekly);
        spelled.weekdays = vec![jatayu_core::recurrence::Weekday::Monday];
        let repeats = EventDraft { recurrence: Some(weekly()), ..left.clone() };
        let back = EventDraft { recurrence: Some(spelled), ..left };
        assert!(as_left(&repeats, &back).is_ok());
    }

    #[test]
    fn one_the_person_changed_since_is_left_alone() {
        let left = draft("2026-12-28T09:00:00Z");
        let said = |now: EventDraft| as_left(&left, &now).unwrap_err().message;
        assert!(said(draft("2026-12-29T09:00:00Z")).contains("moved since"));
        let longer = EventDraft { end: "2026-12-28T11:00:00Z".parse().unwrap(), ..left.clone() };
        assert!(said(longer).contains("moved since"));
        for now in [
            EventDraft { title: "Swim".into(), ..left.clone() },
            EventDraft { location: String::new(), ..left.clone() },
            EventDraft { description: "Bring the shoes. Locker 14".into(), ..left.clone() },
            EventDraft { recurrence: Some(weekly()), ..left.clone() },
        ] {
            assert!(said(now).contains("changed since"));
        }
        let invited =
            EventDraft { attendees: vec![Attendee::new("sam@example.com")], ..left.clone() };
        assert!(said(invited).contains("invited"));
    }

    #[test]
    fn a_series_is_taken_away_whole_but_not_moved_back() {
        let after = EventDraft { recurrence: Some(weekly()), ..draft("2026-12-28T09:00:00Z") };
        let mut done = EventChange {
            calendar_id: CalendarId::new(),
            event_id: None,
            before: None,
            after: after.clone(),
            scope: EventScope::Series,
        };
        assert!(can_put_back(&done).is_ok());
        done.before = Some(after.clone());
        assert!(can_put_back(&done).unwrap_err().message.contains("every time"));
        done.scope = EventScope::Occurrence;
        assert!(can_put_back(&done).is_ok());
        let with = EventDraft { attendees: vec![Attendee::new("sam@example.com")], ..after };
        done.before = Some(with);
        assert!(can_put_back(&done).unwrap_err().message.contains("invited"));
    }
}
