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
    assert!(next.remind_at.is_none());
    assert!(next.reminded_at.is_none());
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
