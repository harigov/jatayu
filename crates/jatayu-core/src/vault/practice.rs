//! Practice: topics, and what there is to practise in them.
//!
//! An item is written to from three sides at once -- the person answering it,
//! a model preparing or marking it in the background, and another of their
//! devices -- so nothing here takes a whole item back from a caller. A change
//! is a closure, run on the item as it is now, under a lock:
//! [`Vault::update_practice_item`].

use super::Vault;
use super::session::Domain;
use crate::error::{Error, Result};
use crate::files::{FileFilter, FileOrigin, FileQuery, RefKind, RefOwner};
use crate::id::{FileId, PracticeItemId, PracticeTopicId};
use crate::practice::{PracticeItem, PracticeTopic};
use crate::record::RecordKind;
use crate::store::practice::{PracticeQuery, PracticeStore};
use jiff::Timestamp;
use std::collections::HashSet;
use std::sync::PoisonError;

impl Vault {
    /// Does this vault's backend hold Practice at all?
    pub fn supports_practice(&self) -> bool {
        self.with_practice(|_| Ok(())).is_ok()
    }

    pub(super) fn with_practice<T>(
        &self,
        f: impl FnOnce(&dyn PracticeStore) -> Result<T>,
    ) -> Result<T> {
        self.with_domain(Domain::Practice, |s| s.practice().map(f))
    }

    /// Every topic, oldest first.
    pub fn practice_topics(&self) -> Result<Vec<PracticeTopic>> {
        self.with_practice(|p| p.list_practice_topics())
    }

    pub fn practice_topic(&self, id: PracticeTopicId) -> Result<PracticeTopic> {
        self.with_practice(|p| p.get_practice_topic(id))
    }

    pub fn save_practice_topic(&self, topic: &PracticeTopic) -> Result<()> {
        self.writable()?;
        topic.validate()?;
        self.with_practice(|p| p.put_practice_topic(topic))?;
        self.wrote(RecordKind::PracticeTopic, topic.id);
        Ok(())
    }

    /// Change a topic as it is now, and stamp it. For a change that is not
    /// the person editing the whole of it: a line added to its notes.
    pub fn update_practice_topic(
        &self,
        id: PracticeTopicId,
        now: Timestamp,
        change: impl FnOnce(&mut PracticeTopic),
    ) -> Result<PracticeTopic> {
        let _writing = self.edit_locks.practice.lock().unwrap_or_else(PoisonError::into_inner);
        let mut topic = self.practice_topic(id)?;
        change(&mut topic);
        topic.updated_at = now;
        self.save_practice_topic(&topic)?;
        Ok(topic)
    }

    /// Delete a topic and everything in it. Both go to Recently deleted
    /// together, and come back together.
    pub fn delete_practice_topic(&self, id: PracticeTopicId) -> Result<()> {
        self.writable()?;
        let _writing = self.edit_locks.practice.lock().unwrap_or_else(PoisonError::into_inner);
        let items = self.practice_items(&PracticeQuery::topic(id))?;
        let kept = self.keep_practice_topic(id, &items)?;
        self.with_practice(|p| p.delete_practice_topic(id))?;
        for item in &items {
            if kept.is_none() {
                self.drop_file_refs(RefOwner::new(RefKind::PracticeItem, item.id));
            }
            self.wrote(RecordKind::PracticeItem, item.id);
        }
        self.wrote(RecordKind::PracticeTopic, id);
        Ok(())
    }

    /// The items `query` asks for, oldest first, whole: what is hidden from
    /// the person is in them. See [`PracticeItem::for_person`].
    pub fn practice_items(&self, query: &PracticeQuery) -> Result<Vec<PracticeItem>> {
        self.with_practice(|p| p.list_practice_items(query))
    }

    /// One item, whole. See [`Vault::practice_items`].
    pub fn practice_item(&self, id: PracticeItemId) -> Result<PracticeItem> {
        self.with_practice(|p| p.get_practice_item(id))
    }

    /// Add a new item. Its topic, when it names one, has to be there.
    pub fn add_practice_item(&self, item: &PracticeItem) -> Result<()> {
        self.writable()?;
        if let Some(topic) = item.topic_id {
            self.practice_topic(topic)?;
        }
        self.put_practice_item(item)
    }

    /// Change an item as it is now, and stamp it if anything changed. Nothing
    /// is written when `change` fails.
    pub fn update_practice_item<T>(
        &self,
        id: PracticeItemId,
        now: Timestamp,
        change: impl FnOnce(&mut PracticeItem) -> Result<T>,
    ) -> Result<(PracticeItem, T)> {
        self.writable()?;
        let _writing = self.edit_locks.practice.lock().unwrap_or_else(PoisonError::into_inner);
        let mut item = self.practice_item(id)?;
        let before = item.clone();
        let out = change(&mut item)?;
        if item != before {
            item.updated_at = now;
            self.put_practice_item(&item)?;
        }
        Ok((item, out))
    }

    /// Add many new items at once, or none of them: a deck, or a set's cards.
    pub fn add_practice_items(&self, items: &[PracticeItem]) -> Result<()> {
        self.writable()?;
        let topics: HashSet<PracticeTopicId> = items.iter().filter_map(|i| i.topic_id).collect();
        topics.into_iter().try_for_each(|topic| self.practice_topic(topic).map(drop))?;
        self.put_practice_items(items)
    }

    /// Change many items as they are now, in one go, and stamp those that
    /// changed. One that has gone is passed over. Nothing is written when
    /// `change` fails. Answers how many changed.
    pub fn update_practice_items(
        &self,
        ids: &[PracticeItemId],
        now: Timestamp,
        mut change: impl FnMut(&mut PracticeItem) -> Result<()>,
    ) -> Result<usize> {
        self.writable()?;
        let _writing = self.edit_locks.practice.lock().unwrap_or_else(PoisonError::into_inner);
        let mut changed = Vec::new();
        for id in ids {
            let before = match self.practice_item(*id) {
                Ok(item) => item,
                Err(Error::NotFound { .. }) => continue,
                Err(e) => return Err(e),
            };
            let mut item = before.clone();
            change(&mut item)?;
            if item != before {
                item.updated_at = now;
                changed.push(item);
            }
        }
        self.put_practice_items(&changed)?;
        Ok(changed.len())
    }

    /// Delete many cards at once. They go to Recently deleted as one thing,
    /// called `name`. Answers how many there were.
    pub fn delete_practice_items(&self, ids: &[PracticeItemId], name: &str) -> Result<usize> {
        self.writable()?;
        let _writing = self.edit_locks.practice.lock().unwrap_or_else(PoisonError::into_inner);
        let mut items = Vec::with_capacity(ids.len());
        for id in ids {
            match self.practice_item(*id) {
                Ok(item) => items.push(item),
                Err(Error::NotFound { .. }) => {}
                Err(e) => return Err(e),
            }
        }
        if items.is_empty() {
            return Ok(0);
        }
        let kept = self.keep_practice_items(name, &items)?;
        self.with_practice(|p| p.delete_practice_items(ids))?;
        for item in &items {
            if kept.is_none() {
                self.drop_file_refs(RefOwner::new(RefKind::PracticeItem, item.id));
                self.release_practice_files(&item.files());
            }
            self.wrote(RecordKind::PracticeItem, item.id);
        }
        Ok(items.len())
    }

    pub(in crate::vault) fn put_practice_items(&self, items: &[PracticeItem]) -> Result<()> {
        items.iter().try_for_each(PracticeItem::validate)?;
        self.with_practice(|p| p.put_practice_items(items))?;
        for item in items {
            self.track_file_refs(RefOwner::new(RefKind::PracticeItem, item.id), item.files());
            self.wrote(RecordKind::PracticeItem, item.id);
        }
        Ok(())
    }

    /// Files Practice brought in with a deck and sealed, that nothing shows
    /// any more, go to the Files trash. Only its own: a chapter somebody
    /// picked in Files is theirs. Never fails the delete that let go of them.
    pub fn release_practice_files(&self, dropped: &[FileId]) {
        self.release_files_of(FileOrigin::Practice, dropped);
    }

    /// Practice's own files that nothing shows and that were added before
    /// `before`: a deck's pictures, when bringing it in was cut short.
    pub fn stray_practice_files(&self, before: Timestamp) -> Result<Vec<FileId>> {
        let filter = FileFilter {
            origin: Some(FileOrigin::Practice),
            include_hidden: true,
            ..FileFilter::default()
        };
        let page = self.files(&FileQuery { filter, unused: true, ..FileQuery::default() })?;
        Ok(page.files.iter().filter(|f| f.added_at < before).map(|f| f.id).collect())
    }

    pub(in crate::vault) fn put_practice_item(&self, item: &PracticeItem) -> Result<()> {
        item.validate()?;
        self.with_practice(|p| p.put_practice_item(item))?;
        self.track_file_refs(RefOwner::new(RefKind::PracticeItem, item.id), item.files());
        self.wrote(RecordKind::PracticeItem, item.id);
        Ok(())
    }

    /// Delete an item, keeping it in Recently deleted.
    pub fn delete_practice_item(&self, id: PracticeItemId) -> Result<()> {
        self.writable()?;
        let _writing = self.edit_locks.practice.lock().unwrap_or_else(PoisonError::into_inner);
        let kept = self.keep_practice_item(id)?;
        self.forget_practice_item(id, kept.is_none())
    }

    /// Delete an item for good: a chapter that has been read into cards,
    /// which nobody would want back.
    pub fn discard_practice_item(&self, id: PracticeItemId) -> Result<()> {
        self.writable()?;
        let _writing = self.edit_locks.practice.lock().unwrap_or_else(PoisonError::into_inner);
        self.forget_practice_item(id, true)
    }

    fn forget_practice_item(&self, id: PracticeItemId, drop_files: bool) -> Result<()> {
        self.with_practice(|p| p.delete_practice_item(id))?;
        if drop_files {
            self.drop_file_refs(RefOwner::new(RefKind::PracticeItem, id));
        }
        self.wrote(RecordKind::PracticeItem, id);
        Ok(())
    }
}
