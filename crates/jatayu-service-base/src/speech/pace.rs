//! The pause after a sentence, made the same whichever voice said it.
//!
//! Each model leaves its own silence round a clip, and they are nothing
//! alike: measured on the same sentences, Phonon starts at once and leaves
//! half a second to three quarters after every one, so a reply of short
//! sentences dragged; Kokoro, through sherpa-onnx, leaves a third of a second
//! before and nearly half after. Played back to back, neither is a pause a
//! person would leave. So the silence a voice made is cut back to the speech
//! in it, with a moment either side for the breath and the decay, and the
//! pause [`script::pause_after`](crate::speech::script::pause_after) asks
//! for is added after. The edges are faded, so a clip that starts or stops
//! on a sample that is not silence -- Phonon opens every clip with a faint
//! thump -- does not click.
//!
//! Only the edges: a pause inside a clip, at a comma or between two short
//! sentences said together, is the voice's own.
//!
//! A clip that comes a piece at a time ([`Pacer`]) is treated the same as it
//! comes: nothing goes out before the speech in it starts, and a quiet in it is
//! kept back until there is speech after it, since only then is it known to be a
//! pause and not the end.

use super::synth::Speech;
use std::time::Duration;

/// How finely the level is measured.
const FRAME: Duration = Duration::from_millis(10);
/// Quieter than this far under the loudest frame is silence: well under
/// the softest consonant, well over a model's hiss.
const QUIET_DB: f32 = -50.0;
/// Speech starts with this many frames in a row over the line, so that a
/// click on its own before it is not taken for its start.
const ONSET_FRAMES: usize = 3;
/// Kept before the speech starts: a soft onset ("h") that measures under the
/// line, and room for the fade.
const LEAD: Duration = Duration::from_millis(30);
/// Kept after the speech ends: the decay of the last sound.
const TAIL: Duration = Duration::from_millis(80);
/// The level, of a sample's 32768, under which a clip still being made is
/// quiet however quiet it has been so far: [`QUIET_DB`] under a voice at an
/// ordinary level. Of a whole clip the loudest moment is known, and this is not
/// needed.
const QUIET_SO_FAR: f32 = 25.0;
const FADE_IN: Duration = Duration::from_millis(8);
const FADE_OUT: Duration = Duration::from_millis(30);

fn samples_in(duration: Duration, rate: u32) -> usize {
    (duration.as_secs_f64() * f64::from(rate)).round() as usize
}

/// `speech` with its own silence cut back to the speech in it, faded in and
/// out, and `pause` of silence after. A clip with no sound in it is handed
/// back as it is, the pause added.
pub fn paced(speech: Speech, pause: Duration) -> Speech {
    let Speech { mut samples, sample_rate } = speech;
    if sample_rate == 0 {
        return Speech { samples, sample_rate };
    }
    if let Some((start, end)) = speech_span(&samples, sample_rate) {
        samples.truncate(end);
        samples.drain(..start);
        fade(&mut samples, sample_rate);
    }
    samples.resize(samples.len() + samples_in(pause, sample_rate), 0);
    Speech { samples, sample_rate }
}

/// [`paced`], for a clip that comes a piece at a time: what may be played of
/// it so far, as each piece comes, and the rest at the end.
pub struct Pacer {
    pause: Duration,
    rate: u32,
    /// All of the clip so far.
    samples: Vec<i16>,
    /// The level of each whole [`FRAME`] of it.
    levels: Vec<f32>,
    loudest: f32,
    /// The end of the last frame with speech in it.
    spoken: usize,
    /// How much of `samples` has gone out or been cut: `None` until the speech
    /// in it has started.
    sent: Option<usize>,
}

impl Pacer {
    pub fn new(pause: Duration) -> Self {
        Self {
            pause,
            rate: 0,
            samples: Vec::new(),
            levels: Vec::new(),
            loudest: 0.0,
            spoken: 0,
            sent: None,
        }
    }

    /// The next piece of the clip: what may be played now, if anything.
    pub fn push(&mut self, piece: Speech) -> Option<Speech> {
        self.take(piece);
        if self.rate == 0 {
            return None;
        }
        let from = match self.sent {
            Some(sent) => sent,
            None => {
                let line = self.line();
                let first =
                    self.levels.windows(ONSET_FRAMES).position(|w| w.iter().all(|&l| l > line))?;
                (first * self.frame()).saturating_sub(samples_in(LEAD, self.rate))
            }
        };
        // As far as the last of the speech and what is always kept after it,
        // and never the last moment of what there is, which is faded if it
        // turns out to be the end.
        let kept = samples_in(TAIL, self.rate).saturating_sub(samples_in(FADE_OUT, self.rate));
        let last = self.samples.len().saturating_sub(samples_in(FADE_OUT, self.rate));
        let to = (self.spoken + kept).min(last);
        // The first of it holds the whole of its fade.
        let least = if self.sent.is_none() { 2 * samples_in(FADE_IN, self.rate) } else { 1 };
        if to < from + least {
            return None;
        }
        let mut samples = self.samples[from..to].to_vec();
        if self.sent.is_none() {
            fade_in(&mut samples, samples_in(FADE_IN, self.rate));
        }
        self.sent = Some(to);
        Some(Speech { samples, sample_rate: self.rate })
    }

    /// The last piece, which may have nothing in it: the rest of the clip, its
    /// own silence cut back, faded out, and the pause after it.
    pub fn finish(mut self, last: Speech) -> Speech {
        self.take(last);
        let Some(sent) = self.sent else {
            // Nothing of it has gone out: a whole clip, like any other.
            return paced(Speech { samples: self.samples, sample_rate: self.rate }, self.pause);
        };
        // The frame that was never filled is speech as far as anybody knows.
        let part = self.samples.len() % self.frame();
        if part > 0 && level(&self.samples[self.samples.len() - part..]) > self.line() {
            self.spoken = self.samples.len();
        }
        let end = (self.spoken + samples_in(TAIL, self.rate))
            .max(sent + samples_in(FADE_OUT, self.rate))
            .min(self.samples.len());
        let mut samples = self.samples.get(sent..end).unwrap_or_default().to_vec();
        let over = samples_in(FADE_OUT, self.rate).min(samples.len());
        fade_out(&mut samples, over);
        samples.resize(samples.len() + samples_in(self.pause, self.rate), 0);
        Speech { samples, sample_rate: self.rate }
    }

    fn frame(&self) -> usize {
        samples_in(FRAME, self.rate).max(1)
    }

    /// Louder than this is speech, by the loudest there has been so far.
    fn line(&self) -> f32 {
        (self.loudest * quiet()).max(QUIET_SO_FAR)
    }

    fn take(&mut self, piece: Speech) {
        if piece.sample_rate > 0 && self.rate == 0 {
            self.rate = piece.sample_rate;
        }
        self.samples.extend(piece.samples);
        if self.rate == 0 {
            return;
        }
        let frame = self.frame();
        while let Some(next) =
            self.samples.get(self.levels.len() * frame..(self.levels.len() + 1) * frame)
        {
            let level = level(next);
            self.levels.push(level);
            self.loudest = self.loudest.max(level);
            if level > self.line() {
                self.spoken = self.levels.len() * frame;
            }
        }
    }
}

/// How loud `samples` are, on the whole.
fn level(samples: &[i16]) -> f32 {
    (samples.iter().map(|&s| f32::from(s).powi(2)).sum::<f32>() / samples.len().max(1) as f32)
        .sqrt()
}

/// [`QUIET_DB`], as a share of the loudest.
fn quiet() -> f32 {
    10f32.powf(QUIET_DB / 20.0)
}

/// Where the speech in `samples` starts and ends, with [`LEAD`] and [`TAIL`]
/// round it, or `None` when there is none.
fn speech_span(samples: &[i16], rate: u32) -> Option<(usize, usize)> {
    let frame = samples_in(FRAME, rate).max(1);
    let levels: Vec<f32> = samples.chunks(frame).map(level).collect();
    let loudest = levels.iter().copied().fold(0.0f32, f32::max);
    if loudest < 1.0 {
        return None;
    }
    let line = loudest * quiet();
    let loud: Vec<bool> = levels.iter().map(|&l| l > line).collect();
    let first = (0..loud.len())
        .find(|&i| loud[i..(i + ONSET_FRAMES).min(loud.len())].iter().all(|&l| l))
        .or_else(|| loud.iter().position(|&l| l))?;
    let last = loud.iter().rposition(|&l| l)?;
    let start = (first * frame).saturating_sub(samples_in(LEAD, rate));
    let end = ((last + 1) * frame + samples_in(TAIL, rate)).min(samples.len());
    (start < end).then_some((start, end))
}

/// A straight ramp up at the start and down at the end.
fn fade(samples: &mut [i16], rate: u32) {
    let half = samples.len() / 2;
    fade_in(samples, samples_in(FADE_IN, rate).min(half));
    fade_out(samples, samples_in(FADE_OUT, rate).min(half));
}

/// Up from nothing over the first `over` samples.
fn fade_in(samples: &mut [i16], over: usize) {
    for (i, s) in samples.iter_mut().take(over).enumerate() {
        *s = (f32::from(*s) * i as f32 / over as f32) as i16;
    }
}

/// Down to nothing over the last `over` samples.
fn fade_out(samples: &mut [i16], over: usize) {
    for (i, s) in samples.iter_mut().rev().take(over).enumerate() {
        *s = (f32::from(*s) * i as f32 / over as f32) as i16;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 24_000;

    fn ms(n: u64) -> usize {
        samples_in(Duration::from_millis(n), RATE)
    }

    /// A tone `loud_ms` long with `before` and `after` of silence round it.
    fn clip(before: u64, loud_ms: u64, after: u64) -> Speech {
        let mut samples = vec![0i16; ms(before)];
        samples.extend((0..ms(loud_ms)).map(|i| {
            let t = i as f32 / RATE as f32;
            (8000.0 * (2.0 * std::f32::consts::PI * 220.0 * t).sin()) as i16
        }));
        samples.extend(vec![0i16; ms(after)]);
        Speech { samples, sample_rate: RATE }
    }

    #[test]
    fn a_voice_s_own_silence_is_cut_back_and_the_pause_asked_for_added() {
        // Kokoro's shape: a third of a second before, nearly half after.
        let out = paced(clip(320, 1000, 460), Duration::from_millis(300));
        let expected = ms(30) + ms(1000) + ms(80) + ms(300);
        let slack = ms(20);
        assert!(
            out.samples.len().abs_diff(expected) <= slack,
            "{} vs {expected}",
            out.samples.len()
        );
        // Phonon's: nothing before, three quarters of a second after.
        let out = paced(clip(0, 1000, 730), Duration::from_millis(300));
        let expected = ms(1000) + ms(80) + ms(300);
        assert!(
            out.samples.len().abs_diff(expected) <= slack,
            "{} vs {expected}",
            out.samples.len()
        );
        // Ends in the silence asked for.
        assert!(out.samples[out.samples.len() - ms(300)..].iter().all(|&s| s == 0));
    }

    #[test]
    fn the_edges_are_faded_so_nothing_clicks() {
        let out = paced(clip(0, 500, 0), Duration::ZERO);
        assert_eq!(out.samples[0], 0);
        assert_eq!(*out.samples.last().unwrap(), 0);
        let loudest = out.samples.iter().map(|s| s.unsigned_abs()).max().unwrap();
        assert!(out.samples[1..10].iter().all(|s| s.unsigned_abs() < loudest / 4));
    }

    #[test]
    fn a_click_before_the_speech_is_not_its_start() {
        let mut speech = clip(150, 600, 100);
        for s in &mut speech.samples[..ms(10)] {
            *s = -300;
        }
        let out = paced(speech, Duration::ZERO);
        // Cut to just before the tone: the click is gone with the silence.
        assert!(out.samples.len() <= ms(30 + 600 + 80 + 20), "{}", out.samples.len());
    }

    #[test]
    fn a_clip_with_no_sound_keeps_what_it_had_and_gains_the_pause() {
        let silent = Speech { samples: vec![0; ms(200)], sample_rate: RATE };
        assert_eq!(paced(silent, Duration::from_millis(100)).samples.len(), ms(300));
        let none = Speech { samples: Vec::new(), sample_rate: 0 };
        assert!(paced(none, Duration::from_millis(100)).samples.is_empty());
    }

    /// `clip` through a [`Pacer`], `piece` samples at a time: each piece that
    /// came out, the last one with the pause.
    fn in_pieces(clip: &Speech, piece: usize, pause: Duration) -> Vec<Vec<i16>> {
        let mut pacer = Pacer::new(pause);
        let mut out = Vec::new();
        for samples in clip.samples.chunks(piece) {
            let piece = Speech { samples: samples.to_vec(), sample_rate: RATE };
            out.extend(pacer.push(piece).map(|p| p.samples));
        }
        let last = pacer.finish(Speech { samples: Vec::new(), sample_rate: RATE });
        assert_eq!(last.sample_rate, RATE);
        out.push(last.samples);
        out
    }

    #[test]
    fn a_clip_in_pieces_comes_out_as_the_whole_of_it_would() {
        let pause = Duration::from_millis(300);
        for (before, after) in [(0, 0), (0, 730), (320, 460), (45, 5)] {
            // Two stretches of speech, with a pause of the voice's own between.
            let mut whole = clip(before, 700, 240);
            whole.samples.extend(clip(0, 500, after).samples);
            let expected = paced(whole.clone(), pause).samples;
            for piece in [ms(7), ms(66), ms(533), whole.samples.len()] {
                let pieces = in_pieces(&whole, piece, pause);
                assert_eq!(pieces.concat(), expected, "{before} {after}, {piece} at a time");
            }
        }
    }

    #[test]
    fn a_quiet_waits_to_be_known_for_a_pause_before_it_goes_out() {
        let mut pacer = Pacer::new(Duration::ZERO);
        assert!(pacer.push(clip(200, 0, 0)).is_none(), "nothing has been said yet");
        let first = pacer.push(clip(0, 400, 0)).expect("speech goes out as it comes");
        assert!(first.samples.len() < ms(30 + 400), "not the silence before it");
        let tail = pacer.push(clip(0, 0, 400)).map_or(0, |p| p.samples.len());
        assert!(tail <= ms(90), "only what is always kept after speech: {tail}");
        assert!(pacer.push(clip(0, 0, 400)).is_none(), "still perhaps the end");
        let more = pacer.push(clip(0, 200, 0)).expect("a pause after all");
        assert!(more.samples.len() > ms(700), "and all of it is kept");
    }

    #[test]
    fn a_clip_in_pieces_with_no_sound_is_the_pause() {
        let silent = Speech { samples: vec![0; ms(200)], sample_rate: RATE };
        let pieces = in_pieces(&silent, ms(50), Duration::from_millis(100));
        assert_eq!(pieces.len(), 1);
        assert_eq!(pieces[0].len(), ms(300));
        let nothing = Pacer::new(Duration::from_millis(100));
        let none = nothing.finish(Speech { samples: Vec::new(), sample_rate: 0 });
        assert!(none.samples.is_empty());
    }
}
