//! What comes of a session once it is over, put where such a thing already
//! goes: a workout in Health, an hour on the calendar, a line in the journal, a
//! reading on a tracker, and the task it did marked done.
//!
//! The workout is what somebody would miss, so failing to write it fails the
//! whole press, and the session is still there to be finished again: the
//! workout is written under an id kept from the first try, so it is not written
//! twice. The rest is worth a warning in the log and no more.

use jiff::Timestamp;

use super::super::Vault;
use crate::error::Result;
use crate::health::training::{self, Measure};
use crate::health::{Activity, ExerciseLog, ExercisePlan, OwnExercise, SetKind, WorkSet, Workout};
use crate::id::{BlockId, EntryId, GoalId, WorkoutId};
use crate::model::{Entry, Journal, local_date_in};
use crate::plan::FactEdit;
use crate::richtext::RichDoc;
use crate::sitting::{
    Exercise, Outcome, PlannedSets, Sitting, SittingFrom, StepAsk, StepKind, StepState, parse_sets,
};
use crate::task::{BlockKind, BlockSubject, TaskStarts, TaskStatus, TimeBlock};
use crate::tracker::Reading;

/// The most minutes a session is put on the calendar for. A clock forgotten
/// over a weekend is not a weekend's work.
const MAX_LOGGED_MINUTES: i64 = 24 * 60;

impl Vault {
    /// Log what came of `sitting`, which has just ended, and mark it with what
    /// was made.
    pub(super) fn finish_sitting(&self, sitting: &mut Sitting) -> Result<()> {
        let nothing = sitting.done() == 0 && !sitting.is_clock();
        if sitting.outcome == Some(Outcome::Dropped) || nothing {
            return Ok(());
        }
        let ended = sitting.ended_at.unwrap_or(sitting.last_at);
        // Left alone half way, a task is not done; it was begun, that is all.
        let done = sitting.outcome == Some(Outcome::Finished) || sitting.all_done();

        let logs = self.exercise_logs(sitting)?;
        if !logs.is_empty() {
            let id = *sitting.workout_id.get_or_insert_with(WorkoutId::new);
            self.keep_ids(sitting)?;
            if done {
                self.link_task(sitting, id);
            }
            let saved = self.save_workout(&self.workout_of(sitting, id, logs, ended))?;
            // Onto the watch's own record of the same hour, which has its id.
            sitting.workout_id = Some(saved.id);
            self.raise_weights(sitting, ended);
        }
        if done {
            self.finish_task(sitting, ended);
            self.mark_last_done(sitting, ended);
        }
        if sitting.look.logs_time() {
            self.log_time(sitting, ended);
        }
        self.write_answers(sitting, ended);
        Ok(())
    }

    /// The ids about to be written under, stored while the sitting is still
    /// open, so that trying again writes the same things and no more.
    fn keep_ids(&self, sitting: &Sitting) -> Result<()> {
        let mut open = self.sitting(sitting.id)?;
        if open.workout_id == sitting.workout_id {
            return Ok(());
        }
        open.workout_id = sitting.workout_id;
        self.read(|u| u.store.put_sitting(&open))
    }

    // ---- the workout --------------------------------------------------------

    fn exercise_logs(&self, sitting: &mut Sitting) -> Result<Vec<ExerciseLog>> {
        let mut logs: Vec<ExerciseLog> = Vec::new();
        let steps = &sitting.steps;
        for exercise in &mut sitting.exercises {
            let sets: Vec<WorkSet> = steps
                .iter()
                .filter(|s| s.exercise == Some(exercise.id))
                .filter(|s| s.kind == StepKind::Set && s.state == StepState::Done)
                .map(|step| {
                    let did = step.did.clone().unwrap_or_default();
                    WorkSet {
                        reps: did.reps,
                        weight_kg: did.weight_kg,
                        seconds: did.seconds.map(f64::from),
                        metres: did.metres,
                        rpe: None,
                        kind: SetKind::Working,
                        done_at: step.at,
                    }
                })
                .collect();
            if sets.is_empty() {
                continue;
            }
            if exercise.exercise.is_empty() {
                // One neither the library nor they had: theirs from now on, so
                // that its next weight can be found by it.
                exercise.exercise = self
                    .save_own_exercise(&OwnExercise {
                        id: String::new(),
                        name: exercise.name.clone(),
                        primary: Vec::new(),
                        secondary: Vec::new(),
                        measure: exercise.measure,
                        equipment: String::new(),
                    })?
                    .id;
            }
            let plan = ExercisePlan {
                sets: exercise.planned.sets,
                reps: exercise.planned.reps,
                weight_kg: exercise.planned.weight_kg,
                eased: exercise.eased,
            };
            let name = match training::exercise(&exercise.exercise) {
                Some(info) => info.name,
                None => exercise.name.clone(),
            };
            match logs.iter_mut().find(|l| l.exercise == exercise.exercise) {
                Some(log) => log.sets.extend(sets),
                None => logs.push(ExerciseLog {
                    exercise: exercise.exercise.clone(),
                    name,
                    sets,
                    note: String::new(),
                    plan: Some(plan),
                }),
            }
        }
        Ok(logs)
    }

    fn workout_of(
        &self,
        sitting: &Sitting,
        id: WorkoutId,
        exercises: Vec<ExerciseLog>,
        ended: Timestamp,
    ) -> Workout {
        let activity = sitting
            .task_id
            .and_then(|id| self.task(id).ok())
            .and_then(|t| t.session.and_then(|s| s.activity))
            .unwrap_or(Activity::StrengthTraining);
        let start = sitting.started_at;
        let offset = start.to_zoned(self.zone()).offset().seconds() / 60;
        Workout {
            id,
            activity,
            name: sitting.name.clone(),
            start,
            end: ended.max(start),
            offset_min: i16::try_from(offset).unwrap_or(0),
            active_energy_kcal: None,
            total_energy_kcal: None,
            distance_m: None,
            elevation_up_m: None,
            avg_hr: None,
            max_hr: None,
            effort: sitting.effort.map(f64::from),
            indoor: None,
            source: String::new(),
            source_id: None,
            external_id: String::new(),
            route: None,
            note: sitting.felt.clone(),
            exercises,
            key: String::new(),
            hidden: false,
            created_at: start,
            updated_at: ended,
        }
    }

    /// Today's weights become the ones the saved workouts and the goal's plan
    /// speak of. A lighter day, chosen, changes neither.
    fn raise_weights(&self, sitting: &Sitting, ended: Timestamp) {
        let lifted: Vec<(&Exercise, f64)> = sitting
            .exercises
            .iter()
            .filter(|e| e.measure == Measure::WeightReps && !e.eased)
            .filter_map(|e| Some((e, heaviest(sitting, e)?)))
            .collect();
        if lifted.is_empty() {
            return;
        }
        if let Err(error) = self.raise_routines(sitting, &lifted) {
            tracing::warn!(%error, "keeping today’s weights in the saved workouts failed");
        }
        if let Some(goal) = sitting.goal_id
            && let Err(error) = self.raise_facts(goal, &lifted, ended)
        {
            tracing::warn!(%error, "keeping today’s weights in the goal’s plan failed");
        }
    }

    fn raise_routines(&self, sitting: &Sitting, lifted: &[(&Exercise, f64)]) -> Result<()> {
        let settings = self.health_settings()?;
        let own = match &sitting.from {
            SittingFrom::Workout { id } => Some(id.clone()),
            SittingFrom::Task { id } => match self.task(*id).ok().and_then(|t| t.starts) {
                Some(TaskStarts::Workout { id }) => Some(id),
                _ => None,
            },
            _ => None,
        };
        for mut routine in settings.routines {
            let mine = own.as_ref() == Some(&routine.id);
            let mut changed = false;
            for item in &mut routine.items {
                let Some((exercise, weight)) = lifted.iter().find(|(e, _)| {
                    e.exercise == item.exercise
                        && e.planned.sets == item.sets
                        && e.planned.reps == item.reps
                }) else {
                    continue;
                };
                // Workout A and Workout B both squat, and it is the one bar.
                // Another workout with a weight of its own keeps it.
                let shared = item.weight_kg.is_none_or(|held| {
                    exercise.why.is_some_and(|w| (w.last_kg - held).abs() < 0.3)
                });
                if (mine || shared) && item.weight_kg != Some(*weight) {
                    item.weight_kg = Some(*weight);
                    changed = true;
                }
            }
            if changed {
                self.save_training_routine(&routine)?;
            }
        }
        Ok(())
    }

    /// A plan's fact about an exercise ("squat: 140 kg") says what was lifted.
    /// Only a fact that is there: a plan that keeps none gets none.
    fn raise_facts(
        &self,
        goal: GoalId,
        lifted: &[(&Exercise, f64)],
        ended: Timestamp,
    ) -> Result<()> {
        let Some(plan) = self.goal(goal)?.plan else { return Ok(()) };
        let mut edits = Vec::new();
        for (exercise, weight) in lifted {
            let name = exercise.name.to_lowercase();
            let fact = plan.facts.iter().find(|f| {
                f.key.to_lowercase().contains(&name)
                    // The value is a weight and nothing else.
                    && parse_sets(&format!("1×1 @ {}", f.value)).is_some()
            });
            if let Some(fact) = fact {
                let pounds = fact.value.to_lowercase().contains("lb");
                let shown = if pounds { weight / 0.453_592_37 } else { *weight };
                let shown = (shown * 10.0).round() / 10.0;
                let value = format!("{shown} {}", if pounds { "lb" } else { "kg" });
                edits.push(FactEdit { key: fact.key.clone(), value: Some(value) });
            }
        }
        if !edits.is_empty() {
            let today = local_date_in(ended, &self.zone_name());
            self.set_plan_facts(goal, edits, "Lifted in a session", today)?;
        }
        Ok(())
    }

    // ---- the task -----------------------------------------------------------

    /// Tie the goal's session to its workout before the workout is written, so
    /// that matching finds it taken.
    fn link_task(&self, sitting: &Sitting, workout: WorkoutId) {
        let Some(id) = sitting.task_id else { return };
        let linked = self.task(id).and_then(|mut task| {
            let Some(session) = task.session.as_mut() else { return Ok(()) };
            session.workout_id = Some(workout);
            session.unlinked = false;
            self.with_tasks(|t| t.put_task(&task))
        });
        if let Err(error) = linked {
            tracing::warn!(%error, "tying a session to its workout failed");
        }
    }

    fn finish_task(&self, sitting: &Sitting, ended: Timestamp) {
        // A clock on a task is time spent on it, which finishes nothing.
        let Some(id) = sitting.task_id.filter(|_| !sitting.is_clock()) else { return };
        let saved = self.task(id).and_then(|mut task| {
            if let Some(session) = task.session.as_mut() {
                session.effort = sitting.effort.or(session.effort);
                if !sitting.felt.is_empty() {
                    session.felt = sitting.felt.chars().take(1000).collect();
                }
            }
            if task.status != TaskStatus::Done {
                task.status = TaskStatus::Done;
                task.completed_at = Some(ended);
            }
            task.updated_at = Timestamp::now();
            self.save_task(&task)
        });
        if let Err(error) = saved {
            tracing::warn!(%error, "marking a session’s task done failed");
        }
    }

    fn mark_last_done(&self, sitting: &Sitting, ended: Timestamp) {
        let id = match &sitting.from {
            SittingFrom::Saved { id } => Some(*id),
            SittingFrom::Task { id } => match self.task(*id).ok().and_then(|t| t.starts) {
                Some(TaskStarts::Saved { id }) => Some(id),
                _ => None,
            },
            _ => None,
        };
        let Some(id) = id else { return };
        // Deleted while it was under way: there is nothing to mark.
        if let Ok(mut saved) = self.saved_session(id) {
            saved.last_done = Some(ended);
            if let Err(error) = self.put_saved_session(&saved) {
                tracing::warn!(%error, "marking a saved session done failed");
            }
        }
    }

    // ---- time, words and readings -------------------------------------------

    fn log_time(&self, sitting: &mut Sitting, ended: Timestamp) {
        let minutes = (sitting.seconds(ended) / 60).min(MAX_LOGGED_MINUTES);
        if minutes < 1 {
            return;
        }
        let subject = match (&sitting.from, sitting.task_id) {
            (SittingFrom::Clock { subject, .. }, _) => *subject,
            (_, Some(id)) if self.task(id).is_ok() => BlockSubject::Task { id },
            _ => BlockSubject::Adhoc,
        };
        let minutes = u32::try_from(minutes).unwrap_or(1);
        let mut block =
            TimeBlock::new(subject, sitting.started_at, minutes, &self.zone_name())
                .of_kind(BlockKind::Actual);
        block.id = *sitting.block_id.get_or_insert_with(BlockId::new);
        if subject == BlockSubject::Adhoc {
            block.title = sitting.name.clone();
        }
        block.notes = sitting.felt.clone();
        if let Some(goal) = sitting.goal_id.and_then(|id| self.goal(id).ok()) {
            block.purpose = Some(goal.purpose());
        }
        if let Err(error) = self.save_block(&block) {
            sitting.block_id = None;
            tracing::warn!(%error, "putting a session’s time on the calendar failed");
        }
    }

    fn write_answers(&self, sitting: &mut Sitting, ended: Timestamp) {
        let zone = self.zone_name();
        let mut written: Vec<(String, String)> = Vec::new();
        for step in sitting.steps.iter().filter(|s| s.state == StepState::Done) {
            let Some(did) = &step.did else { continue };
            match &step.ask {
                Some(StepAsk::Journal) if !did.text.trim().is_empty() => {
                    written.push((step.what.clone(), did.text.trim().to_string()));
                }
                Some(StepAsk::Tracker { id }) => {
                    let Some(value) = did.value else { continue };
                    let reading = Reading::at(*id, step.at.unwrap_or(ended), &zone, value);
                    if let Err(error) = self.save_reading(&reading) {
                        tracing::warn!(%error, "keeping a session’s reading failed");
                    }
                }
                _ => {}
            }
        }
        if written.is_empty() {
            return;
        }
        let text = match written.as_slice() {
            [(_, only)] => only.clone(),
            many => many
                .iter()
                .map(|(what, text)| format!("**{what}**\n\n{text}"))
                .collect::<Vec<_>>()
                .join("\n\n"),
        };
        match self.write_in_journal(sitting, &text, &zone) {
            Ok(id) => sitting.entry_id = Some(id),
            // The words are still on the sitting's own steps.
            Err(error) => tracing::warn!(%error, "writing a session’s answers down failed"),
        }
    }

    fn write_in_journal(&self, sitting: &Sitting, text: &str, zone: &str) -> Result<EntryId> {
        // Their own journal, the first in the sidebar.
        let own = self
            .journals()?
            .into_iter()
            .filter(|j| !j.assistant && !j.plans)
            .min_by_key(|j| (j.sort_order, j.created_at));
        let journal = match own {
            Some(journal) => journal,
            None => {
                let journal = Journal::new("Journal");
                self.save_journal(&journal)?;
                journal
            }
        };
        let mut entry = Entry::new(journal.id, zone);
        entry.title = sitting.name.clone();
        entry.body = RichDoc::from_markdown(text);
        // One begun before midnight belongs to the day it closed.
        entry.local_date = local_date_in(sitting.started_at, zone);
        self.save_entry(&entry, None)?;
        Ok(entry.id)
    }
}

/// The most that was lifted for a whole set, or what the day was planned at
/// when no set came to it.
fn heaviest(sitting: &Sitting, exercise: &Exercise) -> Option<f64> {
    let PlannedSets { reps, weight_kg, .. } = exercise.planned;
    let made = sitting
        .steps
        .iter()
        .filter(|s| s.exercise == Some(exercise.id) && s.state == StepState::Done)
        .filter_map(|s| s.did.as_ref())
        .filter(|did| did.reps >= reps)
        .filter_map(|did| did.weight_kg)
        .fold(None, |most: Option<f64>, w| Some(most.map_or(w, |m| m.max(w))));
    match (made, weight_kg) {
        (Some(made), Some(planned)) => Some(made.max(planned)),
        (made, planned) => made.or(planned),
    }
}
