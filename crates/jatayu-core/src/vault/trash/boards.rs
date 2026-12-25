//! Capture and restore for `crate::trash::boards`'s payload. See the parent
//! module's contract.

use super::TrashPayload;
use crate::error::Result;
use crate::id::{CustomCardId, TrashId};
use crate::record::RecordKind;
use crate::trash::Trashed;
use crate::trash::boards::TrashedCustomCard;
use crate::vault::Vault;

impl Vault {
    pub(in crate::vault) fn keep_custom_card(&self, id: CustomCardId) -> Result<Option<TrashId>> {
        let Some(card) = self.custom_cards()?.into_iter().find(|card| card.id == id) else {
            return Ok(None);
        };
        let title = card.name.trim().to_string();
        self.keep_deleted(
            id.to_string(),
            title,
            None,
            Trashed::CustomCard(TrashedCustomCard { card }),
        )
    }
}

impl TrashPayload for TrashedCustomCard {
    fn restore(self, vault: &Vault) -> Result<()> {
        vault.read(|u| u.store.put_custom_card(&self.card))?;
        vault.wrote(RecordKind::CustomCard, self.card.id);
        Ok(())
    }
}
