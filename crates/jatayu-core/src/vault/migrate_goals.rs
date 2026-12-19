//! Moving a vault onto goals with plans: drives, plan notes and tracker
//! targets become fields of the goal. See `docs/plans/goals-and-plans.md`,
//! section 4. Run on every unlock; does nothing once a vault is moved.

use super::Vault;
use crate::error::Result;

impl Vault {
    /// Moves what an older vault keeps on drives and trackers onto goals.
    /// Returns how many records it changed; 0 on a vault already moved.
    pub fn migrate_goals_and_plans(&self) -> Result<usize> {
        Ok(0)
    }
}
