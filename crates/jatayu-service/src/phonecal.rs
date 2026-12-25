//! The calendars a phone already has, sent here by the Jatayu app on it.
//!
//! An iPhone knows its owner's calendars -- iCloud, Google, work -- long
//! before Jatayu is installed, so asking for them again as an address and a
//! password is asking for what the phone could hand over. The app reads them
//! through the phone's own calendar store, with the person's permission, and
//! sends them with the two commands here: which calendars were chosen
//! ([`choose`]), and what is on one of them ([`record`]).
//!
//! The phone decides when: it reads its store on every sync, and sends a
//! calendar only when something on it changed. Nothing here can refetch one
//! (`CalendarOrigin::is_syncable`), and nothing here changes one: they are
//! read-only, as a subscribed feed is.
//!
//! Both work the same for a phone that keeps this vault itself and one paired
//! with the computer that does. [`phone_of`] is what tells one phone's
//! calendars from another's, and what keeps a caller that is not a phone out.

use crate::accountcal::deterministic_event_id;
use crate::ctx::{Caller, Ctx};
use crate::error::{CommandError, CommandResult, codes};
use crate::service::{Service, blocking};
use jatayu_core::CalendarId;
use jatayu_core::calendar::{
    AlarmTrigger, Attendee, Calendar, CalendarOrigin, CalendarProvider, Event, EventStatus,
    SyncReport, alarm_minutes, tidy_alerts,
};
use jatayu_core::mail::AttendeeResponse;
use jiff::Timestamp;
use jiff::civil::Date;
use jiff::tz::TimeZone;
use serde::Deserialize;
use std::collections::HashSet;
use std::sync::Arc;

/// What a phone that keeps this vault itself is called, in place of the
/// device id a pairing would have given it. One word for any phone: a vault
/// restored onto a new phone finds what its old phone sent, and carries on
/// from there.
pub const THIS_PHONE: &str = "this-phone";

/// The most calendars one phone can send, and events on one of them. Far
/// past any person's; what is refused is a phone gone wrong.
const MAX_CALENDARS: usize = 100;
const MAX_EVENTS: usize = 20_000;
/// The longest any one text of an event is kept, in characters.
const MAX_TEXT: usize = 8_000;

/// Which phone is calling, as what it sends is filed under: the device id it
/// was paired with, or [`THIS_PHONE`] for the window of a phone that keeps
/// this vault itself. None for anything that is not a phone: a computer's own
/// window, the socket, the assistant, an MCP client.
///
/// A computer paired as a remote reaches here as a paired device too; the
/// service cannot tell it from a phone, and what it sent would be filed under
/// its own id alone, so nothing is opened by letting it in.
pub(crate) fn phone_of(ctx: &Ctx) -> Option<String> {
    match &ctx.caller {
        Caller::Device(id) | Caller::Desktop(id)
            if !jatayu_assistant::tools::is_mcp_device_id(id) =>
        {
            Some(id.clone())
        }
        Caller::Local | Caller::Window(_) if crate::host::capabilities().is_phone() => {
            Some(THIS_PHONE.to_string())
        }
        _ => None,
    }
}

/// One of the phone's calendars, as it is offered to the person choosing.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PhoneCalendar {
    /// What the phone calls it, for as long as it is chosen.
    pub remote_id: String,
    pub name: String,
    /// `#rrggbb`, the color it has on the phone.
    #[serde(default)]
    pub color: String,
    /// Where the phone has it from: "iCloud", an address, "On My iPhone".
    #[serde(default)]
    pub account: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChoosePhoneCalendars {
    /// Every calendar this phone is to send from now on.
    pub calendars: Vec<PhoneCalendar>,
}

/// One occurrence on a phone's calendar: the phone's own store has already
/// worked out the repeats.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PhoneEvent {
    /// The same for every occurrence of a repeating event.
    pub uid: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub location: String,
    #[serde(default)]
    pub url: String,
    pub start: Timestamp,
    pub end: Timestamp,
    /// The zone it is quoted in; the phone's own when the event names none.
    #[serde(default)]
    pub tz: String,
    /// The first and last day of an all-day event, which is a date rather
    /// than a moment. None for one with a time.
    #[serde(default)]
    pub all_day: Option<(Date, Date)>,
    #[serde(default)]
    pub status: EventStatus,
    #[serde(default)]
    pub busy: bool,
    #[serde(default)]
    pub organizer: String,
    #[serde(default)]
    pub guests: Vec<PhoneGuest>,
    /// Each alert, in seconds from the start: negative is before.
    #[serde(default)]
    pub alerts: Vec<i64>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PhoneGuest {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub email: String,
    #[serde(default)]
    pub response: Option<AttendeeResponse>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordPhoneEvents {
    pub remote_id: String,
    pub events: Vec<PhoneEvent>,
}

fn not_a_phone() -> CommandError {
    CommandError::new(codes::FORBIDDEN, "only the phone app sends a phone’s own calendars")
}

/// The calendar another device sent as `remote`. What a phone calls a
/// calendar is unique to it, so this is the same phone, paired again: a new
/// pairing is a new device id here, and without this its calendars would all
/// be here twice.
fn find_moved<'a>(held: &'a [Calendar], remote: &str) -> Option<&'a Calendar> {
    held.iter().find(
        |c| matches!(&c.origin, CalendarOrigin::Device { remote_id, .. } if remote_id == remote),
    )
}

/// The calendar of `device` that it calls `remote`, among `held`.
fn find<'a>(held: &'a [Calendar], device: &str, remote: &str) -> Option<&'a Calendar> {
    held.iter().find(|c| {
        matches!(&c.origin, CalendarOrigin::Device { device: d, remote_id, .. }
            if d == device && remote_id == remote)
    })
}

/// Which of its calendars this phone sends: the ones named, and no others.
/// A new one is made, empty until the phone sends what is on it; one it sent
/// before and no longer names is taken away with its events, as unticking a
/// calendar says; one that stays keeps the name and color it was given here.
/// Answers this phone's calendars, in the order named.
pub(crate) async fn choose(
    svc: Arc<Service>,
    ctx: Ctx,
    args: ChoosePhoneCalendars,
) -> CommandResult<Vec<Calendar>> {
    let device = phone_of(&ctx).ok_or_else(not_a_phone)?;
    if args.calendars.len() > MAX_CALENDARS {
        return Err(CommandError::new(
            codes::INVALID,
            format!("a phone can send at most {MAX_CALENDARS} calendars"),
        ));
    }
    let vault = svc.require_unlocked()?;
    blocking(move || {
        let held = vault.calendars()?;
        let mut chosen: Vec<Calendar> = Vec::new();
        for wanted in &args.calendars {
            let remote = wanted.remote_id.trim();
            if remote.is_empty() || find(&chosen, &device, remote).is_some() {
                continue;
            }
            if let Some(kept) = find(&held, &device, remote) {
                chosen.push(kept.clone());
                continue;
            }
            if let Some(moved) = find_moved(&held, remote) {
                let mut moved = moved.clone();
                if let CalendarOrigin::Device { device: from, .. } = &mut moved.origin {
                    from.clone_from(&device);
                }
                vault.save_calendar(&moved)?;
                chosen.push(moved);
                continue;
            }
            let name = some_text(&wanted.name).unwrap_or_else(|| "Calendar".to_string());
            let account = clip(wanted.account.trim());
            let mut calendar =
                Calendar::on_device(name, provider(&account), &device, remote, account);
            if is_color(&wanted.color) {
                calendar.color = wanted.color.to_ascii_lowercase();
            }
            vault.save_calendar(&calendar)?;
            chosen.push(calendar);
        }
        for calendar in &held {
            let mine = matches!(&calendar.origin, CalendarOrigin::Device { device: d, .. } if *d == device);
            if mine && !chosen.iter().any(|c| c.id == calendar.id) {
                vault.delete_calendar(calendar.id)?;
            }
        }
        Ok(chosen)
    })
    .await
}

/// What is on one of this phone's calendars now, in place of what was. Only
/// into a calendar this phone chose; `not_found` when it is not here any
/// more -- removed on another device -- which tells the phone to stop
/// sending it.
pub(crate) async fn record(
    svc: Arc<Service>,
    ctx: Ctx,
    args: RecordPhoneEvents,
) -> CommandResult<SyncReport> {
    let device = phone_of(&ctx).ok_or_else(not_a_phone)?;
    if args.events.len() > MAX_EVENTS {
        return Err(CommandError::new(
            codes::TOO_LARGE,
            format!("at most {MAX_EVENTS} events on one calendar"),
        ));
    }
    let vault = svc.require_unlocked()?;
    blocking(move || {
        let held = vault.calendars()?;
        let calendar = find(&held, &device, args.remote_id.trim()).ok_or_else(|| {
            CommandError::new(codes::NOT_FOUND, "that calendar isn’t in Jatayu any more")
        })?;
        let own_zone = vault.zone_name();
        let mut seen = HashSet::new();
        let events: Vec<Event> = args
            .events
            .iter()
            .filter_map(|e| event(calendar.id, e, &own_zone))
            // Two rows cannot share an id: the same event twice, as a store
            // mid-sync can say, is one.
            .filter(|e| seen.insert(e.id))
            .collect();
        Ok(vault.sync_device_calendar(calendar.id, &events)?)
    })
    .await
}

/// One of the phone's events as it is kept. None for one that says nothing
/// usable: no uid, or an end before its start.
fn event(calendar: CalendarId, from: &PhoneEvent, own_zone: &str) -> Option<Event> {
    let base = from.uid.trim();
    if base.is_empty() || from.end < from.start {
        return None;
    }
    let (tz, zone) = zone_of(&from.tz, own_zone);
    let (start, end, first, last) = match from.all_day {
        // A date has no zone of its own, so its midnights are read in the one
        // it is filed under -- not taken from the phone's moments, which are
        // midnight wherever the phone was.
        Some((first, last)) => {
            let last = last.max(first);
            let midnight = |day: Date| day.to_zoned(zone.clone()).ok().map(|z| z.timestamp());
            (midnight(first)?, midnight(last.tomorrow().ok()?)?, first, last)
        }
        None => {
            let day = |at: Timestamp| at.to_zoned(zone.clone()).date();
            (from.start, from.end, day(from.start), day(from.end))
        }
    };
    let all_day = from.all_day.is_some();
    // The occurrence's own start makes the key, as it does for a feed: every
    // Monday of a weekly meeting shares the phone's uid.
    let uid = format!("{base}@{}", start.to_zoned(zone).datetime());
    let guests: Vec<Attendee> = from
        .guests
        .iter()
        .filter_map(|g| {
            let (name, email) = (clip(g.name.trim()), clip(g.email.trim()));
            (!name.is_empty() || !email.is_empty()).then_some(Attendee {
                email,
                name,
                response: g.response,
            })
        })
        .collect();
    let alerts = from.alerts.iter().filter_map(|seconds| {
        let trigger = AlarmTrigger::Relative { seconds: *seconds, from_end: false };
        alarm_minutes(true, trigger, start, end, all_day, false)
    });
    Some(Event {
        id: deterministic_event_id(calendar, &uid),
        calendar_id: calendar,
        uid,
        title: some_text(&from.title).unwrap_or_else(|| "(no title)".to_string()),
        description: clip(from.notes.trim()),
        location: clip(from.location.trim()),
        start,
        end,
        local_date: first,
        end_date: last,
        tz,
        all_day,
        status: from.status,
        organizer: clip(from.organizer.trim()),
        attendees: guests
            .iter()
            .map(|g| if g.name.is_empty() { g.email.clone() } else { g.name.clone() })
            .collect(),
        // By address, as every other calendar's guests are; somebody the
        // phone knows only by name is in `attendees`.
        guests: guests.into_iter().filter(|g| !g.email.is_empty()).collect(),
        url: clip(from.url.trim()),
        busy: from.busy,
        series: None,
        own: None,
        alerts: Some(tidy_alerts(alerts)),
        updated_at: Timestamp::now(),
    })
}

/// The zone named, or the vault's own when it is not one this machine knows.
fn zone_of(named: &str, own: &str) -> (String, TimeZone) {
    for name in [named.trim(), own] {
        if !name.is_empty()
            && let Ok(zone) = TimeZone::get(name)
        {
            return (name.to_string(), zone);
        }
    }
    ("UTC".to_string(), TimeZone::UTC)
}

/// Whose calendar it is shown as, from where the phone has it.
fn provider(account: &str) -> CalendarProvider {
    let account = account.to_ascii_lowercase();
    if account.contains("icloud") || account.contains("iphone") || account.contains("ipad") {
        CalendarProvider::Apple
    } else if account.contains("gmail") || account.contains("google") {
        CalendarProvider::Google
    } else if ["outlook", "exchange", "hotmail", "office", "microsoft"]
        .iter()
        .any(|word| account.contains(word))
    {
        CalendarProvider::Outlook
    } else {
        CalendarProvider::Other
    }
}

fn is_color(text: &str) -> bool {
    text.len() == 7 && text.starts_with('#') && text.chars().skip(1).all(|c| c.is_ascii_hexdigit())
}

fn clip(text: &str) -> String {
    text.chars().take(MAX_TEXT).collect()
}

fn some_text(text: &str) -> Option<String> {
    let text = text.trim();
    (!text.is_empty()).then(|| clip(text))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn read(value: serde_json::Value) -> PhoneEvent {
        serde_json::from_value(value).unwrap()
    }

    #[test]
    fn a_meeting_keeps_its_time_its_people_and_its_alerts() {
        let calendar = CalendarId::new();
        let from = read(json!({
            "uid": "A1",
            "title": " Planning ",
            "location": "Room 4",
            "start": "2026-12-28T17:00:00Z",
            "end": "2026-12-28T18:00:00Z",
            "tz": "America/Los_Angeles",
            "status": "tentative",
            "busy": true,
            "organizer": "Petra",
            "guests": [
                { "name": "Sam", "email": "sam@example.com", "response": "accepted" },
                { "name": "Lena" },
                {},
            ],
            "alerts": [-600, -3600, 300],
        }));
        let kept = event(calendar, &from, "UTC").unwrap();
        assert_eq!(kept.title, "Planning");
        assert_eq!(kept.uid, "A1@2026-12-28T09:00:00");
        assert_eq!((kept.local_date, kept.end_date), (kept.local_date, kept.local_date));
        assert_eq!(kept.local_date.to_string(), "2026-12-28");
        assert_eq!(kept.status, EventStatus::Tentative);
        assert_eq!(kept.attendees, ["Sam", "Lena"]);
        assert_eq!(kept.guests.len(), 1, "guests are by address");
        assert_eq!(kept.alerts, Some(vec![60, 10]), "one after it began is no reminder");
        assert_eq!(event(calendar, &from, "UTC").unwrap().id, kept.id, "the same row next time");
    }

    #[test]
    fn a_day_is_the_same_day_wherever_the_phone_was() {
        let from = read(json!({
            "uid": "H",
            "title": "Holiday",
            // Midnight in Tokyo, where the phone was.
            "start": "2026-12-30T15:00:00Z",
            "end": "2027-01-01T14:59:59Z",
            "tz": "",
            "allDay": ["2026-12-31", "2027-01-01"],
            "alerts": [32400],
        }));
        let kept = event(CalendarId::new(), &from, "America/New_York").unwrap();
        assert!(kept.all_day);
        assert_eq!(kept.local_date.to_string(), "2026-12-31");
        assert_eq!(kept.end_date.to_string(), "2027-01-01");
        assert_eq!(kept.start.to_string(), "2026-12-31T05:00:00Z");
        assert_eq!(kept.end.to_string(), "2027-01-02T05:00:00Z", "the end is exclusive");
        assert_eq!(kept.alerts, Some(vec![-540]), "on the day at nine");
    }

    #[test]
    fn what_says_nothing_usable_is_left_out() {
        let calendar = CalendarId::new();
        let backwards = read(json!({
            "uid": "B", "start": "2026-12-28T18:00:00Z", "end": "2026-12-28T17:00:00Z",
        }));
        assert!(event(calendar, &backwards, "UTC").is_none());
        let nameless = read(json!({
            "uid": " ", "start": "2026-12-28T17:00:00Z", "end": "2026-12-28T17:00:00Z",
        }));
        assert!(event(calendar, &nameless, "UTC").is_none());
        let bare = read(json!({
            "uid": "C", "start": "2026-12-28T17:00:00Z", "end": "2026-12-28T17:00:00Z",
            "tz": "Nowhere/AtAll",
        }));
        let kept = event(calendar, &bare, "Europe/Paris").unwrap();
        assert_eq!((kept.title.as_str(), kept.tz.as_str()), ("(no title)", "Europe/Paris"));
        assert_eq!(kept.alerts, Some(Vec::new()), "the phone said it has none");
    }

    #[test]
    fn a_calendar_is_shown_as_whose_it_is() {
        assert_eq!(provider("iCloud"), CalendarProvider::Apple);
        assert_eq!(provider("On My iPhone"), CalendarProvider::Apple);
        assert_eq!(provider("sam@gmail.com"), CalendarProvider::Google);
        assert_eq!(provider("Exchange"), CalendarProvider::Outlook);
        assert_eq!(provider("Fastmail"), CalendarProvider::Other);
        assert!(is_color("#1BADF8") && !is_color("#fff") && !is_color("red"));
    }
}
