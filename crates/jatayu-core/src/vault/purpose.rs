//! Areas and goals: what everything else in the vault answers "what was
//! this for" to.
//!
//! The purpose domain, on exactly the terms of every domain before it. What
//! is different is that almost nothing here is *about* areas and goals: the
//! two records are small and dull, and the interesting half is the pair
//! of reports, which read every other domain's tables and are the only
//! reason the pointer exists.

use super::Vault;
use super::session::Domain;
use super::trackers::NO_LOUDNESS_TARGET;
use crate::error::{Error, Result};
use crate::id::{AreaId, GoalId};
use crate::measure::{Access, meetings};
use crate::plan::GoalTarget;
use crate::purpose::{
    Area, AreaEventMinutes, Goal, GoalActivity, PurposeDayMinutes, PurposeMinutes, suggested_areas,
};
use crate::record::RecordKind;
use crate::store::purpose::{GoalQuery, PurposeStore, PurposeWindow};
use crate::tracker::TrackerSource;
use crate::trash::Trashed;
use crate::trash::tasks::{TrashedArea, TrashedGoal};

impl Vault {
    /// Does this vault's backend store areas and goals?
    pub fn supports_purpose(&self) -> bool {
        self.with_purpose(|_| Ok(())).is_ok()
    }

    fn with_purpose<T>(&self, f: impl FnOnce(&dyn PurposeStore) -> Result<T>) -> Result<T> {
        self.with_domain(Domain::Purpose, |s| s.purpose().map(f))
    }

    pub fn areas(&self) -> Result<Vec<Area>> {
        self.with_purpose(|p| {
            let mut areas = p.list_areas()?;
            areas.sort_by(|a, b| a.sort_order.cmp(&b.sort_order).then_with(|| a.name.cmp(&b.name)));
            Ok(areas)
        })
    }

    pub fn area(&self, id: AreaId) -> Result<Area> {
        self.with_purpose(|p| p.get_area(id))
    }

    pub fn save_area(&self, area: &Area) -> Result<()> {
        self.writable()?;
        // The cap is on new or changed words: a name already stored over it
        // (written before the cap, synced, imported) must still be savable
        // when something else about the area changes.
        let changed =
            self.with_purpose(|p| p.get_area(area.id)).map_or(true, |s| s.name != area.name);
        if changed {
            area.check()?;
        }
        if area.name.trim().is_empty() {
            return Err(Error::Invalid("an area needs a name".into()));
        }
        self.with_purpose(|p| p.put_area(area))?;
        self.wrote(RecordKind::Area, area.id);
        Ok(())
    }

    /// Delete an area, which the backend refuses while goals point at it.
    ///
    /// Kept in Recently deleted first -- before the backend's refusal, so a
    /// refused delete leaves a copy of an area that is still there, which
    /// putting back overwrites with the same thing.
    pub fn delete_area(&self, id: AreaId) -> Result<()> {
        self.writable()?;
        match self.with_purpose(|p| p.get_area(id)) {
            Ok(area) => {
                // Not kept when it is about to be refused: nothing is deleted.
                if self.count_goals(id)?.0 == 0 {
                    self.keep_deleted(
                        id.to_string(),
                        area.name.clone(),
                        None,
                        Trashed::Area(TrashedArea { area }),
                    )?;
                }
            }
            Err(Error::NotFound { .. }) => {}
            Err(e) => return Err(e),
        }
        self.with_purpose(|p| p.delete_area(id))?;
        self.wrote(RecordKind::Area, id);
        Ok(())
    }

    /// How many goals sit under an area, and how many are still open.
    pub fn count_goals(&self, area: AreaId) -> Result<(u64, u64)> {
        self.with_purpose(|p| p.count_goals(area))
    }

    /// Put a starting set of areas in a vault that has none, and do nothing
    /// at all otherwise. Returns how many were added.
    ///
    /// Unlike [`seed_library`](Vault::seed_library) this is **not** called on
    /// unlock. A list of shelves is a guess about what people read; a list
    /// of areas is a claim about what somebody's life is made of, and an
    /// application that wrote one unasked would be telling them who they
    /// are. The Overview offers it behind a button on an empty screen, and
    /// somebody who deletes the lot never sees it again.
    pub fn seed_areas(&self) -> Result<usize> {
        self.writable()?;
        let added = self.with_purpose(|p| {
            if !p.list_areas()?.is_empty() {
                return Ok(Vec::new());
            }
            let seeds = suggested_areas();
            for area in &seeds {
                p.put_area(area)?;
            }
            Ok(seeds)
        })?;
        for area in &added {
            self.wrote(RecordKind::Area, area.id);
        }
        Ok(added.len())
    }

    pub fn goals(&self, query: &GoalQuery) -> Result<Vec<Goal>> {
        self.with_purpose(|p| p.list_goals(query))
    }

    pub fn goal(&self, id: GoalId) -> Result<Goal> {
        self.with_purpose(|p| p.get_goal(id))
    }

    /// Write a goal back exactly as it was, for Recently deleted: no cap on a
    /// title that was already stored over it. The area must still exist.
    pub(crate) fn put_back_goal(&self, goal: &Goal) -> Result<()> {
        self.writable()?;
        self.with_purpose(|p| {
            p.get_area(goal.area_id)?;
            p.put_goal(goal)
        })?;
        self.wrote(RecordKind::Goal, goal.id);
        Ok(())
    }

    /// The targets whose trackers are still there. A goal put back from
    /// Recently deleted leaves behind any target on a tracker deleted or
    /// merged away meanwhile, which every later save would refuse.
    pub(crate) fn targets_still_tracked(&self, targets: &[GoalTarget]) -> Result<Vec<GoalTarget>> {
        let mut kept = Vec::with_capacity(targets.len());
        for target in targets {
            match self.tracker(&Access::everything(), target.metric) {
                Ok(_) => kept.push(*target),
                Err(Error::NotFound { .. }) => {}
                Err(e) => return Err(e),
            }
        }
        Ok(kept)
    }

    /// Write an area back exactly as it was, for Recently deleted.
    pub(crate) fn put_back_area(&self, area: &Area) -> Result<()> {
        self.writable()?;
        self.with_purpose(|p| p.put_area(area))?;
        self.wrote(RecordKind::Area, area.id);
        Ok(())
    }

    /// Normalise a goal's targets against the trackers they name: a check
    /// counts days, a tracker worked out a day at a time counts its value, an
    /// empty target is dropped and karma is held to its limit. A target naming
    /// a tracker that is not there is refused, as is one on a loudness, and a
    /// new or changed one on a tracker a later version made: what was `held`
    /// there already is kept as it was, so the rest of the goal can be saved.
    fn normalize_goal_targets(
        &self,
        targets: &[GoalTarget],
        held_already: &[GoalTarget],
    ) -> Result<Vec<GoalTarget>> {
        let mut out = Vec::with_capacity(targets.len());
        for held in targets {
            let tracker = self.tracker(&Access::everything(), held.metric)?;
            match &tracker.source {
                TrackerSource::Unknown(_) if held_already.contains(held) => {
                    out.push(*held);
                    continue;
                }
                TrackerSource::Unknown(_) => {
                    return Err(Error::Invalid(format!(
                        "\u{201c}{}\u{201d} counts something a newer version of Jatayu knows \
                         about: update to set a target on it",
                        tracker.name
                    )));
                }
                TrackerSource::Measure { measure, .. } if measure == meetings::LOUDNESS => {
                    return Err(Error::Invalid(NO_LOUDNESS_TARGET.into()));
                }
                _ => {}
            }
            let forced = match (tracker.kind, tracker.is_manual()) {
                // A measured tracker has days to count as well as a value.
                _ if tracker.source.is_measured() => None,
                (_, false) => Some(crate::tracker::Tally::Value),
                (crate::tracker::TrackerKind::Check, true) => Some(crate::tracker::Tally::Days),
                _ => None,
            };
            let mut target = held.target;
            if let Some(tally) = forced {
                target.tally = tally;
            }
            if !target.normalize() {
                continue;
            }
            let karma =
                held.karma.map(|k| k.clamp(-crate::karma::HABIT_LIMIT, crate::karma::HABIT_LIMIT));
            out.push(GoalTarget { metric: held.metric, target, karma });
        }
        Ok(out)
    }

    /// Keep the fields only the vault's own paths may change from the stored
    /// goal: its plan, experiments, reviews and legacy drive. A new goal has
    /// none of them.
    fn keep_goal_server_fields(goal: &mut Goal, stored: Option<&Goal>) {
        match stored {
            Some(stored) => {
                goal.plan = stored.plan.clone();
                goal.experiments = stored.experiments.clone();
                goal.reviews = stored.reviews.clone();
                goal.drive = stored.drive.clone();
            }
            None => {
                goal.plan = None;
                goal.experiments.clear();
                goal.reviews.clear();
                goal.drive = None;
            }
        }
    }

    fn stored_goal(&self, id: GoalId) -> Result<Option<Goal>> {
        match self.with_purpose(|p| p.get_goal(id)) {
            Ok(goal) => Ok(Some(goal)),
            Err(Error::NotFound { .. }) => Ok(None),
            Err(e) => Err(e),
        }
    }

    pub fn save_goal(&self, goal: &Goal) -> Result<()> {
        self.writable()?;
        let stored = self.stored_goal(goal.id)?;
        let changed_title = stored.as_ref().is_none_or(|s| s.title != goal.title);
        let mut goal = goal.clone();
        Self::keep_goal_server_fields(&mut goal, stored.as_ref());
        let held = stored.as_ref().map_or(&[][..], |s| &s.targets);
        goal.targets = self.normalize_goal_targets(&goal.targets, held)?;
        // As for an area's name: only a new or changed title is held to the cap.
        if changed_title {
            goal.check()?;
        }
        goal.check_plan_fields()?;
        if goal.title.trim().is_empty() {
            return Err(Error::Invalid("a goal needs a title".into()));
        }
        // A goal must name an area that exists. Checked here rather than by a
        // foreign key because the backend deliberately has none — see
        // `PurposeStore::delete_area` for why — and a goal under an area that
        // was never written would be invisible in every view the Overview
        // has, all of which are grouped by area.
        let id = goal.id;
        self.with_purpose(|p| {
            p.get_area(goal.area_id)?;
            p.put_goal(&goal)
        })?;
        self.wrote(RecordKind::Goal, id);
        Ok(())
    }

    /// As [`Vault::save_goal`] for several at once, with the same rule about
    /// the server-kept fields and target normalisation.
    pub fn save_goals(&self, goals: &[Goal]) -> Result<()> {
        self.writable()?;
        let mut kept = Vec::with_capacity(goals.len());
        for goal in goals {
            let stored = self.stored_goal(goal.id)?;
            let changed_title = stored.as_ref().is_none_or(|s| s.title != goal.title);
            let mut g = goal.clone();
            Self::keep_goal_server_fields(&mut g, stored.as_ref());
            let held = stored.as_ref().map_or(&[][..], |s| &s.targets);
            g.targets = self.normalize_goal_targets(&g.targets, held)?;
            if changed_title {
                g.check()?;
            }
            g.check_plan_fields()?;
            if g.title.trim().is_empty() {
                return Err(Error::Invalid("a goal needs a title".into()));
            }
            kept.push(g);
        }
        self.with_purpose(|p| {
            for goal in &kept {
                p.get_area(goal.area_id)?;
            }
            p.put_goals(&kept)
        })?;
        for goal in goals {
            self.wrote(RecordKind::Goal, goal.id);
        }
        Ok(())
    }

    /// Kept in Recently deleted first. Records that pointed at the goal are
    /// left pointing at it, so putting it back reconnects them.
    pub fn delete_goal(&self, id: GoalId) -> Result<()> {
        self.writable()?;
        let mut sessions = Vec::new();
        match self.with_purpose(|p| p.get_goal(id)) {
            Ok(goal) => {
                // Its plan's open sessions go with it; the ones done stay,
                // as the record of what was done.
                if self.supports_tasks() {
                    sessions = self
                        .tasks(&crate::store::tasks::TaskQuery {
                            session_goal: Some(id),
                            ..Default::default()
                        })?
                        .into_iter()
                        .filter(|t| t.status.is_open())
                        .collect();
                }
                let session_blocks = self.session_blocks(&sessions)?;
                let detail = match sessions.len() {
                    0 => None,
                    1 => Some("with 1 planned session".to_string()),
                    n => Some(format!("with {n} planned sessions")),
                };
                self.keep_deleted(
                    id.to_string(),
                    goal.title.clone(),
                    detail,
                    Trashed::Goal(TrashedGoal { goal, sessions: sessions.clone(), session_blocks }),
                )?;
            }
            Err(Error::NotFound { .. }) => {}
            Err(e) => return Err(e),
        }
        self.with_purpose(|p| p.delete_goal(id))?;
        self.wrote(RecordKind::Goal, id);
        for session in &sessions {
            self.with_tasks(|t| t.delete_task(session.id))?;
            self.wrote(RecordKind::Task, session.id);
        }
        Ok(())
    }

    /// Minutes per resolved purpose over a window, planned and actual.
    pub fn time_by_purpose(&self, window: PurposeWindow) -> Result<Vec<PurposeMinutes>> {
        self.with_purpose(|p| p.time_by_purpose(window))
    }

    /// Actual minutes per resolved purpose per day over a window.
    pub fn actual_minutes_by_day(&self, window: PurposeWindow) -> Result<Vec<PurposeDayMinutes>> {
        self.with_purpose(|p| p.actual_minutes_by_day(window))
    }

    /// Minutes of subscribed-calendar events per area over a window.
    pub fn events_by_area(&self, window: PurposeWindow) -> Result<Vec<AreaEventMinutes>> {
        self.with_purpose(|p| p.events_by_area(window))
    }

    pub fn goal_activity(&self, id: GoalId) -> Result<GoalActivity> {
        self.with_purpose(|p| p.goal_activity(id))
    }
}
