//! Typing what is said: a dictation, from the turn that asks for one to the
//! last stretch typed.

use super::{Internal, Part, Session};
use crate::voice::VoiceEvent;
use crate::voice::phrases::{self as text, Errand};
use std::collections::VecDeque;

/// Said when what was dictated could not be typed. What went wrong is
/// reported, in the assistant's own words, as a [`VoiceEvent::Trouble`].
pub(super) const SORRY_TYPING: &str = "Sorry, I couldn't type that.";

/// A dictation under way: what is said is typed, a stretch at a time.
///
/// Each utterance is made into the text to type when it is heard
/// ([`text::dictated`]), which is when it is known whether the one before it
/// ended a line, and is then typed strictly after the one before it, one at a
/// time -- a second typed before the first had landed would arrive in front of
/// it. What is waiting is typed even once the person has said they are done:
/// it was said before.
pub(super) struct Dictation {
    id: u64,
    /// What is still to be typed, in order.
    queue: VecDeque<String>,
    /// A stretch is being typed now.
    typing: bool,
    /// What was last said, and so what comes next, carries on from it on the
    /// same line: it did not end in a line break. False before anything is
    /// said, when the cursor is taken to be at the start of a line.
    continues_line: bool,
    /// The person has said it is over -- or the conversation is -- and what
    /// happens once all that was said has been typed. While this is set
    /// nothing more is dictated: what is heard is heard as it is anywhere.
    then: Option<AfterDictation>,
}

/// What follows the last of a dictation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AfterDictation {
    /// They said so: say that it is done.
    Say,
    /// They said goodbye in the middle of it: it ends without a word of its
    /// own, and the conversation ends too.
    Close,
}

impl Session {
    // ---- dictation -------------------------------------------------------------

    /// (17) Whether what is said is being typed, and nobody has said it is
    /// over.
    pub(super) fn dictating(&self) -> bool {
        self.dictation.as_ref().is_some_and(|d| d.then.is_none())
    }

    /// (17) The turn asked for a dictation, and its reply is on its way: from
    /// here nothing begins a turn. The reply ("Go ahead.") may still be
    /// playing, and what comes back of it is checked like anything else.
    pub(super) fn begin_dictation(&mut self) {
        let id = self.next_dictation;
        self.next_dictation += 1;
        self.dictation = Some(Dictation {
            id,
            queue: VecDeque::new(),
            typing: false,
            continues_line: false,
            then: None,
        });
        self.emit(VoiceEvent::Dictation { active: true });
    }

    /// (17) What was said, while dictating: the end of it, or more of it.
    ///
    /// Ending it by saying so is what "that's all" and "I'm done" do before
    /// they are goodbyes, and a goodbye that is not also that ("bye", "talk
    /// to you later"), or that has one with it ("that's all, bye"), ends
    /// both. A stop word ends it too: it is what they
    /// say to anything they want over with.
    pub(super) async fn on_dictation(&mut self, text: String) {
        if text::is_end_of_dictation(&text) && text::has_goodbye(&text) {
            // "That's all, bye": both. Typed up to, and then the conversation
            // ends, without a word about it being typed.
            self.end_dictation(AfterDictation::Close).await;
        } else if text::is_end_of_dictation(&text) || text::is_stop_word(&text) {
            self.hush().await;
            self.end_dictation(AfterDictation::Say).await;
        } else if text::is_closing(&text) {
            self.end_dictation(AfterDictation::Close).await;
        } else {
            self.control.remember(&text);
            let continues_line = self.dictation.as_ref().is_some_and(|d| d.continues_line);
            let Some(typed) = text::dictated(&text, continues_line) else {
                self.resume_if_paused();
                return;
            };
            // Said over what is playing: it is theirs that is wanted now.
            self.hush().await;
            if let Some(d) = self.dictation.as_mut() {
                // Known now, not when it has been typed: the next thing said
                // may be heard before this has landed.
                d.continues_line = !typed.ends_with(['\n', '\r']);
                d.queue.push_back(typed);
            }
            self.settle_dictation().await;
        }
    }

    /// (17) Whatever of ours is playing or held is let go: they are talking,
    /// and it was not that they wanted to hear.
    async fn hush(&mut self) {
        if self.audio_outstanding() || self.paused {
            self.clear_audio();
            self.cut_reply().await;
        }
    }

    /// (17) It is over, once what was said before is typed.
    async fn end_dictation(&mut self, then: AfterDictation) {
        if let Some(d) = self.dictation.as_mut()
            && d.then.is_none()
        {
            d.then = Some(then);
        }
        self.settle_dictation().await;
    }

    /// (17) Type the next stretch, if none is being typed; if there is none to
    /// type and it has been said to be over, end it.
    async fn settle_dictation(&mut self) {
        let Some(d) = self.dictation.as_mut() else { return };
        if d.typing {
            return;
        }
        if let Some(text) = d.queue.pop_front() {
            d.typing = true;
            let id = d.id;
            let typing = self.assistant.type_text(text.clone());
            let tx = self.tx.clone();
            tokio::spawn(async move {
                // Typing that panics must still be typing that ended, or the
                // dictation would wait on it for ever.
                let result = match tokio::spawn(typing).await {
                    Ok(result) => result,
                    Err(_) => Err("Typing failed.".to_string()),
                };
                let _ = tx.send(Internal::Typed { dictation: id, text, result });
            });
            return;
        }
        let Some(then) = d.then else { return };
        self.dictation = None;
        self.emit(VoiceEvent::Dictation { active: false });
        match then {
            AfterDictation::Say => {
                // Not over a turn that has begun since: it has its own words.
                if !self.ending && self.turn.as_ref().is_none_or(|t| t.done) {
                    let phrase = self.phrasebook.deal(Errand::Typed);
                    self.say(phrase.to_string());
                }
            }
            AfterDictation::Close => self.close_by_voice().await,
        }
    }

    /// (17) A stretch has been typed -- or could not be, and then nothing
    /// more is: what was waiting is dropped, the person is told, and it is over.
    pub(super) async fn on_typed(
        &mut self,
        dictation: u64,
        text: String,
        result: Result<(), String>,
    ) {
        let Some(d) = self.dictation.as_mut().filter(|d| d.id == dictation) else { return };
        d.typing = false;
        match result {
            Ok(()) => {
                self.emit(VoiceEvent::Typed { text });
                self.settle_dictation().await;
            }
            Err(message) => {
                let then = d.then;
                self.dictation = None;
                self.trouble(Part::Typing, message);
                self.say(SORRY_TYPING.to_string());
                self.emit(VoiceEvent::Dictation { active: false });
                // They had said goodbye: that stands.
                if then == Some(AfterDictation::Close) {
                    self.close_by_voice().await;
                }
            }
        }
    }
}
