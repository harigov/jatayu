//! Marking a finished case.
//!
//! The answer is read into one mark for each thing the case is judged on, in
//! the case's own order, whatever the model left out or added. A quote the
//! person never said is taken out by the case itself
//! ([`PracticeCase::mark`]). A skill missed two cases running is noted on the
//! topic, once, where the next case is written from.

use jatayu_core::practice::draft::CardDraft;
use jatayu_core::practice::{
    CardOffer, CaseMark, CaseMode, CaseResult, MAX_CONTENT_BYTES, MAX_SAID_BYTES,
    MAX_STATEMENT_BYTES, MarkShown, PracticeCase, PracticePhase, PracticeWork, clip,
};
use jatayu_core::{PracticeItemId, PracticeTopicId};
use jiff::Timestamp;
use serde::Deserialize;

use super::task::{Desk, Trouble};
use super::{Subject, prepare, prompts};
use crate::error::{CommandError, codes};
use crate::events::{Change, Kind, Op};

/// How many cards a mark may offer.
const LEARNED: usize = 3;
/// How many lines could have been said.
const LINES: usize = 4;

#[derive(Deserialize)]
struct Marked {
    summary: String,
    marks: Vec<Judged>,
    #[serde(default)]
    counter: String,
    #[serde(default)]
    lines: Vec<String>,
    #[serde(default)]
    learned: Vec<Learned>,
}

#[derive(Deserialize)]
struct Judged {
    on: String,
    #[serde(default)]
    shown: String,
    #[serde(default)]
    quote: String,
    #[serde(default)]
    stronger: String,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Learned {
    statement: String,
    ask: String,
    answer: String,
}

pub(super) async fn case(
    desk: &Desk<'_>,
    subject: &Subject,
    case: &PracticeCase,
) -> Result<(), Trouble> {
    let id = subject.item.id;
    let mut marked: Marked = desk.ask(prompts::mark(&subject.item, case)).await?;
    let offers = offers(std::mem::take(&mut marked.learned));
    let result = result(marked, case, desk.svc.now())?;
    let written = desk
        .write(id, PracticeWork::Mark, move |item| {
            item.work = None;
            let case = item.case_mut()?;
            if case.phase != PracticePhase::Marking {
                return Ok(None);
            }
            case.mark(result);
            item.offers = offers;
            item.unseen = true;
            Ok(Some(item.title()))
        })
        .await?;
    let Some(title) = written.flatten() else { return Ok(()) };
    desk.tell(id, format!("{title} has been marked"));
    // The marks are in; a note that cannot be written takes nothing from them.
    if let Some(topic) = subject.item.topic_id
        && case.mode != CaseMode::Teach
        && let Err(e) = note_recurring(desk, topic, id).await
    {
        tracing::debug!(trouble = ?e, "practice: could not note a recurring gap");
    }
    Ok(())
}

/// What the answer comes to, for this case.
fn result(marked: Marked, case: &PracticeCase, now: Timestamp) -> Result<CaseResult, Trouble> {
    let mut found = 0;
    let marks: Vec<CaseMark> = case
        .judged_on
        .iter()
        .map(|on| {
            let judged = marked.marks.iter().find(|judged| plain(&judged.on) == plain(on));
            found += usize::from(judged.is_some());
            CaseMark {
                on: on.clone(),
                shown: judged.map_or(MarkShown::NotTested, |j| shown(&j.shown)),
                quote: judged.map_or_else(String::new, |j| tidy(&j.quote, MAX_SAID_BYTES)),
                stronger: judged.map_or_else(String::new, |j| tidy(&j.stronger, MAX_CONTENT_BYTES)),
                struck: false,
            }
        })
        .collect();
    let summary = tidy(&marked.summary, MAX_CONTENT_BYTES);
    let nothing = if case.judged_on.is_empty() { summary.is_empty() } else { found == 0 };
    if nothing {
        return Err(Trouble::Again(CommandError::new(codes::QUICK, "the answer marked nothing")));
    }
    let counter = if case.mode == CaseMode::Decide {
        tidy(&marked.counter, MAX_CONTENT_BYTES)
    } else {
        String::new()
    };
    let lines = if case.mode == CaseMode::Talk {
        marked
            .lines
            .iter()
            .map(|line| tidy(line, MAX_STATEMENT_BYTES))
            .filter(|line| !line.is_empty())
            .take(LINES)
            .collect()
    } else {
        Vec::new()
    };
    Ok(CaseResult { summary, marks, counter, lines, by_self: false, after: Vec::new(), at: now })
}

/// The cards worth keeping, each with its question when there is a whole one.
fn offers(learned: Vec<Learned>) -> Vec<CardOffer> {
    learned
        .into_iter()
        .filter(|learned| !learned.statement.trim().is_empty())
        .filter_map(|learned| {
            let draft = CardDraft {
                statement: learned.statement,
                ask: learned.ask,
                answer: learned.answer,
                ..CardDraft::default()
            };
            let card = draft.into_card().ok()?;
            Some(CardOffer {
                statement: card.statement,
                question: card.questions.into_iter().next(),
                taken: false,
            })
        })
        .take(LEARNED)
        .collect()
}

fn shown(word: &str) -> MarkShown {
    match word.trim().to_lowercase().as_str() {
        "shown" => MarkShown::Shown,
        "notshown" => MarkShown::NotShown,
        _ => MarkShown::NotTested,
    }
}

/// A skill's name for comparing: a model does not always copy it exactly.
fn plain(on: &str) -> String {
    on.split_whitespace().collect::<Vec<_>>().join(" ").trim_end_matches('.').to_lowercase()
}

fn tidy(text: &str, limit: usize) -> String {
    let mut text = text.trim().to_string();
    clip(&mut text, limit);
    text
}

/// Note on the topic what was missed both in this case and in the one marked
/// before it. Not again while the run goes on: a third miss in a row was noted
/// at the second.
async fn note_recurring(
    desk: &Desk<'_>,
    topic: PracticeTopicId,
    id: PracticeItemId,
) -> Result<(), Trouble> {
    let cases = desk.read(move |vault| prepare::cases(vault, Some(topic))).await?;
    let mut marked: Vec<(PracticeItemId, &PracticeCase, Timestamp)> = cases
        .iter()
        .filter_map(|item| {
            let case = item.case().filter(|case| case.mode != CaseMode::Teach)?;
            Some((item.id, case, case.result.as_ref()?.at))
        })
        .collect();
    marked.sort_by_key(|(_, _, at)| std::cmp::Reverse(*at));
    let Some(at) = marked.iter().position(|(other, _, _)| *other == id) else { return Ok(()) };
    let missed = |back: usize| -> Vec<String> {
        marked
            .get(at + back)
            .and_then(|(_, case, _)| case.result.as_ref())
            .into_iter()
            .flat_map(|result| &result.marks)
            .filter(|mark| mark.shown == MarkShown::NotShown && !mark.struck)
            .map(|mark| mark.on.clone())
            .collect()
    };
    let holds = |skills: &[String], skill: &str| skills.iter().any(|s| plain(s) == plain(skill));
    let (previous, before) = (missed(1), missed(2));
    let today = desk.svc.today().strftime("%-d %B %Y").to_string();
    let lines: Vec<String> = missed(0)
        .into_iter()
        .filter(|skill| holds(&previous, skill) && !holds(&before, skill))
        .map(|skill| format!("{today}: not shown two cases running: {skill}"))
        .collect();
    if lines.is_empty() {
        return Ok(());
    }
    let now = desk.svc.now();
    desk.read(move |vault| {
        vault.update_practice_topic(topic, now, |topic| {
            lines.iter().for_each(|line| topic.notice(line));
        })?;
        Ok(())
    })
    .await?;
    desk.svc.events().changed(Change::new(Kind::PracticeTopic, Op::Updated));
    Ok(())
}

#[cfg(test)]
mod tests {
    use jatayu_core::practice::{PracticeBody, PracticeContent, PracticeItem, PracticeTopic};
    use serde_json::{Value, json};

    use super::*;
    use crate::practice::task::Tries;
    use crate::practice::task::tests::{Bench, Scripted, item};

    fn finished(topic: Option<PracticeTopicId>) -> PracticeItem {
        let mut case = PracticeCase::new(CaseMode::Decide, "");
        case.title = "The offer".into();
        case.brief = PracticeContent::text("Somebody wants to buy the company.");
        case.guide = PracticeContent::text("Ask about the runway.");
        case.judged_on = vec!["Asks before deciding".into(), "Names the cost".into()];
        case.phase = PracticePhase::Marking;
        case.answer = "I would wait, and ask how long the money lasts.".into();
        let mut item = item(PracticeBody::Case(case));
        item.topic_id = topic;
        item
    }

    fn answer() -> Value {
        json!({
            "summary": "You asked.",
            "marks": [{ "on": "asks before  deciding.", "shown": "notShown",
                        "quote": "I never said this" }],
            "counter": "Take the money.",
            "lines": ["Not for a decision."],
            "learned": [{ "statement": "Runway is time.", "ask": "What is it?", "answer": "Time." }],
        })
    }

    #[tokio::test]
    async fn marks_come_in_the_case_s_order_without_invented_quotes() {
        let bench = Bench::new();
        let case = bench.add(finished(None), Some(PracticeWork::Mark));
        bench.pass(&Scripted::new([answer()]), &mut Tries::default()).await;
        let after = bench.item(case.id);
        assert_eq!((after.work, after.unseen), (None, true));
        assert_eq!(after.phase(), Some(PracticePhase::Done));
        let result = after.case().unwrap().result.clone().unwrap();
        let marks: Vec<_> = result.marks.iter().map(|m| (m.on.as_str(), m.shown)).collect();
        assert_eq!(
            marks,
            [
                ("Asks before deciding", MarkShown::NotShown),
                ("Names the cost", MarkShown::NotTested),
            ]
        );
        assert!(result.marks[0].quote.is_empty());
        assert!(result.lines.is_empty());
        assert_eq!(result.counter, "Take the money.");
        assert_eq!(after.offers.len(), 1);
        assert!(after.offers[0].question.is_some());
    }

    #[tokio::test]
    async fn a_gap_that_comes_back_is_noted_once() {
        let bench = Bench::new();
        let topic = PracticeTopic::new("Decisions", Timestamp::now());
        bench.vault.save_practice_topic(&topic).unwrap();
        let notes = || bench.vault.practice_topic(topic.id).unwrap().notes;
        for (round, lines) in [0, 1, 1].into_iter().enumerate() {
            bench.add(finished(Some(topic.id)), Some(PracticeWork::Mark));
            bench.pass(&Scripted::new([answer()]), &mut Tries::default()).await;
            assert_eq!(notes().lines().count(), lines, "after case {round}");
        }
        assert!(notes().ends_with("not shown two cases running: Asks before deciding"));
    }
}
