//! The rules of a session, and the fixture that holds the interface's copy of
//! them to the same answers.

use jiff::{SignedDuration, Timestamp};
use serde::{Deserialize, Serialize};

use super::*;
use crate::health::training;
use crate::health::{ExerciseLog, ExercisePlan, SetKind, WorkSet, Workout};

fn t(seconds: i64) -> Timestamp {
    "2026-12-28T18:00:00Z".parse::<Timestamp>().unwrap() + SignedDuration::from_secs(seconds)
}

fn sets(name: &str, exercise: &str, sets: u32, reps: u32, weight: f64) -> Planned {
    Planned::Sets {
        name: name.into(),
        exercise: exercise.into(),
        measure: Measure::WeightReps,
        planned: PlannedSets {
            sets,
            reps: Some(reps),
            weight_kg: Some(weight),
            ..PlannedSets::default()
        },
        rest_seconds: 180,
        ramp: None,
        stretch: false,
        sides: false,
        why: None,
    }
}

fn begun(name: &str, look: SessionLook, plan: Vec<Planned>) -> Sitting {
    let mut sitting = Blueprint {
        name: name.into(),
        look,
        from: SittingFrom::Workout { id: "a".into() },
        goal_id: None,
        task_id: None,
        activity: None,
        plan,
    }
    .sitting(t(0));
    sitting.id = "01234567-89ab-cdef-0123-456789abcdef".parse().unwrap();
    sitting.begin(t(0));
    sitting
}

/// Three sets of squats, then two of rows.
fn workout() -> Sitting {
    begun(
        "Workout A",
        SessionLook::Workout,
        vec![
            sets("Squat", "Barbell_Squat", 3, 5, 80.0),
            sets("Barbell row", "Bent_Over_Barbell_Row", 2, 5, 50.0),
        ],
    )
}

/// The same, warmed up to on a bar.
fn warmed(name: &str, exercise: &str, sets: u32, weight: f64) -> Planned {
    Planned::Sets {
        name: name.into(),
        exercise: exercise.into(),
        measure: Measure::WeightReps,
        planned: PlannedSets {
            sets,
            reps: Some(5),
            weight_kg: Some(weight),
            ..PlannedSets::default()
        },
        rest_seconds: 180,
        ramp: Some(Ramp { bar: true, ..Ramp::default() }),
        stretch: false,
        sides: false,
        why: None,
    }
}

/// Two sets of squats at 60 kg with three on the way to it, and one of presses.
fn warmed_up() -> Sitting {
    let plan = vec![warmed("Squat", "Barbell_Squat", 2, 60.0), sets("Press", "Press", 1, 5, 30.0)];
    begun("Workout A", SessionLook::Workout, plan)
}

/// The same without its warm-up.
fn workout_unwarmed() -> Sitting {
    let mut sitting = warmed_up();
    let mut change = as_it_is(&sitting);
    change.exercises[0].warmup_sets = Some(0);
    assert!(sitting.change(&change, t(0)));
    sitting
}

fn hold(name: &str, sets: u32, seconds: u32) -> Planned {
    Planned::Sets {
        name: name.into(),
        exercise: String::new(),
        measure: Measure::Time,
        planned: PlannedSets { sets, seconds: Some(seconds), ..PlannedSets::default() },
        rest_seconds: 0,
        ramp: None,
        stretch: true,
        sides: sets == 2,
        why: None,
    }
}

/// A child's pose, then a calf stretch on each side.
fn stretches() -> Sitting {
    let plan = vec![hold("Child’s pose", 1, 40), hold("Calf stretch", 2, 30)];
    begun("Stretch", SessionLook::Stretch, plan)
}

fn saved(what: &str, minutes: u32) -> SavedStep {
    SavedStep {
        what: what.into(),
        seconds: (minutes > 0).then_some(minutes * 60),
        ..SavedStep::default()
    }
}

fn focus() -> Sitting {
    let steps = [saved("Focus", 25), SavedStep { rest: true, ..saved("Break", 5) }];
    begun("Focus", SessionLook::Focus, steps_of(&steps, 3))
}

fn wind_down() -> Sitting {
    let steps = [
        saved("Dim the lights", 0),
        saved("Breathe slowly", 5),
        SavedStep { ask: Some(StepAsk::Journal), ..saved("One line in the journal", 0) },
        saved("Read something quiet", 10),
    ];
    begun("Wind down", SessionLook::WindDown, steps_of(&steps, 1))
}

/// Press things in turn, each with an id of its own.
struct Hand {
    sitting: Sitting,
    presses: u32,
}

impl Hand {
    fn on(sitting: Sitting) -> Self {
        Self { sitting, presses: 0 }
    }
    fn press(&mut self, at: i64, act: Act) -> bool {
        self.presses += 1;
        self.sitting.act(&StampedAct::new(format!("op{}", self.presses), t(at), act))
    }
    fn done(&mut self, at: i64) -> bool {
        let step = self.sitting.current.unwrap();
        self.press(at, Act::Done { step, did: None })
    }
    fn reps(&mut self, at: i64, reps: u32) -> bool {
        let step = self.sitting.current.unwrap();
        self.press(at, Act::Done { step, did: Some(Did { reps: Some(reps), ..Did::default() }) })
    }
    fn at(&self) -> (&str, StepKind, u32) {
        let step = self.sitting.current_step().unwrap();
        (step.what.as_str(), step.kind, step.n)
    }
}

/// What a [`TodayChange`] that changes nothing would say.
fn as_it_is(sitting: &Sitting) -> TodayChange {
    TodayChange {
        exercises: sitting.exercises_today(),
        steps: sitting
            .steps
            .iter()
            .filter(|s| s.waiting())
            .map(|s| TodayStep {
                id: Some(s.id),
                what: s.what.clone(),
                how: s.how.clone(),
                seconds: s.seconds,
                rest: s.is_rest(),
                ask: s.ask.clone(),
            })
            .collect(),
        pounds: None,
    }
}

#[test]
fn a_rest_comes_between_sets_and_not_after_the_last() {
    let s = workout();
    let kinds: Vec<_> = s.steps.iter().map(|s| (s.kind, s.exercise.unwrap(), s.n)).collect();
    use StepKind::{Rest, Set};
    assert_eq!(
        kinds,
        [
            (Set, 1, 1),
            (Rest, 1, 1),
            (Set, 1, 2),
            (Rest, 1, 1),
            (Set, 1, 3),
            (Set, 2, 1),
            (Rest, 2, 1),
            (Set, 2, 2),
        ]
    );
    assert_eq!(s.current, Some(s.steps[0].id));
    assert!(s.clock.is_none());
}

#[test]
fn a_whole_workout_goes_through_in_order_and_ends_with_nothing_to_do() {
    let mut hand = Hand::on(workout());
    assert!(hand.done(60));
    assert_eq!(hand.at(), ("Rest", StepKind::Rest, 1));
    assert_eq!(hand.sitting.clock.unwrap().ends_at, t(240));
    // The rest runs out by itself, and the next press lands on the next set.
    assert!(hand.sitting.settle(t(300)));
    assert_eq!(hand.at(), ("Squat", StepKind::Set, 2));
    assert!(hand.done(330));
    assert!(hand.done(400), "enough of the rest");
    assert!(hand.reps(450, 4));
    assert_eq!(hand.at(), ("Barbell row", StepKind::Set, 1));
    hand.done(500);
    hand.sitting.settle(t(9000));
    hand.done(9000);
    assert_eq!(hand.sitting.current, None);
    assert!(hand.sitting.clock.is_none());
    assert!(hand.sitting.all_done());
    assert_eq!(hand.sitting.done(), 5);
    let third = hand.sitting.steps.iter().filter(|s| s.kind == StepKind::Set).nth(2).unwrap();
    assert_eq!(third.did.as_ref().unwrap().reps, Some(4));
    assert!(hand.press(9100, Act::Finish { effort: Some(14), felt: " Heavy. ".into() }));
    assert_eq!(hand.sitting.outcome, Some(Outcome::Finished));
    assert_eq!((hand.sitting.effort, hand.sitting.felt.as_str()), (Some(10), "Heavy."));
    assert!(!hand.press(9200, Act::Undo), "it is over");
}

#[test]
fn a_press_sent_twice_counts_once_and_a_late_one_is_now() {
    let mut s = workout();
    let press = StampedAct::new("a", t(60), Act::Done { step: 1, did: None });
    assert!(s.act(&press));
    let after = s.clone();
    assert!(!s.act(&press));
    assert_eq!(s, after);
    // From a phone whose clock is behind.
    assert!(s.act(&StampedAct::new("b", t(10), Act::Done { step: 2, did: None })));
    assert_eq!(s.step(2).unwrap().at, Some(t(60)));
    assert_eq!(s.last_at, t(60));
}

#[test]
fn a_press_on_the_wrong_step_changes_nothing() {
    let mut hand = Hand::on(workout());
    hand.done(60);
    let before = hand.sitting.clone();
    assert!(!hand.press(61, Act::Done { step: 1, did: None }), "done already");
    assert!(!hand.press(62, Act::Done { step: 4, did: None }), "a rest not come to");
    assert!(!hand.press(63, Act::Done { step: 99, did: None }), "no such step");
    assert!(!hand.press(64, Act::Skip { step: 1 }));
    assert_eq!(hand.sitting.steps, before.steps);
    assert_eq!(hand.sitting.rev, before.rev);
}

#[test]
fn skipping_a_set_skips_the_rest_after_it_and_can_be_come_back_to() {
    let mut hand = Hand::on(workout());
    assert!(hand.press(10, Act::Skip { step: 1 }));
    assert_eq!(hand.at(), ("Squat", StepKind::Set, 2));
    assert!(hand.press(20, Act::Jump { step: 1 }));
    assert_eq!(hand.at(), ("Squat", StepKind::Set, 1));
    hand.done(30);
    assert_eq!(hand.at(), ("Squat", StepKind::Set, 2), "its rest was skipped with it");
}

#[test]
fn what_is_left_behind_is_come_back_to() {
    let mut hand = Hand::on(workout());
    let row = hand.sitting.steps[5].id;
    assert!(hand.press(10, Act::Jump { step: row }));
    hand.done(20);
    hand.done(30);
    hand.done(40);
    assert_eq!(hand.at(), ("Squat", StepKind::Set, 1));
}

#[test]
fn undo_goes_back_to_the_set_with_its_rest_to_come_again() {
    let mut hand = Hand::on(workout());
    hand.reps(60, 3);
    hand.done(100);
    assert!(hand.press(110, Act::Undo));
    assert_eq!(hand.at(), ("Squat", StepKind::Set, 1));
    let first = &hand.sitting.steps[0];
    assert!(first.did.is_none() && first.waiting() && hand.sitting.steps[1].waiting());
    assert!(!hand.press(120, Act::Undo), "nothing before it");
    hand.done(130);
    assert_eq!(hand.at(), ("Rest", StepKind::Rest, 1));
}

#[test]
fn another_weight_on_the_bar_stays_on_it() {
    let mut hand = Hand::on(workout());
    let lighter = Did { weight_kg: Some(70.0), ..Did::default() };
    hand.press(60, Act::Done { step: 1, did: Some(lighter) });
    let asked = |s: &Sitting, i: usize| s.steps[i].amount.unwrap().weight_kg;
    assert_eq!(asked(&hand.sitting, 2), Some(70.0));
    assert_eq!(asked(&hand.sitting, 5), Some(50.0), "another exercise, another bar");
    assert!(hand.sitting.exercises[0].eased);
    hand.press(61, Act::Undo);
    assert_eq!(asked(&hand.sitting, 2), Some(80.0));
    assert!(!hand.sitting.exercises[0].eased);
}

#[test]
fn undo_keeps_a_weight_chosen_for_today_since() {
    let mut hand = Hand::on(workout());
    hand.done(60);
    let mut change = as_it_is(&hand.sitting);
    change.exercises[0].weight_kg = Some(60.0);
    hand.press(70, Act::Change { change });
    hand.press(80, Act::Undo);
    let asked: Vec<_> =
        hand.sitting.steps[..5].iter().filter_map(|s| s.amount?.weight_kg).collect();
    assert_eq!(asked, [60.0; 3], "the one taken back is lighter too");
    assert!(hand.sitting.exercises[0].eased);
}

#[test]
fn one_done_out_of_turn_leaves_the_session_where_it_is() {
    let mut hand = Hand::on(workout());
    hand.press(10, Act::Skip { step: 1 });
    hand.done(20);
    let rest = hand.sitting.clock;
    assert_eq!(hand.at(), ("Rest", StepKind::Rest, 1));
    // The skipped set, done after all: heard late from a phone.
    let lighter = Did { weight_kg: Some(40.0), ..Did::default() };
    assert!(hand.press(30, Act::Done { step: 1, did: Some(lighter) }));
    assert_eq!((hand.at(), hand.sitting.clock), (("Rest", StepKind::Rest, 1), rest));
    assert_eq!(hand.sitting.steps[4].amount.unwrap().weight_kg, Some(80.0));
    // The one straight after the rest ends it, as ever.
    let next = hand.sitting.steps[4].id;
    assert!(hand.press(40, Act::Done { step: next, did: None }));
    assert_eq!(hand.sitting.step(4).unwrap().at, Some(t(40)));
    // More time meant for a clock that is not running any more.
    let clock = hand.sitting.clock;
    assert!(!hand.press(50, Act::More { seconds: 30, step: Some(2) }));
    assert_eq!(hand.sitting.clock, clock);
}

#[test]
fn a_press_that_does_nothing_leaves_a_pause_alone() {
    let mut hand = Hand::on(workout());
    hand.done(60);
    hand.press(100, Act::Pause);
    let before = hand.sitting.clone();
    assert!(!hand.press(700, Act::Done { step: 1, did: None }), "done already");
    assert!(!hand.press(700, Act::Skip { step: 1 }));
    let after = Sitting { ops: before.ops.clone(), ..hand.sitting.clone() };
    assert_eq!(after, before);
}

#[test]
fn presses_that_come_after_it_was_ended_take_it_up_again() {
    let mut s = workout();
    s.end(Outcome::Closed, t(0));
    let done =
        |op: &str, at: i64, step: u32| StampedAct::new(op, t(at), Act::Done { step, did: None });
    assert!(!s.clone().act(&done("a", 4 * 3600, 1)), "another day");
    assert!(!s.clone().act(&done("a", 60, 99)));
    assert!(s.act(&done("a", 60, 1)));
    assert!(s.is_open() && s.ended_at.is_none());
    assert!(s.act(&done("b", 300, 3)));
    assert_eq!((s.done(), s.last_at), (2, t(300)));
    assert!(s.act(&StampedAct::new(
        "c",
        t(400),
        Act::Finish { effort: Some(7), felt: String::new() }
    )));
    assert_eq!((s.outcome, s.ended_at), (Some(Outcome::Finished), Some(t(400))));
    assert!(!s.act(&done("d", 500, 5)), "somebody finished it");
}

#[test]
fn numbers_that_could_not_be_are_not_taken() {
    let mut hand = Hand::on(workout());
    let mut change = as_it_is(&hand.sitting);
    change.exercises[0].weight_kg = Some(1e300);
    hand.press(10, Act::Change { change });
    assert_eq!(hand.sitting.steps[0].amount.unwrap().weight_kg, None);
    hand.done(20);
    hand.press(30, Act::More { seconds: i32::MAX, step: None });
    let clock = hand.sitting.clock.unwrap();
    assert_eq!((clock.ends_at, clock.seconds), (t(20 + 8 * 3600), 8 * 3600));
}

#[test]
fn a_pause_holds_the_clock_and_is_not_counted() {
    let mut hand = Hand::on(workout());
    hand.done(60);
    assert!(hand.press(100, Act::Pause));
    assert!(!hand.press(110, Act::Pause));
    assert!(!hand.sitting.settle(t(5000)), "a rest does not run out while paused");
    assert!(hand.press(1100, Act::Resume));
    assert_eq!(hand.sitting.clock.unwrap().ends_at, t(1240));
    assert_eq!(hand.sitting.seconds(t(1100)), 100);
    // A lock screen counts up from here, with nothing to take off it.
    let shown = cards(&hand.sitting, t(1100), false, false, true);
    assert_eq!(shown.started_at, t(1000));
    // Anything else pressed goes on with it.
    hand.press(1110, Act::Pause);
    hand.press(1210, Act::More { seconds: 30, step: None });
    assert!(hand.sitting.paused_at.is_none());
    assert_eq!(hand.sitting.clock.unwrap().ends_at, t(1370));
}

#[test]
fn a_rest_can_be_made_longer_or_shorter() {
    let mut hand = Hand::on(workout());
    hand.done(0);
    hand.press(10, Act::More { seconds: 30, step: None });
    let clock = hand.sitting.clock.unwrap();
    assert_eq!((clock.ends_at, clock.seconds), (t(210), 210));
    assert!(hand.press(200, Act::More { seconds: -30, step: None }));
    assert_eq!(hand.at(), ("Squat", StepKind::Set, 2), "less than was left of it ends it");
}

#[test]
fn minutes_added_to_a_clock_stay_on_it_when_the_rest_is_changed() {
    let mut hand = Hand::on(wind_down());
    hand.done(0);
    let step = hand.sitting.current;
    hand.press(10, Act::More { seconds: 60, step });
    let mut change = as_it_is(&hand.sitting);
    change.steps.pop();
    assert!(hand.press(20, Act::Change { change: change.clone() }));
    assert_eq!(hand.sitting.clock.unwrap().ends_at, t(360));
    // Its own time changed, the clock is that; with none, there is no clock.
    change.steps[0].seconds = Some(90);
    hand.press(30, Act::Change { change: change.clone() });
    assert_eq!(hand.sitting.clock.unwrap().ends_at, t(90));
    change.steps[0].seconds = None;
    hand.press(40, Act::Change { change });
    assert_eq!((hand.sitting.current, hand.sitting.clock), (step, None));
}

#[test]
fn with_everything_done_it_was_over_then() {
    let mut hand = Hand::on(workout());
    let mut at = 0;
    while hand.sitting.current.is_some() {
        at += 60;
        hand.done(at);
    }
    assert!(!hand.press(at + 10, Act::Pause), "nothing is running");
    assert_eq!(hand.sitting.seconds(t(at + 7200)), at);
    hand.press(at + 7200, Act::Finish { effort: None, felt: String::new() });
    assert_eq!(hand.sitting.ended_at, Some(t(at)));
    // Left with something still to do, it went on until it was stopped.
    let mut hand = Hand::on(workout());
    hand.done(60);
    hand.press(600, Act::Finish { effort: None, felt: String::new() });
    assert_eq!(hand.sitting.ended_at, Some(t(600)));
}

#[test]
fn done_with_a_clock_is_the_end_of_it() {
    let mut hand =
        Hand::on(begun("Letter", SessionLook::Clock, vec![one_step("Letter", "", None)]));
    assert!(hand.done(1500));
    assert_eq!(hand.sitting.outcome, Some(Outcome::Finished));
    assert_eq!(hand.sitting.ended_at, Some(t(1500)));
}

#[test]
fn a_hold_waits_to_be_started_and_is_as_long_as_it_was_held() {
    let plank = Planned::Sets {
        name: "Plank".into(),
        exercise: "Plank".into(),
        measure: Measure::Time,
        planned: PlannedSets { sets: 2, seconds: Some(60), ..PlannedSets::default() },
        rest_seconds: 60,
        ramp: None,
        stretch: false,
        sides: false,
        why: None,
    };
    let mut hand = Hand::on(begun("Core", SessionLook::Workout, vec![plank]));
    assert!(hand.sitting.clock.is_none());
    assert!(hand.press(10, Act::Clock { step: 1 }));
    assert!(!hand.sitting.settle(t(500)), "only a rest ends by itself");
    hand.done(55);
    assert_eq!(hand.sitting.steps[0].did.as_ref().unwrap().seconds, Some(45));
    hand.done(60);
    hand.done(200);
    let last = hand.sitting.steps[2].did.as_ref().unwrap();
    assert_eq!(last.seconds, Some(60), "done without the clock: as asked");
}

/// What is on the bar, warm-ups told by a `w`: "w20 w35 w47.5 60 60".
fn bar(sitting: &Sitting, exercise: u32) -> String {
    let words: Vec<String> = sitting
        .steps
        .iter()
        .filter(|s| s.exercise == Some(exercise) && s.kind == StepKind::Set)
        .map(|s| {
            let kg = s.amount.unwrap().weight_kg.unwrap();
            format!("{}{}", if s.warmup { "w" } else { "" }, (kg * 10.0).round() / 10.0)
        })
        .collect();
    words.join(" ")
}

#[test]
fn a_set_is_warmed_up_to_and_numbered_apart_from_its_warm_up() {
    let s = warmed_up();
    assert_eq!(bar(&s, 1), "w20 w35 w47.5 60 60");
    let first: Vec<_> = s.steps[..8].iter().map(|s| (s.kind, s.warmup, s.n, s.of)).collect();
    use StepKind::{Rest, Set};
    assert_eq!(
        first,
        [
            (Set, true, 1, 3),
            (Rest, true, 1, 1),
            (Set, true, 2, 3),
            (Rest, true, 1, 1),
            (Set, true, 3, 3),
            (Rest, true, 1, 1),
            (Set, false, 1, 2),
            (Rest, false, 1, 1),
        ]
    );
    assert_eq!(s.steps[1].seconds, Some(60), "a light set is not rested from for long");
    assert_eq!(s.steps[7].seconds, Some(180));
}

#[test]
fn what_is_lifted_to_warm_up_says_nothing_of_the_sets_after_it() {
    let mut hand = Hand::on(warmed_up());
    let light = Did { weight_kg: Some(40.0), reps: Some(8), ..Did::default() };
    assert!(hand.press(10, Act::Done { step: 1, did: Some(light) }));
    hand.done(20);
    assert_eq!(bar(&hand.sitting, 1), "w20 w35 w47.5 60 60");
    assert_eq!(hand.sitting.steps[2].amount.unwrap().weight_kg, Some(35.0));
    assert!(!hand.sitting.exercises[0].eased);
}

#[test]
fn a_set_that_counts_is_the_end_of_the_warm_up() {
    let working = |s: &Sitting| s.steps.iter().find(|s| s.is_working_set()).unwrap().id;
    let left = |s: &Sitting| s.steps.iter().filter(|s| s.warmup && s.waiting()).count();
    // Gone straight to.
    let mut hand = Hand::on(warmed_up());
    let first = working(&hand.sitting);
    assert!(hand.press(10, Act::Jump { step: first }));
    assert_eq!((hand.sitting.current, left(&hand.sitting)), (Some(first), 0));
    // And with the rest of it done, everything is.
    for at in 1..=8 {
        if hand.sitting.current.is_some() {
            hand.done(10 + at * 200);
        }
    }
    assert!(hand.sitting.current.is_none() && hand.sitting.all_done());
    // Ticked off in the list while a warm-up is under way: that one is finished.
    let mut hand = Hand::on(warmed_up());
    hand.press(10, Act::Done { step: first, did: None });
    assert_eq!(hand.sitting.current, Some(1));
    assert_eq!(left(&hand.sitting), 6);
    // With the last of them ticked off there is nothing to warm up for.
    let last = hand.sitting.steps.iter().rfind(|s| s.is_working_set() && s.exercise == Some(1));
    let last = last.unwrap().id;
    hand.press(20, Act::Done { step: last, did: None });
    assert_eq!(left(&hand.sitting), 0);
    assert!(hand.sitting.current.is_some_and(|now| now > last), "on to what comes next");
}

#[test]
fn a_lighter_bar_is_warmed_up_to_with_less() {
    let mut hand = Hand::on(warmed_up());
    let mut change = as_it_is(&hand.sitting);
    change.exercises[0].weight_kg = Some(27.5);
    assert!(hand.press(10, Act::Change { change: change.clone() }));
    assert_eq!(bar(&hand.sitting, 1), "w20 27.5 27.5");
    assert_eq!(hand.sitting.current, Some(1));
    change.exercises[0].weight_kg = Some(100.0);
    assert!(hand.press(20, Act::Change { change: change.clone() }));
    assert_eq!(bar(&hand.sitting, 1), "w20 w40 w60 w80 100 100");
    // With the warm-up behind them a heavier bar brings none of it back.
    let first = hand.sitting.steps.iter().find(|s| s.is_working_set()).unwrap().id;
    hand.press(30, Act::Jump { step: first });
    change.exercises[0].weight_kg = Some(140.0);
    assert!(hand.press(40, Act::Change { change }));
    assert_eq!(hand.sitting.current, Some(first));
    assert!(!hand.sitting.steps.iter().any(|s| s.warmup && s.waiting()));
}

#[test]
fn warm_up_sets_can_be_asked_for_and_done_without() {
    let mut hand = Hand::on(warmed_up());
    let mut change = as_it_is(&hand.sitting);
    change.exercises[0].warmup_sets = Some(0);
    assert!(hand.press(10, Act::Change { change: change.clone() }));
    assert_eq!(bar(&hand.sitting, 1), "60 60");
    // Asked for on the way to the first set, one comes before it.
    change.exercises[0].warmup_sets = Some(1);
    assert!(hand.press(20, Act::Change { change: change.clone() }));
    assert_eq!(bar(&hand.sitting, 1), "w35 60 60");
    assert!(hand.sitting.current_step().unwrap().warmup);
    // The same number again is no change, and the weight still counts.
    change.exercises[0].weight_kg = Some(80.0);
    assert!(hand.press(30, Act::Change { change: change.clone() }));
    assert_eq!(bar(&hand.sitting, 1), "w47.5 80 80");
    assert!(!hand.press(40, Act::Change { change: change.clone() }));
    // With a set done there is nothing left to warm up for.
    hand.done(50);
    hand.done(60);
    hand.done(70);
    change.exercises[0].warmup_sets = Some(3);
    hand.press(80, Act::Change { change });
    assert_eq!(bar(&hand.sitting, 1), "w47.5 80 80");
}

#[test]
fn other_plates_round_the_warm_up_and_leave_the_weight_alone() {
    let mut hand = Hand::on(warmed_up());
    hand.done(10);
    let mut change = as_it_is(&hand.sitting);
    change.pounds = Some(true);
    assert!(hand.press(20, Act::Change { change: change.clone() }));
    // 60 kg is 132.3 lb, warmed up to with 75 lb and 105 lb; the one done stays as it was.
    assert_eq!(bar(&hand.sitting, 1), "w20 w34 w47.6 60 60");
    assert!(!hand.press(30, Act::Change { change }), "they already are");
}

#[test]
fn switching_plates_never_changes_how_many_warm_ups_there_are() {
    for floor in [false, true] {
        for step in 0..=80 {
            let weight = 20.0 + 2.5 * f64::from(step);
            let of = |pounds| {
                let ramp = Ramp { bar: true, floor, pounds, ..Ramp::default() };
                ramp.warm_ups(&Amount { weight_kg: Some(weight), ..Amount::default() }).len()
            };
            assert_eq!(of(false), of(true), "{weight} kg, from the floor: {floor}");
        }
    }
}

/// A goal's session as it is written: something to get warm, a lift, a leg
/// swing, another lift, and a foam roll.
fn mixed() -> Sitting {
    let one = |what: &str, minutes: u32| steps_of(&[saved(what, minutes)], 1);
    let mut plan = one("Easy bike", 10);
    plan.push(warmed("Squat", "Barbell_Squat", 2, 60.0));
    plan.extend(one("Leg swings", 1));
    plan.push(sets("Press", "Press", 1, 5, 30.0));
    plan.extend(one("Foam roll", 5));
    begun("Session", SessionLook::Workout, plan)
}

#[test]
fn what_is_no_exercise_stays_where_it_is_when_the_exercises_change() {
    let whats = |s: &Sitting| -> Vec<String> {
        let mut out: Vec<String> = s.work().map(|s| s.what.clone()).collect();
        out.dedup();
        out
    };
    let mut hand = Hand::on(mixed());
    hand.done(10);
    let before = whats(&hand.sitting);
    assert_eq!(before, ["Easy bike", "Squat", "Leg swings", "Press", "Foam roll"]);
    let mut change = as_it_is(&hand.sitting);
    change.pounds = Some(true);
    assert!(hand.press(20, Act::Change { change }));
    assert_eq!(whats(&hand.sitting), before);
    assert_eq!(hand.sitting.done(), 1, "and what is done is still done");
    // Put the other way round, each goes with the exercise it came after.
    let mut change = as_it_is(&hand.sitting);
    change.exercises.swap(0, 1);
    assert!(hand.press(30, Act::Change { change }));
    let turned = ["Easy bike", "Press", "Foam roll", "Squat", "Leg swings"];
    assert_eq!(whats(&hand.sitting), turned);
    // With its exercise gone, after the one before that.
    let mut change = as_it_is(&hand.sitting);
    change.exercises.remove(1);
    assert!(hand.press(40, Act::Change { change }));
    assert_eq!(whats(&hand.sitting), ["Easy bike", "Press", "Foam roll", "Leg swings"]);
}

#[test]
fn a_lift_added_after_a_stretch_is_rested_from() {
    let plan = vec![sets("Squat", "Barbell_Squat", 2, 5, 60.0), hold("Calf stretch", 2, 30)];
    let mut hand = Hand::on(begun("Workout A", SessionLook::Workout, plan));
    let mut change = as_it_is(&hand.sitting);
    change.pounds = Some(true);
    change.exercises.push(TodayExercise {
        name: "Bench press".into(),
        sets: 3,
        warmup_sets: Some(1),
        reps: Some(5),
        weight_kg: Some(61.235),
        ..TodayExercise::default()
    });
    assert!(hand.press(10, Act::Change { change }));
    let bench = hand.sitting.exercises.last().unwrap();
    assert_eq!((bench.rest_seconds, bench.ramp.unwrap().pounds), (180, true));
    let rests = |s: &&Step| s.exercise == Some(bench.id) && s.is_rest();
    assert_eq!(hand.sitting.steps.iter().filter(rests).count(), 3);
}

#[test]
fn a_warm_up_left_out_can_be_taken_back() {
    let mut hand = Hand::on(warmed_up());
    let first = hand.sitting.steps.iter().find(|s| s.is_working_set()).unwrap().id;
    let ahead = |s: &Sitting| s.steps.iter().filter(|s| s.warmup && s.waiting()).count();
    let all = ahead(&hand.sitting);
    // With nothing done yet.
    assert!(hand.press(10, Act::Jump { step: first }));
    assert_eq!(ahead(&hand.sitting), 0);
    assert!(hand.press(20, Act::Undo));
    assert_eq!((ahead(&hand.sitting), hand.sitting.current), (all, Some(1)));
    assert!(!hand.press(30, Act::Undo), "there is nothing before it");
    // From the rest after the first: that one stays done.
    hand.done(40);
    assert!(hand.press(50, Act::Jump { step: first }));
    assert!(hand.press(60, Act::Undo));
    assert_eq!(hand.sitting.done(), 1);
    assert_eq!(ahead(&hand.sitting), all - 2, "the first and its rest are over");
    assert!(hand.sitting.current_step().unwrap().warmup);
}

#[test]
fn a_stretch_counts_down_by_itself_once_there_is_time_to_get_into_it() {
    let mut hand = Hand::on(stretches());
    let clock = hand.sitting.clock.unwrap();
    assert_eq!((clock.started_at, clock.ends_at, clock.seconds), (t(5), t(45), 40));
    assert!(!hand.sitting.settle(t(500)), "only a rest ends by itself");
    hand.done(50);
    let sides: Vec<_> = hand.sitting.steps.iter().map(|s| s.how.as_str()).collect();
    assert_eq!(sides, ["", "Left side", "Right side"], "and no rest between them");
    assert_eq!(hand.sitting.clock.unwrap().ends_at, t(85));
    // Let go of early, and done before it had begun to count.
    hand.done(75);
    hand.done(77);
    let held: Vec<_> =
        hand.sitting.steps.iter().map(|s| s.did.as_ref().unwrap().seconds.unwrap()).collect();
    assert_eq!(held, [40, 20, 30]);
    assert!(hand.sitting.all_done());
}

/// A list of stretches somebody wrote: no exercises, only steps with a time.
fn written_stretches() -> Sitting {
    let steps = [
        saved("Hamstrings", 1),
        SavedStep { rest: true, ..saved("Rest", 1) },
        saved("Shake it out", 0),
    ];
    begun("Lower back", SessionLook::Stretch, steps_of(&steps, 1))
}

#[test]
fn a_written_stretch_has_time_to_get_into_place_too() {
    let mut hand = Hand::on(written_stretches());
    let clock = hand.sitting.clock.unwrap();
    assert_eq!((clock.started_at, clock.ends_at), (t(5), t(65)));
    hand.done(65);
    assert_eq!(hand.sitting.clock.unwrap().ends_at, t(125), "a rest begins at once");
    hand.done(80);
    assert!(hand.sitting.clock.is_none());
}

#[test]
fn one_lift_done_again_is_not_warmed_up_to_twice() {
    let plan = vec![
        warmed("Squat", "Barbell_Squat", 1, 100.0),
        warmed("Back-off squat", "Barbell_Squat", 3, 80.0),
    ];
    let s = begun("Workout A", SessionLook::Workout, plan);
    assert_eq!(bar(&s, 1), "w20 w40 w60 w80 100");
    assert_eq!(bar(&s, 2), "80 80 80");
}

#[test]
fn rounds_of_focus_wait_to_be_ended_and_breaks_do_not() {
    let mut hand = Hand::on(focus());
    assert_eq!(hand.sitting.steps.len(), 5, "no break after the last round");
    assert_eq!(hand.sitting.clock.unwrap().ends_at, t(1500));
    assert!(!hand.sitting.settle(t(1600)));
    hand.done(1600);
    assert_eq!(hand.at(), ("Break", StepKind::Rest, 1));
    assert!(hand.sitting.settle(t(1950)));
    assert_eq!(hand.at(), ("Focus", StepKind::Do, 2));
    assert_eq!(hand.sitting.clock.unwrap().started_at, t(1900), "from when the break ran out");
}

#[test]
fn an_answer_is_kept_and_can_be_corrected() {
    let mut hand = Hand::on(wind_down());
    hand.done(10);
    hand.done(20);
    let words = |w: &str| Did { text: w.into(), ..Did::default() };
    hand.press(30, Act::Done { step: 3, did: Some(words(" A long walk. ")) });
    let said = |s: &Sitting| s.steps[2].did.as_ref().unwrap().text.clone();
    assert_eq!(said(&hand.sitting), "A long walk.");
    assert!(hand.press(40, Act::Fix { step: 3, did: words("A long walk with Asha.") }));
    assert_eq!(said(&hand.sitting), "A long walk with Asha.");
    assert_eq!(hand.at().0, "Read something quiet");
}

#[test]
fn a_lighter_day_keeps_what_is_done_and_is_not_a_miss() {
    let mut hand = Hand::on(workout());
    hand.done(60);
    hand.done(100);
    let mut change = as_it_is(&hand.sitting);
    change.exercises[0].weight_kg = Some(60.0);
    change.exercises[1].sets = 1;
    assert!(hand.press(110, Act::Change { change }));
    let s = &hand.sitting;
    assert_eq!(s.steps[0].did.as_ref().unwrap().weight_kg, Some(80.0));
    assert_eq!(s.steps[2].amount.unwrap().weight_kg, Some(60.0));
    assert_eq!(hand.at(), ("Squat", StepKind::Set, 2));
    assert!(s.exercises.iter().all(|e| e.eased));
    assert_eq!(s.exercises[0].planned.weight_kg, Some(80.0), "what was planned is remembered");
    let rows = s.steps.iter().filter(|s| s.exercise == Some(2)).count();
    assert_eq!(rows, 1);
}

#[test]
fn a_change_that_changes_nothing_or_leaves_nothing_is_none() {
    let mut hand = Hand::on(workout());
    let change = as_it_is(&hand.sitting);
    assert!(!hand.press(10, Act::Change { change }));
    assert!(!hand.press(11, Act::Change { change: TodayChange::default() }));
    assert_eq!(hand.sitting.steps.len(), 8);
}

#[test]
fn one_exercise_for_another_keeps_the_sets_done() {
    let mut hand = Hand::on(workout());
    hand.done(60);
    hand.done(100);
    let mut change = as_it_is(&hand.sitting);
    change.exercises[0].sets = 0;
    change.exercises.insert(
        1,
        TodayExercise {
            name: "Leg press".into(),
            exercise: "Leg_Press".into(),
            sets: 2,
            reps: Some(8),
            weight_kg: Some(100.0),
            ..TodayExercise::default()
        },
    );
    assert!(hand.press(110, Act::Change { change }));
    let names: Vec<_> = hand.sitting.exercises.iter().map(|e| e.name.as_str()).collect();
    assert_eq!(names, ["Squat", "Leg press", "Barbell row"]);
    assert_eq!(hand.at(), ("Leg press", StepKind::Set, 1));
    assert!(hand.sitting.exercises[0].eased);
    assert!(!hand.sitting.exercises[1].eased);
    let ids: std::collections::HashSet<_> = hand.sitting.steps.iter().map(|s| s.id).collect();
    assert_eq!(ids.len(), hand.sitting.steps.len(), "no number is used twice");
}

#[test]
fn a_list_can_be_cut_short_added_to_and_put_in_another_order() {
    let mut hand = Hand::on(wind_down());
    hand.done(10);
    let mut change = as_it_is(&hand.sitting);
    change.steps.remove(1);
    change.steps.swap(0, 1);
    change.steps.push(TodayStep { what: "Water the plant".into(), ..TodayStep::default() });
    assert!(hand.press(20, Act::Change { change }));
    let words: Vec<_> = hand.sitting.steps.iter().map(|s| s.what.as_str()).collect();
    assert_eq!(
        words,
        ["Dim the lights", "Read something quiet", "Breathe slowly", "Water the plant"]
    );
    assert_eq!(hand.at().0, "Breathe slowly", "still where it was");
}

#[test]
fn finished_or_thrown_away_it_takes_no_more_presses() {
    let mut hand = Hand::on(workout());
    hand.done(10);
    hand.press(20, Act::Drop);
    assert_eq!(hand.sitting.outcome, Some(Outcome::Dropped));
    assert!(!hand.press(30, Act::Done { step: 3, did: None }));
    assert_eq!(hand.sitting.seconds(t(500)), 20);
}

#[test]
fn a_saved_list_is_checked() {
    let mut list = SavedSession::new("  Wind down ", SessionLook::WindDown, t(0));
    assert!(list.check().is_err(), "no steps");
    list.steps = vec![
        saved(" Dim the lights ", 0),
        saved("", 0),
        SavedStep { rest: true, ..saved("", 5) },
        SavedStep { rest: true, ..saved("No time, so no rest", 0) },
    ];
    list.check().unwrap();
    assert_eq!(list.name, "Wind down");
    let words: Vec<_> = list.steps.iter().map(|s| (s.what.as_str(), s.rest)).collect();
    assert_eq!(words, [("Dim the lights", false), ("Rest", true), ("No time, so no rest", false)]);
    list.look = SessionLook::Workout;
    assert!(list.check().is_err(), "those are Health's");
}

// ---- what goes on the bar ------------------------------------------------------

fn log(day: i64, weight: f64, reps: &[u32], eased: bool) -> Workout {
    let mut workout: Workout = serde_json::from_value(serde_json::json!({
        "id": crate::id::WorkoutId::new(),
        "activity": "strength_training",
        "start": t(day * 86400),
        "end": t(day * 86400 + 3600),
        "createdAt": t(0),
        "updatedAt": t(0),
    }))
    .unwrap();
    workout.exercises = vec![ExerciseLog {
        exercise: "Barbell_Squat".into(),
        name: "Squat".into(),
        sets: reps
            .iter()
            .map(|r| WorkSet {
                reps: Some(*r),
                weight_kg: Some(weight),
                seconds: None,
                metres: None,
                rpe: None,
                kind: SetKind::Working,
                done_at: None,
            })
            .collect(),
        note: String::new(),
        plan: Some(ExercisePlan { sets: 5, reps: Some(5), weight_kg: Some(weight), eased }),
    }];
    workout
}

fn next(planned: f64, workouts: &[Workout]) -> (Option<f64>, Option<WhyKind>) {
    let planned =
        PlannedSets { sets: 5, reps: Some(5), weight_kg: Some(planned), ..PlannedSets::default() };
    let next = next_weight("Barbell_Squat", "Squat", &planned, Some(2.5), workouts);
    (next.weight_kg, next.why.map(|w| w.kind))
}

#[test]
fn every_rep_made_puts_more_on_the_bar() {
    assert_eq!(next(80.0, &[]), (Some(80.0), None));
    assert_eq!(next(80.0, &[log(1, 80.0, &[5; 5], false)]), (Some(82.5), Some(WhyKind::Up)));
    // The plan already says more than last time: somebody put it there.
    assert_eq!(next(85.0, &[log(1, 80.0, &[5; 5], false)]), (Some(85.0), None));
}

#[test]
fn a_miss_keeps_the_weight_and_three_say_so() {
    let missed = |day| log(day, 80.0, &[5, 5, 4, 3, 3], false);
    assert_eq!(next(80.0, &[missed(1)]), (Some(80.0), Some(WhyKind::Again)));
    assert_eq!(next(82.5, &[missed(1)]), (Some(80.0), Some(WhyKind::Again)), "never up over one");
    assert_eq!(next(70.0, &[missed(1)]), (Some(70.0), None), "less was chosen");
    let three = [missed(1), missed(3), missed(5)];
    assert_eq!(next(80.0, &three), (Some(80.0), Some(WhyKind::Stuck)));
    let sets_left_out = log(1, 80.0, &[5, 5], false);
    assert_eq!(next(80.0, &[sets_left_out]).1, Some(WhyKind::Again));
}

#[test]
fn an_exercise_planned_twice_is_two_weights() {
    let mut day = log(1, 60.0, &[5; 5], false);
    day.exercises.extend(log(1, 80.0, &[5; 5], false).exercises);
    assert_eq!(next(80.0, std::slice::from_ref(&day)).0, Some(82.5));
    assert_eq!(next(60.0, &[day]).0, Some(62.5));
}

#[test]
fn a_lighter_day_says_nothing_about_the_next() {
    let days = [log(1, 80.0, &[5; 5], false), log(3, 60.0, &[5; 5], true)];
    assert_eq!(next(80.0, &days), (Some(82.5), Some(WhyKind::Up)));
}

#[test]
fn with_nothing_planned_it_is_what_was_last_lifted() {
    let planned = PlannedSets { sets: 3, reps: Some(8), ..PlannedSets::default() };
    let days = [log(1, 80.0, &[5; 5], false), log(3, 60.0, &[5; 5], true)];
    let next = next_weight("Barbell_Squat", "Squat", &planned, None, &days);
    assert_eq!(next.weight_kg, Some(60.0));
    assert_eq!(next.why.unwrap().kind, WhyKind::LastTime);
}

// ---- words and kits ------------------------------------------------------------

#[test]
fn sets_are_read_the_way_people_write_them() {
    let read = |text: &str| {
        parse_sets(text).map(|w| {
            let p = w.planned;
            (p.sets, p.reps, p.weight_kg, p.seconds, p.metres, w.rest_seconds)
        })
    };
    assert_eq!(read("5×5 @ 140 kg"), Some((5, Some(5), Some(140.0), None, None, None)));
    assert_eq!(read("3x8-10 60kg"), Some((3, Some(10), Some(60.0), None, None, None)));
    assert_eq!(read("5 x 5 at 82.5 kg, rest 3 min"), {
        Some((5, Some(5), Some(82.5), None, None, Some(180)))
    });
    assert_eq!(read("3 sets of 12 reps"), Some((3, Some(12), None, None, None, None)));
    assert_eq!(read("3 × 60 s"), Some((3, None, None, Some(60), None, None)));
    assert_eq!(read("20 min"), Some((1, None, None, Some(1200), None, None)));
    assert_eq!(read("5 km"), Some((1, None, None, None, Some(5000.0), None)));
    let pounds = read("5×5 @ 225 lb").unwrap().2.unwrap();
    assert!((pounds - 102.06).abs() < 0.01);
    for no in ["", "5", "two chapters", "5×5, then stretch", "RPE 8", "0×5", "140 kg", "5x"] {
        assert_eq!(read(no), None, "{no}");
    }
}

#[test]
fn another_weight_is_written_into_the_same_words() {
    let with = |text: &str, kg: f64| with_weight(text, kg, false);
    let said = |text: &str| Some(text.to_string());
    assert_eq!(with("5×5 @ 80 kg, rest 3 min", 82.5), said("5×5 @ 82.5 kg, rest 3 min"));
    assert_eq!(with("3x8-10 each side 60kg", 62.5), said("3x8-10 each side 62.5kg"));
    assert_eq!(with("5 X 5 At 225 LB", 104.33), said("5 X 5 At 230 LB"));
    assert_eq!(with("5×5 @ 80 kg.", 80.0), said("5×5 @ 80 kg."), "the same is left alone");
    assert_eq!(with("5×5", 80.0), said("5×5 @ 80 kg"));
    assert_eq!(with("5×5, rest 3 min", 80.0), said("5×5 @ 80 kg, rest 3 min"));
    assert_eq!(with("5×5 rest 3 min", 80.0), said("5×5 @ 80 kg rest 3 min"));
    assert_eq!(with_weight("5×5", 102.06, true), said("5×5 @ 225 lb"));
    assert_eq!(with("hips and back", 80.0), None);
}

#[test]
fn sets_in_words_read_back_as_themselves() {
    for words in ["5×5 @ 140 kg", "3×8 @ 62.5 kg", "3 × 45 s", "20 min", "5 km", "4×12"] {
        let read = parse_sets(words).unwrap().planned;
        assert_eq!(sets_words(&read), words);
    }
}

#[test]
fn the_ready_made_ones_can_be_started() {
    for kit in kits() {
        if !kit.workouts(false).is_empty() {
            assert!(kit.steps.is_empty());
            continue;
        }
        let mut list = SavedSession::new(kit.name.clone(), kit.look, t(0));
        list.steps = kit.steps.clone();
        list.rounds = kit.rounds;
        list.check().unwrap();
        assert_eq!(list.steps, kit.steps, "{} is trimmed already", kit.id);
    }
    for (kg, lb) in workout_kit_routines(false).iter().zip(&workout_kit_routines(true)) {
        for (item, heavier) in kg.items.iter().zip(&lb.items) {
            let info = training::exercise(&item.exercise)
                .unwrap_or_else(|| panic!("{} is not in the library", item.exercise));
            assert_eq!(info.equipment, "barbell");
            // The same workout, on the plates a gym that counts in pounds has.
            let pounds = heavier.weight_kg.unwrap() / 0.453_592_37;
            assert!((pounds - (pounds / 5.0).round() * 5.0).abs() < 1e-9, "{pounds}");
            assert!((heavier.weight_kg.unwrap() - item.weight_kg.unwrap()).abs() < 4.0);
        }
    }
}

// ---- the fixture ---------------------------------------------------------------

/// A sitting, what was pressed on it, and how it stood after each press. The
/// interface plays the same presses through its own copy of the rules
/// (`ui/scripts/sittings.test.mjs`).
#[derive(Debug, PartialEq, Serialize, Deserialize)]
struct Case {
    name: String,
    start: Sitting,
    presses: Vec<Press>,
}

#[derive(Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Press {
    /// Time passing with nothing pressed, to this moment; else an act.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    settle: Option<Timestamp>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    act: Option<StampedAct>,
    changed: bool,
    after: Sitting,
}

struct Recorder {
    hand: Hand,
    presses: Vec<Press>,
}

impl Recorder {
    fn on(sitting: Sitting) -> Self {
        Self { hand: Hand::on(sitting), presses: Vec::new() }
    }
    fn act(&mut self, at: i64, act: Act) -> &mut Self {
        let op = format!("op{}", self.presses.len() + 1);
        let act = StampedAct::new(op, t(at), act);
        let changed = self.hand.sitting.act(&act);
        let after = self.hand.sitting.clone();
        self.presses.push(Press { settle: None, act: Some(act), changed, after });
        self
    }
    fn done(&mut self, at: i64) -> &mut Self {
        let step = self.hand.sitting.current.unwrap_or(1);
        self.act(at, Act::Done { step, did: None })
    }
    fn reps(&mut self, at: i64, reps: u32) -> &mut Self {
        let step = self.hand.sitting.current.unwrap();
        self.act(at, Act::Done { step, did: Some(Did { reps: Some(reps), ..Did::default() }) })
    }
    fn wait(&mut self, at: i64) -> &mut Self {
        let changed = self.hand.sitting.settle(t(at));
        let after = self.hand.sitting.clone();
        self.presses.push(Press { settle: Some(t(at)), act: None, changed, after });
        self
    }
    fn change(&mut self, at: i64, edit: impl FnOnce(&mut TodayChange)) -> &mut Self {
        let mut change = as_it_is(&self.hand.sitting);
        edit(&mut change);
        self.act(at, Act::Change { change })
    }
}

fn case(name: &str, start: Sitting, presses: impl FnOnce(&mut Recorder)) -> Case {
    let mut recorder = Recorder::on(start.clone());
    presses(&mut recorder);
    Case { name: name.into(), start, presses: recorder.presses }
}

fn cases() -> Vec<Case> {
    let weight = |kg: f64| Did { weight_kg: Some(kg), ..Did::default() };
    vec![
        case("a workout, start to finish", workout(), |r| {
            r.done(60).wait(100).wait(300).reps(330, 4).done(400).done(450).done(500);
            r.wait(900).done(910).act(950, Act::Finish { effort: Some(8), felt: "Good.".into() });
        }),
        case("skip, jump and undo", workout(), |r| {
            r.act(10, Act::Skip { step: 1 }).act(20, Act::Jump { step: 6 }).done(30);
            r.act(40, Act::Undo).done(50).act(60, Act::Skip { step: 7 }).act(70, Act::Undo);
            r.act(80, Act::Undo).act(90, Act::Undo).act(100, Act::Jump { step: 99 }).done(110);
        }),
        case("another weight, corrected", workout(), |r| {
            r.act(10, Act::Done { step: 1, did: Some(weight(70.0)) });
            r.act(20, Act::Fix { step: 1, did: Did { reps: Some(3), ..Did::default() } });
            r.act(30, Act::Fix { step: 1, did: weight(80.0) }).act(40, Act::Undo);
            r.act(50, Act::Fix { step: 1, did: weight(80.0) });
        }),
        case("pauses and longer rests", workout(), |r| {
            r.done(10).act(20, Act::Pause).wait(9000).act(9010, Act::Resume);
            r.act(9020, Act::More { seconds: 30, step: None })
                .act(9030, Act::More { seconds: -500, step: None });
            r.act(9040, Act::Pause).act(9050, Act::Done { step: 3, did: None });
            r.act(9000, Act::Drop).act(9100, Act::Resume);
        }),
        case("a lighter day", workout(), |r| {
            r.done(10).done(20);
            r.change(30, |c| c.exercises[0].weight_kg = Some(60.0));
            r.change(40, |c| c.exercises[1].sets = 1);
            r.change(50, |c| c.exercises[0].sets = 5);
            r.done(60).change(70, |c| {
                c.exercises.remove(0);
            });
            r.change(80, |c| c.exercises.clear());
        }),
        case("one exercise for another", workout(), |r| {
            r.done(10).change(20, |c| {
                c.exercises[0].sets = 1;
                c.exercises.insert(
                    1,
                    TodayExercise {
                        name: "Plank".into(),
                        measure: Measure::Time,
                        sets: 2,
                        seconds: Some(45),
                        ..TodayExercise::default()
                    },
                );
            });
            let plank = r.hand.sitting.current.unwrap();
            r.act(30, Act::Clock { step: plank }).wait(500).done(60);
            r.act(70, Act::Clock { step: plank }).done(300).done(400);
        }),
        case("out of turn, and late", workout(), |r| {
            r.act(10, Act::Skip { step: 1 }).done(20);
            r.act(30, Act::Done { step: 1, did: Some(weight(40.0)) });
            r.act(35, Act::More { seconds: 30, step: Some(2) });
            r.act(36, Act::More { seconds: i32::MAX, step: Some(4) });
            r.act(40, Act::Done { step: 5, did: None }).act(50, Act::Pause);
            r.act(700, Act::Done { step: 5, did: None }).act(710, Act::Skip { step: 1 });
            r.done(720);
        }),
        case("a weight chosen, then undone", workout(), |r| {
            r.done(10).change(20, |c| c.exercises[0].weight_kg = Some(60.0)).act(30, Act::Undo);
            r.act(40, Act::Done { step: 1, did: Some(weight(55.0)) }).act(50, Act::Undo);
            r.change(60, |c| c.exercises[0].weight_kg = Some(1e300));
        }),
        case(
            "ended while the phone had no signal",
            {
                let mut left = workout();
                left.end(Outcome::Closed, t(0));
                left
            },
            |r| {
                r.act(20_000, Act::Done { step: 1, did: None });
                r.act(60, Act::Drop).act(60, Act::Done { step: 99, did: None });
                r.act(60, Act::Done { step: 1, did: None });
                r.act(300, Act::Done { step: 3, did: None });
                r.act(400, Act::Finish { effort: Some(7), felt: String::new() })
                    .act(410, Act::Undo);
            },
        ),
        case("warming up", warmed_up(), |r| {
            r.act(10, Act::Done { step: 1, did: Some(weight(30.0)) }).wait(100).done(110);
            r.done(120).act(130, Act::Undo).act(140, Act::Undo);
            r.act(150, Act::Skip { step: 3 }).done(160).act(170, Act::Undo).act(180, Act::Undo);
            r.act(190, Act::Jump { step: 9 }).act(200, Act::Jump { step: 1 }).done(210).done(220);
        }),
        case("a warm-up left out, one way and another", warmed_up(), |r| {
            r.act(10, Act::Jump { step: 7 }).done(20).act(30, Act::Undo);
            r.act(40, Act::Done { step: 9, did: None }).act(50, Act::Undo).act(60, Act::Undo);
        }),
        case("a set that counts, ticked off while warming up", warmed_up(), |r| {
            r.act(10, Act::Done { step: 7, did: Some(weight(65.0)) });
            r.done(20).done(30).done(40).done(50).done(60).done(70);
        }),
        case("every set that counts, ticked off while warming up", warmed_up(), |r| {
            r.done(10).act(20, Act::Done { step: 7, did: None });
            r.act(30, Act::Done { step: 9, did: None }).done(40).act(50, Act::Undo);
        }),
        case("a warm-up, changed", warmed_up(), |r| {
            r.change(10, |c| c.exercises[0].weight_kg = Some(100.0)).done(20);
            r.change(30, |c| c.exercises[0].weight_kg = Some(27.5));
            r.change(40, |c| c.exercises[0].warmup_sets = Some(4));
            r.change(50, |c| c.pounds = Some(true)).change(60, |c| c.pounds = Some(true));
            r.change(70, |c| c.exercises[0].warmup_sets = Some(1));
            r.change(80, |c| {
                c.exercises.push(TodayExercise {
                    name: "Bench press".into(),
                    exercise: "Barbell_Bench_Press_-_Medium_Grip".into(),
                    sets: 2,
                    warmup_sets: Some(2),
                    reps: Some(5),
                    weight_kg: Some(50.0),
                    ..TodayExercise::default()
                });
            });
        }),
        case("a warm-up left out and taken back", warmed_up(), |r| {
            r.act(10, Act::Jump { step: 7 }).act(20, Act::Undo).act(25, Act::Undo).done(30);
            r.act(40, Act::Skip { step: 3 }).act(50, Act::Jump { step: 9 }).done(60);
            r.act(70, Act::Undo).act(80, Act::Undo).act(90, Act::Undo).act(100, Act::Undo);
        }),
        case("exercises among other things", mixed(), |r| {
            r.done(10).change(20, |c| c.pounds = Some(true)).done(30);
            r.change(40, |c| c.exercises.swap(0, 1));
            r.change(50, |c| {
                c.exercises.remove(1);
            });
            r.done(60).done(70).change(80, |c| c.exercises.clear()).done(90).done(100);
        }),
        case("a lift after a stretch", stretches(), |r| {
            r.change(10, |c| {
                c.pounds = Some(true);
                c.exercises.push(TodayExercise {
                    name: "Bench press".into(),
                    sets: 2,
                    warmup_sets: Some(1),
                    reps: Some(5),
                    weight_kg: Some(50.0),
                    ..TodayExercise::default()
                });
            });
            r.done(20).done(30).done(40).done(50);
        }),
        case("a warm-up, asked for", workout_unwarmed(), |r| {
            r.change(10, |c| c.exercises[0].warmup_sets = Some(1)).done(20).done(30).done(40);
            r.change(50, |c| c.exercises[0].warmup_sets = Some(3));
        }),
        case("stretches", stretches(), |r| {
            r.act(2, Act::More { seconds: -30, step: None }).wait(20).done(50).done(60);
            r.act(61, Act::Pause).act(100, Act::Resume).done(110).act(120, Act::Undo);
            r.change(130, |c| {
                c.exercises[1].seconds = Some(20);
                c.exercises.push(TodayExercise {
                    name: "Quad stretch".into(),
                    measure: Measure::Time,
                    sets: 4,
                    seconds: Some(20),
                    stretch: true,
                    sides: true,
                    ..TodayExercise::default()
                });
            });
            r.done(140).done(170);
        }),
        case("stretches somebody wrote", written_stretches(), |r| {
            r.act(3, Act::Undo).act(10, Act::More { seconds: 15, step: None }).done(70);
            r.done(90).act(95, Act::Undo).act(96, Act::Undo).act(100, Act::Pause);
            r.act(110, Act::Resume).done(170).done(180).done(190);
        }),
        case("focus, in rounds", focus(), |r| {
            r.wait(1600).done(1610).wait(1700).wait(2000).done(3600).done(3700);
            r.act(3710, Act::Pause).act(3800, Act::Done { step: 5, did: None });
            r.act(3900, Act::Finish { effort: None, felt: String::new() });
        }),
        case("a wind-down, changed", wind_down(), |r| {
            r.done(10).change(20, |c| {
                c.steps.remove(1);
                c.steps.swap(0, 1);
                c.steps[1].seconds = Some(120);
                c.steps.push(TodayStep {
                    what: "How rested?".into(),
                    ask: Some(StepAsk::Journal),
                    ..TodayStep::default()
                });
            });
            r.done(30).act(40, Act::Done { step: 4, did: None });
            let words = Did { text: " Well. ".into(), ..Did::default() };
            r.act(50, Act::Done { step: 5, did: Some(words) });
            r.act(60, Act::Pause).act(9000, Act::Finish { effort: None, felt: String::new() });
        }),
        case("a clock given more, and the list changed", wind_down(), |r| {
            r.done(0).act(10, Act::More { seconds: 60, step: None });
            r.change(20, |c| {
                c.steps.pop();
            });
            r.change(30, |c| c.steps[0].seconds = Some(90));
            r.change(40, |c| c.steps[0].seconds = None);
            r.change(50, |c| c.steps[0].seconds = Some(300));
        }),
        case(
            "a clock on a letter",
            begun("Letter", SessionLook::Clock, vec![one_step("Letter", "", None)]),
            |r| {
                r.act(10, Act::Pause).act(70, Act::Resume).done(1500).act(1600, Act::Undo);
            },
        ),
    ]
}

/// Short enough to keep, and a change to the rules shows where it bites.
fn a_press_to_a_line(cases: &[Case]) -> String {
    fn json(value: &impl Serialize) -> String {
        serde_json::to_string(value).unwrap()
    }
    let cases: Vec<String> = cases
        .iter()
        .map(|case| {
            let presses: Vec<String> = case.presses.iter().map(json).collect();
            format!(
                "{{\"name\":{},\n\"start\":{},\n\"presses\":[\n{}\n]}}",
                json(&case.name),
                json(&case.start),
                presses.join(",\n")
            )
        })
        .collect();
    format!("[\n{}\n]\n", cases.join(",\n"))
}

#[test]
fn the_fixture_the_interface_is_held_to_is_these_rules() {
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/sittings.json");
    let now = cases();
    if std::env::var_os("UPDATE_SITTINGS").is_some() {
        std::fs::write(&path, a_press_to_a_line(&now)).unwrap();
    }
    let kept: Vec<Case> = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    for (now, kept) in now.iter().zip(&kept) {
        assert_eq!(now, kept, "{}: run with UPDATE_SITTINGS=1 if the rules changed", now.name);
    }
    assert_eq!(now.len(), kept.len());
}
