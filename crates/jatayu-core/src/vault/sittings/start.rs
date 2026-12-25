//! What a session is made of: the steps a task, a saved list, a saved workout
//! or a few words come to today.

use jiff::Timestamp;

use crate::error::{Error, Result};
use crate::health::training::{self, ExerciseInfo};
use crate::health::{Activity, HealthSettings, OwnExercise, TrainingRoutine, Workout};
use crate::sitting::{
    Blueprint, Planned, PlannedSets, SavedSession, SavedStep, SessionLook, Sitting, SittingFrom,
    Step, StepAsk, StepKind, check_steps, default_step_kg, kit, kits, measure_of, next_weight,
    one_step, parse_sets, steps_of, workout_kit_routines,
};
use crate::store::tasks::TaskQuery;
use crate::task::{BlockSubject, Session, SessionItem, Task, TaskStarts};
use crate::vault::Vault;

/// What an exercise needs to know about the person doing it.
pub(super) struct Lifting {
    pub settings: HealthSettings,
    pub workouts: Vec<Workout>,
}

impl Lifting {
    fn pounds(&self) -> bool {
        self.settings.units.weight.starts_with("lb")
    }

    /// The exercise some words or an id mean: the library's by id, their own by
    /// name, then the closest in the library.
    fn exercise(&self, id: &str, name: &str) -> Option<ExerciseInfo> {
        let own = |e: &&OwnExercise| {
            (!id.is_empty() && e.id == id) || e.name.trim().eq_ignore_ascii_case(name.trim())
        };
        training::exercise(id)
            .or_else(|| self.settings.exercises.iter().find(own).map(ExerciseInfo::from_own))
            .or_else(|| training::best_exercise(name))
    }

    /// An exercise's sets for today, at the weight last time says.
    fn sets(
        &self,
        name: &str,
        info: Option<&ExerciseInfo>,
        mut planned: PlannedSets,
        rest_seconds: Option<u32>,
        step_kg: Option<f64>,
    ) -> Planned {
        let id = info.map_or("", |i| i.id.as_str());
        let measure = measure_of(info, &planned);
        let mut why = None;
        if measure == training::Measure::WeightReps {
            let step = step_kg.or_else(|| {
                default_step_kg(id, info.map_or("", |i| i.equipment.as_str()), self.pounds())
            });
            let next = next_weight(id, name, &planned, step, &self.workouts);
            planned.weight_kg = next.weight_kg;
            why = next.why;
        }
        Planned::Sets {
            name: name.trim().to_string(),
            exercise: id.to_string(),
            measure,
            planned,
            rest_seconds: rest_seconds.unwrap_or(self.settings.training.rest_seconds),
            why,
        }
    }

    fn routine(&self, routine: &TrainingRoutine) -> Vec<Planned> {
        routine
            .items
            .iter()
            .map(|item| {
                let info = self.exercise(&item.exercise, &item.name);
                let name = if item.name.trim().is_empty() {
                    info.as_ref().map_or(item.exercise.as_str(), |i| i.name.as_str())
                } else {
                    item.name.as_str()
                };
                let planned = PlannedSets {
                    sets: item.sets.max(1),
                    reps: item.reps,
                    weight_kg: item.weight_kg,
                    seconds: item.seconds.map(|s| s.round() as u32),
                    metres: None,
                };
                self.sets(name, info.as_ref(), planned, item.rest_seconds, item.step_kg)
            })
            .collect()
    }

    /// One thing a goal's session holds. "Squat", "5×5 @ 140 kg" is five sets;
    /// "Read chapter 3", "25 min" is a step with a clock.
    fn item(&self, item: &SessionItem, activity: Option<Activity>) -> Planned {
        let written = parse_sets(&item.target);
        if let Some(sets) = &written
            && (sets.planned.sets > 1 || sets.planned.reps.is_some())
        {
            let info = self.exercise("", &item.what);
            let lifting = matches!(
                activity,
                Some(
                    Activity::StrengthTraining
                        | Activity::FunctionalTraining
                        | Activity::CoreTraining
                        | Activity::Hiit
                )
            );
            if info.is_some() || lifting || sets.planned.weight_kg.is_some() {
                return self.sets(&item.what, info.as_ref(), sets.planned, sets.rest_seconds, None);
            }
        }
        let seconds = written.filter(|w| w.planned.sets == 1).and_then(|w| w.planned.seconds);
        let how = if seconds.is_some() { "" } else { item.target.as_str() };
        one_step(&item.what, how, seconds)
    }
}

/// A workout when there is a set in it.
fn look_of(plan: &[Planned], otherwise: SessionLook) -> SessionLook {
    if plan.iter().any(|p| matches!(p, Planned::Sets { .. })) {
        SessionLook::Workout
    } else {
        otherwise
    }
}

/// A list without the questions nobody asked for: a tracker that is gone has
/// nowhere to put an answer.
fn askable(vault: &Vault, steps: &[SavedStep]) -> Vec<SavedStep> {
    let trackers = || {
        vault
            .trackers(&crate::measure::Access::everything())
            .map(|all| all.into_iter().filter(|t| t.is_manual()).map(|t| t.id).collect::<Vec<_>>())
            .unwrap_or_default()
    };
    let known = if steps.iter().any(|s| matches!(s.ask, Some(StepAsk::Tracker { .. }))) {
        trackers()
    } else {
        Vec::new()
    };
    steps
        .iter()
        .cloned()
        .map(|mut step| {
            if let Some(StepAsk::Tracker { id }) = &step.ask
                && !known.contains(id)
            {
                step.ask = None;
            }
            step
        })
        .collect()
}

/// Whether the workouts so far are read, to say what goes on the bar today.
/// There can be years of them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Past {
    Read,
    Skip,
}

impl Vault {
    /// Everything the numbers of a workout are worked out from. Read once: a
    /// workout of five exercises looks at the same history five times.
    fn lifting(&self, past: Past) -> Lifting {
        Lifting {
            settings: self.health_settings().unwrap_or_default(),
            workouts: match past {
                Past::Read => self.all_workouts().unwrap_or_default(),
                Past::Skip => Vec::new(),
            },
        }
    }

    /// A ready-made session is kept among the saved ones as it is started, to
    /// be changed and found again. What is then started instead.
    pub(super) fn keep_kit(&self, from: &SittingFrom, now: Timestamp) -> Result<SittingFrom> {
        let SittingFrom::Kit { id } = from else { return Ok(from.clone()) };
        if let Some(saved) = self.saved_sessions()?.into_iter().find(|s| s.kit == *id) {
            return Ok(SittingFrom::Saved { id: saved.id });
        }
        let kit = kit(id).ok_or_else(|| Error::not_found("session", id))?;
        if kit.look == SessionLook::Workout {
            return self.keep_workouts();
        }
        let mut saved = SavedSession::new(kit.name, kit.look, now);
        saved.kit = kit.id;
        saved.rounds = kit.rounds;
        saved.steps = kit.steps;
        let saved = self.save_saved_session(&saved)?;
        Ok(SittingFrom::Saved { id: saved.id })
    }

    /// Both workouts of the 5×5 kit saved in Health, and the first of them. One
    /// that is there already, by its name and first exercise, is not saved again.
    fn keep_workouts(&self) -> Result<SittingFrom> {
        let lifting = Lifting { settings: self.health_settings()?, workouts: Vec::new() };
        let kept = &lifting.settings.routines;
        let mut first = None;
        for workout in workout_kit_routines(lifting.pounds()) {
            let have = kept.iter().find(|k| {
                k.name == workout.name
                    && k.items.first().map(|i| &i.exercise)
                        == workout.items.first().map(|i| &i.exercise)
            });
            let id = match have {
                Some(have) => have.id.clone(),
                None => self.save_training_routine(&workout)?.id,
            };
            first.get_or_insert(id);
        }
        let id = first.ok_or_else(|| Error::Invalid("there is nothing to start".into()))?;
        Ok(SittingFrom::Workout { id })
    }

    /// A sitting made from `from`, not begun.
    pub(super) fn sitting_from(
        &self,
        from: &SittingFrom,
        past: Past,
        now: Timestamp,
    ) -> Result<Sitting> {
        let blueprint = self.blueprint(from, past)?;
        if blueprint.plan.is_empty() {
            return Err(Error::Invalid("there are no steps in this session".into()));
        }
        Ok(blueprint.sitting(now))
    }

    fn blueprint(&self, from: &SittingFrom, past: Past) -> Result<Blueprint> {
        let of = |name: String, look, plan| Blueprint {
            name,
            look,
            from: from.clone(),
            goal_id: None,
            task_id: None,
            plan,
        };
        Ok(match from {
            SittingFrom::Task { id } => self.blueprint_of_task(self.task(*id)?, past)?,
            SittingFrom::Saved { id } => {
                let saved = self.saved_session(*id)?;
                let steps = askable(self, &saved.steps);
                of(saved.name, saved.look, steps_of(&steps, saved.rounds))
            }
            SittingFrom::Workout { id } => {
                let lifting = self.lifting(past);
                let routine = routine_of(&lifting.settings, id)?;
                of(routine.name.clone(), SessionLook::Workout, lifting.routine(routine))
            }
            SittingFrom::Kit { id } => {
                let kit = kits()
                    .into_iter()
                    .find(|k| k.id == *id)
                    .ok_or_else(|| Error::not_found("session", id))?;
                if kit.look == SessionLook::Workout {
                    let lifting = self.lifting(past);
                    let [first, _] = workout_kit_routines(lifting.pounds());
                    of(first.name.clone(), kit.look, lifting.routine(&first))
                } else {
                    of(kit.name, kit.look, steps_of(&kit.steps, kit.rounds))
                }
            }
            SittingFrom::Clock { subject, title, seconds } => {
                let task_id = subject.task_id();
                let name = match subject {
                    _ if !title.trim().is_empty() => title.trim().to_string(),
                    BlockSubject::Task { id } => self.task(*id)?.title,
                    BlockSubject::Project { id } => self.project(*id)?.name,
                    BlockSubject::Adhoc => "Clock".to_string(),
                };
                let plan = vec![one_step(&name, "", *seconds)];
                Blueprint { task_id, ..of(name, SessionLook::Clock, plan) }
            }
            SittingFrom::Steps { name, look, rounds, steps } => {
                let mut steps = askable(self, steps);
                check_steps(&mut steps)?;
                let name = crate::sitting::cut(name, crate::sitting::MAX_NAME_CHARS);
                let name = if name.is_empty() { steps[0].what.clone() } else { name };
                // Sets need exercises, which these steps are not.
                let look = if *look == SessionLook::Workout { SessionLook::Other } else { *look };
                of(name, look, steps_of(&steps, *rounds))
            }
        })
    }

    fn blueprint_of_task(&self, task: Task, past: Past) -> Result<Blueprint> {
        let from = SittingFrom::Task { id: task.id };
        let goal_id =
            task.session.as_ref().map(|s| s.goal_id).or(task.purpose.and_then(|p| p.goal_id()));
        let blueprint = |look, plan| Blueprint {
            name: task.title.trim().to_string(),
            look,
            from: from.clone(),
            goal_id,
            task_id: Some(task.id),
            plan,
        };
        if let Some(Session { items, activity, .. }) = &task.session
            && !items.is_empty()
        {
            let lifting = self.lifting(past);
            let plan: Vec<Planned> = items.iter().map(|i| lifting.item(i, *activity)).collect();
            return Ok(blueprint(look_of(&plan, SessionLook::Other), plan));
        }
        match &task.starts {
            Some(TaskStarts::Saved { id }) => match self.saved_session(*id) {
                Ok(saved) => {
                    let steps = askable(self, &saved.steps);
                    return Ok(blueprint(saved.look, steps_of(&steps, saved.rounds)));
                }
                // Deleted since: the task can still be started as itself.
                Err(Error::NotFound { .. }) => {}
                Err(e) => return Err(e),
            },
            Some(TaskStarts::Workout { id }) => {
                let lifting = self.lifting(past);
                if let Ok(routine) = routine_of(&lifting.settings, id) {
                    return Ok(blueprint(SessionLook::Workout, lifting.routine(routine)));
                }
            }
            None => {}
        }
        let mut subtasks = self.tasks(&TaskQuery::children_of(task.id))?;
        subtasks.retain(|t| t.status.is_open());
        subtasks.sort_by_key(|t| (t.sort_order, t.id));
        if !subtasks.is_empty() {
            let plan = subtasks
                .iter()
                .map(|t| {
                    Planned::Step(Step {
                        kind: StepKind::Do,
                        what: crate::sitting::cut(&t.title, crate::sitting::MAX_WHAT_CHARS),
                        n: 1,
                        of: 1,
                        task_id: Some(t.id),
                        ..Step::default()
                    })
                })
                .collect();
            return Ok(blueprint(SessionLook::Checklist, plan));
        }
        // Nothing to go through but the task: a clock on it.
        let seconds = task.estimate_minutes.map(|m| m.saturating_mul(60));
        Ok(blueprint(SessionLook::Clock, vec![one_step(&task.title, "", seconds)]))
    }
}

pub(super) fn routine_of<'a>(
    settings: &'a HealthSettings,
    id: &str,
) -> Result<&'a TrainingRoutine> {
    settings.routines.iter().find(|r| r.id == id).ok_or_else(|| Error::not_found("workout", id))
}
