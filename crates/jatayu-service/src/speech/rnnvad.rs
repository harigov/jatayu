//! The voice detector a build without feature `speech` has: WebRTC's small
//! recurrent network, ported to Rust in `sonora-agc2`, its weights compiled
//! in. It is what a phone that keeps its own vault listens with, since Silero
//! needs a native library that is not built for one.
//!
//! [`RnnVad`] turns audio into a probability of speech per window, and
//! [`Segmenter`] turns those into segments the way Silero does, which is what
//! [`super::detect`]'s turn logic is written against: `speaking` once speech
//! has gone on for the shortest there is to report, still so through the quiet
//! that ends it, and a segment when that quiet is over or the turn is too long.

use std::collections::VecDeque;

use sonora_agc2::vad_wrapper::VoiceActivityDetectorWrapper;

use super::SAMPLE_RATE;
use super::detect::{RawVad, Segment, Tuning, WINDOW};

/// What the detector is tuned by, apart from the caller's [`Tuning`].
#[derive(Debug, Clone, Copy)]
pub(crate) struct Thresholds {
    /// The probability at which speech begins.
    pub(crate) start: f32,
    /// The least it may fall to and still be the same speech.
    pub(crate) keep: f32,
    /// What is kept from before speech began, for the onset of its first word.
    pub(crate) pre_roll_seconds: f32,
    /// What is kept after the last speech, for the end of its last word.
    pub(crate) tail_seconds: f32,
}

impl Thresholds {
    /// Measured against Silero by `measured_over_recordings`, over recorded
    /// speech in household noise: sentences are found as often, a single word
    /// nine times in ten, and noise alone is taken for speech about twice a
    /// minute. A lower `keep` finds more single words, but then a turn beside
    /// an engine or in wind does not end.
    pub(crate) const DEFAULT: Thresholds =
        Thresholds { start: 0.9, keep: 0.6, pre_roll_seconds: 0.2, tail_seconds: 0.2 };
}

/// The samples the network is asked about at a time: 10 ms at 16 kHz.
const FRAME: usize = SAMPLE_RATE as usize / 100;

/// How long the network may go between being made new, in milliseconds: as
/// long as it can be told. Its own default, 1.5 s, forgets in mid sentence.
const NEVER_RESET_MS: i32 = 10 * (i32::MAX / 10);

fn samples(seconds: f32) -> usize {
    (seconds * SAMPLE_RATE as f32).round().max(0.0) as usize
}

fn network() -> VoiceActivityDetectorWrapper {
    VoiceActivityDetectorWrapper::with_reset_period(
        NEVER_RESET_MS,
        sonora_simd::detect_backend(),
        SAMPLE_RATE as i32,
    )
}

/// The network behind [`RawVad`].
pub(crate) struct RnnVad {
    network: VoiceActivityDetectorWrapper,
    /// Audio not yet a whole frame, on the 16-bit scale the network hears.
    pending: Vec<f32>,
    segmenter: Segmenter,
}

impl RnnVad {
    pub(crate) fn new(tuning: Tuning) -> Self {
        Self {
            network: network(),
            pending: Vec::with_capacity(WINDOW + FRAME),
            segmenter: Segmenter::new(tuning, Thresholds::DEFAULT),
        }
    }

    /// The mean probability over the frames `window` completes.
    fn probability(&mut self, window: &[f32]) -> f32 {
        self.pending.extend(window.iter().map(|s| s * 32_768.0));
        let (mut sum, mut frames) = (0.0, 0u16);
        for frame in self.pending.as_chunks::<FRAME>().0 {
            sum += self.network.analyze(frame);
            frames += 1;
        }
        self.pending.drain(..usize::from(frames) * FRAME);
        if frames == 0 { 0.0 } else { sum / f32::from(frames) }
    }
}

impl RawVad for RnnVad {
    fn accept(&mut self, window: &[f32]) {
        let probability = self.probability(window);
        self.segmenter.accept(window, probability);
    }

    fn speaking(&self) -> bool {
        self.segmenter.speaking()
    }

    fn pop(&mut self) -> Option<Segment> {
        self.segmenter.ready.pop_front()
    }

    fn reset(&mut self) {
        // The wrapper's own reset is private, and leaves the features it has
        // gathered; a new one costs nothing but its buffers.
        self.network = network();
        self.pending.clear();
        self.segmenter.reset();
    }
}

/// Speech that has begun and not yet ended.
struct Utterance {
    /// Where `samples` begins, on the detector's clock.
    start: u64,
    /// The pre-roll, then everything since.
    samples: Vec<f32>,
    /// Where in `samples` the speech itself began.
    first: usize,
    /// Where in `samples` the last window of speech ended.
    last: usize,
    /// Whether it has gone on long enough to be reported.
    confirmed: bool,
}

/// Probabilities made into segments.
struct Segmenter {
    thresholds: Thresholds,
    /// [`Tuning`]'s three lengths, in samples.
    min_speech: usize,
    end_quiet: usize,
    max_turn: usize,
    /// What was last heard outside any speech.
    before: VecDeque<f32>,
    current: Option<Utterance>,
    ready: VecDeque<Segment>,
    /// Samples given since it was made or last reset.
    fed: u64,
}

impl Segmenter {
    fn new(tuning: Tuning, thresholds: Thresholds) -> Self {
        Self {
            thresholds,
            min_speech: samples(tuning.min_speech_seconds),
            end_quiet: samples(tuning.end_of_turn_seconds),
            max_turn: samples(tuning.max_turn_seconds),
            before: VecDeque::new(),
            current: None,
            ready: VecDeque::new(),
            fed: 0,
        }
    }

    fn speaking(&self) -> bool {
        self.current.as_ref().is_some_and(|u| u.confirmed)
    }

    fn reset(&mut self) {
        self.before.clear();
        self.current = None;
        self.ready.clear();
        self.fed = 0;
    }

    /// Keep `audio` as what may come before the next speech.
    fn remember(&mut self, audio: &[f32]) {
        self.before.extend(audio.iter().copied());
        let over = self.before.len().saturating_sub(samples(self.thresholds.pre_roll_seconds));
        self.before.drain(..over);
    }

    fn accept(&mut self, window: &[f32], probability: f32) {
        let at = self.fed;
        self.fed += window.len() as u64;
        let mut utterance = match self.current.take() {
            Some(mut utterance) => {
                utterance.samples.extend_from_slice(window);
                if probability >= self.thresholds.keep {
                    utterance.last = utterance.samples.len();
                } else if !utterance.confirmed {
                    // Too short to have been speech.
                    self.remember(&utterance.samples);
                    return;
                }
                utterance
            }
            None if probability >= self.thresholds.start => {
                let mut heard: Vec<f32> = self.before.drain(..).collect();
                let first = heard.len();
                heard.extend_from_slice(window);
                Utterance {
                    start: at - first as u64,
                    last: heard.len(),
                    samples: heard,
                    first,
                    confirmed: false,
                }
            }
            None => {
                self.remember(window);
                return;
            }
        };
        utterance.confirmed |= utterance.last - utterance.first >= self.min_speech;
        let quiet = utterance.samples.len() - utterance.last;
        if quiet < self.end_quiet && utterance.samples.len() < self.max_turn {
            self.current = Some(utterance);
            return;
        }
        if utterance.confirmed {
            let mut heard = utterance.samples;
            heard.truncate(utterance.last + samples(self.thresholds.tail_seconds));
            self.ready.push_back(Segment { start: utterance.start, samples: heard });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TUNING: Tuning = Tuning {
        end_of_turn_seconds: 0.32,
        min_speech_seconds: 0.15,
        max_turn_seconds: 30.0,
        min_voiced_seconds: 0.0,
        judged: false,
    };

    fn feed(segmenter: &mut Segmenter, probability: f32, windows: usize) {
        for _ in 0..windows {
            segmenter.accept(&[0.0; WINDOW], probability);
        }
    }

    fn segmenter(tuning: Tuning) -> Segmenter {
        Segmenter::new(tuning, Thresholds::DEFAULT)
    }

    #[test]
    fn a_segment_is_the_speech_with_a_little_either_side() {
        let mut s = segmenter(TUNING);
        feed(&mut s, 0.0, 20);
        // 2400 samples of speech is the least, so the fifth window confirms.
        feed(&mut s, 0.9, 4);
        assert!(!s.speaking());
        feed(&mut s, 0.9, 1);
        assert!(s.speaking());
        feed(&mut s, 0.9, 5);
        // 0.32 s is ten windows of quiet; still speaking through nine.
        feed(&mut s, 0.0, 9);
        assert!(s.speaking() && s.ready.is_empty());
        feed(&mut s, 0.0, 1);
        assert!(!s.speaking());
        let segment = s.ready.pop_front().expect("a segment");
        assert_eq!(segment.start, 20 * 512 - 3_200);
        assert_eq!(segment.samples.len(), 3_200 + 10 * 512 + 3_200);
    }

    #[test]
    fn speech_is_kept_up_below_where_it_starts() {
        let mut s = segmenter(TUNING);
        feed(&mut s, 0.8, 20);
        assert!(!s.speaking());
        feed(&mut s, 0.9, 5);
        feed(&mut s, 0.7, 20);
        assert!(s.speaking() && s.ready.is_empty());
    }

    #[test]
    fn a_sound_too_short_is_dropped() {
        let mut s = segmenter(TUNING);
        feed(&mut s, 0.9, 2);
        feed(&mut s, 0.0, 30);
        assert!(!s.speaking() && s.ready.is_empty() && s.current.is_none());
    }

    #[test]
    fn a_long_turn_is_cut_and_another_begun() {
        let mut s = segmenter(Tuning { max_turn_seconds: 1.0, ..TUNING });
        // 1 s is 31.25 windows.
        feed(&mut s, 0.9, 32);
        assert_eq!(s.ready.pop_front().map(|seg| seg.samples.len()), Some(32 * 512));
        feed(&mut s, 0.9, 6);
        assert!(s.speaking());
        assert_eq!(s.current.as_ref().map(|u| u.start), Some(32 * 512));
    }

    #[test]
    fn a_reset_forgets_and_counts_from_zero() {
        let mut s = segmenter(TUNING);
        feed(&mut s, 0.9, 10);
        s.reset();
        assert!(!s.speaking() && s.ready.is_empty() && s.before.is_empty());
        feed(&mut s, 0.9, 5);
        assert_eq!(s.current.as_ref().map(|u| u.start), Some(0));
    }

    #[test]
    fn silence_is_never_speech() {
        let mut vad = RnnVad::new(TUNING);
        for _ in 0..100 {
            vad.accept(&[0.0; WINDOW]);
            assert!(!vad.speaking());
        }
        assert!(vad.pop().is_none());
    }

    #[test]
    fn a_reset_clears_the_audio_held() {
        let mut vad = RnnVad::new(TUNING);
        vad.accept(&[0.0; WINDOW]);
        assert!(!vad.pending.is_empty());
        vad.reset();
        assert!(vad.pending.is_empty());
        assert_eq!(vad.segmenter.fed, 0);
    }

    /// Every clip of `JATAYU_VAD_CLIPS`, a folder of 16 kHz mono recordings
    /// and a `truth.json` of `{file, cond, start, end}` in seconds (both null
    /// where nobody speaks), through this detector and, in a build with it,
    /// Silero, with the turn logic a conversation has around both. Prints,
    /// for each kind of clip, how many utterances were found, how many were
    /// cut in two, and how late they began and ended.
    #[test]
    #[ignore = "needs JATAYU_VAD_CLIPS, and for Silero the speech kit"]
    fn measured_over_recordings() {
        use super::super::detect::{Detected, SpeechDetector, detector_over};
        use std::collections::BTreeMap;

        #[derive(serde::Deserialize)]
        struct Clip {
            file: String,
            cond: String,
            start: Option<f64>,
            end: Option<f64>,
        }
        #[derive(Default)]
        struct Tally {
            clips: usize,
            found: usize,
            split: usize,
            stray: usize,
            late: Vec<f64>,
            ended: Vec<f64>,
            cut: usize,
        }
        let folder = std::path::PathBuf::from(std::env::var_os("JATAYU_VAD_CLIPS").expect("clips"));
        let truth = std::fs::read(folder.join("truth.json")).expect("truth.json");
        let truth: Vec<Clip> = serde_json::from_slice(&truth).expect("truth");
        let tuning = Tuning { judged: false, ..Tuning::CONVERSATION };
        type Make = Box<dyn Fn() -> Box<dyn SpeechDetector>>;
        let mut detectors: Vec<(String, Make)> = Vec::new();
        #[cfg(feature = "speech")]
        detectors.push((
            "silero".into(),
            Box::new(move || {
                detector_over(super::super::detect::silero(tuning).expect("the kit"), tuning, None)
            }),
        ));
        let tried = std::env::var("JATAYU_VAD_TRY").unwrap_or_else(|_| {
            let t = Thresholds::DEFAULT;
            format!("{}/{}", t.start, t.keep)
        });
        for one in tried.split(',') {
            let numbers: Vec<f32> =
                one.split('/').map(|n| n.parse().expect("start/keep")).collect();
            let thresholds =
                Thresholds { start: numbers[0], keep: numbers[1], ..Thresholds::DEFAULT };
            detectors.push((
                format!("rnn {one}"),
                Box::new(move || {
                    let vad = RnnVad {
                        segmenter: Segmenter::new(tuning, thresholds),
                        ..RnnVad::new(tuning)
                    };
                    detector_over(vad, tuning, None)
                }),
            ));
        }
        let middle = |of: &mut Vec<f64>| {
            of.sort_by(f64::total_cmp);
            of.get(of.len() / 2).copied().unwrap_or(f64::NAN)
        };
        for (name, make) in &detectors {
            let mut tallies: BTreeMap<&str, Tally> = BTreeMap::new();
            for clip in &truth {
                let bytes = std::fs::read(folder.join(&clip.file)).expect("a clip");
                let audio: Vec<i16> =
                    bytes[44..].as_chunks().0.iter().map(|b| i16::from_le_bytes(*b)).collect();
                let mut detector = make();
                let (mut starts, mut ends) = (Vec::new(), Vec::new());
                for (n, chunk) in audio.chunks(WINDOW).enumerate() {
                    for noticed in detector.push(chunk) {
                        match noticed {
                            Detected::Started => {
                                starts.push((n + 1) as f64 * WINDOW as f64 / 16_000.0)
                            }
                            Detected::Paused { .. } => {}
                            Detected::Ended { samples, start_ms } => {
                                let from = start_ms as f64 / 1_000.0;
                                ends.push((from, from + samples.len() as f64 / 16_000.0));
                            }
                        }
                    }
                }
                let tally = tallies.entry(clip.cond.as_str()).or_default();
                tally.clips += 1;
                let (Some(from), Some(to)) = (clip.start, clip.end) else {
                    tally.stray += starts.len();
                    continue;
                };
                let within: Vec<_> = ends.iter().filter(|(a, b)| *b > from && *a < to).collect();
                tally.stray += ends.len() - within.len();
                let (Some(first), Some(last)) = (within.first(), within.last()) else { continue };
                tally.found += 1;
                tally.split += usize::from(within.len() > 1);
                tally.late.push(first.0 - from);
                tally.ended.push(last.1 - to);
                tally.cut += usize::from(first.0 - from > 0.15 || last.1 < to - 0.15);
            }
            println!("{name}");
            for (cond, t) in &mut tallies {
                println!(
                    "  {cond:22} {:3} clips  {:3} found  {:3} split  {:3} cut  {:3} stray  \
                     begins {:+.2} s  ends {:+.2} s",
                    t.clips,
                    t.found,
                    t.split,
                    t.cut,
                    t.stray,
                    middle(&mut t.late),
                    middle(&mut t.ended),
                );
            }
        }
    }
}
