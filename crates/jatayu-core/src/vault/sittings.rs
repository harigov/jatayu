//! Sessions gone through step by step, as the vault sees them. See
//! [`crate::sitting`].
//!
//! A sitting is written to from several sides at once -- the pane on the
//! computer, a phone's lock screen sending what was pressed with no signal,
//! the assistant -- so nothing here takes a whole sitting back from a caller.
//! What was pressed comes in as acts, and they are applied to the sitting as
//! it is now, under a lock: [`Vault::act_on_sitting`].

mod finish;
mod overview;
mod start;

use start::Past;

use std::sync::PoisonError;

use jiff::{SignedDuration, Timestamp};

use super::Vault;
use crate::error::{Error, Result};
use crate::id::{SavedSessionId, SittingId, TaskId};
use crate::record::RecordKind;
use crate::sitting::{
    IDLE_HOURS, KEEP_DAYS, MAX_SAVED, Outcome, SavedSession, Sitting, SittingFrom, StampedAct,
    StepState, TodayChange,
};
use crate::task::TaskStatus;

/// How far ahead of the vault's clock a press may say it was. A phone set a
/// few minutes fast is still right about how long a rest has gone on; one set
/// to next week is not.
const AHEAD_SECONDS: i64 = 10 * 60;

impl Vault {
    // ---- saved sessions -----------------------------------------------------

    /// Every saved session, oldest first.
    pub fn saved_sessions(&self) -> Result<Vec<SavedSession>> {
        self.read(|u| u.store.saved_sessions())
    }

    pub fn saved_session(&self, id: SavedSessionId) -> Result<SavedSession> {
        self.saved_sessions()?
            .into_iter()
            .find(|s| s.id == id)
            .ok_or_else(|| Error::not_found("saved session", id))
    }

    /// Save one, new or changed, and answer with it as it was stored.
    pub fn save_saved_session(&self, saved: &SavedSession) -> Result<SavedSession> {
        self.writable()?;
        let mut saved = saved.clone();
        saved.check()?;
        let kept = self.saved_sessions()?;
        if kept.len() >= MAX_SAVED && !kept.iter().any(|s| s.id == saved.id) {
            return Err(Error::Invalid(format!("at most {MAX_SAVED} sessions can be saved")));
        }
        self.put_saved_session(&saved)?;
        Ok(saved)
    }

    pub(in crate::vault) fn put_saved_session(&self, saved: &SavedSession) -> Result<()> {
        self.read(|u| u.store.put_saved_session(saved))?;
        self.wrote(RecordKind::SavedSession, saved.id);
        Ok(())
    }

    /// Delete a saved session, keeping it in Recently deleted. One under way
    /// goes on: it has steps of its own.
    pub fn delete_saved_session(&self, id: SavedSessionId) -> Result<()> {
        self.writable()?;
        self.keep_saved_session(id)?;
        self.read(|u| u.store.delete_saved_session(id))?;
        self.wrote(RecordKind::SavedSession, id);
        Ok(())
    }

    // ---- sittings -----------------------------------------------------------

    /// Those under way, the latest begun first.
    pub fn open_sittings(&self) -> Result<Vec<Sitting>> {
        self.read(|u| u.store.sittings(true))
    }

    /// Every one kept, the latest begun first.
    pub fn sittings(&self) -> Result<Vec<Sitting>> {
        self.read(|u| u.store.sittings(false))
    }

    pub fn sitting(&self, id: SittingId) -> Result<Sitting> {
        self.read(|u| u.store.sitting(id))
    }

    /// The tasks being done step by step now. Whatever tidies tasks up leaves
    /// these alone.
    pub(in crate::vault) fn tasks_under_way(&self) -> Result<Vec<TaskId>> {
        Ok(self.open_sittings()?.iter().filter_map(|s| s.task_id).collect())
    }

    /// What starting `from` would be, without starting it: what the pane shows
    /// before Start is pressed, and what Change today works from.
    pub fn preview_sitting(&self, from: &SittingFrom, now: Timestamp) -> Result<Sitting> {
        let mut sitting = self.sitting_from(from, Past::Read, now)?;
        sitting.begin(now);
        Ok(sitting)
    }

    /// Start it, changed for today by `change` when somebody did that first.
    /// Pressing Start on something already under way answers with that.
    pub fn start_sitting(
        &self,
        from: &SittingFrom,
        change: Option<&TodayChange>,
        now: Timestamp,
    ) -> Result<Sitting> {
        self.writable()?;
        let _writing = self.edit_locks.sitting.lock().unwrap_or_else(PoisonError::into_inner);
        let from = self.keep_kit(from, now)?;
        let mut sitting = self.sitting_from(&from, Past::Read, now)?;
        let open = self.open_sittings()?;
        if let Some(going) = open.iter().find(|s| {
            // A clock on a task is not its workout, nor the other way about.
            let task = s.task_id.is_some() && s.task_id == sitting.task_id;
            s.from == sitting.from || (task && s.is_clock() == sitting.is_clock())
        }) {
            return Ok(going.clone());
        }
        // Time is spent on one thing: another clock stops this one.
        if sitting.is_clock() {
            for running in open.into_iter().filter(Sitting::is_clock) {
                self.end_sitting(running, Outcome::Finished, now)?;
            }
        }
        sitting.begin(now);
        if let Some(change) = change {
            sitting.change(change, now);
        }
        self.put_sitting(&sitting)?;
        Ok(sitting)
    }

    fn put_sitting(&self, sitting: &Sitting) -> Result<()> {
        sitting.check()?;
        self.read(|u| u.store.put_sitting(sitting))?;
        self.wrote(RecordKind::Sitting, sitting.id);
        Ok(())
    }

    /// End one with nothing pressed in it, and log what came of it.
    fn end_sitting(&self, mut sitting: Sitting, outcome: Outcome, at: Timestamp) -> Result<()> {
        sitting.settle(at);
        sitting.end(outcome, at);
        // As a press would, so that a screen knows this copy for the newer.
        sitting.rev += 1;
        self.finish_sitting(&mut sitting)?;
        self.put_sitting(&sitting)
    }

    /// Do what was pressed, in order. Acts it has had before do nothing, so
    /// sending the same ones again is safe; one that ends the session logs
    /// what came of it.
    pub fn act_on_sitting(
        &self,
        id: SittingId,
        acts: &[StampedAct],
        now: Timestamp,
    ) -> Result<Sitting> {
        self.writable()?;
        let _writing = self.edit_locks.sitting.lock().unwrap_or_else(PoisonError::into_inner);
        let before = self.sitting(id)?;
        let mut sitting = before.clone();
        let latest = now.checked_add(SignedDuration::from_secs(AHEAD_SECONDS)).unwrap_or(now);
        for act in acts {
            let act = StampedAct { at: act.at.min(latest), ..act.clone() };
            sitting.act(&act);
        }
        sitting.settle(now);
        if sitting == before {
            return Ok(sitting);
        }
        self.check_off_subtasks(&before, &sitting);
        // Ended now, or taken up again and ended anew.
        if !sitting.is_open() {
            self.finish_sitting(&mut sitting)?;
        }
        self.put_sitting(&sitting)?;
        Ok(sitting)
    }

    /// A step that stands for a subtask is that subtask, done or not.
    fn check_off_subtasks(&self, before: &Sitting, after: &Sitting) {
        for step in &after.steps {
            let Some(task_id) = step.task_id else { continue };
            let done = step.state == StepState::Done;
            let was = before.step(step.id).is_some_and(|s| s.state == StepState::Done);
            if done == was {
                continue;
            }
            let saved = self.task(task_id).and_then(|mut task| {
                task.status = if done { TaskStatus::Done } else { TaskStatus::Todo };
                task.completed_at = if done { step.at } else { None };
                task.updated_at = Timestamp::now();
                self.save_task(&task)
            });
            if let Err(error) = saved {
                tracing::warn!(%error, "checking off a session’s subtask failed");
            }
        }
    }

    /// Close every session left alone for [`IDLE_HOURS`] at the last thing
    /// pressed in it, and forget those that ended long ago. Answers how many
    /// were closed.
    pub fn tidy_sittings(&self, now: Timestamp) -> Result<usize> {
        self.writable()?;
        let _writing = self.edit_locks.sitting.lock().unwrap_or_else(PoisonError::into_inner);
        let quiet = SignedDuration::from_hours(IDLE_HOURS);
        let mut closed = 0;
        for sitting in self.open_sittings()? {
            // A step with a long clock is not a quiet one.
            let since = sitting.clock.map_or(sitting.last_at, |c| c.ends_at.max(sitting.last_at));
            if sitting.is_clock() || now.duration_since(since) < quiet {
                continue;
            }
            let last = sitting.last_at;
            // One that cannot be is tried again later, and holds up no other.
            match self.end_sitting(sitting, Outcome::Closed, last) {
                Ok(()) => closed += 1,
                Err(error) => tracing::warn!(%error, "ending a session left alone failed"),
            }
        }
        let old =
            now.checked_sub(SignedDuration::from_hours(KEEP_DAYS * 24)).unwrap_or(Timestamp::MIN);
        for sitting in self.sittings()? {
            if sitting.ended_at.is_some_and(|at| at < old) {
                self.read(|u| u.store.delete_sitting(sitting.id))?;
                self.wrote(RecordKind::Sitting, sitting.id);
            }
        }
        Ok(closed)
    }
}
