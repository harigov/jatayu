//! What a session asks, and what an answer does to a card.
//!
//! Every rule that keeps Practice from becoming a chore is here, as a number:
//! five cards at a time, two new ones at most, no new ones at all while more
//! is due than a week of sessions gets through, and a card missed four times
//! in a row taken out until somebody rewrites it.
//!
//! # A topic with a pace
//!
//! Five a day does not get through a deck of two thousand, so a topic can have
//! a [`PracticePace`]: so many new cards a day, and so many at most all told.
//! Its day is what is due, up to the most, and then new cards, up to their
//! number and to what the most leaves. A topic that has fallen behind catches
//! up by itself: it begins nothing new until what is due fits in its day, and
//! under a cap the cards likeliest still to be remembered go first, because
//! that is what saves the most of them. One topic never holds another back.
//!
//! How much of the day is done is read off the cards. There is no counter to
//! disagree with them, and two devices agree without asking each other.

use super::fsrs::{self, CardMemory};
use super::{
    CardReview, CardState, MAX_SAID_BYTES, PracticeCard, PracticeContent, PracticeGrade,
    PracticeItem, PracticePace, PracticeQuestion, PracticeTopic, Rung, clip,
};
use crate::error::{Error, Result};
use crate::id::PracticeTopicId;
use jiff::civil::Date;
use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

/// How many cards one session asks.
pub const CARDS: usize = 5;
/// How many of them may never have been asked before.
pub const NEW_CARDS: usize = 2;
/// This many due -- a week of daily sessions -- and no new card begins.
pub const FULL: usize = CARDS * 7;
/// How many cards one session asks when a topic with a pace has some in it.
pub const PACED_CARDS: usize = 20;
/// Misses in a row that take a card out of the queue,
pub const STUCK_AFTER: u32 = 4;
/// and for one that is asked as it is, whose words nobody here chose.
pub const STUCK_AFTER_AS_IS: u32 = 8;
/// What a card with no questions yet asks, before its own statement.
const STAND_IN: &str = "In your own words, what does this mean, and why does it matter?\n\n";
/// How many answers a card remembers.
pub const MAX_LOG: usize = 20;
/// A card remembered for longer than this many days is asked to be explained
/// rather than recalled,
const EXPLAIN_PAST_DAYS: f64 = 7.0;
/// and one remembered for longer than this, to be used on something new.
const APPLY_PAST_DAYS: f64 = 60.0;
/// How much of an answer the log keeps.
const LOG_LINE_BYTES: usize = 300;
/// Roughly how long one card takes, in seconds: read, think, answer, check.
const SECONDS_A_CARD: u32 = 45;
/// And one that is thought about and turned over.
const SECONDS_A_FLIP: u32 = 12;

/// What there is to ask today.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Queue<'a> {
    /// The cards of the next session, in the order to ask them.
    pub next: Vec<&'a PracticeItem>,
    /// Everything due today, whether or not it fits.
    pub due: usize,
    /// How many of `next` have never been asked.
    pub fresh: usize,
    /// So much is due that no new card is begun.
    pub full: bool,
    /// Everything still to be asked today, `next` first.
    pub today: Vec<&'a PracticeItem>,
    /// Roughly how long the session takes, and all that is left today.
    seconds: u32,
    seconds_left: u32,
}

impl Queue<'_> {
    /// How many are still to be asked today.
    pub fn left(&self) -> usize {
        self.today.len()
    }

    /// Roughly how long the session takes.
    pub fn minutes(&self) -> u32 {
        self.seconds.div_ceil(60)
    }

    pub fn minutes_left(&self) -> u32 {
        self.seconds_left.div_ceil(60)
    }
}

/// The cards that share a day: one topic with a pace, or all the others.
#[derive(Default)]
struct Pile<'a> {
    pace: Option<PracticePace>,
    due: Vec<(&'a PracticeItem, CardMemory)>,
    new: Vec<&'a PracticeItem>,
    /// Asked today already, and
    answered: usize,
    /// how many of those for the first time.
    begun: usize,
}

/// What of a pile there is to ask today.
struct Day<'a> {
    /// In the order to ask it.
    cards: Vec<&'a PracticeItem>,
    /// New cards are being held back.
    full: bool,
}

impl<'a> Pile<'a> {
    /// `full` is whether the cards of the topics with no pace fill a week.
    fn day(mut self, full: bool, met: &mut HashSet<&'a str>, today: Date) -> Day<'a> {
        let (room, new_room) = match self.pace {
            Some(pace) => (
                (pace.most_a_day as usize).saturating_sub(self.answered),
                (pace.new_a_day as usize).saturating_sub(self.begun),
            ),
            None => (usize::MAX, if full { 0 } else { NEW_CARDS }),
        };
        // The likeliest to have been forgotten first; the id settles a tie,
        // so that two devices ask the same cards.
        self.due.sort_by(|(a, x), (b, y)| {
            let first = x.chance(today).partial_cmp(&y.chance(today)).unwrap_or(Ordering::Equal);
            first.then_with(|| a.id.cmp(&b.id))
        });
        self.new.sort_by(|a, b| a.created_at.cmp(&b.created_at).then_with(|| a.id.cmp(&b.id)));

        // Two cards of one note give each other away: one of them a day.
        let mut alone = |item: &&'a PracticeItem| {
            item.card().and_then(PracticeCard::note).is_none_or(|note| met.insert(note))
        };
        let mut due: Vec<_> =
            self.due.into_iter().map(|(item, _)| item).filter(&mut alone).collect();
        // The other way round for a day that cannot hold them all.
        let behind = due.len() > room;
        if behind {
            due.reverse();
            due.truncate(room);
        }
        let has_new = !self.new.is_empty();
        let new_room = new_room.min(room - due.len());
        let new: Vec<_> = self.new.into_iter().filter(&mut alone).take(new_room).collect();
        let full = has_new && if self.pace.is_some() { behind } else { full };
        let cards = if self.pace.is_some() { spread([due, new]) } else { [due, new].concat() };
        Day { cards, full }
    }
}

/// One list of several, each spread evenly through it and in its own order.
fn spread<'a>(lists: impl IntoIterator<Item = Vec<&'a PracticeItem>>) -> Vec<&'a PracticeItem> {
    let mut placed: Vec<(f64, &PracticeItem)> = Vec::new();
    for list in lists {
        let of = list.len() as f64;
        placed.extend(list.into_iter().enumerate().map(|(n, item)| ((n as f64 + 0.5) / of, item)));
    }
    // The sort is stable, so that a tie goes to the earlier list.
    placed.sort_by(|(a, _), (b, _)| a.total_cmp(b));
    placed.into_iter().map(|(_, item)| item).collect()
}

/// The next session, from everything there is. `only` keeps it to one topic,
/// which may be a paused one: somebody who opens a paused topic and presses
/// Start means it.
pub fn queue<'a>(
    items: &'a [PracticeItem],
    topics: &[PracticeTopic],
    only: Option<PracticeTopicId>,
    today: Date,
) -> Queue<'a> {
    let known: HashMap<PracticeTopicId, &PracticeTopic> =
        topics.iter().map(|topic| (topic.id, topic)).collect();
    let topic_of = |item: &PracticeItem| item.topic_id.and_then(|id| known.get(&id).copied());
    let mut unpaced = Pile::default();
    let mut paced: HashMap<PracticeTopicId, Pile> = HashMap::new();
    // Every note one of whose cards was asked today already.
    let mut met: HashSet<&str> = HashSet::new();
    // Everything that is due and not only what is asked for here: a topic
    // started by itself begins nothing new on top of a full week either. A
    // topic with a pace has a limit of its own.
    let mut due_in_all = 0;
    for item in items {
        let Some(card) = item.card() else { continue };
        let topic = topic_of(item);
        let going = topic.is_none_or(|topic| !topic.paused);
        let wanted = only.map_or(going, |topic| item.topic_id == Some(topic));
        if !going && !wanted {
            continue;
        }
        let answered = card.answered_on(today);
        if answered && let Some(note) = card.note() {
            met.insert(note);
        }
        let due = card.state == CardState::Learning
            && card.memory.is_some_and(|memory| memory.is_due(today));
        let pace = topic.and_then(|topic| topic.pace);
        due_in_all += usize::from(due && pace.is_none());
        if !wanted {
            continue;
        }
        let pile = match topic.filter(|_| pace.is_some()) {
            Some(topic) => paced.entry(topic.id).or_default(),
            None => &mut unpaced,
        };
        pile.pace = pace;
        pile.answered += usize::from(answered);
        pile.begun += usize::from(card.begun_on(today));
        match card.memory {
            _ if card.state != CardState::Learning => {}
            Some(memory) if due => pile.due.push((item, memory)),
            Some(_) => {}
            None => pile.new.push(item),
        }
    }

    let due = unpaced.due.len() + paced.values().map(|pile| pile.due.len()).sum::<usize>();
    let full = due_in_all >= FULL;
    // In one order on every device.
    let mut paced: Vec<_> = paced.into_iter().collect();
    paced.sort_by_key(|(id, _)| *id);
    let mut days = vec![unpaced.day(full, &mut met, today)];
    days.extend(paced.into_iter().map(|(_, pile)| pile.day(full, &mut met, today)));
    let size = if days[1..].iter().all(|day| day.cards.is_empty()) { CARDS } else { PACED_CARDS };
    let held_back = days.iter().any(|day| day.full);
    // Each gives as much of the session as it has of the day.
    let cards = spread(days.into_iter().map(|day| day.cards));

    let seconds = |cards: &[&PracticeItem]| -> u32 {
        let flips = |item: &PracticeItem| topic_of(item).is_some_and(|topic| topic.flip);
        cards.iter().map(|i| if flips(i) { SECONDS_A_FLIP } else { SECONDS_A_CARD }).sum()
    };
    let next: Vec<&PracticeItem> = cards.iter().take(size).copied().collect();
    let is_new = |item: &&&PracticeItem| item.card().is_some_and(|card| card.memory.is_none());
    // One topic's can wait while another begins its own.
    let full = held_back && !cards.iter().any(|item| is_new(&item));
    Queue {
        due,
        fresh: next.iter().filter(is_new).count(),
        full,
        seconds: seconds(&next),
        seconds_left: seconds(&cards),
        next,
        today: cards,
    }
}

impl PracticeCard {
    /// How much to ask of it now: more the better it is remembered. A miss
    /// lowers its stability, so it steps back down by itself.
    pub fn rung(&self) -> Rung {
        match self.memory {
            Some(memory) if memory.stability > APPLY_PAST_DAYS => Rung::Apply,
            Some(memory) if memory.stability > EXPLAIN_PAST_DAYS => Rung::Explain,
            _ => Rung::Recall,
        }
    }

    /// The question to ask now: the one written for its rung, else the
    /// nearest below it, else the nearest above. A card nobody has prepared
    /// is asked to be put in the person's own words.
    pub fn question(&self) -> PracticeQuestion {
        let rung = self.rung();
        let below = self.questions.iter().filter(|q| q.rung <= rung).max_by_key(|q| q.rung);
        let above = || self.questions.iter().min_by_key(|q| q.rung);
        below.or_else(above).cloned().unwrap_or_else(|| self.unprepared())
    }

    /// The question whose words were on the screen when it was answered. It may
    /// not be the one the card would be asked now: its own can have been
    /// written, and its statement shortened, while somebody was answering the
    /// one that stood in for them.
    pub fn question_shown(&self, ask: &str) -> PracticeQuestion {
        let own = self.questions.iter().find(|question| question.ask.text == ask).cloned();
        own.or_else(|| ask.strip_prefix(STAND_IN).map(|statement| self.stand_in(statement)))
            .unwrap_or_else(|| self.question())
    }

    fn unprepared(&self) -> PracticeQuestion {
        self.stand_in(&self.statement)
    }

    /// What is asked of `statement` until there is a question for it.
    fn stand_in(&self, statement: &str) -> PracticeQuestion {
        let statement = statement.trim();
        let mut answer = statement.to_string();
        let passage = self.passage.trim();
        if !passage.is_empty() && passage != answer {
            answer.push_str("\n\n");
            for line in passage.lines() {
                answer.push_str("> ");
                answer.push_str(line);
                answer.push('\n');
            }
        }
        PracticeQuestion {
            rung: Rung::Explain,
            ask: PracticeContent::text(format!("{STAND_IN}{statement}")),
            answer: PracticeContent::text(answer.trim_end()),
            mistakes: Vec::new(),
        }
    }

    /// Settle an answer: write it down, work out when the card comes back,
    /// and take it out of the queue when it has been missed too often.
    pub fn settle(
        &mut self,
        rung: Rung,
        grade: PracticeGrade,
        said: &str,
        today: Date,
    ) -> Result<()> {
        match self.state {
            CardState::Learning => {}
            CardState::Waiting => {
                return Err(Error::Invalid("that card has not been begun".into()));
            }
            // Answered on two devices, or twice: the first answer stands.
            CardState::Stuck | CardState::Retired => {
                return Err(Error::Invalid("that card is not being asked any more".into()));
            }
        }
        self.memory = Some(fsrs::after(self.memory.as_ref(), grade, today));
        self.misses = if grade == PracticeGrade::Missed { self.misses + 1 } else { 0 };
        let enough = if self.as_is { STUCK_AFTER_AS_IS } else { STUCK_AFTER };
        if self.misses >= enough {
            self.state = CardState::Stuck;
        }
        let mut said =
            said.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("").to_string();
        clip(&mut said, LOG_LINE_BYTES);
        self.log.push(CardReview { on: today, rung, grade, said });
        let over = self.log.len().saturating_sub(MAX_LOG);
        self.log.drain(..over);
        Ok(())
    }

    /// Take the last answer back: the card is what it was before it, as
    /// whoever showed the card says it was.
    pub fn take_back(
        &mut self,
        memory: Option<fsrs::CardMemory>,
        misses: u32,
        state: CardState,
    ) -> Result<()> {
        let sound = |m: &fsrs::CardMemory| m.stability.is_finite() && m.difficulty.is_finite();
        if self.log.is_empty() || memory.as_ref().is_some_and(|m| !sound(m)) {
            return Err(Error::Invalid("there is no answer to take back".into()));
        }
        self.log.pop();
        self.memory = memory;
        self.misses = misses;
        self.state = state;
        Ok(())
    }
}

/// What somebody typed or said, trimmed, or an error when there is nothing in
/// it or far too much.
pub fn said(text: &str) -> Result<String> {
    let text = text.trim();
    if text.is_empty() {
        return Err(Error::Invalid("there is nothing in that answer".into()));
    }
    super::fits("an answer", text, MAX_SAID_BYTES)?;
    Ok(text.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::practice::{CardBatch, PracticeBody, PracticeOrigin};
    use jiff::civil::date;
    use jiff::{Timestamp, ToSpan};

    const TODAY: Date = date(2026, 12, 22);

    fn at(second: i64) -> Timestamp {
        Timestamp::from_second(1_800_000_000 + second).unwrap()
    }

    fn card(n: i64, memory: Option<(f64, i64)>) -> PracticeItem {
        let mut card = PracticeCard::new(format!("card {n}"));
        card.memory = memory.map(|(stability, days_ago)| {
            let last = TODAY.checked_sub(days_ago.days()).unwrap();
            let due = last.checked_add((stability.round() as i64).days()).unwrap();
            CardMemory { stability, difficulty: 5.0, due, last }
        });
        // Its answers were given somewhere else.
        card.batch = memory.map(|_| CardBatch { asked: 1, ..CardBatch::default() });
        PracticeItem::new(None, PracticeOrigin::Written, PracticeBody::Card(card), at(n))
    }

    fn asked(rung: Rung) -> PracticeQuestion {
        PracticeQuestion {
            rung,
            ask: PracticeContent::text(format!("{rung:?}?")),
            answer: PracticeContent::text("yes"),
            mistakes: Vec::new(),
        }
    }

    fn titles(queue: &Queue) -> Vec<String> {
        queue.next.iter().map(|i| i.title()).collect()
    }

    #[test]
    fn the_likeliest_forgotten_come_first_and_new_ones_fill_what_is_left() {
        let items = [
            card(1, None),
            card(2, None),
            card(3, None),
            card(4, Some((10.0, 11))),
            card(5, Some((2.0, 30))),
            card(6, Some((10.0, 3))),
        ];
        let queue = queue(&items, &[], None, TODAY);
        assert_eq!(titles(&queue), ["card 5", "card 4", "card 1", "card 2"]);
        assert_eq!((queue.due, queue.fresh, queue.full), (2, 2, false));
        assert_eq!(queue.minutes(), 3);
    }

    #[test]
    fn a_session_is_five_and_what_is_due_goes_before_what_is_new() {
        let mut items: Vec<_> = (0..9).map(|n| card(n, Some((3.0, 5 + n)))).collect();
        items.push(card(100, None));
        let queue = queue(&items, &[], None, TODAY);
        assert_eq!(queue.next.len(), CARDS);
        assert_eq!((queue.due, queue.fresh), (9, 0));
    }

    /// Only somebody who is behind is full, and there new cards wait even
    /// where the session would have had room for them.
    #[test]
    fn nothing_new_begins_while_a_week_of_sessions_is_due() {
        let due = |n: usize| -> Vec<_> {
            let due = (0..n as i64).map(|n| card(n, Some((1.0, 4))));
            due.chain([card(1000, None)]).collect()
        };
        assert!(!queue(&due(FULL - 1), &[], None, TODAY).full);
        assert!(queue(&due(FULL), &[], None, TODAY).full);
        assert!(!queue(&due(FULL)[..FULL], &[], None, TODAY).full, "there is nothing new to hold");
    }

    #[test]
    fn a_topic_started_by_itself_begins_nothing_new_on_top_of_a_full_week() {
        let topics = [PracticeTopic::new("Poker", at(0))];
        let topic = Some(topics[0].id);
        let mut items: Vec<_> = (0..FULL as i64).map(|n| card(n, Some((1.0, 4)))).collect();
        items.push(card(100, None));
        items[FULL].topic_id = topic;
        let asked_for = |items: &[PracticeItem]| {
            let queue = queue(items, &topics, topic, TODAY);
            (queue.next.len(), queue.due, queue.full)
        };
        assert_eq!(asked_for(&items), (0, 0, true));
        assert_eq!(asked_for(&items[1..]), (1, 0, false));
    }

    /// `count` cards of `topic`, numbered from `from`.
    fn cards(
        topic: &PracticeTopic,
        from: i64,
        count: i64,
        memory: Option<(f64, i64)>,
    ) -> Vec<PracticeItem> {
        let of = |n| {
            let mut item = card(n, memory);
            item.topic_id = Some(topic.id);
            item
        };
        (from..from + count).map(of).collect()
    }

    fn paced(name: &str, new_a_day: u32, most_a_day: u32) -> PracticeTopic {
        let mut topic = PracticeTopic::new(name, at(0));
        topic.pace = Some(PracticePace { new_a_day, most_a_day });
        topic
    }

    fn answer(item: &mut PracticeItem, grade: PracticeGrade) {
        item.card_mut().unwrap().settle(Rung::Recall, grade, "", TODAY).unwrap();
    }

    #[test]
    fn an_answer_taken_back_leaves_the_card_as_it_was() {
        let mut item = card(1, Some((3.0, 5)));
        let before = item.card().unwrap().clone();
        answer(&mut item, PracticeGrade::Missed);
        let after = item.card_mut().unwrap();
        assert_ne!((&after.memory, after.misses), (&before.memory, before.misses));
        after.take_back(before.memory.clone(), before.misses, before.state).unwrap();
        assert_eq!(*after, before);
        let again = after.take_back(before.memory.clone(), before.misses, before.state);
        assert!(again.is_err(), "there is only the one");

        answer(&mut item, PracticeGrade::GotIt);
        let odd = CardMemory { stability: f64::NAN, ..before.memory.unwrap() };
        assert!(item.card_mut().unwrap().take_back(Some(odd), 0, before.state).is_err());
    }

    #[test]
    fn a_paced_topic_goes_through_its_day_twenty_at_a_time() {
        let mut deck = paced("Spanish", 10, 40);
        deck.flip = true;
        let topics = [deck.clone()];
        let mut items = cards(&deck, 0, 15, Some((3.0, 5)));
        items.extend(cards(&deck, 100, 500, None));
        let mut sessions = Vec::new();
        loop {
            let queue = queue(&items, &topics, None, TODAY);
            sessions.push((queue.next.len(), queue.fresh, queue.left(), queue.minutes()));
            let asked: Vec<_> = queue.next.iter().map(|i| i.id).collect();
            if asked.is_empty() {
                break;
            }
            for item in items.iter_mut().filter(|i| asked.contains(&i.id)) {
                answer(item, PracticeGrade::GotIt);
            }
        }
        assert_eq!(sessions, [(20, 8, 25, 4), (5, 2, 5, 1), (0, 0, 0, 0)]);
        let tomorrow = queue(&items, &topics, None, TODAY.tomorrow().unwrap());
        assert_eq!((tomorrow.left(), tomorrow.full), (10, false), "ten more new ones");
    }

    #[test]
    fn a_paced_topic_that_is_behind_catches_up_before_it_begins_anything() {
        let deck = paced("Spanish", 10, 30);
        let topics = [deck.clone()];
        let mut items = cards(&deck, 0, 40, Some((3.0, 5)));
        items.extend(cards(&deck, 50, 5, Some((3.0, 90))));
        items.extend(cards(&deck, 100, 50, None));
        let behind = queue(&items, &topics, None, TODAY);
        assert_eq!((behind.due, behind.left(), behind.fresh, behind.full), (45, 30, 0, true));
        let nearly_gone = |i: &&PracticeItem| i.card().unwrap().memory.unwrap().chance(TODAY) < 0.7;
        assert!(!behind.next.iter().any(nearly_gone), "what is likeliest still there goes first");
        // Twenty-eight due leaves room for two.
        let caught_up = queue(&items[17..], &topics, None, TODAY);
        assert_eq!((caught_up.due, caught_up.left(), caught_up.full), (28, 30, false));
        assert!(caught_up.next.iter().any(nearly_gone));
    }

    #[test]
    fn topics_do_not_hold_each_other_back() {
        let deck = paced("Spanish", 10, 30);
        let other = paced("Bones", 3, 30);
        let plain = PracticeTopic::new("Poker", at(0));
        let topics = [deck.clone(), other.clone(), plain.clone()];
        let mut items = cards(&deck, 0, 100, Some((3.0, 5)));
        items.extend(cards(&deck, 200, 10, None));
        items.extend(cards(&other, 300, 10, None));
        items.extend(cards(&plain, 400, 10, None));
        let all = queue(&items, &topics, None, TODAY);
        assert_eq!((all.next.len(), all.left()), (PACED_CARDS, 30 + 3 + 2));
        let of = |topic: &PracticeTopic| {
            all.next.iter().filter(|i| i.topic_id == Some(topic.id)).count()
        };
        assert_eq!((of(&deck), of(&other), of(&plain)), (17, 2, 1), "as each has of the day");
        // A week of cards with no pace holds back only their like.
        items.extend(cards(&plain, 500, FULL as i64, Some((1.0, 4))));
        let only = |topic: &PracticeTopic| {
            let queue = queue(&items, &topics, Some(topic.id), TODAY);
            (queue.fresh, queue.full)
        };
        assert_eq!((only(&deck), only(&other), only(&plain)), ((0, true), (3, false), (0, true)));
        assert!(!queue(&items, &topics, None, TODAY).full, "one of them begins its own");
    }

    #[test]
    fn cards_of_one_note_do_not_make_a_day_look_too_full() {
        let deck = paced("Spanish", 10, 30);
        let topics = [deck.clone()];
        let mut items = cards(&deck, 0, 40, Some((3.0, 5)));
        for (n, item) in items.iter_mut().enumerate() {
            let note = format!("note {}", n / 2);
            item.card_mut().unwrap().batch =
                Some(CardBatch { note, asked: 1, ..CardBatch::default() });
        }
        items.extend(cards(&deck, 100, 50, None));
        let queue = queue(&items, &topics, None, TODAY);
        assert_eq!((queue.due, queue.left(), queue.full), (40, 30, false), "twenty, and ten new");
    }

    #[test]
    fn two_cards_of_one_note_are_not_asked_on_one_day() {
        let deck = paced("Spanish", 10, 30);
        let topics = [deck.clone()];
        let mut items = cards(&deck, 0, 2, Some((3.0, 5)));
        items.extend(cards(&deck, 10, 4, None));
        for (n, item) in items.iter_mut().enumerate() {
            let note = ["hola", "hola", "hola", "adios", "adios", "gato"][n].to_string();
            item.card_mut().unwrap().batch =
                Some(CardBatch { note, asked: u32::from(n < 2), ..CardBatch::default() });
        }
        let first = queue(&items, &topics, None, TODAY);
        assert_eq!((first.due, first.left(), first.fresh), (2, 3, 2));
        let asked: Vec<_> = first.next.iter().map(|i| i.id).collect();
        for item in items.iter_mut().filter(|i| asked.contains(&i.id)) {
            answer(item, PracticeGrade::GotIt);
        }
        assert_eq!(queue(&items, &topics, None, TODAY).left(), 0, "nor in a later session");
        assert_eq!(queue(&items, &topics, None, TODAY.tomorrow().unwrap()).left(), 2);
    }

    #[test]
    fn what_was_asked_elsewhere_is_not_new_here() {
        let deck = paced("Spanish", 1, 30);
        let topics = [deck.clone()];
        let mut items = cards(&deck, 0, 1, Some((3.0, 5)));
        items.extend(cards(&deck, 10, 3, None));
        items[0].card_mut().unwrap().batch = Some(CardBatch { asked: 7, ..CardBatch::default() });
        answer(&mut items[0], PracticeGrade::GotIt);
        assert_eq!(queue(&items, &topics, None, TODAY).fresh, 1, "the day’s new one is not used");
        answer(&mut items[1], PracticeGrade::Missed);
        assert_eq!(queue(&items, &topics, None, TODAY).fresh, 0);
    }

    #[test]
    fn an_answer_is_to_the_question_that_was_shown() {
        let mut card = PracticeCard::new("Futures are lazy, and so on.");
        let stood_in = card.question();
        card.questions = vec![asked(Rung::Recall), asked(Rung::Explain)];
        assert_eq!(card.question_shown(&stood_in.ask.text), stood_in);
        card.passage = std::mem::replace(&mut card.statement, "Futures are lazy.".into());
        let shown = card.question_shown(&stood_in.ask.text);
        assert_eq!((shown.ask, shown.answer), (stood_in.ask, stood_in.answer), "since shortened");
        assert_eq!(card.question_shown("Explain?"), card.questions[1]);
        assert_eq!(card.question_shown(""), card.question());
        assert_eq!(card.question_shown("Since rewritten?"), card.question());
    }

    #[test]
    fn waiting_stuck_retired_and_paused_cards_are_not_asked() {
        let mut topic = PracticeTopic::new("Poker", at(0));
        topic.paused = true;
        let mut items: Vec<_> = (0..4).map(|n| card(n, None)).collect();
        items[0].card_mut().unwrap().state = CardState::Waiting;
        items[1].card_mut().unwrap().state = CardState::Stuck;
        items[2].card_mut().unwrap().state = CardState::Retired;
        items[3].topic_id = Some(topic.id);
        let topics = [topic.clone()];
        assert!(queue(&items, &topics, None, TODAY).next.is_empty());
        let asked_for = queue(&items, &topics, Some(topic.id), TODAY);
        assert_eq!(titles(&asked_for), ["card 3"], "opening a paused topic and starting means it");
    }

    #[test]
    fn a_card_is_asked_more_the_better_it_is_remembered() {
        let mut card = PracticeCard::new("x");
        card.questions = Rung::ALL.map(asked).to_vec();
        let rung_at = |card: &mut PracticeCard, stability: f64| {
            card.memory = Some(CardMemory { stability, difficulty: 5.0, due: TODAY, last: TODAY });
            card.question().rung
        };
        assert_eq!(card.question().rung, Rung::Recall);
        assert_eq!(rung_at(&mut card, 7.0), Rung::Recall);
        assert_eq!(rung_at(&mut card, 8.0), Rung::Explain);
        assert_eq!(rung_at(&mut card, 61.0), Rung::Apply);
        // Without the one for its rung, the nearest below, then above.
        card.questions.remove(2);
        assert_eq!(card.question().rung, Rung::Explain);
        card.questions = vec![asked(Rung::Apply)];
        assert_eq!(rung_at(&mut card, 1.0), Rung::Apply);
    }

    #[test]
    fn a_card_nobody_has_prepared_can_still_be_asked() {
        let mut card = PracticeCard::new("A dropped future runs its destructors.");
        card.passage = "One.\nTwo.".into();
        let question = card.question();
        assert!(question.ask.text.contains("In your own words"));
        assert!(question.answer.text.ends_with("> One.\n> Two."), "{}", question.answer.text);
        question.validate().unwrap();
    }

    #[test]
    fn four_misses_in_a_row_take_a_card_out_and_rewriting_starts_it_again() {
        let mut card = PracticeCard::new("x");
        let miss = |card: &mut PracticeCard| {
            card.settle(Rung::Recall, PracticeGrade::Missed, "", TODAY).unwrap();
        };
        (0..3).for_each(|_| miss(&mut card));
        card.settle(Rung::Recall, PracticeGrade::Partly, "nearly\nand more", TODAY).unwrap();
        assert_eq!((card.misses, card.state), (0, CardState::Learning));
        assert_eq!(card.log.last().unwrap().said, "nearly");
        (0..4).for_each(|_| miss(&mut card));
        assert_eq!(card.state, CardState::Stuck);
        assert!(card.settle(Rung::Recall, PracticeGrade::GotIt, "", TODAY).is_err());
        card.restart();
        assert_eq!((card.misses, card.memory, card.log.len()), (0, None, 0));
        assert_eq!(card.state, CardState::Learning);

        // One asked as it is gets twice as long: rewriting it is less likely.
        card.as_is = true;
        (0..7).for_each(|_| miss(&mut card));
        assert_eq!(card.state, CardState::Learning);
        miss(&mut card);
        assert_eq!(card.state, CardState::Stuck);
    }

    #[test]
    fn a_card_keeps_only_its_latest_answers() {
        let mut card = PracticeCard::new("x");
        for n in 0..(MAX_LOG + 5) {
            card.settle(Rung::Recall, PracticeGrade::GotIt, &n.to_string(), TODAY).unwrap();
        }
        assert_eq!(card.log.len(), MAX_LOG);
        assert_eq!(card.log[0].said, "5");
    }
}
