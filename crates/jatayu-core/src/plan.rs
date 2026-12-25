//! How a goal is being gone after: its targets, how much attention the
//! assistant gives it, its plan and the experiments run under it.
//!
//! ```text
//!   Goal ── targets ── (a tracker: a check-in or a derived number)
//!     ├── attention: Quiet | Nudge | Push
//!     ├── plan: prose · facts · guardrails · versions · planned through
//!     └── experiments: a question · what it measures · before / during
//! ```
//!
//! Everything here is embedded in the [`Goal`](crate::purpose::Goal) record
//! rather than stored on its own: a plan or an experiment has no life apart
//! from the goal it serves, and keeping them inside it means one sealed
//! record, one change kind and one undo snapshot. See
//! `docs/plans/goals-and-plans.md`.
//!
//! The split this module draws is the one the whole design rests on: the
//! assistant plans, code counts and keeps the clock. A plan's prose and its
//! guardrails are judgment and are written in words; its facts (working
//! weights, this week's distance) are the numbers judgment works from; every
//! sum, mean and comparison is made in code.

use jiff::civil::{Date, Time};
use serde::{Deserialize, Serialize};

use crate::health::Activity;
use crate::id::{GoalId, MedicationId, NoteId, SkillId, TaskId, TrackerId};
use crate::task::{SessionItem, Task};
use crate::tracker::{Target, TargetProgress, Tracker};

/// How much of the assistant's attention a goal gets.
///
/// One dial rather than a set of switches, because "how much should it do
/// about this" is the one question a person can answer at a glance. What
/// each step allows is enforced by the tools, not left to the prompt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum Attention {
    /// Counts only. Progress is shown and the assistant answers when asked;
    /// it writes nothing and reminds of nothing. The default for a goal
    /// written before the dial existed, because those goals were passive.
    #[default]
    Quiet,
    /// Writes sessions that follow the plan the person approved, reminds,
    /// and moves a session that will not happen to a time that fits, saying
    /// so afterwards. Changes to the plan are proposed for them to accept.
    /// The default for a new goal.
    Nudge,
    /// "Hold me to it": also chases when sessions slip. Strategy still needs
    /// the person.
    Push,
}

impl Attention {
    pub fn is_quiet(&self) -> bool {
        matches!(self, Self::Quiet)
    }

    /// Stable wire name, matching the serde representation.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Quiet => "quiet",
            Self::Nudge => "nudge",
            Self::Push => "push",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "quiet" => Some(Self::Quiet),
            "nudge" => Some(Self::Nudge),
            "push" => Some(Self::Push),
            _ => None,
        }
    }
}

/// A target a goal holds on one of the person's trackers.
///
/// The tracker is the metric -- a check-in they answer, or a number derived
/// from what they did -- and the goal says what counts as enough of it.
/// Karma lives here rather than on the tracker because it rewards keeping a
/// target, not having a number; it is carried per target so that a goal
/// migrated from a tracker scores exactly as the tracker did.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct GoalTarget {
    /// The tracker this target counts.
    pub metric: TrackerId,
    pub target: Target,
    /// Points a day for keeping it (a cost, when negative). `None` falls back
    /// to the default for the target's shape. When a goal holds several
    /// targets on one metric, the first `Some` speaks for all of them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub karma: Option<i32>,
}

/// How a goal is being gone after right now.
///
/// Prose for the judgment, facts for the numbers it works from, guardrails
/// for the limits nobody should have to repeat. A change to the prose or
/// the guardrails is a new [`PlanVersion`]; a change to a fact is not, so
/// the history of the strategy is not buried under "squat: 82.5 kg".
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Plan {
    /// The plan in Markdown, at most [`MAX_PLAN_CHARS`].
    #[serde(default)]
    pub prose: String,
    /// The numbers the plan works from now: working weights, this week's
    /// long run, the current chapter. At most [`MAX_FACTS`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub facts: Vec<PlanFact>,
    /// How the facts got here, newest last, at most [`MAX_FACT_LOG`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fact_log: Vec<FactChange>,
    /// The limits: days that are free, how often, what never to exceed.
    /// Plain words, at most [`MAX_GUARDRAILS_CHARS`].
    #[serde(default)]
    pub guardrails: String,
    /// The skill that knows this kind of goal, when one fits.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skill_id: Option<SkillId>,
    /// The last day the plan's sessions are written for. Set only for a plan
    /// that writes sessions; the daily pass tops it up with placeholders when
    /// it runs low.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub planned_through: Option<Date>,
    /// Every earlier strategy, newest last, at most [`MAX_PLAN_VERSIONS`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub versions: Vec<PlanVersion>,
    /// The note a plan used to live in before plans moved onto the goal,
    /// until the migration copies its text into `prose`. Read only by that
    /// migration.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub legacy_note_id: Option<NoteId>,
}

impl Plan {
    /// A plan with nothing in it yet: the kickoff conversation has not
    /// happened.
    pub fn is_empty(&self) -> bool {
        self.prose.trim().is_empty() && self.guardrails.trim().is_empty() && self.facts.is_empty()
    }

    /// The fact under `key`, compared without case.
    pub fn fact(&self, key: &str) -> Option<&PlanFact> {
        self.facts.iter().find(|f| f.key.eq_ignore_ascii_case(key.trim()))
    }
}

/// One number a plan works from.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct PlanFact {
    /// "Squat", "Long run", "Chapter". At most [`MAX_FACT_KEY_CHARS`].
    pub key: String,
    /// "82.5 kg", "14 km", "7". At most [`MAX_FACT_VALUE_CHARS`].
    pub value: String,
    /// The day it was last set.
    pub on: Date,
}

/// A fact set, changed or removed, and why.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct FactChange {
    pub on: Date,
    pub key: String,
    /// What it was; `None` when the fact is new.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
    /// What it became; `None` when it was removed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<String>,
    #[serde(default)]
    pub reason: String,
}

/// An earlier strategy, kept as it was when it was replaced.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct PlanVersion {
    /// The day this version stopped being the plan.
    pub on: Date,
    #[serde(default)]
    pub prose: String,
    #[serde(default)]
    pub guardrails: String,
    /// Why it was replaced.
    #[serde(default)]
    pub reason: String,
}

/// A question the person wants answered about their own life: "does
/// magnesium improve my sleep?"
///
/// What they change lives in exactly one place -- the plan, a medication, a
/// repeating to-do -- and the experiment only points at it through
/// [`changes`](Experiment::changes). Two descriptions of what somebody is
/// doing would drift apart; one with a pointer cannot.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Experiment {
    /// `x` and eight hex digits, unique within the goal.
    pub id: String,
    /// At most [`MAX_QUESTION_CHARS`].
    pub question: String,
    /// The trackers that answer it. Empty means the goal's own targets'.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub measures: Vec<TrackerId>,
    /// The one of [`measures`](Experiment::measures) that decides, named when
    /// the experiment starts so that the answer is not whichever number
    /// happened to move. The rest are also looked at. `None`, as on every
    /// experiment from before this was asked, names none: each of them then
    /// has to have enough to say.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deciding: Option<TrackerId>,
    /// How to tell the change was actually made.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exposure: Option<Exposure>,
    pub baseline: Baseline,
    pub created: Date,
    /// The day the change began. `None` while the baseline is still being
    /// collected.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub started: Option<Date>,
    pub check_by: Date,
    /// What was changed, by pointer.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub changes: Vec<ExperimentChange>,
    pub status: ExperimentStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verdict: Option<Verdict>,
    /// The person's call once there is a verdict. Never the assistant's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decision: Option<Decision>,
}

/// How an experiment tells the change was really made.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Exposure {
    /// Days the tracker has a value, out of the days of the trial.
    Tracker { id: TrackerId },
    /// Doses taken, out of the doses scheduled.
    Medication { id: MedicationId },
    /// The goal's sessions done, out of those due.
    Sessions,
}

/// What an experiment compares the trial with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Baseline {
    /// Days already recorded, from and to inclusive.
    Window { from: Date, to: Date },
    /// Days still to be recorded before the change starts: two weeks of
    /// symptoms before cutting dairy, when nothing was tracked before.
    Collect { days: u32 },
}

/// What an experiment changed, by pointer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ExperimentChange {
    /// The plan version that ended on this day, i.e. the strategy the change
    /// replaced. Dropping the change means going back to it.
    PlanVersion {
        on: Date,
    },
    Medication {
        id: MedicationId,
    },
    Task {
        id: TaskId,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum ExperimentStatus {
    /// Recording the baseline before the change begins.
    Collecting,
    /// The change is in place.
    Running,
    /// It has a verdict.
    Concluded,
    /// Stopped without one.
    Abandoned,
}

impl ExperimentStatus {
    pub fn is_open(self) -> bool {
        matches!(self, Self::Collecting | Self::Running)
    }
}

/// What the numbers say, in words the assistant writes and the person reads.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Verdict {
    pub outcome: ExperimentOutcome,
    /// At most [`MAX_VERDICT_CHARS`].
    #[serde(default)]
    pub text: String,
    pub on: Date,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum ExperimentOutcome {
    Helped,
    DidNot,
    /// Too little data, too little of the change, or too much else going on
    /// to say. An honest answer, not a failure.
    Inconclusive,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum Decision {
    /// Leave the change where it is.
    Keep,
    /// Undo it: the assistant proposes reverting each linked change.
    Drop,
}

/// A new experiment, before it has an id or a status.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ExperimentDraft {
    pub question: String,
    #[serde(default)]
    pub measures: Vec<TrackerId>,
    /// See [`Experiment::deciding`]. One of the measures, after the goal's
    /// have been filled in where none were given; `None` takes the first.
    #[serde(default)]
    pub deciding: Option<TrackerId>,
    #[serde(default)]
    pub exposure: Option<Exposure>,
    pub baseline: Baseline,
    pub check_by: Date,
    #[serde(default)]
    pub changes: Vec<ExperimentChange>,
}

/// A change to an experiment. `None` leaves a field as it is.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ExperimentUpdate {
    #[serde(default)]
    pub status: Option<ExperimentStatus>,
    #[serde(default)]
    pub verdict: Option<Verdict>,
    #[serde(default)]
    pub decision: Option<Decision>,
    #[serde(default)]
    pub check_by: Option<Date>,
    #[serde(default)]
    pub started: Option<Date>,
}

/// One experiment with the goal it belongs to, for the list across goals.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExperimentRow {
    pub goal_id: GoalId,
    pub goal_title: String,
    pub experiment: Experiment,
}

/// What code makes of an experiment's data. The assistant writes the
/// verdict from this; it never computes these itself.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExperimentNumbers {
    pub experiment_id: String,
    pub before: DateSpan,
    pub during: DateSpan,
    pub measures: Vec<MeasureComparison>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exposure: Option<ExposureNumbers>,
    /// Anything else that changed during the trial and could explain a
    /// difference: another plan version, a medication started or changed,
    /// another experiment on the same goal.
    #[serde(default)]
    pub other_changes: Vec<String>,
    /// Set when the data cannot support a verdict either way; the verdict
    /// must then be [`ExperimentOutcome::Inconclusive`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inconclusive_because: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DateSpan {
    pub from: Date,
    pub to: Date,
}

/// One measure before and during.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MeasureComparison {
    pub tracker_id: TrackerId,
    pub name: String,
    pub unit: String,
    pub before: Sample,
    pub during: Sample,
    /// During's mean less before's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub change: Option<f64>,
    /// The change over the pooled standard deviation. Absent when either
    /// side has fewer than two days or no spread.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effect: Option<f64>,
    /// This is the measure that decides -- see [`Experiment::deciding`].
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub decides: bool,
    /// For a measure with a point an event: the events themselves, and whether
    /// the change is more than this person's usual. The fields above keep
    /// their meaning beside it, over the days' own numbers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub events: Option<EventComparison>,
}

/// A measure compared event by event: every meeting a point.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EventComparison {
    pub before: EventSample,
    pub during: EventSample,
    /// During's median less before's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub change: Option<f64>,
    /// How much the same measure moved by itself, earlier on. `None` without
    /// enough of a past to say.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub usual: Option<UsualChange>,
    /// The same change among events of one kind, for each kind seen on both
    /// sides: like with like.
    #[serde(default)]
    pub alike: Vec<AlikeComparison>,
    /// What else was different about the events, in sentences.
    #[serde(default)]
    pub else_changed: Vec<String>,
    /// Too little to say either way, and why.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub too_few: Option<String>,
}

/// One side of an [`EventComparison`].
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EventSample {
    pub days: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub median: Option<f64>,
    /// The events, in order.
    #[serde(default)]
    pub points: Vec<crate::measure::Point>,
}

/// The change set against the person's own past: how far the median moved
/// between one stretch of days and the next, over earlier stretches as long
/// as the ones compared.
///
/// Three meetings after one bad night are one night's evidence, and one week
/// is not like the next, so nothing here assumes either.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UsualChange {
    /// Earlier pairs of neighbouring stretches there were to look at.
    pub stretches: u32,
    /// How many of them moved as far as this change did, or further, either
    /// way.
    pub as_big: u32,
    /// How far they usually moved: the median, without its direction.
    pub typical: f64,
}

/// The change among events of one kind.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AlikeComparison {
    /// What they have in common, as it reads: "one-to-one meetings", "Design
    /// sync".
    pub kind: String,
    pub before_events: u32,
    pub during_events: u32,
    pub before: f64,
    pub during: f64,
    pub change: f64,
}

/// The days of a window that have a value, summarised.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Sample {
    pub days: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mean: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sd: Option<f64>,
}

/// How much of the change was actually made.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExposureNumbers {
    pub expected: u32,
    pub done: u32,
    /// `done / expected`, or 0 when nothing was expected.
    pub ratio: f64,
}

/// One goal target, measured for the current period.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TargetLine {
    pub goal_id: GoalId,
    pub goal_title: String,
    pub tracker: Tracker,
    pub target: Target,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub karma: Option<i32>,
    pub progress: TargetProgress,
}

/// One goal target on a measured tracker, for the current period.
///
/// For the interface, which works the others out from their days: a median
/// over a week needs every one of its points.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MeasuredTarget {
    pub goal_id: GoalId,
    pub tracker_id: TrackerId,
    pub target: Target,
    /// How many points the period has so far. With none, `progress.value` is
    /// nought and means nothing.
    pub points: u32,
    pub progress: TargetProgress,
}

/// A change to a plan's prose or guardrails, as the assistant or the person
/// writes it: what is `None` stays as it is. Every write keeps the plan as it
/// was in [`Plan::versions`], with `reason`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct PlanEdit {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prose: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guardrails: Option<String>,
    /// The coaching skill the plan follows, when it follows one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skill_id: Option<SkillId>,
    #[serde(default)]
    pub reason: String,
}

/// One fact to set on a plan; `value: None` removes it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct FactEdit {
    pub key: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
}

/// Sessions the assistant writes for a goal's plan in one go -- see
/// `Vault::plan_sessions`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct SessionPlan {
    pub sessions: Vec<PlannedSession>,
    /// How far ahead the plan now reaches; stored as
    /// [`Plan::planned_through`].
    pub planned_through: Date,
    /// First delete this goal's open, unpinned, future sessions the plan
    /// wrote between the first session's day and `planned_through`.
    #[serde(default)]
    pub replace: bool,
}

/// One session to write.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct PlannedSession {
    pub title: String,
    pub date: Date,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub time: Option<Time>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub minutes: Option<u32>,
    #[serde(default)]
    pub items: Vec<SessionItem>,
    #[serde(default)]
    pub test: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub activity: Option<Activity>,
}

/// What [`SessionPlan`] did: the sessions written, and the ones it replaced
/// as they were, so a change log can put them back.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlannedSessions {
    pub written: Vec<Task>,
    pub removed: Vec<Task>,
}

/// The longest a plan's prose may be, in characters.
pub const MAX_PLAN_CHARS: usize = 8_000;
/// The longest a plan's guardrails may be.
pub const MAX_GUARDRAILS_CHARS: usize = 1_000;
/// The most facts a plan holds.
pub const MAX_FACTS: usize = 40;
pub const MAX_FACT_KEY_CHARS: usize = 60;
pub const MAX_FACT_VALUE_CHARS: usize = 120;
/// The most fact changes a plan remembers; the oldest goes first.
pub const MAX_FACT_LOG: usize = 200;
/// The most earlier versions a plan keeps; the oldest goes first.
pub const MAX_PLAN_VERSIONS: usize = 30;
/// The most targets one goal holds.
pub const MAX_GOAL_TARGETS: usize = 12;
/// The most experiments one goal keeps, open and closed.
pub const MAX_EXPERIMENTS: usize = 40;
pub const MAX_QUESTION_CHARS: usize = 300;
pub const MAX_VERDICT_CHARS: usize = 1_500;
/// The longest a goal's `why` may be.
pub const MAX_WHY_CHARS: usize = 600;
/// An experiment's numbers are inconclusive below this many days with a
/// value on either side.
pub const MIN_EXPERIMENT_DAYS: u32 = 7;
/// ... or when the change was made on fewer than this share of the days.
pub const MIN_EXPOSURE: f64 = 0.7;
