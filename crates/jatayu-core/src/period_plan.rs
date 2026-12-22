//! A plan for a stretch of time: this week, this quarter, the year.
//!
//! A period plan is an ordinary journal [`Entry`](crate::model::Entry) in the
//! one journal kept for them ([`Journal::plans`](crate::model::Journal::plans)),
//! marked with an [`EntryPlan`] that says which period it is for and how far
//! it has got. The words are the thinking: what the last period showed, what
//! matters now, what was traded away. What is to be *done* lives where it
//! always did -- on goals, projects, tasks and the calendar -- and is changed
//! there once the plan is agreed, so there is never a second copy of it to
//! keep in step.
//!
//! Not to be confused with a goal's [`Plan`](crate::plan::Plan), which is how
//! one goal is being gone after.
//!
//! See `docs/plans/planning.md`.

use jiff::civil::Date;
use serde::{Deserialize, Serialize};

use crate::tracker::Period;

/// What the journal of plans is called. It keeps this name: see
/// [`Vault::plans_journal`](crate::vault::Vault::plans_journal).
pub const PLANS_JOURNAL_NAME: &str = "Plans";

/// Most characters a plan may have, as Markdown. Generous for a page somebody
/// is meant to read in two minutes, and what keeps the plans in force small
/// enough to be read whole by a run.
pub const MAX_PERIOD_PLAN_CHARS: usize = 12_000;

/// Which period an entry is the plan for, and how far it has got.
///
/// Set only by the vault ([`Vault::write_period_plan`] and
/// [`Vault::mark_period_plan`]): a save of the entry keeps what is stored, so
/// an editor holding an old copy cannot undo an agreement, nor a client claim
/// one.
///
/// [`Vault::write_period_plan`]: crate::vault::Vault::write_period_plan
/// [`Vault::mark_period_plan`]: crate::vault::Vault::mark_period_plan
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct EntryPlan {
    pub period: Period,
    /// The first day of the period; weeks start on Monday.
    pub starts: Date,
    /// The day the person agreed to it. `None` while it is a draft.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agreed: Option<Date>,
    /// The day it was looked back on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reviewed: Option<Date>,
}

impl EntryPlan {
    /// A draft for the `period` that `day` falls in.
    pub fn draft(period: Period, day: Date) -> Self {
        Self { period, starts: period.start_of(day), agreed: None, reviewed: None }
    }

    /// The last day of the period, inclusive.
    pub fn ends(&self) -> Date {
        self.period.end_from(self.starts)
    }

    /// Whether `day` falls in the period.
    pub fn covers(&self, day: Date) -> bool {
        self.starts <= day && day <= self.ends()
    }

    /// Whether this is for the same period as `other`, wherever each has got.
    pub fn same_period(&self, other: &EntryPlan) -> bool {
        self.period == other.period && self.starts == other.starts
    }

    /// Where it has got: "draft", "agreed" or "reviewed".
    pub fn status(&self) -> &'static str {
        match (self.reviewed, self.agreed) {
            (Some(_), _) => "reviewed",
            (None, Some(_)) => "agreed",
            (None, None) => "draft",
        }
    }

    /// The period in words, which is also a new plan's title: "Week of Dec
    /// 21, 2026", "December 2026", "Q1 2027", "2027".
    pub fn title(&self) -> String {
        let d = self.starts;
        match self.period {
            Period::Day => d.strftime("%A, %b %-d, %Y").to_string(),
            Period::Week => format!("Week of {}", d.strftime("%b %-d, %Y")),
            Period::Month => d.strftime("%B %Y").to_string(),
            Period::Quarter => format!("Q{} {}", (d.month() - 1) / 3 + 1, d.year()),
            Period::Year => d.year().to_string(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::date;

    #[test]
    fn a_plan_is_for_the_whole_period_its_day_falls_in() {
        let p = |period, day| {
            let plan = EntryPlan::draft(period, day);
            (plan.starts, plan.ends(), plan.title())
        };
        // A Sunday belongs to the week that began the Monday before.
        assert_eq!(
            p(Period::Week, date(2026, 12, 27)),
            (date(2026, 12, 21), date(2026, 12, 27), "Week of Dec 21, 2026".into())
        );
        // A week across New Year keeps the year it began in.
        assert_eq!(p(Period::Week, date(2027, 1, 1)).2, "Week of Dec 28, 2026");
        assert_eq!(
            p(Period::Quarter, date(2027, 2, 9)),
            (date(2027, 1, 1), date(2027, 3, 31), "Q1 2027".into())
        );
        assert_eq!(p(Period::Month, date(2026, 12, 21)).2, "December 2026");
        assert_eq!(p(Period::Year, date(2027, 6, 1)).2, "2027");
        assert_eq!(p(Period::Day, date(2026, 12, 21)).2, "Monday, Dec 21, 2026");
    }

    #[test]
    fn status_is_the_furthest_it_got() {
        let mut plan = EntryPlan::draft(Period::Week, date(2026, 12, 21));
        assert_eq!(plan.status(), "draft");
        plan.agreed = Some(date(2026, 12, 21));
        assert_eq!(plan.status(), "agreed");
        plan.reviewed = Some(date(2026, 12, 28));
        assert_eq!(plan.status(), "reviewed");
        assert!(plan.covers(date(2026, 12, 27)) && !plan.covers(date(2026, 12, 28)));
    }
}
