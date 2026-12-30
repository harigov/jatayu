//! Bringing in a deck: an Anki package, a spreadsheet or a pasted list.
//!
//! Reading one is [`crate::documents::decks`], bytes in and a [`Deck`] out.
//! This is the rest: what the person is shown before any of it is kept, and
//! turning its cards into ours. No model has a part in it, and nothing leaves
//! the device.
//!
//! # What a card brings with it
//!
//! How well it is known, and the day it was due: the deck's own two numbers
//! when it was learned with FSRS, and otherwise its interval and its ease.
//! Its answers stay behind, and only how many there were is kept, since a
//! review read as one given here would use up a part of today.
//!
//! # Again
//!
//! A card remembers its note, by the name that is the same in every copy of a
//! deck, and which of the note's cards it is. Bringing the deck, or a newer
//! one, into the same topic gives the cards that are there the newer words,
//! but for those changed here, and leaves how well they are known alone.
//!
//! # The job
//!
//! The pictures and the sound are kept first, one at a time, and then every
//! card at once, so that what is cut short leaves no half of a deck: only
//! files that nothing shows, which [`sweep`] takes away at the next unlock. It
//! goes on without the window that asked for it, and [`progress`] says how far
//! it has got.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

use jatayu_core::files::disk::hash_reader;
use jatayu_core::files::{FileFilter, FileOrigin, FileQuery, ImportOptions};
use jatayu_core::practice::fsrs::{self, CardMemory};
use jatayu_core::practice::{
    CardBatch, CardState, MAX_CONTENT_BYTES, MAX_MEDIA, MAX_NAME_BYTES, MAX_SKILL_BYTES,
    MAX_STATEMENT_BYTES, MAX_TAG_BYTES, MAX_TAGS, PracticeBody, PracticeCard, PracticeContent,
    PracticeItem, PracticeKind, PracticeMedia, PracticeMediaKind, PracticeOrigin, PracticePace,
    PracticeQuestion, PracticeSource, PracticeTopic, Rung, clip,
};
use jatayu_core::store::practice::PracticeQuery;
use jatayu_core::{FileId, PracticeItemId, PracticeTopicId, Vault};
use jiff::civil::Date;
use jiff::tz::TimeZone;
use jiff::{Timestamp, ToSpan};
use serde::{Deserialize, Serialize};

use crate::documents::decks::{
    self, Columns, Deck, DeckCard, DeckKind, DeckName, Due, LeftOut, Limits, MAX_CARDS, Media,
    Schedule, Side, SideMedia, SideMediaKind, Table,
};
use crate::error::{CommandError, CommandResult, codes};
use crate::events::{Change, Kind, Op};
use crate::service::{Service, blocking};

/// How many cards the preview shows.
const SAMPLE: usize = 5;
/// How much of the hash of what a deck had on a card is kept with it.
const SAID: usize = 16;
/// What Anki makes a card a tenth easier or harder from, when a deck does not
/// say.
const USUAL_EASE: f64 = 2.5;

/// Where a deck comes from.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(untagged)]
pub enum DeckSource {
    /// A file that has been sent, by its transfer's handle.
    Sent { handle: String },
    /// Something somebody pasted.
    Pasted { text: String },
}

/// What of a deck to bring in.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct DeckChoice {
    /// Which of the decks in it, by name. Empty is all of them.
    pub decks: Vec<String>,
    /// A table's columns. None is the ones that were worked out.
    pub columns: Option<Columns>,
}

/// What is in a deck, before any of it is kept.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeckPreview {
    pub kind: DeckKind,
    pub name: String,
    pub cards: u32,
    /// The decks in it, when there are several.
    pub decks: Vec<DeckName>,
    pub table: Option<Table>,
    pub sample: Vec<DeckSample>,
    pub pictures: u32,
    pub sounds: u32,
    pub media_bytes: u64,
    /// How many have been learned before, and keep their days.
    pub begun: u32,
    /// How many come put away.
    pub away: u32,
    pub again: Option<Again>,
    pub left_out: Vec<LeftOut>,
    pub too_many: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeckSample {
    pub front: String,
    pub back: String,
    pub pictures: u32,
    pub sounds: u32,
}

/// A deck held against what its topic has already.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Again {
    pub fresh: u32,
    pub changed: u32,
    pub same: u32,
}

/// What came in, from a deck or a set.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PracticeAdded {
    pub topic_id: PracticeTopicId,
    /// What it is taken out by.
    pub batch: String,
    pub added: u32,
    /// Cards that were there already and got the deck's newer words.
    pub changed: u32,
}

/// How far bringing a deck in has got.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeckProgress {
    pub stage: DeckStage,
    pub done: u32,
    pub of: u32,
    pub added: Option<PracticeAdded>,
    pub failure: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum DeckStage {
    Media,
    Cards,
    Done,
    Failed,
}

impl DeckProgress {
    fn at(stage: DeckStage, done: usize, of: usize) -> Self {
        Self { stage, done: count(done), of: count(of), added: None, failure: None }
    }

    fn failed(why: impl Into<String>) -> Self {
        Self { failure: Some(why.into()), ..Self::at(DeckStage::Failed, 0, 0) }
    }
}

fn count(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

/// The deck that was read last, and the one being brought in.
#[derive(Default)]
pub struct Decks {
    /// Kept between the preview and the adding, and while the choice in it
    /// changes: reading a large one takes seconds.
    read: Mutex<Option<ReadDeck>>,
    job: Mutex<Option<(String, DeckProgress)>>,
    /// The topic that was made for what came in last, so that Undo can take it
    /// away again.
    made_for: Mutex<Option<(String, PracticeTopicId)>>,
}

struct ReadDeck {
    source: DeckSource,
    columns: Option<Columns>,
    deck: Arc<Deck>,
}

impl Decks {
    /// Forget everything. What is being brought in stops at its next write:
    /// the key is gone.
    pub fn clear(&self) {
        *self.read.lock().unwrap() = None;
        *self.job.lock().unwrap() = None;
        *self.made_for.lock().unwrap() = None;
    }

    pub(crate) fn made_topic(&self, batch: &str, topic: PracticeTopicId) {
        *self.made_for.lock().unwrap() = Some((batch.to_string(), topic));
    }

    /// The topic that was made for `batch`, once.
    pub(crate) fn take_made(&self, batch: &str) -> Option<PracticeTopicId> {
        let mut made = self.made_for.lock().unwrap();
        let (_, topic) = made.take_if(|(for_batch, _)| for_batch == batch)?;
        Some(topic)
    }

    fn say(&self, job: &str, progress: DeckProgress) {
        let mut held = self.job.lock().unwrap();
        if let Some((_, was)) = held.as_mut().filter(|(id, _)| id == job) {
            *was = progress;
        }
    }
}

// ---- reading ----------------------------------------------------------------

fn bytes_of(svc: &Service, source: &DeckSource) -> CommandResult<Arc<Vec<u8>>> {
    match source {
        DeckSource::Sent { handle } => svc.transfers().complete(handle),
        DeckSource::Pasted { text } => Ok(Arc::new(text.clone().into_bytes())),
    }
}

/// The deck in `source`, read again only when it is another one. Blocking.
fn read(
    svc: &Service,
    source: &DeckSource,
    columns: Option<Columns>,
    bytes: &[u8],
) -> CommandResult<Arc<Deck>> {
    let held = &svc.state.practice_decks.read;
    if let Some(read) = held.lock().unwrap().as_ref()
        && read.source == *source
        && read.columns == columns
    {
        return Ok(read.deck.clone());
    }
    let deck = decks::read(bytes, columns, Limits::here())
        .map_err(|e| CommandError::new(codes::INVALID, e.0))?;
    let deck = Arc::new(deck);
    let read = ReadDeck { source: source.clone(), columns, deck: deck.clone() };
    *held.lock().unwrap() = Some(read);
    Ok(deck)
}

/// The cards of the decks that were chosen, in order.
fn chosen<'a>(deck: &'a Deck, names: &[String]) -> Vec<&'a DeckCard> {
    let wanted: HashSet<u32> = (0u32..)
        .zip(&deck.decks)
        .filter(|(_, deck)| names.is_empty() || names.contains(&deck.name))
        .map(|(at, _)| at)
        .collect();
    let all = names.is_empty();
    deck.cards.iter().filter(|card| all || wanted.contains(&card.deck)).collect()
}

/// What a topic's cards that came with a deck are found by, and what each of
/// its cards asks.
#[derive(Default)]
struct There {
    notes: HashMap<(String, u32), PracticeItem>,
    asked: HashSet<(String, String)>,
}

impl There {
    fn of(vault: &Vault, topic: Option<PracticeTopicId>) -> jatayu_core::Result<Self> {
        let Some(topic) = topic else { return Ok(Self::default()) };
        let items = vault.practice_items(&PracticeQuery {
            topic_id: Some(topic),
            kinds: vec![PracticeKind::Card],
            ..PracticeQuery::default()
        })?;
        let mut there = Self::default();
        for item in items {
            let Some(card) = item.card() else { continue };
            if let Some(question) = card.questions.first() {
                let words = (question.ask.text.clone(), question.answer.text.clone());
                there.asked.insert(words);
            }
            if let Some(batch) = card.batch.as_ref().filter(|batch| !batch.note.is_empty()) {
                there.notes.insert((batch.note.clone(), batch.ord), item);
            }
        }
        Ok(there)
    }
}

/// What is to become of each of a deck's cards.
#[derive(Default)]
struct Sorted<'a> {
    fresh: Vec<&'a DeckCard>,
    /// With the card that is there already.
    changed: Vec<(PracticeItemId, &'a DeckCard)>,
    same: u32,
}

impl<'a> Sorted<'a> {
    fn of(cards: &[&'a DeckCard], there: &There) -> Self {
        let mut sorted = Self::default();
        let mut notes = HashSet::new();
        let mut rows = HashSet::new();
        for &card in cards {
            if card.note.is_empty() {
                // A row has no name of its own: it is there already when its
                // question and its answer are, both word for word.
                let words = (words(&card.front), words(&card.back));
                if there.asked.contains(&words) || !rows.insert(words) {
                    sorted.same += 1;
                } else {
                    sorted.fresh.push(card);
                }
                continue;
            }
            let name = (card.note.clone(), card.ord);
            if !notes.insert(name.clone()) {
                sorted.same += 1;
                continue;
            }
            match there.notes.get(&name) {
                None => sorted.fresh.push(card),
                Some(item) if differs(item, card) => sorted.changed.push((item.id, card)),
                Some(_) => sorted.same += 1,
            }
        }
        sorted
    }

    fn all(&self) -> impl Iterator<Item = &'a DeckCard> {
        self.fresh.iter().copied().chain(self.changed.iter().map(|(_, card)| *card))
    }
}

/// Whether the deck has other words, or other pictures, for a card that is
/// here. Never for one that was changed here.
fn differs(item: &PracticeItem, new: &DeckCard) -> bool {
    let batch = item.card().and_then(|card| card.batch.as_ref());
    batch.is_some_and(|batch| !batch.changed && batch.said != said(new))
}

/// What a deck has on a card, short enough to keep on every one.
fn said(card: &DeckCard) -> String {
    let side = |side: &Side| {
        let media: Vec<String> = side.media.iter().map(|media| media.name.clone()).collect();
        (words(side), media)
    };
    let all = serde_json::to_vec(&(side(&card.front), side(&card.back), tags(card)));
    let hash = all.ok().and_then(|all| hash_reader(all.as_slice()).ok());
    hash.map(|(_, hash)| hash[..SAID].to_string()).unwrap_or_default()
}

fn words(side: &Side) -> String {
    let mut text = side.text.trim().to_string();
    clip(&mut text, MAX_CONTENT_BYTES);
    text
}

fn tags(card: &DeckCard) -> Vec<String> {
    let mut tags = Vec::new();
    for tag in &card.tags {
        let mut tag = tag.trim().to_string();
        clip(&mut tag, MAX_TAG_BYTES);
        if !tag.is_empty() && !tags.contains(&tag) && tags.len() < MAX_TAGS {
            tags.push(tag);
        }
    }
    tags
}

/// Every picture and recording on `cards`, by name, once each.
fn media_on<'a>(cards: impl Iterator<Item = &'a DeckCard>) -> Vec<&'a SideMedia> {
    let mut seen = HashSet::new();
    cards
        .flat_map(|card| {
            let side = |side: &'a Side| side.media.iter().take(MAX_MEDIA);
            side(&card.front).chain(side(&card.back))
        })
        .filter(|media| seen.insert(media.name.as_str()))
        .collect()
}

// ---- the preview ------------------------------------------------------------

/// What is in a deck, and what bringing it into `topic` would do.
pub async fn preview(
    svc: &Arc<Service>,
    source: DeckSource,
    choice: DeckChoice,
    topic: Option<PracticeTopicId>,
) -> CommandResult<DeckPreview> {
    let vault = svc.require_unlocked()?;
    let svc = svc.clone();
    blocking(move || {
        if let DeckSource::Sent { handle } = &source {
            svc.transfers().touch(handle);
        }
        let bytes = bytes_of(&svc, &source)?;
        let deck = read(&svc, &source, choice.columns, &bytes)?;
        let there = There::of(&vault, topic)?;
        Ok(shown(&deck, &choice, topic.is_some(), &there, &bytes))
    })
    .await
}

fn shown(
    deck: &Deck,
    choice: &DeckChoice,
    has_topic: bool,
    there: &There,
    bytes: &[u8],
) -> DeckPreview {
    let cards = chosen(deck, &choice.decks);
    let sorted = Sorted::of(&cards, there);
    let media = media_on(sorted.all());
    let sounds = media.iter().filter(|media| media.kind == SideMediaKind::Sound).count();
    let media_bytes = match deck.kind {
        DeckKind::Anki if !media.is_empty() => Media::open(bytes, Limits::here())
            // The sizes are what the deck says they are.
            .map(|package| {
                let sizes = media.iter().filter_map(|m| package.size(&m.name));
                sizes.fold(0, u64::saturating_add)
            })
            .unwrap_or(0),
        _ => 0,
    };
    let on = |card: &DeckCard, wanted: fn(SideMediaKind) -> bool| {
        let both = card.front.media.iter().chain(&card.back.media);
        count(both.filter(|media| wanted(media.kind)).count())
    };
    let sample = |card: &DeckCard| DeckSample {
        front: words(&card.front),
        back: words(&card.back),
        pictures: on(card, |kind| kind != SideMediaKind::Sound),
        sounds: on(card, |kind| kind == SideMediaKind::Sound),
    };
    let coming = sorted.fresh.len() + sorted.changed.len();
    DeckPreview {
        kind: deck.kind,
        name: deck.name.clone(),
        cards: count(coming),
        decks: if deck.decks.len() > 1 { deck.decks.clone() } else { Vec::new() },
        table: deck.table.clone(),
        sample: sorted.all().take(SAMPLE).map(sample).collect(),
        pictures: count(media.len() - sounds),
        sounds: count(sounds),
        media_bytes,
        begun: count(sorted.fresh.iter().filter(|c| c.schedule != Schedule::New).count()),
        away: count(sorted.fresh.iter().filter(|c| c.suspended).count()),
        again: has_topic.then(|| Again {
            fresh: count(sorted.fresh.len()),
            changed: count(sorted.changed.len()),
            same: sorted.same,
        }),
        left_out: deck.left_out.clone(),
        too_many: coming > MAX_CARDS,
    }
}

// ---- adding -----------------------------------------------------------------

/// What to bring in, and how it is to be asked.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AddDeck {
    pub source: DeckSource,
    #[serde(default)]
    pub choice: DeckChoice,
    pub name: String,
    #[serde(default)]
    pub topic_id: Option<PracticeTopicId>,
    #[serde(default)]
    pub pace: Option<PracticePace>,
    #[serde(default)]
    pub flip: bool,
}

/// Begin bringing a deck in, and say what [`progress`] is to be asked about.
pub fn add(svc: &Arc<Service>, deck: AddDeck) -> CommandResult<String> {
    let vault = svc.require_unlocked()?;
    if deck.name.trim().is_empty() {
        return Err(CommandError::new(codes::INVALID, "Say what the deck is called."));
    }
    let bytes = bytes_of(svc, &deck.source)?;
    let job = PracticeItemId::new().to_string();
    {
        let mut held = svc.state.practice_decks.job.lock().unwrap();
        let busy = held
            .as_ref()
            .is_some_and(|(_, at)| matches!(at.stage, DeckStage::Media | DeckStage::Cards));
        if busy {
            return Err(CommandError::new(
                codes::BUSY,
                "Another deck is still being added. Wait for it to finish, then add this one.",
            ));
        }
        *held = Some((job.clone(), DeckProgress::at(DeckStage::Media, 0, 0)));
    }
    let (svc, id) = (svc.clone(), job.clone());
    tokio::spawn(async move {
        let source = deck.source.clone();
        let (worker, at) = (svc.clone(), id.clone());
        let brought = blocking(move || bring(&worker, &vault, &at, &deck, &bytes)).await;
        // Its bytes are the largest thing here, and nobody needs them again.
        // One that could not be added can be asked for with another choice.
        if let (Ok(_), DeckSource::Sent { handle }) = (&brought, &source) {
            svc.transfers().drop_one(handle);
        }
        let decks = &svc.state.practice_decks;
        *decks.read.lock().unwrap() = None;
        svc.events().changed(Change::new(Kind::PracticeItem, Op::Created));
        svc.events().changed(Change::new(Kind::PracticeTopic, Op::Updated));
        let progress = match brought {
            Ok(added) => {
                let all = (added.added + added.changed) as usize;
                DeckProgress { added: Some(added), ..DeckProgress::at(DeckStage::Done, all, all) }
            }
            Err(e) => {
                tracing::debug!(error = %e, "practice: a deck that could not be brought in");
                DeckProgress::failed(e.message)
            }
        };
        decks.say(&id, progress);
    });
    Ok(job)
}

/// How far `job` has got.
pub fn progress(svc: &Service, job: &str) -> DeckProgress {
    let held = svc.state.practice_decks.job.lock().unwrap();
    match held.as_ref().filter(|(id, _)| id == job) {
        Some((_, progress)) => progress.clone(),
        None => DeckProgress::failed(
            "Adding stopped when Jatayu was locked or closed. Bring the deck in again.",
        ),
    }
}

/// Do the job, saying how far it has got. Blocking.
fn bring(
    svc: &Service,
    vault: &Vault,
    job: &str,
    add: &AddDeck,
    bytes: &[u8],
) -> CommandResult<PracticeAdded> {
    let decks = &svc.state.practice_decks;
    let deck = read(svc, &add.source, add.choice.columns, bytes)?;
    let there = There::of(vault, add.topic_id)?;
    let sorted = Sorted::of(&chosen(&deck, &add.choice.decks), &there);
    let coming = sorted.fresh.len() + sorted.changed.len();
    if coming > MAX_CARDS {
        return Err(CommandError::new(
            codes::INVALID,
            format!(
                "That is {coming} cards, and at most {MAX_CARDS} can be added at once. Choose fewer decks."
            ),
        ));
    }

    let kept = keep_media(svc, vault, job, &deck, &sorted, bytes)?;
    decks.say(job, DeckProgress::at(DeckStage::Cards, 0, coming));

    let now = svc.now();
    let mut name = add.name.trim().to_string();
    clip(&mut name, MAX_NAME_BYTES);
    let making = Making {
        batch: job,
        name: &name,
        deck: &deck,
        kept: &kept,
        zone: svc.zone(),
        today: svc.today(),
    };
    let fresh: Vec<PracticeCard> =
        sorted.fresh.iter().filter_map(|card| making.card(card)).collect();
    let words: HashMap<PracticeItemId, PracticeCard> =
        sorted.changed.iter().filter_map(|(id, card)| Some((*id, making.card(card)?))).collect();
    if fresh.is_empty() && words.is_empty() {
        return Err(CommandError::new(
            codes::INVALID,
            if sorted.same > 0 {
                "Everything in that deck is in the topic already."
            } else {
                "There are no cards in that deck that can be added."
            },
        ));
    }
    // Only now that there is something to add: this changes how a topic that
    // is here already is asked.
    let (topic, made) = topic_for(vault, add, &name, now)?;
    let items: Vec<PracticeItem> = (0i64..)
        .zip(fresh)
        // A moment apart, so that they are begun in the deck's order.
        .map(|(n, card)| (now.checked_add(n.microseconds()).unwrap_or(now), card))
        .map(|(at, card)| {
            let origin = PracticeOrigin::Imported { from: name.clone() };
            PracticeItem::new(Some(topic), origin, PracticeBody::Card(card), at)
        })
        .collect();
    let brought = vault.add_practice_items(&items);
    if let Err(e) = brought {
        if made {
            let _ = vault.delete_practice_topic(topic);
        }
        return Err(e.into());
    }
    let ids: Vec<PracticeItemId> = words.keys().copied().collect();
    let changed = vault.update_practice_items(&ids, now, |item| {
        if let Some(newer) = words.get(&item.id) {
            take_words(item.card_mut()?, newer);
        }
        Ok(())
    })?;
    if made {
        decks.made_topic(job, topic);
    }
    Ok(PracticeAdded {
        topic_id: topic,
        batch: job.to_string(),
        added: count(items.len()),
        changed: count(changed),
    })
}

/// Give a card the words a newer deck has for it. How well it is known, its
/// state and what it came in with stay.
fn take_words(card: &mut PracticeCard, newer: &PracticeCard) {
    if let (Some(batch), Some(newer)) = (&mut card.batch, &newer.batch) {
        if batch.changed {
            return;
        }
        batch.said.clone_from(&newer.said);
    }
    card.statement.clone_from(&newer.statement);
    card.questions.clone_from(&newer.questions);
    card.tags.clone_from(&newer.tags);
}

/// The topic the cards go in, and whether it was made for them.
fn topic_for(
    vault: &Vault,
    add: &AddDeck,
    name: &str,
    now: Timestamp,
) -> CommandResult<(PracticeTopicId, bool)> {
    match add.topic_id {
        Some(id) => {
            vault.update_practice_topic(id, now, |topic| {
                topic.pace = add.pace;
                topic.flip = add.flip;
            })?;
            Ok((id, false))
        }
        None => {
            let mut topic = PracticeTopic::new(name, now);
            topic.pace = add.pace;
            topic.flip = add.flip;
            vault.save_practice_topic(&topic)?;
            Ok((topic.id, true))
        }
    }
}

/// The files that were kept, by their names in the deck.
type Kept = HashMap<String, (FileId, PracticeMediaKind)>;

/// Keep the pictures and the sound of the cards that are coming, sealed, the
/// same file once. What a file is, is told by its first bytes and never by
/// its name.
fn keep_media(
    svc: &Service,
    vault: &Vault,
    job: &str,
    deck: &Deck,
    sorted: &Sorted,
    bytes: &[u8],
) -> CommandResult<Kept> {
    let mut kept = Kept::new();
    let wanted = media_on(sorted.all());
    if deck.kind != DeckKind::Anki || wanted.is_empty() || !vault.supports_files() {
        return Ok(kept);
    }
    let mut package =
        Media::open(bytes, Limits::here()).map_err(|e| CommandError::new(codes::INVALID, e.0))?;
    let filter = FileFilter {
        origin: Some(FileOrigin::Practice),
        include_hidden: true,
        ..FileFilter::default()
    };
    let here = vault.files(&FileQuery { filter, ..FileQuery::default() })?;
    let mut held: HashMap<String, FileId> =
        here.files.into_iter().map(|file| (file.hash, file.id)).collect();
    let options =
        ImportOptions { encrypted: Some(true), ..ImportOptions::new(FileOrigin::Practice) };
    for (n, media) in wanted.iter().enumerate() {
        let progress = DeckProgress::at(DeckStage::Media, n, wanted.len());
        svc.state.practice_decks.say(job, progress);
        let Some(bytes) = package.read(&media.name) else { continue };
        let Some((kind, ending)) = crate::files::meta::sniff(&bytes).and_then(playable) else {
            continue;
        };
        let (_, hash) = hash_reader(bytes.as_slice())?;
        let id = match held.get(&hash) {
            Some(id) => *id,
            // Named for what it is and not as the deck has it: a name in a
            // stranger's file may be anything.
            None => vault.import_bytes(&bytes, &format!("Card {}.{ending}", n + 1), &options)?.id,
        };
        held.insert(hash, id);
        kept.insert(media.name.clone(), (id, kind));
    }
    Ok(kept)
}

/// What a card can show or play, and the ending of a file of it.
fn playable(mime: &'static str) -> Option<(PracticeMediaKind, &'static str)> {
    Some(match mime {
        "image/jpeg" => (PracticeMediaKind::Picture, "jpg"),
        "image/png" => (PracticeMediaKind::Picture, "png"),
        "image/gif" => (PracticeMediaKind::Picture, "gif"),
        "image/webp" => (PracticeMediaKind::Picture, "webp"),
        "image/avif" => (PracticeMediaKind::Picture, "avif"),
        "audio/mpeg" => (PracticeMediaKind::Audio, "mp3"),
        "audio/ogg" => (PracticeMediaKind::Audio, "ogg"),
        "audio/wav" => (PracticeMediaKind::Audio, "wav"),
        "audio/flac" => (PracticeMediaKind::Audio, "flac"),
        "audio/mp4" => (PracticeMediaKind::Audio, "m4a"),
        "video/mp4" => (PracticeMediaKind::Video, "mp4"),
        "video/webm" => (PracticeMediaKind::Video, "webm"),
        _ => return None,
    })
}

// ---- a card of theirs into one of ours ---------------------------------------

struct Making<'a> {
    batch: &'a str,
    name: &'a str,
    deck: &'a Deck,
    kept: &'a Kept,
    zone: TimeZone,
    today: Date,
}

impl Making<'_> {
    /// None when a side has nothing left on it: all it had was a picture that
    /// could not be kept.
    fn card(&self, card: &DeckCard) -> Option<PracticeCard> {
        let (ask, answer) = (self.side(&card.front), self.side(&card.back));
        if ask.is_empty() || answer.is_empty() {
            return None;
        }
        let mut title = card.title.trim().to_string();
        clip(&mut title, MAX_STATEMENT_BYTES);
        if title.is_empty() {
            title = "A card".to_string();
        }
        let mut made = PracticeCard::new(title);
        made.questions =
            vec![PracticeQuestion { rung: Rung::Recall, ask, answer, mistakes: Vec::new() }];
        made.as_is = true;
        made.tags = tags(card);
        made.memory = self.memory(&card.schedule);
        made.state = if card.suspended { CardState::Retired } else { CardState::Learning };
        let deck = self.deck.decks.get(card.deck as usize);
        let mut label = deck.map_or(self.name, |deck| &deck.name).replace("::", " › ");
        clip(&mut label, MAX_NAME_BYTES);
        made.source = Some(PracticeSource { label, link: None });
        made.batch = Some(CardBatch {
            id: self.batch.to_string(),
            note: card.note.clone(),
            ord: card.ord,
            said: said(card),
            // One with a schedule has been asked, whatever its reviews say:
            // a deck can be shared with one and without the other.
            asked: card.answers.max(u32::from(made.memory.is_some())),
            changed: false,
        });
        Some(made)
    }

    fn side(&self, side: &Side) -> PracticeContent {
        let shown = |media: &SideMedia| {
            let (file_id, kind) = *self.kept.get(&media.name)?;
            let mut alt = media.alt.trim().to_string();
            clip(&mut alt, MAX_SKILL_BYTES);
            if alt.is_empty() {
                alt = match kind {
                    PracticeMediaKind::Audio => "A recording",
                    PracticeMediaKind::Video => "A video",
                    _ => "A picture",
                }
                .to_string();
            }
            Some(PracticeMedia { file_id, kind, alt, from: None, to: None })
        };
        PracticeContent {
            text: words(side),
            media: side.media.iter().filter_map(shown).take(MAX_MEDIA).collect(),
        }
    }

    /// How well it is known, and when it was due. None for one that was never
    /// answered.
    fn memory(&self, schedule: &Schedule) -> Option<CardMemory> {
        match *schedule {
            Schedule::New => None,
            // Answered a few times and not yet on a schedule of days: a day is
            // what it has been good for.
            Schedule::Learning { due } => {
                let due = self.day(due);
                let last = due.checked_sub(1.day()).unwrap_or(due);
                Some(fsrs::from_ease(1.0, USUAL_EASE, due, last))
            }
            Schedule::Review { due, interval, ease, fsrs: theirs, last } => {
                let due = self.day(due);
                let days = i64::from(interval.max(1));
                let last = last
                    .and_then(|at| Timestamp::from_second(at).ok())
                    .map(|at| at.to_zoned(self.zone.clone()).date())
                    .or_else(|| due.checked_sub(days.days()).ok())
                    .unwrap_or(due);
                let ease = if ease > 0.0 { ease } else { USUAL_EASE };
                theirs
                    .and_then(|(stability, difficulty)| {
                        fsrs::from_fsrs(stability, difficulty, due, last)
                    })
                    .or_else(|| Some(fsrs::from_ease(days as f64, ease, due, last)))
            }
        }
    }

    /// A day in the deck's own terms, as one of the person's.
    fn day(&self, due: Due) -> Date {
        let at = |seconds: i64| {
            Some(Timestamp::from_second(seconds).ok()?.to_zoned(self.zone.clone()).date())
        };
        let day = match due {
            Due::At(seconds) => at(seconds),
            Due::Day(days) => at(self.deck.made)
                .and_then(|made| made.checked_add(jiff::Span::new().try_days(days).ok()?).ok()),
        };
        // A date nobody lives to see is a deck that is damaged, not a plan.
        day.filter(|day| (1990..=2200).contains(&day.year())).unwrap_or(self.today)
    }
}

// ---- afterwards --------------------------------------------------------------

/// Take away what a deck that was cut short left behind: files of Practice's
/// that nothing shows, added before `before`. Blocking.
pub fn sweep(vault: &Vault, before: Timestamp) -> CommandResult<usize> {
    let left = vault.stray_practice_files(before)?;
    vault.release_practice_files(&left);
    Ok(left.len())
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::practice::sets::{Taken, remove_batch};
    use crate::practice::task::tests::Bench;

    const LATEST: &[u8] = include_bytes!("../../../jatayu-service-docs/tests/decks/latest.apkg");

    fn pasted(text: &str) -> DeckSource {
        DeckSource::Pasted { text: text.into() }
    }

    fn sent(bench: &Bench, bytes: &[u8]) -> DeckSource {
        let handle = bench.svc.transfers().put(bytes.to_vec(), bytes.len() as u64).unwrap();
        DeckSource::Sent { handle }
    }

    fn adding(source: DeckSource, name: &str) -> AddDeck {
        AddDeck {
            source,
            choice: DeckChoice::default(),
            name: name.into(),
            topic_id: None,
            pace: None,
            flip: false,
        }
    }

    async fn over(bench: &Bench, deck: AddDeck) -> DeckProgress {
        let job = add(&bench.svc, deck).unwrap();
        for _ in 0..2_000 {
            let at = progress(&bench.svc, &job);
            if matches!(at.stage, DeckStage::Done | DeckStage::Failed) {
                return at;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("it never finished");
    }

    async fn brought(bench: &Bench, deck: AddDeck) -> PracticeAdded {
        let at = over(bench, deck).await;
        at.added.unwrap_or_else(|| panic!("{:?}", at.failure))
    }

    fn files(bench: &Bench) -> usize {
        let filter = FileFilter {
            origin: Some(FileOrigin::Practice),
            include_hidden: true,
            ..FileFilter::default()
        };
        bench.vault.files(&FileQuery { filter, ..FileQuery::default() }).unwrap().files.len()
    }

    fn with_files() -> Bench {
        let bench = Bench::new();
        let folder = bench.dir.path().join("files");
        assert!(bench.vault.set_up_files_folder(Some(&folder)).unwrap().is_available());
        bench
    }

    #[tokio::test]
    async fn an_anki_deck_comes_with_its_pictures_and_its_days() {
        let bench = with_files();
        let shown =
            preview(&bench.svc, sent(&bench, LATEST), DeckChoice::default(), None).await.unwrap();
        assert_eq!(shown.kind, DeckKind::Anki);
        assert_eq!(bench.items().len(), 0, "nothing is kept yet");
        assert!(shown.pictures >= 2 && shown.sounds == 1 && shown.media_bytes > 0);
        assert!(shown.begun >= 5 && shown.away >= 2, "{shown:?}");

        let added = brought(&bench, adding(sent(&bench, LATEST), "Languages")).await;
        assert_eq!(added.added, shown.cards);
        let items = bench.items();
        assert_eq!(items.len() as u32, added.added);
        let find = |title: &str| {
            items.iter().find(|item| item.title().contains(title)).unwrap().card().unwrap()
        };
        let cat = find("el gato");
        assert_eq!(cat.questions[0].ask.media[0].kind, PracticeMediaKind::Picture);
        assert_eq!(cat.questions[0].answer.media[0].kind, PracticeMediaKind::Audio);
        assert!(cat.as_is && cat.tags == ["a1", "animals"]);
        assert_eq!(cat.source.as_ref().unwrap().label, "Spanish › Animals");
        let memory = cat.memory.as_ref().unwrap();
        assert!((25.0..35.0).contains(&memory.stability), "{memory:?}");
        assert!(memory.due > bench.svc.today());
        // Kept as FSRS had it, and not worked out from its interval of 10.
        let dog = items
            .iter()
            .filter_map(|item| item.card()?.memory.as_ref())
            .find(|memory| (memory.stability - 14.5).abs() < 0.01);
        assert!(dog.is_some_and(|m| (m.difficulty - 7.25).abs() < 0.01));
        assert!(items.iter().any(|item| item.card().unwrap().state == CardState::Retired));

        // The web page called `fake.jpg` and the drawing with a script are not
        // pictures, whatever they are called.
        assert_eq!(files(&bench), 3);
        assert_eq!(
            remove_batch(&bench.svc, &bench.vault, &added.batch, Taken::Undo).unwrap(),
            added.added
        );
        assert!(bench.items().is_empty() && bench.vault.practice_topics().unwrap().is_empty());
    }

    #[tokio::test]
    async fn bringing_it_again_adds_nothing_twice_and_keeps_what_was_changed() {
        let bench = with_files();
        let first = brought(&bench, adding(sent(&bench, LATEST), "Languages")).await;
        let kept = files(&bench);
        let mut items = bench.items();
        let (mine, old) = (items.remove(0).id, items.remove(0).id);
        let topic = Some(first.topic_id);
        let shown = |topic| preview(&bench.svc, sent(&bench, LATEST), DeckChoice::default(), topic);
        // One of its recordings is no recording, and was not kept: that is no
        // reason to call its card changed.
        let same = Again { fresh: 0, changed: 0, same: first.added };
        assert_eq!(shown(topic).await.unwrap().again, Some(same));

        let change = |id, mine: bool| {
            let change = |item: &mut PracticeItem| {
                let card = item.card_mut()?;
                card.questions[0].ask.text = "Other words".into();
                let batch = card.batch.as_mut().unwrap();
                (batch.changed, batch.said) = (mine, "what an older deck had".into());
                Ok(())
            };
            bench.vault.update_practice_item(id, bench.svc.now(), change).unwrap();
        };
        change(mine, true);
        change(old, false);

        let again = Again { fresh: 0, changed: 1, same: first.added - 1 };
        assert_eq!(shown(topic).await.unwrap().again, Some(again));
        let deck = AddDeck { topic_id: topic, ..adding(sent(&bench, LATEST), "Languages") };
        let second = brought(&bench, deck).await;
        assert_eq!((second.added, second.changed), (0, 1));
        assert_eq!(bench.items().len() as u32, first.added);
        assert_eq!(files(&bench), kept, "the same picture is kept once");
        let words = |id| bench.item(id).card().unwrap().questions[0].ask.text.clone();
        assert_eq!(words(mine), "Other words");
        assert_ne!(words(old), "Other words");
        // Taking the second one out leaves the first.
        assert_eq!(remove_batch(&bench.svc, &bench.vault, &second.batch, Taken::Undo).unwrap(), 0);
        assert!(bench.vault.practice_topic(first.topic_id).is_ok());
    }

    #[tokio::test]
    async fn a_pasted_list_is_cards_in_its_own_order() {
        let bench = Bench::new();
        let text = "hola\thello\nadiós\tgoodbye\nhola\thello\ngracias\tthank you\n";
        let pace = PracticePace { new_a_day: 5, most_a_day: 40 };
        let deck = AddDeck { pace: Some(pace), flip: true, ..adding(pasted(text), "  Spanish  ") };
        let added = brought(&bench, deck).await;
        assert_eq!(added.added, 3, "the same row twice is one card");
        let topic = bench.vault.practice_topic(added.topic_id).unwrap();
        assert_eq!((topic.name.as_str(), topic.pace, topic.flip), ("Spanish", Some(pace), true));
        let mut items = bench.items();
        items.sort_by_key(|item| item.created_at);
        let asked: Vec<&str> =
            items.iter().map(|i| i.card().unwrap().questions[0].ask.text.as_str()).collect();
        assert_eq!(asked, ["hola", "adiós", "gracias"]);

        // A longer list into the same topic: only what is new.
        let deck = AddDeck {
            topic_id: Some(added.topic_id),
            ..adding(pasted("hola\thello\nsí\tyes\n"), "Spanish")
        };
        assert_eq!(brought(&bench, deck).await.added, 1);
        let before = bench.vault.practice_topic(added.topic_id).unwrap();
        let handle = sent(&bench, "hola\thello\nsí\tyes\n".as_bytes());
        let deck = AddDeck {
            topic_id: Some(added.topic_id),
            pace: Some(PracticePace { new_a_day: 50, most_a_day: 400 }),
            flip: !before.flip,
            ..adding(handle.clone(), "Spanish")
        };
        let at = over(&bench, deck).await;
        assert_eq!(at.stage, DeckStage::Failed);
        assert!(at.failure.unwrap().contains("in the topic already"));
        assert_eq!(bench.vault.practice_topic(added.topic_id).unwrap(), before);
        let again = preview(&bench.svc, handle, DeckChoice::default(), None).await;
        assert_eq!(again.unwrap().cards, 2, "it is still here for another choice");
    }

    #[tokio::test]
    async fn what_is_not_a_deck_says_so() {
        let bench = Bench::new();
        let no = preview(&bench.svc, sent(&bench, b"PK\x03\x04 no"), DeckChoice::default(), None);
        assert_eq!(no.await.unwrap_err().code, codes::INVALID);
        let gone = DeckSource::Sent { handle: "nothing".into() };
        assert!(preview(&bench.svc, gone, DeckChoice::default(), None).await.is_err());
        assert_eq!(progress(&bench.svc, "nothing").stage, DeckStage::Failed);
        assert!(add(&bench.svc, adding(pasted("a\tb"), "  ")).is_err());
    }

    #[test]
    fn a_day_in_a_deck_is_a_day_here() {
        let deck = Deck {
            kind: DeckKind::Anki,
            name: String::new(),
            decks: Vec::new(),
            cards: Vec::new(),
            // The first of January 2026, at four in the morning in New York.
            made: 1_767_258_000,
            table: None,
            left_out: Vec::new(),
        };
        let kept = Kept::new();
        let today = jiff::civil::date(2026, 12, 30);
        let zone = TimeZone::get("America/New_York").unwrap();
        let making = Making { batch: "", name: "", deck: &deck, kept: &kept, zone, today };
        assert_eq!(making.day(Due::Day(31)), jiff::civil::date(2026, 2, 1));
        assert_eq!(making.day(Due::At(1_767_258_000)), jiff::civil::date(2026, 1, 1));
        for odd in [Due::Day(i64::MAX), Due::Day(-9_999_999), Due::At(i64::MIN), Due::Day(900_000)]
        {
            assert_eq!(making.day(odd), today);
        }
        let review = |ease, fsrs| Schedule::Review {
            due: Due::Day(31),
            interval: 10,
            ease,
            fsrs,
            last: None,
        };
        let memory = making.memory(&review(0.0, None)).unwrap();
        assert_eq!(memory.last, jiff::civil::date(2026, 1, 22));
        let odd = making.memory(&review(2.5, Some((f64::NAN, 5.0)))).unwrap();
        assert_eq!(odd, making.memory(&review(2.5, None)).unwrap());
    }

    #[tokio::test]
    async fn what_a_deck_left_behind_is_taken_away() {
        let bench = with_files();
        let options =
            ImportOptions { encrypted: Some(true), ..ImportOptions::new(FileOrigin::Practice) };
        bench.vault.import_bytes(b"\x89PNG\r\n\x1a\n", "Card 1.png", &options).unwrap();
        assert_eq!(sweep(&bench.vault, bench.svc.now()).unwrap(), 1);
        assert_eq!(files(&bench), 0);
    }
}
