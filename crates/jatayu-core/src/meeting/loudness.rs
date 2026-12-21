//! How loud speech was, measured from a recording's samples.
//!
//! In dBFS: relative to the loudest a recording can hold, which is 0. It is
//! not a sound level in a room, which would need a calibrated microphone.

/// 100 ms at 16 kHz.
const WINDOW: usize = 1_600;

/// Quieter than this, in dBFS, is no speech at all.
const SILENCE_DB: f64 = -60.0;

/// How far under the average a window may be and still be speech, as a ratio
/// of powers: 10 dB, the relative gate of ITU-R BS.1770.
const BELOW_MEAN: f64 = 10.0;

/// The level of the speech in `samples` (16 kHz mono), in dBFS to one
/// decimal place: the median over the 100 ms windows somebody is talking in,
/// so pauses do not pull it down nor a laugh up. `None` when nothing in it
/// is loud enough to be speech.
pub fn speech_level_db(samples: &[i16]) -> Option<f32> {
    let floor = 10f64.powf(SILENCE_DB / 10.0);
    let mut powers: Vec<f64> = samples
        .chunks(WINDOW)
        // A shorter tail says too little to count as a window.
        .filter(|w| w.len() >= WINDOW / 2)
        .map(mean_square)
        .filter(|p| *p >= floor)
        .collect();
    if powers.is_empty() {
        return None;
    }
    // The loudest window is never under the mean, so some always survive.
    let gate = powers.iter().sum::<f64>() / powers.len() as f64 / BELOW_MEAN;
    powers.retain(|p| *p >= gate);
    powers.sort_by(f64::total_cmp);
    let middle = powers.len() / 2;
    let db = |p: f64| 10.0 * p.log10();
    let median = if powers.len().is_multiple_of(2) {
        (db(powers[middle - 1]) + db(powers[middle])) / 2.0
    } else {
        db(powers[middle])
    };
    Some(((median * 10.0).round() / 10.0) as f32)
}

/// The power of a window, with full scale as 1.
fn mean_square(window: &[i16]) -> f64 {
    let sum: f64 = window.iter().map(|&s| (f64::from(s) / 32_768.0).powi(2)).sum();
    sum / window.len() as f64
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 440 Hz tone: a whole number of cycles to every window.
    fn sine(amplitude: f64, windows: usize) -> Vec<i16> {
        (0..windows * WINDOW)
            .map(|i| {
                let phase = 2.0 * std::f64::consts::PI * 440.0 * i as f64 / 16_000.0;
                (amplitude * phase.sin()).round() as i16
            })
            .collect()
    }

    #[test]
    fn silence_and_nothing_have_no_level() {
        assert_eq!(speech_level_db(&[]), None);
        assert_eq!(speech_level_db(&vec![0; 16_000]), None);
        assert_eq!(speech_level_db(&sine(10.0, 10)), None);
    }

    #[test]
    fn a_sine_reads_as_its_power() {
        // Half of full scale, and the sine's 3 dB under its peak.
        assert_eq!(speech_level_db(&sine(16_384.0, 10)), Some(-9.0));
    }

    #[test]
    fn pauses_do_not_pull_the_level_down() {
        let talk = sine(3_277.0, 10);
        let mut paused = talk.clone();
        paused.extend(vec![0; 3 * talk.len()]);
        paused.extend(&talk);
        assert_eq!(speech_level_db(&paused), speech_level_db(&talk));
    }

    #[test]
    fn a_short_loud_burst_does_not_move_it() {
        let talk = sine(3_277.0, 20);
        let mut burst = talk.clone();
        burst.extend(sine(32_767.0, 1));
        assert_eq!(speech_level_db(&burst), speech_level_db(&talk));
    }

    #[test]
    fn a_tail_counts_only_when_at_least_half_a_window() {
        let tone = sine(3_277.0, 1);
        assert_eq!(speech_level_db(&tone[..WINDOW / 2 - 1]), None);
        assert!(speech_level_db(&tone[..WINDOW / 2]).is_some());
    }
}
