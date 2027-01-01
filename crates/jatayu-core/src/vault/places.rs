//! What somebody calls the places they go to, as the vault sees it. See
//! [`crate::going::named`].
//!
//! Changing the names here does not call `wrote()`: they are one record with
//! no `RecordKind`, as the pages of cards are, and the command that changes
//! them declares its own change.

use super::Vault;
use crate::error::Result;
use crate::going::named::PlaceNames;

impl Vault {
    /// Every name given to a place, or none until one is.
    pub fn place_names(&self) -> Result<PlaceNames> {
        Ok(self.read(|u| u.store.place_names())?.unwrap_or_default())
    }

    /// Read the names, change them with `change`, and save them, with no other
    /// such change in between -- and answer with what was stored. Saves only
    /// when `change` changed something.
    pub fn update_place_names<T>(
        &self,
        change: impl FnOnce(&mut PlaceNames) -> Result<T>,
    ) -> Result<(PlaceNames, T)> {
        let _writing =
            self.edit_locks.places.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        self.writable()?;
        let mut names = self.place_names()?;
        let before = names.clone();
        let out = change(&mut names)?;
        if names != before {
            self.read(|u| u.store.put_place_names(&names))?;
        }
        Ok((names, out))
    }
}
