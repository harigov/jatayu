//! Which model judges eloquence, whether its scores are used, and how they are
//! kept on a transcript. See [`crate::meeting::eloquence`].

use super::Vault;
use super::session::Domain;
use crate::error::{Error, Result};
use crate::id::{NoteId, TranscriptId};
use crate::llm::{ModelAccess, ModelTier};
use crate::measure::Projection;
use crate::meeting::{Transcript, eloquence, speaking};
use crate::record::RecordKind;

impl Vault {
    /// The model and rubric in use, as every score names them: the one chosen
    /// in Settings, or the assistant's. `None` when no model is set up.
    pub fn eloquence_method(&self) -> Result<Option<String>> {
        let settings = match self.meeting_settings() {
            Ok(settings) => settings,
            Err(Error::Unsupported(_)) => return Ok(None),
            Err(e) => return Err(e),
        };
        let model = match settings.eloquence.model {
            Some(own) => Some(own.model.model),
            None => self.model_access(ModelTier::Medium).ok().map(|a| a.config.model.model),
        };
        Ok(model.filter(|m| !m.trim().is_empty()).map(|m| eloquence::method(&m, eloquence::RUBRIC)))
    }

    /// The method in use, when its scores may be drawn, tracked and compared:
    /// when it is the one the check passed with.
    pub fn eloquence_trusted(&self) -> Result<Option<String>> {
        let Some(method) = self.eloquence_method()? else { return Ok(None) };
        let trusted = self.meeting_settings()?.eloquence.trusted;
        Ok(Some(method).filter(|m| trusted.as_ref() == Some(m)))
    }

    /// The model to judge with, and its key: the one of its own chosen in
    /// Settings, with the key stored for wherever it is, or else the
    /// assistant's, on the same terms as the meeting's notes are written on.
    pub fn eloquence_access(&self) -> Result<ModelAccess> {
        let Some(config) = self.meeting_settings()?.eloquence.model else {
            return Ok(self.agent_credentials(ModelTier::Medium)?.1);
        };
        config.validate()?;
        let key = self.model_key_at(config.endpoint())?;
        if key.is_none() && config.needs_key() {
            return Err(Error::Invalid(format!(
                "no API key is set for the eloquence model's endpoint ({}); add one in Settings \
                 → Models",
                config.endpoint()
            )));
        }
        Ok(ModelAccess {
            tier: ModelTier::Medium,
            acknowledgement: self.model_settings()?.acknowledgement_name(),
            config,
            key,
            meter: None,
        })
    }

    /// Every transcript there is with its note, the newest first.
    pub fn transcripts_newest_first(&self) -> Result<Vec<(TranscriptId, NoteId)>> {
        let mut all =
            self.with_domain(Domain::Meetings, |s| s.meetings().map(|m| m.transcript_ids()))?;
        // Ids are UUIDv7, and the store answers them oldest first.
        all.reverse();
        Ok(all)
    }

    /// Change what a note's transcript says about eloquence, as it stands now:
    /// read, changed and written in one go, so that nothing saved while a
    /// model was thinking is written over. With `judged_from`, nothing is
    /// changed unless the owner's lines are still those.
    ///
    /// Neither `updated_at` nor the search index moves: no word of the meeting
    /// has changed, and nothing here is searched. The `bool` says whether the
    /// meeting's figures were worked out again.
    pub fn keep_eloquence(
        &self,
        note_id: NoteId,
        judged_from: Option<&str>,
        change: impl FnOnce(&mut Transcript),
    ) -> Result<Option<(Transcript, bool)>> {
        self.writable()?;
        let kept = self.write_in(&self.gates.text, |u| {
            let meetings = u.meetings()?;
            let Some(mut transcript) = meetings.transcript_for_note(note_id)? else {
                return Ok(None);
            };
            if judged_from.is_some_and(|d| d != eloquence::judged_from(&transcript)) {
                return Ok(None);
            }
            change(&mut transcript);
            let projection = speaking::project(&transcript);
            meetings.put_transcript(&transcript, &projection)?;
            Ok(Some((transcript, projection != Projection::Leave)))
        })?;
        if let Some((transcript, projected)) = &kept {
            self.wrote(RecordKind::Transcript, transcript.id);
            if *projected {
                self.wrote(RecordKind::Observation, transcript.id);
            }
        }
        Ok(kept)
    }
}
