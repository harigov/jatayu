//! Sessions gone through step by step, through the tools a model has.

use super::support::{call, call_err, ctx, vault};
use jatayu_assistant::tools::{self, Domain};
use jatayu_core::Vault;
use serde_json::{Value, json};

/// A vault whose weights are said in kilograms, whatever zone the test runs in.
fn lifter(dir: &std::path::Path) -> Vault {
    let v = vault(dir);
    let mut settings = v.health_settings().unwrap();
    settings.units.weight = "kg".into();
    v.save_health_settings(&settings).unwrap();
    v
}

#[test]
fn a_list_written_now_is_gone_through_step_by_step() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());

    let started = call(
        &v,
        "start_session",
        json!({
            "name": "Descale the coffee machine",
            "steps": [{ "what": "Fill with descaler" }, { "what": "Run it through" }],
        }),
    );
    assert_eq!(started["current"], "Fill with descaler");
    assert_eq!(started["next"], "Run it through");

    let moved = call(&v, "session_step", json!({ "action": "done" }));
    assert_eq!(moved["current"], "Run it through");
    assert_eq!(moved["done"], 1);

    let back = call(&v, "session_step", json!({ "action": "undo" }));
    assert_eq!(back["current"], "Fill with descaler");

    let now = call(&v, "current_session", json!({}));
    assert_eq!(now["count"], 1);
    assert_eq!(now["to_come"].as_array().unwrap().len(), 2);

    let err = call_err(&v, "session_step", json!({ "action": "done", "reps": 3 }));
    assert!(err.contains("not a set"), "{err}");

    let ended = call(&v, "session_step", json!({ "action": "finish" }));
    assert_eq!(ended["state"], "finished");
    assert_eq!(call(&v, "current_session", json!({}))["count"], 0);
}

#[test]
fn a_workout_is_done_set_by_set_and_changed_for_today() {
    let dir = tempfile::tempdir().unwrap();
    let v = lifter(dir.path());

    let started = call(&v, "start_session", json!({ "session": "5x5 strength" }));
    assert_eq!(started["current"], "Squat, set 1 of 5: 20 kg × 5 reps");

    // Done ends the set; reps said during the rest are of the set after it.
    call(&v, "session_step", json!({ "action": "done" }));
    let second = call(&v, "session_step", json!({ "action": "done", "reps": 4 }));
    assert_eq!(second["done"], 2);
    let now = call(&v, "current_session", json!({}));
    assert_eq!(now["done_so_far"][1], "Squat, set 2 of 5: 20 kg × 4 reps");

    let changed = call(
        &v,
        "change_session",
        json!({ "exercises": [{ "name": "squat", "sets": 3, "weight": 15 }] }),
    );
    assert_eq!(changed["changed"], true);
    let now = call(&v, "current_session", json!({}));
    assert_eq!(
        now["exercises"],
        json!([{ "name": "Squat", "sets": 3, "sets_left": 1, "each": "15 kg × 5 reps" }])
    );

    // The saved one is as it was.
    let squat = &v.health_settings().unwrap().routines[0].items[0];
    assert_eq!((squat.sets, squat.weight_kg), (5, Some(20.0)));
}

#[test]
fn a_saved_session_is_started_by_name_and_keeps_its_question() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());

    let saved = call(
        &v,
        "save_session",
        json!({
            "name": "Evening",
            "kind": "wind_down",
            "steps": [{ "what": "Dim the lights" }, { "what": "One line", "journal": true }],
        }),
    );
    let err =
        call_err(&v, "save_session", json!({ "name": "evening", "steps": [{ "what": "Read" }] }));
    assert!(err.contains(saved["id"].as_str().unwrap()), "{err}");

    call(&v, "save_session", json!({ "session": "Evening", "steps": [{ "what": "One line" }] }));
    let kept = v.saved_sessions().unwrap();
    assert_eq!(kept[0].steps.len(), 1);
    assert!(kept[0].steps[0].ask.is_some());

    let listed = call(&v, "list_sessions", json!({}));
    assert_eq!(listed["saved"][0]["name"], "Evening");
    // What replaces every step can be read first, and written back as it is.
    let read = call(&v, "list_sessions", json!({ "session": "evening" }));
    assert_eq!(read["steps"], json!([{ "what": "One line", "journal": true }]));
    call(
        &v,
        "save_session",
        json!({ "session": read["session"], "kind": read["kind"], "steps": read["steps"] }),
    );
    let same = v.saved_sessions().unwrap();
    assert_eq!((&same[0].steps, same[0].look), (&kept[0].steps, kept[0].look));
    let started = call(&v, "start_session", json!({ "session": listed["saved"][0]["session"] }));
    assert_eq!(started["name"], "Evening");

    let task = call(&v, "create_task", json!({ "title": "Wind down", "starts": "evening" }));
    let task = v.task(task["id"].as_str().unwrap().parse().unwrap()).unwrap();
    assert!(task.starts.is_some());
}

#[test]
fn a_heavy_lift_is_warmed_up_for_in_the_unit_they_lift_in() {
    let dir = tempfile::tempdir().unwrap();
    let v = lifter(dir.path());
    let mut settings = v.health_settings().unwrap();
    settings.units.lifting = Some("lb".into());
    v.save_health_settings(&settings).unwrap();
    call(&v, "start_session", json!({ "session": "5x5 strength" }));

    // The weight is said in pounds, which they lift in, not weigh in.
    let squat = json!({ "name": "squat", "sets": 3, "weight": 135 });
    let changed = call(&v, "change_session", json!({ "exercises": [squat.clone()] }));
    assert_eq!(changed["changed"], true);
    let now = call(&v, "current_session", json!({}));
    assert_eq!(now["current"], "Squat, warm-up set 1 of 3: 45 lb × 5 reps");
    let row = &now["exercises"][0];
    assert_eq!((&row["sets"], &row["warm_up_sets_left"]), (&json!(3), &json!(3)));
    assert_eq!(row["each"], "135 lb × 5 reps");
    assert!(now["how_it_is_done"].as_array().unwrap().len() > 1, "{now}");

    // Straight to it.
    let mut none = squat;
    none["warm_up_sets"] = json!(0);
    call(&v, "change_session", json!({ "exercises": [none] }));
    let now = call(&v, "current_session", json!({}));
    assert_eq!(now["current"], "Squat, set 1 of 3: 135 lb × 5 reps");

    // The unit alone, which leaves the sets as they are.
    let changed = call(&v, "change_session", json!({ "unit": "kg" }));
    assert_eq!((&changed["changed"], &changed["unit"]), (&json!(true), &json!("kg")));
    assert!(changed.get("note").is_none(), "it is not for this time only: {changed}");
    assert_eq!(changed["current"], "Squat, set 1 of 3: 61.23 kg × 5 reps");
    assert_eq!(v.health_settings().unwrap().units.lifting_unit(), "kg");
    let bad = tools::dispatch(&ctx(&v), "change_session", &json!({ "unit": "stone" }));
    assert!(bad.is_err());

    // During a break, it stays one.
    call(&v, "session_step", json!({ "action": "pause" }));
    call(&v, "change_session", json!({ "unit": "lb" }));
    assert!(v.open_sittings().unwrap()[0].paused_at.is_some());
}

#[test]
fn stretches_are_timed_and_said_by_their_side() {
    let dir = tempfile::tempdir().unwrap();
    let v = lifter(dir.path());
    call(&v, "start_session", json!({ "session": "Stretch" }));
    let now = call(&v, "current_session", json!({}));
    assert_eq!((&now["kind"], &now["current"]), (&json!("stretch"), &json!("Cat stretch: 30 s")));
    call(&v, "session_step", json!({ "action": "done" }));
    let moved = call(&v, "session_step", json!({ "action": "done" }));
    assert_eq!(moved["current"], "Kneeling hip flexor, left side: 30 s");
    assert_eq!(moved["next"], "Kneeling hip flexor, right side: 30 s");

    // One added by name is held for each side too.
    let rows = json!([{ "name": "Hamstring stretch", "sets": 1 }]);
    call(&v, "change_session", json!({ "exercises": rows }));
    let now = call(&v, "current_session", json!({}));
    assert_eq!(now["current"], "Hamstring stretch, left side: 30 s");
}

/// A caller kept from Health is not told what a workout holds, and cannot
/// start one.
#[test]
fn a_workout_is_only_a_workout_without_health() {
    let dir = tempfile::tempdir().unwrap();
    let v = lifter(dir.path());
    call(&v, "start_session", json!({ "session": "5x5 strength" }));

    let withheld = [Domain::Health];
    let without = ctx(&v).with_withheld(&withheld);
    let run = |name: &str, args: Value| tools::dispatch(&without, name, &args);

    let now = run("current_session", json!({})).unwrap();
    assert_eq!(now["name"], "a workout");
    assert!(now.get("current").is_none(), "{now}");
    let listed = run("list_sessions", json!({})).unwrap().to_string();
    assert!(!listed.contains("Squat") && !listed.contains("Workout A"), "{listed}");
    assert!(run("session_step", json!({ "action": "done" })).is_err());
    assert!(run("start_session", json!({ "session": "Workout B" })).is_err());
}

/// The session tools go with tasks, but an answer goes in the journal.
#[test]
fn nothing_is_written_in_a_journal_that_is_not_shared() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let withheld = [Domain::Journals];
    let without = ctx(&v).with_withheld(&withheld);
    let run = |name: &str, args: Value| tools::dispatch(&without, name, &args);

    let steps = json!([{ "what": "One line", "journal": true }]);
    let err = run("start_session", json!({ "name": "Evening", "steps": steps })).unwrap_err();
    assert!(err.to_string().contains("journal"), "{err}");
    assert!(run("save_session", json!({ "name": "Evening", "steps": steps })).is_err());

    // One of their own can be gone through, and not answered.
    call(&v, "start_session", json!({ "name": "Evening", "steps": steps }));
    assert!(run("session_step", json!({ "action": "done", "note": "Hello" })).is_err());
    assert!(run("session_step", json!({ "action": "skip" })).is_ok());
}
