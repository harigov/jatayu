//! The rules the vault applies to trackers and their readings, over a real
//! SQLite backend: clamping, cascading deletes, archiving, merging, and the
//! one migration in the application that cannot be a SQL step.

mod support;
use jatayu_core::measure::Access;
use support::{a_tracked, vault};

#[test]
fn a_reading_is_clamped_by_the_tracker_that_defines_it() {
    // The reason the vault looks the definition up rather than trusting
    // the caller: a severity of 99 on a scale of ten is a chart with an
    // axis to the moon and a thousand rows to search for the cause.
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let mut pain = jatayu_core::Tracker::new("Headache", jatayu_core::TrackerKind::Scale);
    pain.scale_max = 10.0;
    let pain = a_tracked(&vault, pain);

    let reading = jatayu_core::Reading::on(pain.id, jiff::civil::Date::constant(2026, 3, 14), 99.0);
    vault.save_reading(&reading).unwrap();
    assert_eq!(vault.reading(&Access::everything(), reading.id).unwrap().value, 10.0);
}

#[test]
fn a_reading_naming_no_tracker_is_refused() {
    // Otherwise it is an unnameable row: a number against an id that
    // nothing in the vault can turn back into a word.
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());

    let orphan = jatayu_core::Reading::on(
        jatayu_core::TrackerId::new(),
        jiff::civil::Date::constant(2026, 3, 14),
        1.0,
    );
    let err = vault.save_reading(&orphan).unwrap_err();
    assert_eq!(err.code(), "not_found", "got {err}");
}

#[test]
fn a_timed_reading_is_filed_under_the_day_its_instant_falls_on() {
    // The instant is the more precise of the two, so it decides the day.
    // Otherwise a dose taken at 00:10 lands on the calendar a day away
    // from the entry it was ticked under.
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let dose =
        a_tracked(&vault, jatayu_core::Tracker::new("Ibuprofen", jatayu_core::TrackerKind::Dose));

    let mut reading =
        jatayu_core::Reading::on(dose.id, jiff::civil::Date::constant(2026, 3, 14), 400.0);
    reading.at = Some("2026-03-15T09:00:00Z".parse().unwrap());
    reading.tz = "UTC".into();
    vault.save_reading(&reading).unwrap();

    let stored = vault.reading(&Access::everything(), reading.id).unwrap();
    assert_eq!(stored.local_date, jiff::civil::Date::constant(2026, 3, 15));
}

#[test]
fn deleting_a_tracker_takes_its_readings_and_leaves_the_rest() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let gone =
        a_tracked(&vault, jatayu_core::Tracker::new("Ibuprofen", jatayu_core::TrackerKind::Dose));
    let kept =
        a_tracked(&vault, jatayu_core::Tracker::new("Floss", jatayu_core::TrackerKind::Check));

    let day = jiff::civil::Date::constant(2026, 3, 14);
    for (tracker, value) in [(gone.id, 400.0), (gone.id, 400.0), (kept.id, 1.0)] {
        vault.save_reading(&jatayu_core::Reading::on(tracker, day, value)).unwrap();
    }

    assert_eq!(vault.delete_tracker(gone.id).unwrap(), 2);

    let left =
        vault.readings(&Access::everything(), &jatayu_core::ReadingQuery::default()).unwrap();
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].tracker_id, kept.id);
    assert!(
        vault.tracker(&Access::everything(), gone.id).is_err(),
        "the definition goes with them"
    );
}

#[test]
fn archiving_a_tracker_keeps_every_reading_it_ever_made() {
    // The non-destructive half of the pair, and the usual answer to "I
    // stopped taking this in March": off the page, still in the data.
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let mut tracker =
        a_tracked(&vault, jatayu_core::Tracker::new("Sertraline", jatayu_core::TrackerKind::Dose));
    vault
        .save_reading(&jatayu_core::Reading::on(
            tracker.id,
            jiff::civil::Date::constant(2026, 3, 14),
            50.0,
        ))
        .unwrap();

    tracker.archived = true;
    vault.save_tracker(&tracker).unwrap();

    let journal = vault.journals().unwrap().remove(0);
    let all = vault.trackers(&Access::everything()).unwrap();
    assert!(journal.shown(&all).is_empty(), "an archived tracker leaves the page");
    assert_eq!(
        vault.readings(&Access::everything(), &jatayu_core::ReadingQuery::default()).unwrap().len(),
        1,
        "and takes nothing with it"
    );
}

#[test]
fn merging_two_trackers_keeps_both_histories_and_the_chip() {
    // What tidying up a lazily created tracker has to do: `#swim` on
    // Monday and `#swimming` on Friday are one thing, and the answer
    // cannot be to throw a month of numbers away.
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let scruffy =
        a_tracked(&vault, jatayu_core::Tracker::new("swim", jatayu_core::TrackerKind::Amount));
    let proper =
        a_tracked(&vault, jatayu_core::Tracker::new("Swimming", jatayu_core::TrackerKind::Amount));
    let day = jiff::civil::Date::constant(2026, 6, 1);
    vault.save_reading(&jatayu_core::Reading::on(scruffy.id, day, 30.0)).unwrap();
    vault.save_reading(&jatayu_core::Reading::on(proper.id, day, 45.0)).unwrap();

    assert_eq!(vault.merge_trackers(scruffy.id, proper.id).unwrap(), 1);
    assert!(vault.tracker(&Access::everything(), scruffy.id).is_err());

    let left =
        vault.readings(&Access::everything(), &jatayu_core::ReadingQuery::default()).unwrap();
    assert_eq!(left.len(), 2, "no reading may be lost in a merge");
    assert!(left.iter().all(|r| r.tracker_id == proper.id));

    // Every journal that drew the old chip draws the new one. Left
    // alone, the strip would silently stop showing anything.
    for journal in vault.journals().unwrap() {
        assert!(!journal.shows(scruffy.id));
        assert!(journal.shows(proper.id), "the chip must survive the merge");
    }
}

#[test]
fn a_tracker_cannot_be_merged_into_itself() {
    // It would delete the definition and leave every reading pointing at
    // it, which is exactly the unnameable-row state this domain refuses.
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let t = a_tracked(&vault, jatayu_core::Tracker::new("Steps", jatayu_core::TrackerKind::Amount));
    assert_eq!(vault.merge_trackers(t.id, t.id).unwrap_err().code(), "invalid");
    assert!(vault.tracker(&Access::everything(), t.id).is_ok(), "the refusal must leave it alone");
}

#[test]
fn a_tracker_saved_with_nonsense_in_it_is_tidied_on_the_way_in() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let mut tracker = jatayu_core::Tracker::new("  Water  ", jatayu_core::TrackerKind::Amount);
    tracker.scale_max = f64::NAN;
    tracker.default_value = -4.0;
    vault.save_tracker(&tracker).unwrap();

    let stored = vault.tracker(&Access::everything(), tracker.id).unwrap();
    assert_eq!(stored.name, "Water");
    assert_eq!(stored.default_value, 1.0);
    assert!(stored.scale_max.is_finite());

    // A nameless tracker is not a tracker; it is an empty row in a form.
    let nameless = jatayu_core::Tracker::new("   ", jatayu_core::TrackerKind::Check);
    assert_eq!(vault.save_tracker(&nameless).unwrap_err().code(), "invalid");
}

#[test]
fn a_goal_target_is_measured_once_for_the_whole_goal_list() {
    use jatayu_core::plan::{Attention, GoalTarget};
    use jatayu_core::purpose::{Area, Goal};
    use jatayu_core::tracker::{Period, Target};
    use jatayu_core::{Reading, Tracker, TrackerKind};
    use jiff::civil::date;

    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let area = Area::new("Health");
    vault.save_area(&area).unwrap();
    let tracker = Tracker::new("Walk", TrackerKind::Amount).with_unit("min");
    vault.save_tracker(&tracker).unwrap();
    let mut goal = Goal::new(area.id, "Walk more");
    goal.attention = Attention::Nudge;
    goal.targets = vec![GoalTarget {
        metric: tracker.id,
        target: Target::at_least(30.0, Period::Day),
        karma: Some(-4),
    }];
    vault.save_goal(&goal).unwrap();
    let today = date(2026, 9, 9);
    vault.save_reading(&Reading::on(tracker.id, today, 35.0)).unwrap();
    let lines = vault.goal_targets_progress(&Access::everything(), &[goal.clone()], today).unwrap();
    assert_eq!(lines.len(), 1);
    let line = &lines[0];
    assert_eq!((line.goal_id, line.goal_title.as_str()), (goal.id, "Walk more"));
    assert_eq!(line.tracker.id, tracker.id);
    assert_eq!(line.karma, Some(-4));
    assert_eq!(line.progress.value, 35.0);
    assert_eq!(line.progress.standing, jatayu_core::Standing::Within);
}

#[test]
fn deleting_a_tracker_drops_the_goal_targets_that_name_it() {
    use jatayu_core::plan::GoalTarget;
    use jatayu_core::purpose::{Area, Goal};
    use jatayu_core::tracker::{Period, Target};
    use jatayu_core::{Tracker, TrackerKind};

    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let tracker = Tracker::new("Walk", TrackerKind::Amount);
    vault.save_tracker(&tracker).unwrap();
    let area = Area::new("Health");
    vault.save_area(&area).unwrap();
    let mut goal = Goal::new(area.id, "Walk more");
    goal.targets = vec![GoalTarget {
        metric: tracker.id,
        target: Target::at_least(30.0, Period::Day),
        karma: None,
    }];
    vault.save_goal(&goal).unwrap();
    vault.delete_tracker(tracker.id).unwrap();
    assert!(vault.goal(goal.id).unwrap().targets.is_empty());
}

#[test]
fn merging_trackers_repoints_goal_targets_and_experiment_measures() {
    use jatayu_core::plan::{Baseline, Experiment, ExperimentStatus, GoalTarget};
    use jatayu_core::purpose::{Area, Goal};
    use jatayu_core::tracker::{Period, Target};
    use jatayu_core::{Tracker, TrackerKind};
    use jiff::civil::date;

    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let from = Tracker::new("swim", TrackerKind::Amount);
    let into = Tracker::new("Swimming", TrackerKind::Amount);
    vault.save_tracker(&from).unwrap();
    vault.save_tracker(&into).unwrap();
    let area = Area::new("Health");
    vault.save_area(&area).unwrap();
    let mut goal = Goal::new(area.id, "Swim more");
    goal.targets = vec![GoalTarget {
        metric: from.id,
        target: Target::at_least(30.0, Period::Day),
        karma: Some(3),
    }];
    vault.save_goal(&goal).unwrap();
    vault
        .with_store_writing(|s| {
            let p = s.purpose().unwrap();
            let mut g = p.get_goal(goal.id)?;
            g.experiments = vec![Experiment {
                deciding: None,
                id: "x1234abcd".into(),
                question: "Does swimming help?".into(),
                measures: vec![from.id],
                exposure: None,
                baseline: Baseline::Collect { days: 7 },
                created: date(2026, 9, 1),
                started: None,
                check_by: date(2026, 9, 20),
                changes: vec![],
                status: ExperimentStatus::Collecting,
                verdict: None,
                decision: None,
            }];
            p.put_goal(&g)
        })
        .unwrap();
    vault.merge_trackers(from.id, into.id).unwrap();
    let kept = vault.goal(goal.id).unwrap();
    assert_eq!(kept.targets[0].metric, into.id);
    assert_eq!(kept.targets[0].karma, Some(3));
    assert_eq!(kept.experiments[0].measures, vec![into.id]);
}

#[test]
fn tasks_done_days_skips_sessions() {
    use jatayu_core::purpose::{Area, Goal};
    use jatayu_core::store::trackers::ReadingQuery;
    use jatayu_core::task::{Session, Task, TaskStatus};
    use jatayu_core::{Tracker, TrackerKind, TrackerSource};
    use jiff::civil::date;

    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let today = date(2026, 9, 9);
    let tz = vault.zone_name();
    let at = today.at(12, 0, 0, 0).in_tz(&tz).unwrap().timestamp();
    let area = Area::new("Health");
    vault.save_area(&area).unwrap();
    let goal = Goal::new(area.id, "Run a marathon");
    vault.save_goal(&goal).unwrap();
    let mut ordinary = Task::new("Ordinary task");
    ordinary.status = TaskStatus::Done;
    ordinary.completed_at = Some(at);
    vault.save_task(&ordinary).unwrap();
    let mut session = Task::new("Tuesday run");
    session.status = TaskStatus::Done;
    session.completed_at = Some(at);
    session.session = Some(Session::new(goal.id));
    vault.save_task(&session).unwrap();
    let mut tracker = Tracker::new("Tasks", TrackerKind::Amount);
    tracker.source = TrackerSource::TasksDone;
    vault.save_tracker(&tracker).unwrap();
    let query =
        ReadingQuery { tracker_ids: vec![tracker.id], ..ReadingQuery::between(today, today) };
    let days: Vec<_> = vault.tracker_days(&Access::everything(), &query).unwrap();
    assert_eq!(days.len(), 1);
    assert_eq!(days[0].sum, 1.0, "only the ordinary task counts");
}

// ---- derived trackers ------------------------------------------------------
//
// A tracker whose readings are worked out from records the vault already
// keeps: time blocks for "an hour or two of piano a week", the library's log
// for "twelve books this year". Nothing is stored for them, so these check
// the numbers come out of the ordinary calls -- `tracker_days` and
// `readings` -- and that nothing can be written in.

mod derived {
    use super::support::vault;
    use jatayu_core::library::{Item, Kind, LogEntry, LogEvent};
    use jatayu_core::measure::Access;
    use jatayu_core::purpose::{Area, Goal};
    use jatayu_core::store::trackers::ReadingQuery;
    use jatayu_core::task::{BlockKind, BlockSubject, Project, Task, TimeBlock};
    use jatayu_core::{Period, Reading, Target, Tracker, TrackerKind, TrackerSource};
    use jiff::civil::{Date, date};

    fn block(task: &Task, day: Date, hour: i8, minutes: u32, kind: BlockKind) -> TimeBlock {
        let at = day.at(hour, 0, 0, 0).in_tz("UTC").unwrap().timestamp();
        TimeBlock::new(BlockSubject::Task { id: task.id }, at, minutes, "UTC").of_kind(kind)
    }

    fn days_of(v: &jatayu_core::Vault, t: &Tracker, from: Date, to: Date) -> Vec<(Date, f64)> {
        let query = ReadingQuery { tracker_ids: vec![t.id], ..ReadingQuery::between(from, to) };
        v.tracker_days(&Access::everything(), &query)
            .unwrap()
            .into_iter()
            .map(|d| (d.date, d.sum))
            .collect()
    }

    #[test]
    fn time_on_a_goal_is_the_actual_minutes_filed_under_it_per_day() {
        let dir = tempfile::tempdir().unwrap();
        let v = vault(dir.path());
        let area = Area::new("Myself");
        v.save_area(&area).unwrap();
        let piano = Goal::new(area.id, "Learn piano");
        v.save_goal(&piano).unwrap();
        let other = Goal::new(area.id, "Run 10k");
        v.save_goal(&other).unwrap();

        // Filed once, on the project; every block under it inherits.
        let mut project = Project::new("Piano");
        project.purpose = Some(piano.purpose());
        v.save_project(&project).unwrap();
        let scales = Task::new("Scales").in_project(project.id);
        v.save_task(&scales).unwrap();
        let mut run = Task::new("Run");
        run.purpose = Some(other.purpose());
        v.save_task(&run).unwrap();

        let (mon, tue) = (date(2026, 9, 21), date(2026, 9, 22));
        for b in [
            block(&scales, mon, 7, 30, BlockKind::Actual),
            // The plan that session was booked from: it has passed, but the
            // record above already counts the same half hour.
            block(&scales, mon, 7, 30, BlockKind::Planned),
            block(&scales, mon, 20, 15, BlockKind::Actual),
            block(&run, tue, 8, 50, BlockKind::Actual),
        ] {
            v.save_block(&b).unwrap();
        }

        let mut time = Tracker::new("Time on piano", TrackerKind::Check).aiming(Target::between(
            60.0,
            120.0,
            Period::Week,
        ));
        time.source = TrackerSource::Time;
        time.purpose = Some(piano.purpose());
        v.save_tracker(&time).unwrap();
        let time = v.tracker(&Access::everything(), time.id).unwrap();
        assert_eq!(time.kind, TrackerKind::Amount, "a derived tracker is an amount");
        assert_eq!(time.unit, "min");

        assert_eq!(
            days_of(&v, &time, mon, tue),
            vec![(mon, 45.0)],
            "Monday's two blocks, and neither the plan behind one of them nor another goal's run"
        );

        // Filed under the area instead, it counts every goal under it.
        let mut myself = time.clone();
        myself.id = jatayu_core::TrackerId::new();
        myself.purpose = Some(area.purpose());
        v.save_tracker(&myself).unwrap();
        assert_eq!(days_of(&v, &myself, mon, tue), vec![(mon, 45.0), (tue, 50.0)]);

        // The same numbers come back as readings, with ids that hold still.
        let query = ReadingQuery { tracker_ids: vec![time.id], ..ReadingQuery::between(mon, tue) };
        let first = v.readings(&Access::everything(), &query).unwrap();
        assert_eq!(first.len(), 1);
        assert_eq!(first[0].value, 45.0);
        assert_eq!(first[0].at, None, "nothing derived happened at a minute");
        assert_eq!(
            v.readings(&Access::everything(), &query).unwrap()[0].id,
            first[0].id,
            "the same id every time"
        );

        // A caller that asked for recorded readings only -- the calendar --
        // is not handed any, and so never pays to work them out.
        let recorded = ReadingQuery { recorded_only: true, ..ReadingQuery::between(mon, tue) };
        assert!(v.readings(&Access::everything(), &recorded).unwrap().is_empty());
        assert!(v.tracker_days(&Access::everything(), &recorded).unwrap().is_empty());

        // Nothing derived was ticked on a journal's page.
        let in_journal =
            ReadingQuery { journal_id: Some(jatayu_core::JournalId::new()), ..query.clone() };
        assert!(v.tracker_days(&Access::everything(), &in_journal).unwrap().is_empty());
    }

    #[test]
    fn books_finished_are_counted_from_the_log_by_shelf() {
        let dir = tempfile::tempdir().unwrap();
        let v = vault(dir.path());
        let books = Kind::new("books", "Books", "Book");
        v.save_kind(&books).unwrap();
        let films = Kind::new("films", "Films", "Film");
        v.save_kind(&films).unwrap();

        let novel = Item::new(books.id, "A novel");
        v.save_item(&novel).unwrap();
        let film = Item::new(films.id, "A film");
        v.save_item(&film).unwrap();

        let (jan, feb) = (date(2026, 1, 10), date(2026, 2, 3));
        for log in [
            LogEntry::new(novel.id, LogEvent::Finished, jan, "UTC"),
            // A re-read is a second book read this year.
            LogEntry::new(novel.id, LogEvent::Revisited, feb, "UTC"),
            // Starting one is not finishing it.
            LogEntry::new(novel.id, LogEvent::Started, feb, "UTC"),
            LogEntry::new(film.id, LogEvent::Finished, feb, "UTC"),
        ] {
            v.save_log(&log).unwrap();
        }

        let mut read = Tracker::new("Books read", TrackerKind::Amount)
            .aiming(Target::at_least(12.0, Period::Year));
        read.source = TrackerSource::Finished { kind_id: Some(books.id) };
        v.save_tracker(&read).unwrap();
        assert_eq!(
            days_of(&v, &read, date(2026, 1, 1), date(2026, 12, 31)),
            vec![(jan, 1.0), (feb, 1.0)]
        );

        let mut anything = read.clone();
        anything.id = jatayu_core::TrackerId::new();
        anything.source = TrackerSource::Finished { kind_id: None };
        v.save_tracker(&anything).unwrap();
        assert_eq!(
            days_of(&v, &anything, date(2026, 1, 1), date(2026, 12, 31)),
            vec![(jan, 1.0), (feb, 2.0)],
            "every shelf, when the tracker names none"
        );
    }

    #[test]
    fn a_derived_tracker_cannot_be_recorded_to_or_merged() {
        let dir = tempfile::tempdir().unwrap();
        let v = vault(dir.path());
        let mut books = Tracker::new("Books read", TrackerKind::Amount);
        books.source = TrackerSource::Finished { kind_id: None };
        v.save_tracker(&books).unwrap();
        let manual = Tracker::new("Pages", TrackerKind::Amount);
        v.save_tracker(&manual).unwrap();

        let err = v.save_reading(&Reading::on(books.id, date(2026, 3, 1), 1.0)).unwrap_err();
        assert_eq!(err.code(), "invalid", "got {err}");
        assert_eq!(v.merge_trackers(manual.id, books.id).unwrap_err().code(), "invalid");
        assert_eq!(v.merge_trackers(books.id, manual.id).unwrap_err().code(), "invalid");
    }
}
