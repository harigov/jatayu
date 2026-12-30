//! Capture and restore for `crate::trash::practice`'s payloads. See the parent
//! module's contract.

use super::TrashPayload;
use crate::error::{Error, Result};
use crate::files::{RefKind, RefOwner};
use crate::id::{PracticeItemId, PracticeTopicId, TrashId};
use crate::practice::PracticeItem;
use crate::trash::Trashed;
use crate::trash::practice::{TrashedPracticeCards, TrashedPracticeItem, TrashedPracticeTopic};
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

    /// Keep `items`, deleted together, as one entry called `name`.
    pub(in crate::vault) fn keep_practice_items(
        &self,
        name: &str,
        items: &[PracticeItem],
    ) -> Result<Option<TrashId>> {
        let Some(first) = items.first() else { return Ok(None) };
        let detail = match items.len() {
            1 => "1 card".to_string(),
            n => format!("{n} cards"),
        };
        self.keep_deleted(
            first.id.to_string(),
            name.to_string(),
            Some(detail),
            Trashed::PracticeCards(TrashedPracticeCards { items: items.to_vec() }),
        )
    }

    /// A deleted item is gone for good, and what it alone showed with it.
    fn release_practice_item(&self, item: &PracticeItem) {
        self.drop_file_refs(RefOwner::new(RefKind::PracticeItem, item.id));
        self.release_practice_files(&item.files());
    }

    /// `items` with the ones whose topic has gone since in no topic: better
    /// unsorted than in one no page lists.
    fn back_in_their_topics(&self, items: &mut [PracticeItem]) -> Result<()> {
        let topics: Vec<_> = self.practice_topics()?.into_iter().map(|topic| topic.id).collect();
        for item in items {
            item.topic_id = item.topic_id.filter(|topic| topics.contains(topic));
        }
        Ok(())
    }
}

impl TrashPayload for TrashedPracticeTopic {
    fn restore(self, vault: &Vault) -> Result<()> {
        // The topic first, so no item is ever in a topic that is not there.
        vault.save_practice_topic(&self.topic)?;
        vault.put_practice_items(&self.items)
    }

    fn release(&self, vault: &Vault) -> Result<()> {
        self.items.iter().for_each(|item| vault.release_practice_item(item));
        Ok(())
    }
}

impl TrashPayload for TrashedPracticeCards {
    fn restore(mut self, vault: &Vault) -> Result<()> {
        vault.back_in_their_topics(&mut self.items)?;
        vault.put_practice_items(&self.items)
    }

    fn release(&self, vault: &Vault) -> Result<()> {
        self.items.iter().for_each(|item| vault.release_practice_item(item));
        Ok(())
    }
}

impl TrashPayload for TrashedPracticeItem {
    fn restore(mut self, vault: &Vault) -> Result<()> {
        vault.back_in_their_topics(std::slice::from_mut(&mut self.item))?;
        vault.put_practice_item(&self.item)
    }

    fn release(&self, vault: &Vault) -> Result<()> {
        vault.release_practice_item(&self.item);
        Ok(())
    }
}
