//! Sessions ready to be started by somebody who has saved none. Starting one
//! keeps it among the saved ones, to change.

use serde::{Deserialize, Serialize};

use super::{SavedStep, SessionLook, StepAsk};
use crate::health::{RoutineItem, TrainingRoutine};

/// The kit that is two workouts rather than a list.
pub const FIVE_BY_FIVE: &str = "five-by-five";
/// The kit that is a workout of stretches.
pub const STRETCH: &str = "stretch";

/// A ready-made session.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Kit {
    pub id: String,
    pub name: String,
    pub look: SessionLook,
    pub rounds: u32,
    /// Empty for one made of exercises, which is saved in Health: see
    /// [`Kit::workouts`].
    pub steps: Vec<SavedStep>,
}

impl Kit {
    /// The workouts this is, for one made of exercises. The first is the one
    /// to start with.
    pub fn workouts(&self, pounds: bool) -> Vec<TrainingRoutine> {
        match self.id.as_str() {
            FIVE_BY_FIVE => workout_kit_routines(pounds).into(),
            STRETCH => vec![stretch_kit_routine()],
            _ => Vec::new(),
        }
    }
}

fn step(what: &str, how: &str, minutes: u32) -> SavedStep {
    SavedStep {
        what: what.to_string(),
        how: how.to_string(),
        seconds: (minutes > 0).then_some(minutes * 60),
        ..SavedStep::default()
    }
}

fn journal(what: &str, how: &str) -> SavedStep {
    SavedStep { ask: Some(StepAsk::Journal), ..step(what, how, 0) }
}

pub fn kits() -> Vec<Kit> {
    let kit = |id: &str, name: &str, look, rounds, steps| Kit {
        id: id.to_string(),
        name: name.to_string(),
        look,
        rounds,
        steps,
    };
    vec![
        kit(FIVE_BY_FIVE, "5×5 strength", SessionLook::Workout, 1, Vec::new()),
        kit(STRETCH, "Stretch", SessionLook::Stretch, 1, Vec::new()),
        kit(
            "focus",
            "Focus",
            SessionLook::Focus,
            4,
            vec![
                step("Focus", "One thing only. Write anything else down for later.", 25),
                SavedStep { rest: true, ..step("Break", "Stand up, and look far away.", 5) },
            ],
        ),
        kit(
            "wind-down",
            "Wind down",
            SessionLook::WindDown,
            1,
            vec![
                step("Look at tomorrow", "The first thing on the calendar, and when to get up.", 2),
                step("Dim the lights", "Work and news are over for today.", 0),
                step("Get ready for bed", "", 0),
                step("Breathe slowly", "In for 4, out for 6.", 5),
                journal("One line in the journal", "What went well today?"),
                step("Read something quiet", "On paper, if you can.", 10),
            ],
        ),
        kit(
            "weekly-review",
            "Weekly review",
            SessionLook::Review,
            1,
            vec![
                step("Empty the inboxes", "Mail, notes to yourself, loose tasks.", 0),
                step("Look back over the calendar", "Anything promised and not written down?", 0),
                step("Go through your goals", "Which moved, and which did not?", 0),
                step("Go through open tasks", "Do it, date it, or let it go.", 0),
                step("Check what you are waiting for", "Who needs a nudge?", 0),
                step("Pick three things for next week", "Give each a time on the calendar.", 0),
                journal("Write a line about the week", "What would you do differently?"),
            ],
        ),
        kit(
            "leave-for-a-trip",
            "Leave for a trip",
            SessionLook::Checklist,
            1,
            [
                ("Passport, tickets and cards", ""),
                ("Phone, laptop and chargers", ""),
                ("Medicines and glasses", ""),
                ("Clothes for the weather there", ""),
                ("Wash bag", ""),
                ("Something to read on the way", ""),
                ("Food that will spoil", "Eat it, freeze it or give it away."),
                ("Trash out", ""),
                ("Plants and pets", "Who is looking after them?"),
                ("Heating or cooling down", ""),
                ("Windows, stove and taps", ""),
                ("Lock up, keys in your pocket", ""),
            ]
            .iter()
            .map(|(what, how)| step(what, how, 0))
            .collect(),
        ),
    ]
}

pub fn kit(id: &str) -> Option<Kit> {
    kits().into_iter().find(|k| k.id == id)
}

/// The two workouts of [`FIVE_BY_FIVE`], done in turn, at the weights anybody
/// starts from: an empty bar, and enough on it to lift from the floor. A bar in
/// a gym that counts in pounds is 45 of them, and its plates are too.
pub fn workout_kit_routines(pounds: bool) -> [TrainingRoutine; 2] {
    let weight = |kg: f64, lb: f64| if pounds { lb * 0.453_592_37 } else { kg };
    let item = |exercise: &str, name: &str, sets: u32, weight: f64| RoutineItem {
        exercise: exercise.to_string(),
        name: name.to_string(),
        sets,
        reps: Some(5),
        weight_kg: Some(weight),
        seconds: None,
        rest_seconds: Some(180),
        step_kg: None,
        warmup_sets: None,
    };
    let squat = || item("Barbell_Squat", "Squat", 5, weight(20.0, 45.0));
    let workout = |name: &str, items: Vec<RoutineItem>| TrainingRoutine {
        id: String::new(),
        name: name.to_string(),
        items,
    };
    [
        workout(
            "Workout A",
            vec![
                squat(),
                item("Barbell_Bench_Press_-_Medium_Grip", "Bench press", 5, weight(20.0, 45.0)),
                item("Bent_Over_Barbell_Row", "Barbell row", 5, weight(30.0, 65.0)),
            ],
        ),
        workout(
            "Workout B",
            vec![
                squat(),
                item("Standing_Military_Press", "Overhead press", 5, weight(20.0, 45.0)),
                item("Barbell_Deadlift", "Deadlift", 1, weight(40.0, 95.0)),
            ],
        ),
    ]
}

/// The workout of [`STRETCH`]: about seven minutes that need a floor, a wall
/// and nobody to help, from the back down to the calves and up again.
fn stretch_kit_routine() -> TrainingRoutine {
    let hold = |exercise: &str, name: &str, sets: u32, seconds: u32| RoutineItem {
        exercise: exercise.to_string(),
        name: name.to_string(),
        sets,
        reps: None,
        weight_kg: None,
        seconds: Some(f64::from(seconds)),
        rest_seconds: None,
        step_kg: None,
        warmup_sets: None,
    };
    TrainingRoutine {
        id: String::new(),
        name: "Stretch".to_string(),
        items: vec![
            hold("Cat_Stretch", "Cat stretch", 1, 30),
            hold("Childs_Pose", "Child’s pose", 1, 40),
            hold("Kneeling_Hip_Flexor", "Kneeling hip flexor", 2, 30),
            hold("Ankle_On_The_Knee", "Figure four", 2, 30),
            hold("Seated_Floor_Hamstring_Stretch", "Seated hamstring", 2, 30),
            hold("On_Your_Side_Quad_Stretch", "Quad, lying on your side", 2, 30),
            hold("Calf_Stretch_Hands_Against_Wall", "Calf stretch", 2, 30),
            hold("Shoulder_Stretch", "Shoulder stretch", 2, 20),
            hold("Elbows_Back", "Elbows back", 1, 20),
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::health::training;

    #[test]
    fn a_ready_made_workout_is_made_of_exercises_the_library_has() {
        for kit in kits() {
            let workouts = kit.workouts(false);
            assert_eq!(workouts.is_empty(), !kit.steps.is_empty(), "{}", kit.id);
            for item in workouts.iter().flat_map(|w| &w.items) {
                let info = training::exercise(&item.exercise).expect(&item.exercise);
                assert_eq!(info.is_stretch(), kit.id == STRETCH, "{}", item.exercise);
                // A stretch done one side at a time is held once for each.
                assert!(!info.is_stretch() || info.sides == (item.sets == 2), "{}", info.id);
            }
        }
    }
}
