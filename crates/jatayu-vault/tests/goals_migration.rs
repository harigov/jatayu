//! Moving an older vault onto goals with plans: drives, plan notes and
//! tracker targets become fields of the goal, once, and a second run changes
//! nothing. See `docs/plans/goals-and-plans.md`, section 4.

mod support;

use jatayu_core::Vault;
use jatayu_core::id::{AreaId, GoalId, TrackerId};
use jatayu_core::measure::Access;
use jatayu_core::note::Note;
use jatayu_core::plan::Attention;
use jatayu_core::purpose::{Area, Goal, GoalStatus, Purpose};
use jatayu_core::tracker::{Period, Tally, Target, Tracker};
use serde_json::json;
use support::vault;

fn put_goal(v: &Vault, json: serde_json::Value) -> Goal {
    let goal: Goal = serde_json::from_value(json).expect("an old goal reads");
    v.with_store_writing(|s| s.purpose().expect("purpose").put_goal(&goal)).unwrap();
    goal
}

fn put_tracker(v: &Vault, json: serde_json::Value) -> Tracker {
    let tracker: Tracker = serde_json::from_value(json).expect("an old tracker reads");
    v.with_store_writing(|s| s.trackers().expect("trackers").put_tracker(&tracker)).unwrap();
    tracker
}

fn old_goal_json(
    id: GoalId,
    area: AreaId,
    title: &str,
    drive: Option<serde_json::Value>,
) -> serde_json::Value {
    let mut value = json!({
        "id": id,
        "areaId": area,
        "title": title,
        "status": "active",
        "createdAt": "2026-01-01T00:00:00Z",
        "updatedAt": "2026-01-01T00:00:00Z"
    });
    if let Some(drive) = drive {
        value["drive"] = drive;
    }
    value
}

fn old_tracker_json(
    id: TrackerId,
    name: &str,
    purpose: Option<Purpose>,
    targets: Vec<Target>,
    karma: Option<i32>,
    archived: bool,
) -> serde_json::Value {
    json!({
        "id": id,
        "name": name,
        "kind": "amount",
        "unit": "min",
        "purpose": purpose,
        "targets": targets,
        "karma": karma,
        "archived": archived,
        "createdAt": "2026-01-01T00:00:00Z",
        "updatedAt": "2026-01-01T00:00:00Z"
    })
}

#[test]
fn the_migration_folds_drives_plan_notes_and_tracker_targets_onto_goals_once() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let area = Area::new("Health");
    v.save_area(&area).unwrap();

    let goal_id = GoalId::new();
    let note = {
        let mut note = Note::written("Plan: Run a marathon", "# Plan\n\nRun on Tuesday.");
        note.purpose = Some(Purpose::Goal { id: goal_id });
        v.overwrite_note(&note).unwrap();
        note
    };
    let drive = json!({
        "since": "2026-01-02",
        "stage": "underWay",
        "why": "So my kids see me finish",
        "rhythm": "Tuesday and Saturday mornings",
        "planNoteId": note.id,
        "reviews": [{
            "on": "2026-01-08",
            "forecast": "atRisk",
            "summary": "Missed the long run",
            "next": "Move it to Sunday"
        }]
    });
    put_goal(&v, old_goal_json(goal_id, area.id, "Run a marathon", Some(drive)));

    let paused_id = GoalId::new();
    let paused_drive = json!({
        "since": "2026-01-02",
        "stage": "paused",
        "why": "Resting",
        "rhythm": ""
    });
    put_goal(&v, old_goal_json(paused_id, area.id, "Sleep more", Some(paused_drive)));

    let tracker_id = TrackerId::new();
    let target_a = Target::days(3, Period::Week);
    let target_b = Target::at_least(60.0, Period::Week);
    put_tracker(
        &v,
        old_tracker_json(
            tracker_id,
            "Runs",
            Some(Purpose::Goal { id: goal_id }),
            vec![target_a, target_b],
            Some(7),
            false,
        ),
    );

    let changed = v.migrate_goals_and_plans().unwrap();
    assert_eq!(changed, 3, "two goals and one tracker");
    assert_eq!(v.migrate_goals_and_plans().unwrap(), 0, "a second run changes nothing");

    let goal = v.goal(goal_id).unwrap();
    assert!(goal.drive.is_none());
    assert_eq!(goal.why, "So my kids see me finish");
    assert_eq!(goal.attention, Attention::Push);
    assert_eq!(goal.reviews.len(), 1);
    assert_eq!(goal.reviews[0].next, "Move it to Sunday");
    let plan = goal.plan.unwrap();
    assert_eq!(plan.guardrails, "Tuesday and Saturday mornings");
    assert_eq!(plan.legacy_note_id, None);
    assert!(plan.prose.contains("Run on Tuesday."), "{}", plan.prose);
    let kept_note = v.note(note.id).unwrap();
    assert_eq!(kept_note.purpose, Some(Purpose::Goal { id: goal_id }), "the note is left alone");
    assert_eq!(goal.targets.len(), 2);
    assert_eq!(goal.targets[0].metric, tracker_id);
    assert_eq!(goal.targets[0].target, target_a);
    assert_eq!(goal.targets[0].karma, Some(7));
    assert_eq!(goal.targets[1].target, target_b);
    assert_eq!(goal.targets[1].karma, None);

    let paused = v.goal(paused_id).unwrap();
    assert!(paused.drive.is_none());
    assert_eq!(paused.why, "Resting");
    assert_eq!(paused.attention, Attention::Quiet);
    assert!(paused.plan.is_none(), "a paused drive with no plan fields makes no plan");

    let tracker = v.tracker(&Access::everything(), tracker_id).unwrap();
    assert!(tracker.targets.is_empty());
    assert_eq!(tracker.karma, None);
}

#[test]
fn a_tracker_filed_to_an_area_gets_a_goal_under_that_area_and_stays_filed_to_it() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let work = Area::new("Work");
    v.save_area(&work).unwrap();
    let myself = Area::new("Myself");
    v.save_area(&myself).unwrap();
    let tracker_id = TrackerId::new();
    put_tracker(
        &v,
        old_tracker_json(
            tracker_id,
            "Piano",
            Some(Purpose::Area { id: myself.id }),
            vec![Target::at_least(60.0, Period::Week)],
            None,
            false,
        ),
    );

    assert_eq!(v.migrate_goals_and_plans().unwrap(), 2, "a goal and the tracker");
    assert_eq!(v.migrate_goals_and_plans().unwrap(), 0);
    let goal_id = GoalId::from(tracker_id.0);
    let goal = v.goal(goal_id).unwrap();
    assert_eq!(goal.area_id, myself.id, "the tracker's own area, not the first");
    assert_eq!(goal.title, "Piano");
    assert_eq!(goal.status, GoalStatus::Active);
    assert_eq!(goal.attention, Attention::Quiet);
    assert_eq!(goal.targets.len(), 1);
    assert_eq!(
        v.tracker(&Access::everything(), tracker_id).unwrap().purpose,
        Some(Purpose::Area { id: myself.id })
    );
}

#[test]
fn an_unfiled_tracker_gets_a_goal_in_the_first_area_and_is_filed_under_it() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let mut late = Area::new("Late");
    late.sort_order = 5;
    v.save_area(&late).unwrap();
    let mut first = Area::new("First");
    first.sort_order = 1;
    v.save_area(&first).unwrap();
    let tracker_id = TrackerId::new();
    put_tracker(
        &v,
        old_tracker_json(
            tracker_id,
            "Walk",
            None,
            vec![Target::days(5, Period::Week)],
            None,
            false,
        ),
    );

    assert_eq!(v.migrate_goals_and_plans().unwrap(), 2);
    assert_eq!(v.migrate_goals_and_plans().unwrap(), 0);
    let goal_id = GoalId::from(tracker_id.0);
    let goal = v.goal(goal_id).unwrap();
    assert_eq!(goal.area_id, first.id, "first area by sort order");
    assert_eq!(goal.title, "Walk");
    assert_eq!(goal.targets.len(), 1);
    assert_eq!(
        v.tracker(&Access::everything(), tracker_id).unwrap().purpose,
        Some(Purpose::Goal { id: goal_id })
    );
}

#[test]
fn with_no_areas_the_migration_makes_everyday() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let tracker_id = TrackerId::new();
    put_tracker(
        &v,
        old_tracker_json(
            tracker_id,
            "Walk",
            None,
            vec![Target::at_least(30.0, Period::Day)],
            None,
            false,
        ),
    );

    assert_eq!(v.migrate_goals_and_plans().unwrap(), 3, "the area, the goal and the tracker");
    assert_eq!(v.migrate_goals_and_plans().unwrap(), 0);
    let areas = v.areas().unwrap();
    assert_eq!(areas.len(), 1);
    assert_eq!(areas[0].name, "Everyday");
    let goal = v.goal(GoalId::from(tracker_id.0)).unwrap();
    assert_eq!(goal.area_id, areas[0].id);
    assert_eq!(goal.title, "Walk");
    assert_eq!(goal.targets.len(), 1);
}

#[test]
fn an_archived_tracker_is_migrated_to_a_dropped_goal() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let area = Area::new("Health");
    v.save_area(&area).unwrap();
    let tracker_id = TrackerId::new();
    put_tracker(
        &v,
        old_tracker_json(
            tracker_id,
            "Old runs",
            None,
            vec![Target::days(3, Period::Week)],
            None,
            true,
        ),
    );

    assert_eq!(v.migrate_goals_and_plans().unwrap(), 2);
    assert_eq!(v.migrate_goals_and_plans().unwrap(), 0);
    let goal = v.goal(GoalId::from(tracker_id.0)).unwrap();
    assert_eq!(goal.status, GoalStatus::Dropped);
    assert_eq!(goal.targets.len(), 1);
    assert!(v.tracker(&Access::everything(), tracker_id).unwrap().targets.is_empty());
}

#[test]
fn a_tracker_filed_to_a_goal_that_is_gone_gets_a_goal_of_its_own() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let area = Area::new("Health");
    v.save_area(&area).unwrap();
    let tracker_id = TrackerId::new();
    let missing_goal = GoalId::new();
    put_tracker(
        &v,
        old_tracker_json(
            tracker_id,
            "Walk",
            Some(Purpose::Goal { id: missing_goal }),
            vec![Target::at_least(30.0, Period::Day)],
            None,
            false,
        ),
    );

    assert_eq!(v.migrate_goals_and_plans().unwrap(), 2);
    let goal_id = GoalId::from(tracker_id.0);
    let goal = v.goal(goal_id).unwrap();
    assert_eq!(goal.area_id, area.id);
    assert_eq!(goal.targets.len(), 1);
    assert_eq!(
        v.tracker(&Access::everything(), tracker_id).unwrap().purpose,
        Some(Purpose::Goal { id: goal_id })
    );
}

#[test]
fn a_target_already_on_the_goal_is_not_added_twice_and_karma_moves_to_the_first_new_one() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let area = Area::new("Health");
    v.save_area(&area).unwrap();
    let goal_id = GoalId::new();
    let mut goal = Goal::new(area.id, "Run a marathon");
    goal.id = goal_id;
    let tracker_id = TrackerId::new();
    let repeated = Target::days(3, Period::Week);
    goal.targets =
        vec![jatayu_core::plan::GoalTarget { metric: tracker_id, target: repeated, karma: None }];
    v.with_store_writing(|s| s.purpose().unwrap().put_goal(&goal)).unwrap();
    let fresh = Target::at_least(60.0, Period::Week);
    put_tracker(
        &v,
        old_tracker_json(
            tracker_id,
            "Runs",
            Some(Purpose::Goal { id: goal_id }),
            vec![Target { tally: Tally::Days, ..repeated }, fresh],
            Some(4),
            false,
        ),
    );

    assert_eq!(v.migrate_goals_and_plans().unwrap(), 2, "the goal and the tracker changed");
    let goal = v.goal(goal_id).unwrap();
    assert_eq!(goal.targets.len(), 2, "the repeated target was skipped");
    assert_eq!(goal.targets[1].target, fresh);
    assert_eq!(goal.targets[1].karma, Some(4), "karma goes on the one that was appended");
    let tracker = v.tracker(&Access::everything(), tracker_id).unwrap();
    assert!(tracker.targets.is_empty());
    assert_eq!(tracker.karma, None);
}

#[test]
fn a_plan_note_that_is_gone_is_simply_cleared() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let area = Area::new("Health");
    v.save_area(&area).unwrap();
    let goal_id = GoalId::new();
    let drive = json!({
        "since": "2026-01-02",
        "stage": "underWay",
        "rhythm": "Mornings",
        "planNoteId": jatayu_core::id::NoteId::new()
    });
    put_goal(&v, old_goal_json(goal_id, area.id, "Run a marathon", Some(drive)));
    assert!(v.migrate_goals_and_plans().unwrap() >= 1);
    let plan = v.goal(goal_id).unwrap().plan.unwrap();
    assert_eq!(plan.legacy_note_id, None);
    assert_eq!(plan.guardrails, "Mornings");
    assert!(plan.prose.is_empty());
}

/// "A drink" at -20 with no target costs on every day one is logged. There
/// is no target for its karma to move onto, so the migration leaves it on
/// the tracker, where scoring still reads it.
#[test]
fn karma_on_a_tracker_with_no_targets_stays_where_scoring_reads_it() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let tracker_id = TrackerId::new();
    put_tracker(&v, old_tracker_json(tracker_id, "A drink", None, Vec::new(), Some(-20), false));

    assert_eq!(v.migrate_goals_and_plans().unwrap(), 0, "nothing to move");
    assert_eq!(v.tracker(&Access::everything(), tracker_id).unwrap().karma, Some(-20));
    let views = jatayu_core::karma::habit_views(&v.trackers(&Access::everything()).unwrap(), &[]);
    let view = views.iter().find(|h| h.tracker.id == tracker_id).unwrap();
    assert_eq!(view.points(), -20);
}
