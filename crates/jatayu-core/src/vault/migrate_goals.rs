//! Moving a vault onto goals with plans: drives, plan notes and tracker
//! targets become fields of the goal. See `docs/plans/goals-and-plans.md`,
//! section 4. Run on every unlock; does nothing once a vault is moved.

use crate::measure::Access;
use std::collections::{HashMap, HashSet};

use super::Vault;
use crate::error::{Error, Result};
use crate::id::GoalId;
use crate::plan::{Attention, GoalTarget, MAX_PLAN_CHARS};
use crate::purpose::{Area, Goal, GoalStatus, Purpose};
use crate::store::purpose::GoalQuery;
use crate::timestamped::Timestamped;
use crate::tracker::Target;

impl Vault {
    /// Moves what an older vault keeps on drives and trackers onto goals.
    /// Returns how many records it changed; 0 on a vault already moved.
    pub fn migrate_goals_and_plans(&self) -> Result<usize> {
        self.writable()?;
        if !self.supports_purpose() {
            return Ok(0);
        }
        let mut changed = 0usize;
        let mut goals = self.goals(&GoalQuery::default())?;
        let mut index: HashMap<GoalId, usize> =
            goals.iter().enumerate().map(|(i, g)| (g.id, i)).collect();
        let mut written_goals: HashSet<GoalId> = HashSet::new();

        for goal in &mut goals {
            let mut dirty = false;
            if let Some(drive) = goal.drive.take() {
                let live = drive.is_live();
                goal.why = drive.why;
                goal.reviews = drive.reviews;
                goal.attention = if live { Attention::Push } else { Attention::Quiet };
                let plan_fields = !drive.rhythm.trim().is_empty()
                    || drive.skill_id.is_some()
                    || drive.plan_note_id.is_some();
                if plan_fields || live {
                    let mut plan = goal.plan.take().unwrap_or_default();
                    plan.guardrails = drive.rhythm;
                    plan.skill_id = drive.skill_id;
                    plan.legacy_note_id = drive.plan_note_id;
                    goal.plan = Some(plan);
                }
                dirty = true;
            }
            if let Some(plan) = goal.plan.as_mut()
                && let Some(note_id) = plan.legacy_note_id
            {
                let markdown = if self.supports_notes() {
                    match self.note(note_id) {
                        Ok(note) => Some(note.body.to_markdown()),
                        Err(Error::NotFound { .. }) => None,
                        Err(e) => return Err(e),
                    }
                } else {
                    None
                };
                if let Some(markdown) = markdown {
                    plan.prose = crate::model::truncate_on_char_boundary(&markdown, MAX_PLAN_CHARS);
                }
                plan.legacy_note_id = None;
                dirty = true;
            }
            if dirty {
                goal.touch();
                self.put_back_goal(goal)?;
                if written_goals.insert(goal.id) {
                    changed += 1;
                }
            }
        }

        let mut areas = self.areas()?;
        let trackers = self.trackers(&Access::everything())?;
        for mut tracker in trackers {
            // A tracker with karma and no targets -- "a drink" at -20 --
            // scores every day it is logged, and there is no target for the
            // karma to move onto, so it stays on the tracker, where scoring
            // still reads it.
            // One a later version made is left exactly as that wrote it.
            if tracker.targets.is_empty() || tracker.source.is_unknown() {
                continue;
            }
            let mut relocate = false;
            let owner = match tracker.purpose {
                Some(Purpose::Goal { id }) if index.contains_key(&id) => index[&id],
                _ => {
                    let goal_id = GoalId::from(tracker.id.0);
                    if let Some(&i) = index.get(&goal_id) {
                        if tracker.purpose.is_none()
                            || matches!(tracker.purpose, Some(Purpose::Goal { .. }))
                        {
                            relocate = true;
                        }
                        i
                    } else {
                        let area_id = match tracker.purpose {
                            Some(Purpose::Area { id }) => {
                                areas.iter().find(|a| a.id == id).map(|a| a.id)
                            }
                            _ => None,
                        }
                        .or_else(|| areas.first().map(|a| a.id));
                        let area_id = match area_id {
                            Some(id) => id,
                            None => {
                                let area = Area::new("Everyday");
                                let id = area.id;
                                self.put_back_area(&area)?;
                                changed += 1;
                                areas.push(area);
                                id
                            }
                        };
                        let mut goal = Goal::new(area_id, tracker.name.clone());
                        goal.id = goal_id;
                        goal.status =
                            if tracker.archived { GoalStatus::Dropped } else { GoalStatus::Active };
                        goal.attention = Attention::Quiet;
                        goal.horizon = None;
                        goals.push(goal);
                        let i = goals.len() - 1;
                        index.insert(goal_id, i);
                        if tracker.purpose.is_none()
                            || matches!(tracker.purpose, Some(Purpose::Goal { .. }))
                        {
                            relocate = true;
                        }
                        i
                    }
                }
            };
            if relocate {
                tracker.purpose = Some(goals[owner].purpose());
            }
            let mut goal_changed = false;
            let mut karma = tracker.karma;
            for target in &tracker.targets {
                let already = goals[owner]
                    .targets
                    .iter()
                    .any(|held| held.metric == tracker.id && same_target(&held.target, target));
                if already {
                    continue;
                }
                goals[owner].targets.push(GoalTarget {
                    metric: tracker.id,
                    target: *target,
                    karma: karma.take(),
                });
                goal_changed = true;
            }
            if goal_changed {
                goals[owner].touch();
                self.put_back_goal(&goals[owner])?;
                if written_goals.insert(goals[owner].id) {
                    changed += 1;
                }
            }
            tracker.targets.clear();
            tracker.karma = None;
            tracker.touch();
            self.put_back_tracker(&tracker, &[])?;
            changed += 1;
        }
        Ok(changed)
    }
}

fn same_target(a: &Target, b: &Target) -> bool {
    a.per == b.per && a.tally == b.tally && a.min == b.min && a.max == b.max
}
