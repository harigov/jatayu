//! A set of cards: many of them on one subject, planned, written, reviewed
//! and then added all at once.
//!
//! # The steps
//!
//! [`SetStage`] says which step a set is at. A strong model plans it, one line
//! for each card, and the line carries the fact itself; a cheaper one writes a
//! card from each line; the strong one looks at every card and at the end at
//! all of them together. The person looks twice: at the plan, before anything
//! is written, and at the cards, before anything is added. What each model is
//! told is `jatayu_service::practice::prompts`, and the steps are run by
//! `jatayu_service::practice::sets`.
//!
//! # One list
//!
//! A card lives on the line it was written from ([`SetLine::card`]), so that a
//! set is one list from the plan to the last look, and what has still to be
//! done is read off it: a line with no card has to be written, a card that has
//! not been looked at has to be. A line keeps its place while a model works:
//! lines are only ever added at the end of a part then.
//!
//! # What code decides
//!
//! How many there may be, which line comes next, that nothing is there twice
//! word for word, that the words a line says it rests on are really in the
//! material ([`Material`]), and that what the person wrote is neither dropped
//! nor changed without a word. Never whether two cards are alike: "in position" and "out of
//! position" are two cards.

use super::draft::{CardDraft, QuestionDraft};
use super::{
    CardBatch, MAX_AIM_BYTES, MAX_NAME_BYTES, MAX_PASSAGE_BYTES, MAX_QUESTIONS,
    MAX_STATEMENT_BYTES, PracticeBody, PracticeCard, PracticeItem, PracticeLink, PracticeOrigin,
    PracticePhase, PracticeQuestion, PracticeSource, PracticeWork, clip, fits, words_of,
};
use crate::error::{Error, Result};
use crate::id::{FileId, PracticeItemId, PracticeTopicId};
use jiff::{Timestamp, ToSpan};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::ops::Range;
use unicode_normalization::UnicodeNormalization;

/// The most cards one set may have.
pub const MAX_SET_CARDS: usize = 300;
/// The fewest that are worth a plan.
pub const MIN_SET_CARDS: usize = 5;
/// The most parts it may be in.
pub const MAX_SET_PARTS: usize = 20;
/// Past this many cards the plan is made in two goes: the parts, and then the
/// lines of one part at a time.
pub const PLANNED_AT_ONCE: usize = 100;
/// The most lines one part may have.
pub const MAX_PART_LINES: usize = 60;
/// Longest one line may be, in bytes.
pub const MAX_LINE_BYTES: usize = 1_200;
/// How many pages from the web a set may rest on, and
pub const MAX_MATERIALS: usize = 5;
/// how much of each is kept, in characters.
pub const MATERIAL_CHARS: usize = 12_000;
/// How much of a document a plan is made from, in characters.
pub const FILE_CHARS: usize = 60_000;
/// How many times a line is asked for before it is left as a line.
pub const WRITE_TRIES: u8 = 2;

/// Many cards on one subject, on their way.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PracticeSet {
    /// What they want to learn, in their words.
    pub about: String,
    /// What they know of it already.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub known: String,
    /// How many cards they asked for. None leaves it to the plan.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wanted: Option<u32>,
    #[serde(default)]
    pub from: SetFrom,
    /// Go on from the plan to the writing without waiting to be told to.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub straight_on: bool,
    pub stage: SetStage,
    /// What it is called, and what its topic will be when it gets one of its
    /// own.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub title: String,
    /// What it gets them to, and why this many.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub why: String,
    /// What they asked to have changed in the plan, until there is a new one.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub wish: String,
    /// What it is written from was too long to use whole: only the first
    /// [`FILE_CHARS`] of it were.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub cut: bool,
    /// What was read on the web for it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub material: Vec<SetMaterial>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parts: Vec<SetPart>,
    /// How many lines and cards were dropped for saying word for word what
    /// another one does.
    #[serde(default)]
    pub repeats: u32,
}

/// What a set is written from.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum SetFrom {
    /// What the model knows.
    #[default]
    Nothing,
    Web,
    File {
        file_id: FileId,
        /// Which part of the document, by its place in the outline.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        section: Option<u32>,
        label: String,
    },
}

/// How far a set has got.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SetStage {
    /// Looking on the web for what to write it from.
    Research,
    #[default]
    Plan,
    /// The parts are there; their lines are being planned.
    Lines,
    /// Waiting for the person to look at the plan.
    Planned,
    /// Being written and reviewed.
    Write,
    /// Written, and being looked at as a whole.
    Last,
    /// Waiting for the person to look at the cards.
    Ready,
    /// Its cards are in the topic.
    Added,
}

impl SetStage {
    /// Whether a model has something to do at this stage.
    pub fn is_working(self) -> bool {
        !matches!(self, SetStage::Planned | SetStage::Ready | SetStage::Added)
    }

    pub fn phase(self) -> PracticePhase {
        match self {
            SetStage::Planned | SetStage::Ready => PracticePhase::Ready,
            SetStage::Added => PracticePhase::Done,
            _ => PracticePhase::Preparing,
        }
    }
}

/// A page that was read for a set.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SetMaterial {
    pub label: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub url: String,
    pub text: String,
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SetPart {
    pub name: String,
    /// What belongs in it, and what does not.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub covers: String,
    /// How many cards it is to have, while its lines are still to be planned.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wanted: Option<u32>,
    #[serde(default)]
    pub lines: Vec<SetLine>,
}

/// One card: first what it is to teach, and then the card.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SetLine {
    /// The fact, the rule or the distinction itself.
    pub text: String,
    /// The words of the material it rests on. Empty without any material, and
    /// for a line whose words were not found in it.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub quote: String,
    /// Which of the set's materials those words are in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<u32>,
    /// The person wrote it or changed it: a new plan leaves it as it is.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub theirs: bool,
    /// Nobody planned it: the last look found it missing.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub extra: bool,
    /// How many times its card was asked for and did not come.
    #[serde(default, skip_serializing_if = "is_none_yet")]
    pub tries: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub card: Option<SetCard>,
}

fn is_none_yet(n: &u8) -> bool {
    *n == 0
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SetCard {
    pub statement: String,
    /// One to three, the simplest first.
    pub questions: Vec<PracticeQuestion>,
    /// Why somebody should look at it: the review could not tell whether it is
    /// right, or left it out. Empty for most.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
    /// Not to be added.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub left_out: bool,
    /// The strong model has looked at it, or wrote it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub reviewed: bool,
}

/// Which line: its part, and its place in it.
pub type LineAt = (usize, usize);

// ---- what a model answers ---------------------------------------------------

/// A plan, before it is held to the rules. A line may be a sentence, or one
/// with the words it rests on.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PlanDraft {
    pub title: String,
    pub why: String,
    pub parts: Vec<PartPlanDraft>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PartPlanDraft {
    pub name: String,
    pub covers: String,
    /// How many cards it needs, for a part whose lines are to come.
    pub cards: u32,
    pub lines: Vec<LineDraft>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum LineDraft {
    Said(String),
    Quoted {
        #[serde(default, alias = "text")]
        line: String,
        #[serde(default)]
        quote: String,
        /// Which of the materials, counted from 1.
        #[serde(default)]
        from: Option<i64>,
    },
}

/// A card written, or put right, by the number it was given. One that is added
/// has the number of the card it comes after.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SetCardDraft {
    #[serde(alias = "line", alias = "after")]
    pub card: i64,
    pub statement: String,
    pub questions: Vec<QuestionDraft>,
}

/// What a review says of one card.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ChangeDraft {
    pub card: i64,
    /// `fix`, `drop` or `unsure`, which may come with a card too: the one it
    /// would be if the plan were wrong.
    pub what: String,
    pub why: String,
    pub statement: String,
    pub questions: Vec<QuestionDraft>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ReviewDraft {
    pub changes: Vec<ChangeDraft>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct LastDraft {
    pub changes: Vec<ChangeDraft>,
    pub added: Vec<SetCardDraft>,
}

impl SetCardDraft {
    /// Its statement and its questions, held to the rules, or None when there
    /// is nothing to ask in it.
    pub fn into_words(self) -> Option<(String, Vec<PracticeQuestion>)> {
        card_of(&self.statement, &self.questions).map(|card| (card.statement, card.questions))
    }
}

/// A card's words from what a model wrote, or None when there is nothing to
/// ask in it.
fn card_of(statement: &str, questions: &[QuestionDraft]) -> Option<SetCard> {
    let draft = CardDraft {
        statement: statement.to_string(),
        questions: questions.to_vec(),
        ..CardDraft::default()
    };
    let card = draft.into_card().ok().filter(|card| !card.questions.is_empty())?;
    Some(SetCard { statement: card.statement, questions: card.questions, ..SetCard::default() })
}

// ---- what a set rests on ----------------------------------------------------

/// A text a set is written from, to look for a line's words in. A model copies
/// words with other quotation marks, joins broken lines and leaves pieces out
/// with an ellipsis, so none of that counts.
pub struct Material<'a> {
    text: &'a str,
    folded: String,
    /// Where in `text` each byte of `folded` came from.
    at: Vec<usize>,
}

/// The shortest quotation that says where it is from, and
const QUOTE_CHARS: usize = 12;
/// the shortest piece of one with something left out of it.
const PIECE_CHARS: usize = 20;

impl<'a> Material<'a> {
    pub fn new(text: &'a str) -> Self {
        let (folded, at) = fold(text);
        Self { text, folded, at }
    }

    pub fn text(&self) -> &'a str {
        self.text
    }

    /// Where `quote` is in the text, from its first word to its last.
    pub fn find(&self, quote: &str) -> Option<Range<usize>> {
        let quote = quote.trim().trim_matches(['"', '“', '”', '…']).replace("...", "…");
        let pieces: Vec<String> = quote
            .split('…')
            .map(|piece| fold(piece.trim_matches(['[', ']', ' '])).0.trim().to_string())
            .filter(|piece| !piece.is_empty())
            .collect();
        let least = if pieces.len() > 1 { PIECE_CHARS } else { QUOTE_CHARS };
        if pieces.is_empty() || pieces.iter().any(|piece| piece.chars().count() < least) {
            return None;
        }
        let mut from = 0;
        let mut found: Option<Range<usize>> = None;
        for piece in &pieces {
            let start = from + self.folded[from..].find(piece.as_str())?;
            from = start + piece.len();
            let begins = found.map_or(self.at[start], |range| range.start);
            let ends = self.at.get(from).copied().unwrap_or(self.text.len());
            found = Some(begins..ends);
        }
        found
    }

    /// The words at `range` and about `chars` on each side of them, from the
    /// beginning of a word to the end of one.
    pub fn around(&self, range: &Range<usize>, chars: usize) -> &'a str {
        let before = &self.text[..range.start];
        let start = match before.char_indices().rev().nth(chars) {
            Some((at, _)) => at + self.text[at..].find(char::is_whitespace).unwrap_or(0),
            None => 0,
        };
        let after = &self.text[range.end..];
        let end = match after.char_indices().nth(chars) {
            Some((at, _)) => range.end + after[..at].rfind(char::is_whitespace).unwrap_or(at),
            None => self.text.len(),
        };
        self.text[start.min(range.start)..end].trim()
    }
}

/// `text` in lower case, with one space where there was any, one kind of
/// quotation mark, no hyphens or dashes and no words broken at the end of a
/// line, and where each byte of it came from.
fn fold(text: &str) -> (String, Vec<usize>) {
    let mut folded = String::with_capacity(text.len());
    let mut at = Vec::with_capacity(text.len());
    let mut before = ' ';
    for (from, c) in text.char_indices() {
        let last = std::mem::replace(&mut before, c);
        if c.is_whitespace() {
            // A line that ends in the middle of a word goes on in the next.
            let broken = matches!(last, '-' | '‐' | '\u{ad}') && c == '\n';
            if !broken && !folded.is_empty() && !folded.ends_with(' ') {
                folded.push(' ');
                at.push(from);
            }
            continue;
        }
        let c = match c {
            '‘' | '’' | '‛' | '′' | '`' => '\'',
            '“' | '”' | '„' | '″' | '«' | '»' => '"',
            '-' | '‐' | '‑' | '‒' | '–' | '—' | '−' | '\u{ad}' => continue,
            c => c,
        };
        for c in std::iter::once(c).nfkd().flat_map(char::to_lowercase) {
            folded.push(c);
            at.resize(folded.len(), from);
        }
    }
    (folded, at)
}

/// Look for `quote` where a line says it is from, and then everywhere.
fn find_in(material: &[Material], quote: &str, from: Option<usize>) -> Option<u32> {
    let said = from.filter(|&n| material.get(n).is_some_and(|m| m.find(quote).is_some()));
    let found = said.or_else(|| material.iter().position(|m| m.find(quote).is_some()));
    found.and_then(|n| u32::try_from(n).ok())
}

// ---- the set ----------------------------------------------------------------

impl PracticeSet {
    pub fn new(about: impl Into<String>, from: SetFrom) -> Self {
        let stage = if from == SetFrom::Web { SetStage::Research } else { SetStage::Plan };
        Self { about: about.into(), from, stage, ..Self::default() }
    }

    /// The item it is in, with its first step to do.
    pub fn into_item(self, topic: Option<PracticeTopicId>, now: Timestamp) -> PracticeItem {
        // What it is written from is a stranger's, and so is what it says of
        // it.
        let origin = match &self.from {
            SetFrom::Nothing => PracticeOrigin::Prepared,
            SetFrom::Web => PracticeOrigin::Imported { from: "the web".into() },
            SetFrom::File { label, .. } => PracticeOrigin::Imported { from: label.clone() },
        };
        let work = self.work();
        let mut item = PracticeItem::new(topic, origin, PracticeBody::Set(self), now);
        item.work = work;
        item
    }

    pub fn lines(&self) -> impl Iterator<Item = (LineAt, &SetLine)> {
        self.parts.iter().enumerate().flat_map(|(p, part)| {
            part.lines.iter().enumerate().map(move |(l, line)| ((p, l), line))
        })
    }

    pub fn line(&self, at: LineAt) -> Option<&SetLine> {
        self.parts.get(at.0)?.lines.get(at.1)
    }

    fn line_mut(&mut self, at: LineAt) -> Option<&mut SetLine> {
        self.parts.get_mut(at.0)?.lines.get_mut(at.1)
    }

    /// The cards that would be added now.
    pub fn cards(&self) -> impl Iterator<Item = (&SetLine, &SetCard)> {
        self.parts
            .iter()
            .flat_map(|part| &part.lines)
            .filter_map(|line| line.card.as_ref().map(|card| (line, card)))
            .filter(|(_, card)| !card.left_out)
    }

    /// How many cards the plan has, counting the lines still to be planned.
    pub fn planned(&self) -> usize {
        let of = |part: &SetPart| part.wanted.unwrap_or(0) as usize + part.lines.len();
        self.parts.iter().map(of).sum()
    }

    pub fn written(&self) -> usize {
        self.lines().filter(|(_, line)| line.card.is_some()).count()
    }

    /// The next lines to write, at most `count`.
    pub fn to_write(&self, count: usize) -> Vec<LineAt> {
        let wants = |line: &SetLine| line.card.is_none() && line.tries < WRITE_TRIES;
        self.lines().filter(|(_, line)| wants(line)).map(|(at, _)| at).take(count).collect()
    }

    /// Written and not yet looked at.
    pub fn to_review(&self, count: usize) -> Vec<LineAt> {
        let wants = |line: &SetLine| line.card.as_ref().is_some_and(|card| !card.reviewed);
        self.lines().filter(|(_, line)| wants(line)).map(|(at, _)| at).take(count).collect()
    }

    /// The part whose lines come next. It may have some already: what the
    /// person wrote for it in the plan before.
    pub fn to_plan(&self) -> Option<usize> {
        self.parts.iter().position(|part| part.wanted.is_some())
    }

    /// Take a plan. The lines the person wrote stay whatever the plan says of
    /// them: one it left out goes back to its part, or to the last one when
    /// its part is gone. `already` is what the topic's cards say, in
    /// [`words_of`].
    pub fn take_plan(
        &mut self,
        draft: PlanDraft,
        already: &HashSet<String>,
        material: &[Material],
    ) -> Result<()> {
        let mut kept: Vec<(String, SetLine)> = Vec::new();
        for part in &mut self.parts {
            let theirs = part.lines.iter().filter(|line| line.theirs).cloned();
            kept.extend(theirs.map(|line| (words_of(&part.name), line)));
        }
        let mut seen = already.clone();
        seen.extend(kept.iter().map(|(_, line)| words_of(&line.text)));
        let ours: HashSet<String> = kept.iter().map(|(_, line)| words_of(&line.text)).collect();

        let mut parts: Vec<SetPart> = Vec::new();
        let mut room = MAX_SET_CARDS.saturating_sub(kept.len());
        let mut repeats = 0;
        for draft in draft.parts.into_iter().take(MAX_SET_PARTS) {
            let mut part = SetPart {
                name: tidy(draft.name, MAX_NAME_BYTES),
                covers: tidy(draft.covers, MAX_AIM_BYTES),
                wanted: None,
                lines: Vec::new(),
            };
            if part.name.is_empty() {
                continue;
            }
            if draft.lines.is_empty() {
                let wanted = (draft.cards as usize).min(MAX_PART_LINES).min(room);
                if wanted > 0 {
                    room -= wanted;
                    part.wanted = Some(wanted as u32);
                    parts.push(part);
                }
                continue;
            }
            repeats += part.take_lines(draft.lines, &mut room, &mut seen, &ours, material);
            // A part with nothing left in it but what they wrote themselves
            // comes back with that, below.
            let has_theirs = kept.iter().any(|(name, _)| *name == words_of(&part.name));
            if !part.lines.is_empty() || has_theirs {
                parts.push(part);
            }
        }
        for (name, line) in kept {
            let at = parts.iter().position(|part| words_of(&part.name) == name);
            match at.or_else(|| parts.len().checked_sub(1)) {
                Some(at) => parts[at].lines.push(line),
                None => parts.push(SetPart {
                    name: "Yours".into(),
                    lines: vec![line],
                    ..SetPart::default()
                }),
            }
        }
        if parts.is_empty() {
            return Err(Error::Invalid("there is nothing in that plan".into()));
        }
        let title = tidy(draft.title, MAX_NAME_BYTES);
        if !title.is_empty() {
            self.title = title;
        }
        self.why = tidy(draft.why, MAX_AIM_BYTES);
        self.parts = parts;
        self.repeats = repeats;
        // Each part of a long one is planned with what they asked for, too.
        if self.to_plan().is_some() {
            self.stage = SetStage::Lines;
        } else {
            self.all_planned();
        }
        Ok(())
    }

    /// Take the lines of one part whose turn it is. One with nothing in it that
    /// the set or its topic does not have leaves the plan.
    pub fn take_lines(
        &mut self,
        at: usize,
        lines: Vec<LineDraft>,
        already: &HashSet<String>,
        material: &[Material],
    ) -> Result<()> {
        let mut seen = already.clone();
        seen.extend(self.lines().map(|(_, line)| words_of(&line.text)));
        let room = MAX_SET_CARDS.saturating_sub(self.lines().count());
        let Some(part) = self.parts.get_mut(at) else { return Ok(()) };
        let mut room = room.min(MAX_PART_LINES);
        self.repeats += part.take_lines(lines, &mut room, &mut seen, &HashSet::new(), material);
        self.parts[at].wanted = None;
        if self.parts[at].lines.is_empty() {
            self.parts.remove(at);
        }
        if self.parts.is_empty() {
            return Err(Error::Invalid("there is nothing in that plan".into()));
        }
        if self.to_plan().is_none() {
            self.all_planned();
        }
        Ok(())
    }

    fn all_planned(&mut self) {
        self.wish.clear();
        self.stage = if self.straight_on { SetStage::Write } else { SetStage::Planned };
    }

    /// Take the plan as the person has it now. A line that is new, or not
    /// what it was, is theirs from here on.
    pub fn edit_plan(&mut self, title: String, parts: Vec<SetPart>) -> Result<()> {
        self.at(SetStage::Planned)?;
        let was: HashSet<String> = self.lines().map(|(_, line)| line.text.clone()).collect();
        let mut edited = Vec::new();
        for part in parts {
            let lines: Vec<SetLine> = part
                .lines
                .into_iter()
                .filter_map(|line| {
                    let text = tidy(line.text, MAX_LINE_BYTES);
                    let theirs = line.theirs || !was.contains(&text);
                    // Words that were found for another line are not for this.
                    let quote = if theirs { String::new() } else { line.quote };
                    let from = line.from.filter(|_| !quote.is_empty());
                    (!text.is_empty()).then(|| SetLine {
                        text,
                        quote,
                        from,
                        theirs,
                        ..SetLine::default()
                    })
                })
                .collect();
            let name = tidy(part.name, MAX_NAME_BYTES);
            if !lines.is_empty() {
                let name = if name.is_empty() { "Cards".to_string() } else { name };
                edited.push(SetPart {
                    name,
                    covers: tidy(part.covers, MAX_AIM_BYTES),
                    wanted: None,
                    lines,
                });
            }
        }
        self.title = tidy(title, MAX_NAME_BYTES);
        self.parts = edited;
        self.validate()
    }

    /// Ask for another plan, with what should be different.
    pub fn replan(&mut self, wish: &str) -> Result<()> {
        self.at(SetStage::Planned)?;
        self.wish = tidy(wish.to_string(), MAX_AIM_BYTES);
        self.stage = SetStage::Plan;
        Ok(())
    }

    /// Go on from the plan to the cards.
    pub fn write(&mut self) -> Result<()> {
        self.at(SetStage::Planned)?;
        if self.lines().next().is_none() {
            return Err(Error::Invalid("there is nothing in the plan to write".into()));
        }
        self.stage = SetStage::Write;
        Ok(())
    }

    /// Put the cards written for `asked` on their lines. `asked` is in the
    /// order the lines were numbered in, from 1. A line that got no card, or
    /// one that will not do, has had a try.
    pub fn take_written(&mut self, asked: &[LineAt], drafts: Vec<SetCardDraft>) -> usize {
        let mut wrote = 0;
        for draft in drafts {
            let Some(at) = number(draft.card).and_then(|n| asked.get(n)) else { continue };
            let card = card_of(&draft.statement, &draft.questions);
            if let (Some(line), Some(card)) = (self.line_mut(*at), card)
                && line.card.is_none()
            {
                line.card = Some(card);
                wrote += 1;
            }
        }
        for at in asked {
            if let Some(line) = self.line_mut(*at).filter(|line| line.card.is_none()) {
                line.tries += 1;
            }
        }
        wrote
    }

    /// Do what a review of `asked` says, in the order the cards were numbered
    /// in, from 1. Every card it was shown has then been looked at.
    pub fn take_review(&mut self, asked: &[LineAt], review: ReviewDraft) {
        for change in review.changes {
            let Some(at) = number(change.card).and_then(|n| asked.get(n)) else { continue };
            self.change(*at, &change);
        }
        for at in asked {
            if let Some(card) = self.line_mut(*at).and_then(|line| line.card.as_mut()) {
                card.reviewed = true;
            }
        }
    }

    /// Do what the last look says, and wait for the person.
    pub fn take_last(&mut self, asked: &[LineAt], last: LastDraft) {
        for change in last.changes {
            let Some(at) = number(change.card).and_then(|n| asked.get(n)) else { continue };
            self.change(*at, &change);
        }
        self.add_missing(asked, last.added.into_iter().take(10));
        self.drop_repeats();
        self.warn_unfounded();
        self.stage = SetStage::Ready;
    }

    /// Say so on each card of a set written from something whose words were not
    /// found in it. What the person asked for themselves needs none.
    fn warn_unfounded(&mut self) {
        if self.from == SetFrom::Nothing {
            return;
        }
        for line in self.parts.iter_mut().flat_map(|part| &mut part.lines) {
            let unfounded = line.quote.is_empty() && !line.theirs;
            if let Some(card) = line.card.as_mut().filter(|card| unfounded && card.note.is_empty())
            {
                card.note = "Jatayu didn’t find the words this rests on.".into();
            }
        }
    }

    /// Take what was read on the web for it, and go on to the plan.
    pub fn take_material(&mut self, material: Vec<SetMaterial>) {
        self.material = material;
        self.material.truncate(MAX_MATERIALS);
        for material in &mut self.material {
            clip(&mut material.label, MAX_NAME_BYTES);
            clip(&mut material.text, MATERIAL_CHARS * 4);
        }
        self.stage = SetStage::Plan;
    }

    /// Ask once more for the lines that were given up on.
    pub(super) fn ask_again(&mut self) {
        for line in self.parts.iter_mut().flat_map(|part| &mut part.lines) {
            line.tries = 0;
        }
    }

    /// Do one thing a review says. A line the person wrote is theirs: its card
    /// is never left out, and one that was put right says so.
    fn change(&mut self, at: LineAt, change: &ChangeDraft) {
        let Some(line) = self.line_mut(at) else { return };
        let theirs = line.theirs;
        let Some(card) = line.card.as_mut() else { return };
        let why = tidy(change.why.clone(), MAX_AIM_BYTES);
        let other = card_of(&change.statement, &change.questions);
        match change.what.trim().to_lowercase().as_str() {
            "fix" => match other {
                Some(fixed) => {
                    *card = fixed;
                    if theirs {
                        card.note = why;
                    }
                }
                // One that says what is wrong and gives no card to put in its
                // place leaves it for the person to look at.
                None => card.note = why,
            },
            "drop" => {
                card.left_out = !theirs;
                card.note = why;
            }
            "unsure" => {
                if let Some(other) = other {
                    *card = other;
                }
                card.note = why;
            }
            _ => {}
        }
        if card.left_out && card.note.is_empty() {
            card.note = "Another card says it already.".into();
        }
    }

    /// Put in the cards that were missing, each after the card it is best
    /// learned after, and at the end when that is not said.
    fn add_missing(&mut self, asked: &[LineAt], added: impl Iterator<Item = SetCardDraft>) {
        let mut room = MAX_SET_CARDS.saturating_sub(self.lines().count());
        let mut seen: HashSet<String> =
            self.cards().map(|(_, card)| words_of(&card.statement)).collect();
        let end = self.parts.last().map_or((0, 0), |part| (self.parts.len() - 1, part.lines.len()));
        let mut missing = Vec::new();
        for draft in added {
            let after = number(draft.card).and_then(|n| asked.get(n));
            let at = after.map_or(end, |&(part, line)| (part, line + 1));
            let Some(mut card) = card_of(&draft.statement, &draft.questions) else { continue };
            if room == 0 || !seen.insert(words_of(&card.statement)) {
                continue;
            }
            room -= 1;
            card.reviewed = true;
            let line = SetLine {
                text: card.statement.clone(),
                extra: true,
                card: Some(card),
                ..SetLine::default()
            };
            missing.push((at, line));
        }
        // From the end, so that none moves the place of another.
        missing.sort_by_key(|(at, _)| *at);
        for ((part, line), missing) in missing.into_iter().rev() {
            if let Some(part) = self.parts.get_mut(part) {
                part.lines.insert(line.min(part.lines.len()), missing);
            }
        }
    }

    /// Take out the cards that say word for word what an earlier one does.
    fn drop_repeats(&mut self) {
        let mut seen = HashSet::new();
        let mut repeats = 0;
        for part in &mut self.parts {
            part.lines.retain(|line| {
                let Some(card) = line.card.as_ref().filter(|card| !card.left_out) else {
                    return true;
                };
                let new = seen.insert(words_of(&card.statement));
                repeats += u32::from(!new);
                new
            });
        }
        self.parts.retain(|part| !part.lines.is_empty());
        self.repeats += repeats;
    }

    /// Change one of its cards, or leave it out, or put it back.
    pub fn edit_card(
        &mut self,
        at: LineAt,
        statement: Option<String>,
        questions: Option<Vec<PracticeQuestion>>,
        left_out: Option<bool>,
    ) -> Result<()> {
        self.at(SetStage::Ready)?;
        let card = self
            .line_mut(at)
            .and_then(|line| line.card.as_mut())
            .ok_or_else(|| Error::Invalid("there is no such card in the set".into()))?;
        let words = statement.is_some() || questions.is_some();
        if let Some(statement) = statement {
            card.statement = tidy(statement, MAX_STATEMENT_BYTES);
        }
        if let Some(mut questions) = questions {
            questions.sort_by_key(|q| q.rung);
            card.questions = questions;
        }
        // Read and put right by the person: there is nothing left to warn of.
        if words || left_out == Some(false) {
            card.note.clear();
        }
        if let Some(left_out) = left_out {
            card.left_out = left_out;
        }
        self.validate()
    }

    /// Its cards as cards of their own, in the topic, in order. `id` is the
    /// set's own, which the cards remember they came with.
    pub fn to_items(
        &self,
        id: PracticeItemId,
        topic: Option<PracticeTopicId>,
        now: Timestamp,
    ) -> Vec<PracticeItem> {
        let made = |(n, (line, card)): (usize, (&SetLine, &SetCard))| {
            let mut made = PracticeCard::new(card.statement.clone());
            made.questions = card.questions.clone();
            made.passage = line.quote.clone();
            made.as_is = true;
            made.source = Some(PracticeSource {
                label: self.title.clone(),
                link: self.link(line).or(Some(PracticeLink::Item { id })),
            });
            made.batch = Some(CardBatch { id: id.to_string(), ..CardBatch::default() });
            // A moment apart, so that they are begun in the set's order.
            let at = now.checked_add((n as i64).microseconds()).unwrap_or(now);
            PracticeItem::new(topic, self.origin(line), PracticeBody::Card(made), at)
        };
        self.cards().enumerate().map(made).collect()
    }

    fn material_of(&self, line: &SetLine) -> Option<&SetMaterial> {
        line.from.and_then(|from| self.material.get(from as usize))
    }

    fn link(&self, line: &SetLine) -> Option<PracticeLink> {
        if line.quote.is_empty() {
            return None;
        }
        match &self.from {
            SetFrom::Nothing => None,
            SetFrom::Web => self
                .material_of(line)
                .filter(|material| material.url.starts_with("http"))
                .map(|material| PracticeLink::Web { url: material.url.clone() }),
            SetFrom::File { file_id, .. } => {
                Some(PracticeLink::File { id: *file_id, page: None, block: None, seconds: None })
            }
        }
    }

    /// Whose words a card is made of. A set written from somebody else's is
    /// theirs, whether or not the line says where.
    fn origin(&self, line: &SetLine) -> PracticeOrigin {
        match &self.from {
            SetFrom::Nothing => PracticeOrigin::Prepared,
            SetFrom::File { label, .. } => PracticeOrigin::Imported { from: label.clone() },
            SetFrom::Web => PracticeOrigin::Imported {
                from: self
                    .material_of(line)
                    .map_or_else(|| "the web".to_string(), |material| material.label.clone()),
            },
        }
    }

    /// What a model still has to do to it, for the item it is in.
    pub fn work(&self) -> Option<PracticeWork> {
        self.stage.is_working().then_some(PracticeWork::Prepare)
    }

    /// It is at `stage`, or an error in words for whoever asked.
    pub fn at(&self, stage: SetStage) -> Result<()> {
        if self.stage == stage {
            return Ok(());
        }
        Err(Error::Invalid(
            match self.stage {
                SetStage::Added => "those cards have already been added",
                SetStage::Planned => "the plan is waiting to be looked at",
                SetStage::Ready => "the cards are already written",
                _ => "Jatayu is still working on that set",
            }
            .into(),
        ))
    }

    pub(super) fn validate(&self) -> Result<()> {
        if self.about.trim().is_empty() {
            return Err(Error::Invalid("say what you want to learn".into()));
        }
        fits("what a set is about", &self.about, MAX_AIM_BYTES)?;
        fits("what you know already", &self.known, MAX_AIM_BYTES)?;
        fits("a set’s title", &self.title, MAX_NAME_BYTES)?;
        fits("why a set is what it is", &self.why, MAX_AIM_BYTES)?;
        fits("what should be different", &self.wish, MAX_AIM_BYTES)?;
        if self.wanted.is_some_and(|n| !(MIN_SET_CARDS..=MAX_SET_CARDS).contains(&(n as usize))) {
            return Err(Error::Invalid(format!(
                "a set may have between {MIN_SET_CARDS} and {MAX_SET_CARDS} cards"
            )));
        }
        if let SetFrom::File { label, .. } = &self.from {
            fits("what a document is called", label, MAX_AIM_BYTES)?;
        }
        if self.material.len() > MAX_MATERIALS {
            return Err(Error::Invalid(format!("a set may rest on {MAX_MATERIALS} pages at most")));
        }
        for material in &self.material {
            fits("what was read for a set", &material.text, MATERIAL_CHARS * 4)?;
        }
        if self.parts.len() > MAX_SET_PARTS || self.lines().count() > MAX_SET_CARDS {
            return Err(Error::Invalid(format!(
                "a set may have at most {MAX_SET_CARDS} cards in {MAX_SET_PARTS} parts"
            )));
        }
        for part in &self.parts {
            fits("a part’s name", &part.name, MAX_NAME_BYTES)?;
            fits("what a part covers", &part.covers, MAX_AIM_BYTES)?;
            for line in &part.lines {
                fits("a line of the plan", &line.text, MAX_STATEMENT_BYTES)?;
                fits("the words a line rests on", &line.quote, MAX_PASSAGE_BYTES)?;
                let Some(card) = &line.card else { continue };
                if card.statement.trim().is_empty() {
                    return Err(Error::Invalid("a card needs something to remember".into()));
                }
                fits("a card’s statement", &card.statement, MAX_STATEMENT_BYTES)?;
                fits("a note on a card", &card.note, MAX_AIM_BYTES)?;
                if card.questions.is_empty() || card.questions.len() > MAX_QUESTIONS {
                    return Err(Error::Invalid(format!(
                        "a card in a set needs between one and {MAX_QUESTIONS} questions"
                    )));
                }
                card.questions.iter().try_for_each(PracticeQuestion::validate)?;
            }
        }
        Ok(())
    }
}

impl SetPart {
    /// Add lines a model planned, and say how many were there already, word
    /// for word. One of `theirs` is passed over and not counted: it is coming
    /// back by itself.
    fn take_lines(
        &mut self,
        drafts: Vec<LineDraft>,
        room: &mut usize,
        seen: &mut HashSet<String>,
        theirs: &HashSet<String>,
        material: &[Material],
    ) -> u32 {
        let mut repeats = 0;
        for draft in drafts {
            if *room == 0 || self.lines.len() >= MAX_PART_LINES {
                break;
            }
            let (text, quote, from) = match draft {
                LineDraft::Said(text) => (text, String::new(), None),
                LineDraft::Quoted { line, quote, from } => (line, quote, from.and_then(number)),
            };
            let text = tidy(text, MAX_LINE_BYTES);
            if text.is_empty() {
                continue;
            }
            let words = words_of(&text);
            if !seen.insert(words.clone()) {
                repeats += u32::from(!theirs.contains(&words));
                continue;
            }
            let quote = tidy(quote, MAX_LINE_BYTES);
            // Words that are not in the material are not kept as if they were.
            let found = if quote.is_empty() { None } else { find_in(material, &quote, from) };
            *room -= 1;
            self.lines.push(SetLine {
                text,
                quote: if found.is_some() { quote } else { String::new() },
                from: found,
                ..SetLine::default()
            });
        }
        repeats
    }
}

/// A number a model gave, counted from 1, as a place in a list.
fn number(n: i64) -> Option<usize> {
    usize::try_from(n).ok()?.checked_sub(1)
}

fn tidy(text: String, limit: usize) -> String {
    let mut text = text.trim().to_string();
    clip(&mut text, limit);
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::practice::Rung;
    use serde_json::json;

    fn plan(value: serde_json::Value) -> PlanDraft {
        serde_json::from_value(value).unwrap()
    }

    fn planned() -> PracticeSet {
        let mut set = PracticeSet::new("poker", SetFrom::Nothing);
        let draft = plan(json!({ "title": "Poker", "why": "Enough to begin.", "parts": [
            { "name": "Odds", "covers": "Numbers.", "lines": ["Nine outs are 35%.", "Four are 17%.", "nine outs are 35%"] },
            { "name": "Position", "lines": ["The button acts last.", "Known already."] },
        ] }));
        set.take_plan(draft, &HashSet::from([words_of("Known already")]), &[]).unwrap();
        set
    }

    fn drafts(value: serde_json::Value) -> Vec<SetCardDraft> {
        serde_json::from_value(value).unwrap()
    }

    fn texts(set: &PracticeSet) -> Vec<&str> {
        set.lines().map(|(_, line)| line.text.as_str()).collect()
    }

    fn ask(text: &str) -> serde_json::Value {
        json!([{ "rung": "recall", "ask": format!("{text}?"), "answer": text }])
    }

    #[test]
    fn a_plan_keeps_each_line_once_and_none_the_topic_has() {
        let set = planned();
        assert_eq!(set.stage, SetStage::Planned);
        assert_eq!(texts(&set), ["Nine outs are 35%.", "Four are 17%.", "The button acts last."]);
        assert_eq!((set.repeats, set.planned(), set.written()), (2, 3, 0));
        assert_eq!(set.work(), None);
        set.validate().unwrap();
    }

    #[test]
    fn a_long_plan_comes_a_part_at_a_time() {
        let mut set = PracticeSet::new("anatomy", SetFrom::Nothing);
        set.straight_on = true;
        let draft = plan(json!({ "title": "Anatomy", "parts": [
            { "name": "Bones", "cards": 90 }, { "name": "Muscles", "cards": 40 }, { "name": "", "cards": 9 },
        ] }));
        set.take_plan(draft, &HashSet::new(), &[]).unwrap();
        assert_eq!((set.stage, set.to_plan(), set.planned()), (SetStage::Lines, Some(0), 100));
        let lines = |n: usize| (0..n).map(|n| LineDraft::Said(format!("Bone {n}"))).collect();
        set.take_lines(0, lines(70), &HashSet::new(), &[]).unwrap();
        assert_eq!(set.parts[0].lines.len(), MAX_PART_LINES);
        assert_eq!((set.stage, set.to_plan()), (SetStage::Lines, Some(1)));
        set.take_lines(1, vec![LineDraft::Said("Biceps".into())], &HashSet::new(), &[]).unwrap();
        assert_eq!(set.stage, SetStage::Write, "it was told to go straight on");
    }

    #[test]
    fn a_part_with_nothing_new_in_it_does_not_hold_up_the_others() {
        let mut set = PracticeSet::new("anatomy", SetFrom::Nothing);
        let parts = json!({ "title": "Anatomy", "parts": [
            { "name": "Bones", "cards": 60 }, { "name": "Muscles", "cards": 60 },
        ] });
        set.take_plan(plan(parts.clone()), &HashSet::new(), &[]).unwrap();
        let femur = || vec![LineDraft::Said("The femur is the longest.".into())];
        set.take_lines(0, femur(), &HashSet::new(), &[]).unwrap();
        set.take_lines(1, femur(), &HashSet::new(), &[]).unwrap();
        assert_eq!((set.parts.len(), set.repeats), (1, 1));
        assert_eq!((set.stage, set.to_plan()), (SetStage::Planned, None));

        let known = HashSet::from([words_of("The femur is the longest.")]);
        set.stage = SetStage::Plan;
        set.take_plan(plan(parts), &known, &[]).unwrap();
        set.take_lines(0, femur(), &known, &[]).unwrap();
        assert_eq!(set.to_plan(), Some(0), "the other has moved up");
        assert!(set.take_lines(0, femur(), &known, &[]).is_err(), "nothing in any of them");
    }

    #[test]
    fn a_part_with_a_line_of_theirs_still_gets_the_rest_of_its_lines() {
        let mut set = planned();
        let mut parts = set.parts.clone();
        parts[0].lines[1].text = "Four outs are 17% by the river.".into();
        set.edit_plan("Poker".into(), parts).unwrap();
        set.replan("many more").unwrap();
        let draft = plan(json!({ "title": "Poker", "parts": [
            { "name": "Odds", "cards": 60 }, { "name": "Position", "cards": 60 },
        ] }));
        set.take_plan(draft, &HashSet::new(), &[]).unwrap();
        assert_eq!((set.stage, set.to_plan(), set.planned()), (SetStage::Lines, Some(0), 121));
        assert_eq!(set.wish, "many more", "what each part is still to be told");
        let lines = |of: &str| (0..60).map(|n| LineDraft::Said(format!("{of} {n}"))).collect();
        set.take_lines(0, lines("Odds"), &HashSet::new(), &[]).unwrap();
        assert_eq!((set.parts[0].lines.len(), set.to_plan()), (MAX_PART_LINES, Some(1)));
        set.take_lines(1, lines("Position"), &HashSet::new(), &[]).unwrap();
        assert_eq!((set.stage, set.planned()), (SetStage::Planned, MAX_PART_LINES + 60));
        assert_eq!(set.wish, "");
    }

    #[test]
    fn what_the_person_wrote_outlives_a_new_plan() {
        let mut set = planned();
        let mut parts = set.parts.clone();
        parts[0].lines[1].text = "Four outs are 17% by the river.".into();
        parts[1].lines.push(SetLine { text: "Fold more early.".into(), ..SetLine::default() });
        set.edit_plan("Poker odds".into(), parts).unwrap();
        let theirs = |set: &PracticeSet| set.lines().filter(|(_, l)| l.theirs).count();
        assert_eq!(theirs(&set), 2);
        set.replan(" less on odds ").unwrap();
        assert_eq!((set.stage, set.wish.as_str()), (SetStage::Plan, "less on odds"));
        assert!(set.write().is_err(), "it is being planned");

        let draft = plan(json!({ "title": "Poker", "parts": [
            { "name": "Position", "lines": ["The blinds act last before the flop.", "Fold more early."] },
        ] }));
        set.take_plan(draft, &HashSet::new(), &[]).unwrap();
        assert_eq!(
            texts(&set),
            [
                "The blinds act last before the flop.",
                "Four outs are 17% by the river.",
                "Fold more early.",
            ],
        );
        assert_eq!((theirs(&set), set.repeats, set.wish.as_str()), (2, 0, ""));
    }

    #[test]
    fn a_line_keeps_only_words_that_are_in_the_material() {
        let mut set = PracticeSet::new("futures", SetFrom::Web);
        assert_eq!(set.stage, SetStage::Research);
        set.material = vec![SetMaterial {
            label: "The book".into(),
            url: "https://example.com/book".into(),
            text: "A future does nothing until polled.".into(),
        }];
        set.stage = SetStage::Plan;
        let draft = plan(json!({ "title": "Futures", "parts": [{ "name": "Lazy", "lines": [
            { "line": "Futures are lazy.", "quote": "does nothing until polled", "from": 1 },
            { "line": "Futures are fast.", "quote": "is fast", "from": 1 },
        ] }] }));
        let text = set.material[0].text.clone();
        set.take_plan(draft, &HashSet::new(), &[Material::new(&text)]).unwrap();
        let lines = &set.parts[0].lines;
        assert_eq!(
            (lines[0].quote.as_str(), lines[0].from),
            ("does nothing until polled", Some(0))
        );
        assert_eq!((lines[1].quote.as_str(), lines[1].from), ("", None));

        set.write().unwrap();
        let asked = set.to_write(10);
        let wrote =
            json!([{ "line": 1, "statement": "Futures are lazy.", "questions": ask("Lazy") }]);
        assert_eq!(set.take_written(&asked, drafts(wrote)), 1);
        let items = set.to_items(PracticeItemId::new(), None, Timestamp::now());
        assert_eq!(items[0].origin, PracticeOrigin::Imported { from: "The book".into() });
        let card = items[0].card().unwrap();
        assert_eq!(card.passage, "does nothing until polled");
        let link = card.source.as_ref().unwrap().link.clone();
        assert_eq!(link, Some(PracticeLink::Web { url: "https://example.com/book".into() }));
    }

    #[test]
    fn a_line_they_wrote_is_neither_dropped_nor_quietly_changed() {
        let mut set = planned();
        let mut parts = set.parts.clone();
        parts[0].lines[0].text = "Nine outs are 45%.".into();
        set.edit_plan("Poker".into(), parts).unwrap();
        set.write().unwrap();
        let asked = set.to_write(9);
        let wrote: Vec<_> = (1..=3)
            .map(|n| json!({ "line": n, "statement": format!("Card {n}."), "questions": ask("A") }))
            .collect();
        set.take_written(&asked, drafts(json!(wrote)));
        let review = |what: &str| -> ReviewDraft {
            let change = |n| {
                json!({ "card": n, "what": what, "why": "It is 35%.",
                        "statement": "Nine outs are 35%.", "questions": ask("35%") })
            };
            serde_json::from_value(json!({ "changes": [change(1), change(2)] })).unwrap()
        };
        let said = |set: &PracticeSet, n: usize| {
            let card = set.parts[0].lines[n].card.clone().unwrap();
            (card.statement, card.note, card.left_out)
        };
        let is = |statement: &str, note: &str, out| (statement.to_string(), note.to_string(), out);
        let mut dropped = set.clone();
        dropped.take_review(&asked, review("drop"));
        assert_eq!(said(&dropped, 0), is("Card 1.", "It is 35%.", false));
        assert_eq!(said(&dropped, 1), is("Card 2.", "It is 35%.", true));
        set.take_review(&asked, review("fix"));
        assert_eq!(said(&set, 0), is("Nine outs are 35%.", "It is 35%.", false));
        assert_eq!(said(&set, 1), is("Nine outs are 35%.", "", false));
    }

    #[test]
    fn a_quotation_is_found_however_it_was_copied() {
        let text = "Chapter 1\n\nA future — “lazy” by design —\ndoes nothing until it is \
                    polled. The caf\u{e9} is closed. Dropping it cancels whatever it was doing: a well-\nknown inter-\nesting thing";
        let material = Material::new(text);
        let found = |quote: &str| material.find(quote).map(|range| &text[range]);
        assert_eq!(
            found("a future - \"lazy\" by design - does nothing"),
            Some("A future — “lazy” by design —\ndoes nothing"),
        );
        assert_eq!(found("The cafe\u{301} is closed"), Some("The café is closed"));
        assert_eq!(
            found("a well-known interesting thing"),
            Some("a well-\nknown inter-\nesting thing")
        );
        let spliced = found("does nothing until it is polled ... cancels whatever it was doing");
        assert!(spliced.is_some_and(|s| s.starts_with("does") && s.ends_with("doing")));
        assert_eq!(found("does … doing"), None, "too little to say where it is from");
        assert_eq!(found("cancels whatever it was doing … does nothing until it is"), None);
        assert_eq!((found(""), found("…"), found("polled")), (None, None, None));
        let range = material.find("until it is polled").unwrap();
        assert_eq!(material.around(&range, 9), "nothing until it is polled. The");
        assert_eq!(material.around(&range, 9_999), text);
    }

    #[test]
    fn cards_are_written_reviewed_and_looked_at_once_more() {
        let mut set = planned();
        set.write().unwrap();
        let asked = set.to_write(2);
        assert_eq!(asked, [(0, 0), (0, 1)]);
        let wrote = json!([
            { "line": 1, "statement": "Nine outs are 35%.", "questions": ask("35%") },
            { "line": 2, "statement": "Nothing to ask.", "questions": [] },
            { "line": 7, "statement": "Nobody asked.", "questions": ask("no") },
        ]);
        assert_eq!(set.take_written(&asked, drafts(wrote)), 1);
        assert_eq!(set.to_write(9), [(0, 1), (1, 0)], "asked for once more");
        let asked = set.to_write(9);
        let wrote =
            json!([{ "line": 2, "statement": "The button acts last.", "questions": ask("Last") }]);
        set.take_written(&asked, drafts(wrote));
        assert!(set.to_write(9).is_empty(), "two tries, and it is left as a line");

        let asked = set.to_review(9);
        assert_eq!(asked, [(0, 0), (1, 0)]);
        let review: ReviewDraft = serde_json::from_value(json!({
            "worked": [{ "card": 1, "working": "9 × 4", "agrees": true }],
            "changes": [
                { "card": 1, "what": "fix", "why": "By the river.", "statement": "Nine outs are 35% by the river.", "questions": ask("35%") },
                { "card": 2, "what": "unsure", "why": "Not before the flop." },
            ],
        }))
        .unwrap();
        set.take_review(&asked, review);
        assert!(set.to_review(9).is_empty());
        assert_eq!(
            set.parts[0].lines[0].card.as_ref().unwrap().statement,
            "Nine outs are 35% by the river."
        );

        let asked: Vec<LineAt> =
            set.lines().filter(|(_, line)| line.card.is_some()).map(|(at, _)| at).collect();
        let last: LastDraft = serde_json::from_value(json!({
            "changes": [{ "card": 2, "what": "drop", "why": "Said already." }],
            "added": [
                { "statement": "nine outs are 35% by the river", "questions": ask("x") },
                { "statement": "Price against chance.", "questions": ask("Price") },
                { "after": 1, "statement": "Outs are counted once.", "questions": ask("Once") },
                { "after": 1, "statement": "An out can be tainted.", "questions": ask("Tainted") },
            ],
        }))
        .unwrap();
        set.take_last(&asked, last);
        assert_eq!(set.stage, SetStage::Ready);
        let kept: Vec<&str> = set.cards().map(|(_, card)| card.statement.as_str()).collect();
        assert_eq!(
            kept,
            [
                "Nine outs are 35% by the river.",
                "Outs are counted once.",
                "An out can be tainted.",
                "Price against chance.",
            ],
            "each where it is learned, and one with no place at the end",
        );
        assert!(set.parts[0].lines[1].extra && set.parts[1].lines[1].extra);
        set.validate().unwrap();

        set.edit_card((1, 0), None, None, Some(false)).unwrap();
        assert_eq!(set.cards().count(), 5, "put back");
        let topic = PracticeTopicId::new();
        let id = PracticeItemId::new();
        let items = set.to_items(id, Some(topic), Timestamp::now());
        assert!(items.windows(2).all(|two| two[0].created_at < two[1].created_at));
        for mut item in items {
            item.validate().unwrap();
            item.begin_card().unwrap();
            assert_eq!(item.work, None, "nothing more is written for it");
            let card = item.card().unwrap();
            assert_eq!(card.batch.as_ref().unwrap().id, id.to_string());
            assert_eq!(card.questions[0].rung, Rung::Recall);
            assert_eq!(item.origin, PracticeOrigin::Prepared);
        }
    }
}
