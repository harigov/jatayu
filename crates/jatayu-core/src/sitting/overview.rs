//! The Sessions list: what can be started, and what is under way.

use jiff::Timestamp;
use jiff::civil::Time;
use serde::{Deserialize, Serialize};

use super::{SessionLook, Sitting, SittingFrom, StepKind};
use crate::id::{SittingId, TaskId};

/// Something Start can be pressed on, with what a row says about it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Startable {
    pub from: SittingFrom,
    pub name: String,
    pub look: SessionLook,
    /// When it is due today, for one that is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub time: Option<Time>,
    /// About how long it takes, when enough of its steps say.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seconds: Option<u32>,
    /// The steps to be done, breaks and warm-up sets left out, once through.
    pub steps: u32,
    pub rounds: u32,
    /// How long one step is, when every one is as long: "4 × 25 min".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub each_seconds: Option<u32>,
    /// The exercises of a workout, in order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub exercises: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_done: Option<Timestamp>,
    /// The task it does, for one of today's, and the goal that is for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task_id: Option<TaskId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub goal: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub done: bool,
    /// The one under way that was started from this.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sitting: Option<SittingId>,
}

/// Everything the pane lists.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct SessionsOverview {
    /// Under way, the latest begun first.
    pub open: Vec<Sitting>,
    pub today: Vec<Startable>,
    /// Saved sessions and saved workouts, the ones lately done first.
    pub saved: Vec<Startable>,
    /// The ready-made ones not among the saved.
    pub ready: Vec<Startable>,
}

/// How long a set takes, when nothing says: getting under the bar and out
/// again.
const SET_SECONDS: u32 = 45;

impl Startable {
    /// What a row says, read off the sitting it would be.
    pub fn of(sitting: &Sitting) -> Self {
        let work: Vec<_> = sitting.work().filter(|s| !s.warmup).collect();
        let rounds = work.iter().map(|s| s.of).max().unwrap_or(1);
        let workout = !sitting.exercises.is_empty();
        let rounds = if workout { 1 } else { rounds };
        let each = work.first().and_then(|s| s.seconds);
        let each_seconds = each.filter(|_| !workout && work.iter().all(|s| s.seconds == each));
        let known: u32 = sitting.steps.iter().filter_map(|s| s.seconds).sum();
        let sets =
            sitting.work().filter(|s| s.kind == StepKind::Set && s.seconds.is_none()).count();
        let seconds = if workout { known + sets as u32 * SET_SECONDS } else { known };
        Self {
            from: sitting.from.clone(),
            name: sitting.name.clone(),
            look: sitting.look,
            time: None,
            seconds: (seconds > 0).then_some(seconds),
            steps: work.len() as u32 / rounds.max(1),
            rounds,
            each_seconds,
            exercises: sitting.exercises.iter().map(|e| e.name.clone()).collect(),
            last_done: None,
            task_id: sitting.task_id,
            goal: None,
            done: false,
            sitting: None,
        }
    }
}
