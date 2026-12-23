//! Find my gaps: one round of questions across a topic somebody half knows.
//!
//! The questions are all written at once, a few for each part of the topic
//! and easier ones first. Code decides where to stop: two misses in a part
//! are enough to know it is shaky, and asking a third is only discouraging.
//! What comes of it is which parts are solid and which are not, and cards for
//! the ones that are not.

use super::{
    CardOffer, MAX_SAID_BYTES, MAX_SKILL_BYTES, MAX_STATEMENT_BYTES, PracticeGrade, PracticePhase,
    PracticeQuestion, fits,
};
use crate::error::{Error, Result};
use serde::{Deserialize, Serialize};

/// Misses that end a part.
pub const STOP_AFTER: usize = 2;
/// How many parts a round may have.
pub const MAX_PARTS: usize = 8;
/// How many questions one part may have.
pub const MAX_PART_QUESTIONS: usize = 5;

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PracticeGaps {
    pub phase: PracticePhase,
    /// What it is about: the topic's name, or the corner of it asked for.
    pub about: String,
    #[serde(default)]
    pub parts: Vec<GapPart>,
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GapPart {
    pub name: String,
    /// Easier ones first.
    pub questions: Vec<GapQuestion>,
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GapQuestion {
    pub question: PracticeQuestion,
    /// The one thing somebody who missed it should learn: the card it would
    /// make.
    pub statement: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub said: String,
    /// None until it is answered, and for good when its part was stopped.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grade: Option<PracticeGrade>,
}

/// How well a part is known.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Standing {
    Solid,
    Shaky,
    /// None of it was asked.
    Unasked,
}

impl GapPart {
    fn missed(&self) -> usize {
        self.questions.iter().filter(|q| q.grade == Some(PracticeGrade::Missed)).count()
    }

    fn stopped(&self) -> bool {
        self.missed() >= STOP_AFTER
    }

    /// Solid is nothing missed and at most one half-right.
    pub fn standing(&self) -> Standing {
        let grades: Vec<PracticeGrade> = self.questions.iter().filter_map(|q| q.grade).collect();
        if grades.is_empty() {
            return Standing::Unasked;
        }
        let partly = grades.iter().filter(|g| **g == PracticeGrade::Partly).count();
        if self.missed() == 0 && partly <= 1 { Standing::Solid } else { Standing::Shaky }
    }
}

impl PracticeGaps {
    /// A round still to be written.
    pub fn new(about: impl Into<String>) -> Self {
        Self { phase: PracticePhase::Preparing, about: about.into(), parts: Vec::new() }
    }

    pub(super) fn validate(&self) -> Result<()> {
        fits("what a round of questions is about", &self.about, MAX_SAID_BYTES)?;
        if self.phase != PracticePhase::Preparing && self.parts.is_empty() {
            return Err(Error::Invalid("a round of questions needs questions".into()));
        }
        if self.parts.len() > MAX_PARTS {
            return Err(Error::Invalid(format!("a round may have at most {MAX_PARTS} parts")));
        }
        for part in &self.parts {
            fits("a part's name", &part.name, MAX_SKILL_BYTES)?;
            if part.questions.is_empty() || part.questions.len() > MAX_PART_QUESTIONS {
                return Err(Error::Invalid(format!(
                    "a part has between 1 and {MAX_PART_QUESTIONS} questions"
                )));
            }
            for question in &part.questions {
                question.question.validate()?;
                fits("a card's statement", &question.statement, MAX_STATEMENT_BYTES)?;
                fits("an answer", &question.said, MAX_SAID_BYTES)?;
            }
        }
        Ok(())
    }

    /// The next question, by part and place in it. None when there are none
    /// left worth asking.
    pub fn next(&self) -> Option<(usize, usize)> {
        self.parts.iter().enumerate().filter(|(_, part)| !part.stopped()).find_map(|(p, part)| {
            part.questions.iter().position(|q| q.grade.is_none()).map(|q| (p, q))
        })
    }

    /// Settle one answer. The last one finishes the round.
    pub fn answer(
        &mut self,
        part: usize,
        question: usize,
        said: &str,
        grade: PracticeGrade,
    ) -> Result<()> {
        match self.phase {
            PracticePhase::Ready | PracticePhase::Open => {}
            PracticePhase::Preparing => {
                return Err(Error::Invalid("those questions are still being written".into()));
            }
            PracticePhase::Marking | PracticePhase::Done => {
                return Err(Error::Invalid("that round is finished".into()));
            }
        }
        let asked = self
            .parts
            .get_mut(part)
            .and_then(|p| p.questions.get_mut(question))
            .ok_or_else(|| Error::Invalid("there is no such question".into()))?;
        if asked.grade.is_some() {
            return Err(Error::Invalid("that question has been answered".into()));
        }
        fits("an answer", said, MAX_SAID_BYTES)?;
        asked.said = said.trim().to_string();
        asked.grade = Some(grade);
        self.phase = if self.next().is_none() { PracticePhase::Done } else { PracticePhase::Open };
        Ok(())
    }

    /// Stop here, with whatever has been answered.
    pub fn finish(&mut self) -> Result<()> {
        if !matches!(self.phase, PracticePhase::Ready | PracticePhase::Open) {
            return Err(Error::Invalid("there is no round to finish".into()));
        }
        self.phase = PracticePhase::Done;
        Ok(())
    }

    /// A card for each thing not known in the parts that turned out shaky,
    /// those never reached because the part was stopped included.
    pub fn offers(&self) -> Vec<CardOffer> {
        self.parts
            .iter()
            .filter(|part| part.standing() == Standing::Shaky)
            .flat_map(|part| &part.questions)
            .filter(|q| q.grade != Some(PracticeGrade::GotIt) && !q.statement.trim().is_empty())
            .map(|q| CardOffer {
                statement: q.statement.clone(),
                question: Some(q.question.clone()),
                taken: false,
            })
            .collect()
    }

    /// What it showed, in a line for the topic's notes. None when nothing was
    /// answered.
    pub fn found(&self) -> Option<String> {
        let named = |standing: Standing| -> Vec<&str> {
            self.parts
                .iter()
                .filter(|part| part.standing() == standing)
                .map(|part| part.name.trim())
                .collect()
        };
        let mut found = Vec::new();
        let solid = named(Standing::Solid);
        if !solid.is_empty() {
            found.push(format!("solid on {}", solid.join(", ")));
        }
        let shaky = named(Standing::Shaky);
        if !shaky.is_empty() {
            found.push(format!("shaky on {}", shaky.join(", ")));
        }
        (!found.is_empty()).then(|| found.join("; "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::practice::{PracticeContent, Rung};

    fn question(name: &str) -> GapQuestion {
        GapQuestion {
            question: PracticeQuestion {
                rung: Rung::Explain,
                ask: PracticeContent::text(format!("{name}?")),
                answer: PracticeContent::text(name),
                mistakes: Vec::new(),
            },
            statement: name.into(),
            said: String::new(),
            grade: None,
        }
    }

    fn round() -> PracticeGaps {
        let part = |name: &str| GapPart {
            name: name.into(),
            questions: (1..=3).map(|n| question(&format!("{name} {n}"))).collect(),
        };
        let gaps = PracticeGaps {
            phase: PracticePhase::Ready,
            about: "Rust async".into(),
            parts: vec![part("Pinning"), part("Wakers")],
        };
        gaps.validate().unwrap();
        gaps
    }

    #[test]
    fn two_misses_stop_a_part_and_the_last_answer_finishes() {
        use PracticeGrade::*;
        let mut gaps = round();
        for (at, grade) in [((0, 0), GotIt), ((0, 1), GotIt), ((0, 2), Partly), ((1, 0), Missed)] {
            assert_eq!(gaps.next(), Some(at));
            gaps.answer(at.0, at.1, "because", grade).unwrap();
            assert_eq!(gaps.phase, PracticePhase::Open);
        }
        gaps.answer(1, 1, "", Missed).unwrap();
        assert_eq!((gaps.next(), gaps.phase), (None, PracticePhase::Done));
        assert_eq!(gaps.found().unwrap(), "solid on Pinning; shaky on Wakers");
        let offers: Vec<String> = gaps.offers().into_iter().map(|o| o.statement).collect();
        assert_eq!(offers, ["Wakers 1", "Wakers 2", "Wakers 3"], "the one never asked too");
    }

    #[test]
    fn a_question_is_answered_once_and_a_round_can_be_left_early() {
        let mut gaps = round();
        gaps.answer(0, 0, "", PracticeGrade::GotIt).unwrap();
        assert!(gaps.answer(0, 0, "", PracticeGrade::Missed).is_err());
        assert!(gaps.answer(7, 0, "", PracticeGrade::Missed).is_err());
        gaps.finish().unwrap();
        assert!(gaps.finish().is_err());
        assert_eq!(gaps.parts[1].standing(), Standing::Unasked);
        assert_eq!(gaps.found().unwrap(), "solid on Pinning");
        assert!(gaps.offers().is_empty(), "a part nobody asked about is not a gap");
    }

    #[test]
    fn a_round_nobody_answered_found_nothing() {
        let mut gaps = round();
        gaps.finish().unwrap();
        assert_eq!(gaps.found(), None);
    }
}
