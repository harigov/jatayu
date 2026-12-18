//! Mind: mood, meditation, pain and injuries, and the two-week check-ins.
//!
//! The check-in questions, answer choices and bands are the published PHQ-9
//! and GAD-7 wording, kept here so the Mind page, the summary command and the
//! assistant's `mind` tool all read the same text and the same cut-offs. A
//! check-in is a screening, never a diagnosis: [`DISCLAIMER`] travels beside
//! every score, and a PHQ-9 whose ninth question was answered above zero is
//! flagged `needs_support` so the caller can show [`SUPPORT_LINES`] before the
//! score.

use super::training::Muscle;
use crate::id::HealthEntryId;
use jiff::Timestamp;
use jiff::civil::Date;
use serde::{Deserialize, Serialize};

/// Beside every check-in score, everywhere it is shown.
pub const DISCLAIMER: &str = "A screening, not a diagnosis.";

/// Shown at once when a PHQ-9's ninth question is above zero, before the
/// score.
pub const SUPPORT_LINES: [&str; 4] = [
    "If you're thinking about hurting yourself, you deserve support now.",
    "In the US, call or text 988.",
    "Elsewhere, findahelpline.com lists free, confidential lines.",
    "If you're in danger, call your local emergency number.",
];

/// The question both check-ins ask before their list.
pub const PHQ9_PROMPT: &str =
    "Over the last 2 weeks, how often have you been bothered by any of the following problems?";
pub const GAD7_PROMPT: &str =
    "Over the last 2 weeks, how often have you been bothered by the following problems?";

pub const PHQ9_QUESTIONS: [&str; 9] = [
    "Little interest or pleasure in doing things",
    "Feeling down, depressed, or hopeless",
    "Trouble falling or staying asleep, or sleeping too much",
    "Feeling tired or having little energy",
    "Poor appetite or overeating",
    "Feeling bad about yourself — or that you are a failure or have let yourself or your family down",
    "Trouble concentrating on things, such as reading the newspaper or watching television",
    "Moving or speaking so slowly that other people could have noticed? Or the opposite — being so fidgety or restless that you have been moving around a lot more than usual",
    "Thoughts that you would be better off dead or of hurting yourself in some way",
];

pub const GAD7_QUESTIONS: [&str; 7] = [
    "Feeling nervous, anxious, or on edge",
    "Not being able to stop or control worrying",
    "Worrying too much about different things",
    "Trouble relaxing",
    "Being so restless that it is hard to sit still",
    "Becoming easily annoyed or irritable",
    "Feeling afraid as if something awful might happen",
];

/// The four answers, in order, with their scores.
pub const ANSWER_CHOICES: [(&str, u8); 4] = [
    ("Not at all", 0),
    ("Several days", 1),
    ("More than half the days", 2),
    ("Nearly every day", 3),
];

/// Which two-week screening a check-in is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum Instrument {
    Phq9,
    Gad7,
}

impl Instrument {
    /// Every instrument, in the order lists and due checks use.
    pub const ALL: [Instrument; 2] = [Instrument::Phq9, Instrument::Gad7];

    /// The camelCase word serde uses.
    pub fn key(self) -> &'static str {
        match self {
            Instrument::Phq9 => "phq9",
            Instrument::Gad7 => "gad7",
        }
    }

    /// The name a person reads.
    pub fn label(self) -> &'static str {
        match self {
            Instrument::Phq9 => "PHQ-9",
            Instrument::Gad7 => "GAD-7",
        }
    }

    /// The sentence printed above its questions.
    pub fn prompt(self) -> &'static str {
        match self {
            Instrument::Phq9 => PHQ9_PROMPT,
            Instrument::Gad7 => GAD7_PROMPT,
        }
    }

    pub fn questions(self) -> &'static [&'static str] {
        match self {
            Instrument::Phq9 => &PHQ9_QUESTIONS,
            Instrument::Gad7 => &GAD7_QUESTIONS,
        }
    }

    pub fn answer_count(self) -> usize {
        match self {
            Instrument::Phq9 => 9,
            Instrument::Gad7 => 7,
        }
    }

    pub fn max_score(self) -> u8 {
        match self {
            Instrument::Phq9 => 27,
            Instrument::Gad7 => 21,
        }
    }

    /// The score the answers add up to; never trusted from a stored field.
    /// Answers that were never checked cannot overflow it.
    pub fn score(self, answers: &[u8]) -> u8 {
        let sum: u32 = answers.iter().map(|&a| u32::from(a)).sum();
        u8::try_from(sum).unwrap_or(u8::MAX)
    }

    /// The band a score falls in, in the published cut-offs.
    pub fn band(self, score: u8) -> &'static str {
        match (self, score) {
            (Instrument::Phq9, 0..=4) | (Instrument::Gad7, 0..=4) => "minimal",
            (Instrument::Phq9, 5..=9) | (Instrument::Gad7, 5..=9) => "mild",
            (Instrument::Phq9, 10..=14) | (Instrument::Gad7, 10..=14) => "moderate",
            (Instrument::Phq9, 15..=19) => "moderately severe",
            (Instrument::Phq9, _) => "severe",
            (Instrument::Gad7, _) => "severe",
        }
    }

    /// A PHQ-9 whose ninth question is above zero needs care shown at once.
    pub fn needs_support(self, answers: &[u8]) -> bool {
        self == Instrument::Phq9 && answers.get(8).is_some_and(|&answer| answer > 0)
    }
}

/// Which side of the body a pain or injury is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum Side {
    Left,
    Right,
    #[default]
    Both,
    Centre,
}

impl Side {
    pub const ALL: [Side; 4] = [Side::Left, Side::Right, Side::Both, Side::Centre];

    pub fn key(self) -> &'static str {
        match self {
            Side::Left => "left",
            Side::Right => "right",
            Side::Both => "both",
            Side::Centre => "centre",
        }
    }
}

/// A part of the body: the seventeen training muscles first, in
/// [`Muscle::ALL`]'s order, then the other regions. Phase 6's body mesh files
/// them by this order, so it must not move.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum BodyRegion {
    Abdominals,
    Abductors,
    Adductors,
    Biceps,
    Calves,
    Chest,
    Forearms,
    Glutes,
    Hamstrings,
    Lats,
    LowerBack,
    MiddleBack,
    Neck,
    Quadriceps,
    Shoulders,
    Traps,
    Triceps,
    Head,
    Hand,
    Foot,
    Elbow,
    Wrist,
    Knee,
    Ankle,
    Hip,
}

impl BodyRegion {
    pub const ALL: [BodyRegion; 25] = [
        BodyRegion::Abdominals,
        BodyRegion::Abductors,
        BodyRegion::Adductors,
        BodyRegion::Biceps,
        BodyRegion::Calves,
        BodyRegion::Chest,
        BodyRegion::Forearms,
        BodyRegion::Glutes,
        BodyRegion::Hamstrings,
        BodyRegion::Lats,
        BodyRegion::LowerBack,
        BodyRegion::MiddleBack,
        BodyRegion::Neck,
        BodyRegion::Quadriceps,
        BodyRegion::Shoulders,
        BodyRegion::Traps,
        BodyRegion::Triceps,
        BodyRegion::Head,
        BodyRegion::Hand,
        BodyRegion::Foot,
        BodyRegion::Elbow,
        BodyRegion::Wrist,
        BodyRegion::Knee,
        BodyRegion::Ankle,
        BodyRegion::Hip,
    ];

    /// The camelCase word serde uses.
    pub fn key(self) -> &'static str {
        match self {
            BodyRegion::Abdominals => "abdominals",
            BodyRegion::Abductors => "abductors",
            BodyRegion::Adductors => "adductors",
            BodyRegion::Biceps => "biceps",
            BodyRegion::Calves => "calves",
            BodyRegion::Chest => "chest",
            BodyRegion::Forearms => "forearms",
            BodyRegion::Glutes => "glutes",
            BodyRegion::Hamstrings => "hamstrings",
            BodyRegion::Lats => "lats",
            BodyRegion::LowerBack => "lowerBack",
            BodyRegion::MiddleBack => "middleBack",
            BodyRegion::Neck => "neck",
            BodyRegion::Quadriceps => "quadriceps",
            BodyRegion::Shoulders => "shoulders",
            BodyRegion::Traps => "traps",
            BodyRegion::Triceps => "triceps",
            BodyRegion::Head => "head",
            BodyRegion::Hand => "hand",
            BodyRegion::Foot => "foot",
            BodyRegion::Elbow => "elbow",
            BodyRegion::Wrist => "wrist",
            BodyRegion::Knee => "knee",
            BodyRegion::Ankle => "ankle",
            BodyRegion::Hip => "hip",
        }
    }

    /// Plain words for a person reading a list or a prompt.
    pub fn label(self) -> &'static str {
        match self {
            BodyRegion::Abdominals => "abdominals",
            BodyRegion::Abductors => "abductors",
            BodyRegion::Adductors => "adductors",
            BodyRegion::Biceps => "biceps",
            BodyRegion::Calves => "calves",
            BodyRegion::Chest => "chest",
            BodyRegion::Forearms => "forearms",
            BodyRegion::Glutes => "glutes",
            BodyRegion::Hamstrings => "hamstrings",
            BodyRegion::Lats => "lats",
            BodyRegion::LowerBack => "lower back",
            BodyRegion::MiddleBack => "middle back",
            BodyRegion::Neck => "neck",
            BodyRegion::Quadriceps => "quadriceps",
            BodyRegion::Shoulders => "shoulders",
            BodyRegion::Traps => "traps",
            BodyRegion::Triceps => "triceps",
            BodyRegion::Head => "head",
            BodyRegion::Hand => "hand",
            BodyRegion::Foot => "foot",
            BodyRegion::Elbow => "elbow",
            BodyRegion::Wrist => "wrist",
            BodyRegion::Knee => "knee",
            BodyRegion::Ankle => "ankle",
            BodyRegion::Hip => "hip",
        }
    }

    /// The region a training muscle maps to: its own, by name.
    pub fn from_muscle(muscle: Muscle) -> BodyRegion {
        match muscle {
            Muscle::Abdominals => BodyRegion::Abdominals,
            Muscle::Abductors => BodyRegion::Abductors,
            Muscle::Adductors => BodyRegion::Adductors,
            Muscle::Biceps => BodyRegion::Biceps,
            Muscle::Calves => BodyRegion::Calves,
            Muscle::Chest => BodyRegion::Chest,
            Muscle::Forearms => BodyRegion::Forearms,
            Muscle::Glutes => BodyRegion::Glutes,
            Muscle::Hamstrings => BodyRegion::Hamstrings,
            Muscle::Lats => BodyRegion::Lats,
            Muscle::LowerBack => BodyRegion::LowerBack,
            Muscle::MiddleBack => BodyRegion::MiddleBack,
            Muscle::Neck => BodyRegion::Neck,
            Muscle::Quadriceps => BodyRegion::Quadriceps,
            Muscle::Shoulders => BodyRegion::Shoulders,
            Muscle::Traps => BodyRegion::Traps,
            Muscle::Triceps => BodyRegion::Triceps,
        }
    }
}

/// One entry in Mind: a mood, a check-in, a pain or an injury.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct HealthEntry {
    pub id: HealthEntryId,
    pub at: Timestamp,
    #[serde(default)]
    pub offset_min: i16,
    pub kind: EntryKind,
    #[serde(default)]
    pub note: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum EntryKind {
    /// Apple's scale: -3 very unpleasant .. 3 very pleasant.
    Mood {
        valence: i8,
        #[serde(default)]
        feelings: Vec<String>,
        #[serde(default)]
        about: Vec<String>,
        #[serde(default)]
        momentary: bool,
    },
    Checkin {
        instrument: Instrument,
        answers: Vec<u8>,
        score: u8,
        #[serde(default)]
        needs_support: bool,
    },
    Pain {
        region: BodyRegion,
        #[serde(default)]
        side: Side,
        intensity: u8,
        #[serde(default)]
        quality: String,
    },
    Injury {
        region: BodyRegion,
        #[serde(default)]
        side: Side,
        name: String,
        since: Date,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        healed: Option<Date>,
        #[serde(default)]
        avoid_loading: bool,
    },
}

impl HealthEntry {
    /// The word the command filter and the UI use for this kind.
    pub fn kind_key(&self) -> &'static str {
        match &self.kind {
            EntryKind::Mood { .. } => "mood",
            EntryKind::Checkin { .. } => "checkin",
            EntryKind::Pain { .. } => "pain",
            EntryKind::Injury { .. } => "injury",
        }
    }

    /// What is out of range in this entry, if anything: a mood outside -3..=3,
    /// a check-in with the wrong number of answers or one above 3, a pain
    /// above 10, an injury healed before it began. The vault refuses these on
    /// save; an import checks them with this.
    pub fn out_of_range(&self) -> Option<&'static str> {
        match &self.kind {
            EntryKind::Mood { valence, .. } if !(-3..=3).contains(valence) => {
                Some("a mood runs from -3 to 3")
            }
            EntryKind::Checkin { instrument, answers, .. }
                if answers.len() != instrument.answer_count() =>
            {
                Some("a check-in has the wrong number of answers")
            }
            EntryKind::Checkin { answers, .. } if answers.iter().any(|a| *a > 3) => {
                Some("each check-in answer is 0 to 3")
            }
            EntryKind::Pain { intensity, .. } if *intensity > 10 => {
                Some("pain intensity runs from 0 to 10")
            }
            EntryKind::Injury { since, healed: Some(healed), .. } if healed < since => {
                Some("an injury cannot heal before it began")
            }
            _ => None,
        }
    }

    /// Recompute what a check-in derives from its answers, so a record read
    /// back never carries an untrusted score or safety flag.
    pub fn recompute(&mut self) {
        if let EntryKind::Checkin { instrument, answers, score, needs_support } = &mut self.kind {
            *score = instrument.score(answers);
            *needs_support = instrument.needs_support(answers);
        }
    }

    /// True when a PHQ-9 check-in's ninth question was answered above zero.
    pub fn needs_support(&self) -> bool {
        match &self.kind {
            EntryKind::Checkin { instrument, answers, .. } => instrument.needs_support(answers),
            _ => false,
        }
    }
}

/// Mind's settings: whether two-week check-ins are wanted at all. They are
/// off until the person turns them on, and no reminder is ever sent for them.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct MindSettings {
    #[serde(default)]
    pub checkins: bool,
}

/// How many days between check-ins of the same kind.
pub const CHECKIN_EVERY_DAYS: i64 = 14;

/// Whether a check-in of `instrument` is due: only when check-ins are on,
/// and at least fourteen days after its last one, or at once when there was
/// none. A check-in dated in the future is not due yet.
pub fn checkin_due(
    settings: &MindSettings,
    _instrument: Instrument,
    last: Option<Timestamp>,
    now: Timestamp,
) -> bool {
    if !settings.checkins {
        return false;
    }
    match last {
        None => true,
        Some(last) => {
            let since = now.as_second().saturating_sub(last.as_second());
            since >= CHECKIN_EVERY_DAYS * 86_400
        }
    }
}

/// One day of meditation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct MindfulDay {
    pub date: Date,
    pub minutes: f64,
    #[serde(default)]
    pub sessions: u32,
}

/// One day of moods: the mean of their valences and how many entries.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct MoodDay {
    pub date: Date,
    pub mean: f64,
    pub count: u32,
}

/// The latest check-in of one instrument, with its band and the safety flag.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct LatestCheckin {
    pub id: HealthEntryId,
    pub at: Timestamp,
    pub instrument: Instrument,
    pub score: u8,
    pub band: String,
    pub needs_support: bool,
}

/// The Mind page's summary over a range of local days.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct MindSummary {
    pub from: Date,
    pub to: Date,
    #[serde(default)]
    pub mindful_by_day: Vec<MindfulDay>,
    /// Days in a row with any mindful minutes, ending today or yesterday.
    pub streak: u32,
    /// Meditation sessions in the range.
    pub sessions: u32,
    #[serde(default)]
    pub mood_by_day: Vec<MoodDay>,
    #[serde(default)]
    pub latest_checkins: Vec<LatestCheckin>,
    /// Which check-ins are due now, in [`Instrument::ALL`] order.
    #[serde(default)]
    pub due: Vec<Instrument>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::health::training::Muscle;

    #[test]
    fn body_region_order_is_the_muscles_then_the_rest_for_the_body_mesh() {
        let expected: Vec<&str> = vec![
            "abdominals",
            "abductors",
            "adductors",
            "biceps",
            "calves",
            "chest",
            "forearms",
            "glutes",
            "hamstrings",
            "lats",
            "lowerBack",
            "middleBack",
            "neck",
            "quadriceps",
            "shoulders",
            "traps",
            "triceps",
            "head",
            "hand",
            "foot",
            "elbow",
            "wrist",
            "knee",
            "ankle",
            "hip",
        ];
        let got: Vec<&str> = BodyRegion::ALL.iter().map(|r| r.key()).collect();
        assert_eq!(got, expected);
        for (i, region) in BodyRegion::ALL.iter().enumerate() {
            assert_eq!(*region as usize, i, "discriminant order matches ALL");
        }
    }

    #[test]
    fn every_muscle_maps_to_the_region_of_the_same_name_in_the_same_slot() {
        for (i, muscle) in Muscle::ALL.iter().enumerate() {
            let region = BodyRegion::from_muscle(*muscle);
            assert_eq!(region, BodyRegion::ALL[i], "{muscle:?}");
            assert_eq!(
                region.key(),
                muscle
                    .key()
                    .replace("lower_back", "lowerBack")
                    .replace("middle_back", "middleBack")
            );
        }
    }

    #[test]
    fn bands_follow_the_published_cut_offs() {
        for (score, band) in [
            (0, "minimal"),
            (4, "minimal"),
            (5, "mild"),
            (9, "mild"),
            (10, "moderate"),
            (14, "moderate"),
            (15, "moderately severe"),
            (19, "moderately severe"),
            (20, "severe"),
            (27, "severe"),
        ] {
            assert_eq!(Instrument::Phq9.band(score), band, "PHQ-9 {score}");
        }
        for (score, band) in [
            (0, "minimal"),
            (4, "minimal"),
            (5, "mild"),
            (9, "mild"),
            (10, "moderate"),
            (14, "moderate"),
            (15, "severe"),
            (21, "severe"),
        ] {
            assert_eq!(Instrument::Gad7.band(score), band, "GAD-7 {score}");
        }
    }

    #[test]
    fn only_a_phq9_ninth_answer_above_zero_needs_support() {
        let mut answers = vec![0; 9];
        assert!(!Instrument::Phq9.needs_support(&answers));
        answers[8] = 1;
        assert!(Instrument::Phq9.needs_support(&answers));
        assert!(!Instrument::Gad7.needs_support(&[3; 7]));
    }

    #[test]
    fn a_checkin_is_due_when_on_and_fourteen_days_past_the_last() {
        let now = Timestamp::from_second(1_800_000_000).unwrap();
        let on = MindSettings { checkins: true };
        let off = MindSettings::default();
        assert!(checkin_due(&on, Instrument::Phq9, None, now));
        assert!(!checkin_due(&off, Instrument::Phq9, None, now));
        let thirteen = Timestamp::from_second(now.as_second() - 13 * 86_400).unwrap();
        let fourteen = Timestamp::from_second(now.as_second() - 14 * 86_400).unwrap();
        assert!(!checkin_due(&on, Instrument::Phq9, Some(thirteen), now));
        assert!(checkin_due(&on, Instrument::Phq9, Some(fourteen), now));
        let future = Timestamp::from_second(now.as_second() + 3600).unwrap();
        assert!(!checkin_due(&on, Instrument::Phq9, Some(future), now));
    }

    #[test]
    fn the_prompts_and_support_lines_are_the_published_text() {
        assert_eq!(PHQ9_QUESTIONS.len(), 9);
        assert_eq!(GAD7_QUESTIONS.len(), 7);
        assert_eq!(DISCLAIMER, "A screening, not a diagnosis.");
        assert_eq!(
            SUPPORT_LINES[0],
            "If you're thinking about hurting yourself, you deserve support now."
        );
        assert_eq!(SUPPORT_LINES[1], "In the US, call or text 988.");
        assert_eq!(
            SUPPORT_LINES[2],
            "Elsewhere, findahelpline.com lists free, confidential lines."
        );
        assert_eq!(SUPPORT_LINES[3], "If you're in danger, call your local emergency number.");
    }
}
