//! What a brief is: which one, its sections and settings, and the digest a
//! kept brief was written from.
//!
//! Records only. `jatayu_assistant::brief` builds the digest from the vault and
//! reads the model's answer; a routine and its runs hold these, so the record model
//! must not depend on any of that.

use jiff::Timestamp;
use jiff::civil::{Date, Time, time};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

use crate::Result;
use crate::id::{CalendarId, EventId, NewsSourceId, StoryId, TaskId, ThreadId, TrackerId};
use crate::news::script::{ScriptSpeaker, is_name};
use crate::task::Priority;

/// How many words a minute of speech is, which is how a podcast's length in
/// minutes becomes the length of its script.
pub const SPOKEN_WORDS_PER_MINUTE: u32 = 150;

/// The most stories a daily podcast is made from, whatever its length: past
/// this the script is a list of headlines, and the digest is longer than the
/// model can use.
pub const PODCAST_MAX_STORIES: usize = 40;

/// The look-ups the prompt says a morning, evening or weekly brief has. The
/// digest is meant to hold what is needed, and a model told no number keeps
/// reading until its turns run out and nothing is written.
pub const BRIEF_LOOK_UPS: u32 = 2;

// ---- what a brief is ------------------------------------------------------

/// Which brief: before the day, at the end of it, for the week -- or the daily
/// podcast, which is not about the day at all.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum BriefKind {
    /// The day ahead, first thing.
    #[default]
    Morning,
    /// How today went, and what tomorrow needs.
    Evening,
    /// Today and the week ahead, on Sunday mornings. On its day it takes the
    /// morning brief's place: see `jatayu_service::scheduler`.
    Weekly,
    /// What arrived in the Feed since the last one, as a script to listen to
    /// -- during exercise, say. Has no sections and takes no other brief's
    /// place: it has its own time, and its own settings in
    /// [`BriefSpec::podcast`].
    Podcast,
}

impl BriefKind {
    pub const ALL: [BriefKind; 4] =
        [BriefKind::Morning, BriefKind::Evening, BriefKind::Weekly, BriefKind::Podcast];

    pub fn as_str(self) -> &'static str {
        match self {
            BriefKind::Morning => "morning",
            BriefKind::Evening => "evening",
            BriefKind::Weekly => "weekly",
            BriefKind::Podcast => "podcast",
        }
    }

    pub fn parse(s: &str) -> Option<BriefKind> {
        match s.trim().to_ascii_lowercase().as_str() {
            "morning" | "day" | "daily" => Some(BriefKind::Morning),
            "evening" | "night" | "nightly" => Some(BriefKind::Evening),
            "weekly" | "week" | "sunday" => Some(BriefKind::Weekly),
            "podcast" | "daily podcast" | "daily-podcast" => Some(BriefKind::Podcast),
            _ => None,
        }
    }

    /// What its routine is called.
    pub fn name(self) -> &'static str {
        match self {
            BriefKind::Morning => "Morning brief",
            BriefKind::Evening => "Evening brief",
            BriefKind::Weekly => "Weekly brief",
            BriefKind::Podcast => "Daily podcast",
        }
    }

    /// When it runs until somebody says otherwise.
    pub fn default_time(self) -> Time {
        match self {
            BriefKind::Morning => time(7, 0, 0, 0),
            BriefKind::Evening => time(20, 0, 0, 0),
            BriefKind::Weekly => time(8, 0, 0, 0),
            // Early: it is made, and then spoken into audio, before somebody
            // goes out for a run.
            BriefKind::Podcast => time(6, 0, 0, 0),
        }
    }

    /// Which days it runs on until somebody says otherwise. Empty is every
    /// day; the weekly brief is Sunday's, and the podcast is daily.
    pub fn default_days(self) -> Vec<crate::routine::Weekday> {
        match self {
            BriefKind::Weekly => vec![crate::routine::Weekday::Sun],
            _ => Vec::new(),
        }
    }

    /// How many days after today the brief looks at: the day itself for the
    /// morning, tomorrow for the evening, the week for the weekly brief.
    pub fn days_ahead(self) -> i64 {
        match self {
            BriefKind::Morning | BriefKind::Podcast => 0,
            BriefKind::Evening => 1,
            BriefKind::Weekly => 7,
        }
    }

    /// How late it may still run. A morning brief made at eleven, for somebody
    /// who opened the laptop late, is still about the day; one made at three
    /// in the afternoon is not.
    pub fn default_grace_minutes(self) -> u32 {
        match self {
            BriefKind::Morning => 4 * 60,
            BriefKind::Evening => 3 * 60,
            BriefKind::Weekly => 6 * 60,
            // What it tells is what arrived since the last one, so a late
            // one is no staler than an early one.
            BriefKind::Podcast => 6 * 60,
        }
    }
}

/// One part of a brief the person can switch on or off and put in order.
///
/// A closed set, because each one is a section of the digest and a paragraph
/// of guidance in the prompt, and a picture in the interface. Anything else a
/// person wants goes in their own paragraph on the routine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum BriefSection {
    /// The meetings and events, and the free time between them.
    Schedule,
    /// Who they are meeting: who each person is, when they last met, what is
    /// open between them.
    People,
    /// What is due, and what is overdue.
    Tasks,
    /// Mail waiting on a reply from them, and replies they are waiting on.
    Mail,
    /// What the weather means for the day.
    Weather,
    /// Where their targets stand.
    Goals,
    /// One short, true, interesting thing connected to a goal.
    Tidbit,
    /// Birthdays, and people overdue a catch-up.
    Occasions,
    /// Unread stories from the Feed worth their time.
    Reading,
    /// How today went -- or, in the weekly brief, how last week went.
    Review,
    /// The week ahead, day by day. The weekly brief's own.
    Week,
    /// One thing to try: the day's feedback, or the look back on one they
    /// tried. Only said when feedback is on and has something to say.
    Growth,
}

impl BriefSection {
    /// The app this section is about, as [`crate::domain::Domain::app`]
    /// names apps: a section about one the person switched off is left out of
    /// every brief (`jatayu_assistant::brief::digest`), as the app is left out of everything else.
    /// `None` for a section every brief may have.
    pub fn app(self) -> Option<&'static str> {
        match self {
            BriefSection::Schedule => Some("calendar"),
            BriefSection::Tasks => Some("todo"),
            BriefSection::Mail => Some("mail"),
            BriefSection::Reading => Some("feed"),
            _ => None,
        }
    }

    pub const ALL: [BriefSection; 12] = [
        BriefSection::Review,
        BriefSection::Week,
        BriefSection::Schedule,
        BriefSection::People,
        BriefSection::Tasks,
        BriefSection::Mail,
        BriefSection::Weather,
        BriefSection::Goals,
        BriefSection::Tidbit,
        BriefSection::Occasions,
        BriefSection::Reading,
        BriefSection::Growth,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            BriefSection::Schedule => "schedule",
            BriefSection::People => "people",
            BriefSection::Tasks => "tasks",
            BriefSection::Mail => "mail",
            BriefSection::Weather => "weather",
            BriefSection::Goals => "goals",
            BriefSection::Tidbit => "tidbit",
            BriefSection::Occasions => "occasions",
            BriefSection::Reading => "reading",
            BriefSection::Review => "review",
            BriefSection::Week => "week",
            BriefSection::Growth => "growth",
        }
    }

    pub fn parse(s: &str) -> Option<BriefSection> {
        let s = s.trim().to_ascii_lowercase();
        BriefSection::ALL.into_iter().find(|section| section.as_str() == s)
    }

    /// Whether this section belongs in `kind` at all. In the morning there is
    /// nothing yet to review, and only the weekly brief has a week ahead. The
    /// daily podcast is made from the Feed and has none of them.
    pub fn offered(self, kind: BriefKind) -> bool {
        if kind == BriefKind::Podcast {
            return false;
        }
        match self {
            BriefSection::Review => kind != BriefKind::Morning,
            BriefSection::Week => kind == BriefKind::Weekly,
            _ => true,
        }
    }

    /// The heading the model is asked to use, so the same section reads the
    /// same every day.
    pub fn title(self, kind: BriefKind) -> &'static str {
        let evening = kind == BriefKind::Evening;
        let weekly = kind == BriefKind::Weekly;
        match self {
            BriefSection::Schedule if weekly => "Today",
            BriefSection::People if weekly => "Who you'll see this week",
            BriefSection::Tasks if weekly => "Due this week",
            BriefSection::Weather if weekly => "The week's weather",
            BriefSection::Goals if weekly => "Goals this week",
            BriefSection::Review if weekly => "Last week",
            BriefSection::Week => "The week ahead",
            BriefSection::Schedule if evening => "Tomorrow",
            BriefSection::Schedule => "Your day",
            BriefSection::People if evening => "Who you're seeing tomorrow",
            BriefSection::People => "Who you're meeting",
            BriefSection::Tasks if evening => "Due tomorrow",
            BriefSection::Tasks => "Due today",
            BriefSection::Mail => "Waiting on you",
            BriefSection::Weather if evening => "Tomorrow's weather",
            BriefSection::Weather => "Weather",
            BriefSection::Goals => "Goals",
            BriefSection::Tidbit => "Something to know",
            BriefSection::Occasions => "People to remember",
            BriefSection::Reading => "Worth reading",
            BriefSection::Review => "How today went",
            BriefSection::Growth => "One thing to try",
        }
    }

    /// What a brief of `kind` covers until somebody changes it, in order.
    pub fn defaults(kind: BriefKind) -> Vec<BriefSection> {
        use BriefSection::*;
        match kind {
            BriefKind::Morning => {
                vec![
                    Schedule, People, Tasks, Mail, Weather, Goals, Growth, Occasions, Tidbit,
                    Reading,
                ]
            }
            BriefKind::Evening => vec![Review, Schedule, People, Tasks, Mail, Weather, Goals],
            BriefKind::Weekly => {
                vec![
                    Review, Week, Schedule, Tasks, People, Goals, Growth, Weather, Occasions, Mail,
                    Tidbit,
                ]
            }
            BriefKind::Podcast => Vec::new(),
        }
    }

    /// The paragraph of the prompt that says what a good version of this
    /// section is. The heart of the brief: change these to change what it
    /// says.
    ///
    /// Each is short and does one job. The page already draws the lists, and
    /// a small model given a long paragraph writes a long section, so these
    /// say what to pick and leave the facts to the digest.
    pub fn guidance(self, kind: BriefKind) -> &'static str {
        let evening = kind == BriefKind::Evening;
        let weekly = kind == BriefKind::Weekly;
        match self {
            BriefSection::Week => {
                "Only the days that matter, a sentence each: a deadline, a trip, a heavy day, a \
                 clash the digest lists. Then the one to three outcomes that would make it a good \
                 week."
            }
            BriefSection::Schedule if weekly => {
                "Today's events that matter, in one or two sentences."
            }
            BriefSection::People if weekly => {
                "At most three people worth preparing for, with the day and what is open with \
                 them. Say so when it is their turn to be replied to."
            }
            BriefSection::Tasks if weekly => {
                "What is due this week that matters, each with its own day, and the one or two \
                 overdue items worth deciding."
            }
            BriefSection::Weather if weekly => "One sentence, only if it changes a plan.",
            BriefSection::Goals if weekly => {
                "The one or two goals that matter most to them -- a goal's notes may give it as a \
                 priority; go by that -- and the step this week that would move each. Name the \
                 step, and never how long it has been since the last one."
            }
            BriefSection::Review if weekly => {
                "Two or three sentences: what got done, what slipped, and where the time went by \
                 area or which targets were met, when the digest says."
            }
            BriefSection::Schedule if evening => {
                "What is still to come tonight, then tomorrow's events that matter, in time order, \
                 and what to prepare or bring because of them."
            }
            BriefSection::Schedule => {
                "The events that matter, in time order, the time in bold; fold the routine ones \
                 into a count and keep the list to four sentences at most. Then any clash the \
                 digest lists."
            }
            BriefSection::People => {
                "Only somebody worth preparing for: what was left open with them and the one thing \
                 to have in mind. Say so when it is their turn to be replied to. Skip anybody the \
                 digest says nothing about beyond a name."
            }
            BriefSection::Tasks if evening => {
                "What is due tomorrow that matters, then the one or two still-open items to settle: \
                 tomorrow, later, or drop it."
            }
            BriefSection::Tasks => {
                "What is due today that matters, then what is due in the next days that needs a \
                 start now. Of what is overdue, the number and the one or two to decide, never the \
                 whole list."
            }
            BriefSection::Mail => {
                "Only the replies they owe, the most pressing first: who, what they asked and by \
                 when -- and say so when it is somebody they are about to meet, or when a time \
                 that was asked for is taken. Then at most one nudge to somebody who owes them an \
                 answer."
            }
            BriefSection::Weather => "One sentence, only on what it changes: a coat, an umbrella.",
            BriefSection::Goals => {
                "One target short of its pace and how to catch up, or nothing. Never remark on a \
                 limit that was passed."
            }
            BriefSection::Tidbit => {
                "One short, useful idea for one of their goals that you are confident is true. No \
                 statistics, figures, dates, quotes or named studies. A different goal from the \
                 last brief's."
            }
            BriefSection::Occasions => {
                "Birthdays coming and who is overdue a catch-up, with one small way to reach out."
            }
            BriefSection::Reading => {
                "Two unread stories at most, by their own titles, each with why it matters to them."
            }
            BriefSection::Review => {
                "What got done, what slipped and the one decision it needs (tomorrow, later, or \
                 drop it). Warm, and never a judgement."
            }
            BriefSection::Growth => {
                "The one piece of feedback or look-back question the digest gives, in two sentences \
                 at most, and nothing it does not say."
            }
        }
    }
}

/// How long a brief is. A brief is short by definition; this is how short.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum BriefLength {
    /// About a minute and a half to hear.
    Short,
    /// About three and a half minutes.
    #[default]
    Standard,
    /// About seven minutes. Still under ten, which is the ceiling.
    Long,
}

impl BriefLength {
    pub const ALL: [BriefLength; 3] =
        [BriefLength::Short, BriefLength::Standard, BriefLength::Long];

    pub fn as_str(self) -> &'static str {
        match self {
            BriefLength::Short => "short",
            BriefLength::Standard => "standard",
            BriefLength::Long => "long",
        }
    }

    /// The most words the written brief may run to, and the spoken one as
    /// well. One number a kind, because a small model keeps a single number
    /// and loses a range: an evening has less to say than a morning, and a
    /// week more.
    pub fn max_words(self, kind: BriefKind) -> u32 {
        match (self, kind) {
            (BriefLength::Short, BriefKind::Evening) => 130,
            (BriefLength::Short, BriefKind::Weekly) => 220,
            (BriefLength::Short, _) => 150,
            (BriefLength::Standard, BriefKind::Evening) => 220,
            (BriefLength::Standard, BriefKind::Weekly) => 320,
            (BriefLength::Standard, _) => 250,
            (BriefLength::Long, BriefKind::Evening) => 400,
            (BriefLength::Long, BriefKind::Weekly) => 600,
            (BriefLength::Long, _) => 450,
        }
    }

    /// The most sections under the bottom line. A brief with a heading for
    /// every section asked for is long however short each one is.
    pub fn max_sections(self, kind: BriefKind) -> usize {
        let base = match self {
            BriefLength::Short => 2,
            BriefLength::Standard => 3,
            BriefLength::Long => 6,
        };
        if kind == BriefKind::Weekly { base + 1 } else { base }
    }
}

/// What a brief routine is set to: which brief, what it covers in what order,
/// and how long it is. Held on the routine's kind.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct BriefSpec {
    pub brief: BriefKind,
    /// In the order they appear. A section that has nothing worth saying on a
    /// given day is left out of that day's brief.
    #[serde(default)]
    pub sections: Vec<BriefSection>,
    #[serde(default)]
    pub length: BriefLength,
    /// The daily podcast's own: what it is made from and how long it runs.
    /// Only on a [`BriefKind::Podcast`] brief.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub podcast: Option<PodcastBrief>,
}

/// What the daily podcast is made from. See `docs/plans/podcasts.md`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct PodcastBrief {
    /// The Feed's sources it covers -- shows, feeds, newsletters. Empty is
    /// every source followed.
    #[serde(default)]
    pub sources: Vec<NewsSourceId>,
    /// About how long it runs, in minutes.
    #[serde(default = "PodcastBrief::default_minutes")]
    pub minutes: u32,
    /// Who says it. One narrator today -- empty, or one speaker -- and the
    /// script is plain paragraphs; with more, it is a conversation, a line per
    /// turn. See [`crate::news::script`].
    #[serde(default)]
    pub speakers: Vec<ScriptSpeaker>,
}

impl PodcastBrief {
    /// The shortest and longest a podcast may be asked to run. Under five
    /// minutes it is a brief of its own, and an hour is the longest the model
    /// can be trusted to hold a script to.
    pub const MIN_MINUTES: u32 = 5;
    pub const MAX_MINUTES: u32 = 60;

    /// The most voices in one script: past four nobody can tell who is talking.
    pub const MAX_SPEAKERS: usize = 4;

    fn default_minutes() -> u32 {
        15
    }

    /// About how many words the script runs to.
    pub fn words(&self) -> u32 {
        self.minutes.clamp(Self::MIN_MINUTES, Self::MAX_MINUTES) * SPOKEN_WORDS_PER_MINUTE
    }

    /// How many stories fit: about one a minute, which is a hundred and fifty
    /// words each -- enough to say what a story says and why it matters.
    pub fn story_budget(&self) -> usize {
        (self.minutes.clamp(Self::MIN_MINUTES, Self::MAX_MINUTES) as usize).min(PODCAST_MAX_STORIES)
    }

    /// Whether the script is a conversation rather than one narrator.
    pub fn conversational(&self) -> bool {
        self.speakers.len() > 1
    }

    /// The same, made acceptable: the length held between the shortest and
    /// longest, a source or a speaker named twice kept once. What a command
    /// that is handed one does before it validates, so a slider that overshot
    /// by a minute is not an error.
    pub fn tidied(mut self) -> Self {
        self.minutes = self.minutes.clamp(Self::MIN_MINUTES, Self::MAX_MINUTES);
        let mut seen = HashSet::new();
        self.sources.retain(|id| seen.insert(*id));
        let mut named = HashSet::new();
        for speaker in &mut self.speakers {
            speaker.id = speaker.id.trim().to_string();
            speaker.name = speaker.name.trim().to_string();
        }
        self.speakers.retain(|s| !s.id.is_empty() && named.insert(s.id.to_lowercase()));
        self
    }

    pub fn validate(&self) -> Result<()> {
        if !(Self::MIN_MINUTES..=Self::MAX_MINUTES).contains(&self.minutes) {
            return Err(crate::Error::Invalid(format!(
                "the daily podcast runs between {} and {} minutes, not {}",
                Self::MIN_MINUTES,
                Self::MAX_MINUTES,
                self.minutes
            )));
        }
        let mut sources = HashSet::new();
        if !self.sources.iter().all(|id| sources.insert(*id)) {
            return Err(crate::Error::Invalid("a source is in the daily podcast twice".into()));
        }
        if self.speakers.len() > Self::MAX_SPEAKERS {
            return Err(crate::Error::Invalid(format!(
                "the daily podcast has at most {} speakers",
                Self::MAX_SPEAKERS
            )));
        }
        let (mut named, mut labels) = (HashSet::new(), HashSet::new());
        for speaker in &self.speakers {
            let id = speaker.id.trim();
            // What a line of the script is headed by -- its name, or its id
            // when it has none -- has to be a name the script's reader takes
            // for one, or the line is read as something said, and its
            // heading is spoken aloud.
            if !is_name(id) || (!speaker.name.trim().is_empty() && !is_name(&speaker.name)) {
                return Err(crate::Error::Invalid(format!(
                    "a speaker is written under a name of one word, or up to three that each \
                     begin with a capital, of letters, digits, hyphens and apostrophes, \
                     starting with a letter and at most 24 characters: \"{id}\" is not one"
                )));
            }
            let label =
                speaker.called().to_lowercase().split_whitespace().collect::<Vec<_>>().join("-");
            if !named.insert(id.to_lowercase()) || !labels.insert(label) {
                return Err(crate::Error::Invalid(format!(
                    "\"{id}\" speaks twice in the daily podcast; each speaker is listed once"
                )));
            }
        }
        Ok(())
    }
}

impl Default for PodcastBrief {
    fn default() -> Self {
        Self { sources: Vec::new(), minutes: Self::default_minutes(), speakers: Vec::new() }
    }
}

impl BriefSpec {
    pub fn new(brief: BriefKind) -> Self {
        // A week's limit is its own (`BriefLength::max_words`), so it starts
        // at the same setting as a day's.
        let length = BriefLength::default();
        // The podcast has no sections of its own: it is made from the Feed,
        // and its settings are what it covers and how long it runs.
        let podcast = (brief == BriefKind::Podcast).then(PodcastBrief::default);
        Self { brief, sections: BriefSection::defaults(brief), length, podcast }
    }

    pub fn validate(&self) -> Result<()> {
        if self.brief == BriefKind::Podcast {
            return self.validate_podcast();
        }
        if self.podcast.is_some() {
            return Err(crate::Error::Invalid(
                "only the daily podcast has podcast settings".into(),
            ));
        }
        if self.sections.is_empty() {
            return Err(crate::Error::Invalid(
                "a brief needs at least one section to cover".into(),
            ));
        }
        let mut seen = HashSet::new();
        for section in &self.sections {
            if !seen.insert(*section) {
                return Err(crate::Error::Invalid(format!(
                    "\"{}\" is in the brief twice",
                    section.title(self.brief)
                )));
            }
            if !section.offered(self.brief) {
                return Err(crate::Error::Invalid(format!(
                    "the {} has no \"{}\"",
                    self.brief.name().to_lowercase(),
                    section.title(self.brief)
                )));
            }
        }
        Ok(())
    }

    /// The daily podcast is the one brief with nothing to cover and something
    /// to be made from: no sections, and settings that say what and how long.
    fn validate_podcast(&self) -> Result<()> {
        if !self.sections.is_empty() {
            return Err(crate::Error::Invalid(
                "the daily podcast has no sections: it is made from the Feed".into(),
            ));
        }
        match &self.podcast {
            Some(podcast) => podcast.validate(),
            None => Err(crate::Error::Invalid(
                "the daily podcast needs its settings: what it is made from and how long it \
                 runs"
                    .into(),
            )),
        }
    }

    pub fn covers(&self, section: BriefSection) -> bool {
        self.sections.contains(&section)
    }
}

/// A brief, as kept on the run that wrote it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Brief {
    pub kind: BriefKind,
    /// The day it was made on, in the person's zone.
    pub day: Date,
    /// The shape of the day, in one sentence.
    pub headline: String,
    /// The written brief, a section at a time, in the order written.
    #[serde(default)]
    pub parts: Vec<BriefPart>,
    /// The same brief, written to be heard.
    #[serde(default)]
    pub spoken: String,
    /// The daily podcast: who says what. `None` for every other brief.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub script: Option<crate::news::script::Script>,
    /// The daily podcast, rendered: its audio file under `Feed/Daily`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audio: Option<crate::id::FileId>,
    /// What it was written from: what the interface draws the pictures from.
    pub digest: BriefDigest,
}

impl Brief {
    /// The written brief as one Markdown document, for the chat and the
    /// email: the headline, then each section under its heading.
    pub fn markdown(&self) -> String {
        let mut out = String::new();
        if !self.headline.trim().is_empty() {
            out.push_str("# ");
            out.push_str(self.headline.trim());
            out.push_str("\n\n");
        }
        for part in &self.parts {
            if !part.title.trim().is_empty() {
                out.push_str("## ");
                out.push_str(part.title.trim());
                out.push_str("\n\n");
            }
            if !part.body.trim().is_empty() {
                out.push_str(part.body.trim());
                out.push_str("\n\n");
            }
        }
        out.trim_end().to_string()
    }
}

/// One section of a written brief.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct BriefPart {
    /// Which section this is, when the model said so. `None` for a paragraph
    /// before the first heading, or a heading it made up.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub section: Option<BriefSection>,
    pub title: String,
    /// Markdown.
    pub body: String,
}

// ---- the digest -----------------------------------------------------------

/// What a brief is written from, kept with it so the interface can draw from
/// the same facts the words were written from.
///
/// Every list is capped -- see `jatayu_assistant::brief::MAX_ITEMS` -- and every field defaults, so a
/// brief kept by an older build still reads.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", default)]
pub struct BriefDigest {
    pub kind: BriefKind,
    /// Today, in the person's zone.
    pub day: Option<Date>,
    /// The day the schedule, people, tasks and weather are about: today in
    /// the morning and the weekly brief, tomorrow in the evening.
    pub ahead: Option<Date>,
    /// The weekly brief's last day: it looks from `day` to here.
    pub until: Option<Date>,
    /// The weekly brief's days after today, one each.
    pub week: Vec<BriefDay>,
    /// The person's zone, as an IANA name.
    pub zone: String,
    pub made_at: Option<Timestamp>,
    pub first_name: String,
    pub sections: Vec<BriefSection>,
    pub events: Vec<BriefEvent>,
    /// Time they set aside for themselves that day.
    pub blocks: Vec<BriefBlock>,
    /// Gaps of `jatayu_assistant::brief::MIN_FREE_MINUTES` or more between eight and eight.
    pub free: Vec<FreeStretch>,
    pub people: Vec<BriefPerson>,
    pub due: Vec<BriefTask>,
    pub overdue: Vec<BriefTask>,
    /// All of them, not just the ones listed.
    pub overdue_count: u32,
    /// Finished today, for the evening's review.
    pub done: Vec<BriefTask>,
    /// The meetings today that have happened, for the evening's review.
    pub met: Vec<String>,
    /// Today's Karma so far, for the evening's review.
    pub karma_today: Option<i32>,
    /// The meeting notes finished today, for the evening's review: the
    /// meeting's title and the note's id, so the review can read one to find
    /// what the meeting left them to do -- the digest holds only the titles of
    /// the meetings, which say nothing about that.
    pub meeting_notes: Vec<String>,
    /// The weekly brief's: where last week's time went, by area, as lines --
    /// "Work: 31 h actual (35 h planned)", "Fun: nothing". Rendered as plain
    /// lines and not drawn by the interface.
    pub areas_last_week: Vec<String>,
    /// The weekly brief's: for each active goal, how it stands -- when it was
    /// last touched, what is open, done and due, and the projects under it.
    /// Plain lines, not drawn by the interface.
    pub goal_progress: Vec<String>,
    /// The weekly brief's: tasks due in the last seven days that are still
    /// open, with how late and what for. The finished ones are in
    /// [`BriefDigest::done`]; these are what "what slipped" is asked about.
    pub slipped: Vec<String>,
    /// Time-sensitive tasks due within the week or already overdue, one line
    /// each -- "File taxes: Due in 3 days" -- soonest first. Deadlines nobody
    /// can move, so the brief leads with them.
    pub time_sensitive: Vec<String>,
    pub mail: Vec<BriefThread>,
    /// Unread Priority and Important threads, across the accounts read.
    pub unread_important: u32,
    pub weather: Option<BriefWeather>,
    pub goals: Vec<BriefGoal>,
    /// The person's active goals by name, which a tidbit is about.
    pub active_goals: Vec<String>,
    pub occasions: Vec<BriefOccasion>,
    pub stories: Vec<BriefStory>,
    /// Feedback for the day, when it is on and has something to say.
    pub growth: Option<BriefGrowth>,
    /// The plans they agreed to for the time the brief is about, the longest
    /// view first, as `jatayu_assistant::dream::plan_for_run` words them. Context for
    /// the whole brief rather than a section, and not kept with it: the plan
    /// is a page of its own.
    #[serde(skip)]
    pub plans: Vec<String>,
    /// The start of each listed task's notes, where the detail that matters
    /// often is. Like the fields below it, read by the model and not kept:
    /// the task has its own page.
    #[serde(skip)]
    pub task_notes: HashMap<TaskId, String>,
    /// Listed tasks that have an estimate and no time set aside for them.
    #[serde(skip)]
    pub unplanned: HashSet<TaskId>,
    /// The morning's and evening's: what is due in the few days after
    /// [`BriefDigest::ahead`].
    #[serde(skip)]
    pub coming: Vec<BriefTask>,
    /// The day each overdue task was due, listed or not, without the time-sensitive
    /// ones: [`BriefDigest::overdue`] is cut, and what is counted must not be.
    #[serde(skip)]
    pub overdue_days: Vec<Date>,
    /// How many more are due than [`BriefDigest::due`] lists.
    #[serde(skip)]
    pub due_more: u32,
    /// What each thread in [`BriefDigest::mail`] says.
    #[serde(skip)]
    pub mail_facts: HashMap<ThreadId, BriefThreadFacts>,
    /// How many more wait on the person than [`BriefDigest::mail`] lists.
    #[serde(skip)]
    pub mail_more: u32,
    /// The evening's: what is still on the calendar for tonight.
    #[serde(skip)]
    pub tonight: Vec<BriefEvent>,
    /// The weekly brief's: events that overlap in the days after today.
    #[serde(skip)]
    pub week_clashes: Vec<String>,
    /// The daily podcast's: what it is made from. `None` for every other brief.
    pub podcast: Option<PodcastDigest>,
    /// The last brief's headline and tidbit, so today's does not repeat it.
    pub previous: Option<String>,
    /// Why a section the person asked for has nothing in it: no location set
    /// for the weather, no mail account the assistant may read. For the
    /// interface; the model is told too, so it does not apologise for it.
    pub gaps: Vec<String>,
}

/// What a waiting thread says, so that whose turn it is and whether it is
/// still open can be told without reading the mail.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BriefThreadFacts {
    /// The start of the newest message's own words: theirs when the person is
    /// to reply, the person's when they are waiting.
    pub said: String,
    /// A later message the other way, between the same two, in another
    /// thread: a question is often answered under a new subject.
    pub later: Option<BriefLaterMail>,
    /// The times a message to the person names, each with what is on their
    /// calendar then: whether a time suits is worked out here, since a model
    /// told a chief executive to confirm one in the middle of a site visit.
    pub times: Vec<String>,
}

/// See [`BriefThreadFacts::later`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BriefLaterMail {
    pub subject: String,
    pub at: Timestamp,
    pub said: String,
}

/// The facts the growth section is written from: today's note, or else the
/// look back that is due, and in the weekly brief the week's theme.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct BriefGrowth {
    /// Today's note, still waiting for an answer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<BriefGrowthNote>,
    /// With no note, the oldest look back that is due.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub look_back: Option<BriefLookBack>,
    /// The week's theme; the weekly brief only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub week_theme: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct BriefGrowthNote {
    pub theme: String,
    pub observation: String,
    pub suggestion: String,
    /// Who or what it is about, in words; empty when it is about none.
    #[serde(default)]
    pub about: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct BriefLookBack {
    pub suggestion: String,
    /// The day they said they would try it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub since: Option<Date>,
    #[serde(default)]
    pub about: String,
}

/// One event on the calendar.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct BriefEvent {
    pub id: EventId,
    pub calendar_id: CalendarId,
    pub title: String,
    pub start: Timestamp,
    pub end: Timestamp,
    #[serde(default)]
    pub all_day: bool,
    #[serde(default)]
    pub location: String,
    /// The calendar's own colour, for the timeline.
    #[serde(default)]
    pub color: String,
    #[serde(default)]
    pub calendar: String,
    /// Everybody on it but the person, by name where there is one.
    #[serde(default)]
    pub guests: Vec<String>,
    #[serde(default)]
    pub organizer: String,
    /// Whether it holds the time. A "free" event is drawn faintly.
    #[serde(default)]
    pub busy: bool,
    /// Whether it has a video call link.
    #[serde(default)]
    pub video: bool,
    /// Whether it overlaps another busy event.
    #[serde(default)]
    pub clash: bool,
}

/// Time the person set aside.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct BriefBlock {
    pub title: String,
    pub start: Timestamp,
    pub end: Timestamp,
    /// The goal or area it is for, by name.
    #[serde(default)]
    pub purpose: String,
}

/// A stretch of the day with nothing in it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct FreeStretch {
    pub start: Timestamp,
    pub end: Timestamp,
    pub minutes: u32,
}

/// Somebody the person is meeting, and what is known about them.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", default)]
pub struct BriefPerson {
    pub name: String,
    pub email: String,
    /// The meetings they are on, by title, in time order.
    pub meetings: Vec<String>,
    /// When the first of those starts.
    pub next_at: Option<Timestamp>,
    /// From their card on the Contacts shelf, when they have one.
    pub relationship: String,
    pub company: String,
    pub circle: String,
    pub last_contact: Option<Date>,
    /// The most recent meeting note with them.
    pub last_note: Option<BriefNoteRef>,
    /// Whether a thread from them is waiting on a reply.
    pub waiting_on_you: bool,
}

/// A meeting note, named and quoted.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct BriefNoteRef {
    pub title: String,
    pub day: Date,
    #[serde(default)]
    pub excerpt: String,
}

/// A task, as a brief mentions it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct BriefTask {
    pub id: TaskId,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub due: Option<Date>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub due_time: Option<Time>,
    #[serde(default)]
    pub priority: Priority,
    /// The goal or area it is for, by name.
    #[serde(default)]
    pub purpose: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub estimate_minutes: Option<u32>,
    /// A deadline nobody can move; the interface marks it, and the prompt
    /// lists it under its own heading rather than under what is due.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub time_sensitive: bool,
}

/// A mail thread worth a line.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct BriefThread {
    pub thread_id: ThreadId,
    pub subject: String,
    /// Who it is from, or who it is waiting on.
    pub with: String,
    pub waiting: MailWaiting,
    /// How long it has waited from.
    pub since: Timestamp,
}

/// Which way a thread is waiting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum MailWaiting {
    /// On a reply from the person.
    OnYou,
    /// On a reply to the person: worth a nudge.
    OnThem,
    /// Unread, and filed Priority or Important.
    Unread,
}

/// The weather where the person lives, for the day the brief is about.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", default)]
pub struct BriefWeather {
    pub place: String,
    /// "°C", "°F".
    pub temperature_unit: String,
    pub wind_unit: String,
    pub precipitation_unit: String,
    /// Right now, for the morning; absent for tomorrow's.
    pub now: Option<f64>,
    pub now_condition: String,
    pub condition: String,
    pub high: Option<f64>,
    pub low: Option<f64>,
    pub rain_chance: Option<i64>,
    pub rain: Option<f64>,
    pub wind: Option<f64>,
    pub gusts: Option<f64>,
    /// Local times, `07:12`.
    pub sunrise: String,
    pub sunset: String,
    /// The weekly brief's days after today. Empty for the others.
    pub outlook: Vec<BriefWeatherDay>,
}

/// One day of a week's forecast.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", default)]
pub struct BriefWeatherDay {
    pub date: String,
    pub condition: String,
    pub high: Option<f64>,
    pub low: Option<f64>,
    pub rain_chance: Option<i64>,
}

/// One day of the week ahead, for the weekly brief.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", default)]
pub struct BriefDay {
    pub date: Option<Date>,
    /// Timed, busy events, and the minutes they take.
    pub meetings: u32,
    pub minutes: u32,
    /// All-day events: a trip, a holiday.
    pub all_day: Vec<String>,
    /// The day's timed events in order, at most `jatayu_assistant::brief::MAX_DAY_EVENTS`.
    pub events: Vec<BriefDayEvent>,
    /// Titles of the tasks due that day.
    pub due: Vec<String>,
}

/// An event on a day of the week ahead.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct BriefDayEvent {
    pub title: String,
    pub start: Timestamp,
    pub end: Timestamp,
    /// How many people besides the person are on it.
    #[serde(default)]
    pub guests: u32,
    #[serde(default)]
    pub location: String,
    #[serde(default)]
    pub color: String,
}

/// Where one of the person's targets stands.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct BriefGoal {
    pub tracker_id: TrackerId,
    pub name: String,
    #[serde(default)]
    pub color: String,
    #[serde(default)]
    pub icon: String,
    /// The target in words: "at least 3 days a week".
    pub target: String,
    pub value: f64,
    /// The minimum, or for a limit the maximum.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub aim: Option<f64>,
    /// Whether it is a limit rather than something to reach.
    #[serde(default)]
    pub limit: bool,
    pub from: Date,
    pub to: Date,
    /// "short", "within" or "over".
    pub standing: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on_pace: Option<f64>,
    /// A measured number with its unit and what it is made of, for the text a
    /// brief is written from: "142 wpm, 6 meetings". Not part of what is kept.
    #[serde(skip)]
    pub so_far: Option<String>,
}

/// A birthday coming, or somebody overdue a catch-up.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct BriefOccasion {
    pub name: String,
    pub what: OccasionKind,
    /// The birthday's day; absent for a catch-up.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub date: Option<Date>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_contact: Option<Date>,
    /// For a catch-up, how many days past due.
    #[serde(default)]
    pub days_over: i64,
    #[serde(default)]
    pub circle: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum OccasionKind {
    Birthday,
    CatchUp,
}

/// An unread story.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct BriefStory {
    pub story_id: StoryId,
    pub title: String,
    pub source: String,
    #[serde(default)]
    pub url: String,
    pub published_at: Timestamp,
    #[serde(default)]
    pub summary: String,
}

/// What a daily podcast is made from: the stories that arrived since the last
/// one, newest first, each with what it says. Kept with the brief so the
/// interface can say what was covered, and so the next podcast leaves it out.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", default)]
pub struct PodcastDigest {
    /// About how long it runs, in minutes, and the words that comes to.
    pub minutes: u32,
    pub words: u32,
    /// How far back it looked for arrivals: a little before the last podcast
    /// was made, or a day before this one.
    pub since: Option<Timestamp>,
    /// Who says it. Empty is one narrator.
    pub speakers: Vec<ScriptSpeaker>,
    /// What it covers, the ones with something to say first.
    pub stories: Vec<PodcastStory>,
    /// The sources those stories are from, by name, in the order they come.
    pub sources: Vec<String>,
    /// How many more arrived than fit.
    pub left_out: u32,
    /// How many were already read or heard, and so left out.
    pub heard_already: u32,
}

/// One story a podcast may tell, and what it says.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct PodcastStory {
    pub story_id: StoryId,
    pub title: String,
    /// The show, the feed, the newsletter.
    pub source: String,
    /// Never said aloud; for the interface.
    #[serde(default)]
    pub url: String,
    pub published_at: Timestamp,
    /// A podcast episode, not an article.
    #[serde(default)]
    pub episode: bool,
    /// What it says, as plain text cut to a length. Empty when all that is
    /// known is its title.
    #[serde(default)]
    pub excerpt: String,
    /// Where the excerpt is from.
    #[serde(default)]
    pub from: ExcerptFrom,
}

/// Where what a story says was read from, which is how much of it was.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum ExcerptFrom {
    /// An episode's article, written from its transcript: all of what was said.
    Transcript,
    /// The article itself, or what the feed carried of it.
    Article,
    /// A newsletter issue, from Mail.
    Newsletter,
    /// Only the feed's short summary, or an episode's show notes.
    Summary,
    /// Nothing but the title.
    #[default]
    Title,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_spec_refuses_duplicates_and_the_mornings_review() {
        let mut spec = BriefSpec::new(BriefKind::Morning);
        assert!(spec.validate().is_ok());
        spec.sections.push(BriefSection::Schedule);
        assert!(spec.validate().is_err());
        spec.sections = vec![BriefSection::Review];
        assert!(spec.validate().is_err());
        spec.sections = Vec::new();
        assert!(spec.validate().is_err());
        assert!(BriefSpec::new(BriefKind::Evening).validate().is_ok());
    }

    #[test]
    fn every_section_round_trips_its_id() {
        for section in BriefSection::ALL {
            assert_eq!(BriefSection::parse(section.as_str()), Some(section));
            let json = serde_json::to_string(&section).unwrap();
            assert_eq!(json, format!("\"{}\"", section.as_str()));
        }
    }

    #[test]
    fn the_section_guidance_is_judgement_first_and_capped() {
        let morning = BriefKind::Morning;
        let schedule = BriefSection::Schedule.guidance(morning);
        assert!(schedule.contains("keep the list to four sentences at most"), "{schedule}");
        assert!(schedule.contains("fold the routine ones"));
        assert!(BriefSection::Tasks.guidance(morning).contains("never the whole list"));
        assert!(BriefSection::Mail.guidance(morning).contains("somebody they are about to meet"));
        assert!(BriefSection::Mail.guidance(morning).contains("Only the replies they owe"));
        assert!(BriefSection::People.guidance(morning).contains("their turn to be replied to"));
        // The tidbit is an idea, not a fact: a model with no web invents facts.
        let tidbit = BriefSection::Tidbit.guidance(morning);
        assert!(tidbit.contains("statistics, figures, dates, quotes or named studies"), "{tidbit}");
        assert!(!tidbit.contains("fact"), "{tidbit}");
        // The weekly brief asks for the week's outcomes, the goals that matter
        // most, and where the time went.
        assert!(BriefSection::Week.guidance(BriefKind::Weekly).contains("one to three outcomes"));
        let goals = BriefSection::Goals.guidance(BriefKind::Weekly);
        assert!(goals.contains("priority; go by that"), "{goals}");
        assert!(goals.contains("the step this week that would move each"), "{goals}");
        let review = BriefSection::Review.guidance(BriefKind::Weekly);
        assert!(review.contains("where the time went by"), "{review}");
        assert!(review.contains("which targets were met"), "{review}");
        // The evening settles what slipped.
        assert!(
            BriefSection::Review
                .guidance(BriefKind::Evening)
                .contains("tomorrow, later, or drop it")
        );
        // Every section of every kind still has guidance, and none is long.
        for kind in [BriefKind::Morning, BriefKind::Evening, BriefKind::Weekly] {
            for section in BriefSection::ALL.into_iter().filter(|s| s.offered(kind)) {
                let n = section.guidance(kind).len();
                assert!((40..320).contains(&n), "{section:?} in {kind:?}: {n}");
            }
        }
    }

    #[test]
    fn a_brief_as_it_comes_is_short_whatever_its_kind() {
        for kind in [BriefKind::Morning, BriefKind::Evening, BriefKind::Weekly] {
            let spec = BriefSpec::new(kind);
            assert_eq!(spec.length, BriefLength::Standard, "{kind:?}");
            assert!(spec.length.max_words(kind) <= 320, "{kind:?}");
            assert!(spec.length.max_sections(kind) <= 4, "{kind:?}");
            assert!(BriefLength::Short.max_words(kind) < spec.length.max_words(kind));
            assert!(BriefLength::Long.max_words(kind) > spec.length.max_words(kind));
        }
    }

    #[test]
    fn the_daily_podcast_is_a_brief_with_no_sections_of_its_own() {
        let spec = BriefSpec::new(BriefKind::Podcast);
        assert!(spec.sections.is_empty());
        assert_eq!(spec.podcast, Some(PodcastBrief::default()));
        assert_eq!(PodcastBrief::default().minutes, 15);
        assert!(spec.validate().is_ok());
        assert_eq!(BriefKind::Podcast.name(), "Daily podcast");
        assert_eq!(BriefKind::Podcast.as_str(), "podcast");
        assert_eq!(BriefKind::parse("Podcast"), Some(BriefKind::Podcast));
        assert_eq!(BriefKind::parse("daily podcast"), Some(BriefKind::Podcast));
        assert_eq!(BriefKind::parse("daily"), Some(BriefKind::Morning), "unchanged");
        assert!(BriefKind::ALL.contains(&BriefKind::Podcast));
        // Not a morning brief's: its own time, every day, and no section fits it.
        assert_eq!(BriefKind::Podcast.default_time(), time(6, 0, 0, 0));
        assert!(BriefKind::Podcast.default_days().is_empty());
        assert!(BriefSection::ALL.iter().all(|s| !s.offered(BriefKind::Podcast)));
        let json = serde_json::to_string(&BriefKind::Podcast).unwrap();
        assert_eq!(json, "\"podcast\"");
    }

    #[test]
    fn a_podcasts_settings_are_checked() {
        let with = |f: &dyn Fn(&mut PodcastBrief)| {
            let mut spec = BriefSpec::new(BriefKind::Podcast);
            f(spec.podcast.as_mut().unwrap());
            spec.validate()
        };
        assert!(with(&|p| p.minutes = 5).is_ok());
        assert!(with(&|p| p.minutes = 60).is_ok());
        assert!(with(&|p| p.minutes = 4).is_err());
        assert!(with(&|p| p.minutes = 61).is_err());
        let source = NewsSourceId::new();
        assert!(with(&|p| p.sources = vec![source]).is_ok());
        assert!(with(&|p| p.sources = vec![source, source]).is_err());
        let maya = ScriptSpeaker::new("maya", "Maya");
        assert!(with(&|p| p.speakers = vec![maya.clone(), ScriptSpeaker::new("Leo", "")]).is_ok());
        assert!(
            with(&|p| p.speakers = vec![maya.clone(), ScriptSpeaker::new("MAYA", "")]).is_err()
        );
        assert!(with(&|p| p.speakers = vec![ScriptSpeaker::new("", "")]).is_err());
        assert!(with(&|p| p.speakers = vec![ScriptSpeaker::new("ma:ya", "")]).is_err());
        // Exactly what the script's reader takes for a name: a second word
        // with no capital, a word that starts with a digit, a long one, are
        // not, and a heading that is not one would be spoken aloud.
        let named = |id: &str, name: &str| {
            with(&|p| {
                p.speakers = vec![ScriptSpeaker::new(id, name), ScriptSpeaker::new("Leo", "")]
            })
        };
        assert!(named("dj-kim", "DJ Kim").is_ok());
        assert!(named("dj kim", "").is_err());
        assert!(named("kim", "dj kim").is_err());
        assert!(named("9lives", "").is_err());
        assert!(named("Kim", "9 Lives").is_err());
        assert!(named("Kim", &"x".repeat(25)).is_err());
        assert!(named("host", "Leo").is_err(), "two speakers under one name");
        assert!(
            with(&|p| p.speakers = vec![ScriptSpeaker::new("a", "one two three four")]).is_err()
        );
        assert!(
            with(&|p| {
                p.speakers = (0..5).map(|n| ScriptSpeaker::new(format!("s{n}"), "")).collect();
            })
            .is_err()
        );

        // No sections of its own, and it must have its settings.
        let mut spec = BriefSpec::new(BriefKind::Podcast);
        spec.sections = vec![BriefSection::Schedule];
        assert!(spec.validate().is_err());
        let mut spec = BriefSpec::new(BriefKind::Podcast);
        spec.podcast = None;
        assert!(spec.validate().is_err());
        // And nobody else has them.
        let mut morning = BriefSpec::new(BriefKind::Morning);
        morning.podcast = Some(PodcastBrief::default());
        assert!(morning.validate().is_err());
    }

    #[test]
    fn tidying_a_podcasts_settings_holds_the_length_and_drops_repeats() {
        let source = NewsSourceId::new();
        let tidy = PodcastBrief {
            sources: vec![source, source],
            minutes: 400,
            speakers: vec![
                ScriptSpeaker::new(" maya ", ""),
                ScriptSpeaker::new("Maya", ""),
                ScriptSpeaker::new("", ""),
            ],
        }
        .tidied();
        assert_eq!(tidy.minutes, 60);
        assert_eq!(tidy.sources, vec![source]);
        assert_eq!(tidy.speakers.len(), 1);
        assert_eq!(tidy.speakers[0].id, "maya");
        assert!(tidy.validate().is_ok());
        assert_eq!(PodcastBrief { minutes: 1, ..Default::default() }.tidied().minutes, 5);
        assert_eq!(PodcastBrief::default().words(), 2_250);
        assert_eq!(PodcastBrief { minutes: 60, ..Default::default() }.story_budget(), 40);
        assert_eq!(PodcastBrief { minutes: 10, ..Default::default() }.story_budget(), 10);
    }
}
