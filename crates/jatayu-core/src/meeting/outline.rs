//! When there was a voice: a track's speech as a list of how long it was
//! quiet and how long it was not.

use serde::{Deserialize, Serialize};

/// How fine an outline is.
pub const FRAME_MS: u64 = 20;

/// When there was a voice on one track, in frames of [`FRAME_MS`]: quiet for
/// the first number, a voice for the second, quiet for the third, and so on.
/// An hour's call is a few thousand small numbers.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(transparent)]
pub struct SpeechOutline(pub Vec<u32>);

impl SpeechOutline {
    /// The stretches with a voice in them, as `(start_ms, end_ms)`.
    pub fn voiced(&self) -> impl Iterator<Item = (u64, u64)> + '_ {
        let mut at = 0u64;
        self.0.iter().enumerate().filter_map(move |(i, frames)| {
            let start = at;
            at += u64::from(*frames) * FRAME_MS;
            (i % 2 == 1 && *frames > 0).then_some((start, at))
        })
    }

    pub fn is_empty(&self) -> bool {
        self.voiced().next().is_none()
    }

    /// The stretches with a voice, cut to `[from_ms, to_ms)`.
    fn voiced_within(&self, from_ms: u64, to_ms: u64) -> impl Iterator<Item = (u64, u64)> + '_ {
        self.voiced()
            .skip_while(move |(_, end)| *end <= from_ms)
            .take_while(move |(start, _)| *start < to_ms)
            .map(move |(start, end)| (start.max(from_ms), end.min(to_ms)))
            .filter(|(start, end)| start < end)
    }

    /// How long there was a voice between the two, a gap of up to `bridge_ms`
    /// between two voiced stretches counting as voice.
    pub fn voiced_ms_in(&self, from_ms: u64, to_ms: u64, bridge_ms: u64) -> u64 {
        let mut total = 0;
        let mut last_end: Option<u64> = None;
        for (start, end) in self.voiced_within(from_ms, to_ms) {
            total += end - start;
            if let Some(last) = last_end
                && start - last <= bridge_ms
            {
                total += start - last;
            }
            last_end = Some(end);
        }
        total
    }

    /// The quiet stretches between two voiced ones inside the window, as
    /// `(start_ms, end_ms)`. Quiet running into either edge of it is not one.
    pub fn gaps_in(&self, from_ms: u64, to_ms: u64) -> Vec<(u64, u64)> {
        let mut gaps = Vec::new();
        let mut last_end: Option<u64> = None;
        for (start, end) in self.voiced_within(from_ms, to_ms) {
            if let Some(last) = last_end {
                gaps.push((last, start));
            }
            last_end = Some(end);
        }
        gaps
    }
}

/// How far over the noise floor, in dB, a frame must be to have a voice in it.
const OVER_FLOOR_DB: f64 = 6.0;

/// And how far under the talking it may be at most: what keeps the hiss of a
/// very quiet room, far above its own floor, from counting.
const UNDER_TALK_DB: f64 = 25.0;

/// A track whose loudest frames are under this, in dBFS, with no spread over
/// its floor is a silent one.
const QUIET_DBFS: f64 = -55.0;

/// The furthest into a track a piece may claim to start, two days. Where one
/// begins is what a client said, and the quiet up to there is kept frame by
/// frame.
const MAX_START_MS: u64 = 48 * 60 * 60 * 1000;

/// The outline of `samples` (mono), the whole of a track at once.
pub fn outline(samples: &[i16], sample_rate: u32) -> SpeechOutline {
    let mut builder = OutlineBuilder::new(sample_rate);
    builder.push(samples);
    builder.finish()
}

/// Makes an outline of a track that arrives in pieces. It keeps one number a
/// frame, not the audio (an hour is 180,000 of them), and judges every frame
/// at the end, against the one noise floor of the whole.
#[derive(Debug, Clone)]
pub struct OutlineBuilder {
    sample_rate: u32,
    /// Samples in a frame.
    frame: usize,
    /// The mean-square power of each whole frame, full scale as 1; nought for
    /// digital silence.
    powers: Vec<f32>,
    /// The sum of squares and the count of the frame being filled.
    sum: f64,
    filled: usize,
}

impl OutlineBuilder {
    pub fn new(sample_rate: u32) -> Self {
        let frame = (u64::from(sample_rate) * FRAME_MS / 1000).max(1) as usize;
        Self { sample_rate, frame, powers: Vec::new(), sum: 0.0, filled: 0 }
    }

    /// The next samples, straight after those already given.
    pub fn push(&mut self, samples: &[i16]) {
        for &sample in samples {
            self.add((f64::from(sample) / 32_768.0).powi(2));
        }
    }

    /// Samples that begin `start_ms` into the track, so that the outline's
    /// clock stays the track's: what is missing before them is quiet, and
    /// what overlaps samples already given is left out. A piece said to start
    /// more than two days in is left out altogether.
    pub fn push_at(&mut self, start_ms: u64, samples: &[i16]) {
        if start_ms > MAX_START_MS {
            return;
        }
        let at = start_ms * u64::from(self.sample_rate) / 1000;
        let given = (self.powers.len() * self.frame + self.filled) as u64;
        self.skip(at.saturating_sub(given) as usize);
        let overlap = given.saturating_sub(at).min(samples.len() as u64) as usize;
        self.push(&samples[overlap..]);
    }

    /// `quiet` samples of digital silence: the same as adding that many
    /// noughts, but by whole frames.
    fn skip(&mut self, mut quiet: usize) {
        while self.filled > 0 && quiet > 0 {
            self.add(0.0);
            quiet -= 1;
        }
        self.powers.resize(self.powers.len() + quiet / self.frame, 0.0);
        self.filled += quiet % self.frame;
    }

    fn add(&mut self, square: f64) {
        self.sum += square;
        self.filled += 1;
        if self.filled == self.frame {
            self.powers.push((self.sum / self.frame as f64) as f32);
            self.sum = 0.0;
            self.filled = 0;
        }
    }

    pub fn finish(mut self) -> SpeechOutline {
        // A tail of at least half a frame counts as one.
        if self.filled * 2 >= self.frame {
            self.powers.push((self.sum / self.filled as f64) as f32);
        }
        let db = |power: f32| 10.0 * f64::from(power).log10();
        let mut heard: Vec<f32> = self.powers.iter().copied().filter(|p| *p > 0.0).collect();
        if heard.is_empty() {
            return SpeechOutline::default();
        }
        heard.sort_by(f32::total_cmp);
        let percentile = |p: usize| db(heard[(heard.len() - 1) * p / 100]);
        let (floor, talk) = (percentile(10), percentile(90));
        // Judged by the very loudest frames: somebody who mostly listened
        // spoke for less than the tenth of the track that `talk` looks at.
        let loudest = percentile(99);
        if loudest - floor < OVER_FLOOR_DB && loudest < QUIET_DBFS {
            return SpeechOutline::default();
        }
        let threshold = (floor + OVER_FLOOR_DB).max(talk - UNDER_TALK_DB);
        let voiced: Vec<bool> =
            self.powers.iter().map(|&p| p > 0.0 && db(p) >= threshold).collect();
        runs(&voiced)
    }
}

/// `voiced` as an outline, a single frame unlike both its neighbours taken for
/// what they are. Before the first frame and after the last is quiet.
fn runs(voiced: &[bool]) -> SpeechOutline {
    let mut lengths = vec![0u32];
    let mut current = false;
    let mut previous = false;
    for (i, &frame) in voiced.iter().enumerate() {
        let next = voiced.get(i + 1).copied().unwrap_or(false);
        let frame = if frame != previous && next != frame { previous } else { frame };
        previous = frame;
        if frame != current {
            lengths.push(0);
            current = frame;
        }
        if let Some(last) = lengths.last_mut() {
            *last += 1;
        }
    }
    if lengths.len() == 1 {
        return SpeechOutline::default();
    }
    SpeechOutline(lengths)
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 16_000;

    /// White noise of about `amplitude`, the same every run.
    fn noise(ms: u64, amplitude: f64, seed: u32) -> Vec<i16> {
        let mut state = seed | 1;
        (0..ms * 16)
            .map(|_| {
                state ^= state << 13;
                state ^= state >> 17;
                state ^= state << 5;
                ((f64::from(state) / f64::from(u32::MAX) * 2.0 - 1.0) * amplitude) as i16
            })
            .collect()
    }

    /// A 200 Hz tone of `amplitude` added over `over` from `at_ms`.
    fn speak(over: &mut [i16], at_ms: u64, ms: u64, amplitude: f64) {
        for i in (at_ms * 16)..((at_ms + ms) * 16) {
            let phase = 2.0 * std::f64::consts::PI * 200.0 * i as f64 / f64::from(RATE);
            let sample = &mut over[i as usize];
            *sample = sample.saturating_add((amplitude * phase.sin()) as i16);
        }
    }

    /// Bursts with 100, 300 and 1500 ms between them.
    const BURSTS: [(u64, u64); 4] = [(500, 600), (1_200, 800), (2_300, 700), (4_500, 900)];

    fn bursts(noise_amplitude: f64, voice_amplitude: f64) -> Vec<i16> {
        let mut audio = noise(6_000, noise_amplitude, 7);
        for (at, ms) in BURSTS {
            speak(&mut audio, at, ms, voice_amplitude);
        }
        audio
    }

    fn assert_bursts(outline: &SpeechOutline) {
        let voiced: Vec<(u64, u64)> = outline.voiced().collect();
        assert_eq!(voiced.len(), BURSTS.len(), "{voiced:?}");
        for ((start, end), (at, ms)) in voiced.into_iter().zip(BURSTS) {
            assert!(start.abs_diff(at) <= FRAME_MS, "{start} for {at}");
            assert!(end.abs_diff(at + ms) <= FRAME_MS, "{end} for {}", at + ms);
        }
    }

    #[test]
    fn pauses_come_back_to_within_a_frame_at_two_gains() {
        assert_bursts(&outline(&bursts(60.0, 6_000.0), RATE));
        assert_bursts(&outline(&bursts(6.0, 600.0), RATE));
    }

    #[test]
    fn quiet_speech_over_a_loud_fan_is_still_found() {
        // The voice about 14 dB over noise at -30 dBFS.
        assert_bursts(&outline(&bursts(1_800.0, 7_000.0), RATE));
    }

    #[test]
    fn silence_and_steady_hiss_have_no_voice() {
        assert_eq!(outline(&[], RATE), SpeechOutline::default());
        assert_eq!(outline(&vec![0; 32_000], RATE), SpeechOutline::default());
        assert_eq!(outline(&noise(2_000, 20.0, 3), RATE), SpeechOutline::default());
        assert_eq!(outline(&noise(2_000, 2_000.0, 3), RATE), SpeechOutline::default());
    }

    #[test]
    fn a_single_stray_frame_is_cleaned_and_two_are_kept() {
        let flags = |s: &str| s.chars().map(|c| c == '1').collect::<Vec<_>>();
        assert_eq!(runs(&flags("0001000")), SpeechOutline::default());
        assert_eq!(runs(&flags("0111101111")), SpeechOutline(vec![1, 9]));
        assert_eq!(runs(&flags("0110011")), SpeechOutline(vec![1, 2, 2, 2]));
        assert_eq!(runs(&flags("1100")), SpeechOutline(vec![0, 2, 2]));
    }

    #[test]
    fn pieces_and_the_gaps_between_them_keep_the_tracks_clock() {
        let audio = bursts(60.0, 6_000.0);
        let mut pieces = OutlineBuilder::new(RATE);
        for (i, piece) in audio.chunks(1_234).enumerate() {
            pieces.push_at(i as u64 * 1_234 / 16, piece);
        }
        assert_bursts(&pieces.finish());

        // A second piece three seconds after the first ended, then one that
        // overlaps it.
        let mut one = noise(500, 60.0, 1);
        speak(&mut one, 100, 300, 6_000.0);
        let mut gapped = OutlineBuilder::new(RATE);
        gapped.push_at(0, &one);
        gapped.push_at(3_500, &one);
        gapped.push_at(3_900, &one);
        let starts: Vec<u64> = gapped.finish().voiced().map(|(s, _)| s).collect();
        assert_eq!(starts, vec![100, 3_600, 4_000]);
    }

    #[test]
    fn somebody_who_mostly_listened_on_a_quiet_microphone_is_still_heard() {
        // Five seconds of speech in two minutes, over noise at about -70 dBFS.
        let mut audio = noise(120_000, 20.0, 7);
        speak(&mut audio, 30_000, 5_000, 6_000.0);
        let voiced: Vec<(u64, u64)> = outline(&audio, RATE).voiced().collect();
        assert_eq!(voiced, vec![(30_000, 35_000)]);
    }

    #[test]
    fn a_gap_gives_the_same_outline_as_that_many_noughts() {
        let audio = bursts(60.0, 6_000.0);
        // Pieces that end and begin part of the way through a frame.
        for (first, gap) in [(1_000, 40), (1_000, 333), (16_100, 5_000), (16_000, 48_000)] {
            let (head, tail) = audio.split_at(first);
            let start_ms = (first + gap) as u64 / 16;
            let gap = start_ms as usize * 16 - first;
            let mut jumped = OutlineBuilder::new(RATE);
            jumped.push(head);
            jumped.push_at(start_ms, tail);
            let mut filled = OutlineBuilder::new(RATE);
            filled.push(head);
            filled.push(&vec![0; gap]);
            filled.push(tail);
            assert_eq!(jumped.powers, filled.powers, "{first} {gap}");
            assert_eq!(jumped.finish(), filled.finish(), "{first} {gap}");
        }
    }

    #[test]
    fn a_piece_that_claims_to_start_over_two_days_in_is_left_out() {
        let audio = bursts(60.0, 6_000.0);
        let mut builder = OutlineBuilder::new(RATE);
        builder.push_at(0, &audio);
        for far in [MAX_START_MS + 1, u64::MAX / 2, u64::MAX] {
            builder.push_at(far, &audio);
        }
        assert_eq!(builder.powers.len(), audio.len() / builder.frame);
        // Each a day after the last, so that no one gap gives it away.
        for day in 1..100 {
            builder.push_at(day * MAX_START_MS / 2, &audio[..320]);
        }
        assert_eq!(builder.powers.len(), (MAX_START_MS / FRAME_MS) as usize + 1);
    }

    /// Voiced 100..200, 300..400 and 1000..1200.
    fn three() -> SpeechOutline {
        SpeechOutline(vec![5, 5, 5, 5, 30, 10])
    }

    #[test]
    fn voiced_time_bridges_only_the_short_gaps_inside_the_window() {
        assert_eq!(three().voiced_ms_in(0, 2_000, 0), 400);
        assert_eq!(three().voiced_ms_in(0, 2_000, 100), 500);
        assert_eq!(three().voiced_ms_in(0, 2_000, 600), 1_100);
        assert_eq!(three().voiced_ms_in(150, 350, 0), 100);
        assert_eq!(three().voiced_ms_in(200, 300, 1_000), 0);
        assert_eq!(three().voiced_ms_in(500, 100, 0), 0);
        assert_eq!(SpeechOutline::default().voiced_ms_in(0, 1_000, 100), 0);
    }

    #[test]
    fn a_gap_is_quiet_with_a_voice_on_both_sides_of_it() {
        assert_eq!(three().gaps_in(0, 2_000), vec![(200, 300), (400, 1_000)]);
        assert_eq!(three().gaps_in(0, 900), vec![(200, 300)]);
        assert_eq!(three().gaps_in(250, 2_000), vec![(400, 1_000)]);
        assert!(three().gaps_in(100, 200).is_empty());
    }
}
