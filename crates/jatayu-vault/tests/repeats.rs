//! Repeating to-dos: the next occurrence materialised when one is done, by
//! the calendar or from when it was last done.

mod support;

use jatayu_core::recurrence::{Frequency, Recurrence, Weekday};
use jatayu_core::task::{Repeat, RepeatEvery, TaskOrigin};
use jatayu_core::{Assignee, Completable, Priority, Project, Task, TaskStatus, Vault};
use jiff::Timestamp;
use jiff::civil::{Date, date, time};
use support::vault;

/// Nine in the morning on `day`, in the vault's own zone, so the
/// completion's local day is the one the test names.
fn on_day(v: &Vault, day: Date) -> Timestamp {
    v.zone().to_timestamp(day.at(9, 0, 0, 0)).unwrap()
}

fn daily_until(until: Date) -> Repeat {
    Repeat {
        every: RepeatEvery::Calendar {
            rule: Recurrence { until: Some(until), ..Recurrence::every(Frequency::Daily) },
        },
        time: None,
    }
}

#[test]
fn a_calendar_repeat_writes_the_next_occurrence_and_drops_the_repeat() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let project = Project::new("Home");
    v.save_project(&project).unwrap();

    let mut task = Task::new("Put the bins out").in_project(project.id);
    task.notes = "Green one this week".into();
    task.tags = vec!["home".into()];
    task.priority = Priority::High;
    task.estimate_minutes = Some(10);
    task.assignee = Assignee::Owner;
    task.due_date = Some(date(2026, 10, 5));
    task.remind_at = Some(on_day(&v, date(2026, 10, 5)));
    task.repeat = Some(Repeat {
        every: RepeatEvery::Calendar {
            rule: Recurrence {
                weekdays: vec![Weekday::Monday, Weekday::Wednesday],
                ..Recurrence::every(Frequency::Weekly)
            },
        },
        time: Some(time(8, 30, 0, 0)),
    });
    v.save_task(&task).unwrap();

    let mut done = v.task(task.id).unwrap();
    done.set_status(TaskStatus::Done);
    // Completed on the Wednesday; the next Monday and Wednesday after that
    // is Monday the 12th.
    done.completed_at = Some(on_day(&v, date(2026, 10, 7)));
    v.save_task(&done).unwrap();

    let stored = v.task(task.id).unwrap();
    assert_eq!(stored.status, TaskStatus::Done);
    assert!(stored.repeat.is_none(), "the finished task drops its repeat");
    assert_eq!((stored.deferrals, stored.deferred_from.len()), (0, 0));

    let all = v.tasks(&Default::default()).unwrap();
    assert_eq!(all.len(), 2, "exactly one next occurrence is written");
    let next = all.into_iter().find(|t| t.id != task.id).unwrap();
    assert_eq!(next.status, TaskStatus::Todo);
    assert_eq!(next.origin, TaskOrigin::Repeat);
    assert_eq!(next.due_date, Some(date(2026, 10, 12)));
    assert_eq!(next.due_time, Some(time(8, 30, 0, 0)));
    assert_eq!(next.title, task.title);
    assert_eq!(next.notes, task.notes);
    assert_eq!(next.project_id, Some(project.id));
    assert_eq!(next.tags, task.tags);
    assert_eq!(next.priority, task.priority);
    assert_eq!(next.estimate_minutes, task.estimate_minutes);
    assert_eq!(next.assignee, task.assignee);
    assert_eq!(next.repeat, task.repeat);
    assert!(next.session.is_none());
    assert!(next.pins.is_empty());
    assert_eq!(next.deferrals, 0);
    assert!(next.deferred_from.is_empty());
    assert!(next.completed_at.is_none());
    // The 9 am reminder on the Monday moves with it, to 9 am a week later.
    assert_eq!(next.remind_at, Some(on_day(&v, date(2026, 10, 12))));
    assert!(next.reminded_at.is_none());
}

#[test]
fn a_repeating_task_for_the_assistant_waits_for_its_day() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let mut task = Task::new("Put together the week's summary");
    task.assignee = Assignee::Assistant;
    task.due_date = Some(date(2026, 10, 5));
    task.time_sensitive = true;
    task.repeat = Some(Repeat {
        every: RepeatEvery::Calendar { rule: Recurrence::every(Frequency::Weekly) },
        time: None,
    });
    v.save_task(&task).unwrap();
    let mut done = v.task(task.id).unwrap();
    done.set_status(TaskStatus::Done);
    done.completed_at = Some(on_day(&v, date(2026, 10, 5)));
    v.save_task(&done).unwrap();

    let next = v.tasks(&Default::default()).unwrap().into_iter().find(|t| t.id != task.id).unwrap();
    assert_eq!(next.due_date, Some(date(2026, 10, 12)));
    assert!(next.time_sensitive, "a deadline stays a deadline");
    // Not due the moment it was made, which would run it at once and make
    // the one after straight away: it waits for the start of its day.
    let start_of_day = v.zone().to_timestamp(date(2026, 10, 12).at(0, 0, 0, 0)).unwrap();
    assert_eq!(next.remind_at, Some(start_of_day));
    assert!(!next.reminder_due(on_day(&v, date(2026, 10, 6))));
}

#[test]
fn a_stale_copy_of_a_finished_repeat_does_not_arm_it_again() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let mut task = Task::new("Water the plants");
    task.due_date = Some(date(2026, 10, 5));
    task.repeat = Some(Repeat {
        every: RepeatEvery::Calendar { rule: Recurrence::every(Frequency::Weekly) },
        time: None,
    });
    v.save_task(&task).unwrap();
    let mut done = v.task(task.id).unwrap();
    done.set_status(TaskStatus::Done);
    done.completed_at = Some(on_day(&v, date(2026, 10, 5)));
    // What the interface still holds: the done task, repeat and all.
    let stale = done.clone();
    v.save_task(&done).unwrap();
    assert_eq!(v.tasks(&Default::default()).unwrap().len(), 2);

    // Renamed from that stale copy, then unticked and ticked again: the
    // repeat went to the next occurrence, so no second one is made.
    let mut renamed = stale.clone();
    renamed.title = "Water the plants (balcony too)".into();
    v.save_task(&renamed).unwrap();
    assert!(v.task(task.id).unwrap().repeat.is_none());
    let mut reopened = stale.clone();
    reopened.set_status(TaskStatus::Todo);
    v.save_task(&reopened).unwrap();
    let mut again = v.task(task.id).unwrap();
    again.set_status(TaskStatus::Done);
    v.save_task(&again).unwrap();
    assert_eq!(v.tasks(&Default::default()).unwrap().len(), 2, "still one next occurrence");
}

#[test]
fn a_since_last_done_repeat_counts_from_the_completion_day() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());

    let mut task = Task::new("Water the plants");
    task.repeat = Some(Repeat {
        every: RepeatEvery::SinceLastDone { days: 3 },
        time: Some(time(7, 0, 0, 0)),
    });
    v.save_task(&task).unwrap();

    let mut done = v.task(task.id).unwrap();
    done.set_status(TaskStatus::Done);
    done.completed_at = Some(on_day(&v, date(2026, 10, 7)));
    v.save_task(&done).unwrap();

    let next = v
        .tasks(&Default::default())
        .unwrap()
        .into_iter()
        .find(|t| t.id != task.id)
        .expect("the next occurrence is written");
    assert_eq!(next.due_date, Some(date(2026, 10, 10)));
    assert_eq!(next.due_time, Some(time(7, 0, 0, 0)));
    assert_eq!(next.origin, TaskOrigin::Repeat);
}

#[test]
fn an_until_ends_the_repeat_and_leaves_no_next_task() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());

    let mut task = Task::new("Pay rent");
    task.due_date = Some(date(2026, 10, 9));
    task.repeat = Some(daily_until(date(2026, 10, 10)));
    v.save_task(&task).unwrap();

    let mut first = v.task(task.id).unwrap();
    first.set_status(TaskStatus::Done);
    first.completed_at = Some(on_day(&v, date(2026, 10, 9)));
    v.save_task(&first).unwrap();

    let all = v.tasks(&Default::default()).unwrap();
    assert_eq!(all.len(), 2);
    let next = all.into_iter().find(|t| t.id != task.id).unwrap();
    assert_eq!(next.due_date, Some(date(2026, 10, 10)));
    assert!(next.repeat.is_some());

    let mut second = v.task(next.id).unwrap();
    second.set_status(TaskStatus::Done);
    second.completed_at = Some(on_day(&v, date(2026, 10, 10)));
    v.save_task(&second).unwrap();

    let all = v.tasks(&Default::default()).unwrap();
    assert_eq!(all.len(), 2, "past until there is no third task");
    let finished = v.task(next.id).unwrap();
    assert_eq!(finished.status, TaskStatus::Done);
    assert!(finished.repeat.is_none(), "the repeat is dropped at the end too");
}

#[test]
fn materialising_a_repeat_is_not_a_deferral_and_batch_saves_do_it_too() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());

    let mut task = Task::new("Stretch");
    task.due_date = Some(date(2026, 10, 5));
    task.repeat = Some(Repeat {
        every: RepeatEvery::Calendar { rule: Recurrence::every(Frequency::Daily) },
        time: None,
    });
    v.save_task(&task).unwrap();

    let mut done = v.task(task.id).unwrap();
    done.set_status(TaskStatus::Done);
    done.completed_at = Some(on_day(&v, date(2026, 10, 5)));
    v.save_tasks(&[done]).unwrap();

    let all = v.tasks(&Default::default()).unwrap();
    assert_eq!(all.len(), 2);
    let next = all.into_iter().find(|t| t.id != task.id).unwrap();
    assert_eq!(next.due_date, Some(date(2026, 10, 6)));
    assert_eq!(v.task(task.id).unwrap().deferrals, 0);
    assert_eq!(next.deferrals, 0);
    assert!(next.deferred_from.is_empty());

    // Finished a day late: still not a deferral on either side.
    let mut late = v.task(next.id).unwrap();
    late.set_status(TaskStatus::Done);
    late.completed_at = Some(on_day(&v, date(2026, 10, 7)));
    v.save_task(&late).unwrap();

    let all = v.tasks(&Default::default()).unwrap();
    assert_eq!(all.len(), 3);
    for t in all {
        assert_eq!(t.deferrals, 0, "{} was wrongly counted as deferred", t.title);
        assert!(t.deferred_from.is_empty());
    }
}

#[test]
fn three_occurrences_share_one_series_and_its_start() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let mut task = Task::new("Pay rent");
    task.due_date = Some(date(2026, 10, 5));
    task.repeat = Some(Repeat {
        every: RepeatEvery::Calendar { rule: Recurrence::every(Frequency::Weekly) },
        time: None,
    });
    v.save_task(&task).unwrap();
    assert_eq!(v.task(task.id).unwrap().series, None, "a repeat alone starts nothing");

    let mut current = task.id;
    for day in [date(2026, 10, 5), date(2026, 10, 12)] {
        let mut done = v.task(current).unwrap();
        done.set_status(TaskStatus::Done);
        done.completed_at = Some(on_day(&v, day));
        v.save_task(&done).unwrap();
        current = v
            .tasks(&Default::default())
            .unwrap()
            .into_iter()
            .find(|t| t.status.is_open())
            .expect("the next occurrence is written")
            .id;
    }

    let all = v.tasks(&Default::default()).unwrap();
    assert_eq!(all.len(), 3);
    for t in all {
        assert_eq!(t.series, Some(task.id), "due {:?}", t.due_date);
        assert_eq!(t.series_start, Some(date(2026, 10, 5)), "due {:?}", t.due_date);
    }

    // An older client saves the whole record without the two fields, and with
    // the repeat taken off.
    let mut stale = v.task(current).unwrap();
    stale.series = None;
    stale.series_start = None;
    stale.repeat = None;
    v.save_task(&stale).unwrap();
    let stored = v.task(current).unwrap();
    assert_eq!(stored.series, Some(task.id));
    assert_eq!(stored.series_start, Some(date(2026, 10, 5)));
}
