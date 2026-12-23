//! How the owner spoke in a meeting, worked out from its transcript: an
//! observation of it, by a pure function, holding nothing that is not on the
//! transcript.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::eloquence::{self, Eloquence};
use super::outline::SpeechOutline;
use super::parts::{MicHeard, TranscriptPart};
use super::pitch::PitchHistogram;
use super::{Segment, Track, Transcript, people, talk, words};
use crate::measure::{
    self, Circumstance, Observation, ObservedValue, Origin, Projection, context,
    eloquence as scores, meetings,
};

/// The version of what is below. Raise it when a number would come out
/// different, and past meetings are worked out again.
pub const PROJECTOR: u32 = 1;

/// How pace was worked out: words over the time there was a voice, or over
/// the length of the lines for a meeting whose outline was not kept.
pub const PACE_VOICED: &str = "voiced.1";
pub const PACE_LINES: &str = "lines.1";

/// The other ways there are of working a number out.
pub const LOUDNESS_METHOD: &str = "speech.1";
const PITCH_METHOD: &str = "autocorr.1";
const SHARE_METHOD: &str = "words.1";

/// How little of the owner says nothing about how they spoke.
const MIN_WORDS: u32 = 150;
const MIN_VOICED_MS: u64 = 60_000;

/// Gaps no longer than this are part of the voice around them; longer ones,
/// up to [`PAUSE_MAX_MS`], are pauses.
const BRIDGE_MS: u64 = 200;
const PAUSE_MAX_MS: u64 = 2_000;

/// A shorter line's pace is mostly where the recogniser cut it, and this
/// little of them all says nothing.
const PACE_LINE_MS: u64 = 3_000;
const PACE_MIN_MS: u64 = 30_000;

/// Frames with a pitch before the spread of them means anything: ten seconds.
const PITCH_MIN_FRAMES: u32 = 500;

/// Words before a voice counts as somebody in the meeting.
const HEARD_WORDS: u32 = 20;

/// What saving `transcript` does to its observation.
pub fn project(transcript: &Transcript) -> Projection {
    if transcript.left_out {
        return Projection::Clear;
    }
    // Nobody knows whether a transcript with no parts is the finished one.
    if transcript.parts.is_empty() || transcript.parts.iter().any(|p| !p.is_final) {
        return Projection::Leave;
    }
    match observe(transcript) {
        Ok(observation) => Projection::Write(Box::new(observation)),
        Err(_) => Projection::Clear,
    }
}

/// Why [`project`] would write no figures for `transcript`, in a sentence its
/// owner can act on; `None` when it would write them.
pub fn why_none(transcript: &Transcript) -> Option<String> {
    if transcript.left_out {
        return Some("You left this meeting out.".into());
    }
    if transcript.parts.iter().any(|p| !p.is_final) {
        return Some("Its notes are still being written.".into());
    }
    if transcript.parts.is_empty() {
        return Some("It has not been worked out yet.".into());
    }
    Some(match observe(transcript).err()? {
        Short::Room => "The microphone heard everybody in the room, and your voice was not told \
                        apart."
            .into(),
        Short::Unsure => "Nobody else was invited and no call was heard, so a meeting in a room \
                          cannot be told from you alone."
            .into(),
        Short::Nobody => "You were not heard in it.".into(),
        Short::Words(n) => format!("You said {n} words: {MIN_WORDS} are needed."),
        Short::Voice(ms) => {
            format!("You spoke for {} seconds: {} are needed.", ms / 1000, MIN_VOICED_MS / 1000)
        }
    })
}

/// `transcript` as a window is sent it: without what was kept from the sound,
/// which nothing there draws, without a score of other lines than these, and
/// without one the owner has yet to rate for themselves, `trusted` being the
/// way of scoring they trust.
pub fn for_interface(mut transcript: Transcript, trusted: Option<&str>) -> Transcript {
    let stale = |e: &Eloquence| e.judged_from != eloquence::judged_from(&transcript);
    if eloquence::held_back(&transcript, trusted)
        || transcript.eloquence.as_ref().is_some_and(stale)
    {
        transcript.eloquence = None;
    }
    if let Some(check) = &mut transcript.eloquence_check {
        check.again = None;
    }
    for part in &mut transcript.parts {
        part.mic_speech = None;
        part.system_speech = None;
    }
    for line in &mut transcript.segments {
        line.pitch = None;
    }
    for speaker in &mut transcript.speakers {
        speaker.centroid = Vec::new();
    }
    transcript
}

/// Why there is not enough of the owner to say anything.
enum Short {
    Room,
    /// Everything was heard on the microphone and nothing says it was a call:
    /// a memo, or a room full of people under the owner's name.
    Unsure,
    Nobody,
    Words(u32),
    Voice(u64),
}

/// A line of the owner's, with how long there was a voice in it.
struct Said<'a> {
    line: &'a Segment,
    words: u32,
    ms: u64,
}

fn observe(t: &Transcript) -> Result<Observation, Short> {
    // The voices on the microphone could not be told apart, so that a line
    // under the owner's name may be anybody's. A room whose voices were is
    // not marked so, and is measured.
    if t.room {
        return Err(Short::Room);
    }
    let owner = t.owner().ok_or(Short::Nobody)?.key;
    if whose_is_unsure(t, owner) {
        return Err(Short::Unsure);
    }
    let mut lines: Vec<&Segment> =
        t.segments.iter().filter(|s| s.speaker == owner && words::count(&s.text) > 0).collect();
    lines.sort_by_key(|s| (s.start_ms, s.end_ms));
    let word_count: u32 = lines.iter().map(|s| words::count(&s.text)).sum();
    if word_count < MIN_WORDS {
        return Err(Short::Words(word_count));
    }

    // One way for the whole meeting: by the outline only when every line has
    // one to be measured against.
    let outlined = lines.iter().all(|s| outline_at(t, s.start_ms, Track::Mic).is_some());
    let said: Vec<Said<'_>> = lines
        .iter()
        .map(|&line| Said {
            line,
            words: words::count(&line.text),
            ms: match outline_at(t, line.start_ms, Track::Mic).filter(|_| outlined) {
                Some((outline, offset)) => voiced_in(outline, offset, line),
                None => line.end_ms.saturating_sub(line.start_ms),
            },
        })
        .collect();
    let voiced_ms: u64 = said.iter().map(|s| s.ms).sum();
    if voiced_ms < MIN_VOICED_MS {
        return Err(Short::Voice(voiced_ms));
    }
    let timed = if outlined { PACE_VOICED } else { PACE_LINES };

    let mut values = Values::default();
    if !written_without_spaces(said.iter().map(|s| s.line.text.as_str()))
        && let Some(wpm) = pace(said.iter().map(|s| (s.words, s.ms)))
    {
        values.put(meetings::PACE, f64::from(wpm), timed);
    }
    values.put(meetings::MINUTES, voiced_ms as f64 / 60_000.0, timed);
    if let Some(percent) = pauses(t, owner) {
        values.put(meetings::PAUSES, percent, PACE_VOICED);
    }
    if let Some(level) = talk::owner_levels(t) {
        values.put(meetings::LOUDNESS, f64::from(level.median_db), LOUDNESS_METHOD);
        if let Some(spread) = level.spread_db() {
            values.put(meetings::LOUDNESS_RANGE, f64::from(spread), LOUDNESS_METHOD);
        }
    }
    if let Some(semitones) = pitch_range(said.iter().filter_map(|s| s.line.pitch.as_ref())) {
        values.put(meetings::PITCH_RANGE, semitones, PITCH_METHOD);
    }
    let theirs: u32 =
        t.segments.iter().filter(|s| s.speaker != owner).map(|s| words::count(&s.text)).sum();
    if theirs > 0 {
        let share = 100.0 * f64::from(word_count) / f64::from(word_count + theirs);
        values.put(meetings::SHARE, share, SHARE_METHOD);
    }
    // Kept whether or not the scores are trusted: `Vault::measured` answers
    // only those that are, and trusting them later must not leave gaps.
    if let Some(score) = &t.eloquence
        && score.judged_from == eloquence::judged_from(t)
    {
        let method = score.method();
        values.put(scores::OVERALL, score.overall(), &method);
        values.put(scores::CLARITY, score.clarity.score, &method);
        values.put(scores::CONCISION, score.concision.score, &method);
        values.put(scores::STRUCTURE, score.structure.score, &method);
        values.put(scores::WORDING, score.wording.score, &method);
    }

    let first = &t.parts[0];
    Ok(Observation {
        origin: Origin::transcript(t.id),
        at: first.started_at,
        until: t.parts.last().and_then(|p| p.ended_at),
        tz: first.tz.clone(),
        local_date: crate::zone::local_date_in(first.started_at, &first.tz),
        values: values.0,
        context: circumstances(t, owner),
        projector: PROJECTOR,
        origin_updated_at: t.updated_at,
    })
}

/// Could a line under the owner's name be somebody else's? Without anybody
/// invited, what the microphone heard is all taken to be the owner's
/// ([`super::heard_in_one_room`] asks for an invitation), which is right for a
/// call and wrong for people talking across a table.
pub fn whose_is_unsure(t: &Transcript, owner: u16) -> bool {
    let others = t.segments.iter().any(|s| s.speaker != owner && words::count(&s.text) > 0);
    let on_a_call = |p: &TranscriptPart| {
        p.invited.is_some_and(|n| n > 0)
            || p.call_app.is_some()
            || p.system_speech.as_ref().is_some_and(|o| !o.is_empty())
    };
    !others && !t.parts.iter().any(|p| p.in_room || on_a_call(p))
}

#[derive(Default)]
struct Values(BTreeMap<String, ObservedValue>);

impl Values {
    fn put(&mut self, key: &str, value: f64, method: &str) {
        if !measure::find(key).is_some_and(|m| m.in_range(value)) {
            tracing::warn!(measure = key, "a figure outside what it can be was left out");
            return;
        }
        self.0.insert(key.into(), ObservedValue { value, method: method.into() });
    }
}

/// The outline of `track` for a line starting at `start_ms`, with where its
/// part begins on the transcript's clock; an outline's times are its part's.
/// An empty one heard nothing, and so measures nothing.
pub(super) fn outline_at(
    t: &Transcript,
    start_ms: u64,
    track: Track,
) -> Option<(&SpeechOutline, u64)> {
    let part = part_at(t, start_ms)?;
    let outline = match track {
        Track::Mic => part.mic_speech.as_ref(),
        Track::System => part.system_speech.as_ref(),
    }?;
    (!outline.is_empty()).then_some((outline, part.offset_ms))
}

fn part_at(t: &Transcript, start_ms: u64) -> Option<&TranscriptPart> {
    t.parts.iter().filter(|p| p.offset_ms <= start_ms).max_by_key(|p| p.offset_ms)
}

/// How long there was a voice during `line`.
pub(super) fn voiced_in(outline: &SpeechOutline, offset_ms: u64, line: &Segment) -> u64 {
    outline.voiced_ms_in(
        line.start_ms.saturating_sub(offset_ms),
        line.end_ms.saturating_sub(offset_ms),
        BRIDGE_MS,
    )
}

/// Words a minute over `lines`, each its words and how long they took: the
/// middle of the longer ones, by length. `None` with too little of them.
pub(super) fn pace(lines: impl Iterator<Item = (u32, u64)>) -> Option<f32> {
    let mut paces: Vec<(f32, u64)> = lines
        .filter(|&(_, ms)| ms >= PACE_LINE_MS)
        .map(|(words, ms)| (words as f32 * 60_000.0 / ms as f32, ms))
        .collect();
    if talk::length_ms(&paces) < PACE_MIN_MS {
        return None;
    }
    paces.sort_by(|a, b| a.0.total_cmp(&b.0));
    talk::percentile(&paces, 50)
}

/// Is more than a third of this written in a script without spaces between
/// words, where words a minute would count characters? Judged from the text:
/// a language tag may be absent, or wrong for this meeting.
pub(super) fn written_without_spaces<'a>(texts: impl Iterator<Item = &'a str>) -> bool {
    let (mut letters, mut unspaced) = (0u64, 0u64);
    for c in texts.flat_map(str::chars).filter(|c| c.is_alphabetic()) {
        letters += 1;
        let southeast_asian = matches!(u32::from(c),
            0x0E00..=0x0EFF // Thai and Lao
            | 0x1000..=0x109F // Myanmar
            | 0x1780..=0x17FF // Khmer
        );
        unspaced += u64::from(southeast_asian || words::is_unspaced(c));
    }
    unspaced * 3 > letters
}

/// The share of the owner's own turns that was quiet: stretches too long to
/// be part of a word and too short to be anything but theirs, with nobody
/// else heard or writing a line. A turn is their lines with nobody else's
/// between, within one part. `None` unless every part kept an outline.
fn pauses(t: &Transcript, owner: u16) -> Option<f64> {
    let kept = |p: &TranscriptPart| p.mic_speech.as_ref().is_some_and(|o| !o.is_empty());
    if !t.parts.iter().all(kept) {
        return None;
    }
    let mut lines: Vec<&Segment> =
        t.segments.iter().filter(|s| words::count(&s.text) > 0).collect();
    lines.sort_by_key(|s| (s.start_ms, s.end_ms));
    let others: Vec<(u64, u64)> =
        lines.iter().filter(|s| s.speaker != owner).map(|s| (s.start_ms, s.end_ms)).collect();

    let (mut voice, mut quiet) = (0u64, 0u64);
    let same_part = |a: &&Segment, b: &&Segment| {
        part_at(t, a.start_ms).map(|p| p.offset_ms) == part_at(t, b.start_ms).map(|p| p.offset_ms)
    };
    for turn in lines.chunk_by(|a, b| a.speaker == b.speaker && same_part(a, b)) {
        let Some(first) = turn.first().filter(|s| s.speaker == owner) else { continue };
        let Some(part) = part_at(t, first.start_ms) else { continue };
        let Some(mic) = part.mic_speech.as_ref() else { continue };
        let offset = part.offset_ms;
        let from = first.start_ms.saturating_sub(offset);
        let to = turn.iter().map(|s| s.end_ms).max().unwrap_or_default().saturating_sub(offset);
        voice += mic.voiced_ms_in(from, to, BRIDGE_MS);
        for (start, end) in mic.gaps_in(from, to) {
            let length = end.saturating_sub(start);
            let heard = part
                .system_speech
                .as_ref()
                .is_some_and(|o| o.voiced().any(|(a, b)| a < end && b > start));
            let written = others.iter().any(|&(a, b)| a < end + offset && b > start + offset);
            if length > BRIDGE_MS && length <= PAUSE_MAX_MS && !heard && !written {
                quiet += length;
            }
        }
    }
    (voice > 0).then(|| 100.0 * quiet as f64 / (voice + quiet) as f64)
}

/// The middle half of the pitches in `lines`, in semitones.
fn pitch_range<'a>(mut lines: impl Iterator<Item = &'a PitchHistogram>) -> Option<f64> {
    let mut all = lines.next()?.clone();
    for line in lines {
        all.merge(line);
    }
    if all.frames() < PITCH_MIN_FRAMES {
        return None;
    }
    Some(all.percentile(75.0)? - all.percentile(25.0)?)
}

/// The microphone a meeting was recorded with, as far as its parts say.
pub fn microphone(t: &Transcript) -> Option<Circumstance> {
    of_every_part(t.parts.iter().map(|p| match &p.mic {
        Some(MicHeard::Named { name }) => Some(Circumstance::Text(name.clone())),
        Some(MicHeard::Mixed) => Some(Circumstance::Mixed),
        None => None,
    }))
}

/// One condition over every part: mixed when two are known to differ, and
/// otherwise not known unless all of them say.
fn of_every_part(parts: impl Iterator<Item = Option<Circumstance>>) -> Option<Circumstance> {
    let all: Vec<Option<Circumstance>> = parts.collect();
    let mut known = all.iter().flatten();
    let first = known.next()?;
    if *first == Circumstance::Mixed || known.any(|other| other != first) {
        return Some(Circumstance::Mixed);
    }
    all.iter().all(Option::is_some).then(|| first.clone())
}

fn circumstances(t: &Transcript, owner: u16) -> BTreeMap<String, Circumstance> {
    let text = |word: &str| (!word.is_empty()).then(|| Circumstance::from(word));
    let parts = |of: fn(&TranscriptPart) -> Option<&str>| {
        of_every_part(t.parts.iter().map(|p| of(p).filter(|w| !w.is_empty()).map(Into::into)))
    };
    [
        (context::MIC, microphone(t)),
        (context::MACHINE, parts(|p| p.machine.as_deref())),
        (context::SERIES, parts(|p| p.series.as_deref())),
        (context::CALL_APP, parts(|p| p.call_app.as_deref())),
        (context::RECOGNISER, parts(|p| Some(&p.recogniser))),
        (context::LANGUAGE, t.language.as_deref().and_then(text)),
        (context::PLACE, place(t).and_then(text)),
        (context::GROUP, group(t, owner).and_then(text)),
    ]
    .into_iter()
    .filter_map(|(key, is)| Some((key.to_string(), is?)))
    .collect()
}

/// A room when any part was heard in one. A call when the others came over
/// the computer's own sound, or, where nothing was kept of the sound, when a
/// call application was using the microphone. Otherwise not known: a meeting
/// in person with nobody invited looks the same as a call nobody answered.
fn place(t: &Transcript) -> Option<&'static str> {
    if t.parts.iter().any(|p| p.in_room) {
        return Some(context::PLACE_ROOM);
    }
    let called = |p: &TranscriptPart| match (&p.mic_speech, &p.system_speech) {
        (_, Some(system)) => !system.is_empty(),
        (None, None) => p.call_app.is_some(),
        (Some(_), None) => false,
    };
    t.parts.iter().all(called).then_some(context::PLACE_CALL)
}

/// How many people, the owner among them: from the invitation when there was
/// one, else from the voices heard.
fn group(t: &Transcript, owner: u16) -> Option<&'static str> {
    let size = |people: usize| match people {
        0 | 1 => None,
        2 => Some(context::GROUP_ONE),
        3..=5 => Some(context::GROUP_SMALL),
        _ => Some(context::GROUP_LARGE),
    };
    let invited = t.parts.iter().filter_map(|p| p.invited).max().and_then(|n| size(n as usize + 1));
    let mut said: BTreeMap<u16, u32> = BTreeMap::new();
    for line in &t.segments {
        *said.entry(line.speaker).or_default() += words::count(&line.text);
    }
    let voices = said.iter().filter(|&(&k, &n)| k == owner || n >= HEARD_WORDS).count();
    if voices < 2 {
        // Alone on the line says something only of a large meeting.
        return invited.filter(|&g| g == context::GROUP_LARGE);
    }
    // Voices nobody could tell apart are one speaker and any number of people.
    let lumped = t.speakers.iter().any(|s| s.label == people::OTHERS);
    invited.or_else(|| if lumped { None } else { size(voices) })
}

/// How the owner spoke in one meeting, as its note shows it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MeetingSpeaking {
    /// Their figures; `None` when there are none, and `why_none` says why.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub observation: Option<Observation>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub why_none: Option<String>,
    /// The owner left this meeting out of their figures.
    pub left_out: bool,
    /// How well they put it, when the meeting has been scored.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub eloquence: Option<Eloquence>,
    /// The meeting is one the check asks the owner to rate and they have not:
    /// its score is held back, so that they rate it blind.
    #[serde(default)]
    pub rate_first: bool,
    /// Scoring is switched on in Settings, so the note may offer it.
    pub scoring: bool,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::meeting::eloquence::{AreaScore, EloquenceCheck};
    use crate::meeting::{Attribution, Speaker};
    use jiff::Timestamp;

    /// Lines are a minute apart, with this much voice in each.
    const LINE_MS: u64 = 30_000;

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

    fn line(start_ms: u64, ms: u64, speaker: u16, words: usize) -> Segment {
        Segment {
            start_ms,
            end_ms: start_ms + ms,
            speaker,
            text: vec!["word"; words].join(" "),
            level_db: None,
            pitch: None,
        }
    }

    fn part(started_at: &str) -> TranscriptPart {
        TranscriptPart {
            recording_id: None,
            offset_ms: 0,
            started_at: started_at.parse().unwrap(),
            ended_at: None,
            tz: "UTC".into(),
            is_final: true,
            in_room: false,
            recogniser: "local:test".into(),
            call_app: None,
            machine: None,
            invited: None,
            series: None,
            mic: None,
            mic_speech: None,
            system_speech: None,
        }
    }

    /// An outline with a voice in each of `stretches`, in order.
    fn outline(stretches: &[(u64, u64)]) -> SpeechOutline {
        let mut at = 0;
        let mut frames = Vec::new();
        for &(from, to) in stretches {
            frames.push(u32::try_from((from - at) / 20).unwrap());
            frames.push(u32::try_from((to - from) / 20).unwrap());
            at = to;
        }
        SpeechOutline(frames)
    }

    fn meeting(speakers: Vec<Speaker>, segments: Vec<Segment>) -> Transcript {
        let now = Timestamp::now();
        Transcript {
            id: crate::id::TranscriptId::new(),
            note_id: crate::id::NoteId::new(),
            recording_id: None,
            language: None,
            backend: "local:test".into(),
            speakers,
            segments,
            room: false,
            parts: vec![part("2026-12-21T10:00:00Z")],
            eloquence: None,
            eloquence_check: None,
            left_out: false,
            created_at: now,
            updated_at: now,
        }
    }

    /// Three lines of the owner's, 30 seconds and 70 words each, and one of
    /// somebody else's: 140 words a minute, with no outline kept.
    fn call() -> Transcript {
        let mut segments: Vec<Segment> = (0..3).map(|i| line(i * 60_000, LINE_MS, 0, 70)).collect();
        segments.push(line(180_000, LINE_MS, 1, 90));
        meeting(vec![speaker(0, Attribution::Owner), speaker(1, Attribution::Unknown)], segments)
    }

    fn written(t: &Transcript) -> Observation {
        match project(t) {
            Projection::Write(o) => *o,
            other => panic!("nothing written: {other:?}, {:?}", why_none(t)),
        }
    }

    fn value(o: &Observation, key: &str) -> Option<(f64, String)> {
        o.values.get(key).map(|v| (v.value, v.method.clone()))
    }

    fn is(o: &Observation, key: &str) -> Option<Circumstance> {
        o.context.get(key).cloned()
    }

    #[test]
    fn a_call_is_measured_by_the_length_of_its_lines_without_an_outline() {
        let t = call();
        let o = written(&t);
        assert_eq!(value(&o, meetings::PACE), Some((140.0, PACE_LINES.into())));
        assert_eq!(value(&o, meetings::MINUTES), Some((1.5, PACE_LINES.into())));
        assert_eq!(value(&o, meetings::SHARE), Some((70.0, SHARE_METHOD.into())));
        for missing in [meetings::PAUSES, meetings::LOUDNESS, meetings::PITCH_RANGE] {
            assert_eq!(value(&o, missing), None, "{missing}");
        }
        assert_eq!(o.origin, Origin::transcript(t.id));
        assert_eq!((o.projector, o.origin_updated_at), (PROJECTOR, t.updated_at));
        assert_eq!(is(&o, context::RECOGNISER), Some("local:test".into()));
        assert_eq!(is(&o, context::MIC), None);
        assert_eq!(is(&o, context::PLACE), None, "nothing says where");
        assert_eq!(why_none(&t), None);
    }

    #[test]
    fn nothing_is_decided_while_a_part_may_still_change() {
        let mut t = call();
        t.parts[0].is_final = false;
        assert_eq!(project(&t), Projection::Leave);
        assert_eq!(why_none(&t).unwrap(), "Its notes are still being written.");
        t.parts.push(part("2026-12-21T11:00:00Z"));
        assert_eq!(project(&t), Projection::Leave, "one final part is not all of them");
        t.parts.clear();
        assert_eq!(project(&t), Projection::Leave);
        t.left_out = true;
        assert_eq!(project(&t), Projection::Clear, "left out whatever else is true");
    }

    #[test]
    fn too_little_of_the_owner_clears_and_says_why() {
        let cleared = |t: &Transcript, why: &str| {
            assert_eq!(project(t), Projection::Clear);
            assert_eq!(why_none(t).unwrap(), why);
        };
        let mut t = call();
        t.parts[0].invited = Some(1);
        t.segments = vec![line(0, LINE_MS, 0, 45), line(60_000, LINE_MS, 0, 45)];
        cleared(&t, "You said 90 words: 150 are needed.");
        t.segments = vec![line(0, LINE_MS, 0, 200)];
        cleared(&t, "You spoke for 30 seconds: 60 are needed.");
        let mut t = call();
        t.speakers[0].how = Attribution::Unknown;
        cleared(&t, "You were not heard in it.");
        let mut t = call();
        t.room = true;
        cleared(
            &t,
            "The microphone heard everybody in the room, and your voice was not told apart.",
        );
    }

    #[test]
    fn a_room_whose_voices_were_told_apart_is_measured_as_one() {
        let mut t = call();
        t.parts[0].in_room = true;
        assert_eq!(is(&written(&t), context::PLACE), Some("room".into()));
    }

    #[test]
    fn a_microphone_alone_is_the_owners_only_where_something_says_it_was_a_call() {
        let mut t = call();
        t.segments.retain(|s| s.speaker == 0);
        assert_eq!(project(&t), Projection::Clear, "it may have heard a table full of people");
        assert!(why_none(&t).unwrap().starts_with("Nobody else was invited"));
        t.parts[0].invited = Some(0);
        t.parts[0].system_speech = Some(outline(&[]));
        assert_eq!(project(&t), Projection::Clear, "nothing came out of the computer");

        let says = |change: &dyn Fn(&mut TranscriptPart)| {
            let mut t = t.clone();
            change(&mut t.parts[0]);
            matches!(project(&t), Projection::Write(_))
        };
        assert!(says(&|p| p.invited = Some(1)));
        assert!(says(&|p| p.call_app = Some("Zoom".into())));
        assert!(says(&|p| p.system_speech = Some(outline(&[(0, 1_000)]))));
        assert!(says(&|p| p.in_room = true), "a room whose voices were told apart");
    }

    #[test]
    fn a_call_where_only_the_owner_spoke_has_no_share_and_no_size() {
        let mut t = call();
        t.segments.retain(|s| s.speaker == 0);
        t.parts[0].call_app = Some("Zoom".into());
        let o = written(&t);
        assert_eq!(value(&o, meetings::SHARE), None);
        assert_eq!(is(&o, context::GROUP), None);
        t.parts[0].invited = Some(40);
        assert_eq!(is(&written(&t), context::GROUP), Some("large".into()), "a webinar");
        t.parts[0].invited = Some(1);
        assert_eq!(is(&written(&t), context::GROUP), None);
    }

    #[test]
    fn the_size_comes_from_the_invitation_and_else_from_the_voices() {
        let mut t = call();
        assert_eq!(is(&written(&t), context::GROUP), Some("one-to-one".into()));
        t.speakers.push(speaker(2, Attribution::Unknown));
        t.segments.push(line(240_000, 5_000, 2, 19));
        assert_eq!(is(&written(&t), context::GROUP), Some("one-to-one".into()), "barely heard");
        t.segments.push(line(250_000, 5_000, 2, 1));
        assert_eq!(is(&written(&t), context::GROUP), Some("small".into()));
        t.parts[0].invited = Some(5);
        assert_eq!(is(&written(&t), context::GROUP), Some("large".into()));
        t.parts[0].invited = None;
        t.speakers[1].label = people::OTHERS.into();
        assert_eq!(is(&written(&t), context::GROUP), None, "any number of people");
    }

    #[test]
    fn a_meeting_in_two_parts_reads_each_outline_on_its_own_clock() {
        let mut t = call();
        t.segments = vec![
            line(0, LINE_MS, 0, 40),
            line(60_000, LINE_MS, 0, 40),
            line(600_000, LINE_MS, 0, 40),
            line(660_000, LINE_MS, 0, 40),
        ];
        t.parts[0].call_app = Some("Zoom".into());
        // Voice for 20 seconds of each line.
        let heard = outline(&[(0, 20_000), (60_000, 80_000)]);
        t.parts[0].mic_speech = Some(heard.clone());
        let mut second = part("2026-12-21T10:10:00Z");
        second.offset_ms = 600_000;
        second.ended_at = Some("2026-12-21T10:12:00Z".parse().unwrap());
        second.mic_speech = Some(heard);
        t.parts.push(second);
        let o = written(&t);
        assert_eq!(value(&o, meetings::PACE), Some((120.0, PACE_VOICED.into())));
        assert_eq!(value(&o, meetings::MINUTES), Some((80.0 / 60.0, PACE_VOICED.into())));
        assert_eq!(o.until, Some("2026-12-21T10:12:00Z".parse().unwrap()));

        // One part without an outline, and the whole goes by the lines.
        t.parts[1].mic_speech = None;
        let o = written(&t);
        assert_eq!(value(&o, meetings::PACE), Some((80.0, PACE_LINES.into())));
        assert_eq!(value(&o, meetings::MINUTES), Some((2.0, PACE_LINES.into())));
        assert_eq!(value(&o, meetings::PAUSES), None);
    }

    #[test]
    fn the_day_is_the_day_it_began_where_it_began() {
        let mut t = call();
        t.parts[0].started_at = "2026-12-21T20:00:00Z".parse().unwrap();
        t.parts[0].tz = "Asia/Kolkata".into();
        let o = written(&t);
        assert_eq!(
            (o.local_date.to_string().as_str(), o.tz.as_str()),
            ("2026-12-22", "Asia/Kolkata")
        );
        t.parts[0].tz = "America/Los_Angeles".into();
        assert_eq!(written(&t).local_date.to_string(), "2026-12-21");
    }

    #[test]
    fn a_condition_is_mixed_when_it_changed_and_unknown_unless_every_part_says() {
        let mic = |name: &str| Some(MicHeard::Named { name: name.into() });
        let with = |mics: &[Option<MicHeard>]| {
            let mut t = call();
            t.parts = mics
                .iter()
                .map(|m| TranscriptPart { mic: m.clone(), ..part("2026-12-21T10:00:00Z") })
                .collect();
            microphone(&t)
        };
        assert_eq!(with(&[mic("Headset"), mic("Headset")]), Some("Headset".into()));
        assert_eq!(with(&[mic("Headset"), mic("Built in")]), Some(Circumstance::Mixed));
        assert_eq!(with(&[Some(MicHeard::Mixed)]), Some(Circumstance::Mixed));
        assert_eq!(with(&[mic("Headset"), None]), None);
        assert_eq!(with(&[None, None]), None);
        assert_eq!(with(&[mic("A"), mic("B"), None]), Some(Circumstance::Mixed));
    }

    #[test]
    fn words_a_minute_are_not_said_of_writing_without_spaces() {
        let mut t = call();
        for s in &mut t.segments {
            s.text = "会議を始めましょう".repeat(20);
        }
        let o = written(&t);
        assert_eq!(value(&o, meetings::PACE), None);
        assert!(value(&o, meetings::MINUTES).is_some());
        assert!(written_without_spaces(["สวัสดีครับ ok"].into_iter()));
        assert!(!written_without_spaces(["we met in 東京 on a long afternoon"].into_iter()));
    }

    #[test]
    fn a_figure_that_cannot_be_right_is_left_out() {
        let mut t = call();
        for s in &mut t.segments {
            s.text = vec!["word"; 400].join(" ");
        }
        let o = written(&t);
        assert_eq!(value(&o, meetings::PACE), None, "800 words a minute");
        assert!(value(&o, meetings::MINUTES).is_some());
    }

    #[test]
    fn pauses_are_the_quiet_of_the_owners_own_turns() {
        let mut t = call();
        t.segments =
            vec![line(0, 40_000, 0, 80), line(40_000, 40_000, 0, 80), line(100_000, 5_000, 1, 30)];
        // Gaps of 100 ms (part of the voice), 1 s (a pause), 3 s (too long
        // to be one) and 1 s more.
        t.parts[0].mic_speech = Some(outline(&[
            (0, 20_000),
            (20_100, 30_000),
            (31_000, 40_000),
            (43_000, 60_000),
            (61_000, 70_000),
        ]));
        let pauses = |t: &Transcript| value(&written(t), meetings::PAUSES).map(|v| v.0);
        // The 100 ms gap is voice; the 3 s one is neither.
        let mic = t.parts[0].mic_speech.clone().unwrap();
        assert_eq!(mic.voiced_ms_in(0, 80_000, BRIDGE_MS), 65_000);
        let share_of = |quiet: f64| Some(100.0 * quiet / (65_000.0 + quiet));
        assert_eq!(pauses(&t), share_of(2_000.0));

        // Somebody was heard on the computer during the first.
        t.parts[0].system_speech = Some(outline(&[(30_200, 30_600)]));
        assert_eq!(pauses(&t), share_of(1_000.0));
        // And somebody else's line lies over the second.
        t.segments.push(line(60_200, 500, 1, 1));
        t.segments.sort_by_key(|s| s.start_ms);
        t.parts[0].system_speech = None;
        assert_eq!(pauses(&t), share_of(1_000.0));
    }

    #[test]
    fn loudness_and_pitch_are_kept_when_there_is_enough_of_them() {
        let mut t = call();
        for (i, s) in t.segments.iter_mut().enumerate() {
            s.level_db = Some(-20.0 - i as f32);
            s.pitch = Some(PitchHistogram { lowest: 50, counts: vec![50, 0, 0, 0, 150] });
        }
        let o = written(&t);
        assert_eq!(value(&o, meetings::LOUDNESS), Some((-21.0, LOUDNESS_METHOD.into())));
        assert_eq!(value(&o, meetings::LOUDNESS_RANGE), None, "three lines say nothing");
        let (semitones, method) = value(&o, meetings::PITCH_RANGE).unwrap();
        assert!(semitones > 3.0 && semitones < 5.0, "{semitones}");
        assert_eq!(method, PITCH_METHOD);
        // Two lines of 200 windows are under the 500 asked for.
        t.segments[2].pitch = None;
        assert_eq!(value(&written(&t), meetings::PITCH_RANGE), None);
    }

    fn scored(t: &Transcript) -> Eloquence {
        let area = |score| AreaScore { score, quote: "word".into(), why: String::new() };
        Eloquence {
            clarity: area(6.0),
            concision: area(5.0),
            structure: area(7.0),
            wording: area(4.0),
            suggestion: String::new(),
            model: "test".into(),
            rubric: eloquence::RUBRIC,
            judged_from: eloquence::judged_from(t),
            judged_at: t.created_at,
        }
    }

    #[test]
    fn a_score_counts_while_it_is_of_these_lines() {
        let mut t = call();
        t.eloquence = Some(scored(&t));
        let o = written(&t);
        assert_eq!(value(&o, scores::OVERALL), Some((5.5, scored(&t).method())));
        assert_eq!(value(&o, scores::WORDING), Some((4.0, scored(&t).method())));
        t.segments[0].text.push_str(" more");
        assert_eq!(value(&written(&t), scores::OVERALL), None);
    }

    #[test]
    fn a_window_is_not_sent_a_score_until_it_is_rated_or_trusted() {
        let mut t = call();
        t.eloquence = Some(scored(&t));
        t.eloquence_check = Some(EloquenceCheck { again: Some([5.0; 4]), own: None, seen: false });
        let sent = |t: &Transcript, trusted: Option<&str>| for_interface(t.clone(), trusted);
        assert_eq!(sent(&t, None).eloquence, None);
        assert!(sent(&t, Some(&scored(&t).method())).eloquence.is_some());
        t.eloquence_check =
            Some(EloquenceCheck { again: Some([5.0; 4]), own: Some(6), seen: false });
        let rated = sent(&t, None);
        assert!(rated.eloquence.is_some());
        let check = EloquenceCheck { again: None, own: Some(6), seen: false };
        assert_eq!(rated.eloquence_check, Some(check), "the second scoring is never sent");
    }

    #[test]
    fn what_was_kept_from_the_sound_is_not_sent_to_a_window() {
        let mut t = call();
        t.parts[0].mic_speech = Some(outline(&[(0, 1_000)]));
        t.parts[0].system_speech = Some(outline(&[(0, 1_000)]));
        t.segments[0].pitch = Some(PitchHistogram { lowest: 50, counts: vec![1] });
        t.speakers[1].centroid = vec![1.0];
        let shown = for_interface(t.clone(), None);
        assert!(shown.parts[0].mic_speech.is_none() && shown.parts[0].system_speech.is_none());
        assert!(shown.segments[0].pitch.is_none() && shown.speakers[1].centroid.is_empty());
        assert_eq!(shown.segments[0].text, t.segments[0].text);
    }
}
