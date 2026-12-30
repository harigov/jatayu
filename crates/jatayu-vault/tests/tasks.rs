//! The task domain wired all the way through: a real vault, a real SQLite
//! file, a real cipher. The unit tests below the vault prove each layer;
//! this proves they are wired to each other.

use jatayu_core::VaultConfig;
use jatayu_vault::{create, open};

#[test]
fn the_todo_app_works_end_to_end_on_the_default_backend() {
    use jatayu_core::store::tasks::{BlockQuery, TaskQuery};
    use jatayu_core::task::{
        BlockKind, BlockSubject, Priority, Project, Task, TaskStatus, TimeBlock,
    };

    let dir = tempfile::tempdir().unwrap();
    let cfg = VaultConfig {
        password: Some("correct horse battery".into()),
        kdf: jatayu_core::crypto::KdfParams::insecure_fast(),
        ..Default::default()
    };
    let vault = create(dir.path(), cfg.clone()).unwrap();
    assert!(vault.supports_tasks(), "the default backend must carry the task domain");

    let mut project = Project::new("Repaint the hall");
    project.due_date = Some(jiff::civil::date(2026, 5, 1));
    project.tags = vec!["home".into()];
    vault.save_project(&project).unwrap();

    let mut task = Task::new("Buy the paint").in_project(project.id);
    task.priority = Priority::High;
    task.estimate_minutes = Some(45);
    task.tags = vec!["errand".into(), "home".into()];
    vault.save_task(&task).unwrap();

    let subtask = Task::new("Match the old colour").in_project(project.id).under(task.id);
    vault.save_task(&subtask).unwrap();

    let start = "2026-04-20T09:00:00Z".parse::<jiff::Timestamp>().unwrap();
    let logged = TimeBlock::new(BlockSubject::Task { id: task.id }, start, 30, "UTC")
        .of_kind(BlockKind::Actual);
    vault.save_block(&logged).unwrap();

    // Tags come from all three record kinds, most used first.
    assert_eq!(
        vault.task_tags().unwrap(),
        vec![("home".to_string(), 2), ("errand".to_string(), 1)],
    );

    let today = jiff::civil::date(2026, 4, 20);
    let stats = vault.task_stats(today).unwrap();
    assert_eq!((stats.projects, stats.tasks, stats.open_tasks), (1, 2, 2));
    assert_eq!(stats.logged_minutes, 30);

    // Lock, reopen, unlock: the tasks must still be there and still
    // decryptable, which is the part that would break if the task
    // records were sealed against the wrong associated data.
    drop(vault);
    let vault = open(dir.path()).unwrap();
    assert_eq!(
        vault.tasks(&TaskQuery::default()).unwrap_err().code(),
        "locked",
        "a reopened encrypted vault must not hand out tasks"
    );
    vault.unlock(Some("correct horse battery")).unwrap();

    let round = vault.task(task.id).unwrap();
    assert_eq!(round, task, "a task must survive a lock/unlock cycle unchanged");
    assert_eq!(
        vault.tasks(&TaskQuery::children_of(task.id)).unwrap(),
        std::slice::from_ref(&subtask)
    );
    assert_eq!(vault.blocks(&BlockQuery::for_task(task.id)).unwrap().len(), 1);

    // And the cascade holds through the vault, not just the store.
    vault.delete_project(project.id).unwrap();
    assert!(vault.tasks(&TaskQuery::default()).unwrap().is_empty());
    assert!(vault.blocks(&BlockQuery::default()).unwrap().is_empty());
    assert_eq!(vault.task_stats(today).unwrap().tasks, 0);

    let _ = TaskStatus::Todo; // the status set is part of the contract
}

#[test]
fn the_vault_rejects_tasks_that_would_be_unusable() {
    use jatayu_core::task::{BlockSubject, Task, TimeBlock};

    let dir = tempfile::tempdir().unwrap();
    let cfg = VaultConfig {
        password: Some("correct horse battery".into()),
        kdf: jatayu_core::crypto::KdfParams::insecure_fast(),
        ..Default::default()
    };
    let vault = create(dir.path(), cfg).unwrap();

    // An untitled task is a row nothing can render and nobody can find.
    let blank = Task::new("   ");
    assert_eq!(vault.save_task(&blank).unwrap_err().code(), "invalid");

    // Its own parent: a cycle the subtree walk would have to defend
    // against for ever after.
    let mut loop_task = Task::new("ouroboros");
    loop_task.parent_id = Some(loop_task.id);
    assert_eq!(vault.save_task(&loop_task).unwrap_err().code(), "invalid");

    // A block that ends before it starts would subtract from a total.
    let start = "2026-04-20T09:00:00Z".parse::<jiff::Timestamp>().unwrap();
    let mut backwards = TimeBlock::new(BlockSubject::Adhoc, start, 30, "UTC");
    backwards.end = start - jiff::SignedDuration::from_mins(10);
    assert_eq!(vault.save_block(&backwards).unwrap_err().code(), "invalid");

    // A rejected write must leave nothing behind.
    assert!(vault.tasks(&Default::default()).unwrap().is_empty());
    assert!(vault.blocks(&Default::default()).unwrap().is_empty());
}

/// Filing puts a task in a project while the person is still typing its
/// notes, from a copy made before. However the two saves fall, the filing
/// stands: a save reads what is stored and writes over it in one step.
#[test]
fn a_filing_is_kept_when_an_older_copy_is_saved_at_the_same_moment() {
    use jatayu_core::filing::{FiledInto, FilingMark, FilingOutcome};
    use jatayu_core::task::{Project, Task};

    let dir = tempfile::tempdir().unwrap();
    let cfg = VaultConfig {
        password: Some("correct horse battery".into()),
        kdf: jatayu_core::crypto::KdfParams::insecure_fast(),
        ..Default::default()
    };
    let vault = create(dir.path(), cfg).unwrap();
    let taxes = Project::new("Taxes");
    vault.save_project(&taxes).unwrap();

    for round in 0..300 {
        let task = Task::new("Find the 1099s");
        vault.save_task(&task).unwrap();
        let mut filed = task.clone().in_project(taxes.id);
        filed.filed = Some(FilingMark::now(FilingOutcome::Filed {
            into: FiledInto::Project { id: taxes.id },
            confidence: Some(0.9),
        }));
        let start = std::sync::Barrier::new(2);
        std::thread::scope(|threads| {
            for copy in [&filed, &task] {
                threads.spawn(|| {
                    start.wait();
                    vault.save_task_by_owner(copy).unwrap();
                });
            }
        });
        let stored = vault.task(task.id).unwrap();
        assert!(stored.filed.is_some(), "round {round}: the filing was written over");
        assert_eq!(stored.project_id, Some(taxes.id), "round {round}");
    }
}

mod settling_blocks {
    //! A block's kind follows the clock -- see `Vault::settle_blocks`.

    use super::*;
    use jatayu_core::Vault;
    use jatayu_core::task::{BlockKind, BlockSubject, TimeBlock};
    use jiff::{SignedDuration, Timestamp};

    fn vault() -> (Vault, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let v = create(dir.path(), VaultConfig { password: None, ..Default::default() }).unwrap();
        (v, dir)
    }

    fn block(subject: BlockSubject, hours_from_now: i64, minutes: u32) -> TimeBlock {
        let start = Timestamp::now() + SignedDuration::from_hours(hours_from_now);
        TimeBlock::new(subject, start, minutes, "UTC")
    }

    fn kind(v: &Vault, b: &TimeBlock) -> BlockKind {
        v.block(b.id).unwrap().kind
    }

    #[test]
    fn saving_decides_plan_or_time_spent_by_the_clock() {
        let (v, _dir) = vault();
        let past = block(BlockSubject::Adhoc, -3, 60);
        let mut ahead = block(BlockSubject::Adhoc, 3, 60);
        ahead.kind = BlockKind::Actual;
        v.save_block(&past).unwrap();
        v.save_block(&ahead).unwrap();
        assert_eq!(kind(&v, &past), BlockKind::Actual, "an hour that has ended is time spent");
        assert_eq!(kind(&v, &ahead), BlockKind::Planned, "an hour still ahead is a plan");
    }

    #[test]
    fn a_plan_that_ends_becomes_time_spent_at_the_next_settle() {
        let (v, _dir) = vault();
        let b = block(BlockSubject::Adhoc, 1, 60);
        v.save_block(&b).unwrap();
        assert_eq!(kind(&v, &b), BlockKind::Planned);

        let later = Timestamp::now() + SignedDuration::from_hours(3);
        assert_eq!(v.settle_blocks(later, None).unwrap(), 1);
        assert_eq!(kind(&v, &b), BlockKind::Actual);
        assert_eq!(v.settle_blocks(later, None).unwrap(), 0, "nothing left to change");
    }

    #[test]
    fn a_plan_with_a_record_of_the_same_hour_is_not_counted_twice() {
        let (v, _dir) = vault();
        let task = jatayu_core::task::Task::new("Write the report");
        v.save_task(&task).unwrap();
        let subject = BlockSubject::Task { id: task.id };

        // The old "This is what happened": a record, and the plan it was
        // copied from, of the same hour that has now passed.
        let mut record = block(subject, -3, 60);
        record.kind = BlockKind::Actual;
        let mut plan = record.clone();
        plan.id = jatayu_core::id::BlockId::new();
        plan.kind = BlockKind::Planned;
        v.save_block(&record).unwrap();
        v.save_block(&plan).unwrap();
        // Something else, overlapping but on another subject, still counts.
        let other = block(BlockSubject::Adhoc, -3, 30);
        v.save_block(&other).unwrap();

        let now = Timestamp::now();
        v.settle_blocks(now, None).unwrap();
        assert_eq!(kind(&v, &record), BlockKind::Actual);
        assert_eq!(kind(&v, &plan), BlockKind::Planned, "the record already counts this hour");
        assert_eq!(kind(&v, &other), BlockKind::Actual);

        // Without the record, the plan is all there is to go on.
        v.delete_block(record.id).unwrap();
        v.settle_blocks(now, None).unwrap();
        assert_eq!(kind(&v, &plan), BlockKind::Actual);
    }
}

mod pins_and_sessions {
    //! What the owner's save path pins by field, and the rules a session
    //! and a repeat's validation carry.

    use super::*;
    use jatayu_core::Vault;
    use jatayu_core::id::GoalId;
    use jatayu_core::recurrence::{Frequency, Recurrence};
    use jatayu_core::task::{
        BlockSubject, Pins, Repeat, RepeatEvery, Session, SessionItem, Task, TimeBlock,
    };
    use jiff::civil::{date, time};
    use jiff::{SignedDuration, Timestamp};

    fn vault() -> (Vault, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let v = create(dir.path(), VaultConfig { password: None, ..Default::default() }).unwrap();
        (v, dir)
    }

    #[test]
    fn the_owner_save_pins_time_and_content_and_can_unpin() {
        let (v, _dir) = vault();
        let mut task = Task::new("Call the bank");
        task.due_date = Some(date(2026, 5, 1));
        task.start_date = Some(date(2026, 4, 30));
        let mut session = Session::new(GoalId::new());
        session.items = vec![SessionItem { what: "Squat".into(), target: "5x5".into() }];
        task.session = Some(session);
        // The ordinary save never pins.
        v.save_task(&task).unwrap();
        assert!(v.task(task.id).unwrap().pins.is_empty());

        // A new task saved by the owner gets no pins either.
        let mut fresh = Task::new("Fresh");
        fresh.pins = Pins { time: true, content: true };
        v.save_task_by_owner(&fresh).unwrap();
        assert!(v.task(fresh.id).unwrap().pins.is_empty());

        let mut moved = v.task(task.id).unwrap();
        moved.start_date = Some(date(2026, 4, 29));
        v.save_task_by_owner(&moved).unwrap();
        let stored = v.task(task.id).unwrap();
        assert!(stored.pins.time, "a changed start date pins the time");
        assert!(!stored.pins.content);

        let mut content = stored.clone();
        content.session.as_mut().unwrap().items[0].target = "6x5".into();
        v.save_task_by_owner(&content).unwrap();
        let stored = v.task(task.id).unwrap();
        assert!(stored.pins.time && stored.pins.content, "changed items pin content");

        // Changing the title pins nothing new and keeps what was pinned.
        let mut titled = stored.clone();
        titled.title = "Call the bank manager".into();
        v.save_tasks_by_owner(&[titled]).unwrap();
        let stored = v.task(task.id).unwrap();
        assert!(stored.pins.time && stored.pins.content);

        // Sending back only a cleared pin unpins it.
        let mut unpinned = stored.clone();
        unpinned.pins.time = false;
        v.save_task_by_owner(&unpinned).unwrap();
        let stored = v.task(task.id).unwrap();
        assert!(!stored.pins.time);
        assert!(stored.pins.content);

        let mut unpinned = stored.clone();
        unpinned.pins.content = false;
        v.save_task_by_owner(&unpinned).unwrap();
        assert!(!v.task(task.id).unwrap().pins.content);

        let mut test_changed = v.task(task.id).unwrap();
        test_changed.session.as_mut().unwrap().test = true;
        v.save_task_by_owner(&test_changed).unwrap();
        assert!(v.task(task.id).unwrap().pins.content, "making it a test pins content");
    }

    #[test]
    fn the_owner_save_pins_a_moved_block_and_can_unpin() {
        let (v, _dir) = vault();
        let start: Timestamp = "2026-05-01T09:00:00Z".parse().unwrap();
        let block = TimeBlock::new(BlockSubject::Adhoc, start, 30, "UTC");
        v.save_block(&block).unwrap();
        assert!(!v.block(block.id).unwrap().pinned);

        let mut moved = v.block(block.id).unwrap();
        moved.start = start + SignedDuration::from_mins(15);
        moved.end = moved.start + SignedDuration::from_mins(30);
        v.save_block_by_owner(&moved).unwrap();
        let stored = v.block(block.id).unwrap();
        assert!(stored.pinned, "moving a block pins it");

        let mut unpinned = stored.clone();
        unpinned.pinned = false;
        v.save_block_by_owner(&unpinned).unwrap();
        assert!(!v.block(block.id).unwrap().pinned, "clearing the pin alone unpins");

        let mut fresh = TimeBlock::new(BlockSubject::Adhoc, start, 30, "UTC");
        fresh.pinned = true;
        v.save_block_by_owner(&fresh).unwrap();
        assert!(!v.block(fresh.id).unwrap().pinned, "a new block gets no pin");
    }

    #[test]
    fn a_session_is_never_time_sensitive_and_a_repeat_refuses_a_count() {
        let (v, _dir) = vault();
        let mut task = Task::new("Session");
        task.time_sensitive = true;
        task.session = Some(Session::new(GoalId::new()));
        v.save_task(&task).unwrap();
        assert!(!v.task(task.id).unwrap().time_sensitive);

        let mut repeated = Task::new("Daily");
        repeated.repeat = Some(Repeat {
            every: RepeatEvery::Calendar {
                rule: Recurrence { count: Some(3), ..Recurrence::every(Frequency::Daily) },
            },
            time: Some(time(9, 0, 0, 0)),
        });
        assert_eq!(v.save_task(&repeated).unwrap_err().code(), "invalid");
    }
}
