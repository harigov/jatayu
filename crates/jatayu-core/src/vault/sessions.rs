//! Sessions of a goal's plan: matching them to workouts, and what the person
//! says about how one went. See `docs/plans/goals-and-plans.md`, 5.2.

use std::collections::HashSet;

use jiff::Timestamp;
use jiff::civil::Date;

use super::Vault;
use crate::error::{Error, Result};
use crate::health::{Activity, Workout};
use crate::id::{TaskId, WorkoutId};
use crate::record::RecordKind;
use crate::sitting::Outcome;
use crate::store::tasks::TaskQuery;
use crate::task::{Task, TaskStatus};

/// How long a session's note may be, in characters.
const MAX_FELT_CHARS: usize = 1000;

/// Whether a workout typed in has only just been opened to write in: no time
/// has gone by in it and no set in it is done. Opening the page is not training.
fn only_opened(workout: &Workout) -> bool {
    workout.source_id.is_none()
        && workout.external_id.is_empty()
        && workout.end.as_second() - workout.start.as_second() < 60
        && !workout.exercises.iter().flat_map(|e| &e.sets).any(|s| s.done_at.is_some())
}

impl Vault {
    /// Marks open session tasks due between `from` and `to` (inclusive) done
    /// when a workout on the same day matches them. Returns how many it
    /// marked. Idempotent.
    pub fn match_sessions(&self, from: Date, to: Date) -> Result<usize> {
        self.writable()?;
        if from > to {
            return Ok(0);
        }
        let zone = self.zone();
        let sessions = self.tasks(&TaskQuery { sessions: Some(true), ..Default::default() })?;
        // A workout belongs to one session at most. Remember every link
        // already stored, not only today's, so re-matching cannot hand the
        // same workout to another session.
        let mut linked: HashSet<WorkoutId> =
            sessions.iter().filter_map(|t| t.session.as_ref()?.workout_id).collect();
        // Only the workouts that could be on one of those days: this runs
        // after every workout saved, and a watch keeps years of them. A day
        // either side covers the zone; the day test below is exact.
        let window = (|| {
            let start = from.yesterday().ok()?.to_zoned(zone.clone()).ok()?.timestamp();
            let end = to.tomorrow().ok()?.tomorrow().ok()?.to_zoned(zone.clone()).ok()?.timestamp();
            Some((start, end))
        })();
        let listed = match window {
            Some((start, end))
                if i64::from((to - from).get_days()) < crate::health::MAX_RANGE_DAYS - 3 =>
            {
                self.list_workouts(start, end)
            }
            _ => self.all_workouts(),
        };
        let workouts = match listed {
            Ok(workouts) => workouts,
            Err(Error::Unsupported(_)) => Vec::new(),
            Err(e) => return Err(e),
        };
        // One being done step by step now says for itself when it is done, and
        // one left half way was not: its workout finishes nothing.
        let under_way = self.tasks_under_way()?;
        let half_way = self
            .sittings()?
            .into_iter()
            .filter(|s| s.task_id.is_some() && s.outcome == Some(Outcome::Closed) && !s.all_done());
        linked.extend(half_way.filter_map(|s| s.workout_id));
        let mut candidates: Vec<Task> = sessions
            .into_iter()
            .filter(|t| {
                t.status.is_open()
                    && !under_way.contains(&t.id)
                    && t.session.as_ref().is_some_and(|s| !s.unlinked && s.workout_id.is_none())
                    && t.due_date.is_some_and(|d| d >= from && d <= to)
            })
            .collect();
        candidates.sort_by_key(|t| (t.due_date, t.due_time, t.id));

        let mut matched: Vec<Task> = Vec::new();
        for mut task in candidates {
            let Some(due) = task.due_date else { continue };
            let Some(wanted_activity) = task.session.as_ref().map(|s| s.activity) else {
                continue;
            };
            let session_seconds = task
                .due_time
                .map(|t| {
                    i64::from(t.hour()) * 3600 + i64::from(t.minute()) * 60 + i64::from(t.second())
                })
                .unwrap_or(12 * 3600);
            let best = workouts
                .iter()
                .filter(|w| !linked.contains(&w.id) && !only_opened(w))
                .filter(|w| w.start.to_zoned(zone.clone()).date() == due)
                .filter(|w| match wanted_activity {
                    Some(activity) => w.activity.counts_as(activity),
                    None if w.activity == Activity::Flexibility => {
                        !w.exercises.is_empty() && self.is_stretching(&task)
                    }
                    None => !w.exercises.is_empty(),
                })
                .min_by_key(|w| {
                    let local = w.start.to_zoned(zone.clone());
                    let seconds = i64::from(local.hour()) * 3600
                        + i64::from(local.minute()) * 60
                        + i64::from(local.second());
                    ((seconds - session_seconds).abs(), w.start)
                });
            let Some(workout) = best else { continue };

            linked.insert(workout.id);
            task.status = TaskStatus::Done;
            task.completed_at = Some(workout.end);
            task.updated_at = Timestamp::now();
            if let Some(session) = task.session.as_mut() {
                session.workout_id = Some(workout.id);
            }
            matched.push(task);
        }

        if matched.is_empty() {
            return Ok(0);
        }
        let count = matched.len();
        // Written straight through the store, without `keep_server_fields`:
        // the task being saved already carries the link matching just chose.
        self.with_tasks(|t| t.put_tasks(&matched))?;
        for task in &matched {
            self.wrote(RecordKind::Task, task.id);
        }
        Ok(count)
    }

    /// Whether a goal's session is stretching, or has some in it. Ten minutes
    /// of it is not the lifting that was due the same day.
    fn is_stretching(&self, task: &Task) -> bool {
        let says = |words: &str| words.to_lowercase().contains("stretch");
        says(&task.title)
            || task.session.iter().flat_map(|s| &s.items).any(|item| {
                let known = || self.exercise_known("", &item.what).ok().flatten();
                says(&item.what) || known().is_some_and(|e| e.is_stretch())
            })
    }

    /// A logged workout that went onto a watch's own record of the same hour
    /// has that one's id from then on, so what pointed at `gone` points at
    /// `kept`.
    pub(in crate::vault) fn follow_merged_workout(
        &self,
        gone: WorkoutId,
        kept: WorkoutId,
    ) -> Result<()> {
        // One still open is being finished now, and is told by whoever does.
        for mut sitting in self.sittings()? {
            if !sitting.is_open() && sitting.workout_id == Some(gone) {
                sitting.workout_id = Some(kept);
                self.read(|u| u.store.put_sitting(&sitting))?;
                self.wrote(RecordKind::Sitting, sitting.id);
            }
        }
        if !self.supports_tasks() {
            return Ok(());
        }
        let mut moved: Vec<Task> = self
            .tasks(&TaskQuery { sessions: Some(true), ..Default::default() })?
            .into_iter()
            .filter(|t| t.session.as_ref().is_some_and(|s| s.workout_id == Some(gone)))
            .collect();
        if moved.is_empty() {
            return Ok(());
        }
        for task in &mut moved {
            if let Some(session) = task.session.as_mut() {
                session.workout_id = Some(kept);
            }
            task.updated_at = Timestamp::now();
        }
        self.with_tasks(|t| t.put_tasks(&moved))?;
        for task in &moved {
            self.wrote(RecordKind::Task, task.id);
        }
        Ok(())
    }

    /// Writes how a session went -- effort 1 to 10 and a note -- and fills
    /// the linked workout's effort.
    pub fn record_session(&self, id: TaskId, effort: Option<u8>, felt: &str) -> Result<Task> {
        self.writable()?;
        if let Some(effort) = effort
            && !(1..=10).contains(&effort)
        {
            return Err(Error::Invalid("a session’s effort is between 1 and 10".into()));
        }
        let mut task = self.task(id)?;
        let Some(session) = task.session.as_mut() else {
            return Err(Error::Invalid("only a session can be recorded".into()));
        };
        session.effort = effort;
        session.felt = felt.trim().chars().take(MAX_FELT_CHARS).collect();
        let workout_id = session.workout_id;
        task.updated_at = Timestamp::now();
        self.with_tasks(|t| t.put_task(&task))?;
        self.wrote(RecordKind::Task, task.id);

        if let (Some(effort), Some(workout_id)) = (effort, workout_id) {
            let changed = self.write_in(&self.gates.health, |u| {
                let health = u.health()?;
                let mut workout = match health.get_workout(workout_id) {
                    Ok(workout) => workout,
                    Err(Error::NotFound { .. }) => return Ok(false),
                    Err(e) => return Err(e),
                };
                workout.effort = Some(f64::from(effort));
                workout.updated_at = Timestamp::now();
                health.put_workouts(std::slice::from_ref(&workout))?;
                Ok(true)
            })?;
            if changed {
                self.wrote(RecordKind::Workout, workout_id);
            }
        }
        Ok(task)
    }

    /// The matched workout was not this session: unlinks it, reopens the
    /// session, and keeps matching away from it.
    pub fn unlink_session(&self, id: TaskId) -> Result<Task> {
        self.writable()?;
        let mut task = self.task(id)?;
        let Some(session) = task.session.as_mut() else {
            return Err(Error::Invalid("only a session can be unlinked".into()));
        };
        session.unlinked = true;
        session.workout_id = None;
        task.status = TaskStatus::Todo;
        task.completed_at = None;
        task.updated_at = Timestamp::now();
        self.with_tasks(|t| t.put_task(&task))?;
        self.wrote(RecordKind::Task, task.id);
        Ok(task)
    }
}
