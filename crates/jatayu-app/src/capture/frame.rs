//! Resampling, framing into chunks, and the level meters.

use super::*;

// ---- resampling --------------------------------------------------------

/// One track's resampler: whatever rate the device runs at, down to
/// [`SAMPLE_RATE`], mono, stateful across the whole life of a stream. See
/// `audio::resample`; `push` accumulates until there is enough for one of
/// rubato's internal chunks, which has nothing to do with the 30 s chunks this
/// module frames on top, and `flush` drains the last partial one at stop or
/// before a reopen.
///
/// It converts even when the device already runs at [`SAMPLE_RATE`], as it
/// always has: a recording does not change with the shape of the code under
/// it.
pub(super) fn track_resampler(source_rate: u32) -> Result<StreamResampler, CaptureError> {
    Ok(StreamResampler::always_converting(source_rate, SAMPLE_RATE)?)
}

// ---- framing into 30 s chunks -----------------------------------------

/// One chunk ready to hand to a [`ChunkSink`].
#[derive(Debug, Clone, PartialEq)]
pub struct ChunkOut {
    pub track: Track,
    pub seq: u32,
    pub start_ms: u64,
    pub samples: Vec<i16>,
}

/// Groups one track's 16 kHz mono samples into [`CHUNK_SECONDS`] pieces.
///
/// `start_ms` is stamped from wall-clock at the moment a chunk's first
/// sample arrives, not accumulated from a running sample count -- so it is
/// re-anchored at every chunk boundary and drift between the audio clock
/// and the wall clock never carries past one chunk. A gap (the stream was
/// down for a reopen) simply shows up as a jump in the next chunk's
/// `start_ms`, exactly the way a real gap should.
pub struct ChunkFramer {
    pub(super) track: Track,
    pub(super) seq: u32,
    buf: Vec<i16>,
    pub(super) start_ms: Option<u64>,
}

impl ChunkFramer {
    pub fn new(track: Track) -> Self {
        Self { track, seq: 0, buf: Vec::with_capacity(CHUNK_SAMPLES), start_ms: None }
    }

    /// Feed newly resampled 16 kHz mono samples, arriving at wall-clock
    /// `now_ms` (milliseconds since the recording started). Returns every
    /// chunk this call completed -- ordinarily zero or one.
    pub fn push(&mut self, samples: &[i16], now_ms: u64) -> Vec<ChunkOut> {
        let mut out = Vec::new();
        for &s in samples {
            if self.buf.is_empty() {
                self.start_ms.get_or_insert(now_ms);
            }
            self.buf.push(s);
            if self.buf.len() >= CHUNK_SAMPLES {
                out.push(self.take_chunk());
            }
        }
        out
    }

    fn take_chunk(&mut self) -> ChunkOut {
        let samples = std::mem::replace(&mut self.buf, Vec::with_capacity(CHUNK_SAMPLES));
        let seq = self.seq;
        self.seq += 1;
        let start_ms = self.start_ms.take().unwrap_or(0);
        ChunkOut { track: self.track, seq, start_ms, samples }
    }

    /// The last, short chunk, if there is unsent audio -- "a final partial
    /// chunk is flushed on stop".
    pub fn flush(&mut self) -> Option<ChunkOut> {
        if self.buf.is_empty() { None } else { Some(self.take_chunk()) }
    }
}

// ---- level meters -------------------------------------------------------

/// RMS over the last ~300 ms, 0..1. Recomputed on each push rather than
/// kept as a running sum: the window is a few thousand samples, cheap
/// enough on the capture thread a few times a second, and immune to the
/// floating-point drift a running sum accumulates over an hour-long call.
pub(super) struct LevelMeter {
    pub(super) window: VecDeque<i16>,
    capacity: usize,
}

impl LevelMeter {
    pub(super) fn new() -> Self {
        let capacity = (LEVEL_WINDOW_MS as u32 * SAMPLE_RATE / 1000) as usize;
        Self { window: VecDeque::with_capacity(capacity), capacity }
    }

    pub(super) fn push(&mut self, samples: &[i16]) {
        for &s in samples {
            if self.window.len() == self.capacity {
                self.window.pop_front();
            }
            self.window.push_back(s);
        }
    }

    pub(super) fn level(&self) -> f32 {
        if self.window.is_empty() {
            return 0.0;
        }
        let sum_sq: f64 = self
            .window
            .iter()
            .map(|&s| {
                let f = s as f64 / i16::MAX as f64;
                f * f
            })
            .sum();
        (sum_sq / self.window.len() as f64).sqrt() as f32
    }

    pub(super) fn is_silent(&self, track: Track) -> bool {
        self.level()
            < match track {
                Track::Mic => MIC_SILENCE_RMS,
                Track::System => SYSTEM_SILENCE_RMS,
            }
    }
}

/// Tracks how long a track has been continuously silent, in wall-clock
/// milliseconds since the recording started.
#[derive(Default)]
pub(super) struct SilenceTracker {
    pub(super) silent_since_ms: Option<u64>,
}

impl SilenceTracker {
    pub(super) fn update(&mut self, silent: bool, now_ms: u64) -> u64 {
        if silent {
            let since = *self.silent_since_ms.get_or_insert(now_ms);
            now_ms.saturating_sub(since)
        } else {
            self.silent_since_ms = None;
            0
        }
    }

    /// How long the track has been silent as of `now_ms`; 0 while it is not.
    pub(super) fn silent_for_ms(&self, now_ms: u64) -> u64 {
        self.silent_since_ms.map_or(0, |since| now_ms.saturating_sub(since))
    }
}
