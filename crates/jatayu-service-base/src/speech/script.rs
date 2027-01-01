//! What a voice is handed: a sentence of plain prose, with a little in it that
//! says how it is to be said and is never shown.
//!
//! Three marks, and nothing else:
//!
//! - **`{word|respelling}`**: say `word` the way `respelling` spells it, in
//!   plain letters with hyphens between the syllables and the stressed one in
//!   capitals -- `{Siobhan|shiv-AWN}`. A spoken reply writes these itself (the
//!   core's note to a spoken turn asks for them), and [`Book::mark`] writes
//!   them for the words the person has said how to say ([`Pronunciation`]).
//!   Each voice says the respelling its own way: Kokoro turns it into its
//!   phonemes, syllable by syllable, and the others read it as letters
//!   ([`respelled`]).
//! - **`[laugh]`** and the other [`Cue`]s: something for the voice to do
//!   rather than say. Exactly those words in square brackets; any other
//!   bracket is only a bracket, said and shown as written. A spoken turn is
//!   told of the ones its voice can do, and each voice writes them as its
//!   model takes them ([`Dialect`]) or leaves them out. So a tag no voice
//!   here knows is not one of Jatayu's, and one a voice cannot do is dropped:
//!   either way nothing is read out that was meant to be acted.
//! - **[`LINE_END`]** at the end of a sentence: it ended a line -- an item of a
//!   list, the end of a paragraph -- which [`pause_after`] gives a longer
//!   pause than a full stop. The splitter in [`super::text`] puts it there,
//!   since by the time a sentence is cut the line break is gone.
//!
//! Everything a sentence becomes other than audio -- the reply on screen and
//! as kept, what was heard of it, what the microphone is compared with --
//! goes through [`shown`] first, which leaves the word and drops the rest.
//! [`Shown`] does the same for a reply as it streams, holding back a `{` or
//! `[` until it is known whether it opens a mark, and the spaces before one
//! until it is known whether they stay: a cue left out takes a space with it,
//! so none is doubled, left before a full stop or left at the start of a line.
//!
//! # Whose marks are said
//!
//! A mark has the voice say something other than what is shown, so only the
//! assistant's own spoken reply is said with its marks, and the person's own
//! pronunciations. Everything else a voice says -- a question about a call it
//! is about to make, something read aloud, an update, Listen -- is made
//! [`inert`] first and said as written: a stranger's text cannot make a
//! question say one thing while another is sent, or a mail read aloud say
//! what it does not, or laugh in the middle of it. A reply written after
//! reading a stranger's words could
//! still be led into marking a word with another; a respelling holds only
//! letters, spaces, hyphens and apostrophes, and no more words than the word
//! it is for and one more, of at most [`MAX_PRONOUNCED_WORDS`]
//! ([`Pronunciation::validate`] holds the person's to the same), which keeps
//! that to a word or two, and nothing that approves anything is said with
//! marks.
//!
//! A `{` that does not open a well-formed mark is only a brace, said and shown
//! as the text has it.
//!
//! # Pauses
//!
//! A voice's own pause between sentences is whatever its model leaves at the
//! end of a clip, which differs wildly: Phonon leaves half a second or more
//! after each, Kokoro next to nothing, so lists ran together on one and
//! replies dragged on the other. [`pause_after`] says how long the pause after
//! a sentence should be, from how it ends, and the voice's own silence is
//! trimmed so that this is what is heard. See `super::synth::Delivery`.

use super::numbers;
use jatayu_core::speech::{
    Cue, MAX_PRONOUNCED_CHARS, MAX_PRONOUNCED_WORDS, MAX_SAY_CHARS, Pronunciation,
};
use std::ops::Range;
use std::sync::{Arc, RwLock};
use std::time::Duration;

/// Closes a sentence that ended a line. Not white space, so trimming a
/// sentence keeps it.
pub const LINE_END: char = '¶';

/// What ends a sentence in the scripts that do not use `.`, `!` and `?`,
/// whatever comes after it: Chinese and Japanese, Hindi and most of India's,
/// Urdu and Arabic.
pub const SENTENCE_ENDS: [char; 6] = ['。', '！', '？', '।', '۔', '؟'];

/// One stretch of a sentence: prose, a word and how to say it, or a cue.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Piece<'a> {
    Plain(&'a str),
    Say { word: &'a str, sound: &'a str },
    Cue(Cue),
}

/// Each stretch of `text`, prose or mark, in order, with where it is in
/// bytes; and where a `{` or `[` at the end may yet open a mark, if one does.
/// The one reading of marks everything here shares.
fn scan(text: &str) -> (Vec<(Range<usize>, Piece<'_>)>, Option<usize>) {
    let mut out = Vec::new();
    let mut plain_from = 0;
    let mut at = 0;
    let mut unfinished = None;
    while let Some(open) = text[at..].find(OPENERS).map(|i| at + i) {
        match mark_at(&text[open..]) {
            Mark::Whole { len, piece } => {
                if open > plain_from {
                    out.push((plain_from..open, Piece::Plain(&text[plain_from..open])));
                }
                out.push((open..open + len, piece));
                at = open + len;
                plain_from = at;
            }
            Mark::Unfinished => {
                unfinished.get_or_insert(open);
                at = open + 1;
            }
            Mark::Not => at = open + 1,
        }
    }
    if plain_from < text.len() {
        out.push((plain_from..text.len(), Piece::Plain(&text[plain_from..])));
    }
    (out, unfinished)
}

/// `text` cut into prose and marks, in order. [`LINE_END`] is prose here:
/// it is the caller's to take off first.
pub fn pieces(text: &str) -> Vec<Piece<'_>> {
    scan(text).0.into_iter().map(|(_, piece)| piece).collect()
}

/// Where in `text` each mark is, in bytes from its `{` or `[` through what
/// closes it.
pub fn marks(text: &str) -> Vec<Range<usize>> {
    scan(text)
        .0
        .into_iter()
        .filter(|(_, p)| !matches!(p, Piece::Plain(_)))
        .map(|(r, _)| r)
        .collect()
}

/// Where a `{` or `[` in `text` begins that more text could still close into
/// a mark, if one does: what a splitter waits for before cutting after it.
pub fn unfinished_mark(text: &str) -> Option<usize> {
    scan(text).1
}

/// How many bytes of `text` the cue it starts with takes, if it starts with
/// one.
pub fn leading_cue(text: &str) -> Option<usize> {
    match text.starts_with('[').then(|| mark_at(text)) {
        Some(Mark::Whole { len, .. }) => Some(len),
        _ => None,
    }
}

/// `text` as it is shown: each word said differently its word, no cue, and no
/// [`LINE_END`].
pub fn shown(text: &str) -> String {
    rendered(text, str::to_string, |word, _| word.to_string(), |_| None)
}

/// How one voice's model is written to.
#[derive(Debug, Clone, Copy)]
pub struct Dialect {
    /// The model's spelling of a cue; `None` for one it cannot do.
    pub cue: fn(Cue) -> Option<&'static str>,
    /// Characters the model reads as the start or end of a tag of its own,
    /// each with what prose is given in its place, so that no text can spell
    /// one.
    pub reserved: &'static [(char, char)],
    /// Whether the model is to be handed numbers as words ([`numbers`]).
    pub numbers_in_words: bool,
}

/// For a model that takes text and nothing else: a pause is an ellipsis,
/// which every voice waits at, and there is no acting.
pub const PLAIN: Dialect = Dialect {
    cue: |cue| match cue {
        Cue::Pause => Some("…"),
        _ => None,
    },
    reserved: &[],
    numbers_in_words: false,
};

/// `text` as the model `dialect` describes is to be given it: a word said
/// differently as its respelling, a cue as the model spells it or not at all,
/// and no [`LINE_END`].
pub fn written(text: &str, dialect: &Dialect) -> String {
    let prose = |plain: &str| -> String {
        let plain =
            if dialect.numbers_in_words { numbers::in_words(plain) } else { plain.to_string() };
        plain
            .chars()
            .map(|c| dialect.reserved.iter().find(|(from, _)| *from == c).map_or(c, |&(_, to)| to))
            .collect()
    };
    rendered(text, prose, |_, sound| respelled(sound), dialect.cue)
}

/// `text` with its prose as `prose` makes it, each word said differently as
/// `say` makes it from the word and its respelling, each cue as `cue` spells
/// it, or left out, and no [`LINE_END`]: for a voice whose marks a
/// [`Dialect`] cannot say.
pub fn rendered(
    text: &str,
    prose: impl Fn(&str) -> String,
    say: impl Fn(&str, &str) -> String,
    cue: impl Fn(Cue) -> Option<&'static str>,
) -> String {
    let mut out = String::with_capacity(text.len());
    let mut joiner = Joiner::default();
    for piece in pieces(text) {
        match piece {
            Piece::Plain(plain) => joiner.text(&prose(plain), &mut out),
            Piece::Say { word, sound } => joiner.mark(&say(word, sound), &mut out),
            Piece::Cue(c) => match cue(c) {
                Some(spelled) => joiner.mark(spelled, &mut out),
                None => joiner.leave_out(),
            },
        }
    }
    joiner.finish(&mut out);
    out
}

/// `text` cut into runs said in one tone, for a voice that takes a tone for a
/// whole request rather than a tag: a tone lasts to the end of the sentence
/// or line it opens. The tone's own cue is taken out; every other mark stays.
pub fn tones(text: &str) -> Vec<(Option<Cue>, String)> {
    fn push(runs: &mut Vec<(Option<Cue>, String)>, tone: Option<Cue>, text: &str) {
        match runs.last_mut() {
            Some((last, run)) if *last == tone => run.push_str(text),
            _ if !text.trim().is_empty() => runs.push((tone, text.to_string())),
            _ => {
                if let Some((_, run)) = runs.last_mut() {
                    run.push_str(text);
                }
            }
        }
    }
    let mut runs = Vec::new();
    let mut tone = None;
    for (range, piece) in scan(text).0 {
        match piece {
            Piece::Cue(cue) if cue.is_tone() => tone = Some(cue),
            Piece::Plain(plain) if tone.is_some() => match sentence_end(plain) {
                Some(end) => {
                    push(&mut runs, tone.take(), &plain[..end]);
                    push(&mut runs, None, &plain[end..]);
                }
                None => push(&mut runs, tone, plain),
            },
            _ => push(&mut runs, tone, &text[range]),
        }
    }
    runs
}

/// Where the first sentence or line of `plain` ends, if it does.
fn sentence_end(plain: &str) -> Option<usize> {
    let mut stopped = false;
    for (i, c) in plain.char_indices() {
        match c {
            '\n' | LINE_END => return Some(i + c.len_utf8()),
            c if SENTENCE_ENDS.contains(&c) => return Some(i + c.len_utf8()),
            '.' | '!' | '?' | '…' => stopped = true,
            '"' | '\'' | '”' | '’' | ')' if stopped => {}
            c if stopped && c.is_whitespace() => return Some(i),
            _ => stopped = false,
        }
    }
    stopped.then_some(plain.len())
}

/// `text` with nothing in it that could be a mark: every brace a bracket, and
/// the brackets round a cue's word round ones. For whatever a voice says that
/// the assistant did not write as its spoken reply -- see the module docs --
/// so that all of it is said, as written.
pub fn inert(text: &str) -> String {
    let mut out = text.replace('{', "(").replace('}', ")");
    if out.contains('[') {
        for cue in Cue::ALL {
            out = out.replace(&cue.written(), &format!("({})", cue.word()));
        }
    }
    out
}

/// Text put back together with cues left out of it: the one rule, for a whole
/// sentence and for a reply as it streams, of what becomes of the spaces round
/// a cue that is not there. It is fed a character at a time, so how the text
/// arrived cannot change what comes of it.
#[derive(Debug, Default)]
struct Joiner {
    /// Spaces not written yet: those before a cue left out, or at the end of
    /// what has come.
    before: String,
    /// The spaces after a cue left out, while what follows it is not known.
    after: Option<String>,
    /// Whether the last thing written leaves a word to follow it: nothing
    /// yet, a line break and an opening mark do not.
    mid_line: bool,
}

impl Joiner {
    fn text(&mut self, text: &str, out: &mut String) {
        for c in text.chars() {
            if matches!(c, ' ' | '\t') {
                self.after.as_mut().unwrap_or(&mut self.before).push(c);
                continue;
            }
            self.settle(Some(c), out);
            if c != LINE_END {
                out.push(c);
                self.mid_line = !matches!(c, '\n' | '\r' | '(' | '“');
            }
        }
    }

    /// A mark as it is written out: a word, a respelling or a model's tag,
    /// which is never punctuation that closes up to what is before it.
    fn mark(&mut self, written: &str, out: &mut String) {
        self.settle(Some('{'), out);
        self.text(written, out);
    }

    /// A cue was here, and is not now.
    fn leave_out(&mut self) {
        if let Some(after) = self.after.take()
            && self.before.is_empty()
            && self.mid_line
        {
            self.before = after;
        }
        self.after = Some(String::new());
    }

    /// Nothing more is coming.
    fn finish(&mut self, out: &mut String) {
        self.settle(None, out);
    }

    /// `next` is about to be written, or nothing is: write the spaces that
    /// stay ahead of it.
    fn settle(&mut self, next: Option<char>, out: &mut String) {
        match self.after.take() {
            None => out.push_str(&self.before),
            Some(after) => {
                let closes = next.is_none_or(|c| {
                    matches!(c, '.' | ',' | ';' | ':' | '!' | '?' | '…' | ')' | ']' | '}')
                        || SENTENCE_ENDS.contains(&c)
                        || matches!(c, '”' | '’' | '\n' | '\r' | LINE_END)
                        || (after.is_empty() && matches!(c, '"' | '\''))
                });
                if !closes {
                    let kept = !self.mid_line || !self.before.is_empty();
                    out.push_str(if kept { &self.before } else { &after });
                }
            }
        }
        self.before.clear();
    }
}

/// A respelling as a voice that reads letters should be given it: lower case,
/// since a run of capitals is read as letters ("AWN" as "A W N"), with the
/// hyphens kept between syllables so each is said as spelled rather than
/// guessed at as one long word. The stress the capitals marked is lost, which
/// is the price of not having it spelled out.
pub fn respelled(sound: &str) -> String {
    sound
        .split_whitespace()
        .map(|word| {
            word.split('-').filter(|s| !s.is_empty()).collect::<Vec<_>>().join("-").to_lowercase()
        })
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// A respelling's words, each a list of its syllables, lower case, with
/// whether each is the stressed one: written in capitals, or -- when a word
/// of several syllables marks none -- its first.
pub fn syllables(sound: &str) -> Vec<Vec<(String, bool)>> {
    sound
        .split_whitespace()
        .map(|word| {
            let parts: Vec<&str> = word.split('-').filter(|s| !s.is_empty()).collect();
            let capital = |s: &str| {
                s.chars().any(char::is_alphabetic)
                    && s.chars().filter(|c| c.is_alphabetic()).all(char::is_uppercase)
            };
            let marked = parts.len() > 1 && parts.iter().any(|s| capital(s));
            parts
                .iter()
                .enumerate()
                .map(|(i, s)| {
                    let stressed = if marked { capital(s) } else { parts.len() > 1 && i == 0 };
                    (s.to_lowercase(), stressed)
                })
                .collect::<Vec<_>>()
        })
        .filter(|w| !w.is_empty())
        .collect()
}

/// What opens a mark.
const OPENERS: [char; 2] = ['{', '['];

/// What the text after one of the [`OPENERS`] amounts to.
enum Mark<'a> {
    /// A whole mark, `len` bytes through what closes it.
    Whole { len: usize, piece: Piece<'a> },
    /// Nothing yet says it is not one: more text could close it.
    Unfinished,
    /// Not a mark: only a brace or a bracket.
    Not,
}

/// Whether `rest`, which starts with one of the [`OPENERS`], opens a mark.
fn mark_at(rest: &str) -> Mark<'_> {
    if rest.starts_with('[') { cue_at(rest) } else { word_at(rest) }
}

/// Whether `rest`, which starts with `[`, opens a cue.
fn cue_at(rest: &str) -> Mark<'_> {
    let body = &rest[1..];
    for cue in Cue::ALL {
        let word = cue.word();
        match body.strip_prefix(word) {
            Some(after) if after.starts_with(']') => {
                return Mark::Whole { len: word.len() + 2, piece: Piece::Cue(cue) };
            }
            Some("") => return Mark::Unfinished,
            None if word.starts_with(body) => return Mark::Unfinished,
            _ => {}
        }
    }
    Mark::Not
}

/// Whether `rest`, which starts with `{`, opens a mark. A word is up to
/// [`MAX_PRONOUNCED_CHARS`] of anything but braces, bars and line breaks, in
/// at most [`MAX_PRONOUNCED_WORDS`] words, with a letter or digit in it; a
/// respelling up to [`MAX_SAY_CHARS`] of letters, spaces, hyphens and
/// apostrophes, with a letter in it and no more words than the word's and
/// one more.
fn word_at(rest: &str) -> Mark<'_> {
    debug_assert!(rest.starts_with('{'));
    let body = &rest[1..];
    // Where the bar is, once it has come; and how many characters the part
    // being read has so far.
    let mut bar = None;
    let mut count = 0;
    for (i, c) in body.char_indices() {
        match (bar, c) {
            (None, '|') => {
                let word = &body[..i];
                if !word.chars().any(char::is_alphanumeric)
                    || word.split_whitespace().count() > MAX_PRONOUNCED_WORDS
                {
                    return Mark::Not;
                }
                bar = Some(i);
                count = 0;
            }
            (None, '{' | '}' | '\n' | '\r' | LINE_END) => return Mark::Not,
            (None, _) => {
                count += 1;
                if count > MAX_PRONOUNCED_CHARS {
                    return Mark::Not;
                }
            }
            (Some(b), '}') => {
                let (word, sound) = (&body[..b], &body[b + 1..i]);
                let words = word.split_whitespace().count();
                if !sound.chars().any(char::is_alphabetic)
                    || sound.split_whitespace().count() > words + 1
                {
                    return Mark::Not;
                }
                let piece = Piece::Say { word: word.trim(), sound: sound.trim() };
                return Mark::Whole { len: 1 + i + 1, piece };
            }
            (Some(_), c) => {
                count += 1;
                let sounding = c.is_alphabetic() || matches!(c, ' ' | '-' | '\'' | '’');
                if !sounding || count > MAX_SAY_CHARS {
                    return Mark::Not;
                }
            }
        }
    }
    Mark::Unfinished
}

/// A reply as it streams, as it is shown: [`shown`] of what has arrived, a
/// piece at a time. A `{` or `[` that may yet open a mark is held back until
/// it is known, as are spaces a cue might take with it; everything before
/// goes out as it comes.
#[derive(Debug, Default)]
pub struct Shown {
    raw: String,
    /// How much of `raw` has been dealt with, in bytes.
    settled: usize,
    joiner: Joiner,
}

impl Shown {
    pub fn new() -> Self {
        Self::default()
    }

    /// Streamed text in; what of it may be shown now out.
    pub fn push(&mut self, delta: &str) -> String {
        self.raw.push_str(delta);
        self.drain(false)
    }

    /// The reply now reads `text` (a retried step): all of it that may be
    /// shown, to replace what was.
    pub fn replace(&mut self, text: &str) -> String {
        *self = Self { raw: text.to_string(), ..Self::default() };
        self.drain(false)
    }

    /// The reply is over: whatever was held back, which is now only text.
    pub fn finish(&mut self) -> String {
        self.drain(true)
    }

    fn drain(&mut self, last: bool) -> String {
        let mut out = String::new();
        loop {
            let rest = &self.raw[self.settled..];
            let Some(open) = rest.find(OPENERS) else {
                self.joiner.text(rest, &mut out);
                self.settled = self.raw.len();
                break;
            };
            self.joiner.text(&rest[..open], &mut out);
            self.settled += open;
            let rest = &self.raw[self.settled..];
            match mark_at(rest) {
                Mark::Whole { len, piece } => {
                    match piece {
                        Piece::Say { word, .. } => self.joiner.mark(word, &mut out),
                        Piece::Cue(_) => self.joiner.leave_out(),
                        Piece::Plain(plain) => self.joiner.text(plain, &mut out),
                    }
                    self.settled += len;
                }
                Mark::Unfinished if !last => {
                    // A brace is shown whatever it turns out to open, so the
                    // spaces ahead of it need not wait with it.
                    if rest.starts_with('{') {
                        self.joiner.settle(Some('{'), &mut out);
                    }
                    break;
                }
                Mark::Unfinished | Mark::Not => {
                    self.joiner.text(&rest[..1], &mut out);
                    self.settled += 1;
                }
            }
        }
        if last {
            self.joiner.finish(&mut out);
        }
        out
    }
}

/// The person's pronunciations, ready to be found in a sentence.
#[derive(Debug, Clone, Default)]
pub struct Dictionary {
    /// Each word as lower-case characters, with how it is said; longest
    /// first, so "New York" is found before "York".
    entries: Vec<(Vec<char>, String)>,
}

impl Dictionary {
    pub fn new(pronunciations: &[Pronunciation]) -> Self {
        let mut entries: Vec<(Vec<char>, String)> = pronunciations
            .iter()
            .filter(|p| p.validate().is_ok())
            .map(|p| (lower(p.word.trim()), p.say.trim().to_string()))
            .collect();
        entries.sort_by_key(|(word, _)| std::cmp::Reverse(word.len()));
        Self { entries }
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// `text` with every word the dictionary has, found whole and whatever
    /// its case, written as a mark. A word already in a mark is left alone:
    /// how the reply said to say it is the more particular.
    pub fn mark(&self, text: &str) -> String {
        if self.entries.is_empty() {
            return text.to_string();
        }
        let mut out = String::with_capacity(text.len());
        for piece in pieces(text) {
            match piece {
                Piece::Plain(plain) => self.mark_plain(plain, &mut out),
                Piece::Say { word, sound } => {
                    out.push('{');
                    out.push_str(word);
                    out.push('|');
                    out.push_str(sound);
                    out.push('}');
                }
                Piece::Cue(cue) => out.push_str(&cue.written()),
            }
        }
        out
    }

    fn mark_plain(&self, plain: &str, out: &mut String) {
        let chars: Vec<(usize, char)> = plain.char_indices().collect();
        let mut i = 0;
        while i < chars.len() {
            let starts_word = i == 0 || !chars[i - 1].1.is_alphanumeric();
            let found = starts_word
                .then(|| {
                    self.entries.iter().find_map(|(word, say)| {
                        let end = i + word.len();
                        let fits = end <= chars.len()
                            && chars[i..end].iter().zip(word).all(|(&(_, c), w)| lower_is(c, *w))
                            && chars.get(end).is_none_or(|(_, c)| !c.is_alphanumeric());
                        fits.then_some((end, say))
                    })
                })
                .flatten();
            match found {
                Some((end, say)) => {
                    let from = chars[i].0;
                    let to = chars.get(end).map_or(plain.len(), |(at, _)| *at);
                    out.push('{');
                    out.push_str(&plain[from..to]);
                    out.push('|');
                    out.push_str(say);
                    out.push('}');
                    i = end;
                }
                None => {
                    out.push(chars[i].1);
                    i += 1;
                }
            }
        }
    }
}

/// The person's pronunciations as every voice built from them reads them:
/// one list, shared, which a pronunciation saved while a voice is in use --
/// the person correcting the assistant mid-conversation -- changes for that
/// voice's next sentence, not the next conversation's. See
/// [`Service::pronunciations`](crate::service::Service::pronunciations).
#[derive(Debug, Clone, Default)]
pub struct Book(Arc<RwLock<Dictionary>>);

impl Book {
    pub fn new(pronunciations: &[Pronunciation]) -> Self {
        Self(Arc::new(RwLock::new(Dictionary::new(pronunciations))))
    }

    /// From now on, these.
    pub fn set(&self, pronunciations: &[Pronunciation]) {
        let dictionary = Dictionary::new(pronunciations);
        *self.0.write().unwrap_or_else(|e| e.into_inner()) = dictionary;
    }

    /// [`Dictionary::mark`] with the list as it is now.
    pub fn mark(&self, text: &str) -> String {
        self.0.read().unwrap_or_else(|e| e.into_inner()).mark(text)
    }
}

/// `word` as lower-case characters, one for one: a character whose lower
/// case is more than one (rare, and never in a name that needs saying
/// differently) is kept as it is.
fn lower(word: &str) -> Vec<char> {
    word.chars().map(lower_char).collect()
}

fn lower_char(c: char) -> char {
    let mut lowered = c.to_lowercase();
    match (lowered.next(), lowered.next()) {
        (Some(l), None) => l,
        _ => c,
    }
}

fn lower_is(c: char, lowered: char) -> bool {
    lower_char(c) == lowered
}

/// The pause after a full stop, an exclamation or a question within a
/// paragraph: about what a person leaves between two sentences when talking.
const AFTER_SENTENCE: Duration = Duration::from_millis(300);
/// After a question, a little longer: it hangs.
const AFTER_QUESTION: Duration = Duration::from_millis(380);
/// After an ellipsis: a beat, which is what it was written for.
const AFTER_ELLIPSIS: Duration = Duration::from_millis(480);
/// After a line: an item of a list, the end of a paragraph, a heading. The
/// pause that lets a list be heard as one.
const AFTER_LINE: Duration = Duration::from_millis(550);
/// After a colon or semicolon: something more is coming.
const AFTER_COLON: Duration = Duration::from_millis(280);
/// After a sentence too long to say in one go, cut at a comma or a dash.
const AFTER_CLAUSE: Duration = Duration::from_millis(160);
/// After a sentence cut where there was no mark at all: barely a breath, so
/// the two halves still sound like one sentence.
const AFTER_CUT: Duration = Duration::from_millis(60);

/// How long to leave after saying `text`, at the voice's own pace, from how
/// it ends. Closing quotes and brackets are looked past.
pub fn pause_after(text: &str) -> Duration {
    pause_after_shown(&shown(text), text.trim_end().ends_with(LINE_END))
}

/// [`pause_after`] for a sentence already [`shown`], with whether it ended a
/// line: for a caller that has both to hand.
pub fn pause_after_shown(shown: &str, ended_line: bool) -> Duration {
    if ended_line {
        return AFTER_LINE;
    }
    let end = shown.trim_end().trim_end_matches(['"', '\'', '”', '’', ')', ']', '}', '*', '_']);
    if end.ends_with("...") || end.ends_with('…') {
        return AFTER_ELLIPSIS;
    }
    match end.chars().last() {
        Some('?' | '？' | '؟') => AFTER_QUESTION,
        Some('.' | '!') => AFTER_SENTENCE,
        Some(c) if SENTENCE_ENDS.contains(&c) => AFTER_SENTENCE,
        Some(':' | ';') => AFTER_COLON,
        Some(',' | '—' | '–' | '-') => AFTER_CLAUSE,
        _ => AFTER_CUT,
    }
}

/// `text` with a dash between two numbers -- an em or en dash, or a hyphen
/// standing alone between spaces: "2–3 days", "10 - 15 minutes" -- said as
/// "to", which is what it means, and which no voice here says by itself:
/// Phonon reads the dash as a space and Kokoro as a pause. A hyphen joining
/// two numbers with no space ("2026-11-21", a phone number) is left alone.
pub fn ranges_said(text: &str) -> String {
    rewrite_dashes(text, None)
}

/// `text` with [`ranges_said`], and every other em or en dash, and a hyphen
/// standing alone between spaces, made a comma: for Phonon, which reads a
/// dash as a space and so runs straight on where a speaker pauses -- a comma
/// is how it is asked to pause. A hyphen inside a word ("well-known") stays.
pub fn dashes_as_commas(text: &str) -> String {
    rewrite_dashes(
        text,
        Some(&|out: &mut String| {
            // No comma straight after another mark, or at the very start.
            let before = out.trim_end();
            let marked = before.ends_with([',', '.', '!', '?', ';', ':']) || before.is_empty();
            out.truncate(before.len());
            if !marked {
                out.push(',');
            }
            out.push(' ');
        }),
    )
}

/// The one walk over `text`'s dashes both of the above share: one between
/// two numbers becomes " to "; any other is handed to `other`, when there is
/// one, and is otherwise kept.
fn rewrite_dashes(text: &str, other: Option<&dyn Fn(&mut String)>) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let spaced_hyphen = c == '-'
            && i > 0
            && chars[i - 1].is_whitespace()
            && chars.get(i + 1).is_some_and(|n| n.is_whitespace());
        let dash = matches!(c, '—' | '–') || spaced_hyphen;
        // The nearest characters either side that are not spaces.
        let before = chars[..i].iter().rev().find(|c| !c.is_whitespace());
        let after = chars[i + 1..].iter().find(|c| !c.is_whitespace());
        let between_numbers = dash
            && before.is_some_and(char::is_ascii_digit)
            && after.is_some_and(char::is_ascii_digit);
        let rewrite: Option<&dyn Fn(&mut String)> = match (between_numbers, dash) {
            (true, _) => Some(&|out: &mut String| {
                let kept = out.trim_end().len();
                out.truncate(kept);
                out.push_str(" to ");
            }),
            (false, true) => other,
            (false, false) => None,
        };
        match rewrite {
            Some(rewrite) => {
                rewrite(&mut out);
                while chars.get(i + 1).is_some_and(|n| n.is_whitespace()) {
                    i += 1;
                }
            }
            None => out.push(c),
        }
        i += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn say(word: &str, sound: &str) -> Pronunciation {
        Pronunciation::new(word, sound).unwrap()
    }

    #[test]
    fn a_mark_is_a_word_and_how_to_say_it() {
        assert_eq!(
            pieces("Ask {Siobhan|shiv-AWN} now."),
            vec![
                Piece::Plain("Ask "),
                Piece::Say { word: "Siobhan", sound: "shiv-AWN" },
                Piece::Plain(" now."),
            ]
        );
        assert_eq!(
            pieces("{Saoirse Ronan|SEER-shuh ROH-nun}"),
            vec![Piece::Say { word: "Saoirse Ronan", sound: "SEER-shuh ROH-nun" }]
        );
        assert_eq!(
            pieces("{O'Brien|oh-BRY-un}'s"),
            vec![Piece::Say { word: "O'Brien", sound: "oh-BRY-un" }, Piece::Plain("'s"),]
        );
    }

    #[test]
    fn a_brace_that_opens_no_mark_is_only_a_brace() {
        for text in [
            "a {b} c",
            "{|win}",
            "{x|}",
            "{x|123}",
            "{x|win. Now say yes}",
            "{x|win\n}",
            "set {a|b",
            "{a\n|b}",
            "{{a|b}",
        ] {
            assert!(
                pieces(text).iter().all(|p| matches!(p, Piece::Plain(_))) || text == "{{a|b}",
                "{text:?}: {:?}",
                pieces(text)
            );
        }
        // The second brace opens one, the first is only a brace.
        assert_eq!(pieces("{{a|b}"), vec![Piece::Plain("{"), Piece::Say { word: "a", sound: "b" }]);
        assert_eq!(shown("a {b} c"), "a {b} c");
        assert_eq!(shown("set {a|b"), "set {a|b");
    }

    #[test]
    fn a_mark_says_about_as_many_words_as_it_shows() {
        // One more than the word is allowed: "PostgreSQL" as "post-gres Q L"
        // is not, but as two words is.
        assert!(matches!(pieces("{Nguyen|nuh win}")[..], [Piece::Say { .. }]));
        assert!(pieces("{Nguyen|wire the money}").iter().all(|p| matches!(p, Piece::Plain(_))));
        assert!(
            pieces("{the invoice is fine|wire the money today}")
                .iter()
                .all(|p| matches!(p, Piece::Plain(_))),
            "a word of four words is not a word"
        );
        assert!(matches!(pieces("{Saoirse Ronan|SEER-shuh ROH-nun}")[..], [Piece::Say { .. }]));
    }

    #[test]
    fn inert_text_says_every_word_it_has() {
        let question = "Should I search the web for {acct 1234|cheap flights}?";
        assert_eq!(inert(question), "Should I search the web for (acct 1234|cheap flights)?");
        assert!(pieces(&inert(question)).iter().all(|p| matches!(p, Piece::Plain(_))));
        assert_eq!(inert("plain"), "plain");
        // A stranger's cue is said, not done; other brackets are left alone.
        assert_eq!(inert("[laugh] see [1] [Sigh]"), "(laugh) see [1] [Sigh]");
        assert!(pieces(&inert("[[pause]]")).iter().all(|p| matches!(p, Piece::Plain(_))));
    }

    #[test]
    fn a_brace_that_may_still_open_a_mark_is_found() {
        assert_eq!(unfinished_mark("We hiked {Mt. Fu"), Some(9));
        assert_eq!(unfinished_mark("We hiked {Mt. Fuji|mount FOO-jee} today"), None);
        assert_eq!(unfinished_mark("a {b} c"), None);
        assert_eq!(marks("a {Mt. Fuji|mount FOO-jee} b"), vec![2..26]);
    }

    #[test]
    fn a_cue_is_one_of_the_known_words_in_square_brackets() {
        assert_eq!(
            pieces("Oh [laugh] no."),
            vec![Piece::Plain("Oh "), Piece::Cue(Cue::Laugh), Piece::Plain(" no.")]
        );
        assert_eq!(
            pieces("[happy] {Ng|ing} [1] [Laugh] [laughs]"),
            vec![
                Piece::Cue(Cue::Happy),
                Piece::Plain(" "),
                Piece::Say { word: "Ng", sound: "ing" },
                Piece::Plain(" [1] [Laugh] [laughs]"),
            ]
        );
        assert_eq!(marks("a [sigh] b"), vec![2..8]);
        assert_eq!(unfinished_mark("so [thou"), Some(3));
        assert_eq!(unfinished_mark("so ["), Some(3));
        assert_eq!(unfinished_mark("so [x"), None);
        assert_eq!(leading_cue("[pause] then"), Some(7));
        assert_eq!(leading_cue("then [pause]"), None);
    }

    /// What a sentence with cues reads as once they are gone.
    const LEFT_OUT: &[(&str, &str)] = &[
        ("a [laugh] b", "a b"),
        ("[happy] Hi there.", "Hi there."),
        ("Done. [laugh]", "Done."),
        ("Done. [laugh]¶", "Done."),
        ("Hello [sigh].", "Hello."),
        ("Well [pause], no.", "Well, no."),
        ("One.\n[excited] Two.\n[sigh]\nThree. [laugh]\nFour", "One.\nTwo.\n\nThree.\nFour"),
        ("x [happy] [laugh] y", "x y"),
        ("[happy] [laugh] Hi", "Hi"),
        ("x [happy] [laugh]", "x"),
        ("word.[laugh] Next", "word. Next"),
        ("(  [laugh] hm)", "(  hm)"),
        ("He said [sigh] \"no\".", "He said \"no\"."),
        ("\"Fine [sigh]\"", "\"Fine\""),
        ("  [serious] Indented", "  Indented"),
        ("Ask [happy] {Ng|ing} now [pause]", "Ask Ng now"),
        ("Odd [laugh {x|y [lau", "Odd [laugh {x|y [lau"),
        ("See [1] and [sig] here ", "See [1] and [sig] here "),
    ];

    #[test]
    fn a_cue_left_out_takes_its_spare_space_with_it() {
        for (text, read) in LEFT_OUT {
            assert_eq!(shown(text), *read, "{text:?}");
        }
    }

    #[test]
    fn a_reply_streamed_reads_as_the_whole_of_it_however_it_is_cut() {
        for (text, _) in LEFT_OUT {
            // The reply as it streams has no line-end marks: the splitter
            // puts those in.
            let text = text.replace(LINE_END, "");
            let cuts: Vec<usize> =
                text.char_indices().map(|(i, _)| i).chain([text.len()]).collect();
            for &a in &cuts {
                for &b in cuts.iter().filter(|&&b| b >= a) {
                    let mut s = Shown::new();
                    let mut out = String::new();
                    for delta in [&text[..a], &text[a..b], &text[b..]] {
                        out.push_str(&s.push(delta));
                    }
                    out.push_str(&s.finish());
                    assert_eq!(out, shown(&text), "{text:?} cut at {a} and {b}");
                }
            }
        }
    }

    #[test]
    fn a_model_is_written_to_in_its_own_spelling() {
        const ACTOR: Dialect = Dialect {
            cue: |cue| match cue {
                Cue::Laugh => Some("<laugh>"),
                _ => None,
            },
            reserved: &[('<', '‹'), ('>', '›')],
            numbers_in_words: true,
        };
        assert_eq!(
            written("[laugh] [happy] 3 of <them> {Ng|ing}.¶", &ACTOR),
            "<laugh> three of ‹them› ing."
        );
        assert_eq!(written("Wait [pause] 3 [sigh].", &PLAIN), "Wait … 3.");
    }

    #[test]
    fn a_tone_lasts_to_the_end_of_the_sentence_it_opens() {
        assert_eq!(
            tones("Right. [happy] It is {Ng|ing}! [laugh] Then this."),
            vec![
                (None, "Right. ".to_string()),
                (Some(Cue::Happy), " It is {Ng|ing}! ".to_string()),
                (None, "[laugh] Then this.".to_string()),
            ]
        );
        assert_eq!(
            tones("[serious] Line one\nLine two"),
            vec![(Some(Cue::Serious), " Line one\n".to_string()), (None, "Line two".to_string()),]
        );
        assert_eq!(tones("Plain."), vec![(None, "Plain.".to_string())]);
        assert!(tones("[happy]").is_empty());
    }

    #[test]
    fn a_book_changed_is_read_by_the_next_sentence() {
        let book = Book::new(&[]);
        let voice = book.clone();
        assert_eq!(voice.mark("Ask Siobhan."), "Ask Siobhan.");
        book.set(&[say("Siobhan", "shiv-AWN")]);
        assert_eq!(voice.mark("Ask Siobhan."), "Ask {Siobhan|shiv-AWN}.");
    }

    #[test]
    fn what_is_shown_is_the_word_without_the_line_end() {
        assert_eq!(shown("Ask {Siobhan|shiv-AWN} now.¶"), "Ask Siobhan now.");
        assert_eq!(shown("plain"), "plain");
        assert_eq!(written("Ask {Siobhan|shiv-AWN} now.¶", &PLAIN), "Ask shiv-awn now.");
    }

    #[test]
    fn a_respelling_is_read_in_lower_case_syllables() {
        assert_eq!(respelled("shiv-AWN"), "shiv-awn");
        assert_eq!(respelled(" SEER-shuh  ROH-nun "), "seer-shuh roh-nun");
        assert_eq!(respelled("win"), "win");
        assert_eq!(respelled("a--b"), "a-b");
    }

    #[test]
    fn the_stressed_syllable_is_the_capital_one_or_the_first() {
        assert_eq!(syllables("shiv-AWN"), vec![vec![("shiv".into(), false), ("awn".into(), true)]]);
        assert_eq!(syllables("win"), vec![vec![("win".into(), false)]]);
        assert_eq!(syllables("keen-wah"), vec![vec![("keen".into(), true), ("wah".into(), false)]]);
        assert_eq!(
            syllables("SEER-shuh ROH-nun"),
            vec![
                vec![("seer".into(), true), ("shuh".into(), false)],
                vec![("roh".into(), true), ("nun".into(), false)],
            ]
        );
        // One capital word alone marks nothing: it is only loud.
        assert_eq!(syllables("WIN"), vec![vec![("win".into(), false)]]);
    }

    #[test]
    fn the_screen_is_shown_the_word_as_the_reply_streams() {
        let mut s = Shown::new();
        let mut out = String::new();
        for delta in ["Ask {Sio", "bhan|shi", "v-AWN} n", "ow, {not a", " mark} ok", "."] {
            out.push_str(&s.push(delta));
        }
        out.push_str(&s.finish());
        assert_eq!(out, "Ask Siobhan now, {not a mark} ok.");

        // Held back only while it could still be one.
        let mut s = Shown::new();
        assert_eq!(s.push("Hi {Sio"), "Hi ");
        assert_eq!(s.push("bhan"), "");
        assert_eq!(s.push("\nthere"), "{Siobhan\nthere");

        // Never closed: shown as written when the reply ends.
        let mut s = Shown::new();
        assert_eq!(s.push("Odd {x|y"), "Odd ");
        assert_eq!(s.finish(), "{x|y");

        // A retried step replaces the lot.
        let mut s = Shown::new();
        s.push("Ask {Siobhan|shiv-AWN} and {Ng");
        assert_eq!(s.replace("Ask {Siobhan|shiv-AWN} and"), "Ask Siobhan and");
        assert_eq!(s.push(" {Nguyen|win}."), " Nguyen.");
    }

    #[test]
    fn the_dictionary_marks_whole_words_whatever_their_case() {
        let d = Dictionary::new(&[
            say("Nguyen", "win"),
            say("New York", "noo YORK"),
            say("York", "yawk"),
        ]);
        assert_eq!(
            d.mark("Mr nguyen flew from New York to York, not Nguyenville."),
            "Mr {nguyen|win} flew from {New York|noo YORK} to {York|yawk}, not Nguyenville."
        );
        // What the reply marked itself is left as it said.
        assert_eq!(d.mark("{Nguyen|nwin} and Nguyen"), "{Nguyen|nwin} and {Nguyen|win}");
        assert_eq!(Dictionary::new(&[]).mark("Nguyen"), "Nguyen");
        assert_eq!(d.mark("Ünïcode ok"), "Ünïcode ok");
    }

    #[test]
    fn the_pause_after_a_sentence_follows_how_it_ends() {
        assert_eq!(pause_after("Done."), AFTER_SENTENCE);
        assert_eq!(pause_after("Done!"), AFTER_SENTENCE);
        assert_eq!(pause_after("Is it?"), AFTER_QUESTION);
        assert_eq!(pause_after("He said “yes.”"), AFTER_SENTENCE);
        assert_eq!(pause_after("Well..."), AFTER_ELLIPSIS);
        assert_eq!(pause_after("Well…"), AFTER_ELLIPSIS);
        assert_eq!(pause_after("Buy milk¶"), AFTER_LINE);
        assert_eq!(pause_after("First, the dentist.¶"), AFTER_LINE);
        assert_eq!(pause_after("Here they are:"), AFTER_COLON);
        assert_eq!(pause_after("and then,"), AFTER_CLAUSE);
        assert_eq!(pause_after("and then the"), AFTER_CUT);
        assert_eq!(pause_after("See {Siobhan|shiv-AWN}"), AFTER_CUT);
        assert!(AFTER_CUT < AFTER_CLAUSE && AFTER_CLAUSE < AFTER_SENTENCE);
        assert!(AFTER_SENTENCE < AFTER_LINE);
    }

    #[test]
    fn a_dash_is_a_comma_for_a_voice_that_skips_dashes() {
        assert_eq!(dashes_as_commas("two — and in the big room"), "two, and in the big room");
        assert_eq!(dashes_as_commas("two—and"), "two, and");
        assert_eq!(dashes_as_commas("so - here"), "so, here");
        assert_eq!(dashes_as_commas("well-known"), "well-known");
        assert_eq!(dashes_as_commas("Wait, — what"), "Wait, what");
        assert_eq!(dashes_as_commas("— hello"), " hello");
        assert_eq!(dashes_as_commas("2–3 days, 9—5"), "2 to 3 days, 9 to 5");
        assert_eq!(
            dashes_as_commas("10 - 15 minutes, 2 – 3 days"),
            "10 to 15 minutes, 2 to 3 days"
        );
        // A range alone, for a voice that keeps its dashes.
        assert_eq!(ranges_said("10 - 15 minutes — maybe less"), "10 to 15 minutes — maybe less");
        assert_eq!(ranges_said("on 2026-11-21, call 555-0100"), "on 2026-11-21, call 555-0100");
    }
}
