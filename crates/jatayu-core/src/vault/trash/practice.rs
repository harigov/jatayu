//! Capture and restore for `crate::trash::practice`'s payloads. See the parent
//! module's contract.

use super::TrashPayload;
use crate::error::{Error, Result};
use crate::files::{RefKind, RefOwner};
use crate::id::{PracticeItemId, PracticeTopicId, TrashId};
use crate::practice::PracticeItem;
use crate::trash::Trashed;
use crate::trash::practice::{TrashedPracticeItem, TrashedPracticeTopic};
use crate::vault::Vault;

impl Vault {
    /// Keep a topic and the items its delete will take with it. A topic that
    /// is not there keeps nothing: the delete goes on as it always did.
    pub(in crate::vault) fn keep_practice_topic(
        &self,
        id: PracticeTopicId,
        items: &[PracticeItem],
    ) -> Result<Option<TrashId>> {
        let topic = match self.practice_topic(id) {
            Ok(topic) => topic,
            Err(Error::NotFound { .. }) => return Ok(None),
            Err(e) => return Err(e),
        };
        let title = if topic.name.trim().is_empty() {
            super::untitled(crate::trash::TrashKind::PracticeTopic)
        } else {
            topic.name.trim().to_string()
        };
        let detail = match items.len() {
            0 => None,
            1 => Some("with 1 card or case".to_string()),
            n => Some(format!("with {n} cards and cases")),
        };
        self.keep_deleted(
            id.to_string(),
            title,
            detail,
            Trashed::PracticeTopic(TrashedPracticeTopic { topic, items: items.to_vec() }),
        )
    }

    pub(in crate::vault) fn keep_practice_item(
        &self,
        id: PracticeItemId,
    ) -> Result<Option<TrashId>> {
        let item = match self.practice_item(id) {
            Ok(item) => item,
            Err(Error::NotFound { .. }) => return Ok(None),
            Err(e) => return Err(e),
        };
        self.keep_deleted(
            id.to_string(),
            item.title(),
            None,
            Trashed::PracticeItem(TrashedPracticeItem { item }),
        )
    }
}

impl TrashPayload for TrashedPracticeTopic {
    fn restore(self, vault: &Vault) -> Result<()> {
        // The topic first, so no item is ever in a topic that is not there.
        vault.save_practice_topic(&self.topic)?;
        for item in &self.items {
            vault.put_practice_item(item)?;
        }
        Ok(())
    }

    fn release(&self, vault: &Vault) -> Result<()> {
        for item in &self.items {
            vault.drop_file_refs(RefOwner::new(RefKind::PracticeItem, item.id));
        }
        Ok(())
    }
}

impl TrashPayload for TrashedPracticeItem {
    fn restore(self, vault: &Vault) -> Result<()> {
        let mut item = self.item;
        // Its topic may have been deleted since. It comes back unsorted rather
        // than in a topic no page lists.
        if let Some(topic) = item.topic_id {
            match vault.practice_topic(topic) {
                Ok(_) => {}
                Err(Error::NotFound { .. }) => item.topic_id = None,
                Err(e) => return Err(e),
            }
        }
        vault.put_practice_item(&item)
    }

    fn release(&self, vault: &Vault) -> Result<()> {
        vault.drop_file_refs(RefOwner::new(RefKind::PracticeItem, self.item.id));
        Ok(())
    }
}
