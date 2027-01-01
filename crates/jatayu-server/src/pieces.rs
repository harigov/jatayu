//! What a voice session says, on its way to another device: in pieces, and
//! squeezed.
//!
//! A sentence sent whole is heard when the last of it has arrived, and over a
//! home connection's way out that is a second or more after it could have
//! begun. So a client says in its `open` what it can take (`audio`), and is
//! sent speech as it is made:
//!
//! | It says | It is sent |
//! |---|---|
//! | nothing (an app from before this, or a server from before it reading a newer app) | each utterance whole, as it always was |
//! | [`PIECES`] | pieces, their rate brought down to [`PLAIN_RATE`] |
//! | [`PIECES`] and [`OPUS`] | pieces of Opus, a tenth of the bytes or less |
//!
//! A piece is the frame it always was ([`play_frame`]: utterance, sample rate,
//! samples), with two bits of the sample rate saying what is new about it:
//! [`MORE_FLAG`], there is more of this utterance to come, and [`OPUS_FLAG`],
//! what follows is packets ([`squeeze`]) and not samples. Neither is ever set
//! for a client that did not ask.
//!
//! [`Sending`] is this end and [`Receiving`] the other.

use jatayu_service::speech::pcm::{to_f32, to_i16};
use jatayu_service::speech::resample::PieceResampler;
use jatayu_service::speech::squeeze::{self, Squeezer, Unsqueezer};
use jatayu_service::voice::VoiceOutput;

use crate::frames::{Frame, bytes_to_samples, parse_play_bytes, play_bytes, play_frame};

/// In `audio`: this client plays an utterance as its pieces come.
pub const PIECES: &str = "pieces";
/// In `audio`: and can unsqueeze them.
pub const OPUS: &str = "opus";

const MORE_FLAG: u32 = 1 << 31;
const OPUS_FLAG: u32 = 1 << 30;

/// The rate of samples sent as they are, to a client with no codec: half the
/// bytes of a voice at 44.1 kHz, and all of speech but the very top of an "s".
const PLAIN_RATE: u32 = 24_000;

/// How much one frame holds at most: a second of a finished recording is
/// heard before the next has arrived.
const LONGEST_PIECE: f32 = 0.5;

/// What a client can take of what is said.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Takes {
    pieces: bool,
    opus: bool,
}

impl Takes {
    /// As its `open` says. A word this end does not know is nothing to it.
    pub fn from_words(words: &[String]) -> Self {
        let has = |word| words.iter().any(|w| w == word);
        let pieces = has(PIECES);
        Self { pieces, opus: pieces && squeeze::AVAILABLE && has(OPUS) }
    }

    /// What this build can take, for its own `open`.
    pub fn ours() -> Vec<String> {
        let mut words = vec![PIECES.to_string()];
        if squeeze::AVAILABLE {
            words.push(OPUS.to_string());
        }
        words
    }
}

/// The end that speaks: one a connection.
pub struct Sending {
    takes: Takes,
    now: Option<Underway>,
}

/// The utterance being said.
struct Underway {
    utterance: u64,
    way: Way,
}

enum Way {
    /// Kept until it is whole.
    Whole {
        samples: Vec<i16>,
        rate: u32,
    },
    Plain {
        resampler: PieceResampler,
        rate: u32,
    },
    Squeezed {
        resampler: PieceResampler,
        squeezer: Squeezer,
    },
}

impl Way {
    fn new(takes: Takes, rate: u32) -> Self {
        let whole = Self::Whole { samples: Vec::new(), rate };
        if !takes.pieces {
            return whole;
        }
        if takes.opus
            && let Some(squeezer) = Squeezer::new()
            && let Ok(resampler) = PieceResampler::new(rate, squeeze::RATE)
        {
            return Self::Squeezed { resampler, squeezer };
        }
        let to = rate.min(PLAIN_RATE);
        match PieceResampler::new(rate, to) {
            Ok(resampler) => Self::Plain { resampler, rate: to },
            Err(e) => {
                tracing::warn!(error = %e, rate, "speech that cannot be sent in pieces");
                whole
            }
        }
    }
}

impl Sending {
    pub fn new(takes: Takes) -> Self {
        Self { takes, now: None }
    }

    /// The frames for a piece of `utterance`, in order: none while there is
    /// not enough for one, and always one for the last, `more` being `false`.
    pub fn play(
        &mut self,
        utterance: u64,
        samples: Vec<i16>,
        sample_rate: u32,
        more: bool,
    ) -> Vec<Frame> {
        let mut now = match self.now.take() {
            Some(now) if now.utterance == utterance => now,
            _ => Underway { utterance, way: Way::new(self.takes, sample_rate) },
        };
        let frames = match &mut now.way {
            Way::Whole { samples: held, rate } => {
                held.extend_from_slice(&samples);
                if more { Vec::new() } else { vec![play_frame(utterance, *rate, held)] }
            }
            Way::Plain { resampler, rate } => {
                let ready = convert(resampler, &samples, more);
                in_pieces(&ready, *rate, more, |piece, more| {
                    let mut bytes = Vec::new();
                    crate::frames::samples_to_bytes(piece, &mut bytes);
                    (!more || !bytes.is_empty())
                        .then(|| play_bytes(utterance, flagged(*rate, more, false), &bytes))
                })
            }
            Way::Squeezed { resampler, squeezer } => {
                let ready = convert(resampler, &samples, more);
                in_pieces(&ready, squeeze::RATE, more, |piece, more| {
                    let packets = squeezer.push(piece, !more);
                    (!more || !packets.is_empty()).then(|| {
                        play_bytes(utterance, flagged(squeeze::RATE, more, true), &packets)
                    })
                })
            }
        };
        if more {
            self.now = Some(now);
        }
        frames
    }

    /// What was being said has been thrown away.
    pub fn clear(&mut self) {
        self.now = None;
    }
}

fn flagged(rate: u32, more: bool, opus: bool) -> u32 {
    rate | if more { MORE_FLAG } else { 0 } | if opus { OPUS_FLAG } else { 0 }
}

/// The next of it at the rate it is sent at. What will not convert is left
/// out: silence in its place would be no better, and the end must still come.
fn convert(resampler: &mut PieceResampler, samples: &[i16], more: bool) -> Vec<i16> {
    match resampler.push(&to_f32(samples), !more) {
        Ok(ready) => to_i16(&ready),
        Err(e) => {
            tracing::warn!(error = %e, "a piece of speech could not be sent");
            Vec::new()
        }
    }
}

/// `frame` for every [`LONGEST_PIECE`] of `samples`, told whether more follows
/// it. At least once, so that an end with nothing in it is an end all the same.
fn in_pieces(
    samples: &[i16],
    rate: u32,
    more: bool,
    mut frame: impl FnMut(&[i16], bool) -> Option<Frame>,
) -> Vec<Frame> {
    let longest = ((rate as f32 * LONGEST_PIECE) as usize).max(1);
    let last = samples.len().div_ceil(longest).max(1) - 1;
    (0..=last)
        .filter_map(|i| {
            let piece = &samples[i * longest..((i + 1) * longest).min(samples.len())];
            frame(piece, more || i < last)
        })
        .collect()
}

/// The end that plays: one a connection.
#[derive(Default)]
pub struct Receiving {
    /// The utterance being unsqueezed.
    now: Option<(u64, Unsqueezer)>,
}

impl Receiving {
    /// The piece in a binary frame; `None` for what is not one.
    pub fn read(&mut self, bytes: &[u8]) -> Option<VoiceOutput> {
        let (utterance, rate, body) = parse_play_bytes(bytes)?;
        let more = rate & MORE_FLAG != 0;
        let samples = if rate & OPUS_FLAG == 0 {
            bytes_to_samples(body)
        } else {
            let unsqueezer = match self.now.take() {
                Some((of, unsqueezer)) if of == utterance => Some(unsqueezer),
                _ => Unsqueezer::new(),
            };
            // Without one this was never asked for; an empty piece still says
            // when the utterance is over.
            unsqueezer.map_or_else(Vec::new, |mut unsqueezer| {
                let samples = unsqueezer.push(body);
                if more {
                    self.now = Some((utterance, unsqueezer));
                }
                samples
            })
        };
        let sample_rate = rate & !(MORE_FLAG | OPUS_FLAG);
        Some(VoiceOutput::Play { utterance, samples, sample_rate, more })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn takes(words: &[&str]) -> Takes {
        Takes::from_words(&words.iter().map(|w| w.to_string()).collect::<Vec<_>>())
    }

    fn tone(rate: u32, seconds: f32) -> Vec<i16> {
        (0..(rate as f32 * seconds) as usize)
            .map(|i| {
                let t = i as f32 / rate as f32;
                (9000.0 * (2.0 * std::f32::consts::PI * 220.0 * t).sin()) as i16
            })
            .collect()
    }

    /// What one frame carries, for a client reading with `receiving`.
    fn heard(receiving: &mut Receiving, frame: &Frame) -> (u64, Vec<i16>, u32, bool) {
        let Frame::Binary(bytes) = frame else { panic!("speech is binary") };
        match receiving.read(bytes) {
            Some(VoiceOutput::Play { utterance, samples, sample_rate, more }) => {
                (utterance, samples, sample_rate, more)
            }
            other => panic!("expected speech, got {other:?}"),
        }
    }

    /// A second of 44.1 kHz in tenths, as a voice makes it.
    fn said(sending: &mut Sending) -> Vec<Vec<Frame>> {
        let whole = tone(44_100, 1.0);
        let pieces = whole.chunks(4_410).count();
        whole
            .chunks(4_410)
            .enumerate()
            .map(|(i, piece)| sending.play(7, piece.to_vec(), 44_100, i + 1 < pieces))
            .collect()
    }

    #[test]
    fn an_app_that_says_nothing_gets_each_utterance_whole_and_as_it_was() {
        let sent = said(&mut Sending::new(Takes::default()));
        assert!(sent[..9].iter().all(Vec::is_empty));
        assert_eq!(sent[9], vec![play_frame(7, 44_100, &tone(44_100, 1.0))]);
    }

    #[test]
    fn an_app_with_no_codec_gets_pieces_at_the_lower_rate() {
        let sent = said(&mut Sending::new(takes(&[PIECES])));
        assert!(!sent[0].is_empty(), "the first is on its way before the second is made");
        let mut receiving = Receiving::default();
        let frames: Vec<_> = sent.iter().flatten().collect();
        let mut samples = 0;
        for (i, frame) in frames.iter().enumerate() {
            let (utterance, piece, rate, more) = heard(&mut receiving, frame);
            assert_eq!((utterance, rate, more), (7, PLAIN_RATE, i + 1 < frames.len()));
            samples += piece.len();
        }
        assert!(samples.abs_diff(PLAIN_RATE as usize) <= 1, "{samples}");
    }

    #[test]
    fn an_app_that_can_unsqueeze_gets_a_tenth_of_the_bytes() {
        if !squeeze::AVAILABLE {
            return;
        }
        let sent = said(&mut Sending::new(takes(&[PIECES, OPUS])));
        let mut receiving = Receiving::default();
        let frames: Vec<_> = sent.iter().flatten().collect();
        let (mut samples, mut bytes) = (0, 0);
        for (i, frame) in frames.iter().enumerate() {
            let Frame::Binary(raw) = frame else { panic!("speech is binary") };
            bytes += raw.len();
            let (_, piece, rate, more) = heard(&mut receiving, frame);
            assert_eq!((rate, more), (squeeze::RATE, i + 1 < frames.len()));
            samples += piece.len();
        }
        let expected = squeeze::RATE as usize;
        assert!((expected..=expected + 960).contains(&samples), "{samples}");
        assert!(bytes < 8_820, "{bytes} bytes for 88200");
        assert!(receiving.now.is_none(), "nothing is kept once it is over");
    }

    #[test]
    fn a_long_recording_made_in_one_go_is_cut_up_on_the_way() {
        for words in [&[PIECES][..], &[PIECES, OPUS]] {
            let sent = Sending::new(takes(words)).play(3, tone(24_000, 2.2), 24_000, false);
            assert_eq!(sent.len(), 5, "{words:?}");
            let mut receiving = Receiving::default();
            let more: Vec<_> = sent.iter().map(|f| heard(&mut receiving, f).3).collect();
            assert_eq!(more, [true, true, true, true, false]);
        }
    }

    #[test]
    fn an_end_with_nothing_in_it_is_sent_all_the_same() {
        for words in [&[][..], &[PIECES], &[PIECES, OPUS]] {
            let mut sending = Sending::new(takes(words));
            sending.play(1, tone(44_100, 0.3), 44_100, true);
            let sent = sending.play(1, Vec::new(), 44_100, false);
            let last = sent.last().expect("an end");
            // Opus needs what came before it only to sound right.
            assert!(!heard(&mut Receiving::default(), last).3, "{words:?}");
            // And a recording with nothing in it at all.
            assert_eq!(sending.play(2, Vec::new(), 44_100, false).len(), 1, "{words:?}");
        }
    }

    #[test]
    fn what_was_thrown_away_is_not_in_front_of_what_is_said_next() {
        let mut sending = Sending::new(Takes::default());
        sending.play(1, vec![1; 100], 24_000, true);
        sending.clear();
        assert_eq!(
            sending.play(2, vec![2; 3], 24_000, false),
            vec![play_frame(2, 24_000, &[2; 3])]
        );
    }

    #[test]
    fn words_nobody_knows_are_nothing() {
        assert_eq!(takes(&["flac"]), Takes::default());
        assert_eq!(takes(&[OPUS]), Takes::default(), "Opus comes in pieces or not at all");
        assert!(Takes::from_words(&Takes::ours()).pieces);
    }
}
