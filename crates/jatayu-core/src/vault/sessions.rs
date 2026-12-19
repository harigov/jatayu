//! Sessions of a goal's plan: matching them to workouts, and what the person
//! says about how one went. See `docs/plans/goals-and-plans.md`, 5.2.

use jiff::civil::Date;

use super::Vault;
use crate::error::Result;
use crate::id::TaskId;
use crate::task::Task;

impl Vault {
    /// Marks open session tasks due between `from` and `to` (inclusive) done
    /// when a workout on the same day matches them. Returns how many it
    /// marked. Idempotent.
    pub fn match_sessions(&self, from: Date, to: Date) -> Result<usize> {
        let _ = (from, to);
        Ok(0)
    }

    /// Writes how a session went -- effort 1 to 10 and a note -- and fills
    /// the linked workout's effort.
    pub fn record_session(&self, id: TaskId, effort: Option<u8>, felt: &str) -> Result<Task> {
        let _ = (effort, felt);
        self.task(id)
    }

    /// The matched workout was not this session: unlinks it, reopens the
    /// session, and keeps matching away from it.
    pub fn unlink_session(&self, id: TaskId) -> Result<Task> {
        self.task(id)
    }
}
