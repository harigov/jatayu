//! Speech squeezed for a slow connection, a piece at a time.
//!
//! A voice at 44.1 kHz is 88 kB a second as it is, which a home connection's
//! way out does not always keep up with, and a conversation then waits on it.
//! Opus says the same in six, and no ear tells them apart. One [`Squeezer`] at
//! the end that speaks and one [`Unsqueezer`] at the end that plays carry one
//! utterance, in order and with nothing lost: a connection that keeps order is
//! what they are for.
//!
//! On the wire a piece is its packets, one after another, each with its length
//! in front (u16, little-endian). A packet is 20 ms.
//!
//! libopus comes with the `speech` feature: without it -- a phone's app --
//! neither can be made ([`AVAILABLE`]), and the speech is sent as it is.

/// Whether this build can squeeze and unsqueeze.
pub const AVAILABLE: bool = cfg!(feature = "speech");

/// The rate of what goes in and what comes out.
pub const RATE: u32 = 48_000;

#[cfg(feature = "speech")]
pub use coder::{Squeezer, Unsqueezer};
#[cfg(not(feature = "speech"))]
pub use none::{Squeezer, Unsqueezer};

#[cfg(feature = "speech")]
mod coder {
    use super::RATE;
    use opus::{Application, Bitrate, Channels, Decoder, Encoder, Signal};

    /// Speech is clean from half of this. The rest is for a synthetic voice's
    /// sibilants, and costs a slow connection nothing it would notice.
    const BITRATE: i32 = 48_000;
    /// 20 ms.
    const FRAME: usize = RATE as usize / 50;
    /// What one packet can be at most: more than any frame at this bitrate.
    const MAX_PACKET: usize = 4_000;
    /// The most one packet can hold: 120 ms (RFC 6716, section 3.2.5).
    const MAX_FRAME: usize = 5_760;

    pub struct Squeezer {
        encoder: Encoder,
        /// Samples not yet enough for a frame.
        pending: Vec<i16>,
        scratch: Vec<u8>,
    }

    impl Squeezer {
        pub fn new() -> Option<Self> {
            let mut encoder = Encoder::new(RATE, Channels::Mono, Application::Audio).ok()?;
            encoder.set_bitrate(Bitrate::Bits(BITRATE)).ok()?;
            encoder.set_signal(Signal::Voice).ok()?;
            Some(Self { encoder, pending: Vec::new(), scratch: vec![0; MAX_PACKET] })
        }

        /// The next of it, as packets: nothing while there is not enough for
        /// one. `last` lets out what is left, filled up with silence.
        pub fn push(&mut self, samples: &[i16], last: bool) -> Vec<u8> {
            self.pending.extend_from_slice(samples);
            if last {
                self.pending.resize(self.pending.len().next_multiple_of(FRAME), 0);
            }
            let whole = self.pending.len() / FRAME * FRAME;
            let mut out = Vec::new();
            for frame in self.pending[..whole].as_chunks::<FRAME>().0 {
                match self.encoder.encode(frame, &mut self.scratch) {
                    Ok(len) => {
                        // At most `MAX_PACKET`, which fits.
                        out.extend_from_slice(&(len as u16).to_le_bytes());
                        out.extend_from_slice(&self.scratch[..len]);
                    }
                    Err(e) => tracing::warn!(error = %e, "a moment of speech could not be sent"),
                }
            }
            self.pending.drain(..whole);
            out
        }
    }

    pub struct Unsqueezer {
        decoder: Decoder,
        scratch: Vec<i16>,
    }

    impl Unsqueezer {
        pub fn new() -> Option<Self> {
            let decoder = Decoder::new(RATE, Channels::Mono).ok()?;
            Some(Self { decoder, scratch: vec![0; MAX_FRAME] })
        }

        /// The samples in a piece. One cut short gives what is whole of it.
        pub fn push(&mut self, mut packets: &[u8]) -> Vec<i16> {
            let mut out = Vec::new();
            while let Some((len, rest)) = packets.split_first_chunk::<2>() {
                let Some((packet, rest)) = rest.split_at_checked(u16::from_le_bytes(*len).into())
                else {
                    break;
                };
                packets = rest;
                match self.decoder.decode(packet, &mut self.scratch, false) {
                    Ok(made) => out.extend_from_slice(&self.scratch[..made]),
                    Err(e) => tracing::debug!(error = %e, "a moment of speech was unreadable"),
                }
            }
            out
        }
    }
}

#[cfg(not(feature = "speech"))]
mod none {
    /// Cannot be made here: see the module doc.
    pub enum Squeezer {}

    impl Squeezer {
        pub fn new() -> Option<Self> {
            None
        }

        pub fn push(&mut self, _samples: &[i16], _last: bool) -> Vec<u8> {
            match *self {}
        }
    }

    /// Cannot be made here: see the module doc.
    pub enum Unsqueezer {}

    impl Unsqueezer {
        pub fn new() -> Option<Self> {
            None
        }

        pub fn push(&mut self, _packets: &[u8]) -> Vec<i16> {
            match *self {}
        }
    }
}

#[cfg(all(test, feature = "speech"))]
mod tests {
    use super::*;

    fn tone(samples: usize) -> Vec<i16> {
        (0..samples)
            .map(|i| {
                let t = i as f32 / RATE as f32;
                (9000.0 * (2.0 * std::f32::consts::PI * 220.0 * t).sin()) as i16
            })
            .collect()
    }

    #[test]
    fn speech_comes_back_as_long_and_as_loud_from_a_fraction_of_the_bytes() {
        let said = tone(RATE as usize);
        let mut squeezer = Squeezer::new().unwrap();
        let mut unsqueezer = Unsqueezer::new().unwrap();
        let (mut sent, mut heard) = (0, Vec::new());
        // Pieces of no particular length, as a voice makes them.
        let mut pieces = said.chunks(3_201).peekable();
        while let Some(piece) = pieces.next() {
            let packets = squeezer.push(piece, pieces.peek().is_none());
            sent += packets.len();
            heard.extend(unsqueezer.push(&packets));
        }
        assert!(heard.len() >= said.len() && heard.len() < said.len() + RATE as usize / 50);
        assert!(sent * 10 < said.len() * 2, "{sent} bytes for {}", said.len() * 2);
        let level = |s: &[i16]| {
            (s.iter().map(|&s| f64::from(s).powi(2)).sum::<f64>() / s.len() as f64).sqrt()
        };
        let ratio = level(&heard[4_800..40_000]) / level(&said[4_800..40_000]);
        assert!((0.9..1.1).contains(&ratio), "{ratio}");
    }

    #[test]
    fn a_piece_too_short_for_a_packet_waits_for_the_next() {
        let mut squeezer = Squeezer::new().unwrap();
        assert!(squeezer.push(&tone(500), false).is_empty());
        assert!(!squeezer.push(&tone(500), false).is_empty());
        assert!(!squeezer.push(&[], true).is_empty(), "what was left");
        assert!(squeezer.push(&[], true).is_empty(), "nothing was");
    }

    #[test]
    fn a_piece_cut_short_gives_what_is_whole_of_it() {
        let packets = Squeezer::new().unwrap().push(&tone(1_920), true);
        let mut unsqueezer = Unsqueezer::new().unwrap();
        assert_eq!(unsqueezer.push(&packets[..packets.len() - 1]).len(), 960);
        assert!(unsqueezer.push(&[9]).is_empty());
    }
}
