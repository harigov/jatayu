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
use jatayu_core::calendar::{EditableEvent, Event, EventDraft, EventScope};
use jatayu_core::meeting::detect::series_key_of;
use jatayu_core::recurrence::Recurrence;
use jatayu_core::store::calendars::EventQuery;
use jiff::civil::DateTime;
use std::collections::HashSet;
use std::sync::Arc;

/// More times than the vault keeps of any one event.
const MOST_TIMES: usize = 10_000;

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

/// Whether two events repeat alike. A server may write out the day a weekly
/// one is on.
fn same_rule(a: &EventDraft, b: &EventDraft) -> bool {
    let days = |rule: &Recurrence, draft: &EventDraft| rule.days_for(draft.start_date());
    match (&a.recurrence, &b.recurrence) {
        (None, None) => true,
        (Some(x), Some(y)) => {
            (x.frequency, x.interval.max(1), x.week_of_month, x.count, x.until)
                == (y.frequency, y.interval.max(1), y.week_of_month, y.count, y.until)
                && days(x, a) == days(y, b)
        }
        _ => false,
    }
}

/// Whether every time in `series`, the vault's copies of a repeating event,
/// is still as the rule in `left` makes it: when it falls, and as long, with
/// the same words and people, as `first`. Deleting it takes them all, and it
/// is not kept.
fn series_as_left(left: &EventDraft, first: &Event, series: &[Event]) -> bool {
    let Some(rule) = &left.recurrence else { return true };
    let Ok(zone) = jiff::tz::TimeZone::get(&left.tz) else { return false };
    let on = |e: &Event| {
        if left.all_day {
            e.local_date.at(0, 0, 0, 0)
        } else {
            e.start.to_zoned(zone.clone()).datetime()
        }
    };
    // An hour is an hour, or nine to ten, across the clocks changing.
    let by_the_clock = |e: &Event| {
        let end = e.end.to_zoned(zone.clone()).datetime();
        on(e).until(end).map(|span| span.fieldwise()).ok()
    };
    let days = |e: &Event| (e.end_date - e.local_date).get_days();
    let as_long = |e: &Event| {
        if left.all_day {
            days(e) == days(first)
        } else {
            e.end.duration_since(e.start) == first.end.duration_since(first.start)
                || by_the_clock(e) == by_the_clock(first)
        }
    };
    let Some(last) = series.iter().map(|e| on(e).date()).max() else { return true };
    let seed = on(first);
    let times: HashSet<DateTime> =
        rule.occurrences(seed, last, MOST_TIMES).into_iter().chain([seed]).collect();
    series.iter().all(|e| {
        times.contains(&on(e))
            && e.all_day == first.all_day
            && as_long(e)
            && e.title == first.title
            && e.location == first.location
            && e.description == first.description
            && e.guests == first.guests
            && e.attendees == first.attendees
    })
}

/// Refuses an event that is not as `done` left it.
fn as_left(done: &EventChange, server: &EditableEvent) -> CommandResult<()> {
    let (left, now) = (&done.after, &server.draft);
    if !now.attendees.is_empty() {
        return Err(refuse(
            "somebody has been invited to this event since, and undoing it would write to them. \
             Change it in Calendar instead",
        ));
    }
    if !same_time(left, now) {
        return Err(refuse("this event has been moved since, so it was left where it is"));
    }
    let repeats_alike = match &done.before {
        // Made here, so taken away whole. A rule too odd to be read is one
        // that was not made here.
        None => same_rule(left, now) && !server.custom_recurrence,
        // One of its times goes back where it was, however often the others
        // come round.
        Some(_) => left.recurrence.is_some() || same_rule(left, now),
    };
    let same = left.title.trim() == now.title.trim()
        && left.location.trim() == now.location.trim()
        && same_words(&left.description, &now.description)
        && repeats_alike;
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
    if was.recurrence != done.after.recurrence {
        // Moving one of its days back would leave the rest repeating.
        return Err(refuse("this changed how the event repeats. Change it back in Calendar"));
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
    vault.event_written(done.calendar_id, &done.after)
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
    // Taking a whole series away goes by what the vault has of its other
    // times, so that has to be what the server has: if it cannot be read now,
    // this waits until it can.
    let whole = done.before.is_none() && done.scope == EventScope::Series;
    if whole {
        super::resync(svc, &vault, done.calendar_id).await?;
        event = look().await?;
    } else if event.is_none() {
        super::resync_after_write(svc, &vault, done.calendar_id).await;
        event = look().await?;
    }
    let event = event.ok_or_else(|| {
        refuse("this event has been moved or deleted since, so there is nothing to undo")
    })?;
    // Against what the server has now, not the vault's copy of it, which may
    // be from before the change.
    as_left(&done, &super::load_event(svc, &vault, &event).await?)?;
    if whole {
        let (vault, event, left) = (vault.clone(), event.clone(), done.after.clone());
        let untouched = blocking(move || {
            let key = |e: &Event| series_key_of(&e.uid, e.series.as_deref());
            let calendar_id = Some(event.calendar_id);
            let mut series = vault.events(&EventQuery { calendar_id, ..EventQuery::default() })?;
            series.retain(|e| key(e) == key(&event));
            Ok(series_as_left(&left, &event, &series))
        });
        if !untouched.await? {
            return Err(refuse(
                "one of the times this event repeats has been changed since, so it was left as \
                 it is",
            ));
        }
    }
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

    /// One made here and left as `left`.
    fn made(left: &EventDraft) -> EventChange {
        EventChange {
            calendar_id: CalendarId::new(),
            event_id: None,
            before: None,
            after: left.clone(),
            scope: if left.recurrence.is_some() {
                EventScope::Series
            } else {
                EventScope::Occurrence
            },
        }
    }

    /// What its server has of it now.
    fn read(now: &EventDraft) -> EditableEvent {
        EditableEvent {
            event_id: jatayu_core::EventId::new(),
            calendar_id: CalendarId::new(),
            draft: now.clone(),
            recurring: now.recurrence.is_some(),
            custom_recurrence: false,
            own: true,
            organizer: String::new(),
        }
    }

    fn unchanged(left: &EventDraft, now: &EventDraft) -> CommandResult<()> {
        as_left(&made(left), &read(now))
    }

    #[test]
    fn an_event_is_as_it_was_left_however_its_server_writes_it() {
        let left = draft("2026-12-28T09:00:00Z");
        assert!(unchanged(&left, &left).is_ok());
        let wire = EventDraft {
            description: "Bring the shoes.\r\nLocker 12\r\n".into(),
            tz: "Etc/UTC".into(),
            ..left.clone()
        };
        assert!(unchanged(&left, &wire).is_ok());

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
        assert!(unchanged(&day, &there).is_ok());

        // A server may write out the day a weekly event is on.
        let mut spelled = weekly();
        assert_eq!(spelled.frequency, Frequency::Weekly);
        spelled.weekdays = vec![jatayu_core::recurrence::Weekday::Monday];
        let repeats = EventDraft { recurrence: Some(weekly()), ..left.clone() };
        let mut back = EventDraft { recurrence: Some(spelled), ..left };
        assert!(unchanged(&repeats, &back).is_ok());

        // Another day of the week, or a last one, is somebody's doing.
        let rule = back.recurrence.as_mut().unwrap();
        rule.weekdays.push(jatayu_core::recurrence::Weekday::Wednesday);
        assert!(unchanged(&repeats, &back).unwrap_err().message.contains("changed since"));
        back.recurrence = Some(Recurrence { count: Some(5), ..weekly() });
        assert!(unchanged(&repeats, &back).unwrap_err().message.contains("changed since"));
        // So is a rule there is no reading here.
        let once = EventDraft { recurrence: None, ..back };
        let odd = EditableEvent { recurring: true, custom_recurrence: true, ..read(&once) };
        assert!(as_left(&made(&once), &odd).unwrap_err().message.contains("changed since"));
    }

    #[test]
    fn one_time_of_a_series_goes_back_to_another_day_of_the_week() {
        // A weekly event that does not spell out its day, moved from Monday to
        // Tuesday for one week.
        let was = EventDraft { recurrence: Some(weekly()), ..draft("2026-12-28T09:00:00Z") };
        let after = EventDraft { recurrence: Some(weekly()), ..draft("2026-12-29T09:00:00Z") };
        let done = EventChange { before: Some(was), scope: EventScope::Occurrence, ..made(&after) };
        assert!(can_put_back(&done).is_ok());
        assert!(as_left(&done, &read(&after)).is_ok());
        // However often the others come round by now.
        let sooner = Recurrence { count: Some(5), ..weekly() };
        let now = EventDraft { recurrence: Some(sooner), ..after };
        assert!(as_left(&done, &read(&now)).is_ok());
    }

    #[test]
    fn a_series_is_taken_away_only_while_every_time_is_as_it_was_made() {
        let left = EventDraft {
            recurrence: Some(weekly()),
            tz: "America/Los_Angeles".into(),
            // Nine in the morning, across the clocks going forward.
            ..draft("2027-03-01T17:00:00Z")
        };
        let calendar = jatayu_core::Calendar::subscribed("Work", "https://example.com/a.ics");
        let ics = "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nBEGIN:VEVENT\r\nUID:gym\r\nSUMMARY:Gym\r\n\
                   DTSTART;TZID=America/Los_Angeles:20270301T090000\r\n\
                   DTEND;TZID=America/Los_Angeles:20270301T100000\r\n\
                   RRULE:FREQ=WEEKLY\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n";
        let window = (jiff::civil::date(2027, 2, 1), jiff::civil::date(2027, 4, 30));
        let read = jatayu_core::ics::parse(ics);
        let (series, _) = jatayu_core::ics::events_for(&calendar, &read, window, "UTC");
        assert!(series.len() > 6, "{series:?}");
        let whole = |series: &[Event]| series_as_left(&left, &series[0], series);
        assert!(whole(&series));

        let changed = |change: &dyn Fn(&mut Event)| {
            let mut series = series.clone();
            change(&mut series[3]);
            series
        };
        assert!(!whole(&changed(&|e| e.start += jiff::SignedDuration::from_hours(24))));
        assert!(!whole(&changed(&|e| e.end += jiff::SignedDuration::from_hours(1))));
        assert!(!whole(&changed(&|e| e.all_day = true)));
        assert!(!whole(&changed(&|e| e.description = "Bring the new shoes".into())));
        assert!(!whole(&changed(&|e| e.attendees.push("Sam".into()))));
        // One they took out is no reason to keep the rest.
        assert!(whole(&[&series[..2], &series[4..]].concat()));
    }

    #[test]
    fn one_the_person_changed_since_is_left_alone() {
        let left = draft("2026-12-28T09:00:00Z");
        let said = |now: EventDraft| unchanged(&left, &now).unwrap_err().message;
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
        let mut done = made(&after);
        assert!(can_put_back(&done).is_ok());
        done.before = Some(after.clone());
        assert!(can_put_back(&done).unwrap_err().message.contains("every time"));
        done.scope = EventScope::Occurrence;
        assert!(can_put_back(&done).is_ok());
        // Made to repeat by the change: moving one back leaves the others.
        done.before = Some(EventDraft { recurrence: None, ..after.clone() });
        assert!(can_put_back(&done).unwrap_err().message.contains("how the event repeats"));
        let with = EventDraft { attendees: vec![Attendee::new("sam@example.com")], ..after };
        done.before = Some(with);
        assert!(can_put_back(&done).unwrap_err().message.contains("invited"));
    }
}
