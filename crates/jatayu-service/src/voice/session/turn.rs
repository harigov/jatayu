//! A turn: starting it, hearing what it says as it says it, finishing it, and
//! cutting it off when it is talked over.

use super::stages::{Heard, Stages};
use super::{Internal, Part, Said, Session, Timed};
use crate::agent::{AgentEvent, Sink};
use crate::error::{CommandError, CommandResult, codes};
use crate::speech::script;
use crate::speech::text::SentenceSplitter;
use crate::voice::phrases::Errand;
use crate::voice::{TurnOutcome, VoiceEvent};
use std::cell::Cell;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;
use tokio::time::Instant;

/// How long rewriting a stored reply may take before the session carries on
/// without it.
const CUT_TIMEOUT: Duration = Duration::from_secs(5);

/// Said when a turn fails.
pub(super) const SORRY: &str = "Sorry, that didn't work.";

/// How many recent things the person said are kept to give the decision model
/// something to read a follow-up against.
const RECENT_PROMPTS: usize = 3;

thread_local! {
    /// What [`spoken_confidence`] says: set only around a session's call to
    /// [`VoiceAssistant::turn`](crate::voice::VoiceAssistant::turn), on the thread making it.
    static STARTING_CONFIDENCE: Cell<Option<f32>> = const { Cell::new(None) };
}

/// How sure the recogniser was of the words a session is starting a turn on,
/// for the assistant to put on that turn (`Turn::spoken_confidence`, which
/// the heard-right check reads before the person's words are passed on to a
/// helper without a yes -- see `crate::notices::relay`).
///
/// It says so only for the length of the session's call to
/// [`VoiceAssistant::turn`](crate::voice::VoiceAssistant::turn), on that thread,
/// so it must be read in that call and not in the future the call returns; `None`
/// at any other time and on any other thread, which reads as not known. It
/// travels beside the call rather than in it because `turn`'s arguments carry no
/// figure, and every assistant and fake would otherwise have to change for
/// something only the real one reads.
pub(crate) fn spoken_confidence() -> Option<f32> {
    STARTING_CONFIDENCE.get()
}

/// Run `start` -- one call to
/// [`VoiceAssistant::turn`](crate::voice::VoiceAssistant::turn) -- with
/// [`spoken_confidence`] saying `confidence`, then put back what it said before,
/// panic or not.
pub(super) fn with_spoken_confidence<R>(confidence: Option<f32>, start: impl FnOnce() -> R) -> R {
    struct Restore(Option<f32>);
    impl Drop for Restore {
        fn drop(&mut self) {
            STARTING_CONFIDENCE.set(self.0);
        }
    }
    let _restore = Restore(STARTING_CONFIDENCE.replace(confidence));
    start()
}

/// What a turn has done, as far as speech is concerned.
pub(super) struct TurnState {
    pub(super) id: u64,
    /// The assistant's stored reply, from [`AgentEvent::Started`].
    message_id: Option<String>,
    /// The reply's words as they have streamed, for what the next listening
    /// expects: taken when the turn ends. Replaced on a retry, as the
    /// splitter's are.
    reply_text: String,
    pub(super) splitter: SentenceSplitter,
    /// The splitter has been told the reply is over, so its tail is a
    /// sentence like any other.
    pub(super) flushed: bool,
    /// The turn's own last word has come back: nothing more will happen.
    pub(super) done: bool,
    /// Somebody talked over it or stopped it, and its events no longer speak.
    pub(super) cancelling: bool,
    /// The cancel reached a running turn. A turn only just begun has not
    /// registered yet, and is asked again when it has.
    pub(super) cancel_landed: bool,
    /// It failed, and the person has been told.
    pub(super) failed: bool,
    /// When it began.
    began: Instant,
    /// Something of it has been queued to be said: a phrase, a sentence of
    /// the reply, a question.
    pub(super) spoken: bool,
    /// When the last thing of its was queued to be made into speech, for the
    /// working sound while the voice makes it.
    pub(super) queued_at: Option<Instant>,
    /// The task asking the decision model which kind of work this is, aborted
    /// once the turn is over so a late answer is not waited for.
    decision_task: Option<tokio::task::AbortHandle>,
    /// (6) Until when the working sound holds off for it while it has said
    /// nothing: the moment its first few words were due, which come first.
    pub(super) quiet_until: Option<Instant>,
    /// (6) A few words to say at a moment, if nothing has made them
    /// unnecessary by then: for a first wait, for a tool expected to be quick
    /// that has run over, or for the provider being asked again.
    pub(super) due: Option<(Instant, Errand)>,
    /// What is being timed ([`crate::voice::timing`]), and since when: its first
    /// words, or the model's next words after its tools.
    pub(super) timing: Option<(Instant, Timed)>,
    /// Its tools running now, by call id: which, and since when.
    pub(super) tools: HashMap<String, (String, Instant)>,
    /// The calls that have begun to be written and have not started, by id:
    /// a tool is given its words when the first of the two is heard of.
    preparing: Vec<String>,
    /// The last sign of it getting anywhere: its start, anything it wrote, a
    /// tool begun or done.
    pub(super) progress: Instant,
    /// When it may next be said to be slow, at the soonest.
    pub(super) slow_not_before: Option<Instant>,
    /// Its provider failing has been spoken of, or was going to be.
    pub(super) said_retry: bool,
    /// Phrases said for it, at most [`MAX_PHRASES`](super::filler::MAX_PHRASES).
    pub(super) phrases: u8,
    /// Sentences of the reply handed to the transport, and how many of them
    /// have played.
    pub(super) reply_total: usize,
    pub(super) reply_played: usize,
    /// What of the reply has played, in order.
    pub(super) heard: Vec<String>,
    /// The stored reply has been put right, or there was nothing to put
    /// right.
    cut: bool,
    /// Every sentence of the reply has played, and the interface was told.
    heard_whole: bool,
    /// When it got to each stage, for the log.
    pub(super) stages: Stages,
}

impl TurnState {
    pub(super) fn new(id: u64, heard: Heard) -> Self {
        let mut splitter = SentenceSplitter::new();
        splitter.open_early();
        Self {
            id,
            message_id: None,
            reply_text: String::new(),
            splitter,
            flushed: false,
            done: false,
            cancelling: false,
            cancel_landed: false,
            failed: false,
            began: Instant::now(),
            spoken: false,
            queued_at: None,
            decision_task: None,
            quiet_until: None,
            due: None,
            timing: Some((Instant::now(), Timed::FirstWords)),
            tools: HashMap::new(),
            preparing: Vec::new(),
            progress: Instant::now(),
            slow_not_before: None,
            said_retry: false,
            phrases: 0,
            reply_total: 0,
            reply_played: 0,
            heard: Vec::new(),
            cut: false,
            heard_whole: false,
            stages: Stages::new(id, heard),
        }
    }

    /// Whether some of the reply was not heard. A tail the splitter was still
    /// holding when the turn was stopped is part of it, so it is asked for
    /// here, once.
    pub(super) fn unheard(&mut self) -> bool {
        if !self.flushed {
            self.flushed = true;
            if let Some(tail) = self.splitter.finish()
                && !tail.trim().is_empty()
            {
                self.reply_total += 1;
            }
        }
        self.reply_total > self.reply_played
    }
}

impl Drop for TurnState {
    /// A turn that is dropped with the session, without `on_turn_done` having
    /// run, still cancels the decision model request it started; and one nobody
    /// heard the reply of says in the log how far it got.
    fn drop(&mut self) {
        if let Some(task) = self.decision_task.take() {
            task.abort();
        }
        self.stages.write();
    }
}

impl Session {
    /// (4) Talking over it, or stopping it: throw away what is queued, stop the
    /// turn, and -- once the turn has ended, so that nothing it writes lands
    /// after -- put the stored reply right and begin on `prompt`, if there
    /// is one.
    ///
    /// Words that arrive while that is still going on replace the one held
    /// prompt; a stop word drops it.
    pub(super) async fn interrupt(&mut self, prompt: Option<Said>) {
        let running = self.turn.as_ref().is_some_and(|t| !t.done);
        let active = running || self.audio_outstanding();
        self.pending_prompt = prompt;
        // Whatever was being read aloud is over: they said stop, or moved on.
        self.remember_reading();
        self.to_read.clear();
        if self.audio_outstanding() || self.paused {
            self.clear_audio();
        }
        self.confirm = None;
        if running {
            if let Some(t) = self.turn.as_mut()
                && !t.cancelling
            {
                t.cancelling = true;
                t.cancel_landed = self.assistant.cancel();
            }
            // Carried on by `on_turn_done`.
            return;
        }
        if active {
            self.cut_reply().await;
        }
        if let Some(prompt) = self.pending_prompt.take() {
            self.start_turn(prompt);
        }
    }

    // ---- turns -------------------------------------------------------------

    /// (2) Run a turn on `prompt`. The words are announced only now, as the
    /// turn really begins, so the thread never shows a yes or no, or a stop
    /// word, as a message.
    pub(super) fn start_turn(&mut self, said: Said) {
        if self.stopping {
            return;
        }
        self.control.remember(&said.text);
        self.emit(VoiceEvent::Heard { text: said.text.clone() });
        let id = self.next_turn;
        self.next_turn += 1;
        let recent = self.recent_prompts.iter().cloned().collect::<Vec<_>>().join(" | ");
        self.recent_prompts.push_back(said.text.clone());
        while self.recent_prompts.len() > RECENT_PROMPTS {
            self.recent_prompts.pop_front();
        }
        let mut turn = TurnState::new(id, said.heard);
        // 6. When a few words are said for it, if it has nothing to say by
        // then; the working sound waits for them.
        if let Some(after) = self.first_filler_after() {
            let at = turn.began + after;
            turn.quiet_until = Some(at);
            turn.due = Some((at, Errand::Thinking));
            // 6. Ask a decision model, when there is one, what kind of work
            // the request needs, so the words that come fit it. Asked now,
            // while the wait is still ahead, so the answer is ready by the
            // moment the words are due; if it is late or fails, the
            // phrasebook deals a thinking phrase as before.
            let wait = self.pacing.first_words() + self.making_first_sentence();
            let decision = self.assistant.choose_errand(said.text.clone(), recent, wait);
            let tx = self.tx.clone();
            let task = tokio::spawn(async move {
                let errand = decision.await;
                let _ = tx.send(Internal::PhraseChosen { turn: id, errand });
            });
            turn.decision_task = Some(task.abort_handle());
        }
        self.turn = Some(turn);
        self.confirm = None;
        self.remember_reading();
        self.to_read.clear();
        // 10. They had more to say after all.
        self.ending = false;

        let events = self.tx.clone();
        let sink: Sink = Arc::new(move |event| {
            let _ = events.send(Internal::Agent { turn: id, event });
        });
        let screen = self.screen.clone();
        let turn = with_spoken_confidence(said.confidence, || {
            self.assistant.turn(said.text, said.clear, screen, sink)
        });
        let tx = self.tx.clone();
        tokio::spawn(async move {
            // A turn that panics must still be a turn that ended, or the
            // session would wait on it for ever.
            let result = match tokio::spawn(turn).await {
                Ok(result) => result,
                Err(e) => Err(CommandError::new(codes::PANIC, format!("the turn failed: {e}"))),
            };
            let _ = tx.send(Internal::TurnDone { turn: id, result });
        });
    }

    pub(super) async fn on_turn_done(&mut self, turn: u64, result: CommandResult<TurnOutcome>) {
        let Some(t) = self.turn.as_mut().filter(|t| t.id == turn) else { return };
        t.done = true;
        if let Some(task) = t.decision_task.take() {
            task.abort();
        }
        let cancelling = t.cancelling;
        // Whatever the turn said is all it will say.
        self.narrator.flush();
        let failed_already = t.failed;
        let reply_text = if cancelling {
            t.reply_text.clear();
            t.heard.join(" ")
        } else {
            std::mem::take(&mut t.reply_text)
        };
        if !reply_text.trim().is_empty() {
            self.control.remember(&script::shown(&reply_text));
        }
        self.confirm = None;
        // 10. A turn talked over is not a goodbye that was heard.
        if !cancelling && matches!(&result, Ok(outcome) if outcome.ended_voice) {
            self.ending = true;
        }
        // 17. The microphone is handed over: from here, what is said is typed.
        // Not by a turn that was talked over -- they have moved on -- nor by
        // one that said goodbye.
        if !cancelling
            && matches!(&result, Ok(outcome) if outcome.dictate && !outcome.ended_voice)
            && self.dictation.is_none()
        {
            self.begin_dictation();
        }
        // 11. What it was asked to read aloud is read after its reply -- not
        // for a turn somebody talked over, who has moved on.
        if !cancelling && let Ok(outcome) = &result {
            self.to_read.extend(outcome.read_aloud.iter().cloned());
            self.read_next();
        }
        // A turn that returns an error is a turn that failed, whether or not
        // it said so first.
        if let Err(e) = result
            && !cancelling
            && !failed_already
        {
            // It may have failed before it said anything, and the reply the
            // thread opened for it is waiting to hear how it ended -- after
            // whatever of it the screen has not been shown yet.
            self.show(turn, &AgentEvent::Failed { message: e.message.clone() });
            self.turn_failed(e.message);
        }
        // Nothing more of it is shown: a turn talked over ends with what was
        // heard of it (`ReplyCut`), not with what it was holding back.
        self.shown.remove(&turn);
        if cancelling {
            self.cut_reply().await;
            if let Some(prompt) = self.pending_prompt.take() {
                self.start_turn(prompt);
            }
        }
    }

    /// (3) Tell the interface once every sentence of the reply has played:
    /// it was heard whole, whatever is read aloud after it.
    pub(super) fn heard_whole(&mut self) {
        let Some(t) = self.turn.as_mut() else { return };
        if t.heard_whole || t.cancelling || !t.flushed || t.reply_played < t.reply_total {
            return;
        }
        let Some(message_id) = t.message_id.clone() else { return };
        t.heard_whole = true;
        self.emit(VoiceEvent::ReplyHeard { message_id });
    }

    /// (8) Say so, and carry on.
    fn turn_failed(&mut self, message: String) {
        if let Some(t) = self.turn.as_mut() {
            t.failed = true;
        }
        self.trouble(Part::Turn, message);
        self.say(SORRY.to_string());
    }

    /// (5) If some of the reply was not heard, make the stored one read what
    /// was. The model's memory of the conversation then matches the person's.
    /// Not before the turn has ended, which is why it is only ever called
    /// once the turn is done.
    pub(super) async fn cut_reply(&mut self) {
        let Some(t) = self.turn.as_mut() else { return };
        if t.cut {
            return;
        }
        t.cut = true;
        let Some(message_id) = t.message_id.clone() else { return };
        if !t.unheard() {
            return;
        }
        let heard = t.heard.join(" ");
        let kept = self.assistant.keep_heard(message_id.clone(), heard.clone());
        match tokio::time::timeout(CUT_TIMEOUT, kept).await {
            Ok(Ok(())) => self.emit(VoiceEvent::ReplyCut { message_id, text: heard }),
            Ok(Err(e)) => self.trouble(Part::Keeping, e.message),
            Err(_) => {
                self.trouble(Part::Keeping, "The reply could not be updated to what was heard.")
            }
        }
    }

    // ---- the turn's events ---------------------------------------------------

    /// 2, 3, 6, 7 and 8: what a turn says, as it says it.
    pub(super) fn on_agent(&mut self, turn: u64, event: AgentEvent) {
        // The screen sees everything, whether or not it is spoken -- the
        // reply without its marks.
        self.show(turn, &event);
        let Some(t) = self.turn.as_mut().filter(|t| t.id == turn) else { return };
        if let AgentEvent::Started { message_id } = &event {
            t.message_id.get_or_insert_with(|| message_id.clone());
            // A turn stopped before it had registered cannot be cancelled;
            // asked again, now that it has.
            if t.cancelling && !t.cancel_landed {
                t.cancel_landed = self.assistant.cancel();
            }
        }
        if t.cancelling {
            return;
        }
        let now = Instant::now();
        match event {
            AgentEvent::Delta { text } => {
                // 6. Its words are coming: the wait is nearly over, and
                // nothing need be said for it. Kept whole for the words the
                // next listening should expect.
                if !text.trim().is_empty() {
                    t.due = None;
                    t.progress = now;
                    t.stages.wrote();
                }
                t.reply_text.push_str(&text);
                for sentence in t.splitter.push(&text) {
                    self.enqueue_reply(sentence);
                }
            }
            // Nothing is said twice: the splitter hands out only what it has
            // not already.
            AgentEvent::Retrying { text } => {
                // 6. The provider failed and is being asked again: said, once,
                // if the answer does not come at once.
                t.progress = now;
                t.reply_text = text.clone();
                if !t.said_retry
                    && let Some(grace) = self.pacing.retry_grace
                {
                    t.due = Some((now + grace, Errand::Retrying));
                }
                for sentence in t.splitter.replace(&text) {
                    self.enqueue_reply(sentence);
                }
            }
            AgentEvent::Finished { .. } => {
                let tail = t.splitter.finish();
                t.flushed = true;
                t.due = None;
                self.confirm = None;
                if let Some(tail) = tail {
                    self.enqueue_reply(tail);
                }
                self.narrator.flush();
                self.heard_whole();
            }
            AgentEvent::Failed { message } => {
                t.due = None;
                t.timing = None;
                self.confirm = None;
                self.turn_failed(message);
            }
            // 6. Something is about to take a while: a few words for it, if
            // this is a moment for them -- after whatever the model wrote
            // before the call, which is a moment for its own. A tool is
            // heard of twice, as its call is written and as it starts, or
            // only as it starts: its words are for whichever comes first.
            //
            // Not if this was no moment for words: they may be one as it
            // starts.
            AgentEvent::ToolPreparing { call_id, name } => {
                t.progress = now;
                t.stages.called();
                self.something_to_say();
                self.text_before_a_tool();
                if self.tool_phrase(&name)
                    && let Some(t) = self.turn.as_mut()
                {
                    t.preparing.push(call_id);
                }
            }
            AgentEvent::ToolStarted { call_id, name, .. } => {
                t.progress = now;
                t.tools.insert(call_id.clone(), (name.clone(), now));
                t.stages.tool_began();
                let prepared = match t.preparing.iter().position(|id| *id == call_id) {
                    Some(at) => {
                        t.preparing.remove(at);
                        true
                    }
                    None => false,
                };
                self.resolve_confirmation(&call_id);
                self.something_to_say();
                self.text_before_a_tool();
                if !prepared {
                    self.tool_phrase(&name);
                }
            }
            AgentEvent::ToolFinished { call_id, .. } => {
                t.progress = now;
                if let Some((name, started)) = t.tools.remove(&call_id)
                    && self.pacing.timed()
                {
                    crate::voice::timing::note_tool(&name, now.duration_since(started));
                }
                // The last of a round of tools: the model reads what they
                // found, and how long that takes is timed.
                if t.tools.is_empty() {
                    t.timing = Some((now, Timed::Step));
                    t.stages.tool_ended();
                }
                self.resolve_confirmation(&call_id);
            }
            AgentEvent::ConfirmationRequired { call_id, name, subject, kind, .. } => {
                // What follows waits on the person, and is not the model's.
                self.something_to_say();
                self.begin_confirmation(call_id, &name, kind, subject);
            }
            // Reasoning is the model at work: a sign it is getting somewhere,
            // and that asking it again has worked -- but nothing to say.
            AgentEvent::Thinking { .. } => {
                t.progress = now;
                if t.due.is_some_and(|(_, errand)| errand == Errand::Retrying) {
                    t.due = None;
                }
            }
            AgentEvent::Started { .. } => {}
        }
    }

    /// Tell the screen about `event`, from turn `turn`. The reply's text is
    /// shown as [`script::shown`] has it, a piece at a time: a mark is held
    /// back until it closes, and whatever is held is let go before the turn
    /// is said to be over.
    fn show(&mut self, turn: u64, event: &AgentEvent) {
        let shown = self.shown.entry(turn).or_default();
        let event = match event {
            AgentEvent::Delta { text } => {
                let text = shown.push(text);
                if text.is_empty() {
                    return;
                }
                AgentEvent::Delta { text }
            }
            AgentEvent::Retrying { text } => AgentEvent::Retrying { text: shown.replace(text) },
            AgentEvent::Finished { .. } | AgentEvent::Failed { .. } => {
                let rest = shown.finish();
                self.shown.remove(&turn);
                if !rest.is_empty() {
                    self.emit(VoiceEvent::Agent { event: AgentEvent::Delta { text: rest } });
                }
                event.clone()
            }
            other => other.clone(),
        };
        self.emit(VoiceEvent::Agent { event });
    }
}
