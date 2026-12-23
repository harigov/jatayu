//! Writing a card's questions, a case, or a round of questions.
//!
//! What comes back is a draft: it is held to the rules of a record
//! ([`jatayu_core::practice::draft`]) inside the write, so one that does not
//! pass leaves the item as it was and counts as a try that failed.

use std::collections::HashSet;

use jatayu_core::Vault;
use jatayu_core::practice::draft::{CardDraft, CaseDraft, PartDraft, gap_parts};
use jatayu_core::practice::{
    MarkShown, PracticeCard, PracticeCase, PracticeGaps, PracticeItem, PracticeKind,
    PracticeMediaKind, PracticePhase, PracticeWork,
};
use jatayu_core::store::practice::PracticeQuery;
use serde::Deserialize;

use super::task::{Desk, Trouble};
use super::{Subject, prompts};
use crate::error::CommandResult;

/// How many earlier cases a new one is told of, so as to be unlike them.
const EARLIER: usize = 12;
/// How many marked cases are looked at for skills that were never called for.
const LOOKED_BACK: usize = 3;

/// Write the questions of a card.
pub(super) async fn card(
    desk: &Desk<'_>,
    subject: &Subject,
    card: &PracticeCard,
) -> Result<(), Trouble> {
    let draft: CardDraft = desk.ask(prompts::card(subject, card)).await?;
    let asked = card.statement.clone();
    desk.write(subject.item.id, PracticeWork::Prepare, move |item| {
        let card = item.card_mut()?;
        // Rewritten while the model was writing: what it wrote is about
        // something else, so the work stays and is done again.
        if card.statement != asked {
            return Ok(());
        }
        draft.prepare(card)?;
        let drawn = card
            .questions
            .iter()
            .flat_map(|q| &q.answer.media)
            .any(|media| media.kind == PracticeMediaKind::Page);
        if drawn {
            card.wanted = None;
        }
        item.work = card.wanted.is_some().then_some(PracticeWork::Draw);
        Ok(())
    })
    .await
    .map(drop)
}

/// Write a case.
pub(super) async fn case(
    desk: &Desk<'_>,
    subject: &Subject,
    case: &PracticeCase,
) -> Result<(), Trouble> {
    let (id, topic) = (subject.item.id, subject.item.topic_id);
    let skills = subject.skills().to_vec();
    let others = desk.read(move |vault| cases(vault, topic)).await?;
    let others: Vec<PracticeItem> = others.into_iter().filter(|item| item.id != id).collect();
    let prompt = prompts::case(subject, case, &earlier(&others), &untested(&others, &skills));
    let draft: CaseDraft = desk.ask(prompt).await?;
    let written = desk
        .write(id, PracticeWork::Prepare, move |item| {
            let case = item.case_mut()?;
            if case.phase != PracticePhase::Preparing {
                item.work = None;
                return Ok(None);
            }
            draft.prepare(case, &skills)?;
            item.work = case.wanted.is_some().then_some(PracticeWork::Draw);
            item.unseen = true;
            Ok(Some(item.title()))
        })
        .await?;
    if let Some(title) = written.flatten() {
        desk.tell(id, format!("Your case is ready: {title}"));
    }
    Ok(())
}

#[derive(Deserialize)]
struct Round {
    parts: Vec<PartDraft>,
}

/// Write a round of questions.
pub(super) async fn round(
    desk: &Desk<'_>,
    subject: &Subject,
    gaps: &PracticeGaps,
) -> Result<(), Trouble> {
    let id = subject.item.id;
    let round: Round = desk.ask(prompts::gaps(subject, &gaps.about)).await?;
    let parts = gap_parts(round.parts)?;
    let written = desk
        .write(id, PracticeWork::Prepare, move |item| {
            let gaps = item.gaps_mut()?;
            if gaps.phase != PracticePhase::Preparing {
                item.work = None;
                return Ok(None);
            }
            gaps.parts = parts;
            gaps.phase = PracticePhase::Ready;
            item.work = None;
            item.unseen = true;
            Ok(Some(item.title()))
        })
        .await?;
    if let Some(title) = written.flatten() {
        desk.tell(id, format!("Your questions are ready: {title}"));
    }
    Ok(())
}

/// A topic's cases, newest first. With no topic, those in none.
pub(super) fn cases(
    vault: &Vault,
    topic: Option<jatayu_core::PracticeTopicId>,
) -> CommandResult<Vec<PracticeItem>> {
    let mut cases = vault.practice_items(&PracticeQuery {
        topic_id: topic,
        unsorted: topic.is_none(),
        kinds: vec![PracticeKind::Case],
        ..PracticeQuery::default()
    })?;
    cases.reverse();
    Ok(cases)
}

/// What each of `cases` was called and who the person was in it, for those
/// that have been written. `cases` are newest first.
fn earlier(cases: &[PracticeItem]) -> Vec<String> {
    let mut seen = HashSet::new();
    cases
        .iter()
        .filter_map(PracticeItem::case)
        .filter(|case| !case.title.trim().is_empty() && seen.insert(case.title.trim()))
        .map(|case| match (case.title.trim(), case.role.trim()) {
            (title, "") => title.to_string(),
            (title, role) => format!("{title}: {role}"),
        })
        .take(EARLIER)
        .collect()
}

/// The skills that the last few marked cases judged and never once tested.
/// A mark the person struck says nothing, and neither does a case they were to
/// mark themselves and left alone.
fn untested(cases: &[PracticeItem], skills: &[String]) -> Vec<String> {
    let mut marked: Vec<_> = cases
        .iter()
        .filter_map(|item| item.case()?.result.as_ref())
        .filter(|result| {
            !result.by_self || result.marks.iter().any(|m| m.shown != MarkShown::NotTested)
        })
        .collect();
    marked.sort_by_key(|result| std::cmp::Reverse(result.at));
    marked.truncate(LOOKED_BACK);
    skills
        .iter()
        .filter(|skill| {
            let mut shown = marked
                .iter()
                .flat_map(|result| &result.marks)
                .filter(|mark| !mark.struck && mark.on == **skill)
                .map(|mark| mark.shown)
                .peekable();
            shown.peek().is_some() && shown.all(|shown| shown == MarkShown::NotTested)
        })
        .cloned()
        .collect()
}

#[cfg(test)]
mod tests {
    use jatayu_core::practice::{
        CaseMark, CaseMode, CaseResult, PracticeBody, PracticeGaps, PracticeTopic,
    };
    use jiff::Timestamp;
    use serde_json::json;

    use super::*;
    use crate::practice::task::Tries;
    use crate::practice::task::tests::{Bench, Scripted, a_card, item};

    #[tokio::test]
    async fn a_card_gets_its_questions_and_then_wants_its_page() {
        let bench = Bench::new();
        let card = bench.add(a_card(), Some(PracticeWork::Prepare));
        let asker = Scripted::new([
            json!("not an answer"),
            json!({
                "questions": [{ "rung": "explain", "ask": "Why?", "answer": "Because." }],
                "picture": "The states of a future.",
            }),
        ]);
        let desk = bench.desk(&asker);
        let subject = Subject::read(&bench.vault, card.id).unwrap();
        super::card(&desk, &subject, subject.item.card().unwrap()).await.unwrap();
        assert_eq!(asker.asked().len(), 2, "a bad answer is asked for again");
        let after = bench.item(card.id);
        assert_eq!(after.card().unwrap().questions.len(), 1);
        assert_eq!(after.work, Some(PracticeWork::Draw));
    }

    #[tokio::test]
    async fn a_case_and_a_round_are_made_ready_and_are_news() {
        let bench = Bench::new();
        let case = PracticeBody::Case(PracticeCase::new(CaseMode::Decide, "pricing"));
        let case = bench.add(item(case), Some(PracticeWork::Prepare));
        let round = PracticeBody::Gaps(PracticeGaps::new("Futures"));
        let round = bench.add(item(round), Some(PracticeWork::Prepare));
        let asker = Scripted::new([
            json!({
                "title": "The price",
                "brief": "Raise it?",
                "guide": "Ask who pays.",
                "judgedOn": ["Asks before deciding"],
            }),
            json!({ "parts": [{ "name": "Wakers", "questions": [
                { "ask": "Why?", "answer": "Because.", "statement": "A waker wakes." },
            ] }] }),
        ]);
        bench.pass(&asker, &mut Tries::default()).await;

        let case = bench.item(case.id);
        assert_eq!(case.phase(), Some(PracticePhase::Ready));
        assert_eq!((case.work, case.unseen), (None, true));
        let round = bench.item(round.id);
        assert_eq!(round.gaps().unwrap().parts.len(), 1);
        assert_eq!((round.phase(), round.unseen), (Some(PracticePhase::Ready), true));
    }

    #[test]
    fn a_new_case_is_told_what_was_never_tested() {
        let topic = PracticeTopic::new("Decisions", Timestamp::now());
        let marked = |on: &[(&str, MarkShown)], struck: bool| {
            let mut case = PracticeCase::new(CaseMode::Decide, "");
            case.title = "Old".into();
            case.role = "You are the CTO.".into();
            case.result = Some(CaseResult {
                summary: String::new(),
                marks: on
                    .iter()
                    .map(|(on, shown)| CaseMark {
                        on: on.to_string(),
                        shown: *shown,
                        quote: String::new(),
                        stronger: String::new(),
                        struck,
                    })
                    .collect(),
                counter: String::new(),
                lines: Vec::new(),
                by_self: false,
                after: Vec::new(),
                at: Timestamp::now(),
            });
            let mut item = item(PracticeBody::Case(case));
            item.topic_id = Some(topic.id);
            item
        };
        let skills = ["a".to_string(), "b".to_string(), "c".to_string()];
        let cases = [
            marked(&[("a", MarkShown::NotTested), ("b", MarkShown::Shown)], false),
            marked(&[("a", MarkShown::NotTested), ("b", MarkShown::NotTested)], false),
            marked(&[("c", MarkShown::NotTested)], true),
        ];
        assert_eq!(untested(&cases, &skills), ["a"]);
        assert_eq!(earlier(&cases), ["Old: You are the CTO."], "tried again is once");
    }
}
