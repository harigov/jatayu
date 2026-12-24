//! What a day or a week holds and held, counted from a real vault at a fixed
//! moment: see `jatayu_assistant::period_numbers`.

mod support;

use jatayu_assistant::period_numbers::numbers_at;
use jatayu_core::Vault;
use jatayu_core::calendar::Calendar;
use jatayu_core::plan::Attention;
use jatayu_core::purpose::{Area, Goal, Purpose};
use jatayu_core::task::{BlockSubject, Session, Task, TaskStatus, TimeBlock};
use jiff::Timestamp;
use jiff::civil::{Date, date};
use serde_json::Value;
use support::vault;

/// A Monday.
const MONDAY: Date = date(2026, 11, 23);

fn at(text: &str) -> Timestamp {
    text.parse().unwrap()
}

/// A calendar holding these `(title, start, end)` events, in iCalendar's UTC
/// form.
fn meetings(v: &Vault, events: &[(&str, &str, &str)]) {
    let calendar = Calendar::subscribed("Work", "webcal://example.com/work.ics");
    v.save_calendar(&calendar).unwrap();
    let mut feed = String::from("BEGIN:VCALENDAR\r\nVERSION:2.0\r\n");
    for (title, start, end) in events {
        feed.push_str(&format!(
            "BEGIN:VEVENT\r\nUID:{title}@example.com\r\nSUMMARY:{title}\r\n\
             DTSTART:{start}\r\nDTEND:{end}\r\nEND:VEVENT\r\n"
        ));
    }
    feed.push_str("END:VCALENDAR\r\n");
    let window = (date(2026, 1, 1), date(2026, 12, 31));
    v.sync_calendar_from_ics(calendar.id, &feed, window, "UTC").unwrap();
}

fn todo(v: &Vault, title: &str, due: Date) -> Task {
    let mut task = Task::new(title);
    task.due_date = Some(due);
    v.save_task(&task).unwrap();
    task
}

fn finish(v: &Vault, mut task: Task, when: &str) {
    task.status = TaskStatus::Done;
    task.completed_at = Some(at(when));
    v.save_task(&task).unwrap();
}

fn run(v: &Vault, from: Date, to: Date, now: &str) -> Value {
    numbers_at(v, from, to, "UTC", at(now), &|_| true).unwrap()
}

#[test]
fn overlapping_events_are_counted_once() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    meetings(
        &v,
        &[
            ("Planning", "20261123T100000Z", "20261123T110000Z"),
            ("Review", "20261123T103000Z", "20261123T113000Z"),
        ],
    );
    let out = run(&v, MONDAY, MONDAY, "2026-11-20T09:00:00Z");
    let day = &out["ahead"]["days"][0];
    assert_eq!(day["busy_hours"], 1.5, "{out}");
    assert_eq!(day["free_hours"], 10.5, "{out}");
}

#[test]
fn a_meeting_and_a_block_leave_the_rest_of_the_day_free() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    meetings(&v, &[("Planning", "20261123T100000Z", "20261123T110000Z")]);
    let block = TimeBlock::new(BlockSubject::Adhoc, at("2026-11-23T14:00:00Z"), 60, "UTC");
    v.save_block(&block).unwrap();

    let out = run(&v, MONDAY, MONDAY, "2026-11-20T09:00:00Z");
    let day = &out["ahead"]["days"][0];
    assert_eq!(day["busy_hours"], 1.0, "{out}");
    assert_eq!(day["set_aside_hours"], 1.0, "{out}");
    assert_eq!(day["free_hours"], 10.0, "{out}");
    assert_eq!(day["longest_free_hours"], 5.0, "{out}");
    assert_eq!(out["ahead"]["free_hours"], 10.0, "{out}");
}

#[test]
fn todays_free_time_starts_now() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    meetings(&v, &[("Planning", "20261123T150000Z", "20261123T160000Z")]);

    let out = run(&v, MONDAY, MONDAY, "2026-11-23T13:00:00Z");
    let day = &out["ahead"]["days"][0];
    assert_eq!(day["free_hours"], 6.0, "{out}");
    assert_eq!(day["longest_free_hours"], 4.0, "{out}");
}

#[test]
fn a_past_week_says_what_was_finished_what_slipped_and_what_was_put_off() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let done = todo(&v, "Send the report", date(2026, 11, 18));
    finish(&v, done, "2026-11-18T15:00:00Z");
    todo(&v, "File expenses", date(2026, 11, 19));
    let mut moved = todo(&v, "Book the flights", date(2026, 11, 17));
    moved.due_date = Some(date(2026, 11, 30));
    v.save_task(&moved).unwrap();

    let out = run(&v, date(2026, 11, 16), date(2026, 11, 22), "2026-11-24T09:00:00Z");
    assert!(out.get("ahead").is_none(), "{out}");
    let past = &out["so_far"];
    assert_eq!(past["finished"]["count"], 1, "{out}");
    assert_eq!(past["finished"]["items"][0]["title"], "Send the report");
    assert_eq!(past["slipped"]["count"], 1, "{out}");
    assert_eq!(past["slipped"]["items"][0]["title"], "File expenses");
    assert_eq!(past["put_off_in_window"]["items"][0]["title"], "Book the flights");
    assert_eq!(past["put_off_in_window"]["items"][0]["times"], 1);
}

#[test]
fn a_week_half_gone_has_both_halves() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    todo(&v, "Already late", date(2026, 11, 24));
    todo(&v, "Still to come", date(2026, 11, 27));

    let out = run(&v, MONDAY, date(2026, 11, 29), "2026-11-26T12:00:00Z");
    assert_eq!(out["so_far"]["to"], "2026-11-26", "{out}");
    assert_eq!(out["so_far"]["slipped"]["items"][0]["title"], "Already late");
    assert_eq!(out["ahead"]["from"], "2026-11-26", "{out}");
    assert_eq!(out["ahead"]["days"].as_array().unwrap().len(), 4);
    assert_eq!(out["ahead"]["due"]["items"][0]["title"], "Still to come");
    assert_eq!(out["ahead"]["overdue"]["items"][0]["title"], "Already late");
}

#[test]
fn a_week_not_yet_begun_has_nothing_behind_it() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let out = run(&v, date(2026, 11, 30), date(2026, 12, 6), "2026-11-24T09:00:00Z");
    assert!(out.get("so_far").is_none(), "{out}");
    assert_eq!(out["ahead"]["from"], "2026-11-30");
}

#[test]
fn an_evening_west_of_utc_counts_on_the_day_it_was_there() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let task = todo(&v, "Water the plants", MONDAY);
    // Nine in the evening on Monday in Los Angeles, already Tuesday in UTC.
    finish(&v, task, "2026-11-24T05:00:00Z");

    let now = at("2026-11-26T18:00:00Z");
    let on = |day| numbers_at(&v, day, day, "America/Los_Angeles", now, &|_| true).unwrap();
    assert_eq!(on(MONDAY)["so_far"]["finished"]["count"], 1);
    assert!(on(date(2026, 11, 24))["so_far"].get("finished").is_none());
}

#[test]
fn an_empty_vault_answers() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let out = run(&v, MONDAY, date(2026, 11, 29), "2026-11-23T06:00:00Z");
    assert!(out.get("missing").is_none(), "{out}");
    assert_eq!(out["ahead"]["days"].as_array().unwrap().len(), 7);
    assert_eq!(out["ahead"]["free_hours"], 84.0, "{out}");
    assert!(out["ahead"].get("due").is_none(), "{out}");
}

#[test]
fn what_is_done_or_past_is_not_ahead_of_a_goal() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let area = Area::new("Health");
    v.save_area(&area).unwrap();
    let mut goal = Goal::new(area.id, "Run a 10k");
    goal.attention = Attention::Push;
    v.save_goal(&goal).unwrap();
    // Two hours this morning, a session already finished, and one to come.
    let mut block = TimeBlock::new(BlockSubject::Adhoc, at("2026-11-26T08:00:00Z"), 120, "UTC");
    block.purpose = Some(Purpose::Goal { id: goal.id });
    v.save_block(&block).unwrap();
    for (title, day, done) in [("Tempo run", 28, true), ("Long run", 29, false)] {
        let mut session = Task::new(title);
        session.session = Some(Session::new(goal.id));
        session.due_date = Some(date(2026, 11, day));
        session.estimate_minutes = Some(30);
        if done {
            finish(&v, session, "2026-11-25T18:00:00Z");
        } else {
            v.save_task(&session).unwrap();
        }
    }

    let out = run(&v, MONDAY, date(2026, 11, 29), "2026-11-26T18:00:00Z");
    let row = &out["ahead"]["goals"]["items"][0];
    assert_eq!(row["title"], "Run a 10k", "{out}");
    assert_eq!(row["sessions_planned"], 1, "{out}");
    assert_eq!(row["set_aside_hours"], 0.5, "{out}");
}

#[test]
fn a_year_looked_back_on_says_that_its_meetings_were_not_counted() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let out = run(&v, date(2026, 1, 1), date(2026, 12, 31), "2026-11-24T09:00:00Z");
    assert!(out["so_far"].get("busy_hours").is_none(), "{out}");
    assert!(out["so_far"]["note"].as_str().unwrap().contains("not counted"), "{out}");
}
