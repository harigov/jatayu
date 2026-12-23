//! How the person took part in a meeting, counted from its transcript: what
//! feedback on their meetings rests on, and the private "For you" line on a
//! meeting's note.
//!
//! Counted only where the transcript can tell the person apart: their words
//! are the microphone track's ([`super::Attribution::Owner`]), so a room
//! where everybody was heard on the one microphone ([`super::Transcript::room`])
//! says nothing about them and gives `None`.

use serde::{Deserialize, Serialize};

use std::collections::{BTreeMap, BTreeSet};

use super::speaking::{outline_at, pace, voiced_in, written_without_spaces};
use super::{Attribution, Segment, Track, Transcript, words};

/// The person's part in one meeting.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TalkStats {
    /// From the first word to the last, rounded to the minute.
    pub minutes: u32,
    /// Voices heard, the person's among them.
    pub speakers: u32,
    /// The person's share of the words spoken, 0 to 1.
    pub your_share: f32,
    pub your_words: u32,
    pub their_words: u32,
    /// Questions the person asked: their sentences ending in a question mark.
    pub your_questions: u32,
    /// Questions everybody else asked.
    pub their_questions: u32,
    /// The person's longest stretch of talking without anybody else
    /// speaking, in minutes, to one decimal place.
    pub longest_minutes: f32,
}

/// Fewest words in all before the counts mean anything.
const MIN_WORDS: u32 = 50;

/// The person's part in `transcript`; `None` for a room, a transcript with no
/// microphone speaker or nobody else in it, or under fifty words in all.
pub fn talk_stats(transcript: &Transcript) -> Option<TalkStats> {
    if transcript.room {
        return None;
    }
    let owner =
        transcript.speakers.iter().find(|s| matches!(s.how, Attribution::Owner)).map(|s| s.key)?;

    let mut segments: Vec<&Segment> = transcript.segments.iter().collect();
    segments.sort_by_key(|s| (s.start_ms, s.end_ms));

    let (mut your_words, mut their_words) = (0u32, 0u32);
    let (mut your_questions, mut their_questions) = (0u32, 0u32);
    let mut voices: BTreeSet<u16> = BTreeSet::new();
    let (mut first, mut last) = (u64::MAX, 0u64);
    // The current run of the owner's segments, and the longest so far.
    let (mut run_start, mut run_end): (Option<u64>, u64) = (None, 0);
    let mut longest_ms = 0u64;
    let mut others = false;

    for seg in segments {
        let words = words::count(&seg.text);
        let questions = questions_in(&seg.text);
        if words == 0 {
            continue;
        }
        voices.insert(seg.speaker);
        first = first.min(seg.start_ms);
        last = last.max(seg.end_ms);
        if seg.speaker == owner {
            your_words += words;
            your_questions += questions;
            let start = *run_start.get_or_insert(seg.start_ms);
            run_end = run_end.max(seg.end_ms);
            longest_ms = longest_ms.max(run_end.saturating_sub(start));
        } else {
            others = true;
            their_words += words;
            their_questions += questions;
            run_start = None;
        }
    }

    let total = your_words + their_words;
    if !others || your_words == 0 || total < MIN_WORDS {
        return None;
    }
    Some(TalkStats {
        minutes: (last.saturating_sub(first) as f64 / 60_000.0).round() as u32,
        speakers: voices.len() as u32,
        your_share: your_words as f32 / total as f32,
        your_words,
        their_words,
        your_questions,
        their_questions,
        longest_minutes: ((longest_ms as f64 / 60_000.0) * 10.0).round() as f32 / 10.0,
    })
}

/// One person's part in a meeting: how much of it they said, and how loud
/// they were while saying it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Voice {
    /// The speaker's key in the transcript.
    pub key: u16,
    /// The speaker's label, as the transcript has it.
    pub name: String,
    /// The person themself.
    #[serde(default)]
    pub you: bool,
    pub words: u32,
    /// Their share of the words spoken, 0 to 1.
    pub share: f32,
    /// `None` when no line of theirs was measured.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub level: Option<VoiceLevel>,
    /// How fast they spoke, in words a minute: the middle of their longer
    /// lines, by length. `None` with too little of them to say, or in a
    /// language written without spaces.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pace: Option<f32>,
}

/// How loud somebody was, over their lines, in dBFS (see [`super::loudness`]).
///
/// Levels are comparable between people who came over the call, roughly, and
/// for the person themself between meetings; never between the person and the
/// others, whose sound was recorded separately and at another gain.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VoiceLevel {
    /// The middle of their lines' levels, each line counted by its length.
    pub median_db: f32,
    /// The tenth percentile: their quiet lines.
    pub low_db: f32,
    /// The ninetieth: their loud ones.
    pub high_db: f32,
    /// How many of their lines were measured: under [`SPREAD_LINES`], how
    /// far apart the two above are says nothing.
    #[serde(default)]
    pub lines: u32,
    /// The person's own usual level, from their other meetings: only on
    /// their own voice, and only with enough meetings to say.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub usual_db: Option<f32>,
}

/// Fewest measured lines before the distance between somebody's quiet and
/// loud ones means anything: one line is always "steady".
pub const SPREAD_LINES: u32 = 5;

/// The least the person must have said, in measured lines, before their level
/// is set against their usual one or counts towards it: one "thanks" at the
/// end of a call says nothing of how loud they were in it.
const USUAL_MS: u64 = 20_000;

impl VoiceLevel {
    /// How far apart their quiet and loud lines are, in dB; `None` with too
    /// few lines to say.
    pub fn spread_db(&self) -> Option<f32> {
        (self.lines >= SPREAD_LINES).then_some(self.high_db - self.low_db)
    }
}

/// Everybody's part in `transcript`, who said most first; empty when the
/// voices cannot be told apart (a room), when only one was heard, or when
/// under [`MIN_WORDS`] words were said in all. `usual_db` is the person's
/// own usual level, put on their voice when that was measured.
pub fn voices(transcript: &Transcript, usual_db: Option<f32>) -> Vec<Voice> {
    if transcript.room {
        return Vec::new();
    }
    // Words, and the level and length of each measured line, per speaker.
    let mut heard: BTreeMap<u16, (u32, Vec<(f32, u64)>)> = BTreeMap::new();
    for seg in &transcript.segments {
        let words = words::count(&seg.text);
        if words == 0 {
            continue;
        }
        let (said, levels) = heard.entry(seg.speaker).or_default();
        *said += words;
        levels.extend(measured(seg));
    }
    let total: u32 = heard.values().map(|(words, _)| words).sum();
    if heard.len() < 2 || total < MIN_WORDS {
        return Vec::new();
    }
    let mut paces = paces(transcript);
    let mut voices: Vec<Voice> = heard
        .into_iter()
        .map(|(key, (words, levels))| {
            let speaker = transcript.speaker(key);
            let you = speaker.is_some_and(|s| matches!(s.how, Attribution::Owner));
            let said_long_enough = length_ms(&levels) >= USUAL_MS;
            let level = level_of(levels).map(|level| VoiceLevel {
                usual_db: usual_db.filter(|_| you && said_long_enough),
                ..level
            });
            Voice {
                key,
                name: speaker.map_or_else(|| "Unknown".to_string(), |s| s.label.clone()),
                you,
                words,
                share: words as f32 / total as f32,
                level,
                pace: paces.remove(&key),
            }
        })
        .collect();
    voices.sort_by(|a, b| b.words.cmp(&a.words).then(a.key.cmp(&b.key)));
    voices
}

/// The person's own level in `transcript`, for working out their usual one;
/// `None` for a room, for a transcript without levels, and when they said
/// too little to go by ([`USUAL_MS`]).
pub fn owner_level_db(transcript: &Transcript) -> Option<f32> {
    owner_levels(transcript).map(|level| level.median_db)
}

/// How loud the person was over their lines, on the terms of
/// [`owner_level_db`].
pub(super) fn owner_levels(transcript: &Transcript) -> Option<VoiceLevel> {
    if transcript.room {
        return None;
    }
    let levels: Vec<(f32, u64)> = transcript
        .segments
        .iter()
        .filter(|seg| !seg.text.trim().is_empty())
        .filter(|seg| {
            transcript.speaker(seg.speaker).is_some_and(|s| matches!(s.how, Attribution::Owner))
        })
        .filter_map(measured)
        .collect();
    if length_ms(&levels) < USUAL_MS {
        return None;
    }
    level_of(levels)
}

/// The middle and the two ends of `levels`; `None` when there are none.
fn level_of(mut levels: Vec<(f32, u64)>) -> Option<VoiceLevel> {
    levels.sort_by(|a, b| a.0.total_cmp(&b.0));
    let median_db = percentile(&levels, 50)?;
    Some(VoiceLevel {
        median_db,
        low_db: percentile(&levels, 10).unwrap_or(median_db),
        high_db: percentile(&levels, 90).unwrap_or(median_db),
        lines: levels.len() as u32,
        usual_db: None,
    })
}

/// Each speaker's pace, all worked out one way so that they can be set side
/// by side: by the outlines when every line has one to be measured against,
/// else by the length of the lines. The person's voice is looked for on the
/// microphone, everybody else's on the computer's sound, where it is theirs
/// only while no other of them has a line.
fn paces(transcript: &Transcript) -> BTreeMap<u16, f32> {
    let owner = transcript.owner().map(|s| s.key);
    let track = |key: u16| if Some(key) == owner { Track::Mic } else { Track::System };
    let lines: Vec<&Segment> =
        transcript.segments.iter().filter(|s| words::count(&s.text) > 0).collect();
    let outlined =
        lines.iter().all(|s| outline_at(transcript, s.start_ms, track(s.speaker)).is_some());

    let mut said: BTreeMap<u16, Vec<(u32, u64)>> = BTreeMap::new();
    for line in &lines {
        let ms = match outline_at(transcript, line.start_ms, track(line.speaker)) {
            Some((outline, offset)) if outlined => {
                let spoken_over = Some(line.speaker) != owner
                    && lines.iter().any(|o| {
                        o.speaker != line.speaker
                            && Some(o.speaker) != owner
                            && o.start_ms < line.end_ms
                            && o.end_ms > line.start_ms
                    });
                if spoken_over {
                    continue;
                }
                voiced_in(outline, offset, line)
            }
            _ => line.end_ms.saturating_sub(line.start_ms),
        };
        said.entry(line.speaker).or_default().push((words::count(&line.text), ms));
    }
    said.into_iter()
        .filter(|(key, _)| {
            let theirs = lines.iter().filter(|s| s.speaker == *key).map(|s| s.text.as_str());
            !written_without_spaces(theirs)
        })
        .filter_map(|(key, said)| Some((key, pace(said.into_iter())?)))
        .collect()
}

/// The person's usual level, from their level in each of their other
/// meetings: the median, or `None` for fewer than three.
pub fn usual_level_db(levels: &[f32]) -> Option<f32> {
    if levels.len() < 3 {
        return None;
    }
    let mut levels: Vec<(f32, u64)> = levels.iter().map(|&db| (db, 1)).collect();
    levels.sort_by(|a, b| a.0.total_cmp(&b.0));
    percentile(&levels, 50)
}

/// A line's level with its length, which is what it counts for. At least a
/// millisecond, so a line a recogniser gave no length still counts.
fn measured(seg: &Segment) -> Option<(f32, u64)> {
    seg.level_db.map(|db| (db, seg.end_ms.saturating_sub(seg.start_ms).max(1)))
}

/// How long the measured lines are, together.
pub(super) fn length_ms(levels: &[(f32, u64)]) -> u64 {
    levels.iter().map(|(_, ms)| ms).sum()
}

/// The value `percent` of the way through the weight of `sorted`, which is
/// `(value, weight)` in order of value; `None` when it is empty. Always one
/// of the values, never a blend of two.
pub(super) fn percentile(sorted: &[(f32, u64)], percent: u64) -> Option<f32> {
    let total: u64 = sorted.iter().map(|(_, w)| w).sum();
    let mut so_far = 0u64;
    sorted
        .iter()
        .find(|(_, w)| {
            so_far += w;
            so_far * 100 >= total * percent
        })
        .map(|(value, _)| *value)
}

/// Sentences ending in a question mark: each run of `?` (or `?!`) counts once.
fn questions_in(text: &str) -> u32 {
    let mut n = 0;
    let mut in_run = false;
    for c in text.chars() {
        match c {
            '?' => {
                if !in_run {
                    n += 1;
                    in_run = true;
                }
            }
            '!' => {}
            _ => in_run = false,
        }
    }
    n
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::meeting::Speaker;
    use crate::meeting::outline::SpeechOutline;
    use crate::meeting::parts::TranscriptPart;
    use jiff::Timestamp;

    fn speaker(key: u16, how: Attribution) -> Speaker {
        Speaker {
            key,
            label: format!("S{key}"),
            email: None,
            voiceprint_id: None,
            how,
            centroid: Vec::new(),
            embedding_model: String::new(),
        }
    }

    fn seg(start_s: u64, end_s: u64, speaker: u16, words: usize, tail: &str) -> Segment {
        let mut text = vec!["word"; words].join(" ");
        text.push_str(tail);
        Segment {
            start_ms: start_s * 1000,
            end_ms: end_s * 1000,
            speaker,
            text,
            level_db: None,
            pitch: None,
        }
    }

    fn transcript(speakers: Vec<Speaker>, segments: Vec<Segment>, room: bool) -> Transcript {
        let now = Timestamp::now();
        Transcript {
            id: crate::id::TranscriptId::new(),
            note_id: crate::id::NoteId::new(),
            recording_id: None,
            language: None,
            backend: "test".into(),
            speakers,
            segments,
            room,
            parts: Vec::new(),
            eloquence: None,
            eloquence_check: None,
            left_out: false,
            created_at: now,
            updated_at: now,
        }
    }

    fn call() -> Vec<Speaker> {
        vec![speaker(0, Attribution::Owner), speaker(1, Attribution::Unknown)]
    }

    #[test]
    fn counts_a_call() {
        let t = transcript(
            call(),
            vec![
                seg(0, 60, 0, 30, "?"),
                seg(60, 120, 0, 10, "."),
                seg(120, 180, 1, 39, "? Really?"),
                seg(180, 240, 0, 20, ""),
            ],
            false,
        );
        let s = talk_stats(&t).unwrap();
        assert_eq!((s.your_words, s.their_words), (60, 40));
        assert!((s.your_share - 0.6).abs() < 1e-6);
        assert_eq!((s.your_questions, s.their_questions), (1, 2));
        assert_eq!(s.longest_minutes, 2.0);
        assert_eq!((s.minutes, s.speakers), (4, 2));
    }

    #[test]
    fn a_room_and_thin_transcripts_say_nothing() {
        let segs = vec![seg(0, 60, 0, 50, ""), seg(60, 120, 1, 50, "")];
        assert!(talk_stats(&transcript(call(), segs.clone(), true)).is_none());
        // Nobody else speaking.
        assert!(talk_stats(&transcript(call(), vec![seg(0, 60, 0, 100, "")], false)).is_none());
        // No owner speaker.
        let none = vec![speaker(0, Attribution::Unknown), speaker(1, Attribution::Unknown)];
        assert!(talk_stats(&transcript(none, segs, false)).is_none());
        // Under fifty words.
        let few = vec![seg(0, 10, 0, 20, ""), seg(10, 20, 1, 29, "")];
        assert!(talk_stats(&transcript(call(), few, false)).is_none());
    }

    fn at(db: f32, segment: Segment) -> Segment {
        Segment { level_db: Some(db), ..segment }
    }

    #[test]
    fn voices_count_words_as_talk_stats_does_most_first() {
        let t = transcript(
            call(),
            vec![seg(0, 60, 0, 20, ""), seg(60, 120, 1, 60, ""), seg(120, 130, 0, 0, "")],
            false,
        );
        let v = voices(&t, None);
        assert_eq!(
            v.iter().map(|v| (v.key, v.words, v.you)).collect::<Vec<_>>(),
            [(1, 60, false), (0, 20, true)]
        );
        assert_eq!(v[1].share, talk_stats(&t).unwrap().your_share);
        assert_eq!(v[1].name, "S0");
        assert!(v[0].level.is_none());
    }

    #[test]
    fn voices_need_two_people_enough_words_and_no_room() {
        let segs = vec![seg(0, 60, 0, 50, ""), seg(60, 120, 1, 50, "")];
        assert!(voices(&transcript(call(), segs, true), None).is_empty());
        let alone = vec![seg(0, 60, 0, 100, "")];
        assert!(voices(&transcript(call(), alone, false), None).is_empty());
        let few = vec![seg(0, 10, 0, 20, ""), seg(10, 20, 1, 29, "")];
        assert!(voices(&transcript(call(), few, false), None).is_empty());
    }

    #[test]
    fn voices_are_heard_when_the_person_said_nothing() {
        let speakers = vec![speaker(1, Attribution::Unknown)];
        let t = transcript(speakers, vec![seg(0, 60, 1, 30, ""), seg(60, 90, 7, 30, "")], false);
        let v = voices(&t, Some(-20.0));
        assert_eq!(v.iter().map(|v| v.name.as_str()).collect::<Vec<_>>(), ["S1", "Unknown"]);
        assert!(v.iter().all(|v| !v.you));
    }

    #[test]
    fn levels_count_each_line_by_its_length() {
        let t = transcript(
            call(),
            vec![
                at(-40.0, seg(0, 3, 0, 10, "")),
                at(-20.0, seg(3, 27, 0, 10, "")),
                at(-10.0, seg(27, 30, 0, 10, "")),
                seg(30, 100, 0, 10, ""),
                at(-30.0, seg(100, 110, 1, 40, "")),
            ],
            false,
        );
        let v = voices(&t, Some(-25.0));
        let you = v.iter().find(|v| v.you).unwrap().level.unwrap();
        assert_eq!((you.low_db, you.median_db, you.high_db), (-40.0, -20.0, -20.0));
        assert_eq!(you.usual_db, Some(-25.0));
        assert_eq!((you.lines, you.spread_db()), (3, None), "too few lines to say");
        assert_eq!(VoiceLevel { lines: 5, ..you }.spread_db(), Some(20.0));
        let other = v.iter().find(|v| !v.you).unwrap().level.unwrap();
        assert_eq!((other.median_db, other.usual_db), (-30.0, None));
        assert_eq!(owner_level_db(&t), Some(-20.0));
        assert_eq!(owner_level_db(&Transcript { room: true, ..t }), None);
    }

    #[test]
    fn a_word_or_two_is_not_set_against_the_usual_level() {
        let t = transcript(
            call(),
            vec![at(-36.0, seg(0, 2, 0, 2, "")), at(-30.0, seg(2, 90, 1, 90, ""))],
            false,
        );
        assert_eq!(owner_level_db(&t), None);
        let v = voices(&t, Some(-24.0));
        let you = v.iter().find(|v| v.you).unwrap().level.unwrap();
        assert_eq!((you.median_db, you.usual_db), (-36.0, None));
    }

    #[test]
    fn text_without_spaces_counts_by_the_character() {
        assert_eq!(words::count("Don't stop, now"), 3);
        assert_eq!(words::count("今日は会議です。"), 7);
        let said = |speaker, text: &str| Segment {
            text: text.into(),
            ..seg(u64::from(speaker), 30, speaker, 0, "")
        };
        let t = transcript(
            call(),
            vec![said(0, &"会議".repeat(45)), said(1, &"はい".repeat(5))],
            false,
        );
        let v = voices(&t, None);
        assert_eq!(v.iter().map(|v| v.words).collect::<Vec<_>>(), [90, 10]);
        assert_eq!(talk_stats(&t).unwrap().your_share, v[0].share);
    }

    #[test]
    fn a_usual_level_takes_three_meetings() {
        assert_eq!(usual_level_db(&[-20.0, -30.0]), None);
        assert_eq!(usual_level_db(&[-20.0, -40.0, -30.0]), Some(-30.0));
    }

    #[test]
    fn everybodys_pace_in_one_answer_is_worked_out_one_way() {
        let mut t = transcript(call(), vec![seg(0, 40, 0, 80, ""), seg(40, 80, 1, 60, "")], false);
        let paces = |t: &Transcript| {
            let mut v = voices(t, None);
            v.sort_by_key(|v| v.key);
            v.iter().map(|v| v.pace).collect::<Vec<_>>()
        };
        assert_eq!(paces(&t), [Some(120.0), Some(90.0)], "by the lines");

        // Both heard for 32 seconds of their 40.
        let heard = |from: u32| SpeechOutline(vec![from * 50, 1_600]);
        t.parts = vec![part(Some(heard(0)), Some(heard(40)))];
        assert_eq!(paces(&t), [Some(150.0), Some(112.5)], "by the voice");

        // Nothing to measure the other by, so neither is measured that way.
        t.parts = vec![part(Some(heard(0)), None)];
        assert_eq!(paces(&t), [Some(120.0), Some(90.0)]);
    }

    #[test]
    fn a_line_two_others_spoke_over_is_nobodys_voice_to_measure() {
        let mut speakers = call();
        speakers.push(speaker(2, Attribution::Unknown));
        let mut t = transcript(
            speakers,
            vec![seg(0, 40, 0, 80, ""), seg(40, 80, 1, 60, ""), seg(50, 90, 2, 60, "")],
            false,
        );
        let voiced = |from: u32, to: u32| SpeechOutline(vec![from * 50, (to - from) * 50]);
        t.parts = vec![part(Some(voiced(0, 40)), Some(voiced(40, 90)))];
        let v = voices(&t, None);
        let pace = |key| v.iter().find(|v| v.key == key).unwrap().pace;
        assert_eq!((pace(0), pace(1), pace(2)), (Some(120.0), None, None));
    }

    fn part(mic: Option<SpeechOutline>, system: Option<SpeechOutline>) -> TranscriptPart {
        TranscriptPart {
            recording_id: None,
            offset_ms: 0,
            started_at: Timestamp::UNIX_EPOCH,
            ended_at: None,
            tz: "UTC".into(),
            is_final: true,
            in_room: false,
            recogniser: String::new(),
            call_app: None,
            machine: None,
            invited: None,
            series: None,
            mic: None,
            mic_speech: mic,
            system_speech: system,
        }
    }
}
