//! Capture and restore for `crate::trash::sittings`'s payload. See the parent
//! module's contract.

use super::TrashPayload;
use crate::error::Result;
use crate::id::{SavedSessionId, TrashId};
use crate::trash::Trashed;
use crate::trash::sittings::TrashedSavedSession;
use crate::vault::Vault;

impl Vault {
    pub(in crate::vault) fn keep_saved_session(
        &self,
        id: SavedSessionId,
    ) -> Result<Option<TrashId>> {
        let Some(saved) = self.saved_sessions()?.into_iter().find(|s| s.id == id) else {
            return Ok(None);
        };
        let title = saved.name.clone();
        self.keep_deleted(
            id.to_string(),
            title,
            None,
            Trashed::SavedSession(TrashedSavedSession { saved }),
        )
    }
}

impl TrashPayload for TrashedSavedSession {
    fn restore(self, vault: &Vault) -> Result<()> {
        vault.put_saved_session(&self.saved)
    }

    fn release(&self, _vault: &Vault) -> Result<()> {
        Ok(())
    }
}
