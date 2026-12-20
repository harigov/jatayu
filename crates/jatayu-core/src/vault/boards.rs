//! Pages of cards, as the vault sees them: the Overview, Health's dashboard,
//! the mail home and the Feed's home. See [`crate::board`].
//!
//! No command's write here calls `wrote()`: the pages have no `RecordKind`,
//! and the commands that change them declare their own change, as the notices
//! row's do.

use super::Vault;
use crate::board::Boards;
use crate::error::Result;

impl Vault {
    /// Every arranged page, or `Boards::default()` until one is saved.
    pub fn boards(&self) -> Result<Boards> {
        Ok(self.read(|u| u.store.boards())?.unwrap_or_default())
    }

    /// Read the pages, change them with `change`, and save them, with no
    /// other such change in between -- and answer with what was stored.
    /// Saves only when `change` changed something.
    pub fn update_boards<T>(
        &self,
        change: impl FnOnce(&mut Boards) -> Result<T>,
    ) -> Result<(Boards, T)> {
        let _writing =
            self.edit_locks.boards.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        self.writable()?;
        let mut boards = self.boards()?;
        let before = boards.clone();
        let out = change(&mut boards)?;
        if boards != before {
            self.read(|u| u.store.put_boards(&boards))?;
        }
        Ok((boards, out))
    }
}
