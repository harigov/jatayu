//! Tasks, projects and time blocks.
//!
//! The second domain. Every method here goes through [`Vault::with_tasks`],
//! which fails with `unsupported` on a backend that holds journals only, so a
//! Markdown vault reports the absence structurally rather than panicking or
//! silently returning nothing.

use std::sync::PoisonError;

use super::Vault;
use super::session::Domain;
use crate::error::{Error, Result};
use crate::id::{BlockId, ProjectId, TaskId};
use crate::record::RecordKind;
use crate::recurrence::Recurrence;
use crate::store::EntryQuery;
use crate::store::tasks::{BlockQuery, TaskQuery, TaskStore};
use crate::task::{
    Assignee, BlockKind, BlockSeries, Pins, Project, RepeatEvery, SeriesScope, Session, Task,
    TaskOrigin, TaskStats, TaskStatus, TimeBlock,
};
use crate::trash::Trashed;
use crate::trash::tasks::{TrashedBlock, TrashedProject, TrashedTask};

/// How far ahead of its first block a repeating block of your own is
/// written out -- the same two years an account calendar's sync reaches
/// forward, so "this repeats" means the same distance on every calendar the
/// grid draws.
pub const BLOCK_SERIES_DAYS: i64 = 730;
/// The most blocks one series writes, whatever its rule -- a daily repeat
/// over [`BLOCK_SERIES_DAYS`] fits, with room.
pub const BLOCK_SERIES_CAP: usize = 750;

/// "with 3 tasks and 2 time blocks", for what a delete took with it; `None`
/// when it took nothing.
fn describe_cascade(tasks: usize, blocks: usize) -> Option<String> {
    let plural =
        |n: usize, one: &str, many: &str| format!("{n} {}", if n == 1 { one } else { many });
    match (tasks, blocks) {
        (0, 0) => None,
        (n, 0) => Some(format!("with {}", plural(n, "task", "tasks"))),
        (0, b) => Some(format!("with {}", plural(b, "time block", "time blocks"))),
        (n, b) => Some(format!(
            "with {} and {}",
            plural(n, "task", "tasks"),
            plural(b, "time block", "time blocks")
        )),
    }
}

/// A time-sensitive task is one with a deadline: without a due date there is
/// nothing for it to be sensitive to. See [`Task::time_sensitive`].
fn check_time_sensitive(task: &Task) -> Result<()> {
    if task.time_sensitive && task.due_date.is_none() {
        return Err(Error::Invalid("a time-sensitive task needs a due date".into()));
    }
    Ok(())
}

impl Vault {
    /// Does this vault's backend store tasks at all?
    pub fn supports_tasks(&self) -> bool {
        self.with_tasks(|_| Ok(())).is_ok()
    }

    /// Run `f` against the task store, or explain that there isn't one.
    pub(super) fn with_tasks<T>(&self, f: impl FnOnce(&dyn TaskStore) -> Result<T>) -> Result<T> {
        self.with_domain(Domain::Tasks, |s| s.tasks().map(f))
    }

    pub fn projects(&self) -> Result<Vec<Project>> {
        self.with_tasks(|t| {
            let mut ps = t.list_projects()?;
            ps.sort_by(|a, b| a.sort_order.cmp(&b.sort_order).then_with(|| a.name.cmp(&b.name)));
            Ok(ps)
        })
    }

    pub fn project(&self, id: ProjectId) -> Result<Project> {
        self.with_tasks(|t| t.get_project(id))
    }

    pub fn save_project(&self, project: &Project) -> Result<()> {
        self.writable()?;
        let saving = self.edit_locks.tasks.lock().unwrap_or_else(PoisonError::into_inner);
        let project = self.with_tasks(|t| {
            let mut project = project.clone();
            if let Ok(stored) = t.get_project(project.id) {
                project.keep_server_fields(&stored);
            }
            t.put_project(&project)?;
            Ok(project)
        })?;
        drop(saving);
        self.wrote(RecordKind::Project, project.id);
        Ok(())
    }

    /// Delete a project, its tasks and their time blocks. Only the project
    /// itself is recorded as touched -- the cascade has no ids in hand here
    /// to name individually.
    ///
    /// Kept in Recently deleted first, with every task, subtask and block it
    /// takes. A project that is not there is deleted as before (nothing).
    pub fn delete_project(&self, id: ProjectId) -> Result<()> {
        self.writable()?;
        if let Some(project) = self.found(self.with_tasks(|t| t.get_project(id)))? {
            let roots = self.tasks(&TaskQuery::in_project(id))?;
            let tasks = self.with_descendants(roots)?;
            let blocks = self.blocks_booked_on(Some(id), &tasks)?;
            let detail = describe_cascade(tasks.len(), blocks.len());
            self.keep_deleted(
                id.to_string(),
                project.name.clone(),
                detail,
                Trashed::Project(TrashedProject { project, tasks, blocks }),
            )?;
        }
        self.with_tasks(|t| t.delete_project(id))?;
        self.wrote(RecordKind::Project, id);
        Ok(())
    }

    pub fn tasks(&self, query: &TaskQuery) -> Result<Vec<Task>> {
        self.with_tasks(|t| t.list_tasks(query))
    }

    pub fn task(&self, id: TaskId) -> Result<Task> {
        self.with_tasks(|t| t.get_task(id))
    }

    /// Save a task. A task with a repeat writes the next occurrence as a
    /// new task when this one is marked done; a session is never
    /// time-sensitive.
    ///
    /// What only the service writes is kept from the stored task
    /// ([`Task::keep_server_fields`]), read and written over under one lock:
    /// filing landing between the two would be lost.
    pub fn save_task(&self, task: &Task) -> Result<()> {
        self.writable()?;
        let mut incoming = task.clone();
        if incoming.is_session() {
            incoming.time_sensitive = false;
        }
        if incoming.title.trim().is_empty() {
            return Err(Error::Invalid("a task needs a title".into()));
        }
        if incoming.parent_id == Some(incoming.id) {
            return Err(Error::Invalid("a task can’t be its own subtask".into()));
        }
        check_time_sensitive(&incoming)?;
        if let Some(repeat) = &incoming.repeat {
            repeat.validate()?;
        }
        let zone = self.zone();
        let saving = self.edit_locks.tasks.lock().unwrap_or_else(PoisonError::into_inner);
        let ids: Vec<TaskId> = self.with_tasks(|t| {
            let mut task = incoming;
            let mut writes = Vec::new();
            let mut ids = Vec::new();
            if let Ok(stored) = t.get_task(task.id) {
                task.keep_server_fields(&stored);
                if let Some(next) = materialise_repeat(&mut task, &stored, &zone) {
                    ids.push(next.id);
                    writes.push(next);
                }
                count_deferral(&mut task, &stored);
            }
            ids.push(task.id);
            writes.push(task);
            if writes.len() == 1 {
                t.put_task(&writes[0])?;
            } else {
                t.put_tasks(&writes)?;
            }
            Ok(ids)
        })?;
        drop(saving);
        for id in ids {
            self.wrote(RecordKind::Task, id);
        }
        Ok(())
    }

    /// Write several tasks as one operation. This is what a board reorder
    /// is: dragging one card renumbers everything below it in two columns.
    /// Repeats and sessions settle the same way as in [`Vault::save_task`].
    pub fn save_tasks(&self, tasks: &[Task]) -> Result<()> {
        self.writable()?;
        let mut incoming = Vec::with_capacity(tasks.len());
        for task in tasks {
            let mut task = task.clone();
            if task.is_session() {
                task.time_sensitive = false;
            }
            if task.title.trim().is_empty() {
                return Err(Error::Invalid("a task needs a title".into()));
            }
            check_time_sensitive(&task)?;
            if let Some(repeat) = &task.repeat {
                repeat.validate()?;
            }
            incoming.push(task);
        }
        let zone = self.zone();
        let saving = self.edit_locks.tasks.lock().unwrap_or_else(PoisonError::into_inner);
        let ids: Vec<TaskId> = self.with_tasks(|s| {
            let mut writes = Vec::new();
            let mut ids = Vec::new();
            for mut task in incoming {
                if let Ok(stored) = s.get_task(task.id) {
                    task.keep_server_fields(&stored);
                    if let Some(next) = materialise_repeat(&mut task, &stored, &zone) {
                        ids.push(next.id);
                        writes.push(next);
                    }
                    count_deferral(&mut task, &stored);
                }
                ids.push(task.id);
                writes.push(task);
            }
            s.put_tasks(&writes)?;
            Ok(ids)
        })?;
        drop(saving);
        for id in ids {
            self.wrote(RecordKind::Task, id);
        }
        Ok(())
    }

    /// Delete a task, its subtasks and their time blocks. Only the task
    /// itself is recorded as touched -- the cascade has no ids in hand here
    /// to name individually.
    ///
    /// Kept in Recently deleted first, with the subtasks and blocks it
    /// takes. A task that is not there is deleted as before (nothing).
    pub fn delete_task(&self, id: TaskId) -> Result<()> {
        self.writable()?;
        if let Some(task) = self.found(self.with_tasks(|t| t.get_task(id)))? {
            let mut all = self.with_descendants(vec![task.clone()])?;
            all.retain(|t| t.id != id);
            let mut counted = vec![task.clone()];
            counted.extend(all.iter().cloned());
            let blocks = self.blocks_booked_on(None, &counted)?;
            let detail = describe_cascade(all.len(), blocks.len());
            self.keep_deleted(
                id.to_string(),
                task.title.clone(),
                detail,
                Trashed::Task(TrashedTask { task, subtasks: all, blocks }),
            )?;
        }
        self.with_tasks(|t| t.delete_task(id))?;
        self.wrote(RecordKind::Task, id);
        Ok(())
    }

    pub fn blocks(&self, query: &BlockQuery) -> Result<Vec<TimeBlock>> {
        self.with_tasks(|t| t.list_blocks(query))
    }

    pub fn block(&self, id: BlockId) -> Result<TimeBlock> {
        self.with_tasks(|t| t.get_block(id))
    }

    /// Save `block`, with its [`BlockKind`] decided by the clock rather
    /// than by the caller -- see [`Vault::settle_blocks`].
    pub fn save_block(&self, block: &TimeBlock) -> Result<()> {
        self.writable()?;
        block.validate()?;
        let mut block = block.clone();
        self.settle(std::slice::from_mut(&mut block), jiff::Timestamp::now())?;
        self.with_tasks(|t| t.put_block(&block))?;
        self.wrote(RecordKind::Block, block.id);
        Ok(())
    }

    /// The person's save of a task, from the interface: as
    /// [`Vault::save_task`], and a change of its day or time pins its time,
    /// a change of a session's content pins its content, so the assistant
    /// leaves them alone. Sending back only a different `pins` value unpins.
    pub fn save_task_by_owner(&self, task: &Task) -> Result<()> {
        self.writable()?;
        let mut task = task.clone();
        let mut was = None;
        match self.with_tasks(|t| t.get_task(task.id)) {
            Ok(stored) => {
                apply_owner_pins(&mut task, &stored);
                was = Some(stored);
            }
            Err(Error::NotFound { .. } | Error::Unsupported(_)) => {
                task.pins = Pins::default();
            }
            Err(e) => return Err(e),
        }
        self.save_task(&task)?;
        if let Some(was) = was {
            self.learn_from_moved_task(&was, &task, jiff::Timestamp::now());
        }
        Ok(())
    }

    /// [`Vault::save_task_by_owner`] for several tasks at once.
    pub fn save_tasks_by_owner(&self, tasks: &[Task]) -> Result<()> {
        self.writable()?;
        let mut adjusted = Vec::with_capacity(tasks.len());
        let mut were = Vec::new();
        for task in tasks {
            let mut task = task.clone();
            match self.with_tasks(|t| t.get_task(task.id)) {
                Ok(stored) => {
                    apply_owner_pins(&mut task, &stored);
                    were.push((stored, adjusted.len()));
                }
                Err(Error::NotFound { .. } | Error::Unsupported(_)) => {
                    task.pins = Pins::default();
                }
                Err(e) => return Err(e),
            }
            adjusted.push(task);
        }
        self.save_tasks(&adjusted)?;
        let now = jiff::Timestamp::now();
        for (was, at) in were {
            self.learn_from_moved_task(&was, &adjusted[at], now);
        }
        Ok(())
    }

    /// The person's save of a block: as [`Vault::save_block`], and a change
    /// of its time pins it. Sending back only a different `pinned` value
    /// unpins.
    pub fn save_block_by_owner(&self, block: &TimeBlock) -> Result<()> {
        self.writable()?;
        let mut block = block.clone();
        let mut was = None;
        match self.with_tasks(|t| t.get_block(block.id)) {
            Ok(stored) => {
                let moved = block.start != stored.start
                    || block.end != stored.end
                    || block.local_date != stored.local_date;
                // Not moved, and the pin stays as sent: that is how the owner
                // unpins a block.
                block.pinned = block.pinned || moved;
                was = moved.then_some(stored);
            }
            Err(Error::NotFound { .. } | Error::Unsupported(_)) => block.pinned = false,
            Err(e) => return Err(e),
        }
        self.save_block(&block)?;
        if let Some(was) = was {
            self.learn_from_moved_block(&was, &block, jiff::Timestamp::now());
        }
        Ok(())
    }

    /// Bring every block's [`BlockKind`] in line with the clock: a block
    /// whose end has passed is time spent, one that has not started yet is
    /// a plan. Answers how many changed.
    ///
    /// The calendar draws no difference between the two -- an hour on it
    /// is an hour on it, the way every other calendar treats one -- so
    /// "what did I spend my time on" can only be "whatever was on the
    /// calendar, once it happened". The kind is still stored, because that
    /// is what goals, the Overview and a task's logged time add up, and a
    /// stored kind keeps every one of those sums a plain query.
    ///
    /// One exception: a plan that has ended but overlaps a record of the
    /// same thing stays a plan, uncounted. That record is the timer's
    /// account of the same hour, or the copy the old "This is what
    /// happened" button made, and counting both would count the hour twice.
    /// Delete the record and the plan counts again, at the next settle.
    ///
    /// `since` bounds how far back to look. The minute scheduler passes the
    /// last couple of days, since only blocks that have just ended can have
    /// changed; unlocking passes `None`, once, to settle the whole history.
    pub fn settle_blocks(
        &self,
        now: jiff::Timestamp,
        since: Option<jiff::civil::Date>,
    ) -> Result<usize> {
        self.writable()?;
        let today = now.to_zoned(jiff::tz::TimeZone::UTC).date();
        let (yesterday, tomorrow) = (
            today.checked_sub(jiff::Span::new().days(1)).unwrap_or(today),
            today.checked_add(jiff::Span::new().days(1)).unwrap_or(today),
        );
        let ended = BlockQuery {
            from: since,
            to: Some(tomorrow),
            kind: Some(BlockKind::Planned),
            ..Default::default()
        };
        let ahead = BlockQuery {
            from: Some(yesterday),
            kind: Some(BlockKind::Actual),
            ..Default::default()
        };
        let mut blocks: Vec<TimeBlock> = self
            .blocks(&ended)?
            .into_iter()
            .filter(|b| b.end <= now)
            .chain(self.blocks(&ahead)?.into_iter().filter(|b| b.start > now))
            .collect();
        let changed = self.settle(&mut blocks, now)?;
        let changed: Vec<TimeBlock> = changed.into_iter().map(|i| blocks[i].clone()).collect();
        if changed.is_empty() {
            return Ok(0);
        }
        self.with_tasks(|t| t.put_blocks(&changed))?;
        for b in &changed {
            self.wrote(RecordKind::Block, b.id);
        }
        Ok(changed.len())
    }

    /// Set each block's kind from `now`, in memory; answers the indices
    /// that changed. See [`Vault::settle_blocks`] for the rule.
    fn settle(&self, blocks: &mut [TimeBlock], now: jiff::Timestamp) -> Result<Vec<usize>> {
        // The records an ended plan could be a duplicate of: those on disk
        // around the plans in question, and any in `blocks` itself.
        let ended_plans = || blocks.iter().filter(|b| b.kind == BlockKind::Planned && b.end <= now);
        let from = ended_plans().map(|b| b.local_date).min();
        let to = ended_plans().map(|b| b.local_date).max();
        let mut records: Vec<TimeBlock> = match (from, to) {
            (Some(from), Some(to)) => self.blocks(&BlockQuery {
                from: from.checked_sub(jiff::Span::new().days(1)).ok(),
                to: to.checked_add(jiff::Span::new().days(1)).ok(),
                kind: Some(BlockKind::Actual),
                ..Default::default()
            })?,
            _ => Vec::new(),
        };
        records.retain(|r| !blocks.iter().any(|b| b.id == r.id));
        records.extend(blocks.iter().filter(|b| b.kind == BlockKind::Actual).cloned());

        let mut changed = Vec::new();
        for (i, b) in blocks.iter_mut().enumerate() {
            let kind = if b.start > now {
                BlockKind::Planned
            } else if b.end > now {
                // Under way: whatever it was, until it ends.
                b.kind
            } else if b.kind == BlockKind::Planned
                && records.iter().any(|r| {
                    r.id != b.id
                        && r.subject == b.subject
                        && (b.subject != crate::task::BlockSubject::Adhoc || r.title == b.title)
                        && r.start < b.end
                        && b.start < r.end
                })
            {
                BlockKind::Planned
            } else {
                BlockKind::Actual
            };
            if kind != b.kind {
                b.kind = kind;
                b.updated_at = now;
                changed.push(i);
            }
        }
        Ok(changed)
    }

    pub fn delete_block(&self, id: BlockId) -> Result<()> {
        self.writable()?;
        if let Some(block) = self.found(self.with_tasks(|t| t.get_block(id)))? {
            self.keep_blocks(vec![block])?;
        }
        self.with_tasks(|t| t.delete_block(id))?;
        self.wrote(RecordKind::Block, id);
        Ok(())
    }

    /// Save `block` as the start of a repeating series -- or, with `rule`
    /// `None`, as a block that no longer repeats -- and write out the rest
    /// of the series after it.
    ///
    /// What "the rest" replaces is every *later* block of the series `block`
    /// already belonged to, so the same call makes a series, changes how one
    /// repeats from here on, carries an edit to this block forward onto the
    /// ones after it, and stops one repeating. Earlier blocks are left alone,
    /// the way every calendar's "this and following" leaves them: they keep
    /// their old series, and that series simply ends where this one begins.
    ///
    /// Occurrences are written [`BLOCK_SERIES_DAYS`] ahead of `block` and no
    /// further -- see [`crate::task::BlockSeries`] for why a repeat of your
    /// own is rows rather than a rule. Each one's kind is settled by the
    /// clock, the same as [`Vault::save_block`]'s.
    ///
    /// Answers every block written, `block` first.
    pub fn save_block_series(
        &self,
        block: &TimeBlock,
        rule: Option<&Recurrence>,
    ) -> Result<Vec<TimeBlock>> {
        self.writable()?;
        block.validate()?;
        if let Some(rule) = rule {
            rule.validate()?;
        }

        // Whatever series this block is in *on disk* is the one whose later
        // blocks are replaced -- not whatever the caller's copy says, which
        // may be one it is in the middle of changing.
        let stored = match self.block(block.id) {
            Ok(b) => Some(b),
            Err(Error::NotFound { .. }) => None,
            Err(e) => return Err(e),
        };
        let old_series = stored.as_ref().and_then(|b| b.series.clone()).or(block.series.clone());
        let from = stored.as_ref().map_or(block.start, |b| b.start.min(block.start));
        let doomed: Vec<BlockId> = match &old_series {
            Some(series) => self
                .series_members(series.id, crate::model::local_date_in(from, &block.tz), None)?
                .into_iter()
                .filter(|b| b.id != block.id && b.start >= from)
                .map(|b| b.id)
                .collect(),
            None => Vec::new(),
        };

        let now = jiff::Timestamp::now();
        let mut head = block.clone();
        head.updated_at = now;
        head.series = rule.map(|rule| BlockSeries { id: block.id, rule: rule.clone() });
        let mut written = vec![head.clone()];
        if let Some(series) = &head.series {
            let zone = jiff::tz::TimeZone::get(&head.tz).unwrap_or(jiff::tz::TimeZone::UTC);
            let seed = head.start.to_zoned(zone.clone()).datetime();
            let length = head.end.duration_since(head.start);
            let through = head
                .local_date
                .checked_add(jiff::Span::new().days(BLOCK_SERIES_DAYS))
                .unwrap_or(head.local_date);
            for at in series.rule.occurrences(seed, through, BLOCK_SERIES_CAP).into_iter().skip(1) {
                // The wall-clock time holds across a change of clocks:
                // "nine every Monday" is nine in October and in November.
                let Ok(start) = zone.to_ambiguous_zoned(at).later().map(|z| z.timestamp()) else {
                    continue;
                };
                let mut copy = head.clone();
                copy.id = BlockId::new();
                copy.start = start;
                copy.end = start + length;
                copy.local_date = at.date();
                copy.kind = BlockKind::Planned;
                copy.created_at = now;
                copy.updated_at = now;
                written.push(copy);
            }
        }
        // A series started in the past has members that have already
        // happened, and the head itself may have.
        self.settle(&mut written, now)?;

        self.with_tasks(|t| {
            t.delete_blocks(&doomed)?;
            t.put_blocks(&written)
        })?;
        for id in &doomed {
            self.wrote(RecordKind::Block, *id);
        }
        for b in &written {
            self.wrote(RecordKind::Block, b.id);
        }
        Ok(written)
    }

    /// Delete `id`'s series: every block of it from `id` on, or all of it.
    /// Answers the ids deleted. A block that does not repeat is refused
    /// rather than deleted alone -- that is [`Vault::delete_block`]'s job,
    /// and a caller that thought it was deleting a series should hear that
    /// it was not.
    pub fn delete_block_series(&self, id: BlockId, scope: SeriesScope) -> Result<Vec<BlockId>> {
        self.writable()?;
        let block = self.block(id)?;
        let series = block
            .series
            .clone()
            .ok_or_else(|| Error::Invalid("that block doesn’t repeat".into()))?;
        let from = match scope {
            SeriesScope::Following => block.local_date,
            // The first block's day, when it is still there to ask; a series
            // never reaches further back than it reaches forward otherwise.
            SeriesScope::All => match self.block(series.id) {
                Ok(first) => first.local_date.min(block.local_date),
                Err(_) => block
                    .local_date
                    .checked_sub(jiff::Span::new().days(BLOCK_SERIES_DAYS))
                    .unwrap_or(block.local_date),
            },
        };
        let members: Vec<TimeBlock> = self
            .series_members(series.id, from, Some(block.local_date))?
            .into_iter()
            .filter(|b| scope == SeriesScope::All || b.start >= block.start || b.id == block.id)
            .collect();
        let doomed: Vec<BlockId> = members.iter().map(|b| b.id).collect();
        self.keep_blocks(members)?;
        self.with_tasks(|t| t.delete_blocks(&doomed))?;
        for id in &doomed {
            self.wrote(RecordKind::Block, *id);
        }
        Ok(doomed)
    }

    /// Keep `blocks` -- one block, or a series' run -- in Recently deleted as
    /// one entry, ahead of the delete that removes them.
    fn keep_blocks(&self, blocks: Vec<TimeBlock>) -> Result<()> {
        let Some(first) = blocks.first() else { return Ok(()) };
        let title = if first.title.trim().is_empty() {
            super::trash::untitled(crate::trash::TrashKind::Block)
        } else {
            first.title.clone()
        };
        let title = format!("{title}, {}", first.local_date);
        let detail =
            (blocks.len() > 1).then(|| format!("and {} more in the series", blocks.len() - 1));
        self.keep_deleted(
            first.id.to_string(),
            title,
            detail,
            Trashed::Block(TrashedBlock { blocks }),
        )?;
        Ok(())
    }

    /// `Ok(None)` for a record that is not there, so a delete of nothing
    /// stays a delete of nothing and has nothing to keep.
    fn found<T>(&self, read: Result<T>) -> Result<Option<T>> {
        match read {
            Ok(v) => Ok(Some(v)),
            Err(Error::NotFound { .. }) => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// `roots` and every subtask beneath them, at any depth -- what a delete
    /// of them takes, whichever project a subtask was filed into. A task
    /// that somehow is its own ancestor is visited once.
    fn with_descendants(&self, roots: Vec<Task>) -> Result<Vec<Task>> {
        let mut seen: std::collections::HashSet<TaskId> = roots.iter().map(|t| t.id).collect();
        let mut all = roots;
        let mut next = 0;
        while next < all.len() {
            let parent = all[next].id;
            next += 1;
            for child in self.tasks(&TaskQuery::children_of(parent))? {
                if seen.insert(child.id) {
                    all.push(child);
                }
            }
        }
        Ok(all)
    }

    /// The time blocks booked on a goal's sessions, kept with them when the
    /// goal goes to Recently deleted.
    pub(super) fn session_blocks(&self, sessions: &[Task]) -> Result<Vec<TimeBlock>> {
        if sessions.is_empty() {
            return Ok(Vec::new());
        }
        self.blocks_booked_on(None, sessions)
    }

    /// Every block a delete of these tasks (and of `project`, when it is a
    /// project's) removes: those booked on any task, and those booked on the
    /// project itself.
    fn blocks_booked_on(
        &self,
        project: Option<ProjectId>,
        tasks: &[Task],
    ) -> Result<Vec<TimeBlock>> {
        let mut blocks = Vec::new();
        if let Some(id) = project {
            blocks.extend(self.blocks(&BlockQuery { project_id: Some(id), ..Default::default() })?);
        }
        for task in tasks {
            blocks.extend(self.blocks(&BlockQuery::for_task(task.id))?);
        }
        Ok(blocks)
    }

    /// Write back, exactly as they were, the records a trashed project, task
    /// or block held. Not [`Vault::save_task`] and its kin: those would stamp
    /// a deferral, settle a block's kind by today's clock or keep a server's
    /// fields, and a record put back should read as it did before it went.
    pub(crate) fn put_back_tasks(
        &self,
        project: Option<&Project>,
        tasks: &[Task],
        blocks: &[TimeBlock],
    ) -> Result<()> {
        self.writable()?;
        self.with_tasks(|t| {
            if let Some(project) = project {
                t.put_project(project)?;
            }
            t.put_tasks(tasks)?;
            t.put_blocks(blocks)
        })?;
        if let Some(project) = project {
            self.wrote(RecordKind::Project, project.id);
        }
        for t in tasks {
            self.wrote(RecordKind::Task, t.id);
        }
        for b in blocks {
            self.wrote(RecordKind::Block, b.id);
        }
        Ok(())
    }

    /// Every block of series `series` filed on or after `from`, as far
    /// ahead as a series is ever written from `anchor` (or from `from`).
    fn series_members(
        &self,
        series: BlockId,
        from: jiff::civil::Date,
        anchor: Option<jiff::civil::Date>,
    ) -> Result<Vec<TimeBlock>> {
        let reach = anchor.unwrap_or(from).max(from);
        let to = reach.checked_add(jiff::Span::new().days(BLOCK_SERIES_DAYS + 31)).unwrap_or(reach);
        Ok(self
            .blocks(&BlockQuery::between(from, to))?
            .into_iter()
            .filter(|b| b.series.as_ref().is_some_and(|s| s.id == series))
            .collect())
    }

    /// Counts for the sidebar, as of the calendar day `today`.
    ///
    /// A plan's sessions are left out of the per-project counts: they belong
    /// to their goal, and the Inbox and project lists leave them out, so a
    /// badge counting them would promise tasks the list does not show. They
    /// still count towards today and overdue, where Today shows them.
    pub fn task_stats(&self, today: jiff::civil::Date) -> Result<TaskStats> {
        self.with_tasks(|t| {
            let mut stats = t.task_stats(today)?;
            let sessions = t.list_tasks(&TaskQuery {
                sessions: Some(true),
                statuses: TaskStatus::ALL.iter().copied().filter(|s| s.is_open()).collect(),
                ..Default::default()
            })?;
            for session in sessions.iter().filter(|s| s.status.is_open()) {
                if let Some(row) =
                    stats.open_by_project.iter_mut().find(|r| r.project_id == session.project_id)
                {
                    row.open = row.open.saturating_sub(1);
                }
            }
            stats.open_by_project.retain(|r| r.open > 0);
            Ok(stats)
        })
    }

    /// Every tag used on an entry, most used first, ties broken
    /// alphabetically.
    ///
    /// The journal-domain twin of [`Vault::task_tags`], and it lives here for
    /// the same reason that one does: which tags exist and how often they are
    /// used is a question about the vault's contents, not about the shell
    /// asking. It had been a loop in the desktop shell's command handler,
    /// which meant the CLI could not answer it and the two front ends were
    /// one copy-paste away from sorting the list differently.
    pub fn entry_tags(&self) -> Result<Vec<(String, u32)>> {
        let mut counts: std::collections::BTreeMap<String, u32> = Default::default();
        for e in self.entries(&EntryQuery::default())? {
            for tag in e.tags {
                *counts.entry(tag).or_default() += 1;
            }
        }
        let mut out: Vec<(String, u32)> = counts.into_iter().collect();
        out.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        Ok(out)
    }

    /// Every tag in the task domain with how often it is used, most used
    /// first, ties broken alphabetically.
    ///
    /// Tags are inside the sealed payloads -- the same trade the journal
    /// makes -- so this is a decrypt-and-count pass rather than an index
    /// lookup. That is affordable at the scale a person's todo list reaches,
    /// and it is what keeps the database file from listing what someone is
    /// working on to anyone who opens it.
    pub fn task_tags(&self) -> Result<Vec<(String, u32)>> {
        self.with_tasks(|t| {
            let mut counts: std::collections::BTreeMap<String, u32> = Default::default();
            let mut bump = |tags: &[String]| {
                for tag in tags {
                    *counts.entry(tag.clone()).or_default() += 1;
                }
            };
            for p in t.list_projects()? {
                bump(&p.tags);
            }
            for task in t.list_tasks(&TaskQuery::default())? {
                bump(&task.tags);
            }
            for b in t.list_blocks(&BlockQuery::default())? {
                bump(&b.tags);
            }
            let mut out: Vec<(String, u32)> = counts.into_iter().collect();
            out.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
            Ok(out)
        })
    }
}

/// Count a deadline pushed later: when the saved copy has a due date and this
/// one has a later one, the task has been put off once more. Counted here, in
/// the one place every save passes, so no caller has to remember; the assistant
/// reads the count to see that something is stuck. A task being finished or
/// dropped is not being put off, and neither is one whose date moved earlier
/// or was never set.
fn count_deferral(task: &mut Task, stored: &Task) {
    // The dates it was put off from are the vault's, like the count: a copy
    // that carries fewer was made before the last of them.
    if task.deferred_from.len() < stored.deferred_from.len() {
        task.deferred_from.clone_from(&stored.deferred_from);
    }
    let finishing = matches!(task.status, TaskStatus::Done | TaskStatus::Cancelled);
    if let (Some(was), Some(now)) = (stored.due_date, task.due_date)
        && now > was
        && !finishing
    {
        task.deferrals = task.deferrals.max(stored.deferrals.saturating_add(1));
        let mut from = stored.deferred_from.clone();
        from.push(was);
        let over = from.len().saturating_sub(crate::task::MAX_DEFERRED_FROM);
        from.drain(..over);
        task.deferred_from = from;
    }
}

/// What the owner's edit changed, in pins the assistant reads.
fn apply_owner_pins(task: &mut Task, stored: &Task) {
    let detected = Pins {
        time: task.due_date != stored.due_date
            || task.due_time != stored.due_time
            || task.start_date != stored.start_date,
        content: match (&task.session, &stored.session) {
            (Some(a), Some(b)) => a.items != b.items || a.test != b.test,
            (None, None) => false,
            _ => true,
        },
    };
    // An edit that touches neither the time nor the content keeps the pins
    // it was sent with: that is how the owner unpins, and comparing whole
    // records would read a stale stamp or server-kept field as an edit and
    // keep the pin.
    task.pins = Pins {
        time: task.pins.time || detected.time,
        content: task.pins.content || detected.content,
    };
}

/// The hour, local, up to which a day is still the evening before.
const SMALL_HOURS: i8 = 4;

/// A task just marked done with a repeat writes its next occurrence as a new
/// task, and drops the repeat from this one so saving it again cannot make a
/// second copy. Both carry the [series](Task::series) they belong to, which
/// starts at this task when it had none. `None` when this is not that transition or the rule has no
/// next day. The new task starts fresh: no pins, deferrals or completion
/// stamp, and what a session holds without how this one went. Its reminder
/// moves with its due day, so a 9 am reminder stays a 9 am reminder; and a
/// task for the assistant with no reminder of its own waits for its day, since
/// otherwise it would be due the moment it was made, run at once, and make the
/// next one straight away.
fn materialise_repeat(task: &mut Task, stored: &Task, zone: &jiff::tz::TimeZone) -> Option<Task> {
    if stored.status == TaskStatus::Done || task.status != TaskStatus::Done {
        return None;
    }
    let repeat = task.repeat.take()?;
    let done_at = task.completed_at.unwrap_or_else(jiff::Timestamp::now);
    let done = done_at.to_zoned(zone.clone());
    // An evening's wind-down finished at half past midnight was yesterday's,
    // and tonight's is still to come.
    let completion = match done.date().yesterday() {
        Ok(evening) if done.hour() < SMALL_HOURS && task.due_date.is_some_and(|d| d <= evening) => {
            evening
        }
        _ => done.date(),
    };
    let next = match &repeat.every {
        RepeatEvery::Calendar { rule } => {
            let seed = task.due_date.unwrap_or(completion);
            let after = task.due_date.map_or(completion, |due| due.max(completion));
            rule.next_after(seed, after)
        }
        RepeatEvery::SinceLastDone { days } => {
            completion.checked_add(jiff::Span::new().days(i64::from(*days))).ok()
        }
    }?;
    // The first task of a repetition starts it, with its own due date. A later
    // one passes on what it was given, a missing date included.
    if task.series.is_none() {
        task.series = Some(task.id);
        task.series_start = task.due_date;
    }
    let mut next_task = Task::new(task.title.clone());
    next_task.notes = task.notes.clone();
    next_task.project_id = task.project_id;
    next_task.parent_id = task.parent_id;
    next_task.purpose = task.purpose;
    next_task.tags = task.tags.clone();
    next_task.priority = task.priority;
    next_task.estimate_minutes = task.estimate_minutes;
    next_task.assignee = task.assignee;
    next_task.repeat = Some(repeat.clone());
    next_task.series = task.series;
    next_task.series_start = task.series_start;
    next_task.origin = TaskOrigin::Repeat;
    next_task.status = TaskStatus::Todo;
    next_task.due_date = Some(next);
    next_task.due_time = repeat.time;
    next_task.time_sensitive = task.time_sensitive;
    next_task.starts = task.starts.clone();
    next_task.session = task.session.clone().map(|session| Session {
        workout_id: None,
        unlinked: false,
        placeholder: false,
        effort: None,
        felt: String::new(),
        ..session
    });
    let from = task.due_date.unwrap_or(completion);
    next_task.remind_at = match task.remind_at {
        Some(at) => next
            .since(from)
            .ok()
            .and_then(|shift| at.to_zoned(zone.clone()).checked_add(shift).ok())
            .map(|z| z.timestamp()),
        None if task.assignee == Assignee::Assistant => next
            .to_datetime(repeat.time.unwrap_or(jiff::civil::Time::midnight()))
            .to_zoned(zone.clone())
            .ok()
            .map(|z| z.timestamp()),
        None => None,
    };
    Some(next_task)
}
