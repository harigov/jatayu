//! Meeting notes: recordings, transcripts, voiceprints, and the settings that
//! decide what gets recorded.
//!
//! On the same terms every optional domain in this module is: an optional
//! store, reached through [`Vault::with_domain`], refusing to mutate when
//! this process holds no write claim. Three things are not that plain
//! forwarding, and all are here because they reach outside
//! `MeetingStore` itself:
//!
//! * **How speech becomes text is not meeting notes'.** The transcriber, its
//!   language and its key are the platform's speech model, in Settings →
//!   Models ([`crate::speech`], [`Vault::speech_access`]).
//! * **A transcript's words belong in search**, and search is built from
//!   entries and notes, neither of which knows a transcript exists. See
//!   [`reindex_note`] for how the two are kept in step.
//! * **Deleting a note is a cascade into a different domain.** A note owns
//!   nothing about the call that produced it -- the pointer runs the other
//!   way, `Recording::note_id` -- so `Vault::delete_note` cannot express
//!   "and take its transcript with it" through `NoteStore` alone. See
//!   [`detach_note_from_meetings`].
//! * **The spool is not `MeetingStore`'s to keep.** A recording's audio
//!   lives in plain files beside the vault directory -- `spool/recordings/`,
//!   found again by id, track and sequence, never by content hash -- rather
//!   than in the backend's own blob store, because it has to exist and be
//!   findable the same way whether the backend is SQLite or Postgres, and a
//!   Postgres vault has nowhere on this machine to put a `BYTEA` a person
//!   never asked it to keep past the note being written. See
//!   [`Vault::seal_spool_bytes`] and `jatayu_service::meeting::spool`,
//!   which is the only caller.

use std::borrow::Cow;

use jiff::{SignedDuration, Timestamp};

use super::Vault;
use super::session::{Domain, Unlocked};
use crate::error::{Error, Result};
use crate::id::{NoteId, RecordingId, TranscriptId, VoiceprintId};
use crate::learning::{Act, CaseSource, Learnable, LearningCase};
use crate::measure::{Observation, Origin, Projection};
use crate::meeting::parts::TranscriptPart;
use crate::meeting::{
    FAILED_SPOOL_DAYS, LeftOutStep, MeetingSettings, Recording, Speaker, Stage, Transcript,
    Voiceprint, eloquence, people, speaking, steps,
};
use crate::record::RecordKind;
use crate::store::meetings::{MeetingStore, RecordingQuery};
use crate::task::Task;
use crate::trash::{TrashKind, Trashed};
use crate::zone::system_tz;

impl Vault {
    /// Does this vault's backend hold meeting notes at all?
    pub fn supports_meetings(&self) -> bool {
        self.with_meetings(|_| Ok(())).is_ok()
    }

    fn with_meetings<T>(&self, f: impl FnOnce(&dyn MeetingStore) -> Result<T>) -> Result<T> {
        self.with_domain(Domain::Meetings, |s| s.meetings().map(f))
    }

    // ---- settings ---------------------------------------------------------

    pub fn meeting_settings(&self) -> Result<MeetingSettings> {
        self.with_meetings(|m| m.meeting_settings())
    }

    pub fn save_meeting_settings(&self, settings: &MeetingSettings) -> Result<()> {
        self.writable()?;
        let endpoint =
            |s: &MeetingSettings| s.eloquence.model.as_ref().map(|m| m.endpoint().to_string());
        let before = endpoint(&self.meeting_settings()?);
        self.with_meetings(|m| m.put_meeting_settings(settings))?;
        // The key it was reached with goes when nothing else uses it, as when
        // a model is moved.
        if before.is_some() && before != endpoint(settings) {
            self.write(|u| super::llm::forget_unused_keys(u.store.as_ref()))?;
        }
        Ok(())
    }

    // ---- the spool's own bytes ---------------------------------------------

    /// Seal `plaintext`, bound to `aad`, under this vault's own key.
    ///
    /// What the spool uses to write one chunk file. Deliberately not
    /// [`Vault::put_blob`]: that store is content-addressed and belongs to
    /// whichever backend the vault chose, while a spool chunk is always a
    /// plain file beside the vault directory (see [`Vault::path`]), found
    /// again by recording id, track and sequence -- and gone, files and all,
    /// the moment the note exists. Requires only that the vault be
    /// unlocked; the write claim is [`jatayu_service::meeting::spool`]'s
    /// own to check, since only it knows which calls actually touch disk.
    pub fn seal_spool_bytes(&self, aad: &[u8], plaintext: &[u8]) -> Result<Vec<u8>> {
        self.read(|u| u.cipher.seal(aad, plaintext))
    }

    /// The other half of [`Vault::seal_spool_bytes`].
    pub fn open_spool_bytes(&self, aad: &[u8], sealed: &[u8]) -> Result<Vec<u8>> {
        self.read(|u| u.cipher.open(aad, sealed))
    }

    // ---- recordings ---------------------------------------------------------

    pub fn recordings(&self, query: &RecordingQuery) -> Result<Vec<Recording>> {
        self.with_meetings(|m| m.list_recordings(query))
    }

    pub fn recording(&self, id: RecordingId) -> Result<Recording> {
        self.with_meetings(|m| m.get_recording(id))
    }

    pub fn save_recording(&self, recording: &Recording) -> Result<()> {
        self.writable()?;
        self.with_meetings(|m| m.put_recording(recording))?;
        self.wrote(RecordKind::Recording, recording.id);
        Ok(())
    }

    /// Delete one history row. Not for a recording still in progress -- the
    /// pipeline owns that lifecycle -- but this does not check the stage
    /// itself; `jatayu_service::domains::meetings::delete_recording` is
    /// where "only `done` or `failed`" is enforced, the same split
    /// `Vault::delete_run` and its own caller make.
    pub fn delete_recording(&self, id: RecordingId) -> Result<()> {
        self.writable()?;
        self.with_meetings(|m| m.delete_recording(id))?;
        self.wrote(RecordKind::Recording, id);
        Ok(())
    }

    // ---- steps left in the notes --------------------------------------------

    /// The steps of the meeting in note `note` that were left in the notes and
    /// have no task yet, oldest first. Empty for a note that is not a
    /// meeting's. See [`Recording::left_out`].
    pub fn left_out_steps(&self, note: NoteId) -> Result<Vec<LeftOutStep>> {
        if !self.supports_meetings() {
            return Ok(Vec::new());
        }
        let mut left: Vec<LeftOutStep> = self
            .recordings(&RecordingQuery::default())?
            .into_iter()
            .filter(|r| r.note_id == Some(note))
            .flat_map(|r| r.left_out)
            .filter(|s| s.made.is_none())
            .collect();
        // Numbered over the note as they are left out.
        left.sort_by_key(|s| s.id);
        Ok(left)
    }

    /// Make a task of step `id` left in note `note`, as they asked. It teaches
    /// that the line which left it out went too far. Asked again, it answers
    /// the task already made.
    pub fn make_left_out_task(&self, note: NoteId, id: u32, now: Timestamp) -> Result<Task> {
        self.writable()?;
        let (mut recording, at) = self
            .recordings(&RecordingQuery::default())?
            .into_iter()
            .filter(|r| r.note_id == Some(note))
            .find_map(|r| r.left_out.iter().position(|s| s.id == id).map(|at| (r, at)))
            .ok_or_else(|| Error::not_found("step", id))?;
        let step = recording.left_out[at].clone();
        if let Some(made) = step.made {
            return self.task(made);
        }
        let mut task = steps::task_for(&step.title, step.due);
        task.created_at = now;
        task.updated_at = now;
        self.save_task(&task)?;
        recording.left_out[at].made = Some(task.id);
        self.save_recording(&recording)?;

        let mut case = LearningCase::new(Learnable::MeetingSteps, Act::BroughtBack, now)
            .made(&step.words)
            .became(&task.title)
            .from(CaseSource::Meeting { note });
        case.line = Some(step.line);
        case.version = self.learned(Learnable::MeetingSteps).map_or(0, |l| l.version_at(step.at));
        // The task is made whether or not there is anything to learn from it.
        if let Err(e) = self.keep_case(case) {
            tracing::debug!(error = %e, "could not keep the case of a step brought back");
        }
        self.task(task.id)
    }

    // ---- transcripts --------------------------------------------------------

    pub fn transcript(&self, id: TranscriptId) -> Result<Transcript> {
        self.with_meetings(|m| m.get_transcript(id))
    }

    pub fn transcript_for_note(&self, note_id: NoteId) -> Result<Option<Transcript>> {
        self.with_meetings(|m| m.transcript_for_note(note_id))
    }

    /// Save a transcript, and fold its words into the note's search entry.
    ///
    /// The two happen together because they must never be seen apart: a
    /// transcript saved without its note being reindexed is a transcript
    /// nobody can find by searching for what was said in it, which is the
    /// whole point of keeping one. See [`reindex_note`].
    ///
    /// A score of lines that have since changed is dropped, and the
    /// observation made from the transcript is written or removed with it.
    pub fn save_transcript(&self, transcript: &Transcript) -> Result<()> {
        self.writable()?;
        let note_id = transcript.note_id;
        let transcript = without_stale_score(transcript);
        let projection = speaking::project(&transcript);
        self.write_in(&self.gates.text, |u| {
            let meetings = u.meetings()?;
            meetings.put_transcript(&transcript, &projection)?;
            reindex_note(u, note_id);
            Ok(())
        })?;
        self.wrote_projected(&transcript, &projection);
        Ok(())
    }

    /// Leave the meeting in note `note_id` out of the owner's figures, or let
    /// it back; `false` when there was nothing to change. What was said is as
    /// it was, so the note's search entry is left alone.
    pub fn leave_meeting_out(&self, note_id: NoteId, out: bool, now: Timestamp) -> Result<bool> {
        self.writable()?;
        let changed = self.write_in(&self.gates.text, |u| {
            let meetings = u.meetings()?;
            let Some(mut transcript) = meetings.transcript_for_note(note_id)? else {
                return Err(Error::not_found("transcript", note_id));
            };
            if transcript.left_out == out {
                return Ok(None);
            }
            transcript.left_out = out;
            transcript.updated_at = now;
            let projection = speaking::project(&transcript);
            meetings.put_transcript(&transcript, &projection)?;
            Ok(Some((transcript, projection)))
        })?;
        if let Some((transcript, projection)) = &changed {
            self.wrote_projected(transcript, projection);
        }
        Ok(changed.is_some())
    }

    fn wrote_projected(&self, transcript: &Transcript, projection: &Projection) {
        self.wrote(RecordKind::Transcript, transcript.id);
        if !matches!(projection, Projection::Leave) {
            self.wrote(RecordKind::Observation, transcript.id);
        }
    }

    /// Delete a transcript, and drop its words back out of search.
    pub fn delete_transcript(&self, id: TranscriptId) -> Result<()> {
        self.writable()?;
        self.write_in(&self.gates.text, |u| {
            let meetings = u.meetings()?;
            // Read first: once the row is gone there is no way to ask which
            // note it belonged to.
            let note_id = meetings.get_transcript(id)?.note_id;
            meetings.delete_transcript(id)?;
            reindex_note(u, note_id);
            Ok(())
        })?;
        self.wrote(RecordKind::Transcript, id);
        self.wrote(RecordKind::Observation, id);
        Ok(())
    }

    // ---- past meetings ------------------------------------------------------

    /// Bring transcripts' observations up to date, `limit` transcripts at a
    /// time from after `after`: those saved before there were any, and those
    /// worked out by an older version of the code.
    ///
    /// A transcript recorded before its parts were kept is given one, so that
    /// it can be measured by the length of its lines. It remembers nothing,
    /// and the write gate is taken a transcript at a time. One whose figures
    /// are there is not opened: an observation is saved with its transcript or
    /// not at all, and no build older than observations can open this vault.
    /// One with none is, each time, which is how the parts of a recording that
    /// has since failed for good come to be written.
    pub fn project_past_meetings(
        &self,
        after: Option<TranscriptId>,
        limit: usize,
    ) -> Result<PastMeetings> {
        self.writable()?;
        if limit == 0 || !self.supports_meetings() || !self.supports_observations() {
            return Ok(PastMeetings::default());
        }
        let mut ids = self.with_meetings(|m| m.transcript_ids())?;
        ids.retain(|(id, _)| after.is_none_or(|after| *id > after));
        let next = (ids.len() > limit).then(|| ids[limit - 1].0);
        ids.truncate(limit);
        let ids = self.with_observations(|o| {
            let mut due = Vec::new();
            for (id, _) in ids {
                // Figures that will not read are left to [`project_one`],
                // which passes over that one meeting and not the whole bite.
                match o.get_observation(&Origin::transcript(id)) {
                    Ok(held) if is_current(held.as_ref()) => {}
                    _ => due.push(id),
                }
            }
            Ok(due)
        })?;
        if ids.is_empty() {
            return Ok(PastMeetings { done: 0, next });
        }
        let known = Known {
            recordings: self.recordings(&RecordingQuery::default())?,
            owner: self.owner_addressed(),
            now: Timestamp::now(),
        };
        let mut done = 0;
        for id in ids {
            match self.write_in(&self.gates.text, |u| project_one(u, id, &known)) {
                Ok(None) => {}
                Ok(Some((transcript, projection))) => {
                    self.wrote_projected(&transcript, &projection);
                    done += 1;
                }
                Err(Error::Locked) => return Err(Error::Locked),
                Err(e) => {
                    tracing::warn!(transcript = %id, code = e.code(), "a meeting was passed over");
                }
            }
        }
        Ok(PastMeetings { done, next })
    }

    /// The owner as a calendar names them, to leave out of who was invited.
    fn owner_addressed(&self) -> people::Owner {
        let addresses = self
            .accounts()
            .unwrap_or_default()
            .into_iter()
            .flat_map(|a| {
                std::iter::once(a.address).chain(a.identities.into_iter().map(|i| i.address))
            })
            .map(|a| a.to_ascii_lowercase())
            .collect();
        let profile = self.profile().unwrap_or_default();
        let name = format!("{} {}", profile.first_name.trim(), profile.last_name.trim());
        people::Owner { addresses, name: name.trim().to_string() }
    }

    // ---- voiceprints --------------------------------------------------------

    pub fn voiceprints(&self) -> Result<Vec<Voiceprint>> {
        self.with_meetings(|m| m.list_voiceprints())
    }

    pub fn voiceprint(&self, id: VoiceprintId) -> Result<Voiceprint> {
        self.with_meetings(|m| m.get_voiceprint(id))
    }

    pub fn save_voiceprint(&self, voiceprint: &Voiceprint) -> Result<()> {
        self.writable()?;
        self.with_meetings(|m| m.put_voiceprint(voiceprint))?;
        self.wrote(RecordKind::Voiceprint, voiceprint.id);
        Ok(())
    }

    /// Delete a voice, and the voice kept beside every speaker in a past
    /// meeting who was matched to it or named as it.
    ///
    /// `Speaker::voiceprint_id` is left as it was where it named this one. That cascade is real -- a transcript can
    /// point at a voiceprint that no longer exists -- and is handled lazily
    /// instead: `Speaker` is drawn from whatever the transcript actually
    /// says, and anything that resolves a `voiceprint_id` against the
    /// current list of voices (naming someone from a chip, say) already has
    /// to cope with the id pointing at nothing, the same way
    /// `Recording::note_id` copes with a deleted note: nothing renders a
    /// `voiceprint_id` directly, only the `label` and `how` beside it, so a
    /// stale id changes nothing anybody sees.
    pub fn delete_voiceprint(&self, id: VoiceprintId) -> Result<()> {
        self.writable()?;
        self.with_meetings(|m| m.delete_voiceprint(id))?;
        self.wrote(RecordKind::Voiceprint, id);
        self.forget_speaker_voices(|speaker| speaker.voiceprint_id == Some(id))
    }

    pub fn delete_all_voiceprints(&self) -> Result<()> {
        self.writable()?;
        let existing = self.voiceprints()?;
        self.with_meetings(|m| m.delete_all_voiceprints())?;
        for v in existing {
            self.wrote(RecordKind::Voiceprint, v.id);
        }
        self.forget_speaker_voices(|_| true)
    }

    /// Clear the voice kept beside each speaker `theirs` picks, in every
    /// transcript, those in Recently deleted included. Names, and what was
    /// said, stay.
    ///
    /// Every transcript is read: one that cannot be is an error, said after
    /// the others are done, so nothing is taken to be forgotten that is not.
    fn forget_speaker_voices(&self, theirs: impl Fn(&Speaker) -> bool) -> Result<()> {
        let mut unread = None;
        for (id, _) in self.with_meetings(|m| m.transcript_ids())? {
            let cleared = self.write_in(&self.gates.text, |u| {
                let meetings = u.meetings()?;
                let mut transcript = meetings.get_transcript(id)?;
                if !forget_voices(&mut transcript, &theirs) {
                    return Ok(false);
                }
                // The figures made from it do not rest on the voice.
                meetings.put_transcript(&transcript, &Projection::Leave)?;
                Ok(true)
            });
            match cleared {
                Ok(true) => self.wrote(RecordKind::Transcript, id),
                Ok(false) | Err(Error::NotFound { .. }) => {}
                Err(Error::Locked) => return Err(Error::Locked),
                Err(e) => {
                    unread.get_or_insert(e);
                }
            }
        }
        // A meeting note in Recently deleted holds its transcript, and would
        // bring the voices back with it.
        for summary in self.trashed()? {
            if summary.kind != TrashKind::Note {
                continue;
            }
            let mut entry = match self.trash_entry(summary.id) {
                Ok(entry) => entry,
                Err(Error::Locked) => return Err(Error::Locked),
                Err(Error::NotFound { .. }) => continue,
                Err(e) => {
                    unread.get_or_insert(e);
                    continue;
                }
            };
            let Trashed::Note(kept) = &mut entry.payload else { continue };
            let Some(transcript) = &mut kept.transcript else { continue };
            if forget_voices(transcript, &theirs) {
                self.write(|u| u.store.put_trashed(&entry))?;
            }
        }
        match unread {
            None => Ok(()),
            Some(e) => Err(Error::Invalid(format!(
                "A past meeting couldn’t be read, so the voices in it are still kept. {e}"
            ))),
        }
    }
}

/// Clear the voice of each speaker `theirs` picks; whether any was there.
fn forget_voices(transcript: &mut Transcript, theirs: &impl Fn(&Speaker) -> bool) -> bool {
    let mut changed = false;
    for speaker in &mut transcript.speakers {
        if (speaker.centroid.is_empty() && speaker.embedding_model.is_empty()) || !theirs(speaker) {
            continue;
        }
        speaker.centroid = Vec::new();
        speaker.embedding_model = String::new();
        changed = true;
    }
    changed
}

/// `transcript`, without a score whose lines have changed since it was
/// judged. What the owner gave it themselves stays.
///
/// While any part is provisional nothing is dropped: a call rejoined adds its
/// lines before they are final, and throwing the rejoin away takes them out
/// again. Until then the score matches no lines and is shown nowhere.
fn without_stale_score(transcript: &Transcript) -> Cow<'_, Transcript> {
    let mut kept = Cow::Borrowed(transcript);
    if transcript.parts.iter().any(|p| !p.is_final) {
        return kept;
    }
    if transcript
        .eloquence
        .as_ref()
        .is_some_and(|e| e.judged_from != eloquence::judged_from(transcript))
    {
        let stripped = kept.to_mut();
        stripped.eloquence = None;
        if let Some(check) = &mut stripped.eloquence_check {
            check.again = None;
            check.seen |= check.own.is_some();
        }
    }
    kept
}

/// How far [`Vault::project_past_meetings`] got.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PastMeetings {
    /// How many meetings were changed.
    pub done: usize,
    /// Where to go on from; `None` once every one has been looked at.
    pub next: Option<TranscriptId>,
}

/// What a bite of the pass over past meetings reads once for all of them.
struct Known {
    recordings: Vec<Recording>,
    owner: people::Owner,
    now: Timestamp,
}

impl Known {
    /// The recordings a transcript came from.
    fn of<'a>(&'a self, t: &'a Transcript) -> impl Iterator<Item = &'a Recording> {
        self.recordings
            .iter()
            .filter(|r| t.recording_id == Some(r.id) || r.note_id == Some(t.note_id))
    }

    /// Is one of its recordings still to be written up, so that the parts are
    /// the pipeline's to add?
    fn waiting(&self, t: &Transcript) -> bool {
        self.of(t).any(|r| match r.stage {
            Stage::Done => false,
            Stage::Failed { .. } => {
                self.now.duration_since(r.updated_at).as_hours() < FAILED_SPOOL_DAYS * 24
            }
            _ => true,
        })
    }

    /// The one part of a transcript recorded before parts were kept: what its
    /// recording still says, and nothing of the sound.
    fn part_of(&self, t: &Transcript) -> TranscriptPart {
        let first = self.of(t).min_by_key(|r| r.started_at);
        let event = first.and_then(|r| r.event.as_ref());
        let started_at = first.map_or(t.created_at, |r| r.started_at);
        let lines = t.segments.iter().map(|s| s.end_ms).max().unwrap_or(0);
        let ended_at = self.of(t).filter_map(|r| r.ended_at).max().or_else(|| {
            let lines = SignedDuration::from_millis(i64::try_from(lines).ok()?);
            started_at.checked_add(lines).ok()
        });
        TranscriptPart {
            recording_id: first.map(|r| r.id),
            offset_ms: 0,
            started_at,
            ended_at,
            tz: first.map(|r| r.tz.clone()).filter(|tz| !tz.is_empty()).unwrap_or_else(system_tz),
            is_final: true,
            in_room: t.room,
            recogniser: t.backend.clone(),
            call_app: first.and_then(|r| r.app.clone()),
            machine: first.and_then(|r| r.machine.clone()),
            invited: event.map(|e| people::invitees(e, &self.owner).len() as u32),
            series: event.map(|e| e.series_key()),
            mic: first.and_then(|r| r.mic.clone()),
            mic_speech: None,
            system_speech: None,
        }
    }
}

/// Are a meeting's figures there, and worked out as this version does or a
/// newer one?
fn is_current(held: Option<&Observation>) -> bool {
    held.is_some_and(|o| o.projector >= speaking::PROJECTOR)
}

/// One transcript of the pass: what was changed, or `None` when it was
/// already as it should be.
fn project_one(
    u: &Unlocked,
    id: TranscriptId,
    known: &Known,
) -> Result<Option<(Transcript, Projection)>> {
    let meetings = u.meetings()?;
    let Some(observations) = u.store.observations() else { return Ok(None) };
    let origin = Origin::transcript(id);
    let held = observations.get_observation(&origin)?;
    if is_current(held.as_ref()) {
        return Ok(None);
    }
    let mut transcript = meetings.get_transcript(id)?;

    let add_part = transcript.parts.is_empty();
    if add_part {
        if known.waiting(&transcript) {
            return Ok(None);
        }
        transcript.parts.push(known.part_of(&transcript));
    }
    let projection = match speaking::project(&transcript) {
        // There is nothing to clear where nothing is held.
        Projection::Clear if held.is_none() => Projection::Leave,
        projection => projection,
    };
    if add_part {
        // Not `save_transcript`: nothing anybody wrote has changed, so
        // neither has `updated_at` or what search holds.
        meetings.put_transcript(&transcript, &projection)?;
    } else {
        match &projection {
            Projection::Leave => return Ok(None),
            Projection::Clear => observations.delete_observation(&origin)?,
            Projection::Write(o) => observations.put_observation(o)?,
        }
    }
    Ok(Some((transcript, projection)))
}

/// Re-derive one note's search entry from what is actually stored: the note
/// itself, plus its transcript's words if it has one.
///
/// Looked up fresh rather than handed the transcript that was just saved or
/// deleted, so [`Vault::save_transcript`] and [`Vault::delete_transcript`]
/// can share it -- the unlock and `Vault::reindex` file every note with its
/// transcript the same way, through [`transcript_texts`].
/// [`Vault::save_note`] and `overwrite_note` share it too: a
/// note is a document that autosaves and gets its body rewritten (by
/// `name_speaker`, among others), and every one of those paths has to fold
/// the transcript back in, not just the two above that were written with
/// transcripts in mind.
/// A note with no backend, or no longer there, is left alone or dropped from
/// the index respectively; neither is an error, because a search index that
/// cannot be rebuilt for a stale id would be worse than one that is briefly
/// behind.
pub(super) fn reindex_note(u: &Unlocked, note_id: NoteId) {
    let Some(notes) = u.store.notes() else { return };
    let note = match notes.get_note(note_id) {
        Ok(note) => note,
        Err(e) if e.code() == "not_found" => {
            u.index.remove_note(note_id);
            return;
        }
        Err(_) => return,
    };
    let extra = u
        .store
        .meetings()
        .and_then(|m| m.transcript_for_note(note_id).ok().flatten())
        .map(|t| t.searchable_text());
    u.index.put_note(&note, extra.as_deref().unwrap_or(""));
}

/// Each meeting note's transcript words, by note, for filing with the note
/// when the whole index is built ([`crate::search::SearchIndex::build_with_extras`]).
///
/// The search index only knows entries and notes: a transcript lives in its
/// own table, reached through [`Recording::note_id`]. Recordings, not notes,
/// are what is walked -- there are as many of these as there have been
/// meetings, which in every vault is far fewer than the notes it holds, and
/// only a recording that reached `Done` carries a `note_id` at all. Only a
/// note in `notes` -- one that is still there -- has its transcript read.
pub(super) fn transcript_texts(
    store: &dyn crate::store::JournalStore,
    notes: &[crate::note::Note],
) -> Result<std::collections::HashMap<NoteId, String>> {
    let mut texts = std::collections::HashMap::new();
    let Some(meetings) = store.meetings() else { return Ok(texts) };
    if store.notes().is_none() {
        return Ok(texts);
    }
    let held: std::collections::HashSet<NoteId> = notes.iter().map(|n| n.id).collect();
    for recording in meetings.list_recordings(&RecordingQuery::default())? {
        let Some(note_id) = recording.note_id else { continue };
        if !held.contains(&note_id) || texts.contains_key(&note_id) {
            continue;
        }
        if let Some(t) = meetings.transcript_for_note(note_id)? {
            texts.insert(note_id, t.searchable_text());
        }
    }
    Ok(texts)
}

/// What `Vault::delete_note` reaches for after taking the note itself: the
/// transcript, which is nothing without the note it was kept beside, and the
/// finished recording's own pointer back to it, which
/// [`Recording::note_id`]'s own doc already promises is "cleared if the note
/// is deleted".
///
/// Recordings of every stage are walked, not only finished ones: the note
/// is written as a draft the moment a call ends, so a recording still being
/// summarised already points at it, and a deleted draft must not leave a
/// dangling `note_id` (the pipeline reads a missing note as "write a new
/// one"). `RecordingQuery` has no way to filter by `note_id` itself (there
/// is no clear column for it -- see the SQL schema's own reasoning), so this
/// reads every recording and checks in Rust; a vault's history of calls is
/// small enough that this costs nothing a person would notice, and it is the
/// same shape `list_recordings` itself is built to finish its own filters in.
pub(super) fn detach_note_from_meetings(u: &Unlocked, note_id: NoteId) -> Result<()> {
    let Some(meetings) = u.store.meetings() else { return Ok(()) };

    if let Some(transcript) = meetings.transcript_for_note(note_id)? {
        meetings.delete_transcript(transcript.id)?;
    }

    for mut recording in meetings.list_recordings(&RecordingQuery::default())? {
        if recording.note_id == Some(note_id) {
            recording.note_id = None;
            recording.note_written_at = None;
            meetings.put_recording(&recording)?;
        }
    }
    Ok(())
}
