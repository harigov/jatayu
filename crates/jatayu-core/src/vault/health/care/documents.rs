//! Clinical documents, and filing the ones a source sends.

use super::*;
use crate::error::{Error, Result};
use crate::files::{RefKind, RefOwner};
use crate::health::{
    DocFile, DocKind, DocSource, ExtractionState, HEALTH_KEY_LABEL, HealthDocument, LabOrigin,
    LabResult, RawDocument,
};
use crate::id::{FileId, HealthDocumentId, LabResultId};
use crate::record::RecordKind;
use crate::store::JournalStore;
use crate::vault::Vault;
use jiff::Timestamp;
use jiff::civil::Date;
use std::collections::HashSet;

/// File a connector's documents inside an ingest's write: what the connector
/// sent sealed into the blob store as the document's [`DocSource`] -- the
/// record's own data, not a file for the files catalog -- and the document
/// saved with its FHIR summary and its labs waiting in `pending_labs`. One
/// already held (same `external_id`) is skipped. Answers how many were
/// added.
pub(crate) fn file_documents(store: &dyn JournalStore, documents: Vec<RawDocument>) -> Result<u64> {
    if documents.is_empty() {
        return Ok(0);
    }
    let health = health_of(store)?;
    let mut held: HashSet<String> = health
        .list_documents()?
        .into_iter()
        .map(|d| d.external_id)
        .filter(|e| !e.is_empty())
        .collect();
    let now = Timestamp::now();
    let mut added = 0u64;
    for raw in documents {
        let external_id = outside_text(&raw.external_id, MAX_EXTERNAL_ID);
        // The set takes this batch's own ids too, so one a connector lists
        // twice lands once.
        if !external_id.is_empty() && !held.insert(external_id.clone()) {
            continue;
        }
        let id = HealthDocumentId::new();
        let source = if raw.bytes.is_empty() {
            None
        } else {
            let blob = store.put_blob(&raw.bytes)?;
            let mut name = outside_text(&raw.file_name, MAX_FILE_NAME);
            if name.is_empty() {
                name = "record".into();
            }
            Some(DocSource {
                blob,
                name,
                mime: outside_text(&raw.mime, MAX_MIME),
                size: raw.bytes.len() as u64,
            })
        };
        let pending: Vec<LabResult> = raw
            .labs
            .into_iter()
            .filter_map(|mut lab| {
                clean_lab(&mut lab).ok()?;
                lab.id = LabResultId::new();
                lab.document_id = Some(id);
                lab.created_at = now;
                lab.updated_at = now;
                Some(lab)
            })
            .take(MAX_LABS)
            .collect();
        let mut title = outside_text(&raw.title, MAX_NAME);
        if title.is_empty() {
            title = "Imported record".into();
        }
        let mut fhir = raw.fhir;
        fhir.truncate(MAX_FHIR_ENTRIES);
        health.put_document(&HealthDocument {
            id,
            title,
            kind: raw.kind,
            date: raw.date,
            provider: outside_text(&raw.provider, MAX_NAME),
            files: Vec::new(),
            source,
            text: String::new(),
            fhir,
            extraction: if pending.is_empty() {
                ExtractionState::None
            } else {
                ExtractionState::Proposed
            },
            extraction_error: String::new(),
            pending_labs: pending,
            condition_ids: Vec::new(),
            external_id,
            notes: String::new(),
            created_at: now,
            updated_at: now,
        })?;
        added += 1;
    }
    Ok(added)
}

impl Vault {
    // ---- documents ------------------------------------------------------

    pub fn list_health_documents(&self) -> Result<Vec<HealthDocument>> {
        self.with_health(|h| h.list_documents())
    }

    pub fn get_health_document(&self, id: HealthDocumentId) -> Result<HealthDocument> {
        self.with_health(|h| h.get_document(id))
    }

    /// A new document of files already in the files catalog (the interface
    /// adds them through Files first, sealed, as Health's). Refuses a file
    /// the catalog does not hold or holds in the trash. Each file's name,
    /// type and size are the catalog's, not the caller's.
    pub fn add_health_document(
        &self,
        title: &str,
        kind: DocKind,
        date: Option<Date>,
        files: &[FileId],
    ) -> Result<HealthDocument> {
        self.writable()?;
        let title = name_text("a document's title", title)?;
        if files.len() > MAX_FILES {
            return Err(Error::Invalid(format!("a document can have at most {MAX_FILES} files")));
        }
        let files: Vec<DocFile> = self
            .health_files(files)?
            .into_iter()
            .map(|entry| DocFile {
                file: entry.id,
                name: entry.name,
                mime: entry.mime,
                size: entry.size,
            })
            .collect();
        let document = self.write_in(&self.gates.health, |u| {
            let health = health_of(u.store.as_ref())?;
            let now = Timestamp::now();
            let document = HealthDocument {
                id: HealthDocumentId::new(),
                title,
                kind,
                date,
                provider: String::new(),
                files,
                source: None,
                text: String::new(),
                fhir: Vec::new(),
                extraction: ExtractionState::None,
                extraction_error: String::new(),
                pending_labs: Vec::new(),
                condition_ids: Vec::new(),
                external_id: String::new(),
                notes: String::new(),
                created_at: now,
                updated_at: now,
            };
            health.put_document(&document)?;
            Ok(document)
        })?;
        self.track_file_refs(
            RefOwner::new(RefKind::HealthDocument, document.id),
            document.files.iter().map(|f| f.file),
        );
        self.wrote(RecordKind::HealthDocument, document.id);
        Ok(document)
    }

    /// Save what a person may edit: title, kind, date, provider, notes,
    /// conditions, and the pending labs as they reviewed them. Files, text,
    /// FHIR summary, extraction state and the source's own id are kept as
    /// stored.
    pub fn save_health_document(&self, document: &HealthDocument) -> Result<HealthDocument> {
        self.writable()?;
        let title = name_text("a document's title", &document.title)?;
        let provider = person_text("a provider", &document.provider, MAX_NAME)?;
        let notes = person_text("a note", &document.notes, MAX_NOTES)?;
        let mut condition_ids = document.condition_ids.clone();
        dedupe(&mut condition_ids);
        let pending = review_ready(document.id, document.pending_labs.clone())?;
        let saved = self.write_in(&self.gates.health, |u| {
            let health = health_of(u.store.as_ref())?;
            existing_conditions(health, &condition_ids)?;
            let mut stored = health.get_document(document.id)?;
            stored.title = title;
            stored.kind = document.kind;
            stored.date = document.date;
            stored.provider = provider;
            stored.notes = notes;
            stored.condition_ids = condition_ids;
            stored.pending_labs = pending;
            stored.updated_at = Timestamp::now();
            health.put_document(&stored)?;
            Ok(stored)
        })?;
        self.wrote(RecordKind::HealthDocument, saved.id);
        Ok(saved)
    }

    /// What extraction found (or that it failed): text, state, pending labs.
    ///
    /// The model's words are an outsider's: the text is stripped of
    /// invisible characters and capped, and a result that fails the lab
    /// checks is left out of the pending list rather than failing the
    /// whole reading.
    pub fn set_document_extraction(
        &self,
        id: HealthDocumentId,
        state: ExtractionState,
        text: Option<String>,
        pending: Vec<LabResult>,
        error: &str,
    ) -> Result<HealthDocument> {
        self.writable()?;
        let pending = extracted_labs(id, pending);
        let error = outside_text(error, MAX_NOTES);
        let saved = self.write_in(&self.gates.health, |u| {
            let health = health_of(u.store.as_ref())?;
            let mut document = health.get_document(id)?;
            document.extraction = state;
            if let Some(text) = text {
                document.text = document_text(&text, MAX_DOCUMENT_TEXT);
            }
            document.pending_labs = pending;
            document.extraction_error = error;
            document.updated_at = Timestamp::now();
            health.put_document(&document)?;
            Ok(document)
        })?;
        self.wrote(RecordKind::HealthDocument, saved.id);
        Ok(saved)
    }

    /// Save these results (as reviewed) as lab results pointing at the
    /// document, and clear them from its pending list.
    ///
    /// A result whose id is another stored result's, or repeats within the
    /// batch, gets a fresh one rather than writing over it; one whose id is
    /// a result already accepted from this same document is that result
    /// again, and replaces it, so a second click does not file it twice.
    /// The document is `Done` once nothing is left pending.
    pub fn accept_document_labs(
        &self,
        id: HealthDocumentId,
        labs: &[LabResult],
    ) -> Result<Vec<LabResult>> {
        self.writable()?;
        if labs.len() > MAX_LABS {
            return Err(Error::Invalid(format!("at most {MAX_LABS} results can be saved at once")));
        }
        let mut accepted = labs.to_vec();
        for lab in &mut accepted {
            clean_lab(lab)?;
        }
        let zone = self.zone();
        let saved = self.write_in(&self.gates.health, |u| {
            let key = u.subkey(HEALTH_KEY_LABEL);
            let health = health_of(u.store.as_ref())?;
            let settings = health.health_settings()?;
            let mut document = health.get_document(id)?;
            let now = Timestamp::now();
            let reviewed: HashSet<LabResultId> = accepted.iter().map(|l| l.id).collect();
            let mut taken: HashSet<LabResultId> = HashSet::new();
            let mut before: Vec<Option<LabResult>> = Vec::with_capacity(accepted.len());
            for lab in &mut accepted {
                lab.created_at = now;
                let mut held = existing(health.get_lab(lab.id))?;
                let stored = held.as_ref().map(|stored| (stored.document_id, stored.created_at));
                if !taken.insert(lab.id) {
                    lab.id = LabResultId::new();
                    taken.insert(lab.id);
                    held = None;
                } else if let Some((document_id, created_at)) = stored {
                    if document_id == Some(id) {
                        lab.created_at = created_at;
                    } else {
                        lab.id = LabResultId::new();
                        taken.insert(lab.id);
                        held = None;
                    }
                }
                lab.document_id = Some(id);
                if lab.origin != LabOrigin::Fhir {
                    lab.origin = LabOrigin::Extracted;
                }
                lab.updated_at = now;
                before.push(held);
            }
            if !accepted.is_empty() {
                health.put_labs(&accepted)?;
            }
            let touched = scan_days(before.iter().flatten().chain(&accepted));
            refile_scan_readings(health, &key, &settings, &zone, &touched)?;
            document.pending_labs.retain(|p| !reviewed.contains(&p.id));
            if document.pending_labs.is_empty()
                && (document.extraction == ExtractionState::Proposed || !accepted.is_empty())
            {
                document.extraction = ExtractionState::Done;
            }
            document.updated_at = now;
            health.put_document(&document)?;
            Ok(accepted)
        })?;
        for lab in &saved {
            self.wrote(RecordKind::LabResult, lab.id);
        }
        self.wrote(RecordKind::HealthDocument, id);
        Ok(saved)
    }

    /// Delete it; with `delete_labs`, the results accepted from it too
    /// (otherwise they lose the reference). Its pages go to the Files trash
    /// unless something else refers to them (see
    /// [`Vault::release_health_files`]); what a connector sent goes at the
    /// next sweep.
    ///
    /// The results are dealt with before the document goes, so a failure
    /// part-way leaves a document that is still there rather than results
    /// pointing at one that is not.
    pub fn delete_health_document(&self, id: HealthDocumentId, delete_labs: bool) -> Result<()> {
        self.writable()?;
        let zone = self.zone();
        let (deleted, detached, pages) = self.write_in(&self.gates.health, |u| {
            let key = u.subkey(HEALTH_KEY_LABEL);
            let health = health_of(u.store.as_ref())?;
            let settings = health.health_settings()?;
            let pages: Vec<FileId> =
                health.get_document(id)?.files.iter().map(|f| f.file).collect();
            let now = Timestamp::now();
            let mut deleted = Vec::new();
            let mut detached = Vec::new();
            let mut touched = HashSet::new();
            for mut lab in health.list_labs()? {
                if lab.document_id != Some(id) {
                    continue;
                }
                if delete_labs {
                    touched.extend(scan_days([&lab]));
                    health.delete_lab(lab.id)?;
                    deleted.push(lab.id);
                } else {
                    lab.document_id = None;
                    lab.updated_at = now;
                    detached.push(lab);
                }
            }
            if !detached.is_empty() {
                health.put_labs(&detached)?;
            }
            health.delete_document(id)?;
            // Results kept without their document still give their readings.
            refile_scan_readings(health, &key, &settings, &zone, &touched)?;
            Ok((deleted, detached.into_iter().map(|l| l.id).collect::<Vec<_>>(), pages))
        })?;
        self.drop_file_refs(RefOwner::new(RefKind::HealthDocument, id));
        self.release_health_files(&pages);
        self.wrote(RecordKind::HealthDocument, id);
        for lab in deleted.iter().chain(&detached) {
            self.wrote(RecordKind::LabResult, lab);
        }
        Ok(())
    }

    /// One of a document's pages, whole, for the model to read. Refuses a
    /// file the document does not list, and one larger than
    /// `MAX_PAGE_BYTES`: what is read here is held in memory.
    pub fn health_document_file(&self, id: HealthDocumentId, file: FileId) -> Result<Vec<u8>> {
        let document = self.with_health(|h| h.get_document(id))?;
        if !document.files.iter().any(|f| f.file == file) {
            return Err(Error::Invalid("that file is not one of this document's".into()));
        }
        self.health_file_bytes(file)
    }

    /// A file Health keeps, whole: a document's page or a meal's photograph,
    /// for the model. Refuses a file that is not Health's (see
    /// [`Vault::health_files`] for why), and one larger than
    /// `MAX_PAGE_BYTES`.
    pub fn health_file_bytes(&self, file: FileId) -> Result<Vec<u8>> {
        self.health_files(&[file])?;
        let len = self.file_len(file)?;
        if len > MAX_PAGE_BYTES {
            return Err(Error::Invalid(format!(
                "that file is {} MB; at most {} MB can be read",
                len / 1_048_576,
                MAX_PAGE_BYTES / 1_048_576
            )));
        }
        self.read_file_range(file, 0, len)
    }
}

/// Pending results as a person reviewed them: each checked (a failure is
/// theirs to fix, so it is answered), pointing at the document, and none
/// sharing an id.
fn review_ready(document: HealthDocumentId, labs: Vec<LabResult>) -> Result<Vec<LabResult>> {
    if labs.len() > MAX_LABS {
        return Err(Error::Invalid(format!("a document can wait on at most {MAX_LABS} results")));
    }
    let mut seen: HashSet<LabResultId> = HashSet::new();
    let mut out = Vec::with_capacity(labs.len());
    for mut lab in labs {
        clean_lab(&mut lab)?;
        lab.document_id = Some(document);
        if !seen.insert(lab.id) {
            lab.id = LabResultId::new();
            seen.insert(lab.id);
        }
        out.push(lab);
    }
    Ok(out)
}

/// Pending results as an extraction made them: the model's output, so one
/// that fails the checks is left out rather than refusing the rest, each
/// with a fresh id and the document's, read out of it.
fn extracted_labs(document: HealthDocumentId, labs: Vec<LabResult>) -> Vec<LabResult> {
    let now = Timestamp::now();
    labs.into_iter()
        .filter_map(|mut lab| {
            clean_lab(&mut lab).ok()?;
            lab.id = LabResultId::new();
            lab.document_id = Some(document);
            if lab.origin == LabOrigin::Manual {
                lab.origin = LabOrigin::Extracted;
            }
            lab.created_at = now;
            lab.updated_at = now;
            Some(lab)
        })
        .take(MAX_LABS)
        .collect()
}
