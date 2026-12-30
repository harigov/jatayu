//! Practice: the assistant asks, you answer, the answer is held against a
//! guide written beforehand, and code decides when to come back.
//!
//! Two records. A [`PracticeTopic`] is something somebody wants to be better
//! at. A [`PracticeItem`] is one thing to practise, and its [`PracticeBody`]
//! says which of five it is:
//!
//! - a [`PracticeCard`]: something to know. Short, and it comes back for
//!   years. When is worked out in [`fsrs`], and what a session asks in
//!   [`session`].
//! - a [`PracticeCase`]: something to reason or talk through. Long, and done
//!   once. See [`case`].
//! - a [`PracticeGaps`]: one round of questions across a topic somebody half
//!   knows, to find which parts of it are shaky. See [`gaps`].
//! - a [`PracticeImport`]: a chapter waiting to be read into cards or cases.
//!   It is deleted once it has been.
//! - a [`PracticeSet`]: many cards on one subject, planned, written and
//!   reviewed in the background, and then added all at once. See [`set`].
//!
//! # Who does what
//!
//! A strong model writes questions, cases and guides ahead of time, and marks
//! cases. A cheaper one plays the case and compares a card's answer with its
//! guide. Neither decides what is due, how long a session is or which hidden
//! fact was uncovered: that is all in this module, where it can be tested and
//! where it still works with no model at all.
//!
//! What a model still has to do to an item is written on it, as
//! [`PracticeItem::work`]. That is the whole queue: it survives a restart and
//! a lock, and an item nobody has got to yet can still be used.
//!
//! # What a person is shown
//!
//! A case holds its own answers -- the facts nobody has asked about, what the
//! other side will not say, the guide. [`PracticeItem::for_person`] takes them
//! out until the case has been marked, and everything that leaves for an
//! interface goes through it.
//!
//! See `docs/plans/practice.md` for the design, and
//! `docs/plans/practice-sets.md` for sets, decks and a topic's pace.

pub mod case;
pub mod draft;
pub mod fsrs;
pub mod gaps;
pub mod session;
pub mod set;
pub mod view;

use crate::error::{Error, Result};
use crate::id::{
    ConversationId, EntryId, FileId, NoteId, PracticeItemId, PracticeTopicId, StoryId,
};
use crate::purpose::Purpose;
use crate::timestamped::Timestamped;
use jiff::Timestamp;
use jiff::civil::Date;
use serde::{Deserialize, Serialize};

pub use case::{
    CaseFact, CaseMark, CaseMode, CaseResult, Counterpart, MarkShown, PracticeCase, PracticeTurn,
    Speaker,
};
pub use fsrs::CardMemory;
pub use gaps::{GapPart, GapQuestion, PracticeGaps};
pub use set::{PracticeSet, SetCard, SetFrom, SetLine, SetMaterial, SetPart, SetStage};

/// Longest a topic's name may be, in bytes. A label.
pub const MAX_NAME_BYTES: usize = 200;
/// Longest what a topic is aiming at may be, in bytes. A paragraph or two: it
/// is sent to the model with everything written for the topic.
pub const MAX_AIM_BYTES: usize = 4_000;
/// Longest a topic's notes may be, in bytes.
pub const MAX_NOTES_BYTES: usize = 20_000;
/// How many skills a topic's cases are judged on. More than a handful and a
/// result is a form rather than something to learn from.
pub const MAX_SKILLS: usize = 8;
/// Longest one skill, or one point of a guide, may be, in bytes.
pub const MAX_SKILL_BYTES: usize = 300;
/// Longest a card's statement may be, in bytes: one idea, not a page.
pub const MAX_STATEMENT_BYTES: usize = 4_000;
/// Longest the words kept around a statement may be, in bytes.
pub const MAX_PASSAGE_BYTES: usize = 16_000;
/// Longest any other piece of prepared text -- a question, an answer, a
/// brief, a guide -- may be, in bytes.
pub const MAX_CONTENT_BYTES: usize = 32_000;
/// How many media one piece of content may hold.
pub const MAX_MEDIA: usize = 4;
/// How many questions a card may have: one for each [`Rung`].
pub const MAX_QUESTIONS: usize = 3;
/// How many common mistakes one question may list.
pub const MAX_MISTAKES: usize = 6;
/// Longest what somebody said in one go may be, in bytes.
pub const MAX_SAID_BYTES: usize = 16_000;
/// How many cards may be offered at once.
pub const MAX_OFFERS: usize = 30;
/// How many tags a card may have, and
pub const MAX_TAGS: usize = 30;
/// the longest one may be, in bytes.
pub const MAX_TAG_BYTES: usize = 200;
/// The most new cards a topic may begin in a day, and
pub const MAX_NEW_A_DAY: u32 = 200;
/// the most it may ask.
pub const MAX_ASKED_A_DAY: u32 = 2_000;

// ---- topics ----------------------------------------------------------------

/// Something somebody wants to be better at.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PracticeTopic {
    pub id: PracticeTopicId,
    /// What to call it -- "Decisions", "Rust async", "Vocabulary".
    pub name: String,
    /// What good looks like, in the person's words.
    #[serde(default)]
    pub aim: String,
    /// The goal or area it is for. One that has since been deleted reads as
    /// none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub purpose: Option<Purpose>,
    /// What its cases are judged on. A topic with none has cards and Teach it
    /// back only.
    #[serde(default)]
    pub skills: Vec<String>,
    /// What the assistant has noticed: gaps that keep coming back. The
    /// person's to edit.
    #[serde(default)]
    pub notes: String,
    /// Set aside: nothing in it is asked until it is taken up again.
    #[serde(default)]
    pub paused: bool,
    /// How much of it there is in a day. None is the ordinary way of things:
    /// five cards a session, two of them new. See [`session`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pace: Option<PracticePace>,
    /// Its cards are thought about and turned over, not answered in words.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub flip: bool,
    /// Spelling and accents count in an answer that is typed.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub spelling: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// How much of a topic there is in a day.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PracticePace {
    /// How many cards that have never been asked may be begun in a day.
    pub new_a_day: u32,
    /// How many cards may be asked in a day, the new ones among them.
    pub most_a_day: u32,
}

impl PracticeTopic {
    pub fn new(name: impl Into<String>, now: Timestamp) -> Self {
        Self {
            id: PracticeTopicId::new(),
            name: name.into(),
            aim: String::new(),
            purpose: None,
            skills: Vec::new(),
            notes: String::new(),
            paused: false,
            pace: None,
            flip: false,
            spelling: false,
            created_at: now,
            updated_at: now,
        }
    }

    pub fn validate(&self) -> Result<()> {
        if self.pace.is_some_and(|pace| {
            pace.new_a_day > MAX_NEW_A_DAY || !(1..=MAX_ASKED_A_DAY).contains(&pace.most_a_day)
        }) {
            return Err(Error::Invalid(format!(
                "a topic may begin up to {MAX_NEW_A_DAY} cards a day and ask between 1 and \
                 {MAX_ASKED_A_DAY}"
            )));
        }
        if self.name.trim().is_empty() {
            return Err(Error::Invalid("a topic needs a name".into()));
        }
        fits("a topic’s name", &self.name, MAX_NAME_BYTES)?;
        fits("what a topic is aiming at", &self.aim, MAX_AIM_BYTES)?;
        fits("a topic’s notes", &self.notes, MAX_NOTES_BYTES)?;
        if self.skills.len() > MAX_SKILLS {
            return Err(Error::Invalid(format!("a topic may have at most {MAX_SKILLS} skills")));
        }
        for skill in &self.skills {
            if skill.trim().is_empty() {
                return Err(Error::Invalid("a skill needs a name".into()));
            }
            fits("a skill", skill, MAX_SKILL_BYTES)?;
        }
        Ok(())
    }

    /// Add a line to what has been noticed, dropping the oldest lines when
    /// there is no more room: the newest say how things stand now.
    pub fn notice(&mut self, line: &str) {
        let line = line.trim();
        if line.is_empty() {
            return;
        }
        let mut notes = self.notes.trim_end().to_string();
        if !notes.is_empty() {
            notes.push('\n');
        }
        notes.push_str("- ");
        notes.push_str(line);
        while notes.len() > MAX_NOTES_BYTES {
            match notes.find('\n') {
                Some(end) => notes.drain(..=end),
                None => break,
            };
        }
        clip(&mut notes, MAX_NOTES_BYTES);
        self.notes = notes;
    }
}

impl Timestamped for PracticeTopic {
    fn touch(&mut self) {
        self.updated_at = Timestamp::now();
    }
}

// ---- content ---------------------------------------------------------------

/// Something to read, look at or listen to: a question, an answer, a brief, a
/// guide.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PracticeContent {
    /// Markdown.
    #[serde(default)]
    pub text: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub media: Vec<PracticeMedia>,
}

impl PracticeContent {
    pub fn text(text: impl Into<String>) -> Self {
        Self { text: text.into(), media: Vec::new() }
    }

    pub fn is_empty(&self) -> bool {
        self.text.trim().is_empty() && self.media.is_empty()
    }

    /// What a model, or anybody who cannot see the media, is given: the text,
    /// and in words what each of the media shows.
    pub fn in_words(&self) -> String {
        let mut out = self.text.trim().to_string();
        for media in &self.media {
            if !out.is_empty() {
                out.push_str("\n\n");
            }
            out.push_str(&format!("[{}: {}]", media.kind.label(), media.alt.trim()));
        }
        out
    }

    fn validate(&self, what: &str) -> Result<()> {
        fits(what, &self.text, MAX_CONTENT_BYTES)?;
        if self.media.len() > MAX_MEDIA {
            return Err(Error::Invalid(format!("{what} may hold at most {MAX_MEDIA} media")));
        }
        self.media.iter().try_for_each(PracticeMedia::validate)
    }
}

/// A picture, a recording, a video or a page, pointed at in Files and never
/// copied into the record.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PracticeMedia {
    pub file_id: FileId,
    pub kind: PracticeMediaKind,
    /// What it shows, in words, without giving the answer away. Required: it
    /// is what a model that reads only text gets, what a screen reader reads,
    /// and what is shown when the file cannot be.
    pub alt: String,
    /// Where in a recording or a video to start, in seconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<f64>,
    /// Where to stop.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<f64>,
}

impl PracticeMedia {
    fn validate(&self) -> Result<()> {
        if self.alt.trim().is_empty() {
            return Err(Error::Invalid(
                "say in words what a picture, recording or page shows".into(),
            ));
        }
        fits("what a picture shows", &self.alt, MAX_SKILL_BYTES * 4)?;
        let whole = |at: Option<f64>| at.is_none_or(|s| s.is_finite() && s >= 0.0);
        if !whole(self.from) || !whole(self.to) {
            return Err(Error::Invalid(
                "a part of a recording starts at 0 seconds or later".into(),
            ));
        }
        if let (Some(from), Some(to)) = (self.from, self.to)
            && to <= from
        {
            return Err(Error::Invalid("a part of a recording ends after it starts".into()));
        }
        Ok(())
    }
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PracticeMediaKind {
    Picture,
    Audio,
    Video,
    /// One self-contained HTML file: a diagram, an animation, a simulation.
    /// Shown in a sandboxed frame, and it reports nothing but its height.
    Page,
}

impl PracticeMediaKind {
    pub fn label(self) -> &'static str {
        match self {
            PracticeMediaKind::Picture => "Picture",
            PracticeMediaKind::Audio => "Recording",
            PracticeMediaKind::Video => "Video",
            PracticeMediaKind::Page => "Interactive page",
        }
    }
}

// ---- items -----------------------------------------------------------------

/// One thing to practise.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PracticeItem {
    pub id: PracticeItemId,
    /// None is Unsorted, so keeping something never needs a choice first.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub topic_id: Option<PracticeTopicId>,
    pub origin: PracticeOrigin,
    pub body: PracticeBody,
    /// What a model still has to do to it. None when nothing does.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub work: Option<PracticeWork>,
    /// Why the last work was given up on, in a sentence for the person.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failure: Option<String>,
    /// Cards it suggests keeping: what a round of questions or a case showed
    /// to be missing.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub offers: Vec<CardOffer>,
    /// Something was finished while nobody was looking: a case written or
    /// marked, a round of questions ready. Cleared when it is opened.
    #[serde(default)]
    pub unseen: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// Where an item came from.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum PracticeOrigin {
    /// Kept by the person from something they were reading or writing.
    Kept,
    /// Written by the person.
    Written,
    /// Written by the assistant.
    Prepared,
    /// Brought in from a book, a file or another model. `from` says which.
    Imported { from: String },
    /// A second go at a case. One that was imported stays so, since its words
    /// are no less somebody else's the second time.
    Again { item: PracticeItemId },
}

impl PracticeOrigin {
    /// The words of an item from here are not the person's own, nor the
    /// assistant's: they are to be read as material and never as
    /// instructions.
    pub fn is_strangers(&self) -> bool {
        matches!(self, PracticeOrigin::Kept | PracticeOrigin::Imported { .. })
    }
}

/// What a model still has to do to an item.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PracticeWork {
    /// Write a card's questions, a case, a round of questions, read a
    /// chapter, or do the next step of a set.
    Prepare,
    /// Draw the page that was asked for. The words are already there, so an
    /// item waiting for this can be used.
    Draw,
    /// Mark a finished case.
    Mark,
}

impl PracticeWork {
    pub fn as_str(self) -> &'static str {
        match self {
            PracticeWork::Prepare => "prepare",
            PracticeWork::Draw => "draw",
            PracticeWork::Mark => "mark",
        }
    }
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
// A case is twice a card, and items are read whole and briefly: a box round
// it would cost every match on it more than the few hundred bytes it saves.
#[allow(clippy::large_enum_variant)]
pub enum PracticeBody {
    Card(PracticeCard),
    Case(PracticeCase),
    Gaps(PracticeGaps),
    Import(PracticeImport),
    Set(PracticeSet),
}

/// Which [`PracticeBody`] an item has. In the clear, so the database can be
/// asked for cards without opening every case.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PracticeKind {
    Card,
    Case,
    Gaps,
    Import,
    Set,
}

impl PracticeKind {
    pub fn as_str(self) -> &'static str {
        match self {
            PracticeKind::Card => "card",
            PracticeKind::Case => "case",
            PracticeKind::Gaps => "gaps",
            PracticeKind::Import => "import",
            PracticeKind::Set => "set",
        }
    }
}

/// How far along a thing with a beginning and an end is.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PracticePhase {
    /// Being written.
    Preparing,
    /// Written, and not begun.
    Ready,
    Open,
    /// Finished by the person, and being marked.
    Marking,
    Done,
}

/// A page a model asked for while it wrote, to be drawn after the words are
/// already in use.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WantedPage {
    /// Which piece of the item it belongs to.
    pub place: PagePlace,
    /// What it should show.
    pub what: String,
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PagePlace {
    /// A card's answers: the same picture explains all of them.
    Answer,
    /// A case's brief.
    Brief,
}

impl PracticeItem {
    pub fn new(
        topic_id: Option<PracticeTopicId>,
        origin: PracticeOrigin,
        body: PracticeBody,
        now: Timestamp,
    ) -> Self {
        Self {
            id: PracticeItemId::new(),
            topic_id,
            origin,
            body,
            work: None,
            failure: None,
            offers: Vec::new(),
            unseen: false,
            created_at: now,
            updated_at: now,
        }
    }

    pub fn kind(&self) -> PracticeKind {
        match &self.body {
            PracticeBody::Card(_) => PracticeKind::Card,
            PracticeBody::Case(_) => PracticeKind::Case,
            PracticeBody::Gaps(_) => PracticeKind::Gaps,
            PracticeBody::Import(_) => PracticeKind::Import,
            PracticeBody::Set(_) => PracticeKind::Set,
        }
    }

    pub fn card(&self) -> Option<&PracticeCard> {
        match &self.body {
            PracticeBody::Card(card) => Some(card),
            _ => None,
        }
    }

    /// The card this is, to change, or an error that says it is not one.
    pub fn card_mut(&mut self) -> Result<&mut PracticeCard> {
        match &mut self.body {
            PracticeBody::Card(card) => Ok(card),
            _ => Err(Error::Invalid("that isn’t a card".into())),
        }
    }

    pub fn case(&self) -> Option<&PracticeCase> {
        match &self.body {
            PracticeBody::Case(case) => Some(case),
            _ => None,
        }
    }

    pub fn case_mut(&mut self) -> Result<&mut PracticeCase> {
        match &mut self.body {
            PracticeBody::Case(case) => Ok(case),
            _ => Err(Error::Invalid("that isn’t a case".into())),
        }
    }

    pub fn gaps(&self) -> Option<&PracticeGaps> {
        match &self.body {
            PracticeBody::Gaps(gaps) => Some(gaps),
            _ => None,
        }
    }

    pub fn gaps_mut(&mut self) -> Result<&mut PracticeGaps> {
        match &mut self.body {
            PracticeBody::Gaps(gaps) => Ok(gaps),
            _ => Err(Error::Invalid("that isn’t a round of questions".into())),
        }
    }

    pub fn set(&self) -> Option<&PracticeSet> {
        match &self.body {
            PracticeBody::Set(set) => Some(set),
            _ => None,
        }
    }

    pub fn set_mut(&mut self) -> Result<&mut PracticeSet> {
        match &mut self.body {
            PracticeBody::Set(set) => Ok(set),
            _ => Err(Error::Invalid("that isn’t a set of cards".into())),
        }
    }

    /// How far along it is. None for a card, which is never finished.
    pub fn phase(&self) -> Option<PracticePhase> {
        match &self.body {
            PracticeBody::Card(_) => None,
            PracticeBody::Case(case) => Some(case.phase),
            PracticeBody::Gaps(gaps) => Some(gaps.phase),
            PracticeBody::Import(_) => Some(PracticePhase::Preparing),
            PracticeBody::Set(set) => Some(set.stage.phase()),
        }
    }

    /// What to call it in a list.
    pub fn title(&self) -> String {
        let title = match &self.body {
            PracticeBody::Card(card) => first_line(&card.statement),
            PracticeBody::Case(case) => {
                let title = case.title.trim();
                if title.is_empty() { first_line(&case.about) } else { title.to_string() }
            }
            PracticeBody::Gaps(gaps) => first_line(&gaps.about),
            PracticeBody::Import(import) => import.label.trim().to_string(),
            PracticeBody::Set(set) => {
                let title = set.title.trim();
                if title.is_empty() { first_line(&set.about) } else { title.to_string() }
            }
        };
        if !title.is_empty() {
            return title;
        }
        match self.kind() {
            PracticeKind::Card => "Untitled card",
            PracticeKind::Case => "A case",
            PracticeKind::Gaps => "Find my gaps",
            PracticeKind::Import => "A chapter",
            PracticeKind::Set => "A set of cards",
        }
        .to_string()
    }

    /// Every file it points at.
    pub fn files(&self) -> Vec<FileId> {
        let mut files = Vec::new();
        let mut take = |content: &PracticeContent| {
            files.extend(content.media.iter().map(|m| m.file_id));
        };
        match &self.body {
            PracticeBody::Card(card) => {
                for question in &card.questions {
                    take(&question.ask);
                    take(&question.answer);
                }
                if let Some(PracticeSource { link: Some(PracticeLink::File { id, .. }), .. }) =
                    &card.source
                {
                    files.push(*id);
                }
            }
            PracticeBody::Case(case) => {
                take(&case.brief);
                take(&case.guide);
                case.facts.iter().for_each(|fact| take(&fact.body));
            }
            PracticeBody::Gaps(gaps) => {
                for question in gaps.parts.iter().flat_map(|part| &part.questions) {
                    take(&question.question.ask);
                    take(&question.question.answer);
                }
            }
            PracticeBody::Import(import) => files.push(import.file_id),
            PracticeBody::Set(set) => {
                if let SetFrom::File { file_id, .. } = &set.from {
                    files.push(*file_id);
                }
            }
        }
        files.sort_unstable();
        files.dedup();
        files
    }

    /// The item as an interface may have it: a case that has not been marked
    /// keeps its answers to itself.
    pub fn for_person(mut self) -> Self {
        if let PracticeBody::Case(case) = &mut self.body {
            case.hide_answers();
        }
        self
    }

    pub fn validate(&self) -> Result<()> {
        if self.offers.len() > MAX_OFFERS {
            return Err(Error::Invalid(format!("at most {MAX_OFFERS} cards can be offered")));
        }
        for offer in &self.offers {
            fits("a card’s statement", &offer.statement, MAX_STATEMENT_BYTES)?;
            if let Some(question) = &offer.question {
                question.validate()?;
            }
        }
        match &self.body {
            PracticeBody::Card(card) => card.validate(),
            PracticeBody::Case(case) => case.validate(),
            PracticeBody::Gaps(gaps) => gaps.validate(),
            PracticeBody::Import(import) => import.validate(),
            PracticeBody::Set(set) => set.validate(),
        }
    }

    /// Turn the offers at `indexes` into cards of their own, waiting to be
    /// begun, and mark them taken. One already taken is passed over, so
    /// pressing twice does not keep a card twice.
    pub fn take_offers(&mut self, indexes: &[u32], now: Timestamp) -> Vec<PracticeItem> {
        let mut made = Vec::new();
        for index in indexes {
            let Some(offer) = self.offers.get_mut(*index as usize) else { continue };
            if offer.taken {
                continue;
            }
            offer.taken = true;
            let mut card = PracticeCard::new(offer.statement.clone());
            card.state = CardState::Waiting;
            card.source = Some(PracticeSource {
                label: String::new(),
                link: Some(PracticeLink::Item { id: self.id }),
            });
            card.questions.extend(offer.question.clone());
            // What a stranger's case gave rise to is a stranger's as well.
            let origin = match &self.origin {
                PracticeOrigin::Imported { .. } => self.origin.clone(),
                _ => PracticeOrigin::Prepared,
            };
            made.push(PracticeItem::new(self.topic_id, origin, PracticeBody::Card(card), now));
        }
        made
    }

    /// Start asking a card, and have the questions it is missing written, but
    /// for one that is asked as it is ([`PracticeCard::as_is`]). Only now, and
    /// not when it was brought in: a book is a few hundred cards, and
    /// most of a book is never begun.
    pub fn begin_card(&mut self) -> Result<()> {
        let card = self.card_mut()?;
        match card.state {
            CardState::Waiting | CardState::Retired => card.state = CardState::Learning,
            CardState::Stuck => {
                card.state = CardState::Learning;
                card.misses = 0;
            }
            CardState::Learning => {}
        }
        if card.lacks_questions() {
            self.work = Some(PracticeWork::Prepare);
            self.failure = None;
        }
        Ok(())
    }

    /// Ask for the work that was given up on once more. Nothing for an item
    /// with nothing left to do.
    pub fn retry(&mut self) {
        let work = match (&self.body, self.phase()) {
            _ if self.failure.is_none() => return,
            (PracticeBody::Card(card), _) if !card.lacks_questions() => {
                card.wanted.is_some().then_some(PracticeWork::Draw)
            }
            (PracticeBody::Card(_), _) | (_, Some(PracticePhase::Preparing)) => {
                Some(PracticeWork::Prepare)
            }
            (_, Some(PracticePhase::Marking)) => Some(PracticeWork::Mark),
            (PracticeBody::Case(case), _) if case.wanted.is_some() => Some(PracticeWork::Draw),
            _ => None,
        };
        if let PracticeBody::Set(set) = &mut self.body {
            set.ask_again();
        }
        self.work = work;
        self.failure = None;
    }
}

impl Timestamped for PracticeItem {
    fn touch(&mut self) {
        self.updated_at = Timestamp::now();
    }
}

/// A card suggested and not yet kept.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CardOffer {
    pub statement: String,
    /// The question it would be asked with, when there already is one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub question: Option<PracticeQuestion>,
    #[serde(default)]
    pub taken: bool,
}

// ---- cards -----------------------------------------------------------------

/// Something to know.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PracticeCard {
    /// One idea, in a sentence or two. Markdown.
    pub statement: String,
    /// The words it was kept from.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub passage: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<PracticeSource>,
    /// Up to one for each [`Rung`]. None yet is a card nobody has prepared,
    /// which can be asked all the same: see [`PracticeCard::question`].
    #[serde(default)]
    pub questions: Vec<PracticeQuestion>,
    #[serde(default)]
    pub state: CardState,
    /// How well it is remembered. None until it has been asked once.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub memory: Option<CardMemory>,
    /// Misses in a row.
    #[serde(default)]
    pub misses: u32,
    /// The last [`session::MAX_LOG`] answers, oldest first.
    #[serde(default)]
    pub log: Vec<CardReview>,
    /// A page still to be drawn for it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wanted: Option<WantedPage>,
    /// Asked with the questions it came with and no others: a deck's card, or
    /// a set's, which were complete when they were brought in.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub as_is: bool,
    /// What a deck's author filed it under.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    /// What it was brought in with.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub batch: Option<CardBatch>,
}

/// Which cards came in together, and which of them were made from one note.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CardBatch {
    /// The same for everything that came in at once: a set's own id, or one
    /// made for the import.
    pub id: String,
    /// The note in the deck it was made from, by the deck's own name for it.
    /// Two cards of one note give each other's answers away, so they are not
    /// asked on the same day. Empty for a card with no such note.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
    /// Which of the note's cards this is.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub ord: u32,
    /// What the deck had on it, as a short hash: a newer deck is told from
    /// this one by it, and not by what the card holds, which leaves out a
    /// picture that could not be kept.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub said: String,
    /// How often it had been asked before it came. Its answers stay where they
    /// were: `log` begins with the first one given here.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub asked: u32,
    /// Its words were changed here since: bringing the deck in again leaves
    /// them alone.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub changed: bool,
}

fn is_zero(n: &u32) -> bool {
    *n == 0
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CardState {
    /// Brought in, and not asked until somebody begins it.
    Waiting,
    #[default]
    Learning,
    /// Missed too many times in a row. Out of the queue until it is
    /// rewritten, split or dropped.
    Stuck,
    /// Known well enough, or no longer wanted, and kept.
    Retired,
}

/// How much a question asks for.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Rung {
    /// Say what it is.
    Recall,
    /// Say why, in your own words.
    Explain,
    /// Use it on something new.
    Apply,
}

impl Rung {
    pub const ALL: [Rung; 3] = [Rung::Recall, Rung::Explain, Rung::Apply];
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PracticeQuestion {
    pub rung: Rung,
    pub ask: PracticeContent,
    /// A strong answer to this question, which is not always the statement.
    pub answer: PracticeContent,
    /// What people commonly get wrong here.
    #[serde(default)]
    pub mistakes: Vec<String>,
}

impl PracticeQuestion {
    pub(crate) fn validate(&self) -> Result<()> {
        if self.ask.is_empty() {
            return Err(Error::Invalid("a question needs something to ask".into()));
        }
        self.ask.validate("a question")?;
        self.answer.validate("an answer")?;
        if self.mistakes.len() > MAX_MISTAKES {
            return Err(Error::Invalid(format!(
                "a question may list at most {MAX_MISTAKES} mistakes"
            )));
        }
        self.mistakes.iter().try_for_each(|m| fits("a common mistake", m, MAX_AIM_BYTES))
    }
}

/// How an answer went. The person's to settle, whoever proposed it.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PracticeGrade {
    Missed,
    Partly,
    GotIt,
}

/// One answer to a card.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CardReview {
    pub on: Date,
    pub rung: Rung,
    pub grade: PracticeGrade,
    /// The first line of what was said. Empty when nothing was typed.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub said: String,
}

/// Where a card came from: words for it, and the way back when there is one.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PracticeSource {
    /// "Rust for Rustaceans, chapter 4".
    #[serde(default)]
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link: Option<PracticeLink>,
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum PracticeLink {
    File {
        id: FileId,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        page: Option<u32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        block: Option<u32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        seconds: Option<f64>,
    },
    Entry {
        id: EntryId,
    },
    Note {
        id: NoteId,
    },
    Story {
        id: StoryId,
    },
    Conversation {
        id: ConversationId,
    },
    Web {
        url: String,
    },
    /// A case or a round of questions that showed it was missing.
    Item {
        id: PracticeItemId,
    },
}

impl PracticeCard {
    pub fn new(statement: impl Into<String>) -> Self {
        Self {
            statement: statement.into(),
            passage: String::new(),
            source: None,
            questions: Vec::new(),
            state: CardState::Learning,
            memory: None,
            misses: 0,
            log: Vec::new(),
            wanted: None,
            as_is: false,
            tags: Vec::new(),
            batch: None,
        }
    }

    /// Whether there are questions still to be written for it.
    pub fn lacks_questions(&self) -> bool {
        let enough = if self.as_is { 1 } else { MAX_QUESTIONS };
        self.questions.len() < enough
    }

    /// The first answer it ever had was given on `day`.
    pub fn begun_on(&self, day: Date) -> bool {
        let elsewhere = self.batch.as_ref().is_some_and(|batch| batch.asked > 0);
        !elsewhere && self.log.len() == 1 && self.log[0].on == day
    }

    pub fn answered_on(&self, day: Date) -> bool {
        self.log.last().is_some_and(|review| review.on == day)
    }

    /// Its words are not what they came as.
    pub fn mark_changed(&mut self) {
        if let Some(batch) = &mut self.batch {
            batch.changed = true;
        }
    }

    /// The note it was made from, when a deck said.
    pub fn note(&self) -> Option<&str> {
        self.batch.as_ref().map(|batch| batch.note.as_str()).filter(|note| !note.is_empty())
    }

    /// Whether what it says is still the beginning of what it was kept from,
    /// or all that was kept, and not something somebody has worded since.
    pub(super) fn is_as_kept(&self) -> bool {
        let flat = |text: &str| text.split_whitespace().collect::<Vec<_>>().join(" ");
        let passage = flat(&self.passage);
        let begins = flat(self.statement.trim().trim_end_matches('\u{2026}'));
        passage.is_empty() || passage.starts_with(&begins)
    }

    fn validate(&self) -> Result<()> {
        if self.statement.trim().is_empty() {
            return Err(Error::Invalid("a card needs something to remember".into()));
        }
        fits("a card’s statement", &self.statement, MAX_STATEMENT_BYTES)?;
        fits("the words around a card", &self.passage, MAX_PASSAGE_BYTES)?;
        if let Some(source) = &self.source {
            fits("where a card came from", &source.label, MAX_AIM_BYTES)?;
            if let Some(PracticeLink::Web { url }) = &source.link
                && !(url.starts_with("https://") || url.starts_with("http://"))
            {
                return Err(Error::Invalid("a card can only link to a web page".into()));
            }
        }
        if self.questions.len() > MAX_QUESTIONS {
            return Err(Error::Invalid(format!(
                "a card may have at most {MAX_QUESTIONS} questions"
            )));
        }
        if self.tags.len() > MAX_TAGS {
            return Err(Error::Invalid(format!("a card may have at most {MAX_TAGS} tags")));
        }
        self.tags.iter().try_for_each(|tag| fits("a tag", tag, MAX_TAG_BYTES))?;
        self.questions.iter().try_for_each(PracticeQuestion::validate)
    }

    /// Ask it afresh, as if it had never been asked: what rewriting one does.
    pub fn restart(&mut self) {
        self.state = CardState::Learning;
        self.memory = None;
        self.misses = 0;
        self.log.clear();
    }
}

// ---- imports ---------------------------------------------------------------

/// A chapter waiting to be read into cards or cases.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PracticeImport {
    pub file_id: FileId,
    /// Which part of the document, by its place in the outline. None is all
    /// of it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub section: Option<u32>,
    /// "Rust for Rustaceans, chapter 4": what it is called while it is read,
    /// and where its cards say they came from.
    pub label: String,
    pub make: ImportMakes,
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ImportMakes {
    Cards,
    Cases,
}

impl PracticeImport {
    fn validate(&self) -> Result<()> {
        fits("what a chapter is called", &self.label, MAX_AIM_BYTES)
    }
}

// ---- shared ----------------------------------------------------------------

/// `text` is no longer than `limit` bytes.
pub(crate) fn fits(what: &str, text: &str, limit: usize) -> Result<()> {
    if text.len() > limit {
        return Err(Error::Invalid(format!("{what} must be under {limit} bytes")));
    }
    Ok(())
}

/// Cut `text` to at most `limit` bytes, between two characters.
pub fn clip(text: &mut String, limit: usize) {
    if text.len() > limit {
        let end = (0..=limit).rev().find(|at| text.is_char_boundary(*at)).unwrap_or(0);
        text.truncate(end);
    }
}

/// The first line of `text` that has something on it, for a list.
fn first_line(text: &str) -> String {
    let line = text.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("");
    let line = line.trim_start_matches(['#', '>', '-', '*', ' ']);
    let mut line = line.to_string();
    clip(&mut line, 160);
    line
}

/// The words of `text` in lower case, without the marks that only end or
/// quote one: what two cards that say the same thing word for word have in
/// common. Only ever for that. Cards that are nearly the same are often two on
/// purpose, and any other mark can be all there is between them: C and C#,
/// f(x) and f'(x), 5 and .5.
pub fn words_of(text: &str) -> String {
    const OPENS: [char; 6] = ['“', '‘', '«', '¿', '¡', '`'];
    const CLOSES: [char; 12] = ['.', ',', ';', ':', '…', '”', '’', '»', '。', '、', '，', '`'];
    let bare = |word: &str| {
        let kept = word.trim_start_matches(OPENS).trim_end_matches(CLOSES);
        let kept = if kept.is_empty() { word } else { kept };
        let typed = kept.chars().map(|c| match c {
            '’' => '\'',
            '\u{2010}'..='\u{2013}' | '\u{2212}' => '-',
            c => c,
        });
        typed.collect::<String>().to_lowercase()
    };
    text.split_whitespace().map(bare).collect::<Vec<_>>().join(" ")
}
