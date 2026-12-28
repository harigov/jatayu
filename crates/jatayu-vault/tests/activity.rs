//! What a real vault keeps of what happened: written with the thing itself,
//! read back a page at a time, and let go of. See `jatayu_core::vault::activity`
//! and `docs/plans/activity.md`.

mod support;

use jatayu_core::activity::{
    Activity, ActivityKind, ActivityOutcome, ActivityQuery, HeldEvent, SecurityEvent,
};
use jatayu_core::agent::changes::{ChangeArea, ChangeDraft, RecordRef};
use jatayu_core::job::{Job, JobStatus};
use jatayu_core::notice::{Channel, Notice, NoticeDelivery, Urgency};
use jatayu_core::routine::{Outcome, Routine, RoutineRun, Trigger};
use jatayu_core::{RoutineRunId, Task, TaskId, Vault, VaultConfig};
use jiff::{SignedDuration, Timestamp};

fn all(v: &Vault) -> Vec<Activity> {
    v.activities(&ActivityQuery::default()).unwrap().rows
}

fn changed(v: &Vault, run: Option<RoutineRunId>, summary: &str) {
    let draft = ChangeDraft {
        tool: "create_task".into(),
        area: ChangeArea::Schedule,
        summary: summary.into(),
        why: String::new(),
        before: Vec::new(),
        created: vec![RecordRef::Task(TaskId::new())],
        event: None,
    };
    v.record_change(run, draft).unwrap();
}

fn a_run(v: &Vault) -> RoutineRun {
    let routine = Routine::new("Nightly review", "Look over the day", Trigger::Manual);
    let run = RoutineRun::new(&routine, None);
    v.save_run(&run).unwrap();
    run
}

#[test]
fn a_run_is_one_row_with_what_it_changed_once_it_is_over() {
    let dir = tempfile::tempdir().unwrap();
    let v = support::vault(dir.path());
    let mut run = a_run(&v);
    changed(&v, Some(run.id), "Moved “Draft the plan” to Thursday");
    changed(&v, Some(run.id), "Added “Call the bank”");
    assert_eq!(all(&v), [], "nothing until it is over");

    run.outcome = Outcome::Done;
    run.finished_at = Some(Timestamp::now());
    v.save_run(&run).unwrap();
    run.seen = true;
    v.save_run(&run).unwrap();
    let rows = all(&v);
    assert_eq!(rows.len(), 1, "saving it again is not another row");
    assert_eq!(rows[0].text, "Nightly review: 2 changes");
    let parts: Vec<_> = rows[0].parts.iter().map(|p| p.text.as_str()).collect();
    assert_eq!(parts, ["Moved “Draft the plan” to Thursday", "Added “Call the bank”"]);
    assert!(rows[0].parts.iter().all(|p| p.change.is_some() && p.record.is_some()));

    // One made outside a run is a row of its own.
    changed(&v, None, "Added “Water the plants”");
    assert_eq!(all(&v)[0].text, "Added “Water the plants”");
}

#[test]
fn a_notice_about_some_work_is_drawn_on_it_and_says_where_you_were_told() {
    let dir = tempfile::tempdir().unwrap();
    let v = support::vault(dir.path());
    let mut run = a_run(&v);
    let now = Timestamp::now();
    let mut notice = Notice::new("schedule", "Rescheduled for you", "Moved it", Urgency::Low, now);
    notice.run = Some(run.id);
    notice.deliveries.push(NoticeDelivery {
        channel: Channel::Push,
        at: now,
        ok: true,
        detail: String::new(),
    });
    v.record_activity(Activity::of_notice(&notice));
    let main = ActivityQuery { main: true, ..ActivityQuery::default() };
    let shown = || v.activities(&main).unwrap().rows;
    assert_eq!(shown().len(), 1, "drawn by itself while the work has no row");

    run.outcome = Outcome::Failed;
    run.reason = "The model did not answer".into();
    v.save_run(&run).unwrap();
    v.record_activity(Activity::of_notice(&notice));
    v.save_run(&run).unwrap();
    let rows = shown();
    assert_eq!(rows.len(), 1);
    assert_eq!((rows[0].kind, rows[0].outcome), (ActivityKind::Work, ActivityOutcome::Failed));
    assert_eq!(rows[0].detail, "The model did not answer");
    assert_eq!(rows[0].told.len(), 1, "kept when the run is saved again");
    assert_eq!(all(&v).len(), 2, "both are there for Notifications");
}

#[test]
fn it_is_read_a_page_at_a_time_by_app_words_and_failure() {
    let dir = tempfile::tempdir().unwrap();
    let v = support::vault(dir.path());
    let start = Timestamp::now();
    for n in 0..130 {
        let at = start + SignedDuration::from_secs(n);
        let mut row = Activity::new(ActivityKind::Work, at, format!("Thing {n}"));
        row.app = if n % 2 == 0 { "mail" } else { "notes" }.into();
        if n == 3 {
            row.outcome = ActivityOutcome::Failed;
        }
        v.record_activity(row);
    }
    let mut query = ActivityQuery { app: Some("mail".into()), ..ActivityQuery::default() };
    let first = v.activities(&query).unwrap();
    assert_eq!((first.rows.len(), first.rows[0].text.as_str()), (60, "Thing 128"));
    query.cursor = first.next;
    let second = v.activities(&query).unwrap();
    assert_eq!(second.rows.len(), 5);
    assert_eq!(second.next, None, "that is all of it");

    let failed = ActivityQuery { failed: true, ..ActivityQuery::default() };
    assert_eq!(v.activities(&failed).unwrap().rows[0].text, "Thing 3");
    let words = ActivityQuery { words: "THING 77".into(), ..ActivityQuery::default() };
    assert_eq!(v.activities(&words).unwrap().rows.len(), 1);
}

#[test]
fn it_is_kept_for_as_long_as_was_chosen_and_clearing_spares_security() {
    let dir = tempfile::tempdir().unwrap();
    let v = support::vault(dir.path());
    let now = Timestamp::now();
    let days = |n: i64| now - SignedDuration::from_hours(24 * n);
    v.record_activity(Activity::new(ActivityKind::Work, days(400), "Long ago"));
    v.record_activity(Activity::new(ActivityKind::Work, days(40), "Last month"));
    v.record_activity(SecurityEvent::Unlocked.row("hari-laptop", "", true, days(1)));
    assert_eq!(v.purge_old_activity(now).unwrap(), 0, "for good unless told otherwise");
    assert_eq!(v.keep_activity_for(Some(365), now).unwrap(), 1);
    assert!(v.keep_activity_for(Some(7), now).is_err());
    assert_eq!(v.activity_kept_for().unwrap(), Some(365));

    let mut job = Job::research("heat pumps", "", None);
    job.status = JobStatus::Done;
    v.save_job(&job).unwrap();
    assert_eq!(v.clear_activity(Timestamp::now()).unwrap(), 2);
    let left = all(&v);
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].text, "Unlocked with the password");
    assert!(!v.begin_activity(now).unwrap(), "what was cleared is not written down again");
    v.save_job(&job).unwrap();
    assert_eq!(all(&v).len(), 1, "nor when a job from before is saved again");
}

#[test]
fn the_first_time_it_writes_down_what_the_vault_already_knows() {
    let dir = tempfile::tempdir().unwrap();
    let v = support::vault(dir.path());
    v.save_task(&Task::new("Not something Jatayu did")).unwrap();
    let mut job = Job::research("heat pumps", "", None);
    job.status = JobStatus::Done;
    v.save_job(&job).unwrap();
    let mut log = v.notice_log().unwrap();
    let now = Timestamp::now();
    log.notices.push(Notice::new("sync", "Dexcom stopped", "Sign in again", Urgency::Normal, now));
    v.save_notice_log(&log).unwrap();

    assert!(v.begin_activity(now).unwrap());
    let mut texts: Vec<_> = all(&v).into_iter().map(|r| r.text).collect();
    texts.sort();
    assert_eq!(texts, ["Dexcom stopped", "Research: heat pumps"]);
    assert!(!v.begin_activity(now).unwrap(), "once");
}

#[test]
fn what_happens_while_it_is_locked_is_written_at_the_next_unlock() {
    let dir = tempfile::tempdir().unwrap();
    let config = VaultConfig { password: Some("a long password".into()), ..Default::default() };
    let v = jatayu_vault::create(dir.path(), config).unwrap();
    v.lock();
    let at = Timestamp::now();
    let event = |event| HeldEvent::new(event, "Web browser", false, at);
    v.hold_event(event(SecurityEvent::WrongPassword));
    v.hold_event(event(SecurityEvent::WrongPassword));
    v.record_activity(Activity::new(ActivityKind::Work, at, "Lost, and no harm done"));
    v.unlock(Some("a long password")).unwrap();
    v.take_held_events();
    v.take_held_events();
    let rows = all(&v);
    assert_eq!(rows.len(), 1);
    assert_eq!((rows[0].detail.as_str(), rows[0].failed()), ("2 times", true));
}
