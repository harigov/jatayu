//! Body check-ins and health entries.

use super::*;
use crate::error::{Error, Result};
use crate::files::{RefKind, RefOwner};
use crate::health::{BodyCheckin, CheckinPhoto, EntryKind, HealthEntry};
use crate::id::{BodyCheckinId, FileId, HealthEntryId};
use crate::record::RecordKind;
use crate::trash::Trashed;
use crate::trash::health::{TrashedBodyCheckin, TrashedHealthEntry};
use crate::vault::Vault;
use jiff::Timestamp;
use std::collections::HashSet;

impl Vault {
    // ---- body check-ins -------------------------------------------------

    /// Check-ins with `from <= at < to` when bounded, oldest first.
    pub fn list_body_checkins(
        &self,
        from: Option<Timestamp>,
        to: Option<Timestamp>,
    ) -> Result<Vec<BodyCheckin>> {
        self.with_health(|h| h.body_checkins(from, to))
    }

    /// Insert or update a check-in. Sizes are clamped and non-finite numbers
    /// dropped; photos are checked to be Health's own files and the ones the
    /// save dropped are released.
    pub fn save_body_checkin(&self, checkin: &BodyCheckin) -> Result<BodyCheckin> {
        self.writable()?;
        let mut checkin = checkin.clone();
        clean_body_checkin(&mut checkin)?;
        let carried: HashSet<FileId> = self.with_health(|h| {
            Ok(existing(h.get_body_checkin(checkin.id))?
                .map(|stored| stored.photos.into_iter().map(|p| p.file).collect())
                .unwrap_or_default())
        })?;
        let new: Vec<FileId> =
            checkin.photos.iter().map(|p| p.file).filter(|f| !carried.contains(f)).collect();
        if !new.is_empty() {
            self.health_files(&new)?;
        }
        let (saved, before) = self.write_in(&self.gates.health, |u| {
            let health = health_of(u.store.as_ref())?;
            let now = Timestamp::now();
            let stored = existing(health.get_body_checkin(checkin.id))?;
            let before: Vec<FileId> =
                stored.iter().flat_map(|s| s.photos.iter().map(|p| p.file)).collect();
            checkin.created_at = stored.as_ref().map_or(now, |s| s.created_at);
            checkin.updated_at = now;
            // A save that does not say where the body fat came from keeps the
            // stored answer while the number is the same.
            if checkin.body_fat_from.is_none()
                && let Some(s) = &stored
                && s.body_fat_pct == checkin.body_fat_pct
            {
                checkin.body_fat_from = s.body_fat_from.clone();
            }
            health.put_body_checkin(&checkin)?;
            Ok((checkin.clone(), before))
        })?;
        let files: Vec<FileId> = saved.photos.iter().map(|p| p.file).collect();
        self.track_file_refs(RefOwner::new(RefKind::BodyCheckin, saved.id), files.iter().copied());
        let dropped: Vec<FileId> = before.into_iter().filter(|f| !files.contains(f)).collect();
        self.release_health_files(&dropped);
        self.wrote(RecordKind::BodyCheckin, saved.id);
        Ok(saved)
    }

    /// Delete a check-in, keeping it in Recently deleted first. Its photos
    /// stay held until the entry goes for good, as a meal's photograph does.
    pub fn delete_body_checkin(&self, id: BodyCheckinId) -> Result<()> {
        self.writable()?;
        let mut kept = false;
        if let Some(checkin) = self.with_health(|h| existing(h.get_body_checkin(id)))? {
            let title = if checkin.summary.trim().is_empty() {
                "Body check-in".to_string()
            } else {
                checkin.summary.lines().next().unwrap_or(&checkin.summary).trim().to_string()
            };
            kept = self
                .keep_deleted(
                    id.to_string(),
                    title,
                    Some(checkin.at.to_string()),
                    Trashed::BodyCheckin(TrashedBodyCheckin { checkin }),
                )?
                .is_some();
        }
        let photos = self.write_in(&self.gates.health, |u| {
            let h = health_of(u.store.as_ref())?;
            let photos = existing(h.get_body_checkin(id))?.map(|c| c.photos).unwrap_or_default();
            h.delete_body_checkin(id)?;
            Ok(photos)
        })?;
        if !kept {
            self.release_body_checkin_photos(id, &photos);
        }
        self.wrote(RecordKind::BodyCheckin, id);
        Ok(())
    }

    /// Let go of a deleted check-in's photos: its references go, and each
    /// file with them unless something else holds it. Called straight away
    /// for a delete that kept nothing, and when its Recently deleted entry goes.
    pub(in crate::vault) fn release_body_checkin_photos(
        &self,
        id: BodyCheckinId,
        photos: &[CheckinPhoto],
    ) {
        self.drop_file_refs(RefOwner::new(RefKind::BodyCheckin, id));
        let files: Vec<FileId> = photos.iter().map(|p| p.file).collect();
        self.release_health_files(&files);
    }

    /// Put a deleted check-in back, holding its photos again.
    pub(in crate::vault) fn restore_body_checkin(&self, kept: TrashedBodyCheckin) -> Result<()> {
        self.writable()?;
        self.write_in(&self.gates.health, |u| {
            health_of(u.store.as_ref())?.put_body_checkin(&kept.checkin)
        })?;
        // The photos were held while the check-in could come back.
        let files: Vec<FileId> = kept.checkin.photos.iter().map(|p| p.file).collect();
        self.track_file_refs(RefOwner::new(RefKind::BodyCheckin, kept.checkin.id), files);
        self.wrote(RecordKind::BodyCheckin, kept.checkin.id);
        Ok(())
    }

    // ---- mind entries ---------------------------------------------------

    /// Every mind entry (mood, check-in, pain, injury) with `from <= at < to`,
    /// oldest first.
    pub fn list_health_entries(&self, from: Timestamp, to: Timestamp) -> Result<Vec<HealthEntry>> {
        self.with_health(|h| h.health_entries(from, to))
    }

    /// Insert or update a mind entry. A check-in's score and safety flag are
    /// recomputed from its answers, never trusted as sent.
    pub fn save_health_entry(&self, entry: &HealthEntry) -> Result<HealthEntry> {
        self.writable()?;
        let mut entry = entry.clone();
        clean_entry(&mut entry)?;
        let saved = self.write_in(&self.gates.health, |u| {
            let health = health_of(u.store.as_ref())?;
            let now = Timestamp::now();
            let stored = existing(health.get_health_entry(entry.id))?;
            entry.created_at = stored.as_ref().map_or(now, |s| s.created_at);
            entry.updated_at = now;
            health.put_health_entry(&entry)?;
            Ok(entry.clone())
        })?;
        self.wrote(RecordKind::HealthEntry, saved.id);
        Ok(saved)
    }

    /// Delete a mind entry, keeping it in Recently deleted first.
    pub fn delete_health_entry(&self, id: HealthEntryId) -> Result<()> {
        self.writable()?;
        if let Some(entry) = self.with_health(|h| existing(h.get_health_entry(id)))? {
            let title = entry_title(&entry);
            self.keep_deleted(
                id.to_string(),
                title,
                Some(entry.at.to_string()),
                Trashed::HealthEntry(TrashedHealthEntry { entry }),
            )?;
        }
        self.write_in(&self.gates.health, |u| {
            health_of(u.store.as_ref())?.delete_health_entry(id)
        })?;
        self.wrote(RecordKind::HealthEntry, id);
        Ok(())
    }

    /// Put a deleted mind entry back, as it was, under its own id.
    pub(in crate::vault) fn restore_health_entry(&self, kept: TrashedHealthEntry) -> Result<()> {
        self.writable()?;
        self.write_in(&self.gates.health, |u| {
            health_of(u.store.as_ref())?.put_health_entry(&kept.entry)
        })?;
        self.wrote(RecordKind::HealthEntry, kept.entry.id);
        Ok(())
    }
}

/// Check a mind entry's fields and recompute what is derived (a check-in's
/// score and safety flag).
fn clean_entry(entry: &mut HealthEntry) -> Result<()> {
    entry.note = person_text("a note", &entry.note, MAX_NOTES)?;
    if entry.offset_min.unsigned_abs() > MAX_OFFSET_MIN {
        return Err(Error::Invalid("a time zone is at most 18 hours from UTC".into()));
    }
    match &mut entry.kind {
        EntryKind::Mood { valence, feelings, about, .. } => {
            if !(-3..=3).contains(valence) {
                return Err(Error::Invalid(
                    "a mood runs from -3 (very unpleasant) to 3 (very pleasant)".into(),
                ));
            }
            *feelings = clean_words("a feeling", feelings)?;
            *about = clean_words("what is affecting you", about)?;
        }
        EntryKind::Checkin { instrument, answers, score, needs_support } => {
            let want = instrument.answer_count();
            if answers.len() != want {
                return Err(Error::Invalid(format!(
                    "a {} check-in needs {want} answers",
                    instrument.label()
                )));
            }
            if answers.iter().any(|a| *a > 3) {
                return Err(Error::Invalid("each check-in answer is 0 to 3".into()));
            }
            *score = instrument.score(answers);
            *needs_support = instrument.needs_support(answers);
        }
        EntryKind::Pain { intensity, quality, .. } => {
            if *intensity > 10 {
                return Err(Error::Invalid("pain intensity runs from 0 to 10".into()));
            }
            *quality = person_text("a pain’s quality", quality, MAX_NAME)?;
        }
        EntryKind::Injury { name, since, healed, .. } => {
            *name = name_text("an injury’s name", name)?;
            if let Some(healed) = healed
                && healed < since
            {
                return Err(Error::Invalid("an injury can’t heal before it began".into()));
            }
        }
    }
    entry.recompute();
    Ok(())
}

fn clean_words(what: &str, words: &[String]) -> Result<Vec<String>> {
    let mut out = Vec::new();
    for word in words {
        let word = person_text(what, word, MAX_SHORT)?.to_lowercase();
        if !word.is_empty() && !out.contains(&word) {
            out.push(word);
        }
    }
    if out.len() > MAX_TAGS * 2 {
        return Err(Error::Invalid(format!("at most {} can be chosen", MAX_TAGS * 2)));
    }
    Ok(out)
}

fn entry_title(entry: &HealthEntry) -> String {
    if !entry.note.trim().is_empty() {
        return entry.note.lines().next().unwrap_or(&entry.note).trim().to_string();
    }
    match &entry.kind {
        EntryKind::Mood { .. } => "Mood".into(),
        EntryKind::Checkin { instrument, .. } => instrument.label().into(),
        EntryKind::Pain { region, .. } => format!("Pain · {}", region.label()),
        EntryKind::Injury { name, .. } => name.clone(),
    }
}

fn clean_body_checkin(checkin: &mut BodyCheckin) -> Result<()> {
    checkin.summary = person_text("a check-in’s summary", &checkin.summary, MAX_NOTES)?;
    checkin.note = person_text("a note", &checkin.note, MAX_NOTES)?;
    if checkin.offset_min.unsigned_abs() > MAX_OFFSET_MIN {
        return Err(Error::Invalid("a time zone is at most 18 hours from UTC".into()));
    }
    checkin.validate()?;
    Ok(())
}
