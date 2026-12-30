//! A set of cards, a step at a time.
//!
//! What a set is, and every rule about one, is
//! [`jatayu_core::practice::set`]; this is who is asked what. The Deep model
//! plans and reviews, the Everyday one writes: the plan's lines carry the
//! facts, so the writing is the part that needs the least judgment, and the
//! review is what finds a card that is wrong (`docs/plans/practice-sets.md`,
//! section 11).
//!
//! # A step
//!
//! One step is a few questions at once and one save, and the pass in
//! [`super::task`] goes round again until the set waits for somebody. So a
//! restart, a lock or a limit goes on from the last save, and a case that
//! somebody is waiting for is written in between.
//!
//! What came back is kept when another question of the same step failed, and
//! the step counts as a try only when nothing did.

use futures::future::join_all;
use jatayu_core::Vault;
use jatayu_core::llm::ModelTier;
use jatayu_core::practice::set::{
    FILE_CHARS, LastDraft, LineAt, LineDraft, MATERIAL_CHARS, MAX_MATERIALS, Material, PlanDraft,
    PracticeSet, ReviewDraft, SetCardDraft, SetFrom, SetMaterial, SetStage,
};
use jatayu_core::practice::{
    MAX_AIM_BYTES, MAX_NAME_BYTES, PracticeItem, PracticeKind, PracticeLink, PracticeOrigin,
    PracticePace, PracticeTopic, PracticeWork, clip, words_of,
};
use jatayu_core::store::practice::PracticeQuery;
use jatayu_core::websearch::{SearchRequest, SearchResult};
use jatayu_core::{PracticeItemId, PracticeTopicId};
use jiff::Timestamp;
use serde::Deserialize;
use std::collections::HashSet;

use super::decks::PracticeAdded;
use super::prompts::sets::{self as prompts, Given, Text};
use super::task::{Desk, Trouble};
use super::{Subject, import};
use crate::error::{CommandError, CommandResult, codes};
use crate::events::{Change, Kind, Op};
use crate::service::Service;
use crate::webpage::{self, Attempt};

/// How many lines a step writes,
const LINES_A_STEP: usize = 40;
/// how many of them go in one question,
const LINES_A_CALL: usize = 10;
/// how many cards a step reviews,
const CARDS_A_STEP: usize = 60;
/// and how many of those go in one question.
const CARDS_A_CALL: usize = 20;
/// How much of what stands around a line's words goes with them, on each side.
const AROUND_CHARS: usize = 300;
/// How many results of each search are looked at, and
const RESULTS: u32 = 6;
/// how many pages are tried for the ones a set may rest on.
const PAGES_TRIED: usize = 12;
/// A page with less than this on it has nothing to plan from, in characters.
const LEAST_PAGE: usize = 800;

/// Do the next step of a set.
pub(super) async fn step(
    desk: &Desk<'_>,
    subject: &Subject,
    set: &PracticeSet,
) -> Result<(), Trouble> {
    match set.stage {
        SetStage::Research => research(desk, subject, set).await,
        SetStage::Plan => plan(desk, subject, set).await,
        SetStage::Lines => lines(desk, subject, set).await,
        SetStage::Write => write(desk, subject, set).await,
        SetStage::Last => last(desk, subject, set).await,
        SetStage::Planned | SetStage::Ready | SetStage::Added => {
            desk.settle(subject.item.id, PracticeWork::Prepare).await
        }
    }
}

/// Put the set as a step left it in the place of what it was, unless it is
/// something else by now, and say so when it wants the person.
async fn keep(
    desk: &Desk<'_>,
    id: PracticeItemId,
    was: &PracticeSet,
    now: PracticeSet,
) -> Result<(), Trouble> {
    let was = was.clone();
    let kept = desk
        .write(id, PracticeWork::Prepare, move |item| {
            let set = item.set_mut()?;
            if *set != was {
                return Ok(None);
            }
            let stage = now.stage;
            let work = now.work();
            *set = now;
            item.work = work;
            item.unseen |= work.is_none();
            Ok(Some((stage, item.title())))
        })
        .await?;
    match kept.flatten() {
        Some((SetStage::Planned, title)) => {
            desk.tell(id, format!("Your plan is ready to look at: {title}"));
        }
        Some((SetStage::Ready, title)) => {
            desk.tell(id, format!("Your cards are ready to look at: {title}"));
        }
        _ => {}
    }
    Ok(())
}

// ---- what it is written from ------------------------------------------------

#[derive(Deserialize)]
struct Searches {
    searches: Vec<String>,
}

/// What a set from the web comes to while Jatayu is not to use it.
pub(crate) const NO_WEB: &str = "Jatayu isn’t allowed to use the web. Turn on “Let Jatayu use the \
                                 web” in Settings → Web search, then try again.";

/// Look for good pages on the web, and read them.
async fn research(desk: &Desk<'_>, subject: &Subject, set: &PracticeSet) -> Result<(), Trouble> {
    // Asked again here: it may have been turned off since.
    if !desk.read(|vault| Ok(vault.agent_settings()?.web)).await? {
        return Err(Trouble::Refused(NO_WEB));
    }
    let asked: Searches = desk.ask_at(ModelTier::Medium, prompts::searches(subject, set)).await?;
    let mut found = Vec::new();
    let mut failed = None;
    let searches = asked.searches.iter().map(|s| s.trim()).filter(|s| !s.is_empty()).take(5);
    // One after another: they go to one search engine, for one person.
    for search in searches {
        let request = SearchRequest::new(search).limit(RESULTS);
        match crate::websearch::search(desk.vault, &request).await {
            Ok(hits) => found.push(hits),
            Err(e) => failed = Some(e),
        }
    }
    if let (true, Some(e)) = (found.iter().all(Vec::is_empty), failed) {
        return Err(e.into());
    }
    let material = read_pages(addresses(found)).await;
    if material.is_empty() {
        return Err(Trouble::Refused(
            "Jatayu couldn’t read a page about that on the web. Delete this and make the set from \
             what Jatayu knows.",
        ));
    }
    let mut after = set.clone();
    after.take_material(material);
    keep(desk, subject.item.id, set, after).await
}

/// The pages to try, the best of every search before the second best of any.
fn addresses(found: Vec<Vec<SearchResult>>) -> Vec<String> {
    let most = found.iter().map(Vec::len).max().unwrap_or(0);
    let mut seen = HashSet::new();
    let mut pages = Vec::new();
    for rank in 0..most {
        for hits in &found {
            let Some(url) = hits.get(rank).map(|hit| hit.url.trim()) else { continue };
            let same = url.split('#').next().unwrap_or(url).trim_end_matches('/').to_lowercase();
            if url.starts_with("http") && seen.insert(same) {
                pages.push(url.to_string());
            }
        }
    }
    pages.truncate(PAGES_TRIED);
    pages
}

/// Read pages until there are as many as a set may rest on. One that will not
/// be read is passed over: there are others.
async fn read_pages(pages: Vec<String>) -> Vec<SetMaterial> {
    let mut read = Vec::new();
    let mut pages = pages.as_slice();
    while read.len() < MAX_MATERIALS && !pages.is_empty() {
        let (next, rest) = pages.split_at((MAX_MATERIALS - read.len()).min(pages.len()));
        pages = rest;
        for page in join_all(next.iter().map(|url| webpage::attempt(url))).await {
            let Ok(Attempt::Read(page)) = page else { continue };
            if page.text.chars().count() < LEAST_PAGE {
                continue;
            }
            let label = if page.title.trim().is_empty() { &page.url } else { &page.title };
            read.push(SetMaterial {
                label: label.trim().to_string(),
                text: page.text.chars().take(MATERIAL_CHARS).collect(),
                url: page.url,
            });
        }
    }
    read
}

/// The texts a set is written from, whole, and whether there was more.
#[derive(Default)]
struct Reading {
    texts: Vec<(String, String)>,
    cut: bool,
}

impl Reading {
    async fn of(desk: &Desk<'_>, set: &PracticeSet) -> Result<Self, Trouble> {
        match &set.from {
            SetFrom::Nothing => Ok(Self::default()),
            SetFrom::Web => {
                let texts = set.material.iter().map(|m| (m.label.clone(), m.text.clone()));
                Ok(Self { texts: texts.collect(), cut: false })
            }
            SetFrom::File { file_id, section, label } => {
                let doc = import::read(desk, *file_id).await?;
                let rendered = import::words(&doc, *section, FILE_CHARS)?.1;
                Ok(Self { texts: vec![(label.clone(), rendered.text)], cut: rendered.truncated })
            }
        }
    }

    fn material(&self) -> Vec<Material<'_>> {
        self.texts.iter().map(|(_, text)| Material::new(text)).collect()
    }

    fn texts(&self) -> Vec<Text<'_>> {
        self.texts.iter().map(|(label, text)| Text { label, text }).collect()
    }
}

/// Lines to write or to review, each with what stands around its words, or
/// those words alone when what they were in has gone.
fn given<'a>(set: &'a PracticeSet, at: &[LineAt], material: &[Material<'a>]) -> Vec<Given<'a>> {
    let around = |at: LineAt| {
        let line = set.line(at).filter(|line| !line.quote.is_empty())?;
        let text = line.from.and_then(|from| material.get(from as usize));
        let found = text.and_then(|text| Some(text.around(&text.find(&line.quote)?, AROUND_CHARS)));
        Some(found.unwrap_or(&line.quote))
    };
    at.iter().map(|&at| Given { at, around: around(at) }).collect()
}

/// What the cards of the set's topic say.
#[derive(Default)]
struct Already {
    statements: Vec<String>,
    words: HashSet<String>,
}

impl Already {
    async fn of(desk: &Desk<'_>, topic: Option<PracticeTopicId>) -> Result<Self, Trouble> {
        let Some(topic) = topic else { return Ok(Self::default()) };
        let items = desk
            .read(move |vault| {
                Ok(vault.practice_items(&PracticeQuery {
                    topic_id: Some(topic),
                    kinds: vec![PracticeKind::Card],
                    ..PracticeQuery::default()
                })?)
            })
            .await?;
        let statements: Vec<String> = items
            .iter()
            .filter_map(PracticeItem::card)
            .map(|card| card.statement.clone())
            .collect();
        let words = statements.iter().map(|statement| words_of(statement)).collect();
        Ok(Self { statements, words })
    }
}

// ---- the steps --------------------------------------------------------------

async fn plan(desk: &Desk<'_>, subject: &Subject, set: &PracticeSet) -> Result<(), Trouble> {
    let reading = Reading::of(desk, set).await?;
    let already = Already::of(desk, subject.item.topic_id).await?;
    let prompt = prompts::plan(subject, set, &already.statements, &reading.texts());
    let draft: PlanDraft = desk.ask(prompt).await?;
    let mut after = set.clone();
    after.take_plan(draft, &already.words, &reading.material())?;
    after.cut = reading.cut;
    keep(desk, subject.item.id, set, after).await
}

#[derive(Deserialize)]
struct Lines {
    lines: Vec<LineDraft>,
}

/// Plan the lines of the next part of a long set. One part at a time, since
/// each is told what the ones before it have.
async fn lines(desk: &Desk<'_>, subject: &Subject, set: &PracticeSet) -> Result<(), Trouble> {
    let mut after = set.clone();
    let Some(part) = set.to_plan() else {
        after.stage = SetStage::Planned;
        return keep(desk, subject.item.id, set, after).await;
    };
    let reading = Reading::of(desk, set).await?;
    let already = Already::of(desk, subject.item.topic_id).await?;
    let prompt = prompts::lines(subject, set, part, &already.statements, &reading.texts());
    let draft: Lines = desk.ask(prompt).await?;
    after.take_lines(part, draft.lines, &already.words, &reading.material())?;
    keep(desk, subject.item.id, set, after).await
}

#[derive(Deserialize)]
struct Written {
    cards: Vec<SetCardDraft>,
}

/// Write the next lines, and look over what has been written.
async fn write(desk: &Desk<'_>, subject: &Subject, set: &PracticeSet) -> Result<(), Trouble> {
    // Each line has its words already: a file that has gone since takes only
    // what stood around them.
    let reading = match Reading::of(desk, set).await {
        Err(trouble) if !trouble.is_for_all() => Reading::default(),
        reading => reading?,
    };
    let material = reading.material();
    let mut after = set.clone();
    let mut failed = Vec::new();
    let mut answered = false;

    let to_write = set.to_write(LINES_A_STEP);
    let calls: Vec<&[LineAt]> = to_write.chunks(LINES_A_CALL).collect();
    let asked = calls.iter().map(|lines| {
        let prompt = prompts::write(subject, set, &given(set, lines, &material));
        desk.ask_at::<Written>(ModelTier::Medium, prompt)
    });
    for (lines, answer) in calls.iter().zip(join_all(asked).await) {
        match answer {
            Ok(written) => {
                after.take_written(lines, written.cards);
                answered = true;
            }
            Err(e) => failed.push(e),
        }
    }

    if !failed.iter().any(Trouble::is_for_all) {
        let to_review = after.to_review(CARDS_A_STEP);
        let calls: Vec<&[LineAt]> = to_review.chunks(CARDS_A_CALL).collect();
        let written = after.clone();
        let asked = calls.iter().map(|cards| {
            let prompt = prompts::review(subject, &written, &given(&written, cards, &material));
            desk.ask::<ReviewDraft>(prompt)
        });
        for (cards, answer) in calls.iter().zip(join_all(asked).await) {
            match answer {
                Ok(review) => {
                    after.take_review(cards, review);
                    answered = true;
                }
                Err(e) => failed.push(e),
            }
        }
    }

    let over = after.to_write(1).is_empty() && after.to_review(1).is_empty();
    let nothing = over && after.written() == 0;
    if over && !nothing {
        after.stage = SetStage::Last;
        answered = true;
    }
    if answered {
        keep(desk, subject.item.id, set, after).await?;
    }
    if nothing {
        return Err(Trouble::Refused("None of the cards could be written. Press Try again."));
    }
    // What is the matter with the account or the vault stops everything; one
    // question that went wrong is asked again next time round.
    match failed.into_iter().max_by_key(Trouble::is_for_all) {
        Some(trouble) if trouble.is_for_all() || !answered => Err(trouble),
        _ => Ok(()),
    }
}

/// Look at every card together, once.
async fn last(desk: &Desk<'_>, subject: &Subject, set: &PracticeSet) -> Result<(), Trouble> {
    let left = |at: &LineAt| {
        set.line(*at).and_then(|line| line.card.as_ref()).is_some_and(|card| !card.left_out)
    };
    let asked: Vec<LineAt> = set.lines().map(|(at, _)| at).filter(left).collect();
    let mut after = set.clone();
    let draft = if asked.is_empty() {
        LastDraft::default()
    } else {
        let already = Already::of(desk, subject.item.topic_id).await?;
        desk.ask(prompts::last(subject, set, &asked, &already.statements)).await?
    };
    after.take_last(&asked, draft);
    if after.lines().next().is_none() {
        return Err(Trouble::Again(CommandError::new(codes::QUICK, "nothing was left of the set")));
    }
    keep(desk, subject.item.id, set, after).await
}

// ---- its cards ---------------------------------------------------------------

/// Add a set's cards to `topic`, or to a new one called what it is. Blocking.
pub fn add(
    svc: &Service,
    vault: &Vault,
    id: PracticeItemId,
    topic: Option<PracticeTopicId>,
    pace: Option<PracticePace>,
) -> CommandResult<PracticeAdded> {
    let now = svc.now();
    // It is marked first, so that two who add it at once add it once.
    let (item, ()) = vault.update_practice_item(id, now, |item| {
        let set = item.set_mut()?;
        set.at(SetStage::Ready)?;
        if set.cards().next().is_none() {
            return Err(jatayu_core::Error::Invalid(
                "every card in that set has been left out".into(),
            ));
        }
        set.stage = SetStage::Added;
        item.unseen = false;
        Ok(())
    })?;
    let added = put_cards(svc, vault, &item, topic, pace, now);
    if added.is_err() {
        vault.update_practice_item(id, now, |item| {
            item.set_mut()?.stage = SetStage::Ready;
            Ok(())
        })?;
    }
    added
}

fn put_cards(
    svc: &Service,
    vault: &Vault,
    item: &PracticeItem,
    topic: Option<PracticeTopicId>,
    pace: Option<PracticePace>,
    now: Timestamp,
) -> CommandResult<PracticeAdded> {
    let Some(set) = item.set() else {
        return Err(CommandError::new(codes::INVALID, "that is not a set of cards"));
    };
    let (id, made) = match topic {
        Some(topic) => {
            if pace.is_some() {
                vault.update_practice_topic(topic, now, |topic| topic.pace = pace)?;
            }
            (topic, false)
        }
        None => {
            let mut name = if set.title.is_empty() { &set.about } else { &set.title }.clone();
            clip(&mut name, MAX_NAME_BYTES);
            let mut topic = PracticeTopic::new(name, now);
            topic.aim.clone_from(&set.about);
            clip(&mut topic.aim, MAX_AIM_BYTES);
            topic.pace = pace;
            vault.save_practice_topic(&topic)?;
            (topic.id, true)
        }
    };
    let there: HashSet<String> = vault
        .practice_items(&PracticeQuery {
            topic_id: Some(id),
            kinds: vec![PracticeKind::Card],
            ..PracticeQuery::default()
        })?
        .iter()
        .filter_map(PracticeItem::card)
        .map(|card| words_of(&card.statement))
        .collect();
    let mut cards = set.to_items(item.id, Some(id), now);
    cards.retain(|card| card.card().is_some_and(|c| !there.contains(&words_of(&c.statement))));
    place(svc, vault, set, &mut cards);
    let done = vault.add_practice_items(&cards).and_then(|()| {
        vault.update_practice_item(item.id, now, |item| {
            item.topic_id = Some(id);
            Ok(())
        })
    });
    if let Err(e) = done {
        if made {
            let _ = vault.delete_practice_topic(id);
        }
        return Err(e.into());
    }
    let batch = item.id.to_string();
    if made {
        svc.state.practice_decks.made_topic(&batch, id);
        svc.events().changed(Change::new(Kind::PracticeTopic, Op::Created));
    }
    let added = u32::try_from(cards.len()).unwrap_or(u32::MAX);
    Ok(PracticeAdded { topic_id: id, batch, added, changed: 0 })
}

/// Say where in its document each card's words are, so that it opens there.
/// Left out when the document cannot be read any more: the card is as good.
fn place(svc: &Service, vault: &Vault, set: &PracticeSet, cards: &mut [PracticeItem]) {
    let SetFrom::File { file_id, section, .. } = &set.from else { return };
    let read = vault.file(*file_id).ok().and_then(|file| {
        let documents = svc.documents().ok()?;
        documents.text(vault, &file).ok()
    });
    let Some(doc) = read else { return };
    let Ok((range, _)) = import::words(&doc, *section, FILE_CHARS) else { return };
    let blocks: Vec<(usize, Material)> =
        range.map(|at| (at, Material::new(&doc.blocks[at].text))).collect();
    for card in cards.iter_mut().filter_map(|item| item.card_mut().ok()) {
        let at = blocks.iter().find(|(_, block)| block.find(&card.passage).is_some());
        let Some((at, _)) = at.filter(|_| !card.passage.is_empty()) else { continue };
        if let Some(PracticeLink::File { .. }) = card.source.as_ref().and_then(|s| s.link.as_ref())
            && let Some(source) = card.source.as_mut()
        {
            source.link = Some(import::place(&doc, *file_id, *at));
        }
    }
}

/// Which cards of a batch are taken out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Taken {
    /// Those in one topic, or in none. One that was moved since stays where it
    /// was put.
    In(Option<PracticeTopicId>),
    /// All of them, just after they came in: the topic that was made for them
    /// goes too when there is nothing else in it, and a set can be added again.
    Undo,
}

/// Take out the cards that came in with `batch`, to Recently deleted as one
/// thing. Blocking.
pub fn remove_batch(svc: &Service, vault: &Vault, batch: &str, taken: Taken) -> CommandResult<u32> {
    let now = svc.now();
    let cards = vault.practice_items(&PracticeQuery {
        kinds: vec![PracticeKind::Card],
        ..PracticeQuery::default()
    })?;
    let came: Vec<&PracticeItem> = cards
        .iter()
        .filter(|item| {
            item.card().and_then(|card| card.batch.as_ref()).is_some_and(|b| b.id == batch)
                && match taken {
                    Taken::In(topic) => item.topic_id == topic,
                    Taken::Undo => true,
                }
        })
        .collect();
    let set = batch
        .parse::<PracticeItemId>()
        .ok()
        .and_then(|id| vault.practice_item(id).ok())
        .filter(|item| item.set().is_some());
    let name = set.as_ref().map(PracticeItem::title).or_else(|| {
        came.iter().find_map(|item| match &item.origin {
            PracticeOrigin::Imported { from } => Some(from.clone()),
            _ => None,
        })
    });
    let ids: Vec<PracticeItemId> = came.iter().map(|item| item.id).collect();
    let removed = vault.delete_practice_items(&ids, name.as_deref().unwrap_or("Cards"))?;
    if taken == Taken::Undo {
        let made = svc.state.practice_decks.take_made(batch);
        if let Some(set) = &set {
            vault.update_practice_item(set.id, now, |item| {
                item.topic_id = item.topic_id.filter(|topic| Some(*topic) != made);
                item.set_mut()?.stage = SetStage::Ready;
                Ok(())
            })?;
        }
        if let Some(topic) = made
            && vault.practice_items(&PracticeQuery::topic(topic))?.is_empty()
        {
            vault.delete_practice_topic(topic)?;
            svc.events().changed(Change::new(Kind::PracticeTopic, Op::Deleted));
        }
    }
    Ok(u32::try_from(removed).unwrap_or(u32::MAX))
}

#[cfg(test)]
mod tests {
    use jatayu_core::files::{FileOrigin, ImportOptions};
    use jatayu_core::practice::CardState;
    use serde_json::{Value, json};

    use super::*;
    use crate::practice::task::Tries;
    use crate::practice::task::tests::{Bench, Scripted};

    fn card(n: usize, statement: &str) -> Value {
        json!({ "line": n, "statement": statement, "questions": [
            { "rung": "recall", "ask": format!("{statement}?"), "answer": statement },
        ] })
    }

    fn a_plan() -> Value {
        json!({ "title": "Poker", "why": "Enough to begin.", "parts": [
            { "name": "Odds", "covers": "Numbers.", "cards": 2,
              "lines": ["Nine outs are 35%.", "Four outs are 17%."] },
            { "name": "Position", "covers": "", "cards": 1, "lines": ["The button acts last."] },
        ] })
    }

    fn unchanged() -> Value {
        json!({ "worked": [], "changes": [] })
    }

    fn ask(bench: &Bench, set: PracticeSet) -> PracticeItem {
        let item = set.into_item(None, bench.svc.now());
        bench.vault.add_practice_item(&item).unwrap();
        item
    }

    fn set_of(bench: &Bench, id: PracticeItemId) -> PracticeSet {
        bench.item(id).set().unwrap().clone()
    }

    /// Go on from the plan, as the command does.
    fn go_on(bench: &Bench, id: PracticeItemId) {
        let change = |item: &mut PracticeItem| {
            let set = item.set_mut()?;
            set.write()?;
            item.work = set.work();
            Ok(())
        };
        bench.vault.update_practice_item(id, bench.svc.now(), change).unwrap();
    }

    fn systems(asker: &Scripted) -> Vec<&'static str> {
        asker.asked().iter().map(|prompt| prompt.system.split('.').next().unwrap()).collect()
    }

    #[tokio::test]
    async fn a_set_goes_from_what_they_want_to_cards_they_can_add() {
        let bench = Bench::new();
        let id = ask(&bench, PracticeSet::new("poker", SetFrom::Nothing)).id;
        bench.pass(&Scripted::new([a_plan()]), &mut Tries::default()).await;
        let item = bench.item(id);
        assert_eq!((item.set().unwrap().stage, item.work), (SetStage::Planned, None));
        assert!(item.unseen, "the plan wants looking at");
        assert_eq!(item.title(), "Poker");

        go_on(&bench, id);
        let asker = Scripted::new([
            // The second line does not come back, and is asked for again.
            json!({ "cards": [card(1, "Nine outs are 33%."), card(3, "The button acts last.")] }),
            json!({ "worked": [], "changes": [{
                "card": 1, "what": "fix", "why": "It is 35%.",
                "statement": "Nine outs are 35%.",
                "questions": [{ "rung": "recall", "ask": "Nine outs?", "answer": "35%" }],
            }] }),
            json!({ "cards": [card(1, "Four outs are 17%.")] }),
            unchanged(),
            json!({ "changes": [], "added": [card(0, "Fold when you are behind.")] }),
        ]);
        bench.pass(&asker, &mut Tries::default()).await;
        let item = bench.item(id);
        let set = item.set().unwrap();
        assert_eq!((set.stage, item.work, item.unseen), (SetStage::Ready, None, true));
        let said: Vec<&str> = set.cards().map(|(_, card)| card.statement.as_str()).collect();
        assert_eq!(
            said,
            [
                "Nine outs are 35%.",
                "Four outs are 17%.",
                "The button acts last.",
                "Fold when you are behind."
            ]
        );
        assert_eq!(asker.asked().len(), 5);
        // The one that writes is given its lines and the plan, and a review
        // the lines beside the cards.
        assert!(asker.asked()[0].user.contains("1. (part 1) Nine outs are 35%."));
        assert!(asker.asked()[1].user.contains("its line in the plan: Nine outs are 35%."));
        assert_ne!(systems(&asker)[0], systems(&asker)[1]);
    }

    #[tokio::test]
    async fn what_came_back_is_kept_and_the_rest_is_gone_on_with() {
        let bench = Bench::new();
        let mut set = PracticeSet::new("poker", SetFrom::Nothing);
        set.straight_on = true;
        let id = ask(&bench, set).id;
        // The plan, the writing, and then nothing answers any more.
        let written = json!({ "cards": [card(1, "a one"), card(2, "a two"), card(3, "a three")] });
        bench.pass(&Scripted::new([a_plan(), written]), &mut Tries::default()).await;
        let set = set_of(&bench, id);
        assert_eq!((set.stage, set.written()), (SetStage::Write, 3), "it did not stop at the plan");
        assert_eq!(set.to_review(9).len(), 3);
        assert_eq!(bench.item(id).work, Some(PracticeWork::Prepare));

        // Started again: only what is left is asked.
        let asker = Scripted::new([unchanged(), json!({ "changes": [], "added": [] })]);
        bench.pass(&asker, &mut Tries::default()).await;
        assert_eq!(set_of(&bench, id).stage, SetStage::Ready);
        assert_eq!(asker.asked().len(), 2);
    }

    #[tokio::test]
    async fn a_long_plan_is_asked_for_a_part_at_a_time() {
        let bench = Bench::new();
        let mut set = PracticeSet::new("anatomy", SetFrom::Nothing);
        set.wanted = Some(110);
        let id = ask(&bench, set).id;
        let part = |name: &str| json!({ "name": name, "covers": "", "cards": 55, "lines": [] });
        let asker = Scripted::new([
            json!({ "title": "Anatomy", "why": "", "parts": [part("Bones"), part("Muscles")] }),
            json!({ "lines": ["The femur is the longest."] }),
            json!({ "lines": ["The heart is one.", "The femur is the longest."] }),
        ]);
        bench.pass(&asker, &mut Tries::default()).await;
        let set = set_of(&bench, id);
        assert_eq!((set.stage, set.lines().count(), set.repeats), (SetStage::Planned, 2, 1));
        assert!(asker.asked()[0].user.contains("leave the lines for later"));
        assert!(asker.asked()[1].user.contains("Write the lines of part 1, Bones: 55 of them."));
        assert!(asker.asked()[2].user.contains("- The femur is the longest."));

        // Planned again, every part is told what is to be different.
        let change = |item: &mut PracticeItem| {
            let set = item.set_mut()?;
            set.replan("no Latin")?;
            item.work = set.work();
            Ok(())
        };
        bench.vault.update_practice_item(id, bench.svc.now(), change).unwrap();
        let asker = Scripted::new([
            json!({ "title": "Anatomy", "why": "", "parts": [part("Bones"), part("Muscles")] }),
            json!({ "lines": ["The thigh bone is the longest."] }),
            json!({ "lines": ["The heart is one."] }),
        ]);
        bench.pass(&asker, &mut Tries::default()).await;
        assert!(asker.asked().iter().all(|asked| asked.user.contains("no Latin")));
        let set = set_of(&bench, id);
        assert_eq!((set.stage, set.wish.as_str()), (SetStage::Planned, ""));
    }

    #[tokio::test]
    async fn nothing_is_read_on_the_web_while_it_is_turned_off() {
        let bench = Bench::new();
        assert!(!bench.vault.agent_settings().unwrap().web);
        let id = ask(&bench, PracticeSet::new("poker", SetFrom::Web)).id;
        let asker = Scripted::new([]);
        bench.pass(&asker, &mut Tries::default()).await;
        let item = bench.item(id);
        assert_eq!((item.work, item.failure.as_deref()), (None, Some(NO_WEB)));
        assert!(asker.asked().is_empty());
    }

    #[tokio::test]
    async fn another_plan_keeps_what_they_wrote_and_is_told_what_they_ask() {
        let bench = Bench::new();
        let id = ask(&bench, PracticeSet::new("poker", SetFrom::Nothing)).id;
        bench.pass(&Scripted::new([a_plan()]), &mut Tries::default()).await;
        let change = |item: &mut PracticeItem| {
            let set = item.set_mut()?;
            let mut parts = set.parts.clone();
            parts[0].lines[0].text = "Nine outs are about a third.".into();
            set.edit_plan("Poker".into(), parts)?;
            set.replan("less arithmetic")?;
            item.work = set.work();
            Ok(())
        };
        bench.vault.update_practice_item(id, bench.svc.now(), change).unwrap();
        let asker = Scripted::new([json!({ "title": "Poker", "why": "", "parts": [
            { "name": "Position", "covers": "", "cards": 1, "lines": ["The button acts last."] },
        ] })]);
        bench.pass(&asker, &mut Tries::default()).await;
        let asked = &asker.asked()[0].user;
        assert!(asked.contains("less arithmetic"));
        assert!(asked.contains("- Nine outs are about a third. (theirs"));
        let set = set_of(&bench, id);
        let lines: Vec<&str> = set.lines().map(|(_, line)| line.text.as_str()).collect();
        assert_eq!(lines, ["The button acts last.", "Nine outs are about a third."]);
        assert_eq!(set.wish, "");
    }

    #[tokio::test]
    async fn a_set_from_a_document_rests_on_words_that_are_in_it() {
        let bench = Bench::new();
        let folder = bench.dir.path().join("files");
        assert!(bench.vault.set_up_files_folder(Some(&folder)).unwrap().is_available());
        let options =
            ImportOptions { encrypted: Some(false), ..ImportOptions::new(FileOrigin::Files) };
        let text = "# Futures\n\nNothing much here.\n\nA future does nothing until it is polled.\n";
        let file = bench.vault.import_bytes(text.as_bytes(), "book.md", &options).unwrap();
        let from = SetFrom::File { file_id: file.id, section: None, label: "A book".into() };
        let without_it = ask(&bench, PracticeSet::new("futures", from.clone())).id;
        let id = ask(&bench, PracticeSet::new("futures", from)).id;
        let line = |line: &str, quote: &str| json!({ "line": line, "quote": quote, "from": 1 });
        let plan = json!({ "title": "Futures", "why": "", "parts": [
            { "name": "Polling", "covers": "", "cards": 2, "lines": [
                line("A future is lazy.", "A future does nothing until it is polled."),
                line("A future is fast.", "Futures are the fastest thing there is."),
            ] },
        ] });
        let both = Scripted::new([plan.clone(), plan]);
        bench.pass(&both, &mut Tries::default()).await;
        go_on(&bench, id);
        let asker = Scripted::new([
            json!({ "cards": [card(1, "A future is lazy."), card(2, "A future is fast.")] }),
            unchanged(),
            json!({ "changes": [], "added": [] }),
        ]);
        bench.pass(&asker, &mut Tries::default()).await;
        let asked = &asker.asked()[0].user;
        assert!(asked.contains("what it is from: ") && asked.contains("Nothing much here."));
        let notes: Vec<bool> =
            set_of(&bench, id).cards().map(|(_, card)| card.note.is_empty()).collect();
        assert_eq!(notes, [true, false], "the one whose words are not in it says so");

        let added = add(&bench.svc, &bench.vault, id, None, None).unwrap();
        let items = bench.items();
        let first = items.iter().find(|i| i.title() == "A future is lazy.").unwrap();
        assert!(matches!(&first.origin, PracticeOrigin::Imported { from } if from == "A book"));
        let source = first.card().unwrap().source.as_ref().unwrap();
        assert!(matches!(source.link, Some(PracticeLink::File { block: Some(2), .. })));
        assert_eq!(added.added, 2);

        // The file goes while another is being written: that one is finished.
        bench.vault.trash_files(&[file.id]).unwrap();
        bench.vault.delete_files_forever(&[file.id]).unwrap();
        go_on(&bench, without_it);
        let asker = Scripted::new([
            json!({ "cards": [card(1, "A future is lazy."), card(2, "A future is fast.")] }),
            unchanged(),
            json!({ "changes": [], "added": [] }),
        ]);
        bench.pass(&asker, &mut Tries::default()).await;
        assert!(asker.asked()[0].user.contains("A future does nothing until it is polled."));
        assert_eq!(set_of(&bench, without_it).stage, SetStage::Ready);
        assert_eq!(add(&bench.svc, &bench.vault, without_it, None, None).unwrap().added, 2);
    }

    #[tokio::test]
    async fn one_that_cannot_be_written_says_so_and_can_be_tried_again() {
        let bench = Bench::new();
        let mut set = PracticeSet::new("poker", SetFrom::Nothing);
        set.straight_on = true;
        let id = ask(&bench, set).id;
        let none = || json!({ "cards": [] });
        bench.pass(&Scripted::new([a_plan(), none(), none()]), &mut Tries::default()).await;
        let item = bench.item(id);
        assert_eq!((item.work, item.failure.is_some()), (None, true));

        let retry = |item: &mut PracticeItem| {
            item.retry();
            Ok(())
        };
        bench.vault.update_practice_item(id, bench.svc.now(), retry).unwrap();
        let asker = Scripted::new([
            json!({ "cards": [card(1, "a one"), card(2, "a two"), card(3, "a three")] }),
            unchanged(),
            json!({ "changes": [], "added": [] }),
        ]);
        bench.pass(&asker, &mut Tries::default()).await;
        let item = bench.item(id);
        assert_eq!((item.set().unwrap().stage, item.failure), (SetStage::Ready, None));
    }

    async fn ready(bench: &Bench) -> PracticeItemId {
        let mut set = PracticeSet::new("to play poker", SetFrom::Nothing);
        set.straight_on = true;
        let id = ask(bench, set).id;
        let asker = Scripted::new([
            a_plan(),
            json!({ "cards": [card(1, "a one"), card(2, "a two"), card(3, "a three")] }),
            unchanged(),
            json!({ "changes": [], "added": [] }),
        ]);
        bench.pass(&asker, &mut Tries::default()).await;
        assert_eq!(set_of(bench, id).stage, SetStage::Ready);
        id
    }

    #[tokio::test]
    async fn its_cards_are_added_once_and_can_be_taken_out_again() {
        let bench = Bench::new();
        let id = ready(&bench).await;
        let pace = PracticePace { new_a_day: 5, most_a_day: 50 };
        let added = add(&bench.svc, &bench.vault, id, None, Some(pace)).unwrap();
        assert_eq!(added.added, 3);
        let topic = bench.vault.practice_topic(added.topic_id).unwrap();
        assert_eq!((topic.name.as_str(), topic.aim.as_str()), ("Poker", "to play poker"));
        assert_eq!(topic.pace, Some(pace));
        assert_eq!(bench.item(id).topic_id, Some(topic.id), "the set is in its topic");
        let cards: Vec<PracticeItem> =
            bench.items().into_iter().filter(|item| item.card().is_some()).collect();
        assert!(cards.iter().all(|item| {
            let card = item.card().unwrap();
            item.work.is_none() && card.as_is && card.state == CardState::Learning
        }));
        assert!(add(&bench.svc, &bench.vault, id, None, None).is_err(), "not twice");

        assert_eq!(remove_batch(&bench.svc, &bench.vault, &added.batch, Taken::Undo).unwrap(), 3);
        let item = bench.item(id);
        assert_eq!((item.set().unwrap().stage, item.topic_id), (SetStage::Ready, None));
        assert!(bench.vault.practice_topics().unwrap().is_empty(), "nor is its topic left");
        assert_eq!(add(&bench.svc, &bench.vault, id, None, None).unwrap().added, 3);
    }

    #[tokio::test]
    async fn a_topic_does_not_get_a_card_it_has_word_for_word() {
        let bench = Bench::new();
        let id = ready(&bench).await;
        let topic = PracticeTopic::new("Cards", bench.svc.now());
        bench.vault.save_practice_topic(&topic).unwrap();
        let mut there = crate::practice::task::tests::a_card();
        there.topic_id = Some(topic.id);
        there.card_mut().unwrap().statement = "A “One”.".into();
        bench.vault.add_practice_item(&there).unwrap();
        let added = add(&bench.svc, &bench.vault, id, Some(topic.id), None).unwrap();
        assert_eq!(added.added, 2);
        // Later, and not at once: the topic was there before, and stays, and
        // so does a card that was moved out of it.
        let moved = bench.items().into_iter().find(|item| item.title() == "a two").unwrap();
        let out = |item: &mut PracticeItem| {
            item.topic_id = None;
            Ok(())
        };
        bench.vault.update_practice_item(moved.id, bench.svc.now(), out).unwrap();
        let here = Taken::In(Some(topic.id));
        assert_eq!(remove_batch(&bench.svc, &bench.vault, &added.batch, here).unwrap(), 1);
        assert_eq!(bench.item(moved.id).title(), "a two");
        assert_eq!(set_of(&bench, id).stage, SetStage::Added);
        assert!(bench.vault.practice_topic(topic.id).is_ok());
    }

    #[test]
    fn the_best_of_every_search_is_read_first() {
        let hit = |url: &str| SearchResult { url: url.into(), ..SearchResult::default() };
        let found = vec![
            vec![hit("https://a.example/1"), hit("https://a.example/2")],
            vec![hit("https://b.example/1/"), hit("https://A.example/1#top"), hit("ftp://c")],
        ];
        assert_eq!(
            addresses(found),
            ["https://a.example/1", "https://b.example/1/", "https://a.example/2"]
        );
    }
}
