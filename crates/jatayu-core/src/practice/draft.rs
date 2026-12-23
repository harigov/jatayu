//! What a model, a file or another program writes for Practice, before it is
//! trusted.
//!
//! One shape for each of a card, a case and a round of questions, whoever
//! wrote it: the assistant's own models, an outside one through the MCP
//! server, or a JSON file somebody imports. Everything is plain text and
//! everything is optional here, because a draft that is missing a field is
//! still worth reading. Turning one into a record is where it is held to the
//! rules: lengths cut, empty and repeated things dropped, and an error in
//! plain words when what is left is not enough.

use super::case::MAX_FACTS;
use super::gaps::{MAX_PART_QUESTIONS, MAX_PARTS};
use super::{
    CaseFact, CaseMode, Counterpart, GapPart, GapQuestion, MAX_CONTENT_BYTES, MAX_MISTAKES,
    MAX_PASSAGE_BYTES, MAX_SKILL_BYTES, MAX_SKILLS, MAX_STATEMENT_BYTES, PagePlace, PracticeCard,
    PracticeCase, PracticeContent, PracticePhase, PracticeQuestion, Rung, WantedPage, clip,
};
use crate::error::{Error, Result};
use serde::Deserialize;

/// How many cards or cases one file, or one call from another program, may
/// bring.
pub const MAX_DRAFTS: usize = 60;

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct QuestionDraft {
    /// `recall`, `explain` or `apply`. Anything else is read as `explain`.
    pub rung: String,
    pub ask: String,
    pub answer: String,
    pub mistakes: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CardDraft {
    pub statement: String,
    /// The statement put right, when what it says is wrong. Empty for most.
    pub corrected: String,
    pub passage: String,
    pub questions: Vec<QuestionDraft>,
    /// One question and its answer, for a file with nothing cleverer in it.
    pub ask: String,
    pub answer: String,
    /// What a picture would show that words cannot. Empty for most.
    pub picture: String,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct FactDraft {
    pub label: String,
    pub body: String,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CounterpartDraft {
    pub name: String,
    pub who: String,
    pub wants: String,
    pub hides: String,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CaseDraft {
    /// `decide`, `talk` or `teach`. Whoever asked for the case knows which,
    /// and this is read only when nobody did.
    pub mode: String,
    pub title: String,
    pub role: String,
    pub brief: String,
    pub facts: Vec<FactDraft>,
    pub counterpart: Option<CounterpartDraft>,
    pub guide: String,
    pub judged_on: Vec<String>,
    pub picture: String,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct GapDraft {
    pub ask: String,
    pub answer: String,
    pub mistakes: Vec<String>,
    pub statement: String,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PartDraft {
    pub name: String,
    pub questions: Vec<GapDraft>,
}

/// A file somebody imports: cards, cases, or both.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct DraftFile {
    pub cards: Vec<CardDraft>,
    pub cases: Vec<CaseDraft>,
}

impl DraftFile {
    /// Read an imported file. A list on its own is read as cards.
    pub fn parse(text: &str) -> Result<Self> {
        let text = text.trim().trim_start_matches('\u{feff}');
        let unreadable = |e: serde_json::Error| {
            Error::Invalid(format!("that is not a file of cards or cases: {e}"))
        };
        let file: DraftFile = if text.starts_with('[') {
            DraftFile { cards: serde_json::from_str(text).map_err(unreadable)?, cases: Vec::new() }
        } else {
            serde_json::from_str(text).map_err(unreadable)?
        };
        if file.cards.is_empty() && file.cases.is_empty() {
            return Err(Error::Invalid(
                "there are no cards or cases in that; it needs a list called \"cards\" or \"cases\""
                    .into(),
            ));
        }
        if file.cards.len() + file.cases.len() > MAX_DRAFTS {
            return Err(Error::Invalid(format!(
                "that is more than {MAX_DRAFTS} at once; bring them in a part at a time"
            )));
        }
        Ok(file)
    }
}

impl QuestionDraft {
    fn into_question(self) -> Option<PracticeQuestion> {
        let ask = tidy(self.ask, MAX_CONTENT_BYTES);
        let answer = tidy(self.answer, MAX_CONTENT_BYTES);
        if ask.is_empty() || answer.is_empty() {
            return None;
        }
        let rung = match self.rung.trim().to_lowercase().as_str() {
            "recall" => Rung::Recall,
            "apply" => Rung::Apply,
            _ => Rung::Explain,
        };
        Some(PracticeQuestion {
            rung,
            ask: PracticeContent::text(ask),
            answer: PracticeContent::text(answer),
            mistakes: tidy_list(self.mistakes, MAX_SKILL_BYTES, MAX_MISTAKES),
        })
    }
}

impl CardDraft {
    /// Its questions, one for each rung at most and the simplest first.
    pub fn questions(&mut self) -> Vec<PracticeQuestion> {
        let mut drafts = std::mem::take(&mut self.questions);
        if drafts.is_empty() {
            drafts.push(QuestionDraft {
                rung: "recall".into(),
                ask: std::mem::take(&mut self.ask),
                answer: std::mem::take(&mut self.answer),
                mistakes: Vec::new(),
            });
        }
        let mut questions: Vec<PracticeQuestion> = Vec::new();
        for question in drafts.into_iter().filter_map(QuestionDraft::into_question) {
            if questions.iter().all(|q| q.rung != question.rung) {
                questions.push(question);
            }
        }
        questions.sort_by_key(|q| q.rung);
        questions
    }

    pub fn into_card(mut self) -> Result<PracticeCard> {
        let questions = self.questions();
        let mut statement = tidy(self.statement, MAX_STATEMENT_BYTES);
        // A question and its answer with nothing said besides are a card: the
        // answer is the thing to remember.
        if statement.is_empty()
            && let Some(question) = questions.first()
        {
            statement = tidy(question.answer.text.clone(), MAX_STATEMENT_BYTES);
        }
        if statement.is_empty() {
            return Err(Error::Invalid("a card needs something to remember".into()));
        }
        let mut card = PracticeCard::new(statement);
        card.passage = tidy(self.passage, MAX_PASSAGE_BYTES);
        card.questions = questions;
        card.wanted = wanted(PagePlace::Answer, self.picture);
        Ok(card)
    }

    /// Put what was written into a card that is already there. Questions it
    /// has are kept: a person may have written them, and may have been asked
    /// them for years. Its statement is shortened, or put right when it is
    /// wrong, only while there are no questions yet and it is still what was
    /// cut out of the passage, or all there is, and then what it said is kept
    /// as the passage: one put into other words than its passage is left so.
    pub fn prepare(mut self, card: &mut PracticeCard) -> Result<()> {
        let theirs = !card.questions.is_empty() || !card.is_as_kept();
        let written = self.questions();
        for question in written {
            if card.questions.iter().all(|q| q.rung != question.rung) {
                card.questions.push(question);
            }
        }
        if card.questions.is_empty() {
            return Err(Error::Invalid("there were no questions in that".into()));
        }
        card.questions.sort_by_key(|q| q.rung);
        let corrected = tidy(unless_filler(self.corrected), MAX_STATEMENT_BYTES);
        let shorter = tidy(unless_filler(self.statement), MAX_STATEMENT_BYTES);
        let statement = if !corrected.is_empty() && !same_words(&corrected, &card.statement) {
            corrected
        } else if shorter.len() < card.statement.len() {
            shorter
        } else {
            String::new()
        };
        if !theirs && !statement.is_empty() {
            if card.passage.trim().is_empty() {
                card.passage = card.statement.clone();
            }
            card.statement = statement;
        }
        card.wanted = wanted(PagePlace::Answer, self.picture);
        Ok(())
    }
}

impl CaseDraft {
    pub fn mode(&self) -> CaseMode {
        match self.mode.trim().to_lowercase().as_str() {
            "talk" => CaseMode::Talk,
            "teach" => CaseMode::Teach,
            "decide" => CaseMode::Decide,
            _ if self.counterpart.is_some() => CaseMode::Talk,
            _ => CaseMode::Decide,
        }
    }

    /// Write it into `case`, which said what was wanted, and make it ready.
    /// `skills` is what a case that says nothing of its own is judged on.
    pub fn prepare(self, case: &mut PracticeCase, skills: &[String]) -> Result<()> {
        case.title = tidy(self.title, MAX_SKILL_BYTES);
        case.role = tidy(self.role, MAX_SKILL_BYTES * 4);
        case.brief = PracticeContent::text(tidy(self.brief, MAX_CONTENT_BYTES));
        case.guide = PracticeContent::text(tidy(self.guide, MAX_CONTENT_BYTES));
        case.facts = if case.mode == CaseMode::Decide {
            self.facts
                .into_iter()
                .map(|fact| (tidy(fact.label, MAX_SKILL_BYTES), tidy(fact.body, MAX_CONTENT_BYTES)))
                .filter(|(label, body)| !label.is_empty() && !body.is_empty())
                .take(MAX_FACTS)
                .map(|(label, body)| CaseFact {
                    label,
                    body: PracticeContent::text(body),
                    revealed: false,
                })
                .collect()
        } else {
            Vec::new()
        };
        case.counterpart =
            self.counterpart.filter(|_| case.mode != CaseMode::Decide).map(|them| Counterpart {
                name: tidy(them.name, MAX_SKILL_BYTES),
                who: tidy(them.who, MAX_STATEMENT_BYTES),
                wants: tidy(them.wants, MAX_STATEMENT_BYTES),
                hides: tidy(them.hides, MAX_STATEMENT_BYTES),
            });
        let judged_on = tidy_list(self.judged_on, MAX_SKILL_BYTES, MAX_SKILLS);
        // A topic's skills are the person's words for what they want to be
        // judged on; what a lesson is judged on only its writer knows.
        case.judged_on = if case.mode == CaseMode::Teach || skills.is_empty() {
            judged_on
        } else {
            skills.to_vec()
        };
        // Something to look at is handed over with a decision, and would only
        // be in the way of a conversation.
        case.wanted =
            wanted(PagePlace::Brief, self.picture).filter(|_| case.mode == CaseMode::Decide);
        case.phase = PracticePhase::Ready;
        if case.guide.is_empty() {
            return Err(Error::Invalid("a case needs a guide to be marked against".into()));
        }
        if case.judged_on.is_empty() {
            return Err(Error::Invalid(
                "a case needs three to five skills to be judged on, unless its topic has them"
                    .into(),
            ));
        }
        case.validate()
    }

    /// A case of its own, from a file or another program.
    pub fn into_case(self, skills: &[String]) -> Result<PracticeCase> {
        let mut case = PracticeCase::new(self.mode(), "");
        self.prepare(&mut case, skills)?;
        Ok(case)
    }
}

/// The parts of a round, from what was written.
pub fn gap_parts(drafts: Vec<PartDraft>) -> Result<Vec<GapPart>> {
    let parts: Vec<GapPart> = drafts
        .into_iter()
        .filter_map(|part| {
            let name = tidy(part.name, MAX_SKILL_BYTES);
            let questions: Vec<GapQuestion> = part
                .questions
                .into_iter()
                .filter_map(|q| {
                    let statement = tidy(q.statement, MAX_STATEMENT_BYTES);
                    let question = QuestionDraft {
                        rung: "explain".into(),
                        ask: q.ask,
                        answer: q.answer,
                        mistakes: q.mistakes,
                    }
                    .into_question()?;
                    Some(GapQuestion { question, statement, said: String::new(), grade: None })
                })
                .take(MAX_PART_QUESTIONS)
                .collect();
            (!name.is_empty() && !questions.is_empty()).then_some(GapPart { name, questions })
        })
        .take(MAX_PARTS)
        .collect();
    if parts.is_empty() {
        return Err(Error::Invalid("there were no questions in that".into()));
    }
    Ok(parts)
}

fn wanted(place: PagePlace, what: String) -> Option<WantedPage> {
    let what = tidy(what, MAX_STATEMENT_BYTES);
    (!what.is_empty()).then_some(WantedPage { place, what })
}

/// What a model puts in a field it was told to leave empty, made empty.
fn unless_filler(text: String) -> String {
    let said = text.trim().trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase();
    if matches!(said.as_str(), "" | "none" | "n/a" | "null" | "empty") {
        String::new()
    } else {
        text
    }
}

fn same_words(a: &str, b: &str) -> bool {
    a.split_whitespace().eq(b.split_whitespace())
}

fn tidy(text: String, limit: usize) -> String {
    let mut text = text.trim().to_string();
    clip(&mut text, limit);
    text
}

fn tidy_list(list: Vec<String>, limit: usize, at_most: usize) -> Vec<String> {
    let mut kept: Vec<String> = Vec::new();
    for text in list.into_iter().map(|text| tidy(text, limit)) {
        if !text.is_empty() && !kept.contains(&text) {
            kept.push(text);
        }
        if kept.len() == at_most {
            break;
        }
    }
    kept
}

#[cfg(test)]
mod tests {
    use super::*;

    fn question(rung: &str, ask: &str) -> QuestionDraft {
        QuestionDraft {
            rung: rung.into(),
            ask: ask.into(),
            answer: "because".into(),
            mistakes: vec!["  ".into(), "a".into(), "a".into()],
        }
    }

    #[test]
    fn a_card_keeps_one_question_for_each_rung_in_order() {
        let draft = CardDraft {
            statement: " x ".into(),
            questions: vec![
                question("Apply", "use it"),
                question("recall", "what is it"),
                question("recall", "what is it again"),
                question("explain", " "),
            ],
            picture: "a diagram".into(),
            ..CardDraft::default()
        };
        let card = draft.into_card().unwrap();
        let asks: Vec<&str> = card.questions.iter().map(|q| q.ask.text.as_str()).collect();
        assert_eq!(asks, ["what is it", "use it"]);
        assert_eq!(card.questions[0].mistakes, ["a"]);
        assert_eq!((card.statement.as_str(), card.wanted.is_some()), ("x", true));
    }

    #[test]
    fn preparing_a_card_keeps_what_the_person_wrote() {
        let mut card = PracticeCard::new("A long passage somebody selected out of a book.");
        card.questions =
            CardDraft { questions: vec![question("recall", "mine")], ..CardDraft::default() }
                .questions();
        let written = CardDraft {
            statement: "Short.".into(),
            questions: vec![question("recall", "theirs"), question("explain", "why")],
            ..CardDraft::default()
        };
        written.prepare(&mut card).unwrap();
        let asks: Vec<&str> = card.questions.iter().map(|q| q.ask.text.as_str()).collect();
        assert_eq!(asks, ["mine", "why"]);
        assert!(card.statement.starts_with("A long passage"), "somebody has worked on this one");
        assert!(CardDraft::default().prepare(&mut PracticeCard::new("x")).is_err());
    }

    #[test]
    fn only_a_statement_nobody_has_worded_is_shortened() {
        let written = |statement: &str| CardDraft {
            statement: statement.into(),
            questions: vec![question("recall", "what")],
            ..CardDraft::default()
        };
        let mut whole = PracticeCard::new("A long passage somebody selected out of a book.");
        written("Short.").prepare(&mut whole).unwrap();
        assert_eq!(whole.statement, "Short.");
        assert!(whole.passage.starts_with("A long passage"));

        let passage = "A long passage\nsomebody selected out of a book.";
        let mut cut = PracticeCard::new("A long passage somebody\u{2026}");
        cut.passage = passage.into();
        let mut worded = PracticeCard::new("What I made of a long passage.");
        worded.passage = passage.into();
        for card in [&mut cut, &mut worded] {
            written("Short.").prepare(card).unwrap();
            assert_eq!(card.passage, passage);
        }
        assert_eq!(cut.statement, "Short.");
        assert_eq!(worded.statement, "What I made of a long passage.");

        let mut short = PracticeCard::new("Short.");
        written("Not short at all, in fact.").prepare(&mut short).unwrap();
        assert_eq!(short.statement, "Short.");
    }

    #[test]
    fn a_wrong_statement_is_put_right_unless_somebody_has_worded_it() {
        let right = || CardDraft {
            statement: "Short.".into(),
            corrected: "It gets there 35% of the time.".into(),
            questions: vec![question("recall", "how often")],
            ..CardDraft::default()
        };
        let mut kept = PracticeCard::new("It gets there 45% of the time.");
        right().prepare(&mut kept).unwrap();
        assert_eq!(kept.statement, "It gets there 35% of the time.");
        assert_eq!(kept.passage, "It gets there 45% of the time.", "what it had said");

        let mut worded = PracticeCard::new("I make it 45%.");
        worded.passage = "It gets there 35% of the time.".into();
        right().prepare(&mut worded).unwrap();
        assert_eq!(worded.statement, "I make it 45%.");
    }

    #[test]
    fn a_correction_that_corrects_nothing_leaves_the_card_alone() {
        let said = "It gets there 35% of the time.";
        for corrected in ["It gets there  35% of the time.\n", "None", "N/A.", "(empty)", "-"] {
            for statement in ["", "None"] {
                let written = CardDraft {
                    statement: statement.into(),
                    corrected: corrected.into(),
                    questions: vec![question("recall", "how often")],
                    ..CardDraft::default()
                };
                let mut card = PracticeCard::new(said);
                written.prepare(&mut card).unwrap();
                assert_eq!((card.statement.as_str(), card.passage.as_str()), (said, ""));
            }
        }
    }

    #[test]
    fn a_file_is_cards_or_cases_or_a_bare_list() {
        let list = DraftFile::parse(r#"[{"ask":"What is a fermata?","answer":"A held note."}]"#);
        let card = list.unwrap().cards.remove(0).into_card().unwrap();
        assert_eq!((card.statement.as_str(), card.questions.len()), ("A held note.", 1));
        assert!(DraftFile::parse("{}").is_err());
        assert!(DraftFile::parse("statement,answer").is_err());
        let many = format!("[{}]", vec!["{}"; MAX_DRAFTS + 1].join(","));
        assert!(DraftFile::parse(&many).is_err());
    }

    #[test]
    fn a_case_is_ready_once_it_has_what_its_kind_needs() {
        let draft = || CaseDraft {
            title: "The offer".into(),
            brief: "Somebody wants to buy the company.".into(),
            guide: "Ask about the runway.".into(),
            facts: vec![
                FactDraft { label: "runway".into(), body: "Nine months.".into() },
                FactDraft { label: "runway".into(), body: " ".into() },
            ],
            ..CaseDraft::default()
        };
        let skills = ["Asks before deciding".to_string()];
        let case = draft().into_case(&skills).unwrap();
        assert_eq!((case.mode, case.phase), (CaseMode::Decide, PracticePhase::Ready));
        assert_eq!((case.facts.len(), case.judged_on.as_slice()), (1, &skills[..]));

        assert!(CaseDraft { guide: String::new(), ..draft() }.into_case(&skills).is_err());
        assert!(CaseDraft { mode: "talk".into(), ..draft() }.into_case(&skills).is_err());
        assert!(draft().into_case(&[]).is_err(), "it would get no marks");
        let teach = CaseDraft {
            mode: "teach".into(),
            counterpart: Some(CounterpartDraft { name: "Ana".into(), ..Default::default() }),
            judged_on: vec!["Says what a future is".into()],
            picture: "a chart".into(),
            ..draft()
        };
        let case = teach.into_case(&skills).unwrap();
        assert_eq!(case.judged_on, ["Says what a future is"], "a lesson has its own points");
        assert!(case.facts.is_empty() && case.wanted.is_none());
    }

    #[test]
    fn a_round_drops_parts_with_nothing_to_ask() {
        let gap = |ask: &str| GapDraft {
            ask: ask.into(),
            answer: "because".into(),
            mistakes: Vec::new(),
            statement: "x".into(),
        };
        let parts = gap_parts(vec![
            PartDraft { name: "Pinning".into(), questions: vec![gap("why"), gap("")] },
            PartDraft { name: "Wakers".into(), questions: vec![gap("")] },
        ])
        .unwrap();
        assert_eq!((parts.len(), parts[0].questions.len()), (1, 1));
        assert!(gap_parts(Vec::new()).is_err());
    }
}
