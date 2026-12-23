//! What Practice's page, a topic's page and the Overview card are drawn from:
//! short rows and counts, worked out here so that every one of them, and the
//! assistant, agrees on what there is to do.

use super::{
    CardState, CaseMode, PracticeBody, PracticeItem, PracticeKind, PracticePhase, PracticeTopic,
    PracticeWork, session,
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
            PracticeBody::Card(_) | PracticeBody::Import(_) => 0,
        };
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
}

impl From<&session::Queue<'_>> for SessionPlan {
    fn from(queue: &session::Queue<'_>) -> Self {
        Self {
            cards: queue.next.len() as u32,
            minutes: queue.minutes(),
            due: queue.due as u32,
            full: queue.full,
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
}

impl CardCounts {
    fn count(&mut self, state: CardState) {
        match state {
            CardState::Retired => return,
            CardState::Waiting => self.waiting += 1,
            CardState::Stuck => self.stuck += 1,
            CardState::Learning => {}
        }
        self.cards += 1;
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TopicSummary {
    pub topic: PracticeTopic,
    pub counts: CardCounts,
    /// How many cases and rounds are ready to begin or under way.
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
    /// Cases, rounds and chapters with something left to do or to look at,
    /// the latest touched first.
    pub open: Vec<PracticeRow>,
    /// By name, the paused ones last.
    pub topics: Vec<TopicSummary>,
    /// The cards in no topic.
    pub unsorted: CardCounts,
    /// There is anything at all in no topic, retired cards and finished
    /// cases included: whether there is a page of them to open.
    pub unsorted_any: bool,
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
    let session = SessionPlan::from(&session::queue(items, &topics, None, today));
    let mut open: Vec<&PracticeItem> = items.iter().filter(|i| wants_attention(i)).collect();
    open.sort_by(|a, b| b.updated_at.cmp(&a.updated_at).then_with(|| a.id.cmp(&b.id)));
    let open: Vec<PracticeRow> = open.into_iter().map(PracticeRow::of).collect();

    let counts = |topic: Option<PracticeTopicId>| {
        let mut counts = CardCounts::default();
        items
            .iter()
            .filter(|i| i.topic_id == topic)
            .filter_map(PracticeItem::card)
            .for_each(|card| counts.count(card.state));
        counts
    };
    let unsorted = counts(None);
    let any = |topic: Option<PracticeTopicId>| {
        items.iter().any(|i| i.topic_id == topic && i.kind() != PracticeKind::Import)
    };
    let unsorted_any = any(None);
    let mut topics: Vec<TopicSummary> = topics
        .into_iter()
        .map(|topic| TopicSummary {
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
    PracticeHome { session, open, topics, unsorted, unsorted_any }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::practice::{PracticeCard, PracticeCase, PracticeOrigin};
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
        assert_eq!(home.session, SessionPlan { cards: 1, minutes: 1, due: 0, full: false });
        let names: Vec<&str> = home.topics.iter().map(|t| t.topic.name.as_str()).collect();
        assert_eq!(names, ["decisions", "Aces"], "paused ones last");
        assert_eq!(home.topics[0].counts, CardCounts { cards: 2, waiting: 1, stuck: 0 });
        let open_and_any: Vec<_> = home.topics.iter().map(|t| (t.open, t.any)).collect();
        assert_eq!(open_and_any, [(2, true), (0, false)], "ready ones count, finished ones do not");
        assert_eq!(home.unsorted, CardCounts { cards: 1, waiting: 0, stuck: 1 });
        assert!(home.unsorted_any);
        let open: Vec<_> = home.open.iter().map(|r| r.id).collect();
        assert_eq!(
            open,
            [unseen.id, items[4].id, items[5].id],
            "a result already read is not in the way"
        );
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
