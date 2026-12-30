//! What Practice's page, a topic's page and the Overview card are drawn from:
//! short rows and counts, worked out here so that every one of them, and the
//! assistant, agrees on what there is to do.

use super::{
    CardState, CaseMode, PracticeBody, PracticeCard, PracticeItem, PracticeKind, PracticePhase,
    PracticeTopic, PracticeWork, SetStage, session,
};
use crate::id::{PracticeItemId, PracticeTopicId};
use jiff::Timestamp;
use jiff::civil::Date;
use serde::Serialize;

/// One item, as a list shows it.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PracticeRow {
    pub id: PracticeItemId,
    pub topic_id: Option<PracticeTopicId>,
    pub kind: PracticeKind,
    pub title: String,
    /// A card's.
    pub state: Option<CardState>,
    /// When a card is next asked. None when it never has been.
    pub due: Option<Date>,
    /// How far along anything else is.
    pub phase: Option<PracticePhase>,
    pub mode: Option<CaseMode>,
    /// How many things the person has said in a case, or answered in a round.
    pub said: u32,
    /// What a card came in with, by its id: a set, or a deck.
    pub batch: Option<String>,
    /// Where it came from, in words.
    pub from: Option<String>,
    pub tags: Vec<String>,
    /// How far a set has got, with how many of its cards are written and how
    /// many it is to have.
    pub stage: Option<SetStage>,
    pub written: u32,
    pub planned: u32,
    pub work: Option<PracticeWork>,
    pub failure: Option<String>,
    pub unseen: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl PracticeRow {
    pub fn of(item: &PracticeItem) -> Self {
        let card = item.card();
        let said = match &item.body {
            PracticeBody::Case(case) => case.turns.len() / 2,
            PracticeBody::Gaps(gaps) => {
                gaps.parts.iter().flat_map(|p| &p.questions).filter(|q| q.grade.is_some()).count()
            }
            PracticeBody::Card(_) | PracticeBody::Import(_) | PracticeBody::Set(_) => 0,
        };
        let set = item.set();
        Self {
            id: item.id,
            topic_id: item.topic_id,
            kind: item.kind(),
            title: item.title(),
            state: card.map(|c| c.state),
            due: card.and_then(|c| c.memory).map(|m| m.due),
            phase: item.phase(),
            mode: item.case().map(|c| c.mode),
            said: said as u32,
            batch: card.and_then(|c| c.batch.as_ref()).map(|b| b.id.clone()),
            from: card.and_then(|c| c.source.as_ref()).map(|s| s.label.clone()),
            tags: card.map(|c| c.tags.clone()).unwrap_or_default(),
            stage: set.map(|s| s.stage),
            written: set.map_or(0, |s| s.written() as u32),
            planned: set.map_or(0, |s| s.planned() as u32),
            work: item.work,
            failure: item.failure.clone(),
            unseen: item.unseen,
            created_at: item.created_at,
            updated_at: item.updated_at,
        }
    }
}

/// The next session, as a button describes it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionPlan {
    pub cards: u32,
    pub minutes: u32,
    /// Everything due today, whether or not it fits in one session.
    pub due: u32,
    /// So much is due that no new card is begun.
    pub full: bool,
    /// How many are still to be asked today, this session's among them, and
    /// roughly how long that takes.
    pub left: u32,
    pub minutes_left: u32,
}

impl From<&session::Queue<'_>> for SessionPlan {
    fn from(queue: &session::Queue<'_>) -> Self {
        Self {
            cards: queue.next.len() as u32,
            minutes: queue.minutes(),
            due: queue.due as u32,
            full: queue.full,
            left: queue.left() as u32,
            minutes_left: queue.minutes_left(),
        }
    }
}

/// How many cards there are of each sort, in a topic or out of one.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CardCounts {
    /// All but the retired.
    pub cards: u32,
    pub waiting: u32,
    pub stuck: u32,
    /// Of all of them, how many have never been asked,
    pub unasked: u32,
    /// how many would still be remembered after [`KNOWN_DAYS`]. The rest are
    /// being learned.
    pub known: u32,
}

/// A card that lasts this many days is one somebody knows, for the bar.
pub const KNOWN_DAYS: f64 = 21.0;

impl CardCounts {
    fn count(&mut self, card: &PracticeCard) {
        match card.state {
            CardState::Retired => return,
            CardState::Waiting => self.waiting += 1,
            CardState::Stuck => self.stuck += 1,
            CardState::Learning => {}
        }
        self.cards += 1;
        match card.memory {
            None => self.unasked += 1,
            Some(memory) if memory.stability >= KNOWN_DAYS => self.known += 1,
            Some(_) => {}
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TopicSummary {
    pub topic: PracticeTopic,
    pub counts: CardCounts,
    /// What there is of it today, started by itself.
    pub today: SessionPlan,
    /// How many cases, rounds and sets are ready to begin or under way.
    pub open: u32,
    /// There is anything in it at all, retired cards and finished cases
    /// included.
    pub any: bool,
}

/// Practice's one page.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PracticeHome {
    pub session: SessionPlan,
    /// How many cards come due on each of the next [`AHEAD_DAYS`] days, today
    /// first and with everything overdue in it. New cards are not in it.
    pub ahead: Vec<u32>,
    /// Cases, rounds, sets and chapters with something left to do or to look
    /// at, the latest touched first.
    pub open: Vec<PracticeRow>,
    /// By name, the paused ones last.
    pub topics: Vec<TopicSummary>,
    /// The cards in no topic.
    pub unsorted: CardCounts,
    /// There is anything at all in no topic, retired cards and finished
    /// cases included: whether there is a page of them to open.
    pub unsorted_any: bool,
}

/// How far ahead the page looks.
pub const AHEAD_DAYS: usize = 14;

/// The cards that come due day by day, but for those of a paused topic.
fn ahead(topics: &[PracticeTopic], items: &[PracticeItem], today: Date) -> Vec<u32> {
    let mut days = vec![0; AHEAD_DAYS];
    for item in items {
        let paused = topics.iter().any(|t| t.paused && item.topic_id == Some(t.id));
        let learning = item.card().filter(|card| card.state == CardState::Learning && !paused);
        let Some(memory) = learning.and_then(|card| card.memory) else { continue };
        let day = today.until(memory.due).map_or(0, |span| span.get_days().max(0) as usize);
        if let Some(count) = days.get_mut(day) {
            *count += 1;
        }
    }
    days
}

/// Is there something left to do or to look at?
fn wants_attention(item: &PracticeItem) -> bool {
    match item.phase() {
        None => false,
        Some(PracticePhase::Done) => item.unseen,
        Some(_) => true,
    }
}

pub fn home(topics: Vec<PracticeTopic>, items: &[PracticeItem], today: Date) -> PracticeHome {
    let plan = |only| SessionPlan::from(&session::queue(items, &topics, only, today));
    let session = plan(None);
    let ahead = ahead(&topics, items, today);
    let plans: Vec<SessionPlan> = topics.iter().map(|topic| plan(Some(topic.id))).collect();
    let mut open: Vec<&PracticeItem> = items.iter().filter(|i| wants_attention(i)).collect();
    open.sort_by(|a, b| b.updated_at.cmp(&a.updated_at).then_with(|| a.id.cmp(&b.id)));
    let open: Vec<PracticeRow> = open.into_iter().map(PracticeRow::of).collect();

    let counts = |topic: Option<PracticeTopicId>| {
        let mut counts = CardCounts::default();
        items
            .iter()
            .filter(|i| i.topic_id == topic)
            .filter_map(PracticeItem::card)
            .for_each(|card| counts.count(card));
        counts
    };
    let unsorted = counts(None);
    let any = |topic: Option<PracticeTopicId>| {
        items.iter().any(|i| i.topic_id == topic && i.kind() != PracticeKind::Import)
    };
    let unsorted_any = any(None);
    let mut topics: Vec<TopicSummary> = topics
        .into_iter()
        .zip(plans)
        .map(|(topic, today)| TopicSummary {
            today,
            counts: counts(Some(topic.id)),
            open: open
                .iter()
                .filter(|r| r.topic_id == Some(topic.id))
                .filter(|r| matches!(r.phase, Some(PracticePhase::Ready | PracticePhase::Open)))
                .count() as u32,
            any: any(Some(topic.id)),
            topic,
        })
        .collect();
    topics.sort_by(|a, b| {
        (a.topic.paused, a.topic.name.to_lowercase(), a.topic.id).cmp(&(
            b.topic.paused,
            b.topic.name.to_lowercase(),
            b.topic.id,
        ))
    });
    PracticeHome { session, ahead, open, topics, unsorted, unsorted_any }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::practice::{CardMemory, PracticeCase, PracticeOrigin};
    use jiff::civil::date;

    const TODAY: Date = date(2026, 12, 22);

    fn at(second: i64) -> Timestamp {
        Timestamp::from_second(1_800_000_000 + second).unwrap()
    }

    #[test]
    fn the_page_counts_cards_and_lists_what_is_left_to_do() {
        let decisions = PracticeTopic::new("decisions", at(0));
        let mut poker = PracticeTopic::new("Aces", at(0));
        poker.paused = true;
        let item = |topic: Option<PracticeTopicId>, body, n| {
            PracticeItem::new(topic, PracticeOrigin::Prepared, body, at(n))
        };
        let card = |state| {
            let mut card = PracticeCard::new("x");
            card.state = state;
            PracticeBody::Card(card)
        };
        let case = |phase| {
            let mut case = PracticeCase::new(CaseMode::Decide, "the offer");
            case.phase = phase;
            PracticeBody::Case(case)
        };
        let mut seen = item(Some(decisions.id), case(PracticePhase::Done), 3);
        let mut unseen = seen.clone();
        unseen.id = PracticeItemId::new();
        unseen.unseen = true;
        seen.updated_at = at(99);
        let items = [
            item(Some(decisions.id), card(CardState::Learning), 1),
            item(Some(decisions.id), card(CardState::Waiting), 1),
            item(Some(decisions.id), card(CardState::Retired), 1),
            item(None, card(CardState::Stuck), 1),
            item(Some(decisions.id), case(PracticePhase::Open), 2),
            item(Some(decisions.id), case(PracticePhase::Ready), 1),
            seen,
            unseen.clone(),
        ];
        let home = home(vec![poker.clone(), decisions.clone()], &items, TODAY);
        assert_eq!(
            home.session,
            SessionPlan {
                cards: 1,
                minutes: 1,
                left: 1,
                minutes_left: 1,
                ..SessionPlan::default()
            },
        );
        let names: Vec<&str> = home.topics.iter().map(|t| t.topic.name.as_str()).collect();
        assert_eq!(names, ["decisions", "Aces"], "paused ones last");
        assert_eq!(
            home.topics[0].counts,
            CardCounts { cards: 2, waiting: 1, unasked: 2, ..CardCounts::default() }
        );
        let open_and_any: Vec<_> = home.topics.iter().map(|t| (t.open, t.any)).collect();
        assert_eq!(open_and_any, [(2, true), (0, false)], "ready ones count, finished ones do not");
        assert_eq!(
            home.unsorted,
            CardCounts { cards: 1, stuck: 1, unasked: 1, ..CardCounts::default() }
        );
        assert!(home.unsorted_any);
        let open: Vec<_> = home.open.iter().map(|r| r.id).collect();
        assert_eq!(
            open,
            [unseen.id, items[4].id, items[5].id],
            "a result already read is not in the way"
        );
    }

    #[test]
    fn the_bar_and_the_days_ahead_are_read_off_the_cards() {
        let mut paused = PracticeTopic::new("Bones", at(0));
        paused.paused = true;
        let known = |topic: Option<PracticeTopicId>, stability: f64, due: Date| {
            let mut card = PracticeCard::new("x");
            card.memory = Some(CardMemory { stability, difficulty: 5.0, due, last: TODAY });
            PracticeItem::new(topic, PracticeOrigin::Kept, PracticeBody::Card(card), at(1))
        };
        let items = [
            known(None, 3.0, date(2026, 12, 1)),
            known(None, 21.0, TODAY),
            known(None, 9.0, date(2027, 1, 4)),
            known(None, 90.0, date(2027, 1, 5)),
            known(Some(paused.id), 3.0, TODAY),
        ];
        let home = home(vec![paused], &items, TODAY);
        assert_eq!(home.unsorted, CardCounts { cards: 4, known: 2, ..CardCounts::default() });
        assert_eq!(home.topics[0].today.due, 1, "what there is if it is started by itself");
        assert_eq!((home.ahead[0], home.ahead[13], home.ahead.iter().sum()), (2, 1, 3));
    }

    #[test]
    fn what_is_put_away_in_no_topic_can_still_be_got_to() {
        let mut card = PracticeCard::new("x");
        card.state = CardState::Retired;
        let item = PracticeItem::new(None, PracticeOrigin::Kept, PracticeBody::Card(card), at(1));
        let away = home(Vec::new(), &[item], TODAY);
        assert_eq!(away.unsorted, CardCounts::default());
        assert!(away.unsorted_any);
        assert!(!home(Vec::new(), &[], TODAY).unsorted_any);
    }
}
