//! Prompts that learn from what the person does with what they made.
//!
//! A prompt is never rewritten. Its rules stay in code, and it gains a short
//! *learned section* that a model writes and rewrites, night by night, from
//! what the person kept, changed and turned down. The person's own lines come
//! after it and win over it. With nothing learned a prompt is byte for byte
//! what it was before it could learn.
//!
//! **The model decides what to learn; code guards what no model can promise.**
//! What is worth learning, from how much, and when a line no longer holds are
//! judgements, and the model's. Code keeps to the few things that must hold
//! however good the model is: every new line points at real things the person
//! did, from this prompt ([`checks`]); a second model that has not seen the
//! first one's reasons judges every difference ([`second`]); nothing a pass
//! changes is in force until the person has been told ([`Learned::tell`]); and
//! any of it can be undone ([`Learned::undo`]).
//!
//! Anything that should get better from what the person does with it is a row
//! in [`LEARNABLES`], and nothing of its own:
//!
//! - what was made and what became of it is a [`LearningCase`], kept as it
//!   happens (`Vault::keep_case`);
//! - what was learned is a [`Learned`], one sealed row a prompt;
//! - the prompt reads it through [`Learned::section`], which is all it knows.
//!
//! The passes run in `jatayu_service::learning`. See
//! `docs/plans/learned-prompts.md`.

mod cases;
pub mod checks;
pub mod numbers;
pub mod pass;
pub mod second;
mod section;
pub mod told;
mod view;

#[cfg(test)]
mod tests;

pub use cases::{
    Act, CaseFacts, CaseKind, CaseSource, Counts, LearningCase, PartOfDay, VersionCounts, counts,
    counts_by_version, difference,
};
pub use section::{
    Change, KeptDraft, Learned, LeftOutNews, Lesson, LessonChange, OwnLine, Rewrite, Section,
    SectionLine, Struck, StruckBy, TakenOut, Undone, Version, Waiting,
};
pub use view::{COUNTED_DAYS, ChangeView, LearnedView, LineView, VersionView, WaitingView};

pub use crate::record::aad::learning::{learned_aad, learning_case_aad};

use serde::{Deserialize, Serialize};

use crate::id::LearningCaseId;

/// Longest one line of a section may be, the person's own included.
pub const MAX_LINE_CHARS: usize = 300;
/// Most lines of their own one prompt keeps.
pub const MAX_OWN_LINES: usize = 40;
/// How long a case, and an earlier version of a section, is kept.
pub const KEEP_DAYS: i64 = 365;
/// Most earlier versions kept, whatever their age.
pub const MAX_VERSIONS: usize = 120;
/// Longest the text of a case may be, on either side of it.
pub const MAX_CASE_CHARS: usize = 1_200;

/// A prompt that learns. Its spelling is the clear column its rows are filed
/// under, and part of what they are sealed under, so it never changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum Learnable {
    /// The person's own steps in a meeting's notes, made into tasks.
    MeetingSteps,
    /// Replies suggested to mail, and written ahead for it.
    MailReplies,
    /// When the day's sessions, focus time and tasks are put.
    DayPlan,
    /// The first draft of a week's plan.
    WeekPlan,
    /// What is suggested to them unasked, by the nightly review and the runs
    /// during the day.
    Suggestions,
}

impl Learnable {
    pub const ALL: [Learnable; 5] = [
        Learnable::MeetingSteps,
        Learnable::MailReplies,
        Learnable::DayPlan,
        Learnable::WeekPlan,
        Learnable::Suggestions,
    ];

    /// The clear-column spelling. Stable: it is stored.
    pub fn as_str(self) -> &'static str {
        match self {
            Learnable::MeetingSteps => "meetingSteps",
            Learnable::MailReplies => "mailReplies",
            Learnable::DayPlan => "dayPlan",
            Learnable::WeekPlan => "weekPlan",
            Learnable::Suggestions => "suggestions",
        }
    }

    pub fn parse(s: &str) -> Option<Learnable> {
        Learnable::ALL.into_iter().find(|p| p.as_str() == s.trim())
    }

    /// What it declares: its row in [`LEARNABLES`].
    pub fn spec(self) -> &'static Spec {
        // Every variant has a row, which `every_prompt_declares_itself` holds.
        LEARNABLES.iter().find(|s| s.prompt == self).unwrap_or(&LEARNABLES[0])
    }
}

/// The permission a prompt's evidence needs, checked when a case is kept and
/// again when it is read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Needs {
    /// The assistant is on: the model may read their notes, tasks and calendar.
    Assistant,
    /// Writing help is on for the account a mail came to, for the model asked.
    MailWriting,
}

/// What a prompt that learns declares, in words the model reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Spec {
    pub prompt: Learnable,
    /// What the page calls it.
    pub name: &'static str,
    /// What it learns, in one sentence said to the person.
    pub about: &'static str,
    /// What the learned section is for.
    pub purpose: &'static str,
    /// What no line of it may do.
    pub never: &'static str,
    /// What is kept to learn from.
    pub evidence: &'static str,
    /// Longest the learned lines may be, together.
    pub length: usize,
    pub needs: Needs,
}

/// Every prompt that learns.
///
/// **Anything that should get better from what the person does with it is a
/// row here**, never a learner of its own: see "A prompt that learns" in
/// `docs/plans/adding-things.md`.
pub const LEARNABLES: [Spec; 5] = [
    Spec {
        prompt: Learnable::MeetingSteps,
        name: "Tasks from meetings",
        about: "How your next steps from a meeting become tasks: the wording, the date, and which ones are worth suggesting.",
        purpose: "Turning this person's own next steps from a meeting's notes into tasks they \
                  would have written themselves: how each is worded, what date it gets when nobody \
                  said one, and which are not worth suggesting as a task.",
        never: "Changing whose step it is, or a date somebody said. Dropping a step from the note.",
        evidence: "Each task suggested from a meeting: added as it was, changed first, or \
                   dismissed and why; and a step left in the notes that they made a task of.",
        length: 2_000,
        needs: Needs::Assistant,
    },
    Spec {
        prompt: Learnable::MailReplies,
        name: "Replies to mail",
        about: "How a reply of yours sounds: how long, how direct, how you begin, sign off, accept and decline.",
        purpose: "Writing a reply to a mail that this person would send as it stands: length, tone, \
                  greeting and sign-off, how direct they are, how they accept, decline or put \
                  something off, how they propose or answer a time, and what a draft puts in that \
                  they leave out.",
        never: "Letting a reply make up a fact, a date, a commitment or a link, or drop the \
                [bracketed] gap that marks something not known. Saying what to answer to anybody: \
                only how it is said.",
        evidence: "The replies they sent, beside the ones that were suggested.",
        length: 2_000,
        needs: Needs::MailWriting,
    },
    Spec {
        prompt: Learnable::DayPlan,
        name: "Planning your day",
        about: "When your sessions, focus time and tasks go in the day, and how much fits in one.",
        purpose: "Putting this person's sessions, focus time and tasks at times they will keep: \
                  when in the day and the week, how long, how much in one day, and what to leave \
                  clear.",
        never: "Deciding what matters to them, or dropping or shrinking a goal: only when and how \
                much. Anything about an event with other people in it.",
        evidence: "What was planned or moved for them: kept, moved by hand, put back, or dismissed \
                   and why.",
        length: 2_000,
        needs: Needs::Assistant,
    },
    Spec {
        prompt: Learnable::WeekPlan,
        name: "Planning your week",
        about: "How much goes in a week\u{2019}s plan, how it is laid out, and what it leaves out.",
        purpose: "Writing the first draft of this person's plan for a week so that it is close to \
                  the one they agree to: how much goes in it, how it is laid out, what it always \
                  has, and what it leaves out.",
        never: "Deciding what matters to them. Marking a plan agreed, or changing one that is.",
        evidence: "The first draft of a week's plan, beside the one they agreed to.",
        length: 2_000,
        needs: Needs::Assistant,
    },
    Spec {
        prompt: Learnable::Suggestions,
        name: "What Jatayu suggests",
        about: "What is worth suggesting to you, and what isn\u{2019}t.",
        purpose: "Choosing what to suggest to this person unasked, in the nightly review and the \
                  runs during the day: which kinds of thing, about what, worded how, and what not \
                  to bring to them.",
        never: "When something is planned, and tasks from meetings: those are learned apart. \
                Leaving out something urgent, or that they asked to be told of.",
        evidence: "Each thing suggested: added as it was, changed first, or dismissed and why.",
        length: 2_000,
        needs: Needs::Assistant,
    },
];

/// The case ids a list of labels names, by [`LearningCase`] order: "c3" is the
/// third. What is not a label of one is passed over.
pub(crate) fn cases_named(labels: &[String], cases: &[LearningCase]) -> Vec<LearningCaseId> {
    let mut out = Vec::new();
    for label in labels {
        let n: Option<usize> = label.trim().trim_start_matches(['c', 'C', '#']).parse().ok();
        if let Some(case) = n.and_then(|n| n.checked_sub(1)).and_then(|n| cases.get(n))
            && !out.contains(&case.id)
        {
            out.push(case.id);
        }
    }
    out
}
