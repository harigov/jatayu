//! Undoing an event the assistant made or moved on its own.
//!
//! What it changes in the vault, the vault undoes by itself
//! ([`jatayu_core::Vault::undo_change`]). An event is on its account's
//! server, so it is put back there first, the way every other change to one
//! is made, and the vault's copy follows from the sync.
//!
//! It is refused when the event is no longer as the change left it: one the
//! person moved again, or invited somebody to, is theirs now.

use crate::error::{CommandError, CommandResult, codes};
use crate::service::{Service, blocking};
use jatayu_core::agent::changes::{Before, Change, RecordRef};
use jatayu_core::calendar::{Event, EventScope};
use jatayu_core::id::EventId;
use std::sync::Arc;

/// What a change did to an event, read back from its record.
#[derive(Debug, PartialEq)]
enum Undoing<'a> {
    /// It made this one: take it off the calendar.
    Remove(EventId),
    /// It moved this one, which looked like this before: put it back.
    PutBack(EventId, &'a Event),
}

/// Read what to undo. A moved event may have a new id (iCloud's are known by
/// when they start), and then the change names both: `before` as it was,
/// `created` as it is now.
fn read(change: &Change) -> Option<Undoing<'_>> {
    let before = change.before.iter().find_map(|b| match b {
        Before::Event(e) => Some(&**e),
        _ => None,
    });
    let made = change.created.iter().find_map(|r| match r {
        RecordRef::Event(id) => Some(*id),
        _ => None,
    });
    match (before, made) {
        (Some(was), made) => Some(Undoing::PutBack(made.unwrap_or(was.id), was)),
        (None, Some(id)) => Some(Undoing::Remove(id)),
        (None, None) => None,
    }
}

/// The event as it is now, when it is still as the change left it; else why
/// it cannot be undone.
fn as_left<'a>(change: &Change, id: EventId, now: Option<&'a Event>) -> CommandResult<&'a Event> {
    let refuse = |why: &str| CommandError::new(codes::INVALID, why);
    let Some(event) = now else {
        return Err(refuse("this event has been moved or deleted since, so it was left alone"));
    };
    let left = change.after.iter().find(|s| s.record == RecordRef::Event(id));
    if left.and_then(|s| s.updated_at) != Some(event.start) {
        return Err(refuse("this event has been moved since, so it was left where it is"));
    }
    if !event.attendees.is_empty() || !event.guests.is_empty() {
        return Err(refuse(
            "somebody has been invited to this event since, and undoing it would write to them. \
             Change it in Calendar instead",
        ));
    }
    Ok(event)
}

/// Undo `change` on the calendar its event is on, then mark it undone.
pub(crate) async fn undo_event_change(svc: &Arc<Service>, change: Change) -> CommandResult<Change> {
    if change.undone_at.is_some() {
        return Err(CommandError::new(codes::INVALID, "this has already been undone"));
    }
    let undoing = read(&change)
        .ok_or_else(|| CommandError::new(codes::INVALID, "this change names no event"))?;
    let (Undoing::Remove(id) | Undoing::PutBack(id, _)) = undoing;
    let vault = svc.require()?;
    let now = {
        let vault = vault.clone();
        blocking(move || Ok(vault.event(id).ok())).await?
    };
    let event = as_left(&change, id, now.as_ref())?;
    match undoing {
        Undoing::Remove(_) => {
            super::restore::delete_event_keeping(svc, &vault, event, EventScope::Occurrence)
                .await?;
        }
        Undoing::PutBack(_, was) => {
            // Against what the server has now, so nothing else about it is
            // undone with its time.
            let mut draft = super::load_event(svc, &vault, event).await?.draft;
            if !draft.attendees.is_empty() {
                return Err(CommandError::new(
                    codes::INVALID,
                    "somebody has been invited to this event since. Change it in Calendar instead",
                ));
            }
            draft.start = was.start;
            draft.end = was.end;
            draft.all_day = was.all_day;
            if !was.tz.is_empty() {
                draft.tz = was.tz.clone();
            }
            super::update_event(svc, &vault, event, &draft, EventScope::Occurrence).await?;
        }
    }
    let id = change.id;
    svc.on_vault(move |vault| vault.mark_change_undone(id)).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use jatayu_core::agent::changes::{ChangeArea, Stamp};
    use jatayu_core::id::{CalendarId, ChangeId};

    fn event(uid: &str, start: &str) -> Event {
        let calendar_id = CalendarId::new();
        let start: jiff::Timestamp = start.parse().unwrap();
        let day = start.to_zoned(jiff::tz::TimeZone::UTC).date();
        Event {
            id: super::super::deterministic_event_id(calendar_id, uid),
            calendar_id,
            uid: uid.into(),
            title: "Gym".into(),
            description: String::new(),
            location: String::new(),
            start,
            end: start + jiff::SignedDuration::from_hours(1),
            local_date: day,
            end_date: day,
            tz: "UTC".into(),
            all_day: false,
            status: Default::default(),
            organizer: String::new(),
            attendees: Vec::new(),
            guests: Vec::new(),
            url: String::new(),
            busy: true,
            series: None,
            own: Some(true),
            alerts: None,
            updated_at: start,
        }
    }

    fn change(before: Vec<Before>, created: Vec<RecordRef>, left: &Event) -> Change {
        Change {
            id: ChangeId::new(),
            at: jiff::Timestamp::UNIX_EPOCH,
            run_id: None,
            tool: "update_event".into(),
            area: ChangeArea::Schedule,
            summary: "Moved it".into(),
            why: String::new(),
            before,
            created,
            after: vec![Stamp { record: RecordRef::Event(left.id), updated_at: Some(left.start) }],
            undone_at: None,
        }
    }

    #[test]
    fn a_made_event_is_removed_and_a_moved_one_is_put_back() {
        let made = event("a", "2026-12-28T09:00:00Z");
        let c = change(Vec::new(), vec![RecordRef::Event(made.id)], &made);
        assert_eq!(read(&c), Some(Undoing::Remove(made.id)));

        let c = change(vec![Before::Event(Box::new(made.clone()))], Vec::new(), &made);
        assert_eq!(read(&c), Some(Undoing::PutBack(made.id, &made)));

        // iCloud: a new id once it starts at another time.
        let moved = event("a#later", "2026-12-28T15:00:00Z");
        let c = change(
            vec![Before::Event(Box::new(made.clone()))],
            vec![RecordRef::Event(moved.id)],
            &moved,
        );
        assert_eq!(read(&c), Some(Undoing::PutBack(moved.id, &made)));
        assert!(as_left(&c, moved.id, Some(&moved)).is_ok());

        assert_eq!(read(&change(Vec::new(), Vec::new(), &made)), None);
    }

    #[test]
    fn one_the_person_changed_since_is_left_alone() {
        let made = event("a", "2026-12-28T09:00:00Z");
        let c = change(Vec::new(), vec![RecordRef::Event(made.id)], &made);
        assert!(as_left(&c, made.id, Some(&made)).is_ok());
        assert!(as_left(&c, made.id, None).is_err());

        let mut moved = made.clone();
        moved.start = "2026-12-29T09:00:00Z".parse().unwrap();
        let said = as_left(&c, made.id, Some(&moved)).unwrap_err().message;
        assert!(said.contains("moved since"), "{said}");

        let mut invited = made.clone();
        invited.attendees.push("sam@example.com".into());
        let said = as_left(&c, made.id, Some(&invited)).unwrap_err().message;
        assert!(said.contains("invited"), "{said}");
    }
}
