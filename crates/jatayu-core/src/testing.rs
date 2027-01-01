//! The in-memory [`JournalStore`] every test in this crate runs against.
//!
//! It exists so that testing the vault -- lock and unlock, the search index,
//! the header's recovery from a bad shutdown -- never needs a real storage
//! crate on the other end. That is what keeps this crate's own tests free of
//! a dependency on `jatayu-store-sql` or `jatayu-store-sqlite`, and it is
//! offered to downstream crates behind the `testing` feature for the same
//! reason: a service or transfer test that wants a vault, but is not itself
//! testing a storage engine, should not have to bring one in to get one.
//!
//! [`registry`] is the way in: it hands back a [`BackendRegistry`] with this
//! backend registered under the id `"memory"`, ready to pass to
//! [`Vault::create`](crate::vault::Vault::create).

use crate::crypto::Cipher;
use crate::error::{Error, Result};
use crate::id::{BlobId, EntryId, JournalId};
use crate::model::{Entry, EntrySummary, Journal};
use crate::store::{
    BackendCapabilities, BackendRegistry, EntryQuery, IntegrityJob, JournalStore, StoreContext,
    StoreFactory, StoreStats,
};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

// A minimal in-memory backend, so the vault can be tested without
// depending on a concrete storage crate.
#[derive(Default)]
pub struct MemStore {
    cipher: Option<Arc<dyn Cipher>>,
    journals: Mutex<BTreeMap<JournalId, Vec<u8>>>,
    entries: Mutex<BTreeMap<EntryId, Vec<u8>>>,
    /// Sealed bytes and when they were stored. The timestamp exists
    /// for the same reason the file stores keep an mtime: GC has to be
    /// able to tell a settled orphan from a blob written a moment ago.
    blobs: Mutex<BTreeMap<BlobId, (Vec<u8>, std::time::Instant)>>,
    /// The arranged pages of cards, or `None` before one was saved.
    boards: Mutex<Option<crate::board::Boards>>,
    place_names: Mutex<Option<crate::going::named::PlaceNames>>,
    custom_cards: Mutex<BTreeMap<crate::id::CustomCardId, crate::board::custom::CustomCard>>,
    sittings: Mutex<BTreeMap<crate::id::SittingId, crate::sitting::Sitting>>,
    saved_sessions: Mutex<BTreeMap<crate::id::SavedSessionId, crate::sitting::SavedSession>>,
    video_book: Mutex<crate::websearch::video_book::VideoBook>,
    learned: Mutex<BTreeMap<crate::learning::Learnable, crate::learning::Learned>>,
    learning_cases: Mutex<BTreeMap<crate::id::LearningCaseId, crate::learning::LearningCase>>,
    activity: Mutex<BTreeMap<crate::id::ActivityId, crate::activity::Activity>>,
    activity_book: Mutex<crate::activity::ActivityBook>,
}

impl MemStore {
    fn cipher(&self) -> &dyn Cipher {
        self.cipher.as_deref().unwrap()
    }
}

impl JournalStore for MemStore {
    fn backend(&self) -> &'static str {
        "memory"
    }
    fn backend_capabilities(&self) -> BackendCapabilities {
        BackendCapabilities { blobs: true, ..BackendCapabilities::default() }
    }
    fn list_journals(&self) -> Result<Vec<Journal>> {
        self.journals
            .lock()
            .unwrap()
            .iter()
            .map(|(id, v)| {
                let plain = self.cipher().open(&crate::store::journal_aad(*id), v)?;
                Ok(serde_json::from_slice(&plain)?)
            })
            .collect()
    }
    fn get_journal(&self, id: JournalId) -> Result<Journal> {
        let g = self.journals.lock().unwrap();
        let v = g.get(&id).ok_or_else(|| Error::not_found("journal", id))?;
        let plain = self.cipher().open(&crate::store::journal_aad(id), v)?;
        Ok(serde_json::from_slice(&plain)?)
    }
    fn put_journal(&self, j: &Journal) -> Result<()> {
        let sealed =
            self.cipher().seal(&crate::store::journal_aad(j.id), &serde_json::to_vec(j)?)?;
        self.journals.lock().unwrap().insert(j.id, sealed);
        Ok(())
    }
    fn delete_journal(&self, id: JournalId) -> Result<()> {
        self.journals.lock().unwrap().remove(&id);
        let doomed: Vec<EntryId> =
            self.all_entries()?.into_iter().filter(|e| e.journal_id == id).map(|e| e.id).collect();
        let mut g = self.entries.lock().unwrap();
        for d in doomed {
            g.remove(&d);
        }
        Ok(())
    }
    fn list_entries(&self, q: &EntryQuery) -> Result<Vec<EntrySummary>> {
        Ok(q.apply(self.all_entries()?.iter().map(Entry::summarize).collect()))
    }
    fn get_entry(&self, id: EntryId) -> Result<Entry> {
        let g = self.entries.lock().unwrap();
        let v = g.get(&id).ok_or_else(|| Error::not_found("entry", id))?;
        let plain = self.cipher().open(&crate::store::entry_aad(id), v)?;
        Ok(serde_json::from_slice(&plain)?)
    }
    fn put_entry(&self, e: &Entry) -> Result<()> {
        let sealed = self.cipher().seal(&crate::store::entry_aad(e.id), &serde_json::to_vec(e)?)?;
        self.entries.lock().unwrap().insert(e.id, sealed);
        Ok(())
    }
    fn delete_entry(&self, id: EntryId) -> Result<()> {
        self.entries.lock().unwrap().remove(&id);
        Ok(())
    }
    fn all_entries(&self) -> Result<Vec<Entry>> {
        self.entries
            .lock()
            .unwrap()
            .iter()
            .map(|(id, v)| {
                let plain = self.cipher().open(&crate::store::entry_aad(*id), v)?;
                Ok(serde_json::from_slice(&plain)?)
            })
            .collect()
    }
    fn put_blob(&self, bytes: &[u8]) -> Result<BlobId> {
        let id = BlobId::of(bytes);
        let sealed = self.cipher().seal(&crate::store::blob_aad(id), bytes)?;
        self.blobs.lock().unwrap().insert(id, (sealed, std::time::Instant::now()));
        Ok(id)
    }
    fn get_blob(&self, id: BlobId) -> Result<Vec<u8>> {
        let g = self.blobs.lock().unwrap();
        let (v, _) = g.get(&id).ok_or_else(|| Error::not_found("blob", id))?;
        self.cipher().open(&crate::store::blob_aad(id), v)
    }
    fn has_blob(&self, id: BlobId) -> Result<bool> {
        Ok(self.blobs.lock().unwrap().contains_key(&id))
    }
    fn blob_age(&self, id: BlobId) -> Result<Option<std::time::Duration>> {
        Ok(self.blobs.lock().unwrap().get(&id).map(|(_, at)| at.elapsed()))
    }
    fn delete_blob(&self, id: BlobId) -> Result<()> {
        self.blobs.lock().unwrap().remove(&id);
        Ok(())
    }
    fn list_blobs(&self) -> Result<Vec<BlobId>> {
        Ok(self.blobs.lock().unwrap().keys().copied().collect())
    }
    fn boards(&self) -> Result<Option<crate::board::Boards>> {
        Ok(self.boards.lock().unwrap().clone())
    }
    fn put_boards(&self, boards: &crate::board::Boards) -> Result<()> {
        *self.boards.lock().unwrap() = Some(boards.clone());
        Ok(())
    }
    fn place_names(&self) -> Result<Option<crate::going::named::PlaceNames>> {
        Ok(self.place_names.lock().unwrap().clone())
    }
    fn put_place_names(&self, names: &crate::going::named::PlaceNames) -> Result<()> {
        *self.place_names.lock().unwrap() = Some(names.clone());
        Ok(())
    }
    // Ids are minted in time order, so this is oldest first.
    fn custom_cards(&self) -> Result<Vec<crate::board::custom::CustomCard>> {
        Ok(self.custom_cards.lock().unwrap().values().cloned().collect())
    }
    fn put_custom_card(&self, card: &crate::board::custom::CustomCard) -> Result<()> {
        self.custom_cards.lock().unwrap().insert(card.id, card.clone());
        Ok(())
    }
    fn delete_custom_card(&self, id: crate::id::CustomCardId) -> Result<()> {
        match self.custom_cards.lock().unwrap().remove(&id) {
            Some(_) => Ok(()),
            None => Err(Error::not_found("custom card", id)),
        }
    }
    fn sittings(&self, open: bool) -> Result<Vec<crate::sitting::Sitting>> {
        let mut all: Vec<_> = self.sittings.lock().unwrap().values().cloned().collect();
        all.retain(|s| !open || s.is_open());
        all.sort_by_key(|s| std::cmp::Reverse((s.started_at, s.id)));
        Ok(all)
    }
    fn sitting(&self, id: crate::id::SittingId) -> Result<crate::sitting::Sitting> {
        let found = self.sittings.lock().unwrap().get(&id).cloned();
        found.ok_or_else(|| Error::not_found("session", id))
    }
    fn put_sitting(&self, sitting: &crate::sitting::Sitting) -> Result<()> {
        self.sittings.lock().unwrap().insert(sitting.id, sitting.clone());
        Ok(())
    }
    fn delete_sitting(&self, id: crate::id::SittingId) -> Result<()> {
        self.sittings.lock().unwrap().remove(&id);
        Ok(())
    }
    fn saved_sessions(&self) -> Result<Vec<crate::sitting::SavedSession>> {
        Ok(self.saved_sessions.lock().unwrap().values().cloned().collect())
    }
    fn put_saved_session(&self, saved: &crate::sitting::SavedSession) -> Result<()> {
        self.saved_sessions.lock().unwrap().insert(saved.id, saved.clone());
        Ok(())
    }
    fn delete_saved_session(&self, id: crate::id::SavedSessionId) -> Result<()> {
        match self.saved_sessions.lock().unwrap().remove(&id) {
            Some(_) => Ok(()),
            None => Err(Error::not_found("saved session", id)),
        }
    }
    fn learned(
        &self,
        prompt: crate::learning::Learnable,
    ) -> Result<Option<crate::learning::Learned>> {
        Ok(self.learned.lock().unwrap().get(&prompt).cloned())
    }
    fn put_learned(&self, learned: &crate::learning::Learned) -> Result<()> {
        self.learned.lock().unwrap().insert(learned.prompt, learned.clone());
        Ok(())
    }
    fn learning_cases(
        &self,
        prompt: crate::learning::Learnable,
        since: Option<jiff::Timestamp>,
    ) -> Result<Vec<crate::learning::LearningCase>> {
        let mut all: Vec<_> = self
            .learning_cases
            .lock()
            .unwrap()
            .values()
            .filter(|c| c.prompt == prompt && since.is_none_or(|since| c.at >= since))
            .cloned()
            .collect();
        all.sort_by_key(|c| (c.at, c.id.to_string()));
        Ok(all)
    }
    fn put_learning_case(&self, case: &crate::learning::LearningCase) -> Result<()> {
        self.learning_cases.lock().unwrap().insert(case.id, case.clone());
        Ok(())
    }
    fn delete_learning_case(&self, id: crate::id::LearningCaseId) -> Result<()> {
        self.learning_cases.lock().unwrap().remove(&id);
        Ok(())
    }
    fn purge_learning_cases(&self, before: jiff::Timestamp) -> Result<u64> {
        let mut cases = self.learning_cases.lock().unwrap();
        let had = cases.len();
        cases.retain(|_, c| c.at >= before);
        Ok((had - cases.len()) as u64)
    }
    fn activities(
        &self,
        kinds: &[crate::activity::ActivityKind],
        failed: bool,
        after: Option<crate::activity::ActivityCursor>,
        limit: u32,
    ) -> Result<Vec<crate::activity::Activity>> {
        let mut all: Vec<_> = self
            .activity
            .lock()
            .unwrap()
            .values()
            .filter(|a| kinds.is_empty() || kinds.contains(&a.kind))
            .filter(|a| !failed || a.failed())
            .filter(|a| after.is_none_or(|c| (a.at, a.id.to_string()) < (c.at, c.id.to_string())))
            .cloned()
            .collect();
        all.sort_by_key(|a| std::cmp::Reverse((a.at, a.id.to_string())));
        all.truncate(limit as usize);
        Ok(all)
    }
    fn activity(&self, id: crate::id::ActivityId) -> Result<Option<crate::activity::Activity>> {
        Ok(self.activity.lock().unwrap().get(&id).cloned())
    }
    fn put_activity(&self, row: &crate::activity::Activity) -> Result<()> {
        self.activity.lock().unwrap().insert(row.id, row.clone());
        Ok(())
    }
    fn purge_activity(
        &self,
        before: Option<jiff::Timestamp>,
        spare: Option<crate::activity::ActivityKind>,
    ) -> Result<u64> {
        let mut rows = self.activity.lock().unwrap();
        let had = rows.len();
        rows.retain(|_, a| before.is_some_and(|b| a.at >= b) || spare == Some(a.kind));
        Ok((had - rows.len()) as u64)
    }
    fn activity_book(&self) -> Result<crate::activity::ActivityBook> {
        Ok(self.activity_book.lock().unwrap().clone())
    }
    fn put_activity_book(&self, book: &crate::activity::ActivityBook) -> Result<()> {
        *self.activity_book.lock().unwrap() = book.clone();
        Ok(())
    }
    fn video_book(&self) -> Result<crate::websearch::video_book::VideoBook> {
        Ok(self.video_book.lock().unwrap().clone())
    }
    fn put_video_book(&self, book: &crate::websearch::video_book::VideoBook) -> Result<()> {
        *self.video_book.lock().unwrap() = book.clone();
        Ok(())
    }
    fn stats(&self) -> Result<StoreStats> {
        // Take each lock into its own binding: temporaries inside a
        // struct expression live to the end of the statement, so locking
        // `blobs` twice inline would deadlock on the second acquire.
        let journals = self.journals.lock().unwrap().len() as u64;
        let entries = self.entries.lock().unwrap().len() as u64;
        let blobs = self.blobs.lock().unwrap();
        Ok(StoreStats {
            journals,
            entries,
            blobs: blobs.len() as u64,
            blob_bytes: blobs.values().map(|(v, _)| v.len() as u64).sum(),
            assistant_entries: 0,
        })
    }
}

// Backing maps persist across open/close so that "reopen the vault"
// tests exercise real decryption rather than a fresh empty store.
#[derive(Default)]
pub struct MemFactory {
    stores: Mutex<BTreeMap<PathBuf, Arc<MemStore>>>,
    /// Set by [`registry_with_integrity_probe`]; otherwise these stores have
    /// no integrity check, as a store with nothing on disk should not.
    probe: Option<Arc<IntegrityProbe>>,
}

/// What a test can see of the integrity checks a vault starts.
///
/// Each check it hands out never finishes by itself: it runs until it is
/// cancelled. So a vault that waited for one would hang, and one that never
/// stopped one would leave [`IntegrityProbe::stopped`] behind
/// [`IntegrityProbe::started`].
#[derive(Default)]
pub struct IntegrityProbe {
    started: AtomicUsize,
    stopped: AtomicUsize,
}

impl IntegrityProbe {
    /// Checks the stores were asked for.
    pub fn started(&self) -> usize {
        self.started.load(Ordering::SeqCst)
    }

    /// Checks that ended because they were cancelled.
    pub fn stopped(&self) -> usize {
        self.stopped.load(Ordering::SeqCst)
    }

    fn job(self: &Arc<Self>, cancel: Arc<AtomicBool>) -> IntegrityJob {
        self.started.fetch_add(1, Ordering::SeqCst);
        let probe = self.clone();
        Box::new(move || {
            // Bounded, so a vault that never cancels fails its test rather
            // than hanging the suite.
            let give_up = Instant::now() + Duration::from_secs(30);
            while !cancel.load(Ordering::SeqCst) {
                if Instant::now() > give_up {
                    return Err(Error::Invalid("nobody stopped this integrity check".into()));
                }
                std::thread::sleep(Duration::from_millis(1));
            }
            probe.stopped.fetch_add(1, Ordering::SeqCst);
            Ok(Vec::new())
        })
    }
}

pub struct Handle(Arc<MemStore>, Option<Arc<IntegrityProbe>>);

impl JournalStore for Handle {
    fn backend(&self) -> &'static str {
        self.0.backend()
    }
    fn backend_capabilities(&self) -> BackendCapabilities {
        self.0.backend_capabilities()
    }
    fn list_journals(&self) -> Result<Vec<Journal>> {
        self.0.list_journals()
    }
    fn get_journal(&self, id: JournalId) -> Result<Journal> {
        self.0.get_journal(id)
    }
    fn put_journal(&self, j: &Journal) -> Result<()> {
        self.0.put_journal(j)
    }
    fn delete_journal(&self, id: JournalId) -> Result<()> {
        self.0.delete_journal(id)
    }
    fn list_entries(&self, q: &EntryQuery) -> Result<Vec<EntrySummary>> {
        self.0.list_entries(q)
    }
    fn get_entry(&self, id: EntryId) -> Result<Entry> {
        self.0.get_entry(id)
    }
    fn put_entry(&self, e: &Entry) -> Result<()> {
        self.0.put_entry(e)
    }
    fn delete_entry(&self, id: EntryId) -> Result<()> {
        self.0.delete_entry(id)
    }
    fn all_entries(&self) -> Result<Vec<Entry>> {
        self.0.all_entries()
    }
    fn put_blob(&self, b: &[u8]) -> Result<BlobId> {
        self.0.put_blob(b)
    }
    fn get_blob(&self, id: BlobId) -> Result<Vec<u8>> {
        self.0.get_blob(id)
    }
    fn has_blob(&self, id: BlobId) -> Result<bool> {
        self.0.has_blob(id)
    }
    fn blob_age(&self, id: BlobId) -> Result<Option<std::time::Duration>> {
        self.0.blob_age(id)
    }
    fn delete_blob(&self, id: BlobId) -> Result<()> {
        self.0.delete_blob(id)
    }
    fn list_blobs(&self) -> Result<Vec<BlobId>> {
        self.0.list_blobs()
    }
    fn boards(&self) -> Result<Option<crate::board::Boards>> {
        self.0.boards()
    }
    fn put_boards(&self, boards: &crate::board::Boards) -> Result<()> {
        self.0.put_boards(boards)
    }
    fn place_names(&self) -> Result<Option<crate::going::named::PlaceNames>> {
        self.0.place_names()
    }
    fn put_place_names(&self, names: &crate::going::named::PlaceNames) -> Result<()> {
        self.0.put_place_names(names)
    }
    fn custom_cards(&self) -> Result<Vec<crate::board::custom::CustomCard>> {
        self.0.custom_cards()
    }
    fn put_custom_card(&self, card: &crate::board::custom::CustomCard) -> Result<()> {
        self.0.put_custom_card(card)
    }
    fn delete_custom_card(&self, id: crate::id::CustomCardId) -> Result<()> {
        self.0.delete_custom_card(id)
    }
    fn sittings(&self, open: bool) -> Result<Vec<crate::sitting::Sitting>> {
        self.0.sittings(open)
    }
    fn sitting(&self, id: crate::id::SittingId) -> Result<crate::sitting::Sitting> {
        self.0.sitting(id)
    }
    fn put_sitting(&self, sitting: &crate::sitting::Sitting) -> Result<()> {
        self.0.put_sitting(sitting)
    }
    fn delete_sitting(&self, id: crate::id::SittingId) -> Result<()> {
        self.0.delete_sitting(id)
    }
    fn saved_sessions(&self) -> Result<Vec<crate::sitting::SavedSession>> {
        self.0.saved_sessions()
    }
    fn put_saved_session(&self, saved: &crate::sitting::SavedSession) -> Result<()> {
        self.0.put_saved_session(saved)
    }
    fn delete_saved_session(&self, id: crate::id::SavedSessionId) -> Result<()> {
        self.0.delete_saved_session(id)
    }
    fn learned(
        &self,
        prompt: crate::learning::Learnable,
    ) -> Result<Option<crate::learning::Learned>> {
        self.0.learned(prompt)
    }
    fn put_learned(&self, learned: &crate::learning::Learned) -> Result<()> {
        self.0.put_learned(learned)
    }
    fn learning_cases(
        &self,
        prompt: crate::learning::Learnable,
        since: Option<jiff::Timestamp>,
    ) -> Result<Vec<crate::learning::LearningCase>> {
        self.0.learning_cases(prompt, since)
    }
    fn put_learning_case(&self, case: &crate::learning::LearningCase) -> Result<()> {
        self.0.put_learning_case(case)
    }
    fn delete_learning_case(&self, id: crate::id::LearningCaseId) -> Result<()> {
        self.0.delete_learning_case(id)
    }
    fn purge_learning_cases(&self, before: jiff::Timestamp) -> Result<u64> {
        self.0.purge_learning_cases(before)
    }
    fn activities(
        &self,
        kinds: &[crate::activity::ActivityKind],
        failed: bool,
        after: Option<crate::activity::ActivityCursor>,
        limit: u32,
    ) -> Result<Vec<crate::activity::Activity>> {
        self.0.activities(kinds, failed, after, limit)
    }
    fn activity(&self, id: crate::id::ActivityId) -> Result<Option<crate::activity::Activity>> {
        self.0.activity(id)
    }
    fn put_activity(&self, row: &crate::activity::Activity) -> Result<()> {
        self.0.put_activity(row)
    }
    fn purge_activity(
        &self,
        before: Option<jiff::Timestamp>,
        spare: Option<crate::activity::ActivityKind>,
    ) -> Result<u64> {
        self.0.purge_activity(before, spare)
    }
    fn activity_book(&self) -> Result<crate::activity::ActivityBook> {
        self.0.activity_book()
    }
    fn put_activity_book(&self, book: &crate::activity::ActivityBook) -> Result<()> {
        self.0.put_activity_book(book)
    }
    fn video_book(&self) -> Result<crate::websearch::video_book::VideoBook> {
        self.0.video_book()
    }
    fn put_video_book(&self, book: &crate::websearch::video_book::VideoBook) -> Result<()> {
        self.0.put_video_book(book)
    }
    fn stats(&self) -> Result<StoreStats> {
        self.0.stats()
    }
    fn background_integrity_check(&self, cancel: Arc<AtomicBool>) -> Result<Option<IntegrityJob>> {
        Ok(self.1.as_ref().map(|probe| probe.job(cancel)))
    }
}

impl StoreFactory for Arc<MemFactory> {
    fn id(&self) -> &'static str {
        "memory"
    }
    fn name(&self) -> &'static str {
        "Memory"
    }
    fn describe(&self) -> &'static str {
        "in-memory (tests only)"
    }
    fn open(&self, ctx: StoreContext) -> Result<Box<dyn JournalStore>> {
        let mut g = self.stores.lock().unwrap();
        let store = g
            .entry(ctx.root.clone())
            .or_insert_with(|| Arc::new(MemStore { cipher: None, ..Default::default() }));
        // Rebind the cipher for this session.
        let rebound = Arc::new(MemStore {
            cipher: Some(ctx.cipher.clone()),
            journals: Mutex::new(store.journals.lock().unwrap().clone()),
            entries: Mutex::new(store.entries.lock().unwrap().clone()),
            blobs: Mutex::new(store.blobs.lock().unwrap().clone()),
            boards: Mutex::new(store.boards.lock().unwrap().clone()),
            place_names: Mutex::new(store.place_names.lock().unwrap().clone()),
            custom_cards: Mutex::new(store.custom_cards.lock().unwrap().clone()),
            sittings: Mutex::new(store.sittings.lock().unwrap().clone()),
            saved_sessions: Mutex::new(store.saved_sessions.lock().unwrap().clone()),
            video_book: Mutex::new(store.video_book.lock().unwrap().clone()),
            learned: Mutex::new(store.learned.lock().unwrap().clone()),
            learning_cases: Mutex::new(store.learning_cases.lock().unwrap().clone()),
            activity: Mutex::new(store.activity.lock().unwrap().clone()),
            activity_book: Mutex::new(store.activity_book.lock().unwrap().clone()),
        });
        g.insert(ctx.root, rebound.clone());
        Ok(Box::new(Handle(rebound, self.probe.clone())))
    }
}

pub fn registry() -> Arc<BackendRegistry> {
    let mut reg = BackendRegistry::new();
    reg.register(Arc::new(MemFactory::default()));
    Arc::new(reg)
}

/// [`registry`], with stores whose integrity checks `probe` can watch.
pub fn registry_with_integrity_probe() -> (Arc<BackendRegistry>, Arc<IntegrityProbe>) {
    let probe = Arc::new(IntegrityProbe::default());
    let mut reg = BackendRegistry::new();
    reg.register(Arc::new(MemFactory { probe: Some(probe.clone()), ..MemFactory::default() }));
    (Arc::new(reg), probe)
}
