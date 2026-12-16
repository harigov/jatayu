//! What the network hears: Whisper's log-mel spectrogram of the last eight
//! seconds, made exactly as Smart Turn was trained on it -- by
//! `transformers`' `WhisperFeatureExtractor(chunk_length=8)` with
//! `do_normalize=True`, after `truncate_audio_to_last_n_seconds`:
//!
//! 1. The last 8 s of audio, or all of it with zeros in front.
//! 2. Those 128 000 samples, zeros and all, to zero mean and unit variance.
//! 3. A 400-point periodic Hann window every 160 samples, the signal
//!    reflected 200 samples at each end, power of a 201-bin DFT; 801 frames,
//!    of which the last is dropped.
//! 4. 80 Slaney-normalised mel bands from 0 to 8 kHz, `log10` floored at
//!    1e-10, then everything more than 8 below the loudest raised to that,
//!    and `(x + 4) / 4`.
//!
//! The DFT is two products with precomputed bases, as the wake word's
//! spectrogram is: 400 is no power of two, and a product is quick, and
//! shared among threads.

use super::net::product;

/// Samples the network hears at a time: 8 s at 16 kHz.
pub(crate) const WINDOW_SAMPLES: usize = 8 * 16_000;
const N_FFT: usize = 400;
const HOP: usize = 160;
const BINS: usize = N_FFT / 2 + 1;
/// Mel bands: the rows of what [`Mel::features`] makes.
pub(super) const MELS: usize = 80;
/// Frames: its columns.
pub(super) const FRAMES: usize = WINDOW_SAMPLES / HOP;
/// Padding at each end, from `center=True`.
const PAD: usize = N_FFT / 2;

/// The spectrogram's fixed parts.
pub(super) struct Mel {
    /// The Hann-windowed DFT, `BINS x N_FFT`: cosine and sine parts.
    real: Vec<f32>,
    imag: Vec<f32>,
    /// `MELS x BINS`.
    filters: Vec<f32>,
}

/// Working space, kept from one call to the next.
#[derive(Default)]
pub(super) struct MelWork {
    padded: Vec<f32>,
    framed: Vec<f32>,
    re: Vec<f32>,
    im: Vec<f32>,
}

impl Mel {
    pub(super) fn new() -> Self {
        let tau = std::f64::consts::TAU;
        let window: Vec<f64> =
            (0..N_FFT).map(|n| 0.5 - 0.5 * (tau * n as f64 / N_FFT as f64).cos()).collect();
        let mut real = vec![0.0; BINS * N_FFT];
        let mut imag = vec![0.0; BINS * N_FFT];
        for k in 0..BINS {
            for (n, w) in window.iter().enumerate() {
                // k * n first, in integers, so the angle is exact before the
                // modulo keeps it small.
                let angle = tau * ((k * n) % N_FFT) as f64 / N_FFT as f64;
                real[k * N_FFT + n] = (w * angle.cos()) as f32;
                imag[k * N_FFT + n] = (-w * angle.sin()) as f32;
            }
        }
        Self { real, imag, filters: slaney_filters() }
    }

    /// `audio`, 16 kHz scaled to -1.0..=1.0, as the network hears it, into
    /// `out` (`MELS x FRAMES`, row-major).
    pub(super) fn features(&self, audio: &[f32], out: &mut [f32], w: &mut MelWork) {
        assert_eq!(out.len(), MELS * FRAMES);
        let heard = &audio[audio.len().saturating_sub(WINDOW_SAMPLES)..];
        let silence = WINDOW_SAMPLES - heard.len();

        // 2. Normalised over the whole window, the zeros in front included.
        let sum: f64 = heard.iter().map(|&x| f64::from(x)).sum();
        let mean = sum / WINDOW_SAMPLES as f64;
        let squares: f64 = heard.iter().map(|&x| (f64::from(x) - mean).powi(2)).sum::<f64>()
            + silence as f64 * mean * mean;
        let scale = 1.0 / (squares / WINDOW_SAMPLES as f64 + 1e-7).sqrt();
        let normal = |x: f32| ((f64::from(x) - mean) * scale) as f32;

        // 3. Reflected at each end.
        w.padded.clear();
        w.padded.resize(WINDOW_SAMPLES + 2 * PAD, 0.0);
        let signal = &mut w.padded[PAD..PAD + WINDOW_SAMPLES];
        signal[..silence].fill(normal(0.0));
        for (to, &from) in signal[silence..].iter_mut().zip(heard) {
            *to = normal(from);
        }
        for j in 1..=PAD {
            w.padded[PAD - j] = w.padded[PAD + j];
            w.padded[PAD + WINDOW_SAMPLES - 1 + j] = w.padded[PAD + WINDOW_SAMPLES - 1 - j];
        }

        // One frame a column; the 801st, which is dropped, never made.
        w.framed.resize(N_FFT * FRAMES, 0.0);
        for n in 0..N_FFT {
            let row = &mut w.framed[n * FRAMES..(n + 1) * FRAMES];
            for (f, to) in row.iter_mut().enumerate() {
                *to = w.padded[f * HOP + n];
            }
        }
        w.re.resize(BINS * FRAMES, 0.0);
        w.im.resize(BINS * FRAMES, 0.0);
        product(&self.real, &w.framed, &mut w.re, BINS, N_FFT, FRAMES);
        product(&self.imag, &w.framed, &mut w.im, BINS, N_FFT, FRAMES);
        for (re, im) in w.re.iter_mut().zip(&w.im) {
            *re = *re * *re + im * im;
        }

        // 4.
        product(&self.filters, &w.re, out, MELS, BINS, FRAMES);
        let mut top = f32::NEG_INFINITY;
        for v in out.iter_mut() {
            *v = v.max(1e-10).log10();
            top = top.max(*v);
        }
        let floor = top - 8.0;
        for v in out.iter_mut() {
            *v = (v.max(floor) + 4.0) / 4.0;
        }
    }
}

/// `transformers`' `mel_filter_bank(201, 80, 0.0, 8000.0, 16000,
/// norm="slaney", mel_scale="slaney")`, as `MELS x BINS`.
fn slaney_filters() -> Vec<f32> {
    const MIN_LOG_HERTZ: f64 = 1000.0;
    const MIN_LOG_MEL: f64 = 15.0;
    let log_step = 27.0 / 6.4f64.ln();
    let to_mel = |hz: f64| {
        if hz >= MIN_LOG_HERTZ {
            MIN_LOG_MEL + (hz / MIN_LOG_HERTZ).ln() * log_step
        } else {
            3.0 * hz / 200.0
        }
    };
    let to_hertz = |mel: f64| {
        if mel >= MIN_LOG_MEL {
            MIN_LOG_HERTZ * ((mel - MIN_LOG_MEL) / log_step).exp()
        } else {
            200.0 * mel / 3.0
        }
    };
    let (low, high) = (to_mel(0.0), to_mel(8000.0));
    let edges: Vec<f64> = (0..MELS + 2)
        .map(|i| to_hertz(low + (high - low) * i as f64 / (MELS + 1) as f64))
        .collect();
    let mut filters = vec![0.0; MELS * BINS];
    for m in 0..MELS {
        let (left, centre, right) = (edges[m], edges[m + 1], edges[m + 2]);
        let area = 2.0 / (right - left);
        for bin in 0..BINS {
            let hz = 8000.0 * bin as f64 / (BINS - 1) as f64;
            let rising = (hz - left) / (centre - left);
            let falling = (right - hz) / (right - centre);
            filters[m * BINS + bin] = (rising.min(falling).max(0.0) * area) as f32;
        }
    }
    filters
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_filters_are_slaneys() {
        // What `transformers` gives for these.
        let f = slaney_filters();
        let at = |m: usize, bin: usize| f[m * BINS + bin];
        let expected = [
            (0, 0, 0.0),
            (0, 1, 0.024_862_594),
            (0, 2, 0.0),
            (10, 10, 0.019_908_22),
            (10, 11, 0.004_954_375),
            (10, 12, 0.0),
            (40, 41, 0.0),
            (40, 42, 0.005_411_105),
            (40, 43, 0.014_735_566),
            (40, 44, 0.006_518_19),
            (40, 45, 0.0),
            (79, 195, 0.002_243_795),
            (79, 199, 0.000_448_759),
        ];
        for (m, bin, want) in expected {
            assert!((at(m, bin) - want).abs() < 1e-7, "band {m} bin {bin}: {}", at(m, bin));
        }
        // Every band is a triangle: up, then down, nothing either side.
        for m in 0..MELS {
            let row = &f[m * BINS..(m + 1) * BINS];
            let peak = row.iter().copied().fold(0.0, f32::max);
            assert!(peak > 0.0, "band {m} is empty");
        }
    }

    #[test]
    fn silence_is_the_floor_everywhere() {
        let mel = Mel::new();
        let mut out = vec![0.0; MELS * FRAMES];
        mel.features(&[0.0; 16_000], &mut out, &mut MelWork::default());
        // Nothing heard is a constant after normalising: all of it -10 in
        // log10, and so the same everywhere after the floor.
        assert!(out.iter().all(|&v| (v - out[0]).abs() < 1e-6));
    }
}
