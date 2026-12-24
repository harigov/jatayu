//! Reading something aloud in full: its text taken a piece at a time, a
//! little ahead of what has been heard.

use super::{Internal, Kind, Part, Session};
use crate::error::{CommandResult, codes};
use crate::listen::ReadAloud;
use crate::speech::listen::{Piece, PieceStream};
use crate::speech::script;
use crate::speech::text::SentenceSplitter;
use futures::StreamExt;
use std::sync::Arc;
use tokio::sync::Semaphore;

/// How many sentences of something being read aloud are known beyond what
/// has played before no more of its text is asked for. Its text is a model's
/// writing as it is read, so somebody who stops after a minute has not paid
/// for the rest of the article -- the reason the Listen player has its own.
pub(super) const READ_AHEAD: usize = 4;

/// Said when what was being read aloud could not be read to the end.
const COULD_NOT_FINISH: &str = "Sorry, I couldn't read the rest of it.";

/// Said when what was to be read aloud could not be read at all, and why is
/// not a sentence meant for a person.
pub(super) const COULD_NOT_READ: &str = "Sorry, I couldn't read that.";

/// Something a turn asked to have read aloud, being read.
///
/// Its text comes from a task of its own, one piece each time the session
/// asks ([`Session::read_on`]), and the session asks only while fewer than
/// [`READ_AHEAD`] of its sentences are waiting to be played. Dropped, the
/// task goes with it.
pub(super) struct Reading {
    id: u64,
    /// Lets the task reading the text take one more piece. `None` until the
    /// text is open.
    more: Option<Arc<Semaphore>>,
    /// A piece has been asked for and has not come.
    asked: bool,
    splitter: SentenceSplitter,
    /// The part of the text the splitter is in: a sentence ends where a part
    /// does.
    part: u32,
    /// Its sentences handed to the narrator and not yet played.
    queued: usize,
    /// No more of the text is coming.
    ended: bool,
    /// Some of it has been handed over to be said.
    read_any: bool,
    /// Its text, for the words the next listening should expect: taken when
    /// the reading ends.
    text: String,
    task: Option<tokio::task::AbortHandle>,
}

impl Reading {
    fn new(id: u64) -> Self {
        Self {
            id,
            more: None,
            asked: false,
            splitter: SentenceSplitter::new(),
            part: 0,
            queued: 0,
            ended: false,
            read_any: false,
            text: String::new(),
            task: None,
        }
    }

    /// All of it has been read.
    fn finished(&self) -> bool {
        self.ended && self.queued == 0
    }
}

impl Drop for Reading {
    fn drop(&mut self) {
        if let Some(task) = self.task.take() {
            task.abort();
        }
    }
}

impl Session {
    // ---- reading aloud -----------------------------------------------------

    /// Remember what has been read aloud so far, before the reading is
    /// dropped: the words just heard are what the next listening should
    /// expect, even when the person interrupts it.
    pub(super) fn remember_reading(&mut self) {
        let Some(mut reading) = self.reading.take() else { return };
        let text = std::mem::take(&mut reading.text);
        if !text.trim().is_empty() {
            self.control.remember(&script::shown(&text));
        }
    }

    /// (11) Start on the next thing the turn asked to have read, if nothing
    /// is being read.
    pub(super) fn read_next(&mut self) {
        if self.reading.is_none()
            && let Some(what) = self.to_read.pop_front()
        {
            self.start_reading(what);
        }
    }

    /// (11) Open what a turn asked to have read aloud. Its text may take a
    /// moment -- an article fetched, a model asked -- so it is opened on a
    /// task of its own, and the reply plays meanwhile.
    fn start_reading(&mut self, what: ReadAloud) {
        if self.stopping {
            return;
        }
        let id = self.next_reading;
        self.next_reading += 1;
        let opening = self.assistant.open_reading(what);
        let tx = self.tx.clone();
        let mut reading = Reading::new(id);
        reading.task = Some(
            tokio::spawn(async move {
                let result = opening.await;
                let _ = tx.send(Internal::ReadingOpened { reading: id, result });
            })
            .abort_handle(),
        );
        self.reading = Some(reading);
    }

    pub(super) fn on_reading_opened(&mut self, id: u64, result: CommandResult<PieceStream>) {
        let Some(reading) = self.reading.as_mut().filter(|r| r.id == id) else { return };
        let mut pieces = match result {
            Ok(pieces) => pieces,
            Err(e) => {
                // Said, since they asked for it out loud: in its own words
                // when those are meant for a person ("There is nothing in
                // this email to read."), and plainly when they are not.
                self.reading = None;
                self.trouble(Part::Reading, e.message.clone());
                let said = if e.code == codes::INVALID { e.message } else { COULD_NOT_READ.into() };
                self.say(said);
                self.read_next();
                return;
            }
        };
        // One piece for every permit: the session hands them out as it wants
        // more, so nothing is written far ahead of what is heard.
        let more = Arc::new(Semaphore::new(0));
        let permits = more.clone();
        let tx = self.tx.clone();
        reading.more = Some(more);
        reading.task = Some(
            tokio::spawn(async move {
                loop {
                    let Ok(permit) = permits.acquire().await else { return };
                    permit.forget();
                    let piece = pieces.next().await;
                    let last = !matches!(piece, Some(Ok(_)));
                    if tx.send(Internal::ReadingPiece { reading: id, piece }).is_err() || last {
                        return;
                    }
                }
            })
            .abort_handle(),
        );
        self.read_on();
    }

    pub(super) fn on_reading_piece(&mut self, id: u64, piece: Option<CommandResult<Piece>>) {
        let Some(reading) = self.reading.as_mut().filter(|r| r.id == id) else { return };
        reading.asked = false;
        let mut said = Vec::new();
        let mut failed = None;
        match piece {
            Some(Ok(piece)) => {
                if piece.part != reading.part {
                    said.extend(reading.splitter.finish());
                    reading.splitter = SentenceSplitter::new();
                    reading.part = piece.part;
                }
                said.extend(reading.splitter.push(&script::inert(&piece.text)));
            }
            Some(Err(e)) => {
                said.extend(reading.splitter.finish());
                reading.ended = true;
                failed = Some(e.message);
            }
            None => {
                said.extend(reading.splitter.finish());
                reading.ended = true;
            }
        }
        reading.text.push_str(&said.join(" "));
        reading.text.push(' ');
        for sentence in said {
            let text = sentence.trim().to_string();
            if text.is_empty() {
                continue;
            }
            if let Some(reading) = self.reading.as_mut() {
                reading.queued += 1;
                reading.read_any = true;
            }
            self.enqueue(text, Kind::Reading);
        }
        if self.reading.as_ref().is_some_and(|r| r.ended) {
            self.narrator.flush();
        }
        if let Some(message) = failed {
            let any = self.reading.as_ref().is_some_and(|r| r.read_any);
            self.trouble(Part::Reading, message);
            self.say(if any { COULD_NOT_FINISH } else { COULD_NOT_READ }.to_string());
        }
        self.read_on();
    }

    /// One sentence of what is being read has played, or could not be said.
    pub(super) fn read_one(&mut self) {
        if let Some(reading) = self.reading.as_mut() {
            reading.queued = reading.queued.saturating_sub(1);
        }
        self.read_on();
    }

    /// Ask for more of what is being read, if little enough of it is waiting
    /// to be played; let it go once all of it has been.
    fn read_on(&mut self) {
        let Some(reading) = self.reading.as_mut() else { return };
        if reading.finished() {
            self.remember_reading();
            self.read_next();
            return;
        }
        if reading.ended || reading.asked || reading.queued >= READ_AHEAD {
            return;
        }
        if let Some(more) = &reading.more {
            reading.asked = true;
            more.add_permits(1);
        }
    }
}
