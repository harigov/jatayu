//! What a brief is about, chosen from a real vault: what needs somebody and what can
//! wait, the kind of day, what is coming, whom to call, and what a tap changes.

use jatayu_assistant::brief::{Extras, digest};
use jatayu_core::brief::{
    Brief, BriefDigest, BriefEntry, BriefKind, BriefSpec, BriefTap, DayKind, EntryKind, HouseRules,
};
use jatayu_core::calendar::Calendar;
use jatayu_core::library::{CONTACT_SLUG, Item, LogEntry, LogEvent};
use jatayu_core::note::Note;
use jatayu_core::richtext::RichDoc;
use jatayu_core::routine::{Outcome, RoutineRun, Weekday};
use jatayu_core::task::{Task, TaskStatus};
use jatayu_core::{Vault, VaultConfig};
use jiff::civil::{Date, date};

struct Home {
    vault: Vault,
    _dir: tempfile::TempDir,
}

impl Home {
    fn new() -> Home {
        let dir = tempfile::tempdir().unwrap();
        let vault =
            jatayu_vault::create(dir.path(), VaultConfig { password: None, ..Default::default() })
                .unwrap();
        let mut settings = vault.agent_settings().unwrap();
        settings.timezone = Some("UTC".into());
        vault.save_agent_settings(&settings).unwrap();
        vault.seed_library().unwrap();
        Home { vault, _dir: dir }
    }

    fn brief(&self, kind: BriefKind, day: Date, hour: i8) -> BriefDigest {
        let now = day.at(hour, 0, 0, 0).in_tz("UTC").unwrap();
        digest(&self.vault, &BriefSpec::new(kind), &now, Extras::default()).unwrap()
    }

    fn task(&self, title: &str, due: Date) -> Task {
        let mut task = Task::new(title);
        task.due_date = Some(due);
        self.vault.save_task(&task).unwrap();
        task
    }

    fn done(&self, title: &str, day: Date) {
        let mut task = Task::new(title);
        task.status = TaskStatus::Done;
        task.completed_at = Some(day.at(12, 0, 0, 0).in_tz("UTC").unwrap().timestamp());
        self.vault.save_task(&task).unwrap();
    }

    fn person(&self, name: &str, facts: &[(&str, &str)], caught_up: Option<Date>) -> Item {
        let shelf =
            self.vault.kinds().unwrap().into_iter().find(|k| k.slug == CONTACT_SLUG).unwrap();
        let mut card = Item::new(shelf.id, name);
        for (key, value) in facts {
            card.facts.insert((*key).into(), (*value).into());
        }
        card.created_at = "2025-01-01T00:00:00Z".parse().unwrap();
        self.vault.save_item(&card).unwrap();
        if let Some(day) = caught_up {
            self.vault.save_log(&LogEntry::new(card.id, LogEvent::Contact, day, "UTC")).unwrap();
        }
        card
    }

    /// Events on a calendar they subscribe to: title, start and end, as iCalendar has them.
    fn feed(&self, name: &str, events: &[(&str, &str, &str)]) {
        let calendar = Calendar::subscribed(name, "webcal://example.com/feed.ics");
        self.vault.save_calendar(&calendar).unwrap();
        let mut feed = String::from("BEGIN:VCALENDAR\r\nVERSION:2.0\r\n");
        for (n, (title, start, end)) in events.iter().enumerate() {
            let day = if start.contains('T') { "" } else { ";VALUE=DATE" };
            feed.push_str(&format!(
                "BEGIN:VEVENT\r\nUID:{n}@example.com\r\nSUMMARY:{title}\r\n\
                 DTSTART{day}:{start}\r\nDTEND{day}:{end}\r\nEND:VEVENT\r\n"
            ));
        }
        feed.push_str("END:VCALENDAR\r\n");
        let window = (date(2026, 1, 1), date(2027, 12, 31));
        self.vault.sync_calendar_from_ics(calendar.id, &feed, window, "UTC").unwrap();
    }

    fn rules(&self, change: impl FnOnce(&mut HouseRules)) {
        let mut rules = self.vault.brief_book().unwrap().rules;
        change(&mut rules);
        self.vault.save_house_rules(rules).unwrap();
    }

    /// Keep `d` as a brief that was made, as a run does.
    fn made(&self, d: &BriefDigest) {
        let routine = self.vault.set_brief(d.kind, true).unwrap();
        let mut run = RoutineRun::new(&routine, None);
        run.started_at = d.made_at.unwrap();
        run.outcome = Outcome::Done;
        run.brief = Some(Box::new(Brief {
            kind: d.kind,
            day: d.day.unwrap(),
            headline: "It was made.".into(),
            parts: Vec::new(),
            spoken: String::new(),
            script: None,
            audio: None,
            digest: d.clone(),
        }));
        self.vault.save_run(&run).unwrap();
    }
}

fn titles(entries: &[BriefEntry]) -> Vec<&str> {
    entries.iter().map(|e| e.title.as_str()).collect()
}

fn says(entries: &[BriefEntry], what: &str) -> bool {
    entries.iter().any(|e| e.title.contains(what))
}

/// Friday 13 November 2026.
const FRIDAY: Date = date(2026, 11, 13);

#[test]
fn work_that_can_wait_has_no_place_on_a_weekend() {
    let home = Home::new();
    home.task("Send the client the quarterly report", date(2026, 11, 19));
    home.task("Pick up the birthday cake", date(2026, 11, 14));
    let d = home.brief(BriefKind::Evening, FRIDAY, 18);
    assert_eq!(d.day_kind, DayKind::Off);
    assert_eq!(d.off_until, Some(date(2026, 11, 15)));
    assert!(says(&d.needs, "birthday cake"), "{:?}", titles(&d.needs));
    assert!(!says(&d.needs, "quarterly report"), "{:?}", titles(&d.needs));
    // On the Thursday it is due it needs them.
    let d = home.brief(BriefKind::Morning, date(2026, 11, 19), 7);
    assert_eq!(d.day_kind, DayKind::Working);
    assert!(says(&d.needs, "quarterly report"), "{:?}", titles(&d.needs));
}

#[test]
fn days_off_are_the_ones_they_say_and_a_festival_they_keep_is_one() {
    let home = Home::new();
    home.rules(|r| r.days_off = vec![Weekday::Mon]);
    assert_eq!(home.brief(BriefKind::Morning, date(2026, 11, 14), 7).day_kind, DayKind::Working);
    assert_eq!(home.brief(BriefKind::Morning, date(2026, 11, 16), 7).day_kind, DayKind::Off);
    home.feed("Holidays in Sweden", &[("Lucia", "20261213", "20261214")]);
    let lucia = date(2026, 12, 13);
    assert_eq!(home.brief(BriefKind::Morning, lucia, 7).day_kind, DayKind::Working);
    home.rules(|r| r.festivals = vec!["Lucia".into()]);
    assert_eq!(home.brief(BriefKind::Morning, lucia, 7).day_kind, DayKind::Off);
}

#[test]
fn a_quiet_day_has_what_must_be_done_and_no_suggestions() {
    let home = Home::new();
    let today = date(2026, 11, 18);
    home.task("Take the insulin to school", today);
    home.task("Order printer paper", date(2026, 11, 20));
    home.person("Amma Raman", &[("relationship", "Mother"), ("birthday", "1956-12-01")], None);
    assert!(!home.brief(BriefKind::Morning, today, 7).worth.is_empty());
    home.vault.tap_brief(BriefTap::Quiet { day: today, on: true }, today).unwrap();
    let d = home.brief(BriefKind::Morning, today, 7);
    assert_eq!(d.day_kind, DayKind::Quiet);
    assert_eq!(titles(&d.needs), ["Take the insulin to school"]);
    assert!(d.worth.is_empty() && d.extras.is_empty());
}

#[test]
fn a_birthday_is_raised_in_time_twice_at_most_and_not_once_it_is_in_hand() {
    let home = Home::new();
    home.person("Amma Raman", &[("relationship", "Mother"), ("birthday", "1956-12-05")], None);
    let on = |day| home.brief(BriefKind::Morning, day, 7);
    let birthday = |d: &BriefDigest| {
        d.worth.iter().find(|e| e.kind == EntryKind::Occasion).map(|e| e.key.clone())
    };
    assert_eq!(birthday(&on(date(2026, 11, 4))), None, "a month before is too soon");
    let first = on(date(2026, 11, 18));
    let key = birthday(&first).expect("in time to post something");
    assert!(first.worth[0].title.contains("Amma Raman\u{2019}s birthday"));
    home.made(&first);
    assert_eq!(birthday(&on(date(2026, 11, 19))), None, "it was said yesterday");
    let again = on(date(2026, 11, 24));
    assert!(birthday(&again).is_some());
    home.made(&again);
    assert_eq!(birthday(&on(date(2026, 11, 30))), None, "twice is enough");
    assert!(birthday(&on(date(2026, 12, 4))).is_some(), "but the day before it is said");
    // Somebody who says it is in hand is believed, and may change their mind.
    let tap = |on| BriefTap::InHand { key: key.clone(), on };
    home.vault.tap_brief(tap(true), date(2026, 11, 24)).unwrap();
    assert_eq!(birthday(&on(date(2026, 12, 4))), None);
    home.vault.tap_brief(tap(false), date(2026, 11, 24)).unwrap();
    assert!(birthday(&on(date(2026, 12, 4))).is_some());
}

#[test]
fn what_is_done_on_their_own_list_is_not_asked_after() {
    let home = Home::new();
    home.person("Amma Raman", &[("relationship", "Mother"), ("birthday", "1956-12-05")], None);
    home.done("Order the birthday present for Amma", date(2026, 11, 10));
    let d = home.brief(BriefKind::Morning, date(2026, 11, 18), 7);
    assert!(!says(&d.worth, "birthday"), "{:?}", titles(&d.worth));
}

#[test]
fn somebody_to_call_comes_with_a_time_and_never_with_how_long_it_has_been() {
    let home = Home::new();
    let joanna = home.person("Joanna Reyes", &[("circle", "Close")], Some(date(2026, 9, 1)));
    home.person("Owen Price", &[], Some(date(2026, 1, 1)));
    let d = home.brief(BriefKind::Evening, FRIDAY, 18);
    let call = d.worth.iter().find(|e| e.kind == EntryKind::Person).expect("somebody to call");
    assert_eq!(call.who, "Joanna Reyes", "and not somebody who is on no list of theirs");
    assert!(call.facts.iter().any(|f| f.starts_with("When: Saturday")), "{:?}", call.facts);
    let said = call.facts.join(" ").to_lowercase();
    assert!(!said.contains("days") && !said.contains("september"), "{said}");

    let never = BriefTap::NotThem { item_id: joanna.id, on: true };
    home.vault.tap_brief(never, FRIDAY).unwrap();
    let d = home.brief(BriefKind::Evening, FRIDAY, 18);
    assert!(d.worth.iter().all(|e| e.kind != EntryKind::Person));
}

#[test]
fn an_evening_they_keep_is_not_offered() {
    let home = Home::new();
    home.person("Joanna Reyes", &[("circle", "Close")], Some(date(2026, 9, 1)));
    let tuesday = date(2026, 11, 17);
    let call = |d: &BriefDigest| d.worth.iter().any(|e| e.kind == EntryKind::Person);
    assert!(call(&home.brief(BriefKind::Morning, tuesday, 7)));
    home.rules(|r| r.evenings = vec![Weekday::Tue]);
    assert!(!call(&home.brief(BriefKind::Morning, tuesday, 7)));
}

#[test]
fn a_time_they_wrote_down_for_themselves_is_said_with_when_to_leave() {
    let home = Home::new();
    let mut note = Note::new("This week");
    note.body = RichDoc::from_plain_text("Wednesday: leave by 11:20 for the dentist.");
    note.updated_at = "2026-11-16T18:00:00Z".parse().unwrap();
    note.created_at = note.updated_at;
    home.vault.save_note(&note, None).unwrap();
    let d = home.brief(BriefKind::Morning, date(2026, 11, 18), 7);
    let must: Vec<&str> = d.shape.iter().filter(|s| s.must).map(|s| s.plain.as_str()).collect();
    assert!(must.iter().any(|p| p.starts_with("Leave by 11:20")), "{must:?} of {:?}", d.shape);
}

#[test]
fn the_same_matter_is_said_once() {
    let home = Home::new();
    let due = date(2026, 11, 17);
    home.task("Review the Joliet handheld quote from Hollis", due);
    home.task("Answer Hollis on the Joliet handheld quote", due);
    home.task("Renew the passport", due);
    let d = home.brief(BriefKind::Morning, due, 7);
    assert_eq!(d.needs.len(), 2, "{:?}", titles(&d.needs));
    assert_eq!(d.left_out, 0);
}
