//! Going to a place on their computer by name: "find Nick on Slack", "switch
//! to the browser workspace on Paseo", "the message box", "back".
//!
//! How a place is found and what may never be done on the way is
//! [`jatayu_core::going`]'s, and the desktop app's hands and eyes do it
//! (`crates/jatayu-app/src/going`). This is what lies between that and the
//! person: what the desk is asked and answers ([`Ask`], [`Answer`]), the tools
//! the assistant has for it ([`tools`]), what is put to them first
//! ([`judge`]), going without asking a model where no model is needed
//! ([`at_once`]), and finding out how an application is used ([`learn`]).
//! `docs/plans/going-places.md` has the whole design.

pub(crate) mod at_once;
pub(crate) mod judge;
pub(crate) mod learn;
pub mod tools;

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use jatayu_core::ConversationId;
use jatayu_core::going::{AppMap, Arrived, Claim, Going, Line, Looked, Standing, Went, names};
use serde::{Deserialize, Serialize};

/// What a [`Desk`](super::Desk) is asked about places. One call, since the
/// whole of it crosses the desk link.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Ask {
    /// Go there. Answers [`Answer::Went`].
    Go { going: Going },
    /// What is in front, and whether it is where they last went. Answers
    /// [`Answer::Standing`].
    Standing,
    /// Press Enter in this window, as [`Standing::window`] named it. Answers
    /// [`Answer::Sent`].
    Send { window: String },
    /// They said this application may be gone about in, and its window looked
    /// at: bring it forward and look. Answers [`Answer::View`], or
    /// [`Answer::Went`] when it is not open.
    Look { app: String },
    /// Keep what was found out about it: what its window shows, when it was
    /// looked at, and what its shortcuts are said to be. Answers
    /// [`Answer::Map`].
    Learn {
        id: String,
        #[serde(default)]
        looked: Option<Looked>,
        claims: Vec<Claim>,
    },
    /// They said these shortcuts may be used. Answers [`Answer::Map`].
    AllowKeys { id: String, shown: Vec<Claim> },
    /// Everything known. Answers [`Answer::Maps`].
    Maps,
    /// Forget an application, and the leave to go about in it. Answers
    /// [`Answer::Done`].
    Forget { id: String },
    /// Answers [`Answer::Open`].
    Windows,
}

/// What it answers.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Answer {
    Went {
        went: Went,
    },
    Standing {
        standing: Standing,
    },
    /// Whether what was written there has gone. `None` when that cannot be
    /// told.
    Sent {
        gone: Option<bool>,
    },
    View {
        view: View,
    },
    Map {
        map: AppMap,
    },
    Maps {
        maps: Vec<AppMap>,
    },
    /// The applications with a window open, and whether what reads the words
    /// on the screen has been downloaded.
    Open {
        apps: Vec<String>,
        reads: bool,
    },
    Done,
}

/// An application's window, as it was looked at to learn it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct View {
    /// The application, as the system names it and as people do.
    pub id: String,
    pub app: String,
    pub title: String,
    /// The window alone, as a JPEG in base64, and its size in pixels.
    pub jpeg: String,
    pub width: u32,
    pub height: u32,
    /// Its size in the desktop's units, which `lines` are in.
    pub size: (f32, f32),
    pub lines: Vec<Line>,
}

/// An answer that is not one to what was asked.
pub(crate) const ODD: &str = "That computer answered something else than it was asked.";

// ---- what a conversation is in the middle of ---------------------------------

/// How long a choice between names is waited for, and shortcuts that were
/// shown are remembered.
const WAITS: Duration = Duration::from_secs(10 * 60);

/// What each conversation was last told about places. In memory only.
#[derive(Default)]
pub struct Places {
    held: Mutex<HashMap<ConversationId, Held>>,
}

#[derive(Default)]
struct Held {
    offered: Option<Offered>,
    /// They have said something since those were offered.
    answered: bool,
    shown: Option<Shown>,
    /// Where it last arrived, until they were told it is no longer in front.
    arrived: Option<Arrived>,
    /// The window Enter may be pressed in.
    sending: Option<String>,
    /// Where it could not get to a moment ago, and why: not tried again in the
    /// same turn.
    failed: Option<(Going, String)>,
    at: Option<Instant>,
}

/// Names that were put to them to choose between.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Offered {
    /// What they said.
    pub says: String,
    /// The application they are in. `None` for windows, by title.
    pub app: Option<String>,
    pub names: Vec<String>,
    /// They are all called just that, and it is the number that tells them
    /// apart.
    pub same: bool,
    /// None has been chosen yet.
    pub open: bool,
}

/// The shortcuts a question listed, and the application they are of.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Shown {
    pub id: String,
    pub app: String,
    pub keys: Vec<Claim>,
}

impl Places {
    fn with<T>(&self, conversation: ConversationId, f: impl FnOnce(&mut Held) -> T) -> T {
        let mut held = self.held.lock().unwrap_or_else(|e| e.into_inner());
        held.retain(|_, h| h.at.is_some_and(|at| at.elapsed() < WAITS));
        let mine = held.entry(conversation).or_default();
        mine.at = Some(Instant::now());
        f(mine)
    }

    /// The names in it were read off the screen.
    pub(crate) fn on_lock(&self) {
        self.held.lock().unwrap_or_else(|e| e.into_inner()).clear();
    }

    pub(crate) fn offer(&self, conversation: ConversationId, offered: Offered) {
        self.with(conversation, |h| {
            h.offered = Some(offered);
            h.answered = false;
        });
    }

    /// A turn of the person's own begins: what it does may be their answer to
    /// "which one?". Until then no name that was offered is one they chose. And
    /// what could not be got to before is tried again.
    pub(crate) fn spoken_to(&self, conversation: ConversationId) {
        self.with(conversation, |h| (h.answered, h.failed) = (true, None));
    }

    /// What was put to them to choose between, once they have answered.
    pub(crate) fn chosen_from(&self, conversation: ConversationId) -> Option<Offered> {
        self.with(conversation, |h| h.offered.clone().filter(|_| h.answered))
    }

    pub(crate) fn offered(&self, conversation: ConversationId) -> Option<Offered> {
        self.with(conversation, |h| h.offered.clone())
    }

    /// It arrived: a choice that was open is made. What it was between is kept,
    /// for "no, the other one".
    pub(crate) fn arrived(&self, conversation: ConversationId, at: Arrived) {
        self.with(conversation, |h| {
            if let Some(offered) = &mut h.offered {
                offered.open = false;
            }
            h.arrived = Some(at);
        });
    }

    pub(crate) fn last(&self, conversation: ConversationId) -> Option<Arrived> {
        self.with(conversation, |h| h.arrived.clone())
    }

    pub(crate) fn left(&self, conversation: ConversationId) {
        self.with(conversation, |h| h.arrived = None);
    }

    pub(crate) fn failed(&self, conversation: ConversationId, going: Going, why: String) {
        self.with(conversation, |h| h.failed = Some((going, why)));
    }

    /// Why it could not get there, when that is what was just tried.
    pub(crate) fn take_failed(
        &self,
        conversation: ConversationId,
        going: &Going,
    ) -> Option<String> {
        self.with(conversation, |h| h.failed.take())
            .filter(|(tried, _)| same_place(tried, going))
            .map(|(_, why)| why)
    }

    /// Enter may be pressed in `window`, once.
    pub(crate) fn may_send(&self, conversation: ConversationId, window: String) {
        self.with(conversation, |h| h.sending = Some(window));
    }

    pub(crate) fn take_sending(&self, conversation: ConversationId) -> Option<String> {
        self.with(conversation, |h| h.sending.take())
    }

    /// What the question now being asked lists, or nothing: what an earlier one
    /// did is not agreed to by a yes to this.
    pub(crate) fn show(&self, conversation: ConversationId, shown: Option<Shown>) {
        self.with(conversation, |h| h.shown = shown);
    }

    /// The shortcuts of `app` they were last asked about, once.
    pub(crate) fn take_shown(&self, conversation: ConversationId, app: &str) -> Option<Shown> {
        self.with(conversation, |h| h.shown.take_if(|shown| names::is_app(&shown.app, app)))
    }
}

/// Whether the two ask for the same place, however each was written.
fn same_place(a: &Going, b: &Going) -> bool {
    let plain = |going: &Going| names::plain(&format!("{going:?}"));
    plain(a) == plain(b)
}
