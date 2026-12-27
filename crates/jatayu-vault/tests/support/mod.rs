//! The harness every end-to-end test in this directory is built on: a
//! throwaway vault over the real SQLite backend. The functions that run a tool
//! call through it are beside the assistant's tests, which take this file in.
//!
//! Rust compiles every file in `tests/` as its own binary, so this is shared
//! by `mod support;` in each of them rather than by being importable. That is
//! also why it carries `#![allow(dead_code)]` in effect: a binary that uses
//! only part of it would otherwise warn about the rest.

#![allow(dead_code)]

pub mod dump;
pub mod fixture;
pub mod since;
use jatayu_core::measure::Access;
use jatayu_core::plan::GoalTarget;
use jatayu_core::purpose::{Area, Goal, Purpose};
use jatayu_core::tracker::{Period, Target};
use jatayu_core::{Tracker, Vault, VaultConfig};
use std::path::Path;

/// A real vault over the SQLite backend, unencrypted for speed: these tests
/// are about the rules the vault applies, not about the envelope.
pub fn vault(dir: &Path) -> Vault {
    jatayu_vault::create(dir, VaultConfig { password: None, ..Default::default() }).unwrap()
}

/// A saved tracker, and a journal that shows its chip. Targets and karma set
/// on the tracker are moved onto a goal, as the current model keeps them.
pub fn a_tracked(vault: &Vault, mut tracker: Tracker) -> Tracker {
    let targets = std::mem::take(&mut tracker.targets);
    let karma = tracker.karma.take();
    let mut journal = jatayu_core::Journal::new("Health");
    journal.show(tracker.id);
    vault.save_journal(&journal).unwrap();
    vault.save_tracker(&tracker).unwrap();
    if !targets.is_empty() || karma.is_some() {
        let mut targets = targets;
        if targets.is_empty() {
            targets.push(Target::days(1, Period::Day));
        }
        let goal_targets: Vec<GoalTarget> = targets
            .into_iter()
            .enumerate()
            .map(|(i, target)| GoalTarget {
                metric: tracker.id,
                target,
                karma: if i == 0 { karma } else { None },
            })
            .collect();
        if let Some(Purpose::Goal { id }) = tracker.purpose
            && let Ok(mut goal) = vault.goal(id)
        {
            goal.targets.extend(goal_targets);
            vault.save_goal(&goal).unwrap();
        } else {
            let area_id = match tracker.purpose.and_then(|p| p.area_id()) {
                Some(id) if vault.area(id).is_ok() => id,
                _ => {
                    let areas = vault.areas().unwrap();
                    match areas.first() {
                        Some(area) => area.id,
                        None => {
                            let area = Area::new("Health");
                            vault.save_area(&area).unwrap();
                            area.id
                        }
                    }
                }
            };
            let mut goal = Goal::new(area_id, tracker.name.clone());
            goal.targets = goal_targets;
            vault.save_goal(&goal).unwrap();
        }
    }
    vault.tracker(&Access::everything(), tracker.id).unwrap()
}

/// The environment variable that turns a golden-file comparison into an
/// update. Copied from `jatayu-service/tests/support/mod.rs`'s own
/// `compare`, which this crate cannot reach across the crate boundary --
/// same name, so `make fix` regenerates both crates' snapshots in one pass.
pub const ACCEPT: &str = "UPDATE_SURFACE";

/// Compare `current` against the file at `path`, or write it if asked to.
///
/// `why` is what a reader should think about before accepting a diff to
/// this particular snapshot.
pub fn compare(path: &std::path::Path, current: &str, why: &str, accept_with: &str) {
    if std::env::var(ACCEPT).is_ok() {
        std::fs::write(path, current)
            .unwrap_or_else(|e| panic!("could not write {}: {e}", path.display()));
        return;
    }

    // A missing file reads as an empty one, so the first run in a checkout
    // that has never had one reports the whole snapshot as the change --
    // which is the truth, and is more useful than an error about a path.
    let recorded = std::fs::read_to_string(path).unwrap_or_default();
    if recorded != current {
        panic!("{why}\n\nThen: {accept_with}\n");
    }
}
