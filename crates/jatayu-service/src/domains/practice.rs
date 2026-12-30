//! Practice: topics, and the cards, cases, rounds of questions and chapters
//! in them. What they are and every rule about them is
//! [`jatayu_core::practice`]; what a model does for them is
//! [`crate::practice`]. These are their doors.
//!
//! Two things hold for every one of them. An item leaves through
//! [`PracticeItem::for_person`], so a case keeps its answers to itself until
//! it has been marked. And none takes a whole item back: a caller that was
//! never shown the guide would otherwise save the case without it. A change
//! names what it changes, and is made to the item as it is now.

use std::sync::Arc;

use jatayu_core::Vault;
use jatayu_core::id::{FileId, PracticeItemId, PracticeTopicId};
use jatayu_core::practice::view::{self, PracticeHome, PracticeRow};
use jatayu_core::practice::{
    CardMemory, CardState, CaseMode, ImportMakes, MarkShown, PracticeBody, PracticeCard,
    PracticeCase, PracticeGaps, PracticeGrade, PracticeImport, PracticeItem, PracticeOrigin,
    PracticePace, PracticePhase, PracticeQuestion, PracticeSet, PracticeSource, PracticeTopic,
    PracticeTurn, PracticeWork, Rung, SetFrom, SetPart, fsrs, session,
};
use jatayu_core::store::practice::PracticeQuery;
use jiff::Timestamp;
use jiff::civil::Date;
use serde::{Deserialize, Serialize};

use super::Nothing;
use crate::command;
use crate::ctx::Ctx;
use crate::error::{CommandError, CommandResult, codes};
use crate::practice::decks::{
    self, AddDeck, DeckChoice, DeckPreview, DeckProgress, DeckSource, PracticeAdded,
};
use crate::practice::import::PracticeImported;
use crate::practice::live::{self, PracticeCheck, PracticeRecheck};
use crate::practice::sets::Taken;
use crate::practice::{import, sets, task};
use crate::service::{Service, blocking};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OnDay {
    /// The person's own day. The vault's when absent.
    #[serde(default)]
    pub today: Option<Date>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TopicRef {
    pub id: PracticeTopicId,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveTopic {
    pub topic: PracticeTopic,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ListItems {
    /// None is everything in no topic.
    #[serde(default)]
    pub topic_id: Option<PracticeTopicId>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemRef {
    pub id: PracticeItemId,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemRefs {
    pub ids: Vec<PracticeItemId>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StartSession {
    /// Only this topic's cards.
    #[serde(default)]
    pub topic_id: Option<PracticeTopicId>,
    #[serde(default)]
    pub today: Option<Date>,
}

/// One card of a session, with the question it is to be asked.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionCard {
    pub item: PracticeItem,
    pub question: PracticeQuestion,
    /// The topic's name. None for a card in no topic.
    pub topic: Option<String>,
    /// Its topic's cards are turned over rather than answered in words.
    pub flip: bool,
    /// In how many days each grade would bring it back: missed, partly, got
    /// it.
    pub days: [i32; 3],
}

impl SessionCard {
    fn of(item: &PracticeItem, topics: &[PracticeTopic], today: Date) -> Option<Self> {
        let card = item.card()?;
        let topic = topics.iter().find(|topic| Some(topic.id) == item.topic_id);
        let grades = [PracticeGrade::Missed, PracticeGrade::Partly, PracticeGrade::GotIt];
        let days = grades.map(|grade| {
            let due = fsrs::after(card.memory.as_ref(), grade, today).due;
            today.until(due).map_or(1, |span| span.get_days())
        });
        Some(Self {
            question: card.question(),
            topic: topic.map(|topic| topic.name.clone()),
            flip: topic.is_some_and(|topic| topic.flip),
            days,
            item: item.clone(),
        })
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KeepCard {
    pub statement: String,
    /// The words around it.
    #[serde(default)]
    pub passage: String,
    #[serde(default)]
    pub topic_id: Option<PracticeTopicId>,
    /// Where it was kept from. None is a card the person wrote.
    #[serde(default)]
    pub source: Option<PracticeSource>,
    /// A question of the person's own.
    #[serde(default)]
    pub question: Option<PracticeQuestion>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveCard {
    pub id: PracticeItemId,
    pub statement: String,
    #[serde(default)]
    pub topic_id: Option<PracticeTopicId>,
    /// Its questions, when they were edited. Left out otherwise, so that ones
    /// written since the card was opened are not put back to what they were.
    #[serde(default)]
    pub questions: Option<Vec<PracticeQuestion>>,
    /// Ask it afresh, as if it had never been asked.
    #[serde(default)]
    pub restart: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SplitCard {
    pub id: PracticeItemId,
    /// What each of the new cards says.
    pub statements: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SetCardState {
    pub ids: Vec<PracticeItemId>,
    pub state: CardState,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MoveItems {
    pub ids: Vec<PracticeItemId>,
    #[serde(default)]
    pub topic_id: Option<PracticeTopicId>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CheckAnswer {
    pub id: PracticeItemId,
    pub said: String,
    /// The words of the question a card was asked, as they were on the screen:
    /// its own may have been written since.
    #[serde(default)]
    pub shown: String,
    /// In a round of questions, which part,
    #[serde(default)]
    pub part: Option<u32>,
    /// and which question in it.
    #[serde(default)]
    pub question: Option<u32>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AnswerCard {
    pub id: PracticeItemId,
    pub rung: Rung,
    pub grade: PracticeGrade,
    #[serde(default)]
    pub said: String,
    #[serde(default)]
    pub today: Option<Date>,
}

/// What a card was before its last answer.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UndoAnswer {
    pub id: PracticeItemId,
    #[serde(default)]
    pub memory: Option<CardMemory>,
    pub misses: u32,
    pub state: CardState,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewSet {
    /// What they want to learn.
    pub about: String,
    #[serde(default)]
    pub known: String,
    /// None leaves it to the plan.
    #[serde(default)]
    pub wanted: Option<u32>,
    #[serde(default)]
    pub from: SetFrom,
    /// Write the cards without showing the plan first.
    #[serde(default)]
    pub straight_on: bool,
    /// None is a topic of its own, made when its cards are added.
    #[serde(default)]
    pub topic_id: Option<PracticeTopicId>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SavePlan {
    pub id: PracticeItemId,
    pub title: String,
    pub parts: Vec<SetPart>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReplanSet {
    pub id: PracticeItemId,
    /// What should be different.
    #[serde(default)]
    pub wish: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveSetCard {
    pub id: PracticeItemId,
    pub part: u32,
    pub line: u32,
    /// Whatever is absent stays as it is.
    #[serde(default)]
    pub statement: Option<String>,
    #[serde(default)]
    pub questions: Option<Vec<PracticeQuestion>>,
    #[serde(default)]
    pub left_out: Option<bool>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AddSet {
    pub id: PracticeItemId,
    /// None is a new topic, called what the set is.
    #[serde(default)]
    pub topic_id: Option<PracticeTopicId>,
    #[serde(default)]
    pub pace: Option<PracticePace>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewDeck {
    pub source: DeckSource,
    #[serde(default)]
    pub choice: DeckChoice,
    #[serde(default)]
    pub topic_id: Option<PracticeTopicId>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JobRef {
    pub job: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoveBatch {
    pub batch: String,
    /// It has only just come in: all of it goes, a topic made for it too, and
    /// a set is as it was before it was added.
    #[serde(default)]
    pub undo: bool,
    /// Otherwise, the topic whose cards go; none for those in no topic.
    #[serde(default)]
    pub topic_id: Option<PracticeTopicId>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AskAboutCard {
    pub id: PracticeItemId,
    /// What the person had answered.
    #[serde(default)]
    pub said: String,
    /// The words of the question, as in [`CheckAnswer`].
    #[serde(default)]
    pub shown: String,
    /// What has been asked about it already. Kept by the caller: it is talk
    /// about one answer, gone when the next card comes.
    #[serde(default)]
    pub turns: Vec<PracticeTurn>,
    pub text: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FindGaps {
    #[serde(default)]
    pub topic_id: Option<PracticeTopicId>,
    /// Which corner of the topic. The whole of it when empty.
    #[serde(default)]
    pub about: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AnswerGap {
    pub id: PracticeItemId,
    pub part: u32,
    pub question: u32,
    #[serde(default)]
    pub said: String,
    pub grade: PracticeGrade,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewCase {
    pub mode: CaseMode,
    #[serde(default)]
    pub topic_id: Option<PracticeTopicId>,
    #[serde(default)]
    pub about: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SayInCase {
    pub id: PracticeItemId,
    pub text: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FinishCase {
    pub id: PracticeItemId,
    /// What was decided, and why. Only a decision has one.
    #[serde(default)]
    pub answer: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SetMark {
    pub id: PracticeItemId,
    /// Which mark, by its place in the result.
    pub mark: u32,
    #[serde(default)]
    pub struck: Option<bool>,
    #[serde(default)]
    pub shown: Option<MarkShown>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TakeOffers {
    pub id: PracticeItemId,
    /// Which of the cards offered, by their places in the list.
    pub offers: Vec<u32>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportChapter {
    pub file_id: FileId,
    /// Which part, by its place in the document's outline. All of it when
    /// absent.
    #[serde(default)]
    pub section: Option<u32>,
    pub label: String,
    pub make: ImportMakes,
    #[serde(default)]
    pub topic_id: Option<PracticeTopicId>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportText {
    /// JSON: a list of cards, or an object with `cards` and `cases`.
    pub text: String,
    #[serde(default)]
    pub topic_id: Option<PracticeTopicId>,
}

// ---- topics ----------------------------------------------------------------

/// Practice's page: the next session, what is open, and the topics.
async fn practice_home(svc: Arc<Service>, _ctx: Ctx, args: OnDay) -> CommandResult<PracticeHome> {
    let today = args.today.unwrap_or_else(|| svc.today());
    svc.on_vault_listing(move |vault| {
        let items = vault.practice_items(&PracticeQuery::default())?;
        Ok(view::home(vault.practice_topics()?, &items, today))
    })
    .await
}

async fn list_practice_topics(
    svc: Arc<Service>,
    _ctx: Ctx,
    _args: Nothing,
) -> CommandResult<Vec<PracticeTopic>> {
    svc.on_vault_listing(|vault| vault.practice_topics()).await
}

/// Mint a topic without saving it. The id is the core's to allocate, for the
/// reason `new_note` gives.
async fn new_practice_topic(
    svc: Arc<Service>,
    _ctx: Ctx,
    _args: Nothing,
) -> CommandResult<PracticeTopic> {
    Ok(PracticeTopic::new("", svc.now()))
}

async fn save_practice_topic(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: SaveTopic,
) -> CommandResult<PracticeTopic> {
    let now = svc.now();
    svc.on_vault(move |vault| {
        let mut topic = args.topic;
        topic.updated_at = now;
        vault.save_practice_topic(&topic)?;
        Ok(topic)
    })
    .await
}

async fn delete_practice_topic(svc: Arc<Service>, _ctx: Ctx, args: TopicRef) -> CommandResult<()> {
    svc.on_vault(move |vault| vault.delete_practice_topic(args.id)).await
}

// ---- items -----------------------------------------------------------------

async fn list_practice_items(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: ListItems,
) -> CommandResult<Vec<PracticeRow>> {
    svc.on_vault_listing(move |vault| {
        let query = PracticeQuery {
            topic_id: args.topic_id,
            unsorted: args.topic_id.is_none(),
            ..PracticeQuery::default()
        };
        Ok(vault.practice_items(&query)?.iter().map(PracticeRow::of).collect())
    })
    .await
}

async fn practice_item(svc: Arc<Service>, _ctx: Ctx, args: ItemRef) -> CommandResult<PracticeItem> {
    svc.on_vault(move |vault| Ok(vault.practice_item(args.id)?.for_person())).await
}

/// Change one item as it is now, and answer with what the person may see of
/// it.
async fn change(
    svc: &Arc<Service>,
    id: PracticeItemId,
    change: impl FnOnce(&mut PracticeItem) -> jatayu_core::Result<()> + Send + 'static,
) -> CommandResult<PracticeItem> {
    let now = svc.now();
    svc.on_vault(move |vault| Ok(vault.update_practice_item(id, now, change)?.0.for_person())).await
}

/// Change several in one go. One that has been deleted meanwhile is passed
/// over.
async fn change_each(
    svc: &Arc<Service>,
    ids: Vec<PracticeItemId>,
    change: impl FnMut(&mut PracticeItem) -> jatayu_core::Result<()> + Send + 'static,
) -> CommandResult<()> {
    let now = svc.now();
    svc.on_vault(move |vault| vault.update_practice_items(&ids, now, change).map(drop)).await
}

/// Add an item that a model has something to do on, and wake what does it.
async fn add(svc: &Arc<Service>, item: PracticeItem) -> CommandResult<PracticeItem> {
    let item = svc
        .on_vault(move |vault| {
            vault.add_practice_item(&item)?;
            Ok(item)
        })
        .await?;
    if item.work.is_some() {
        task::wake(svc);
    }
    Ok(item.for_person())
}

async fn delete_practice_items(svc: Arc<Service>, _ctx: Ctx, args: ItemRefs) -> CommandResult<()> {
    svc.on_vault(move |vault| {
        // Each is restored by itself when there are a few; a long list would
        // fill Recently deleted, and goes and comes back as one.
        if args.ids.len() <= DELETED_ONE_BY_ONE {
            return args.ids.iter().try_for_each(|id| vault.delete_practice_item(*id));
        }
        let cards = args.ids.len();
        vault.delete_practice_items(&args.ids, &format!("{cards} cards")).map(drop)
    })
    .await
}

/// The most that are kept in Recently deleted as things of their own.
const DELETED_ONE_BY_ONE: usize = 10;

async fn move_practice_items(svc: Arc<Service>, _ctx: Ctx, args: MoveItems) -> CommandResult<()> {
    let to = args.topic_id;
    if let Some(topic) = to {
        svc.on_vault(move |vault| vault.practice_topic(topic)).await?;
    }
    change_each(&svc, args.ids, move |item| {
        item.topic_id = to;
        Ok(())
    })
    .await
}

/// Ask for the work that was given up on once more.
async fn retry_practice_item(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: ItemRef,
) -> CommandResult<PracticeItem> {
    let item = change(&svc, args.id, |item| {
        item.retry();
        Ok(())
    })
    .await?;
    task::wake(&svc);
    Ok(item)
}

/// It has been looked at, so it is not news any more.
async fn seen_practice_item(svc: Arc<Service>, _ctx: Ctx, args: ItemRef) -> CommandResult<()> {
    change(&svc, args.id, |item| {
        item.unseen = false;
        Ok(())
    })
    .await
    .map(drop)
}

// ---- cards -----------------------------------------------------------------

/// The next session: a few cards, or a piece of the day's work in a topic with
/// a pace, each with the question to ask it now and that question's answer, so
/// that it runs with no model and no more round trips than one for each
/// answer.
async fn practice_session(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: StartSession,
) -> CommandResult<Vec<SessionCard>> {
    let today = args.today.unwrap_or_else(|| svc.today());
    svc.on_vault(move |vault| {
        let topics = vault.practice_topics()?;
        // All of them, whichever topic is started: whether there is too much
        // due to begin anything new is a matter of all of them.
        let items = vault.practice_items(&PracticeQuery {
            kinds: vec![jatayu_core::practice::PracticeKind::Card],
            ..PracticeQuery::default()
        })?;
        let queue = session::queue(&items, &topics, args.topic_id, today);
        Ok(queue
            .next
            .into_iter()
            .filter_map(|item| SessionCard::of(item, &topics, today))
            .collect())
    })
    .await
}

/// Keep something as a card, or write one. Its questions are written in the
/// background; it can be asked before they have been.
async fn keep_practice_card(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: KeepCard,
) -> CommandResult<PracticeItem> {
    let origin = if args.source.is_some() { PracticeOrigin::Kept } else { PracticeOrigin::Written };
    let mut card = PracticeCard::new(args.statement.trim());
    card.passage = args.passage.trim().to_string();
    card.source = args.source;
    card.questions = args.question.into_iter().collect();
    let mut item = PracticeItem::new(args.topic_id, origin, PracticeBody::Card(card), svc.now());
    item.begin_card()?;
    add(&svc, item).await
}

async fn save_practice_card(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: SaveCard,
) -> CommandResult<PracticeItem> {
    if let Some(topic) = args.topic_id {
        svc.on_vault(move |vault| vault.practice_topic(topic)).await?;
    }
    let item = change(&svc, args.id, move |item| {
        let card = item.card_mut()?;
        let was = (card.statement.clone(), card.questions.clone());
        card.statement = args.statement.trim().to_string();
        if let Some(questions) = args.questions {
            card.questions = questions;
            card.questions.sort_by_key(|q| q.rung);
        }
        if was != (card.statement.clone(), card.questions.clone()) {
            card.mark_changed();
        }
        let waiting = card.state == CardState::Waiting;
        if args.restart {
            card.restart();
        }
        item.topic_id = args.topic_id;
        // One that has not been begun is written for when it is.
        if args.restart || !waiting {
            let state = item.card_mut()?.state;
            item.begin_card()?;
            if !args.restart {
                item.card_mut()?.state = state;
            }
        }
        Ok(())
    })
    .await?;
    if item.work.is_some() {
        task::wake(&svc);
    }
    Ok(item)
}

/// Make one card into several, each of them new, where one held too much to
/// be remembered.
async fn split_practice_card(svc: Arc<Service>, _ctx: Ctx, args: SplitCard) -> CommandResult<()> {
    let now = svc.now();
    svc.on_vault(move |vault| split(vault, &args, now)).await?;
    task::wake(&svc);
    Ok(())
}

fn split(vault: &Vault, args: &SplitCard, now: Timestamp) -> jatayu_core::Result<()> {
    let whole = vault.practice_item(args.id)?;
    let card =
        whole.card().ok_or_else(|| jatayu_core::Error::Invalid("that is not a card".into()))?;
    let mut parts = Vec::new();
    for statement in args.statements.iter().map(|s| s.trim()).filter(|s| !s.is_empty()) {
        let mut part = PracticeCard::new(statement);
        part.passage = card.passage.clone();
        part.source = card.source.clone();
        let mut item =
            PracticeItem::new(whole.topic_id, whole.origin.clone(), PracticeBody::Card(part), now);
        item.begin_card()?;
        item.validate()?;
        parts.push(item);
    }
    if !(2..=6).contains(&parts.len()) {
        return Err(jatayu_core::Error::Invalid(
            "split a card into between two and six others".into(),
        ));
    }
    parts.iter().try_for_each(|part| vault.add_practice_item(part))?;
    vault.delete_practice_item(args.id)
}

/// Begin cards that are waiting, retire ones that are known, or bring either
/// back.
async fn set_practice_card_state(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: SetCardState,
) -> CommandResult<()> {
    if args.state == CardState::Stuck {
        return Err(CommandError::new(codes::INVALID, "only missing a card makes it stuck"));
    }
    change_each(&svc, args.ids, move |item| {
        if args.state == CardState::Learning {
            return item.begin_card();
        }
        item.card_mut()?.state = args.state;
        item.work = None;
        Ok(())
    })
    .await?;
    task::wake(&svc);
    Ok(())
}

/// What a model makes of an answer. Nothing is written: the grade is the
/// person's to settle, with `answer_practice_card` or `answer_practice_gap`.
async fn check_practice_answer(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: CheckAnswer,
) -> CommandResult<PracticeCheck> {
    let place = args.part.zip(args.question).map(|(p, q)| (p as usize, q as usize));
    live::check(&svc, args.id, place, &args.shown, &args.said).await
}

async fn answer_practice_card(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: AnswerCard,
) -> CommandResult<PracticeItem> {
    let today = args.today.unwrap_or_else(|| svc.today());
    change(&svc, args.id, move |item| {
        item.card_mut()?.settle(args.rung, args.grade, &args.said, today)
    })
    .await
}

/// Take back the last answer to a card, which is then what it was before it.
async fn undo_practice_answer(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: UndoAnswer,
) -> CommandResult<PracticeItem> {
    change(&svc, args.id, move |item| {
        item.card_mut()?.take_back(args.memory, args.misses, args.state)
    })
    .await
}

/// Have the strongest model look again at a card that seems wrong. Nothing is
/// written: what it says is the person's to take, with `save_practice_card`.
async fn recheck_practice_card(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: ItemRef,
) -> CommandResult<PracticeRecheck> {
    live::recheck(&svc, args.id).await
}

async fn ask_about_practice_card(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: AskAboutCard,
) -> CommandResult<String> {
    live::about_card(&svc, args.id, &args.shown, &args.said, &args.turns, &args.text).await
}

/// Keep cards that a round of questions or a case suggested. They wait to be
/// begun, like an import.
async fn take_practice_offers(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: TakeOffers,
) -> CommandResult<PracticeItem> {
    let now = svc.now();
    svc.on_vault(move |vault| {
        let (item, cards) = vault
            .update_practice_item(args.id, now, |item| Ok(item.take_offers(&args.offers, now)))?;
        cards.iter().try_for_each(|card| vault.add_practice_item(card))?;
        Ok(item.for_person())
    })
    .await
}

// ---- rounds of questions ---------------------------------------------------

async fn find_practice_gaps(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: FindGaps,
) -> CommandResult<PracticeItem> {
    let mut about = args.about.trim().to_string();
    if about.is_empty() {
        let Some(topic) = args.topic_id else {
            return Err(CommandError::new(codes::INVALID, "say what to ask about"));
        };
        about = svc.on_vault(move |vault| Ok(vault.practice_topic(topic)?.name)).await?;
    }
    let mut item = PracticeItem::new(
        args.topic_id,
        PracticeOrigin::Prepared,
        PracticeBody::Gaps(PracticeGaps::new(about)),
        svc.now(),
    );
    item.work = Some(PracticeWork::Prepare);
    add(&svc, item).await
}

async fn answer_practice_gap(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: AnswerGap,
) -> CommandResult<PracticeItem> {
    change_gaps(&svc, args.id, move |gaps| {
        gaps.answer(args.part as usize, args.question as usize, &args.said, args.grade)
    })
    .await
}

/// Stop a round before its questions run out.
async fn finish_practice_gaps(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: ItemRef,
) -> CommandResult<PracticeItem> {
    change_gaps(&svc, args.id, PracticeGaps::finish).await
}

/// Change a round, and when that finishes it, offer the cards it calls for
/// and write what it showed in the topic's notes.
async fn change_gaps(
    svc: &Arc<Service>,
    id: PracticeItemId,
    change: impl FnOnce(&mut PracticeGaps) -> jatayu_core::Result<()> + Send + 'static,
) -> CommandResult<PracticeItem> {
    let (now, today) = (svc.now(), svc.today());
    svc.on_vault(move |vault| {
        let (item, found) = vault.update_practice_item(id, now, |item| {
            let gaps = item.gaps_mut()?;
            change(gaps)?;
            if gaps.phase != PracticePhase::Done {
                return Ok(None);
            }
            let (offers, found) = (gaps.offers(), gaps.found());
            item.offers = offers;
            item.offers.truncate(jatayu_core::practice::MAX_OFFERS);
            Ok(found)
        })?;
        if let (Some(found), Some(topic)) = (found, item.topic_id) {
            let line = format!("{}: {found}.", today.strftime("%-d %B %Y"));
            match vault.update_practice_topic(topic, now, |topic| topic.notice(&line)) {
                Ok(_) | Err(jatayu_core::Error::NotFound { .. }) => {}
                Err(e) => return Err(e),
            }
        }
        Ok(item.for_person())
    })
    .await
}

// ---- cases -----------------------------------------------------------------

/// Ask for a case. It is written in the background, and a notice says when it
/// is ready.
async fn new_practice_case(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: NewCase,
) -> CommandResult<PracticeItem> {
    if args.topic_id.is_none() && args.about.trim().is_empty() {
        return Err(CommandError::new(codes::INVALID, "say what it should be about"));
    }
    let mut item = PracticeItem::new(
        args.topic_id,
        PracticeOrigin::Prepared,
        PracticeBody::Case(PracticeCase::new(args.mode, args.about.trim())),
        svc.now(),
    );
    item.work = Some(PracticeWork::Prepare);
    add(&svc, item).await
}

/// The same case once more, from the beginning.
async fn try_practice_case_again(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: ItemRef,
) -> CommandResult<PracticeItem> {
    let done = svc.on_vault(move |vault| vault.practice_item(args.id)).await?;
    let case = done
        .case()
        .ok_or_else(|| CommandError::new(codes::INVALID, "that is not a case"))?
        .again()?;
    let origin = match done.origin {
        PracticeOrigin::Imported { .. } => done.origin,
        _ => PracticeOrigin::Again { item: done.id },
    };
    let item = PracticeItem::new(done.topic_id, origin, PracticeBody::Case(case), svc.now());
    add(&svc, item).await
}

/// Say or ask something in an open case, and get the answer.
async fn say_in_practice_case(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: SayInCase,
) -> CommandResult<PracticeItem> {
    live::say(&svc, args.id, &args.text).await
}

/// Give an answer, or end a conversation, and have it marked.
async fn finish_practice_case(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: FinishCase,
) -> CommandResult<PracticeItem> {
    let item = change(&svc, args.id, move |item| {
        item.case_mut()?.finish(&args.answer)?;
        item.work = Some(PracticeWork::Mark);
        item.failure = None;
        Ok(())
    })
    .await?;
    task::wake(&svc);
    Ok(item)
}

/// Open the guide of a finished case without waiting for its marks, for the
/// person to mark themselves.
async fn mark_practice_case_yourself(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: ItemRef,
) -> CommandResult<PracticeItem> {
    let now = svc.now();
    change(&svc, args.id, move |item| {
        item.case_mut()?.mark_by_self(now)?;
        item.work = None;
        item.failure = None;
        Ok(())
    })
    .await
}

/// Disagree with a mark, or settle one the person is making themselves.
async fn set_practice_mark(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: SetMark,
) -> CommandResult<PracticeItem> {
    change(&svc, args.id, move |item| {
        let mark = item
            .case_mut()?
            .result
            .as_mut()
            .and_then(|result| result.marks.get_mut(args.mark as usize))
            .ok_or_else(|| jatayu_core::Error::Invalid("there is no such mark".into()))?;
        if let Some(struck) = args.struck {
            mark.struck = struck;
        }
        if let Some(shown) = args.shown {
            mark.shown = shown;
        }
        Ok(())
    })
    .await
}

/// Ask about a case that has been marked.
async fn ask_about_practice_case(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: SayInCase,
) -> CommandResult<PracticeItem> {
    live::after(&svc, args.id, &args.text).await
}

// ---- sets of cards ---------------------------------------------------------

/// Refuse a file that this connection may not read.
async fn may_read(svc: &Arc<Service>, ctx: Ctx, id: FileId) -> CommandResult<()> {
    let vault = svc.require()?;
    blocking(move || {
        if super::files::sees_origin(&ctx, vault.file(id)?.origin) {
            return Ok(());
        }
        Err(CommandError::new(codes::FORBIDDEN, "this connection may not read that file"))
    })
    .await
}

/// Ask for a set of cards. It is planned in the background, and a notice says
/// when the plan is there to look at.
async fn new_practice_set(
    svc: Arc<Service>,
    ctx: Ctx,
    args: NewSet,
) -> CommandResult<PracticeItem> {
    match &args.from {
        SetFrom::Nothing => {}
        SetFrom::Web => {
            if !svc.on_vault(|vault| vault.agent_settings()).await?.web {
                return Err(CommandError::new(codes::INVALID, sets::NO_WEB));
            }
        }
        SetFrom::File { file_id, .. } => may_read(&svc, ctx, *file_id).await?,
    }
    let set = PracticeSet {
        known: args.known.trim().to_string(),
        wanted: args.wanted,
        straight_on: args.straight_on,
        ..PracticeSet::new(args.about.trim(), args.from)
    };
    add(&svc, set.into_item(args.topic_id, svc.now())).await
}

/// Keep the plan as the person has it now.
async fn save_practice_plan(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: SavePlan,
) -> CommandResult<PracticeItem> {
    change(&svc, args.id, move |item| item.set_mut()?.edit_plan(args.title, args.parts)).await
}

/// Do something to a set that leaves a model something to do.
async fn set_going(
    svc: &Arc<Service>,
    id: PracticeItemId,
    step: impl FnOnce(&mut PracticeSet) -> jatayu_core::Result<()> + Send + 'static,
) -> CommandResult<PracticeItem> {
    let item = change(svc, id, move |item| {
        let set = item.set_mut()?;
        step(set)?;
        item.work = set.work();
        item.failure = None;
        item.unseen = false;
        Ok(())
    })
    .await?;
    task::wake(svc);
    Ok(item)
}

/// Ask for another plan, with what should be different.
async fn replan_practice_set(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: ReplanSet,
) -> CommandResult<PracticeItem> {
    set_going(&svc, args.id, move |set| set.replan(&args.wish)).await
}

/// Go on from the plan to the cards.
async fn write_practice_set(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: ItemRef,
) -> CommandResult<PracticeItem> {
    set_going(&svc, args.id, PracticeSet::write).await
}

/// Change one of a set's cards, leave it out or put it back.
async fn save_practice_set_card(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: SaveSetCard,
) -> CommandResult<PracticeItem> {
    change(&svc, args.id, move |item| {
        let at = (args.part as usize, args.line as usize);
        item.set_mut()?.edit_card(at, args.statement, args.questions, args.left_out)
    })
    .await
}

/// Add a set's cards to a topic, or to a new one of its own.
async fn add_practice_set(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: AddSet,
) -> CommandResult<PracticeAdded> {
    let vault = svc.require_unlocked()?;
    blocking(move || sets::add(&svc, &vault, args.id, args.topic_id, args.pace)).await
}

/// Take out everything that came in together, to Recently deleted.
async fn remove_practice_batch(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: RemoveBatch,
) -> CommandResult<u32> {
    let vault = svc.require_unlocked()?;
    let taken = if args.undo { Taken::Undo } else { Taken::In(args.topic_id) };
    blocking(move || sets::remove_batch(&svc, &vault, &args.batch, taken)).await
}

// ---- decks from elsewhere --------------------------------------------------

/// What is in a deck, before any of it is kept.
async fn preview_practice_deck(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: PreviewDeck,
) -> CommandResult<DeckPreview> {
    decks::preview(&svc, args.source, args.choice, args.topic_id).await
}

/// Begin bringing a deck in. It goes on by itself, and
/// `practice_deck_progress` says how far it has got.
async fn add_practice_deck(svc: Arc<Service>, _ctx: Ctx, args: AddDeck) -> CommandResult<String> {
    decks::add(&svc, args)
}

async fn practice_deck_progress(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: JobRef,
) -> CommandResult<DeckProgress> {
    Ok(decks::progress(&svc, &args.job))
}

// ---- bringing things in ----------------------------------------------------

/// Have a chapter of a document read into cards or cases.
async fn import_practice_chapter(
    svc: Arc<Service>,
    ctx: Ctx,
    args: ImportChapter,
) -> CommandResult<PracticeItem> {
    may_read(&svc, ctx, args.file_id).await?;
    let label = args.label.trim().to_string();
    let mut item = PracticeItem::new(
        args.topic_id,
        PracticeOrigin::Imported { from: label.clone() },
        PracticeBody::Import(PracticeImport {
            file_id: args.file_id,
            section: args.section,
            label,
            make: args.make,
        }),
        svc.now(),
    );
    item.work = Some(PracticeWork::Prepare);
    add(&svc, item).await
}

/// Bring in cards and cases another program wrote, as JSON.
async fn import_practice_text(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: ImportText,
) -> CommandResult<PracticeImported> {
    let now = svc.now();
    let imported =
        svc.on_vault(move |vault| import::text(vault, args.topic_id, &args.text, now)).await?;
    // A case may have asked for a picture.
    task::wake(&svc);
    Ok(imported)
}

pub static COMMANDS: &[crate::command::Command] = &[
    command! {
        name: "practice_home", scope: Practice, effect: Read,
        args: OnDay, returns: "PracticeHome",
        signature: &[("today", "string | null", false)],
        run: practice_home,
    },
    command! {
        name: "list_practice_topics", scope: Practice, effect: Read,
        args: Nothing, returns: "PracticeTopic[]", signature: &[],
        run: list_practice_topics,
    },
    command! {
        name: "new_practice_topic", scope: Practice, effect: Read,
        args: Nothing, returns: "PracticeTopic", signature: &[],
        run: new_practice_topic,
    },
    command! {
        name: "save_practice_topic", scope: Practice, effect: Write,
        change: PracticeTopic / Updated,
        id: |a: &SaveTopic| Some(a.topic.id.to_string()),
        records: Saves("a practice topic", "practice topics", PracticeTopic),
        args: SaveTopic, returns: "PracticeTopic",
        signature: &[("topic", "PracticeTopic", true)],
        run: save_practice_topic,
    },
    command! {
        name: "delete_practice_topic", scope: Practice, effect: Destructive,
        change: PracticeTopic / Deleted,
        id: |a: &TopicRef| Some(a.id.to_string()),
        records: Deletes("a practice topic", "practice topics", PracticeTopic),
        args: TopicRef, returns: "void",
        signature: &[("id", "PracticeTopicId", true)],
        run: delete_practice_topic,
    },
    command! {
        name: "list_practice_items", scope: Practice, effect: Read,
        args: ListItems, returns: "PracticeRow[]",
        signature: &[("topicId", "PracticeTopicId | null", false)],
        run: list_practice_items,
    },
    command! {
        name: "practice_item", scope: Practice, effect: Read,
        args: ItemRef, returns: "PracticeItem",
        signature: &[("id", "PracticeItemId", true)],
        run: practice_item,
    },
    command! {
        name: "delete_practice_items", scope: Practice, effect: Destructive,
        change: PracticeItem / Deleted,
        ids: |a: &ItemRefs| a.ids.iter().map(|id| id.to_string()).collect(),
        records: Deletes("a practice card", "practice cards", PracticeItem),
        args: ItemRefs, returns: "void",
        signature: &[("ids", "PracticeItemId[]", true)],
        run: delete_practice_items,
    },
    command! {
        name: "move_practice_items", scope: Practice, effect: Write,
        change: PracticeItem / Updated,
        args: MoveItems, returns: "void",
        signature: &[
            ("ids", "PracticeItemId[]", true),
            ("topicId", "PracticeTopicId | null", false),
        ],
        run: move_practice_items,
    },
    command! {
        name: "retry_practice_item", scope: Practice, effect: Write,
        change: PracticeItem / Updated,
        id: |a: &ItemRef| Some(a.id.to_string()),
        args: ItemRef, returns: "PracticeItem",
        signature: &[("id", "PracticeItemId", true)],
        run: retry_practice_item,
    },
    command! {
        name: "seen_practice_item", scope: Practice, effect: Write,
        change: PracticeItem / Updated,
        id: |a: &ItemRef| Some(a.id.to_string()),
        args: ItemRef, returns: "void",
        signature: &[("id", "PracticeItemId", true)],
        run: seen_practice_item,
    },
    command! {
        name: "practice_session", scope: Practice, effect: Read,
        args: StartSession, returns: "PracticeSessionCard[]",
        signature: &[
            ("topicId", "PracticeTopicId | null", false),
            ("today", "string | null", false),
        ],
        run: practice_session,
    },
    command! {
        name: "keep_practice_card", scope: Practice, effect: Write,
        change: PracticeItem / Created,
        args: KeepCard, returns: "PracticeItem",
        signature: &[
            ("statement", "string", true),
            ("passage", "string", false),
            ("topicId", "PracticeTopicId | null", false),
            ("source", "PracticeSource | null", false),
            ("question", "PracticeQuestion | null", false),
        ],
        run: keep_practice_card,
    },
    command! {
        name: "save_practice_card", scope: Practice, effect: Write,
        change: PracticeItem / Updated,
        id: |a: &SaveCard| Some(a.id.to_string()),
        args: SaveCard, returns: "PracticeItem",
        signature: &[
            ("id", "PracticeItemId", true),
            ("statement", "string", true),
            ("topicId", "PracticeTopicId | null", false),
            ("questions", "PracticeQuestion[] | null", false),
            ("restart", "boolean", false),
        ],
        run: save_practice_card,
    },
    command! {
        name: "split_practice_card", scope: Practice, effect: Write,
        change: PracticeItem / Created,
        args: SplitCard, returns: "void",
        signature: &[("id", "PracticeItemId", true), ("statements", "string[]", true)],
        run: split_practice_card,
    },
    command! {
        name: "set_practice_card_state", scope: Practice, effect: Write,
        change: PracticeItem / Updated,
        args: SetCardState, returns: "void",
        signature: &[("ids", "PracticeItemId[]", true), ("state", "PracticeCardState", true)],
        run: set_practice_card_state,
    },
    command! {
        name: "check_practice_answer", scope: Practice, effect: Read,
        args: CheckAnswer, returns: "PracticeCheck",
        signature: &[
            ("id", "PracticeItemId", true),
            ("said", "string", true),
            ("shown", "string", false),
            ("part", "number | null", false),
            ("question", "number | null", false),
        ],
        run: check_practice_answer,
    },
    command! {
        name: "answer_practice_card", scope: Practice, effect: Write,
        change: PracticeItem / Updated,
        id: |a: &AnswerCard| Some(a.id.to_string()),
        args: AnswerCard, returns: "PracticeItem",
        signature: &[
            ("id", "PracticeItemId", true),
            ("rung", "PracticeRung", true),
            ("grade", "PracticeGrade", true),
            ("said", "string", false),
            ("today", "string | null", false),
        ],
        run: answer_practice_card,
    },
    command! {
        name: "undo_practice_answer", scope: Practice, effect: Write,
        change: PracticeItem / Updated,
        id: |a: &UndoAnswer| Some(a.id.to_string()),
        args: UndoAnswer, returns: "PracticeItem",
        signature: &[
            ("id", "PracticeItemId", true),
            ("memory", "PracticeCardMemory | null", false),
            ("misses", "number", true),
            ("state", "PracticeCardState", true),
        ],
        run: undo_practice_answer,
    },
    command! {
        name: "recheck_practice_card", scope: Practice, effect: Read,
        args: ItemRef, returns: "PracticeRecheck",
        signature: &[("id", "PracticeItemId", true)],
        run: recheck_practice_card,
    },
    command! {
        name: "ask_about_practice_card", scope: Practice, effect: Read,
        args: AskAboutCard, returns: "string",
        signature: &[
            ("id", "PracticeItemId", true),
            ("said", "string", false),
            ("shown", "string", false),
            ("turns", "PracticeTurn[]", false),
            ("text", "string", true),
        ],
        run: ask_about_practice_card,
    },
    command! {
        name: "take_practice_offers", scope: Practice, effect: Write,
        change: PracticeItem / Updated,
        id: |a: &TakeOffers| Some(a.id.to_string()),
        args: TakeOffers, returns: "PracticeItem",
        signature: &[("id", "PracticeItemId", true), ("offers", "number[]", true)],
        run: take_practice_offers,
    },
    command! {
        name: "find_practice_gaps", scope: Practice, effect: Write,
        change: PracticeItem / Created,
        args: FindGaps, returns: "PracticeItem",
        signature: &[("topicId", "PracticeTopicId | null", false), ("about", "string", false)],
        run: find_practice_gaps,
    },
    command! {
        name: "answer_practice_gap", scope: Practice, effect: Write,
        change: PracticeItem / Updated,
        id: |a: &AnswerGap| Some(a.id.to_string()),
        args: AnswerGap, returns: "PracticeItem",
        signature: &[
            ("id", "PracticeItemId", true),
            ("part", "number", true),
            ("question", "number", true),
            ("said", "string", false),
            ("grade", "PracticeGrade", true),
        ],
        run: answer_practice_gap,
    },
    command! {
        name: "finish_practice_gaps", scope: Practice, effect: Write,
        change: PracticeItem / Updated,
        id: |a: &ItemRef| Some(a.id.to_string()),
        args: ItemRef, returns: "PracticeItem",
        signature: &[("id", "PracticeItemId", true)],
        run: finish_practice_gaps,
    },
    command! {
        name: "new_practice_case", scope: Practice, effect: Write,
        change: PracticeItem / Created,
        args: NewCase, returns: "PracticeItem",
        signature: &[
            ("mode", "PracticeCaseMode", true),
            ("topicId", "PracticeTopicId | null", false),
            ("about", "string", false),
        ],
        run: new_practice_case,
    },
    command! {
        name: "try_practice_case_again", scope: Practice, effect: Write,
        change: PracticeItem / Created,
        args: ItemRef, returns: "PracticeItem",
        signature: &[("id", "PracticeItemId", true)],
        run: try_practice_case_again,
    },
    command! {
        name: "say_in_practice_case", scope: Practice, effect: Write,
        change: PracticeItem / Updated,
        id: |a: &SayInCase| Some(a.id.to_string()),
        args: SayInCase, returns: "PracticeItem",
        signature: &[("id", "PracticeItemId", true), ("text", "string", true)],
        run: say_in_practice_case,
    },
    command! {
        name: "finish_practice_case", scope: Practice, effect: Write,
        change: PracticeItem / Updated,
        id: |a: &FinishCase| Some(a.id.to_string()),
        args: FinishCase, returns: "PracticeItem",
        signature: &[("id", "PracticeItemId", true), ("answer", "string", false)],
        run: finish_practice_case,
    },
    command! {
        name: "mark_practice_case_yourself", scope: Practice, effect: Write,
        change: PracticeItem / Updated,
        id: |a: &ItemRef| Some(a.id.to_string()),
        args: ItemRef, returns: "PracticeItem",
        signature: &[("id", "PracticeItemId", true)],
        run: mark_practice_case_yourself,
    },
    command! {
        name: "set_practice_mark", scope: Practice, effect: Write,
        change: PracticeItem / Updated,
        id: |a: &SetMark| Some(a.id.to_string()),
        args: SetMark, returns: "PracticeItem",
        signature: &[
            ("id", "PracticeItemId", true),
            ("mark", "number", true),
            ("struck", "boolean | null", false),
            ("shown", "PracticeMarkShown | null", false),
        ],
        run: set_practice_mark,
    },
    command! {
        name: "ask_about_practice_case", scope: Practice, effect: Write,
        change: PracticeItem / Updated,
        id: |a: &SayInCase| Some(a.id.to_string()),
        args: SayInCase, returns: "PracticeItem",
        signature: &[("id", "PracticeItemId", true), ("text", "string", true)],
        run: ask_about_practice_case,
    },
    command! {
        name: "new_practice_set", scope: Practice, effect: Write,
        change: PracticeItem / Created,
        args: NewSet, returns: "PracticeItem",
        signature: &[
            ("about", "string", true),
            ("known", "string", false),
            ("wanted", "number | null", false),
            ("from", "PracticeSetFrom", false),
            ("straightOn", "boolean", false),
            ("topicId", "PracticeTopicId | null", false),
        ],
        run: new_practice_set,
    },
    command! {
        name: "save_practice_plan", scope: Practice, effect: Write,
        change: PracticeItem / Updated,
        id: |a: &SavePlan| Some(a.id.to_string()),
        args: SavePlan, returns: "PracticeItem",
        signature: &[
            ("id", "PracticeItemId", true),
            ("title", "string", true),
            ("parts", "PracticeSetPart[]", true),
        ],
        run: save_practice_plan,
    },
    command! {
        name: "replan_practice_set", scope: Practice, effect: Write,
        change: PracticeItem / Updated,
        id: |a: &ReplanSet| Some(a.id.to_string()),
        args: ReplanSet, returns: "PracticeItem",
        signature: &[("id", "PracticeItemId", true), ("wish", "string", false)],
        run: replan_practice_set,
    },
    command! {
        name: "write_practice_set", scope: Practice, effect: Write,
        change: PracticeItem / Updated,
        id: |a: &ItemRef| Some(a.id.to_string()),
        args: ItemRef, returns: "PracticeItem",
        signature: &[("id", "PracticeItemId", true)],
        run: write_practice_set,
    },
    command! {
        name: "save_practice_set_card", scope: Practice, effect: Write,
        change: PracticeItem / Updated,
        id: |a: &SaveSetCard| Some(a.id.to_string()),
        args: SaveSetCard, returns: "PracticeItem",
        signature: &[
            ("id", "PracticeItemId", true),
            ("part", "number", true),
            ("line", "number", true),
            ("statement", "string | null", false),
            ("questions", "PracticeQuestion[] | null", false),
            ("leftOut", "boolean | null", false),
        ],
        run: save_practice_set_card,
    },
    command! {
        name: "add_practice_set", scope: Practice, effect: Write,
        change: PracticeItem / Created,
        args: AddSet, returns: "PracticeAdded",
        signature: &[
            ("id", "PracticeItemId", true),
            ("topicId", "PracticeTopicId | null", false),
            ("pace", "PracticePace | null", false),
        ],
        run: add_practice_set,
    },
    command! {
        name: "remove_practice_batch", scope: Practice, effect: Destructive,
        change: PracticeItem / Deleted,
        records: Says("Took out practice cards that came in together"),
        args: RemoveBatch, returns: "number",
        signature: &[
            ("batch", "string", true),
            ("undo", "boolean", false),
            ("topicId", "PracticeTopicId | null", false),
        ],
        run: remove_practice_batch,
    },
    command! {
        name: "preview_practice_deck", scope: Practice, effect: Read,
        args: PreviewDeck, returns: "PracticeDeckPreview",
        signature: &[
            ("source", "PracticeDeckSource", true),
            ("choice", "PracticeDeckChoice", false),
            ("topicId", "PracticeTopicId | null", false),
        ],
        run: preview_practice_deck,
    },
    command! {
        name: "add_practice_deck", scope: Practice, effect: Write,
        change: PracticeItem / Created,
        args: AddDeck, returns: "string",
        signature: &[
            ("source", "PracticeDeckSource", true),
            ("choice", "PracticeDeckChoice", false),
            ("name", "string", true),
            ("topicId", "PracticeTopicId | null", false),
            ("pace", "PracticePace | null", false),
            ("flip", "boolean", false),
        ],
        run: add_practice_deck,
    },
    command! {
        name: "practice_deck_progress", scope: Practice, effect: Read,
        args: JobRef, returns: "PracticeDeckProgress",
        signature: &[("job", "string", true)],
        run: practice_deck_progress,
    },
    command! {
        name: "import_practice_chapter", scope: Practice, effect: Write,
        change: PracticeItem / Created,
        args: ImportChapter, returns: "PracticeItem",
        signature: &[
            ("fileId", "FileId", true),
            ("section", "number | null", false),
            ("label", "string", true),
            ("make", "PracticeImportMakes", true),
            ("topicId", "PracticeTopicId | null", false),
        ],
        run: import_practice_chapter,
    },
    command! {
        name: "import_practice_text", scope: Practice, effect: Write,
        change: PracticeItem / Created,
        args: ImportText, returns: "PracticeImported",
        signature: &[("text", "string", true), ("topicId", "PracticeTopicId | null", false)],
        run: import_practice_text,
    },
];
