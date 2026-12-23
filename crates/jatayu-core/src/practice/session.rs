//! What a session asks, and what an answer does to a card.
//!
//! Every rule that keeps Practice from becoming a chore is here, as a number:
//! five cards at a time, two new ones at most, no new ones at all while more
//! is due than a week of sessions gets through, and a card missed four times
//! in a row taken out until somebody rewrites it.

use super::fsrs::{self, CardMemory};
use super::{
    CardReview, CardState, MAX_SAID_BYTES, PracticeCard, PracticeContent, PracticeGrade,
    PracticeItem, PracticeQuestion, PracticeTopic, Rung, clip,
};
use crate::error::{Error, Result};
use crate::id::PracticeTopicId;
use jiff::civil::Date;
use std::cmp::Ordering;
use std::collections::HashSet;

/// How many cards one session asks.
pub const CARDS: usize = 5;
/// How many of them may never have been asked before.
pub const NEW_CARDS: usize = 2;
/// This many due -- a week of daily sessions -- and no new card begins.
pub const FULL: usize = CARDS * 7;
/// Misses in a row that take a card out of the queue.
pub const STUCK_AFTER: u32 = 4;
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
}

impl Queue<'_> {
    /// Roughly how long the session takes.
    pub fn minutes(&self) -> u32 {
        (self.next.len() as u32 * SECONDS_A_CARD).div_ceil(60)
    }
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
    let paused: HashSet<PracticeTopicId> =
        topics.iter().filter(|t| t.paused).map(|t| t.id).collect();
    let mut due: Vec<(&PracticeItem, CardMemory)> = Vec::new();
    let mut new: Vec<&PracticeItem> = Vec::new();
    // Everything that is due and not only what is asked for here: a topic
    // started by itself begins nothing new on top of a full week either.
    let mut due_in_all = 0;
    for item in items {
        let Some(card) = item.card() else { continue };
        if card.state != CardState::Learning {
            continue;
        }
        let going = item.topic_id.is_none_or(|topic| !paused.contains(&topic));
        let wanted = only.map_or(going, |topic| item.topic_id == Some(topic));
        if (going || wanted) && card.memory.is_some_and(|memory| memory.is_due(today)) {
            due_in_all += 1;
        }
        if !wanted {
            continue;
        }
        match card.memory {
            Some(memory) if memory.is_due(today) => due.push((item, memory)),
            Some(_) => {}
            None => new.push(item),
        }
    }
    // The likeliest to have been forgotten first; the id settles a tie, so
    // that two devices ask the same cards.
    due.sort_by(|(a, x), (b, y)| {
        x.chance(today)
            .partial_cmp(&y.chance(today))
            .unwrap_or(Ordering::Equal)
            .then_with(|| a.id.cmp(&b.id))
    });
    new.sort_by(|a, b| a.created_at.cmp(&b.created_at).then_with(|| a.id.cmp(&b.id)));

    let full = due_in_all >= FULL;
    let mut next: Vec<&PracticeItem> = due.iter().take(CARDS).map(|(item, _)| *item).collect();
    let room = if full { 0 } else { NEW_CARDS.min(CARDS - next.len()) };
    let fresh = new.len().min(room);
    next.extend(new.into_iter().take(room));
    Queue { next, due: due.len(), fresh, full }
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
        if self.misses >= STUCK_AFTER {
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
    use crate::practice::{PracticeBody, PracticeOrigin};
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
        let due = |n: usize| -> Vec<_> { (0..n as i64).map(|n| card(n, Some((1.0, 4)))).collect() };
        assert!(!queue(&due(FULL - 1), &[], None, TODAY).full);
        assert!(queue(&due(FULL), &[], None, TODAY).full);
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
