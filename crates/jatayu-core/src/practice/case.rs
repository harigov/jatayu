//! A case: something to reason or talk through, done once.
//!
//! Three kinds. In [`CaseMode::Decide`] somebody is handed a situation and
//! has to ask before they answer: what they were not told is written down
//! beforehand as [`CaseFact`]s, and code -- not the model that answers them
//! -- turns one over, so a fact is only ever what was written, and what was
//! never asked about can be counted. In [`CaseMode::Talk`] a model plays
//! somebody who wants something, and in [`CaseMode::Teach`] a beginner who
//! keeps asking why.
//!
//! The case goes from [`PracticePhase::Preparing`] to `Ready`, to `Open` with
//! the first thing said, to `Marking` when it is finished and to `Done` when
//! the marks are in. Until then its answers stay out of sight:
//! [`PracticeCase::hide_answers`].

use super::{
    MAX_CONTENT_BYTES, MAX_SAID_BYTES, MAX_SKILL_BYTES, MAX_SKILLS, PracticeContent, PracticePhase,
    WantedPage, fits,
};
use crate::error::{Error, Result};
use crate::meeting::words::is_unspaced;
use jiff::Timestamp;
use serde::{Deserialize, Serialize};

/// How many hidden facts a case may have.
pub const MAX_FACTS: usize = 24;
/// How many things may be said in one case, by both sides together.
pub const MAX_TURNS: usize = 240;
/// How many things a case may be judged on: a topic's skills, or the points a
/// good explanation makes.
pub const MAX_JUDGED: usize = MAX_SKILLS;
/// What somebody is told when nothing in the case answers their question.
///
/// About the case and not about its world: "nobody knows" would itself be a
/// fact, and one that is often absurd -- somebody knows who has been trained.
pub const CASE_IS_SILENT: &str = "The case does not say.";

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CaseMode {
    /// Ask what you need to know, then decide.
    Decide,
    /// Have a hard conversation with somebody.
    Talk,
    /// Explain something to a beginner.
    Teach,
}

impl CaseMode {
    pub fn as_str(self) -> &'static str {
        match self {
            CaseMode::Decide => "decide",
            CaseMode::Talk => "talk",
            CaseMode::Teach => "teach",
        }
    }
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PracticeCase {
    pub mode: CaseMode,
    pub phase: PracticePhase,
    /// What was asked for: "something about pricing". May be empty.
    #[serde(default)]
    pub about: String,
    #[serde(default)]
    pub title: String,
    /// Who the person is in it: "the CTO of a company of forty".
    #[serde(default)]
    pub role: String,
    #[serde(default)]
    pub brief: PracticeContent,
    /// Decide: what there is to find out.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub facts: Vec<CaseFact>,
    /// Talk and Teach: who is across the table.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub counterpart: Option<Counterpart>,
    /// Strong reasoning, the traps, the best case for each side.
    #[serde(default)]
    pub guide: PracticeContent,
    /// What it is judged on: skills, or in Teach the points a good
    /// explanation makes.
    #[serde(default)]
    pub judged_on: Vec<String>,
    #[serde(default)]
    pub turns: Vec<PracticeTurn>,
    /// Decide: what was decided, and why. In the others the conversation is
    /// the answer.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub answer: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result: Option<CaseResult>,
    /// A page still to be drawn for it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wanted: Option<WantedPage>,
}

/// Something true in a case that nobody has said yet.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CaseFact {
    /// What it is about, for the model that matches a question to it: "how
    /// much money is left". Never the fact itself.
    pub label: String,
    pub body: PracticeContent,
    #[serde(default)]
    pub revealed: bool,
}

/// Whoever the model plays.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Counterpart {
    pub name: String,
    /// Who they are, and how they come across. The person is told this.
    pub who: String,
    /// What they are after. The person is not.
    #[serde(default)]
    pub wants: String,
    /// What they will not say unless it is drawn out of them.
    #[serde(default)]
    pub hides: String,
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Speaker {
    /// The person practising.
    Me,
    /// Whoever answers them: the case, its counterpart, or the assistant
    /// afterwards.
    Them,
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PracticeTurn {
    pub who: Speaker,
    #[serde(default)]
    pub text: String,
    /// The facts this answer turned over, by their place in
    /// [`PracticeCase::facts`]. What they say is read from there, so it is
    /// always what was written.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub facts: Vec<u32>,
    pub at: Timestamp,
}

/// What came of a case.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CaseResult {
    /// How it went, in a few sentences.
    #[serde(default)]
    pub summary: String,
    /// One for each thing it is judged on.
    #[serde(default)]
    pub marks: Vec<CaseMark>,
    /// Decide: the best argument against what was decided.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub counter: String,
    /// Talk: lines that could have been said.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lines: Vec<String>,
    /// Marked by the person, because no model could.
    #[serde(default)]
    pub by_self: bool,
    /// What was asked about it afterwards.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub after: Vec<PracticeTurn>,
    pub at: Timestamp,
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CaseMark {
    /// The skill or the point.
    pub on: String,
    pub shown: MarkShown,
    /// The person's own words that show it, exactly as they said them.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub quote: String,
    /// What stronger would have looked like.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub stronger: String,
    /// The person disagrees, and nothing is to be built on this mark.
    #[serde(default)]
    pub struck: bool,
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MarkShown {
    Shown,
    NotShown,
    /// The case never called for it, which is not a fault.
    NotTested,
}

impl PracticeCase {
    /// A case still to be written.
    pub fn new(mode: CaseMode, about: impl Into<String>) -> Self {
        Self {
            mode,
            phase: PracticePhase::Preparing,
            about: about.into(),
            title: String::new(),
            role: String::new(),
            brief: PracticeContent::default(),
            facts: Vec::new(),
            counterpart: None,
            guide: PracticeContent::default(),
            judged_on: Vec::new(),
            turns: Vec::new(),
            answer: String::new(),
            result: None,
            wanted: None,
        }
    }

    pub(super) fn validate(&self) -> Result<()> {
        fits("what a case is about", &self.about, MAX_SAID_BYTES)?;
        fits("a case's title", &self.title, MAX_SKILL_BYTES)?;
        fits("a case's role", &self.role, MAX_SKILL_BYTES * 4)?;
        self.brief.validate("a case's brief")?;
        self.guide.validate("a case's guide")?;
        if self.facts.len() > MAX_FACTS {
            return Err(Error::Invalid(format!("a case may have at most {MAX_FACTS} facts")));
        }
        for fact in &self.facts {
            fits("what a fact is about", &fact.label, MAX_SKILL_BYTES)?;
            fact.body.validate("a fact")?;
        }
        if let Some(them) = &self.counterpart {
            for text in [&them.name, &them.who, &them.wants, &them.hides] {
                fits("who is across the table", text, MAX_SAID_BYTES)?;
            }
        }
        if self.judged_on.len() > MAX_JUDGED {
            return Err(Error::Invalid(format!("a case is judged on at most {MAX_JUDGED} things")));
        }
        for on in &self.judged_on {
            fits("what a case is judged on", on, MAX_SKILL_BYTES)?;
        }
        if self.turns.len() > MAX_TURNS {
            return Err(Error::Invalid("that conversation has gone on long enough".into()));
        }
        fits("an answer", &self.answer, MAX_CONTENT_BYTES)?;
        if self.phase != PracticePhase::Preparing {
            self.complete()?;
        }
        Ok(())
    }

    /// Is everything here that this kind of case needs?
    fn complete(&self) -> Result<()> {
        if self.title.trim().is_empty() || self.brief.is_empty() {
            return Err(Error::Invalid("a case needs a title and a brief".into()));
        }
        match self.mode {
            CaseMode::Decide => Ok(()),
            CaseMode::Talk | CaseMode::Teach if self.counterpart.is_none() => {
                Err(Error::Invalid("a conversation needs somebody to have it with".into()))
            }
            CaseMode::Talk => Ok(()),
            CaseMode::Teach if self.judged_on.is_empty() => {
                Err(Error::Invalid("say which points a good explanation of this makes".into()))
            }
            CaseMode::Teach => Ok(()),
        }
    }

    /// Take out everything the person has to find for themselves. Nothing
    /// once it has been marked.
    ///
    /// Facts keep their places, emptied, because the conversation points at
    /// them by number.
    pub fn hide_answers(&mut self) {
        if self.phase == PracticePhase::Done {
            return;
        }
        self.guide = PracticeContent::default();
        if self.mode == CaseMode::Teach {
            self.judged_on.clear();
        }
        if let Some(them) = &mut self.counterpart {
            them.wants.clear();
            them.hides.clear();
        }
        for fact in self.facts.iter_mut().filter(|f| !f.revealed) {
            fact.label.clear();
            fact.body = PracticeContent::default();
        }
    }

    /// May something be said in it now?
    pub fn check_open(&self) -> Result<()> {
        match self.phase {
            PracticePhase::Ready | PracticePhase::Open => {}
            PracticePhase::Preparing => {
                return Err(Error::Invalid("that case is still being written".into()));
            }
            PracticePhase::Marking | PracticePhase::Done => {
                return Err(Error::Invalid("that case is finished".into()));
            }
        }
        if self.turns.len() + 2 > MAX_TURNS {
            return Err(Error::Invalid(
                "that is as long as one case can go on; finish it to see how it went".into(),
            ));
        }
        Ok(())
    }

    /// One exchange: what the person said, and the answer. `facts` are the
    /// ones the answer turns over; a number that names none is passed over.
    /// Whoever answers a decision has nothing of their own to add, so an
    /// answer with facts in it is those facts and one with none is `reply`,
    /// or that the case does not say.
    pub fn exchange(
        &mut self,
        said: &str,
        reply: &str,
        facts: &[u32],
        now: Timestamp,
    ) -> Result<()> {
        self.check_open()?;
        let mut turned: Vec<u32> = Vec::new();
        if self.mode == CaseMode::Decide {
            for index in facts {
                if let Some(fact) = self.facts.get_mut(*index as usize)
                    && !turned.contains(index)
                {
                    fact.revealed = true;
                    turned.push(*index);
                }
            }
        }
        let reply = reply.trim();
        let text = match (self.mode, turned.is_empty()) {
            (CaseMode::Decide, false) => String::new(),
            (CaseMode::Decide, true) if reply.is_empty() => CASE_IS_SILENT.to_string(),
            _ if reply.is_empty() => {
                return Err(Error::Invalid("there was no answer to that".into()));
            }
            _ => reply.to_string(),
        };
        self.phase = PracticePhase::Open;
        self.turns.push(PracticeTurn {
            who: Speaker::Me,
            text: said.trim().to_string(),
            facts: Vec::new(),
            at: now,
        });
        self.turns.push(PracticeTurn { who: Speaker::Them, text, facts: turned, at: now });
        Ok(())
    }

    /// The person is done, and it is ready to be marked.
    pub fn finish(&mut self, answer: &str) -> Result<()> {
        self.check_open_for_finishing()?;
        let answer = answer.trim();
        match self.mode {
            CaseMode::Decide if answer.is_empty() => {
                return Err(Error::Invalid("say what you would do, and why".into()));
            }
            CaseMode::Decide => {
                fits("an answer", answer, MAX_CONTENT_BYTES)?;
                self.answer = answer.to_string();
            }
            CaseMode::Talk | CaseMode::Teach if self.turns.is_empty() => {
                return Err(Error::Invalid("there is nothing to mark yet".into()));
            }
            CaseMode::Talk | CaseMode::Teach => {}
        }
        self.phase = PracticePhase::Marking;
        Ok(())
    }

    fn check_open_for_finishing(&self) -> Result<()> {
        match self.phase {
            PracticePhase::Ready | PracticePhase::Open => Ok(()),
            PracticePhase::Preparing => {
                Err(Error::Invalid("that case is still being written".into()))
            }
            PracticePhase::Marking | PracticePhase::Done => {
                Err(Error::Invalid("that case is finished".into()))
            }
        }
    }

    /// Put the marks in. A quote the person never said is taken out: it is
    /// the evidence for the mark, so a made-up one is worse than none.
    pub fn mark(&mut self, mut result: CaseResult) {
        let said: Vec<String> = self.said_by_person().into_iter().map(plain).collect();
        for mark in &mut result.marks {
            let quote = plain(&mark.quote);
            if !said.iter().any(|said| has_words(said, &quote)) {
                mark.quote.clear();
            }
        }
        self.result = Some(result);
        self.phase = PracticePhase::Done;
    }

    /// Open the guide without marks, for the person to mark themselves.
    pub fn mark_by_self(&mut self, now: Timestamp) -> Result<()> {
        if self.phase != PracticePhase::Marking {
            return Err(Error::Invalid("finish the case before you mark it".into()));
        }
        let marks = self
            .judged_on
            .iter()
            .map(|on| CaseMark {
                on: on.clone(),
                shown: MarkShown::NotTested,
                quote: String::new(),
                stronger: String::new(),
                struck: false,
            })
            .collect();
        self.mark(CaseResult {
            summary: String::new(),
            marks,
            counter: String::new(),
            lines: Vec::new(),
            by_self: true,
            after: Vec::new(),
            at: now,
        });
        Ok(())
    }

    /// Everything the person said in it, their answer included.
    pub fn said_by_person(&self) -> Vec<&str> {
        let turns = self.turns.iter().filter(|turn| turn.who == Speaker::Me);
        turns.map(|turn| turn.text.as_str()).chain([self.answer.as_str()]).collect()
    }

    /// The same case, as it was before anybody touched it.
    pub fn again(&self) -> Result<Self> {
        if self.phase == PracticePhase::Preparing {
            return Err(Error::Invalid("that case is still being written".into()));
        }
        let mut case = self.clone();
        case.phase = PracticePhase::Ready;
        case.turns.clear();
        case.answer.clear();
        case.result = None;
        case.facts.iter_mut().for_each(|fact| fact.revealed = false);
        Ok(case)
    }
}

/// Whether `quote` is in `said` as whole words: "able to ship it" is not in
/// "unable to ship it". Both are [`plain`].
fn has_words(said: &str, quote: &str) -> bool {
    let split = |before: Option<char>, after: Option<char>| {
        before.is_some_and(in_a_word) && after.is_some_and(in_a_word)
    };
    !quote.is_empty()
        && said.match_indices(quote).any(|(at, found)| {
            !split(said[..at].chars().next_back(), found.chars().next())
                && !split(found.chars().next_back(), said[at + found.len()..].chars().next())
        })
}

/// A letter or a digit of a script that puts spaces between its words. In the
/// others a quote can begin anywhere.
fn in_a_word(c: char) -> bool {
    c.is_alphanumeric() && !is_unspaced(c)
}

/// `text` for comparing: lower case, one space between words, and the curly
/// quotes and dashes a model likes to put in made plain.
fn plain(text: &str) -> String {
    let text: String = text
        .chars()
        .map(|c| match c {
            '\u{2018}' | '\u{2019}' => '\'',
            '\u{201c}' | '\u{201d}' => '"',
            '\u{2013}' | '\u{2014}' => '-',
            other => other,
        })
        .collect();
    text.trim_matches(|c: char| c == '"' || c == '.' || c == '\u{2026}' || c.is_whitespace())
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: Timestamp = Timestamp::UNIX_EPOCH;

    fn fact(label: &str, body: &str) -> CaseFact {
        CaseFact { label: label.into(), body: PracticeContent::text(body), revealed: false }
    }

    fn offer() -> PracticeCase {
        let mut case = PracticeCase::new(CaseMode::Decide, "selling");
        case.title = "The acquisition offer".into();
        case.brief = PracticeContent::text("Somebody wants to buy the company.");
        case.facts =
            vec![fact("money left", "Nine months."), fact("who else is asking", "No one.")];
        case.guide = PracticeContent::text("Ask about the runway first.");
        case.judged_on = vec!["Asks before deciding".into()];
        case.phase = PracticePhase::Ready;
        case.validate().unwrap();
        case
    }

    fn talk() -> PracticeCase {
        let mut case = offer();
        case.mode = CaseMode::Talk;
        case.facts.clear();
        case.counterpart = Some(Counterpart {
            name: "Sam".into(),
            who: "An engineer".into(),
            wants: "A raise".into(),
            hides: "Another offer".into(),
        });
        case
    }

    fn mark(quote: &str) -> CaseMark {
        CaseMark {
            on: "Asks before deciding".into(),
            shown: MarkShown::Shown,
            quote: quote.into(),
            stronger: String::new(),
            struck: false,
        }
    }

    fn result(marks: Vec<CaseMark>) -> CaseResult {
        CaseResult {
            summary: String::new(),
            marks,
            counter: String::new(),
            lines: Vec::new(),
            by_self: false,
            after: Vec::new(),
            at: NOW,
        }
    }

    #[test]
    fn a_fact_is_said_as_it_was_written_whatever_the_model_added() {
        let mut case = offer();
        case.exchange("What's the runway?", "Nine months, or twelve.", &[0, 0, 9], NOW).unwrap();
        assert_eq!(case.phase, PracticePhase::Open);
        assert_eq!((case.turns[1].text.as_str(), case.turns[1].facts.as_slice()), ("", &[0][..]));
        assert_eq!([case.facts[0].revealed, case.facts[1].revealed], [true, false]);
        case.exchange("Who is the buyer's CFO?", "", &[], NOW).unwrap();
        assert_eq!(case.turns[3].text, CASE_IS_SILENT);
    }

    #[test]
    fn the_answers_are_hidden_until_it_is_marked() {
        let mut case = offer();
        case.exchange("Runway?", "", &[0], NOW).unwrap();
        let mut shown = case.clone();
        shown.hide_answers();
        assert!(shown.guide.is_empty());
        assert_eq!(shown.facts.len(), 2, "a turn points at a fact by its place");
        assert_eq!(shown.facts[0], case.facts[0]);
        assert_eq!((shown.facts[1].label.as_str(), shown.facts[1].body.is_empty()), ("", true));

        case.finish("Decline.").unwrap();
        let mut marking = case.clone();
        marking.hide_answers();
        assert!(marking.guide.is_empty(), "not while it is being marked either");
        case.mark(result(vec![]));
        let mut done = case.clone();
        done.hide_answers();
        assert_eq!(done, case);
    }

    #[test]
    fn what_the_other_side_wants_and_what_a_lesson_is_judged_on_are_hidden() {
        let mut case = talk();
        case.hide_answers();
        let them = case.counterpart.clone().unwrap();
        assert_eq!(
            (them.who.as_str(), them.wants.as_str(), them.hides.as_str()),
            ("An engineer", "", "")
        );
        assert_eq!(case.judged_on.len(), 1, "a skill is no secret");
        case.mode = CaseMode::Teach;
        case.hide_answers();
        assert!(case.judged_on.is_empty(), "the points of an explanation are");
    }

    #[test]
    fn it_is_finished_once_and_only_with_something_to_mark() {
        let mut case = offer();
        assert!(case.finish("  ").is_err());
        case.finish("Decline, and ask for a month.").unwrap();
        assert!(case.finish("Accept.").is_err());
        assert!(case.exchange("One more thing", "", &[0], NOW).is_err());

        let mut case = talk();
        assert!(case.finish("").is_err(), "nothing has been said");
        assert!(case.exchange("Hello", " ", &[], NOW).is_err(), "an empty reply is no reply");
        assert!(case.turns.is_empty());
        case.exchange("Hello", "Hi.", &[3], NOW).unwrap();
        case.finish("").unwrap();
    }

    #[test]
    fn a_quote_nobody_said_is_taken_out() {
        let mut case = offer();
        case.exchange("What\u{2019}s the  runway?", "", &[0], NOW).unwrap();
        case.finish("I'd decline -- we have time.").unwrap();
        case.mark(result(vec![
            mark("\u{201c}What's the runway?\u{201d}"),
            mark("we have time\u{2026}"),
            mark("I would never sell"),
        ]));
        let quotes: Vec<bool> =
            case.result.unwrap().marks.iter().map(|m| !m.quote.is_empty()).collect();
        assert_eq!(quotes, [true, true, false]);
    }

    #[test]
    fn a_quote_is_whole_words_of_one_thing_that_was_said() {
        let mut case = offer();
        case.exchange("I am unable to ship it. We should not", "", &[0], NOW).unwrap();
        case.exchange("raise prices", "", &[], NOW).unwrap();
        case.finish("Decline.").unwrap();
        let quotes =
            ["able to ship it", "unable to ship it", "we should not raise prices", "ship it."];
        case.mark(result(quotes.map(mark).to_vec()));
        let kept: Vec<bool> =
            case.result.unwrap().marks.iter().map(|m| !m.quote.is_empty()).collect();
        assert_eq!(kept, [false, true, false, true]);

        let said = "\u{6211}\u{4eec}\u{5e94}\u{8be5}\u{5148}\u{95ee}\u{6e05}\u{695a}";
        assert!(has_words(said, "\u{5e94}\u{8be5}\u{5148}"), "written without spaces");
    }

    #[test]
    fn trying_again_clears_the_attempt_and_nothing_else() {
        let mut case = offer();
        let fresh = case.clone();
        case.exchange("Runway?", "", &[0], NOW).unwrap();
        case.finish("Decline.").unwrap();
        case.mark(result(vec![mark("Decline.")]));
        assert_eq!(case.again().unwrap(), fresh);
    }

    #[test]
    fn a_case_nobody_could_mark_is_marked_by_the_person() {
        let mut case = offer();
        assert!(case.mark_by_self(NOW).is_err());
        case.finish("Decline.").unwrap();
        case.mark_by_self(NOW).unwrap();
        assert_eq!(case.phase, PracticePhase::Done);
        let result = case.result.unwrap();
        assert!(result.by_self && result.marks[0].shown == MarkShown::NotTested);
    }

    #[test]
    fn a_case_without_what_it_needs_is_refused() {
        let mut case = talk();
        case.counterpart = None;
        assert!(case.validate().is_err());
        case.phase = PracticePhase::Preparing;
        case.validate().unwrap();
        let mut case = talk();
        case.mode = CaseMode::Teach;
        case.judged_on.clear();
        assert!(case.validate().is_err());
    }
}
