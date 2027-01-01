//! Which steps of a session somebody may want to be shown how to do.

use super::{SavedSession, SessionLook, Sitting, StepKind};
use crate::websearch::video_book::how_key;

/// A step to be shown how to do, as the page asks about it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToShow {
    /// The exercise's id, empty for one with none, and nothing for any other
    /// step.
    pub exercise: Option<String>,
    pub what: String,
    /// What the step says of itself already.
    pub how: String,
}

impl ToShow {
    /// What its help is kept under.
    pub fn key(&self) -> String {
        how_key(self.exercise.as_deref().unwrap_or_default(), &self.what)
    }
}

/// Each once: a step done every round is one step.
fn each_once(steps: impl Iterator<Item = ToShow>) -> Vec<ToShow> {
    let mut seen = std::collections::HashSet::new();
    steps.filter(|s| !s.what.trim().is_empty() && seen.insert(s.key())).collect()
}

impl Sitting {
    /// Its exercises and what there is to do in it. Not its rests and
    /// questions, nor the one step of a clock, which says what the time is for.
    pub fn to_show(&self) -> Vec<ToShow> {
        if self.look == SessionLook::Clock {
            return Vec::new();
        }
        let exercises = self.exercises.iter().map(|e| ToShow {
            exercise: Some(e.exercise.clone()),
            what: e.name.clone(),
            how: String::new(),
        });
        let others = self.steps.iter().filter(|s| s.kind == StepKind::Do && s.exercise.is_none());
        each_once(exercises.chain(others.map(|s| ToShow {
            exercise: None,
            what: s.what.clone(),
            how: s.how.clone(),
        })))
    }
}

impl SavedSession {
    pub fn to_show(&self) -> Vec<ToShow> {
        each_once(self.steps.iter().filter(|s| !s.rest && s.ask.is_none()).map(|s| ToShow {
            exercise: None,
            what: s.what.clone(),
            how: s.how.clone(),
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sitting::{SavedStep, StepAsk};

    #[test]
    fn a_step_is_shown_once_and_a_rest_or_a_question_never() {
        let step = |what: &str| SavedStep { what: what.into(), ..SavedStep::default() };
        let mut session =
            SavedSession::new("Evening", SessionLook::WindDown, jiff::Timestamp::now());
        session.steps = vec![
            SavedStep { how: "In for 4".into(), ..step("Box breathing") },
            SavedStep { rest: true, seconds: Some(30), ..step("Rest") },
            SavedStep { ask: Some(StepAsk::Journal), ..step("One line on the day") },
            step("box  breathing"),
            step("Legs up the wall"),
        ];
        let shown = session.to_show();
        let whats: Vec<&str> = shown.iter().map(|s| s.what.as_str()).collect();
        assert_eq!(whats, ["Box breathing", "Legs up the wall"]);
        assert_eq!((shown[0].how.as_str(), &shown[0].exercise), ("In for 4", &None));
    }
}
