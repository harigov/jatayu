//! What the Sessions list shows: today's, the saved ones, and the ready-made
//! ones for somebody with none.

use jiff::Timestamp;

use crate::error::Result;
use crate::health::{TrainingRoutine, training};
use crate::sitting::{
    Blueprint, Outcome, Planned, PlannedSets, SessionLook, SessionsOverview, Sitting, SittingFrom,
    Startable, kits, steps_of,
};
use crate::store::tasks::TaskQuery;
use crate::task::{Task, TaskStatus};
use crate::vault::Vault;

use super::start::{Past, look_of, same_workout};

/// The hour, local, up to which yesterday evening's sessions are still listed.
const SMALL_HOURS: i8 = 4;

impl Vault {
    pub fn sessions_overview(&self, now: Timestamp) -> Result<SessionsOverview> {
        let open = self.open_sittings()?;
        let mut out = SessionsOverview {
            today: self.sessions_today(&open, now)?,
            ..SessionsOverview::default()
        };

        let recent = self.sittings()?;
        let last = |from: &SittingFrom| {
            let done = recent
                .iter()
                .filter(|s| s.done() > 0 && s.outcome != Some(Outcome::Dropped))
                .filter(|s| s.from == *from);
            done.filter_map(|s| s.ended_at).max()
        };
        let mut have: Vec<String> = Vec::new();
        for saved in self.saved_sessions()? {
            let from = SittingFrom::Saved { id: saved.id };
            let plan = steps_of(&saved.steps, saved.rounds);
            let sitting = listed(&saved.name, saved.look, from, plan, now);
            out.saved.push(Startable { last_done: saved.last_done, ..Startable::of(&sitting) });
            have.push(saved.kit);
        }
        let workouts = self.health_settings().map(|s| s.routines).unwrap_or_default();
        for workout in &workouts {
            let from = SittingFrom::Workout { id: workout.id.clone() };
            let last_done = last(&from);
            let plan = plain_sets(workout);
            let look = look_of(&plan, SessionLook::Workout);
            let sitting = listed(&workout.name, look, from, plan, now);
            out.saved.push(Startable { last_done, ..Startable::of(&sitting) });
        }
        out.saved.sort_by_key(|s| std::cmp::Reverse(s.last_done));

        for kit in kits() {
            let workout = kit.steps.is_empty();
            // Somebody with workouts of their own has no use for a beginner's.
            // Stretches they kept are not one.
            let kept = match kit.look {
                SessionLook::Workout => out.saved.iter().any(|s| s.look == SessionLook::Workout),
                _ => {
                    kit.workouts(false).iter().any(|w| workouts.iter().any(|k| same_workout(k, w)))
                }
            };
            if have.contains(&kit.id) || kept {
                continue;
            }
            let from = SittingFrom::Kit { id: kit.id };
            let row = if workout {
                Startable {
                    name: kit.name,
                    ..Startable::of(&self.sitting_from(&from, Past::Skip, now)?)
                }
            } else {
                let plan = steps_of(&kit.steps, kit.rounds);
                Startable::of(&listed(&kit.name, kit.look, from, plan, now))
            };
            out.ready.push(row);
        }
        for row in out.saved.iter_mut() {
            row.sitting = open.iter().find(|s| s.from == row.from).map(|s| s.id);
        }
        out.open = open;
        Ok(out)
    }

    /// The tasks due today that say what they start: a goal's sessions, and
    /// tasks that start something saved. An ordinary task has its own Start,
    /// where it is listed.
    fn sessions_today(&self, open: &[Sitting], now: Timestamp) -> Result<Vec<Startable>> {
        if !self.supports_tasks() {
            return Ok(Vec::new());
        }
        let local = now.to_zoned(self.zone());
        let today = local.date();
        let from =
            if local.hour() < SMALL_HOURS { today.yesterday().unwrap_or(today) } else { today };
        let mut tasks: Vec<Task> = self
            .tasks(&TaskQuery { due_from: Some(from), due_to: Some(today), ..Default::default() })?
            .into_iter()
            .filter(|t| t.session.is_some() || t.starts.is_some())
            .filter(|t| t.status.is_open() || t.status == TaskStatus::Done)
            // Yesterday's are only for finishing off.
            .filter(|t| t.due_date == Some(today) || t.status.is_open())
            .collect();
        tasks.sort_by_key(|t| (t.due_date, t.due_time.is_none(), t.due_time, t.id));
        let mut out = Vec::with_capacity(tasks.len());
        for task in tasks {
            // A row says the exercises: today's weights, worked out from every
            // workout so far, are for when it is opened.
            let from = SittingFrom::Task { id: task.id };
            let Ok(sitting) = self.sitting_from(&from, Past::Skip, now) else { continue };
            let under_way = open
                .iter()
                .find(|s| s.task_id == Some(task.id) && s.is_clock() == sitting.is_clock());
            let goal = sitting.goal_id.and_then(|id| self.goal(id).ok()).map(|g| g.title);
            out.push(Startable {
                time: task.due_time,
                goal,
                done: task.status == TaskStatus::Done,
                sitting: under_way.map(|s| s.id),
                ..Startable::of(&sitting)
            });
        }
        Ok(out)
    }
}

/// A sitting only for reading a row off.
fn listed(
    name: &str,
    look: SessionLook,
    from: SittingFrom,
    plan: Vec<Planned>,
    now: Timestamp,
) -> Sitting {
    let name = name.to_string();
    Blueprint { name, look, activity: None, from, goal_id: None, task_id: None, plan }.sitting(now)
}

/// A saved workout's sets as they are saved, for a row that names the
/// exercises: working out today's weights is for when it is opened.
fn plain_sets(workout: &TrainingRoutine) -> Vec<Planned> {
    workout
        .items
        .iter()
        .map(|item| (item, training::exercise(&item.exercise)))
        .map(|(item, info)| Planned::Sets {
            name: if item.name.is_empty() { item.exercise.clone() } else { item.name.clone() },
            exercise: item.exercise.clone(),
            measure: Default::default(),
            planned: PlannedSets {
                sets: item.sets.max(1),
                reps: item.reps,
                weight_kg: item.weight_kg,
                seconds: item.seconds.map(|s| s.round() as u32),
                metres: None,
            },
            rest_seconds: item.rest_seconds.unwrap_or(90),
            ramp: None,
            stretch: item.reps.is_none() && info.is_some_and(|i| i.is_stretch()),
            sides: false,
            why: None,
        })
        .collect()
}
