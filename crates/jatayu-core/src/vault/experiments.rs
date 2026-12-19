//! Experiments on a goal: start one, read its numbers, conclude it. See
//! `docs/plans/goals-and-plans.md`, 5.3.

use jiff::civil::Date;

use super::Vault;
use crate::error::{Error, Result};
use crate::id::GoalId;
use crate::plan::{Experiment, ExperimentDraft, ExperimentNumbers, ExperimentRow, ExperimentUpdate};

impl Vault {
    /// Starts an experiment on a goal.
    pub fn start_experiment(
        &self,
        goal: GoalId,
        draft: ExperimentDraft,
        today: Date,
    ) -> Result<Experiment> {
        let _ = (goal, draft, today);
        Err(Error::Invalid("experiments are not ready yet".into()))
    }

    /// Changes an experiment's status, verdict, decision or dates.
    pub fn update_experiment(
        &self,
        goal: GoalId,
        experiment: &str,
        change: ExperimentUpdate,
    ) -> Result<Experiment> {
        let _ = (goal, experiment, change);
        Err(Error::Invalid("experiments are not ready yet".into()))
    }

    /// Every experiment on every goal, newest first.
    pub fn experiments(&self) -> Result<Vec<ExperimentRow>> {
        Ok(Vec::new())
    }

    /// The before and during numbers of one experiment, as of `today`.
    pub fn experiment_numbers(
        &self,
        goal: GoalId,
        experiment: &str,
        today: Date,
    ) -> Result<ExperimentNumbers> {
        let _ = (goal, experiment, today);
        Err(Error::Invalid("experiments are not ready yet".into()))
    }

    /// Moves experiments that were collecting a baseline to running once
    /// their baseline days have passed. Returns how many it moved.
    pub fn advance_experiments(&self, today: Date) -> Result<usize> {
        let _ = today;
        Ok(0)
    }
}
