//! A call waiting on a person: asking about it aloud, hearing the answer, and
//! leaving it to a click. What may be answered aloud, and the words, are
//! [`crate::voice::confirm`]'s.

use super::{Kind, Session};
use crate::agent::ConfirmAnswer;
use crate::voice::confirm;
use std::time::Duration;
use tokio::time::Instant;

/// How long after a spoken question has played before what is heard can be
/// its answer. "Played" means handed to the device, so the end of the question
/// may still be in the air, and a question can end in a word chosen by whatever
/// the model has read.
pub(super) const ANSWER_GRACE: Duration = Duration::from_millis(400);

/// A confirmation the turn is waiting on.
pub(super) struct Confirm {
    call_id: String,
    kind: String,
    subject: String,
    /// May be answered by voice, and has not yet fallen back to the click.
    pub(super) voice: bool,
    /// The question has been played, so the next thing said may be the
    /// answer.
    pub(super) asked: bool,
    /// The question being asked now, so its playing is recognised.
    pub(super) question: Option<u64>,
    /// When it finished playing.
    pub(super) played_at: Option<Instant>,
    /// How many times what was said was no answer.
    unclear: u8,
}

impl Session {
    // ---- confirmations -------------------------------------------------------

    /// (7) A call is waiting on a person.
    pub(super) fn begin_confirmation(
        &mut self,
        call_id: String,
        tool: &str,
        kind: String,
        subject: String,
    ) {
        let voice = confirm::may_answer_aloud(&kind, tool, &subject);
        let question = voice.then(|| confirm::question(&kind, &subject));
        self.confirm = Some(Confirm {
            call_id,
            kind,
            subject,
            voice,
            asked: false,
            question: None,
            played_at: None,
            unclear: 0,
        });
        match question {
            Some(question) => {
                let id = self.enqueue(question, Kind::Question);
                if let Some(c) = self.confirm.as_mut() {
                    c.question = Some(id);
                }
            }
            // Only a click can answer it, and the card is on screen.
            None => {
                let line = self.approval_line();
                self.say(line)
            }
        }
    }

    /// Whether a spoken question is out and its answer is awaited.
    pub(super) fn asking(&self) -> bool {
        self.confirm.as_ref().is_some_and(|c| c.voice && c.asked)
    }

    /// The question somebody starting to talk now could be answering: one that
    /// has been out for long enough that it is not what is heard.
    pub(super) fn answerable_question(&self) -> Option<u64> {
        let c = self.confirm.as_ref().filter(|c| c.voice && c.asked)?;
        c.played_at.filter(|at| at.elapsed() >= ANSWER_GRACE)?;
        c.question
    }

    pub(super) fn answer_confirmation(&mut self, answer: ConfirmAnswer) {
        if let Some(c) = self.confirm.take() {
            self.assistant.answer(&c.call_id, answer);
        }
        self.resume_if_paused();
    }

    /// Something that was no answer: ask once more, and then leave it to the
    /// click.
    pub(super) fn ask_again_or_click(&mut self) {
        let Some(c) = self.confirm.as_mut() else { return };
        c.unclear += 1;
        c.asked = false;
        c.played_at = None;
        if c.unclear == 1 {
            let question = confirm::question(&c.kind, &c.subject);
            let id = self.enqueue(question, Kind::Question);
            if let Some(c) = self.confirm.as_mut() {
                c.question = Some(id);
            }
        } else {
            self.fall_back_to_click();
        }
    }

    pub(super) fn fall_back_to_click(&mut self) {
        if let Some(c) = self.confirm.as_mut() {
            c.voice = false;
        }
        let line = self.approval_line();
        self.say(line);
    }

    /// What is said of a question only a click can answer: what it is about,
    /// from its sanitised subject, and where the card is.
    fn approval_line(&self) -> String {
        match &self.confirm {
            Some(c) => confirm::approval_line(self.needs_a_click, &c.kind, &c.subject),
            None => self.needs_a_click.to_string(),
        }
    }

    /// The card was answered where it is drawn, or the call ran or failed
    /// without it: nothing is being waited on.
    pub(super) fn resolve_confirmation(&mut self, call_id: &str) {
        if self.confirm.as_ref().is_some_and(|c| c.call_id == call_id) {
            self.confirm = None;
        }
    }
}
