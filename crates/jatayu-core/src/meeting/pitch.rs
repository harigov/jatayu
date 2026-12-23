//! How high somebody's voice was, as a histogram that adds up over a meeting
//! where a percentile of each line would not.

use serde::{Deserialize, Serialize};

/// Frames with a pitch, counted by semitone. `counts[0]` is `lowest`, numbered
/// as MIDI numbers notes (69 is the A of 440 Hz), and each next one a semitone
/// higher.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct PitchHistogram {
    pub lowest: u8,
    pub counts: Vec<u32>,
}

/// Pitch is looked for in the signal brought down to about this rate, in Hz.
const RATE: u32 = 8_000;

/// The lowest and highest pitch a voice is taken to have, in Hz.
const LOWEST_HZ: f64 = 60.0;
const HIGHEST_HZ: f64 = 500.0;

/// How alike a window and itself one period later must be for it to have a
/// pitch at all.
const VOICED: f64 = 0.5;

/// The first peak this near the best one is taken for the period: the best is
/// as often two or three periods as one, which would read an octave low.
const NEAR_BEST: f64 = 0.9;

/// Fewer windows with a pitch than this say nothing about a voice.
const ENOUGH_FRAMES: u32 = 10;

/// A window weaker than this, as a mean square of full scale, is silence.
const SILENCE: f64 = 1e-7;

impl PitchHistogram {
    /// The pitch of each 40 ms of `samples` (mono), every 20 ms, where there
    /// is a voice with one. `None` when too little of it has.
    pub fn of(samples: &[i16], sample_rate: u32) -> Option<Self> {
        let by = ((sample_rate + RATE / 2) / RATE).max(1) as usize;
        let rate = f64::from(sample_rate) / by as f64;
        // Averaged, which keeps what is above the new rate from folding back.
        let signal: Vec<f32> = samples
            .chunks_exact(by)
            .map(|c| c.iter().map(|&s| f32::from(s)).sum::<f32>() / (by as f32 * 32_768.0))
            .collect();
        let window = (rate * 0.040) as usize;
        let hop = (rate * 0.020) as usize;
        if hop == 0 || signal.len() < window {
            return None;
        }
        let frames: Vec<&[f32]> = signal.windows(window).step_by(hop).collect();
        let powers: Vec<f64> = frames.iter().map(|f| power_of(f)).collect();
        let gate = gate_of(&powers)?;

        let mut counts = [0u32; 128];
        let mut centred = vec![0f32; window];
        for (frame, power) in frames.iter().zip(&powers) {
            if *power < gate {
                continue;
            }
            let mean = frame.iter().sum::<f32>() / window as f32;
            for (out, &x) in centred.iter_mut().zip(frame.iter()) {
                *out = x - mean;
            }
            if let Some(hz) = pitch_of(&centred, rate) {
                let semitone = (69.0 + 12.0 * (hz / 440.0).log2()).round();
                counts[semitone.clamp(0.0, 127.0) as usize] += 1;
            }
        }
        let lowest = counts.iter().position(|&n| n > 0)?;
        let highest = counts.iter().rposition(|&n| n > 0)?;
        let histogram = Self { lowest: lowest as u8, counts: counts[lowest..=highest].to_vec() };
        (histogram.frames() >= ENOUGH_FRAMES).then_some(histogram)
    }

    /// Add `other`'s windows to these.
    pub fn merge(&mut self, other: &Self) {
        if other.counts.is_empty() {
            return;
        }
        if self.counts.is_empty() {
            *self = other.clone();
            return;
        }
        if other.lowest < self.lowest {
            let below = usize::from(self.lowest - other.lowest);
            self.counts.splice(0..0, std::iter::repeat_n(0, below));
            self.lowest = other.lowest;
        }
        let at = usize::from(other.lowest - self.lowest);
        if self.counts.len() < at + other.counts.len() {
            self.counts.resize(at + other.counts.len(), 0);
        }
        for (mine, theirs) in self.counts[at..].iter_mut().zip(&other.counts) {
            *mine = mine.saturating_add(*theirs);
        }
    }

    /// How many windows had a pitch.
    pub fn frames(&self) -> u32 {
        self.counts.iter().fold(0, |all, &n| all.saturating_add(n))
    }

    /// The semitone `p` in a hundred of the windows are under, `p` from 0 to
    /// 100, taking each semitone's windows as spread evenly across it.
    pub fn percentile(&self, p: f64) -> Option<f64> {
        let total = self.frames();
        if total == 0 {
            return None;
        }
        let target = p.clamp(0.0, 100.0) / 100.0 * f64::from(total);
        let mut under = 0.0;
        for (i, &count) in self.counts.iter().enumerate() {
            let count = f64::from(count);
            if count > 0.0 && under + count >= target {
                let into = (target - under) / count;
                return Some(f64::from(self.lowest) + i as f64 - 0.5 + into);
            }
            under += count;
        }
        None
    }
}

/// The mean square of a window about its own mean.
fn power_of(frame: &[f32]) -> f64 {
    let n = frame.len() as f64;
    let mean = frame.iter().map(|&x| f64::from(x)).sum::<f64>() / n;
    frame.iter().map(|&x| (f64::from(x) - mean).powi(2)).sum::<f64>() / n
}

/// The weakest a window may be and be looked at: 6 dB over the line's own
/// quiet and no more than 25 dB under its talking. A line with no quiet in it
/// -- one held note -- has everything within 10 dB of its talking looked at.
fn gate_of(powers: &[f64]) -> Option<f64> {
    let mut heard: Vec<f64> = powers.iter().copied().filter(|p| *p >= SILENCE).collect();
    if heard.is_empty() {
        return None;
    }
    heard.sort_by(f64::total_cmp);
    let at = |p: usize| heard[(heard.len() - 1) * p / 100];
    let (quiet, talk) = (at(10), at(90));
    Some((quiet * 4.0).min(talk / 10.0).max(talk / 316.0).max(SILENCE))
}

/// The pitch of a window with its mean taken out, in Hz, from how like itself
/// it is at each delay. `None` when it has none.
fn pitch_of(x: &[f32], rate: f64) -> Option<f64> {
    let shortest = (rate / HIGHEST_HZ).floor() as usize;
    let longest = ((rate / LOWEST_HZ).ceil() as usize).min(x.len() / 2);
    if shortest < 1 || shortest >= longest {
        return None;
    }
    // The energy before each sample, so each delay's is two subtractions.
    let mut before = Vec::with_capacity(x.len() + 1);
    let mut total = 0f64;
    before.push(total);
    for &v in x {
        total += f64::from(v) * f64::from(v);
        before.push(total);
    }
    // One delay past each end, to tell a peak at the end from a slope.
    let alike: Vec<f64> = (shortest - 1..=longest + 1)
        .map(|lag| {
            let n = x.len() - lag;
            let energy = (before[n] * (total - before[lag])).sqrt();
            if energy > 0.0 { f64::from(dot(&x[..n], &x[lag..])) / energy } else { 0.0 }
        })
        .collect();
    let peaks =
        || (1..alike.len() - 1).filter(|&i| alike[i] >= alike[i - 1] && alike[i] > alike[i + 1]);
    let best = peaks().map(|i| alike[i]).fold(0.0, f64::max);
    if best < VOICED {
        return None;
    }
    let i = peaks().find(|&i| alike[i] >= best * NEAR_BEST)?;
    // Where the top of a parabola through the peak and its neighbours is.
    let (a, b, c) = (alike[i - 1], alike[i], alike[i + 1]);
    let bend = a - 2.0 * b + c;
    let shift = if bend < 0.0 { 0.5 * (a - c) / bend } else { 0.0 };
    let hz = rate / ((shortest - 1 + i) as f64 + shift);
    (LOWEST_HZ..=HIGHEST_HZ).contains(&hz).then_some(hz)
}

/// The sum of the products, in eight lanes so the compiler can do eight at
/// once: this is nearly all the time pitch takes.
fn dot(a: &[f32], b: &[f32]) -> f32 {
    const LANES: usize = 8;
    let mut lanes = [0f32; LANES];
    let (a, a_tail) = a.as_chunks::<LANES>();
    let (b, b_tail) = b[..a.len() * LANES + a_tail.len()].as_chunks::<LANES>();
    for (x, y) in a.iter().zip(b) {
        for i in 0..LANES {
            lanes[i] += x[i] * y[i];
        }
    }
    let tail: f32 = a_tail.iter().zip(b_tail).map(|(x, y)| x * y).sum();
    lanes.iter().sum::<f32>() + tail
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A tone at `hz` with its second and third harmonics, as a voice has.
    fn tone(hz: f64, ms: u64, amplitude: f64) -> Vec<i16> {
        (0..ms * 16)
            .map(|i| {
                let t = 2.0 * std::f64::consts::PI * hz * i as f64 / 16_000.0;
                let wave = t.sin() + 0.6 * (2.0 * t).sin() + 0.4 * (3.0 * t).sin();
                (amplitude * wave / 2.0) as i16
            })
            .collect()
    }

    fn median(samples: &[i16]) -> f64 {
        PitchHistogram::of(samples, 16_000).unwrap().percentile(50.0).unwrap()
    }

    #[test]
    fn a_tone_lands_on_its_semitone_and_not_an_octave_off() {
        // 120 Hz is half way between semitones 46 and 47; 220 Hz is 57.
        for amplitude in [300.0, 8_000.0] {
            let low = median(&tone(120.0, 1_000, amplitude));
            assert!((low - 46.5).abs() <= 0.6, "{low}");
            let high = median(&tone(220.0, 1_000, amplitude));
            assert!((high - 57.0).abs() <= 0.5, "{high}");
        }
        // The ends of what is looked for.
        assert!((median(&tone(65.0, 1_000, 8_000.0)) - 36.0).abs() <= 1.0);
        assert!((median(&tone(440.0, 1_000, 8_000.0)) - 69.0).abs() <= 0.6);
    }

    #[test]
    fn silence_noise_and_a_moment_have_no_pitch() {
        assert_eq!(PitchHistogram::of(&[], 16_000), None);
        assert_eq!(PitchHistogram::of(&vec![0; 32_000], 16_000), None);
        let mut state = 9u32;
        let hiss: Vec<i16> = (0..32_000)
            .map(|_| {
                state ^= state << 13;
                state ^= state >> 17;
                state ^= state << 5;
                (state % 4_000) as i16 - 2_000
            })
            .collect();
        assert_eq!(PitchHistogram::of(&hiss, 16_000), None);
        // 120 ms is five windows, under the ten it takes.
        assert_eq!(PitchHistogram::of(&tone(220.0, 120, 8_000.0), 16_000), None);
    }

    #[test]
    fn the_quiet_between_words_is_not_counted() {
        let mut speech = tone(220.0, 1_000, 8_000.0);
        let alone = PitchHistogram::of(&speech, 16_000).unwrap().frames();
        // A faint hum, 46 dB under the voice.
        speech.extend(tone(100.0, 1_000, 40.0));
        let both = PitchHistogram::of(&speech, 16_000).unwrap();
        assert!(both.frames() <= alone + 2, "{} of {alone}", both.frames());
        assert!((both.percentile(100.0).unwrap() - 57.0).abs() <= 0.5);
    }

    #[test]
    fn histograms_add_up_whichever_way_round() {
        let low = PitchHistogram { lowest: 40, counts: vec![2, 0, 1] };
        let high = PitchHistogram { lowest: 45, counts: vec![4] };
        let sum = PitchHistogram { lowest: 40, counts: vec![2, 0, 1, 0, 0, 4] };
        let mut a = low.clone();
        a.merge(&high);
        assert_eq!(a, sum);
        let mut b = high.clone();
        b.merge(&low);
        assert_eq!(b, sum);
        assert_eq!(b.frames(), 7);
        let mut none = PitchHistogram::default();
        none.merge(&low);
        none.merge(&PitchHistogram::default());
        assert_eq!(none, low);
    }

    #[test]
    fn a_percentile_is_found_inside_its_semitone() {
        let histogram = PitchHistogram { lowest: 50, counts: vec![10, 0, 10] };
        assert_eq!(histogram.percentile(0.0), Some(49.5));
        assert_eq!(histogram.percentile(25.0), Some(50.0));
        assert_eq!(histogram.percentile(75.0), Some(52.0));
        assert_eq!(histogram.percentile(100.0), Some(52.5));
        assert_eq!(PitchHistogram::default().percentile(50.0), None);
    }
}
