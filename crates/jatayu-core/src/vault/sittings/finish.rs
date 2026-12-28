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
use crate::error::{Error, Result};
use crate::health::training::{self, Measure};
use crate::health::{Activity, ExerciseLog, ExercisePlan, OwnExercise, SetKind, WorkSet, Workout};
use crate::id::{BlockId, EntryId, GoalId, WorkoutId};
use crate::model::{Entry, Journal, local_date_in};
use crate::plan::FactEdit;
use crate::record::RecordKind;
use crate::richtext::RichDoc;
use crate::sitting::{
    Exercise, Outcome, PlannedSets, Sitting, SittingFrom, StepAsk, StepKind, StepState, parse_sets,
    with_weight,
};
use crate::store::tasks::TaskQuery;
use crate::task::{BlockKind, BlockSubject, TaskStarts, TaskStatus, TimeBlock};
use crate::tracker::Reading;

/// The least that exercise with no sets has to last to be a workout, in
/// seconds. Started and stopped again is not one.
const LEAST_WORKOUT_SECONDS: i64 = 60;

/// The most minutes a session is put on the calendar for, and exercise with no
/// sets is a workout for. A clock forgotten over a weekend is not a weekend's
/// work, and nobody can say how long that run was.
const MAX_LOGGED_MINUTES: i64 = 24 * 60;

impl Vault {
    /// Log what came of `sitting`, which has just ended, and mark it with what
    /// was made.
    pub(super) fn finish_sitting(&self, sitting: &mut Sitting) -> Result<()> {
        if sitting.outcome == Some(Outcome::Dropped) {
            self.unlog(sitting);
            return Ok(());
        }
        if sitting.done() == 0 && !sitting.is_clock() {
            return Ok(());
        }
        let ended = sitting.ended_at.unwrap_or(sitting.last_at);
        // Left alone half way, a task is not done; it was begun, that is all.
        let done = sitting.outcome == Some(Outcome::Finished) || sitting.all_done();

        let logs = self.exercise_logs(sitting);
        // A run or a yoga session has no sets, and was exercise all the same.
        let lasted = ended.as_second() - sitting.started_at.as_second();
        let exercise = sitting.activity.is_some()
            && (LEAST_WORKOUT_SECONDS..=MAX_LOGGED_MINUTES * 60).contains(&lasted);
        if !logs.is_empty() || exercise {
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

    /// Take back what was logged of one that was ended for being left alone,
    /// taken up again, and then thrown away. It is all in Recently deleted.
    /// A watch's own record of the hour stays, without the sets.
    fn unlog(&self, sitting: &mut Sitting) {
        let told = |what: &str, result: Result<()>| match result {
            Ok(()) | Err(Error::NotFound { .. }) => {}
            Err(error) => tracing::warn!(%error, "taking back a session’s {what} failed"),
        };
        if let Some(id) = sitting.workout_id.take() {
            let gone = self.with_health(|h| h.get_workout(id)).and_then(|held| {
                if held.source_id.is_none() && held.external_id.is_empty() {
                    return self.delete_workout(id);
                }
                self.save_workout(&Workout { exercises: Vec::new(), ..held }).map(|_| ())
            });
            told("workout", gone);
        }
        if let Some(id) = sitting.block_id.take() {
            told("time on the calendar", self.delete_block(id));
        }
        if let Some(id) = sitting.entry_id.take() {
            told("line in the journal", self.delete_entry(id));
        }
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

    fn exercise_logs(&self, sitting: &mut Sitting) -> Vec<ExerciseLog> {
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
                        kind: if step.warmup { SetKind::Warmup } else { SetKind::Working },
                        done_at: step.at,
                    }
                })
                .collect();
            if sets.is_empty() {
                continue;
            }
            if exercise.exercise.is_empty() {
                exercise.exercise = self.own_exercise(&exercise.name, exercise.measure);
            }
            // Warmed up for and then left is no try at it, so not a miss.
            let tried = sets.iter().any(|s| s.kind != SetKind::Warmup);
            let plan = tried.then_some(ExercisePlan {
                sets: exercise.planned.sets,
                reps: exercise.planned.reps,
                weight_kg: exercise.planned.weight_kg,
                eased: exercise.eased,
            });
            let name = match training::exercise(&exercise.exercise) {
                Some(info) => info.name,
                None => exercise.name.clone(),
            };
            // The same exercise planned twice, five heavy and then three light,
            // is two logs: what comes next is worked out from each.
            logs.push(ExerciseLog {
                exercise: exercise.exercise.clone(),
                name,
                sets,
                note: String::new(),
                plan,
            });
        }
        logs
    }

    /// The id of an exercise neither the library nor they had: theirs from now
    /// on, so that its next weight can be found by it.
    pub(in crate::vault) fn own_exercise(&self, name: &str, measure: Measure) -> String {
        let named = |e: &OwnExercise| e.name.trim().eq_ignore_ascii_case(name.trim());
        let kept = self.health_settings().ok().and_then(|s| s.exercises.into_iter().find(named));
        if let Some(own) = kept {
            return own.id;
        }
        let own = OwnExercise {
            id: String::new(),
            name: name.to_string(),
            primary: Vec::new(),
            secondary: Vec::new(),
            measure,
            equipment: String::new(),
        };
        self.save_own_exercise(&own).map(|own| own.id).unwrap_or_else(|error| {
            // There is a limit to how many are kept. The sets were still done.
            tracing::warn!(%error, "keeping a session’s exercise failed");
            format!("own:{}", uuid::Uuid::now_v7())
        })
    }

    fn workout_of(
        &self,
        sitting: &Sitting,
        id: WorkoutId,
        exercises: Vec<ExerciseLog>,
        ended: Timestamp,
    ) -> Workout {
        // One begun by a version that did not say yet asks its task.
        let asked = || self.task(sitting.task_id?).ok()?.session?.activity;
        let activity = sitting.activity.or_else(asked).unwrap_or(Activity::StrengthTraining);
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

    /// Today's weights become the ones the saved workouts, the goal's sessions
    /// to come and its plan speak of. A lighter day, chosen, changes none.
    fn raise_weights(&self, sitting: &Sitting, ended: Timestamp) {
        let lifted: Vec<Lifted> = sitting
            .exercises
            .iter()
            .filter(|e| e.measure == Measure::WeightReps && !e.eased)
            .filter_map(|e| Lifted::of(sitting, e))
            .collect();
        if lifted.is_empty() {
            return;
        }
        if let Err(error) = self.raise_routines(sitting, &lifted) {
            tracing::warn!(%error, "keeping today’s weights in the saved workouts failed");
        }
        if let Err(error) = self.raise_sessions(sitting, &lifted) {
            tracing::warn!(%error, "keeping today’s weights in the goal’s sessions failed");
        }
        if let Some(goal) = sitting.goal_id
            && let Err(error) = self.raise_facts(goal, &lifted, ended)
        {
            tracing::warn!(%error, "keeping today’s weights in the goal’s plan failed");
        }
    }

    /// A goal's sessions say their weights in words, "5×5 @ 80 kg", and the
    /// next one says today's: this task, whose repeat is made from it, and the
    /// ones still to come that asked for what this one did. One that asks for
    /// another weight was given it.
    fn raise_sessions(&self, sitting: &Sitting, lifted: &[Lifted]) -> Result<()> {
        let Some(goal) = sitting.goal_id else { return Ok(()) };
        let pounds = self.health_settings()?.units.lifting_pounds();
        let sessions = self.tasks(&TaskQuery { sessions: Some(true), ..Default::default() })?;
        for mut task in sessions {
            let mine = sitting.task_id == Some(task.id);
            let Some(session) = task.session.as_mut().filter(|s| s.goal_id == goal) else {
                continue;
            };
            if !mine && !task.status.is_open() {
                continue;
            }
            let mut changed = false;
            for item in &mut session.items {
                let Some(written) = parse_sets(&item.target) else { continue };
                let planned = written.planned;
                let Some(done) = lifted
                    .iter()
                    .filter(|l| l.exercise.name.eq_ignore_ascii_case(item.what.trim()))
                    .find(|l| l.asked_for(planned.sets, planned.reps, planned.weight_kg))
                else {
                    continue;
                };
                if let Some(target) = with_weight(&item.target, done.weight, pounds) {
                    changed |= target != item.target;
                    item.target = target;
                }
            }
            if changed {
                task.updated_at = Timestamp::now();
                self.with_tasks(|t| t.put_task(&task))?;
                self.wrote(RecordKind::Task, task.id);
            }
        }
        Ok(())
    }

    fn raise_routines(&self, sitting: &Sitting, lifted: &[Lifted]) -> Result<()> {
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
                let same = |l: &&Lifted| {
                    let planned = &l.exercise.planned;
                    l.exercise.exercise == item.exercise
                        && planned.sets == item.sets
                        && planned.reps == item.reps
                };
                // Workout A and Workout B both squat, and it is the one bar.
                // Another workout with a weight of its own keeps it.
                let asked = lifted
                    .iter()
                    .filter(same)
                    .find(|l| l.asked_for(item.sets, item.reps, item.weight_kg));
                let Some(done) = asked.or_else(|| lifted.iter().filter(same).find(|_| mine)) else {
                    continue;
                };
                if item.weight_kg != Some(done.weight) {
                    item.weight_kg = Some(done.weight);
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
    fn raise_facts(&self, goal: GoalId, lifted: &[Lifted], ended: Timestamp) -> Result<()> {
        let Some(plan) = self.goal(goal)?.plan else { return Ok(()) };
        let mut edits: Vec<FactEdit> = Vec::new();
        for fact in &plan.facts {
            // The value is a weight and nothing else.
            if parse_sets(&format!("1×1 @ {}", fact.value)).is_none() {
                continue;
            }
            let made = lifted
                .iter()
                .filter(|l| is_about(&fact.key, &l.exercise.name))
                .filter_map(|l| l.made)
                .fold(None, heavier);
            let Some(made) = made else { continue };
            let pounds = fact.value.to_lowercase().contains("lb");
            let shown = if pounds { made / 0.453_592_37 } else { made };
            let shown = (shown * 10.0).round() / 10.0;
            let value = format!("{shown} {}", if pounds { "lb" } else { "kg" });
            if value != fact.value {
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
        // A clock on a task is time spent on it, which finishes nothing. On a
        // run long enough to be one, it is the run.
        let finishes = !sitting.is_clock() || sitting.workout_id.is_some();
        let Some(id) = sitting.task_id.filter(|_| finishes) else { return };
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
        let mut block = TimeBlock::new(subject, sitting.started_at, minutes, &self.zone_name())
            .of_kind(BlockKind::Actual);
        block.id = *sitting.block_id.get_or_insert_with(BlockId::new);
        // The words it was given, whatever it was on. A task or a project says
        // its own name otherwise.
        block.title = match &sitting.from {
            SittingFrom::Clock { title, .. } if !title.trim().is_empty() => title.trim().into(),
            _ if subject == BlockSubject::Adhoc => sitting.name.clone(),
            _ => String::new(),
        };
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
        let kept = std::mem::take(&mut sitting.answered);
        for step in sitting.steps.iter().filter(|s| s.state == StepState::Done) {
            let Some(did) = &step.did else { continue };
            if step.ask.is_none() {
                continue;
            }
            sitting.answered.push(step.id);
            // Finished once already, and taken up again.
            if kept.contains(&step.id) {
                continue;
            }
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

/// An exercise that was done today, not made lighter by choice.
struct Lifted<'a> {
    exercise: &'a Exercise,
    /// The most that was lifted for a whole set of what was planned.
    made: Option<f64>,
    /// What the bar is at now: that, or what the day was planned at when it
    /// came to less, which is tried again.
    weight: f64,
}

impl<'a> Lifted<'a> {
    /// `None` for one that was skipped, and one done with no weight.
    fn of(sitting: &Sitting, exercise: &'a Exercise) -> Option<Self> {
        let PlannedSets { reps, weight_kg, .. } = exercise.planned;
        let done: Vec<_> = sitting
            .steps
            .iter()
            .filter(|s| s.exercise == Some(exercise.id) && s.is_working_set())
            .filter(|s| s.state == StepState::Done)
            .filter_map(|s| s.did.as_ref())
            .collect();
        if done.is_empty() {
            return None;
        }
        let made = done
            .iter()
            .filter(|did| did.reps >= reps)
            .filter_map(|did| did.weight_kg)
            .fold(None, heavier);
        let weight = made.into_iter().chain(weight_kg).fold(None, heavier)?;
        Some(Self { exercise, made, weight })
    }

    /// Whether these sets, at this weight, are what it was before today's
    /// weight was worked out.
    fn asked_for(&self, sets: u32, reps: Option<u32>, weight_kg: Option<f64>) -> bool {
        let planned = &self.exercise.planned;
        let same = |held: f64, was: Option<f64>| was.is_some_and(|w| (w - held).abs() < 0.3);
        (planned.sets, planned.reps) == (sets, reps)
            && weight_kg.is_none_or(|held| {
                same(held, self.exercise.why.map(|w| w.last_kg)) || same(held, planned.weight_kg)
            })
    }
}

fn heavier(most: Option<f64>, weight: f64) -> Option<f64> {
    Some(most.map_or(weight, |most| most.max(weight)))
}

/// Whether a plan's fact is about this exercise: "squat", "Squat working
/// weight", and not "front squat".
fn is_about(key: &str, exercise: &str) -> bool {
    const FILLER: &[&str] =
        &["working", "weight", "current", "now", "today", "barbell", "5x5", "5×5"];
    let words = |text: &str| -> Vec<String> {
        text.to_lowercase()
            .split(|c: char| !c.is_alphanumeric() && c != '×')
            .filter(|w| !w.is_empty() && !FILLER.contains(w))
            .map(str::to_string)
            .collect()
    };
    let key = words(key);
    !key.is_empty() && key == words(exercise)
}

#[cfg(test)]
mod tests {
    use super::is_about;

    #[test]
    fn a_fact_is_about_the_one_exercise_it_names() {
        assert!(is_about("Squat", "squat"));
        assert!(is_about("Squat working weight", "Squat"));
        assert!(is_about("overhead-press (5×5)", "Overhead press"));
        assert!(is_about("Bench", "Barbell bench"));
        assert!(!is_about("Front squat", "Squat"));
        assert!(!is_about("Working weight", "Squat"));
        assert!(!is_about("Squat", "Front squat"));
    }
}
