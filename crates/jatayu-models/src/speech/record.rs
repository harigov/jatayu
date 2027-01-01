//! Text said aloud at length, and the file it is kept in or sent as: what an
//! article read aloud, a podcast of the Feed's and a model server's speech share.
//!
//! The words are cut into sentences and said in clips as long as may be. The sound
//! is Opus in an Ogg file with the `speech` feature, and WAV without it.

use super::pcm;
use super::resample;
use super::script::{self, LINE_END};
use super::synth::{Speech, Synthesiser};
use super::text::{MAX_CLIP, joins, sentences};
use crate::error::{CommandError, CommandResult, codes};
use std::time::Duration;

/// How long to wait before a sentence the voice could not make is asked for
/// again. Once: a voice that fails twice is not going to say it.
const RETRY_AFTER: Duration = Duration::from_millis(500);

/// A line as the sentences a voice is handed: cut and made speakable as
/// Listen's are, the last marked as ending a line.
pub fn line_sentences(text: &str) -> Vec<String> {
    // Once the markdown is off, which can leave a cue where there was none.
    let mut said: Vec<String> =
        sentences(&script::inert(text)).iter().map(|s| script::inert(s)).collect();
    if let Some(last) = said.last_mut()
        && !last.trim_end().ends_with(LINE_END)
    {
        last.push(LINE_END);
    }
    said
}

/// One sentence said. `None` when the voice has nothing to say for it -- a
/// sentence of nothing but a symbol, or one a server refuses -- which is
/// skipped, as Listen skips it. Anything else that goes wrong is asked again
/// once, after a moment, and then is the render's failure: half an article
/// is not what was asked for.
pub async fn say(voice: &dyn Synthesiser, sentence: &str) -> CommandResult<Option<Speech>> {
    let mut retried = false;
    loop {
        match voice.synthesise(sentence).await {
            Ok(speech) if speech.samples.is_empty() || speech.sample_rate == 0 => return Ok(None),
            Ok(speech) => return Ok(Some(speech)),
            Err(e) if e.code == codes::INVALID => return Ok(None),
            Err(e) if !retried => {
                tracing::debug!(error = %e, "render: a sentence could not be said; trying again");
                retried = true;
                tokio::time::sleep(RETRY_AFTER).await;
            }
            Err(e) => return Err(e),
        }
    }
}

/// A line's sentences in the clips they are said in: as many in a row as fit
/// in [`MAX_CLIP`], never past the end of a paragraph or an item of a list.
/// Nothing is waiting to hear the first, so every clip is as long as it may
/// be.
pub fn clips(said: &[String]) -> Vec<&[String]> {
    let mut out = Vec::new();
    let mut start = 0;
    while start < said.len() {
        let mut end = start + 1;
        let mut len = said[start].chars().count();
        while end < said.len() && joins(&said[end - 1], len, &said[end], MAX_CLIP) {
            len += 1 + said[end].chars().count();
            end += 1;
        }
        out.push(&said[start..end]);
        start = end;
    }
    out
}

/// A clip said: its sentences together, or, when the voice will not say them
/// together, each on its own, as [`say`] says one.
pub async fn say_clip(voice: &dyn Synthesiser, clip: &[String]) -> CommandResult<Vec<Speech>> {
    if let [sentence] = clip {
        return Ok(say(voice, sentence).await?.into_iter().collect());
    }
    match say(voice, &clip.join(" ")).await {
        Ok(Some(speech)) => return Ok(vec![speech]),
        Ok(None) => {}
        Err(e) => {
            tracing::debug!(error = %e, "render: sentences said together failed; saying them one at a time")
        }
    }
    let mut out = Vec::new();
    for sentence in clip {
        out.extend(say(voice, sentence).await?);
    }
    Ok(out)
}

/// `speech` as samples at `rate`.
pub fn at_rate(speech: Speech, rate: u32) -> CommandResult<Vec<i16>> {
    if speech.sample_rate == rate {
        return Ok(speech.samples);
    }
    let converted = resample::clip(&pcm::to_f32(&speech.samples), speech.sample_rate, rate)
        .map_err(|e| {
            CommandError::new(codes::INTERNAL, format!("could not convert a voice’s audio: {e}"))
        })?;
    Ok(pcm::to_i16(&converted))
}

/// A recording written out as a file's bytes.
pub struct Encoded {
    pub bytes: Vec<u8>,
    /// What the file is called after its name: `opus` or `wav`.
    pub extension: &'static str,
    pub duration_ms: u64,
}

impl Encoded {
    /// What the file is, for a player to be told: `audio/ogg` for Opus,
    /// `audio/wav` for WAV.
    pub fn mime(&self) -> &'static str {
        match self.extension {
            "opus" => "audio/ogg",
            "wav" => "audio/wav",
            _ => "application/octet-stream",
        }
    }
}

/// The rate a recording is made at for a voice that speaks at `voice_rate`:
/// the voice's own when the format takes it, else what the format takes best.
pub fn recording_rate(voice_rate: u32) -> u32 {
    #[cfg(feature = "speech")]
    {
        if opus_file::RATES.contains(&voice_rate) { voice_rate } else { opus_file::FALLBACK_RATE }
    }
    #[cfg(not(feature = "speech"))]
    {
        voice_rate
    }
}

/// Mono 16-bit samples as they are kept, taken a stretch at a time so that
/// only what is still to be encoded is held: Opus in an Ogg file with the
/// `speech` feature, WAV without it.
pub struct Recorder {
    sink: Sink,
    rate: u32,
    samples: u64,
}

impl Recorder {
    /// A recording at `rate`, which is [`recording_rate`] of a voice's own,
    /// titled `title` where the format has a place for one.
    pub fn new(rate: u32, title: &str) -> CommandResult<Self> {
        Ok(Self { sink: Sink::new(rate, title)?, rate, samples: 0 })
    }

    /// The rate the samples pushed must be at.
    pub fn rate(&self) -> u32 {
        self.rate
    }

    /// How many samples have been pushed, the silence `flush` adds included:
    /// where the next sample will be in the recording.
    pub fn samples(&self) -> u64 {
        self.samples
    }

    pub fn push(&mut self, samples: &[i16]) -> CommandResult<()> {
        self.samples += samples.len() as u64;
        self.sink.push(samples)
    }

    /// Make everything pushed so far ready to [`take`](Self::take): what is
    /// short of a whole frame is made one with a few milliseconds of silence,
    /// and the page is ended. For a recording sent as it is made, at the end
    /// of each sentence, so the listener is never left waiting on the tail of
    /// one while the next is being made.
    pub fn flush(&mut self) -> CommandResult<()> {
        let short = self.sink.short();
        if short > 0 {
            self.push(&vec![0; short])?;
        }
        self.sink.flush()
    }

    /// The bytes made since the last call, ready to send: whole pages only.
    /// What is taken is not in [`finish`](Self::finish)'s file, which is then
    /// only the rest.
    pub fn take(&mut self) -> Vec<u8> {
        self.sink.take()
    }

    /// Whether the recording can be sent as it is made. WAV cannot: its
    /// header says how long it is.
    pub const STREAMS: bool = Sink::STREAMS;

    /// What a recording is served as.
    pub const MIME: &'static str = Sink::MIME;

    /// The file, once everything is pushed. Refuses an empty recording.
    pub fn finish(self) -> CommandResult<Encoded> {
        if self.samples == 0 {
            return Err(CommandError::new(codes::INVALID, "there is nothing in it to say"));
        }
        let duration_ms = self.samples * 1000 / u64::from(self.rate.max(1));
        Ok(Encoded { bytes: self.sink.finish()?, extension: Sink::EXTENSION, duration_ms })
    }
}

/// `samples` at `rate` as the file they are kept in: a pure function over
/// the samples, which is [`Recorder`] given them all at once. A rate the
/// format does not take is converted first.
pub fn encode(samples: &[i16], rate: u32, title: &str) -> CommandResult<Encoded> {
    let target = recording_rate(rate);
    let samples = at_rate(Speech { samples: samples.to_vec(), sample_rate: rate }, target)?;
    let mut recorder = Recorder::new(target, title)?;
    recorder.push(&samples)?;
    recorder.finish()
}

#[cfg(feature = "speech")]
use opus_file::OpusFile as Sink;
#[cfg(not(feature = "speech"))]
use wav_file::WavFile as Sink;

/// WAV: every sample, held until the end, since the header says how many
/// there are. Only where Opus is not built.
#[cfg(not(feature = "speech"))]
mod wav_file {
    use super::*;
    use crate::speech::wav;

    pub struct WavFile {
        samples: Vec<i16>,
        rate: u32,
    }

    impl WavFile {
        pub const EXTENSION: &'static str = "wav";
        pub const STREAMS: bool = false;
        pub const MIME: &'static str = "audio/wav";

        pub fn short(&self) -> usize {
            0
        }

        pub fn flush(&mut self) -> CommandResult<()> {
            Ok(())
        }

        pub fn take(&mut self) -> Vec<u8> {
            Vec::new()
        }

        pub fn new(rate: u32, _title: &str) -> CommandResult<Self> {
            Ok(Self { samples: Vec::new(), rate })
        }

        pub fn push(&mut self, samples: &[i16]) -> CommandResult<()> {
            self.samples.extend_from_slice(samples);
            Ok(())
        }

        pub fn finish(self) -> CommandResult<Vec<u8>> {
            Ok(wav::encode(&self.samples, self.rate))
        }
    }
}

/// Opus in an Ogg file, as RFC 7845 has it.
///
/// Three things in it are easy to get wrong, and a player that seeks or
/// reports a length depends on each. The head carries the encoder's
/// look-ahead as `pre-skip`, so that the first sound is not shifted by the
/// codec's own delay. Every position is counted in 48 kHz samples whatever
/// rate was encoded. And the last position is the end of the real sound, not
/// of the last frame, which is padded: the decoder is told how much of the
/// end to leave off. The stream is ended by its last packet, which is why
/// each packet is held back until the next arrives.
#[cfg(feature = "speech")]
mod opus_file {
    use super::*;
    use ogg::{PacketWriteEndInfo, PacketWriter};
    use opus::{Application, Bitrate, Channels, Encoder, Signal};

    /// What Opus takes.
    pub const RATES: [u32; 5] = [8_000, 12_000, 16_000, 24_000, 48_000];
    /// What a voice at any other rate is made.
    pub const FALLBACK_RATE: u32 = 48_000;

    /// Speech is clean from 24 kbit/s; a synthetic voice's sibilants are
    /// better for a little more. A quarter of an hour is under four megabytes.
    const BITRATE: i32 = 32_000;
    /// What one packet can be at most: more than any frame at this bitrate.
    const MAX_PACKET: usize = 4_000;
    /// Frames are 20 ms, which is 960 samples at the rate positions count in.
    const FRAME_UNITS: u64 = 960;
    /// A page about every second, so that a player can seek to within one.
    const PAGE_PACKETS: u64 = 50;
    /// One stream to a file, so any serial will do.
    const SERIAL: u32 = 0x4B59_0001;
    /// The longest title kept, in bytes.
    const TITLE_BYTES: usize = 1_000;

    pub struct OpusFile {
        encoder: Encoder,
        writer: PacketWriter<'static, Vec<u8>>,
        /// Samples in a frame at the rate it was made at.
        frame: usize,
        /// 48 kHz samples to one at `rate`.
        ratio: u64,
        /// The encoder's delay, in 48 kHz samples.
        pre_skip: u64,
        /// Samples not yet enough for a frame.
        pending: Vec<i16>,
        /// Samples pushed, at `rate`.
        pushed: u64,
        /// Packets made.
        made: u64,
        /// Packets written.
        written: u64,
        /// The newest packet, kept back until another comes after it.
        held: Option<Vec<u8>>,
        scratch: Vec<u8>,
    }

    fn failed(what: &str, e: impl std::fmt::Display) -> CommandError {
        CommandError::new(codes::INTERNAL, format!("could not write the audio ({what}): {e}"))
    }

    impl OpusFile {
        pub const EXTENSION: &'static str = "opus";
        pub const STREAMS: bool = true;
        pub const MIME: &'static str = "audio/ogg";

        /// How many samples short of a whole frame what is pending is.
        pub fn short(&self) -> usize {
            match self.pending.len() {
                0 => 0,
                n => self.frame - n,
            }
        }

        /// End the page with every packet made so far in it. The one held
        /// back goes out now; `finish` always makes at least one more frame
        /// (the encoder's delay), so there is still a packet to end the
        /// stream with.
        pub fn flush(&mut self) -> CommandResult<()> {
            if let Some(held) = self.held.take() {
                self.written += 1;
                let position = self.pre_skip + self.written * FRAME_UNITS;
                self.writer
                    .write_packet(held, SERIAL, PacketWriteEndInfo::EndPage, position)
                    .map_err(|e| failed("page", e))?;
            }
            Ok(())
        }

        /// The whole pages written since the last call.
        pub fn take(&mut self) -> Vec<u8> {
            std::mem::take(self.writer.inner_mut())
        }

        pub fn new(rate: u32, title: &str) -> CommandResult<Self> {
            if !RATES.contains(&rate) {
                return Err(failed("sample rate", format!("Opus does not take {rate} Hz")));
            }
            let mut encoder = Encoder::new(rate, Channels::Mono, Application::Voip)
                .map_err(|e| failed("encoder", e))?;
            encoder.set_bitrate(Bitrate::Bits(BITRATE)).map_err(|e| failed("bitrate", e))?;
            encoder.set_signal(Signal::Voice).map_err(|e| failed("signal", e))?;
            let ratio = u64::from(48_000 / rate);
            let lookahead = encoder.get_lookahead().map_err(|e| failed("look-ahead", e))?;
            let pre_skip = u64::try_from(lookahead).unwrap_or(0) * ratio;
            let mut writer = PacketWriter::new(Vec::new());
            writer
                .write_packet(head(rate, pre_skip), SERIAL, PacketWriteEndInfo::EndPage, 0)
                .and_then(|()| {
                    writer.write_packet(tags(title), SERIAL, PacketWriteEndInfo::EndPage, 0)
                })
                .map_err(|e| failed("header", e))?;
            Ok(Self {
                encoder,
                writer,
                frame: (rate / 50) as usize,
                ratio,
                pre_skip,
                pending: Vec::new(),
                pushed: 0,
                made: 0,
                written: 0,
                held: None,
                scratch: vec![0; MAX_PACKET],
            })
        }

        pub fn push(&mut self, samples: &[i16]) -> CommandResult<()> {
            self.pushed += samples.len() as u64;
            self.pending.extend_from_slice(samples);
            self.encode_whole_frames()
        }

        /// Everything pending that fills a frame, encoded; the rest stays.
        fn encode_whole_frames(&mut self) -> CommandResult<()> {
            let pending = std::mem::take(&mut self.pending);
            let mut chunks = pending.chunks_exact(self.frame);
            for frame in &mut chunks {
                self.encode(frame)?;
            }
            self.pending = chunks.remainder().to_vec();
            Ok(())
        }

        fn encode(&mut self, frame: &[i16]) -> CommandResult<()> {
            let len =
                self.encoder.encode(frame, &mut self.scratch).map_err(|e| failed("encoding", e))?;
            self.made += 1;
            if let Some(held) = self.held.replace(self.scratch[..len].to_vec()) {
                self.write(held, false)?;
            }
            Ok(())
        }

        /// Write a packet, which is the one after those already written.
        /// `last` ends the stream and ends it where the sound does.
        fn write(&mut self, packet: Vec<u8>, last: bool) -> CommandResult<()> {
            self.written += 1;
            let (end, position) = if last {
                (PacketWriteEndInfo::EndStream, self.pre_skip + self.pushed * self.ratio)
            } else {
                let end = if self.written.is_multiple_of(PAGE_PACKETS) {
                    PacketWriteEndInfo::EndPage
                } else {
                    PacketWriteEndInfo::NormalPacket
                };
                (end, self.pre_skip + self.written * FRAME_UNITS)
            };
            self.writer.write_packet(packet, SERIAL, end, position).map_err(|e| failed("page", e))
        }

        pub fn finish(mut self) -> CommandResult<Vec<u8>> {
            // Silence after the sound, as far as the encoder's delay: what
            // it still holds of the last of it comes out in these frames.
            let lookahead = self.pre_skip / self.ratio;
            let frames = (self.pushed + lookahead).div_ceil(self.frame as u64);
            let padding = frames * self.frame as u64 - self.pushed;
            self.pending.resize(self.pending.len() + padding as usize, 0);
            self.encode_whole_frames()?;
            let last = self.held.take().ok_or_else(|| failed("stream", "no audio was made"))?;
            self.write(last, true)?;
            debug_assert_eq!(self.made, self.written);
            Ok(self.writer.into_inner())
        }
    }

    /// The identification header, which comes first and alone on its page.
    fn head(rate: u32, pre_skip: u64) -> Vec<u8> {
        let mut head = b"OpusHead".to_vec();
        head.push(1); // version
        head.push(1); // channels
        head.extend_from_slice(&u16::try_from(pre_skip).unwrap_or(u16::MAX).to_le_bytes());
        head.extend_from_slice(&rate.to_le_bytes());
        head.extend_from_slice(&0i16.to_le_bytes()); // output gain
        head.push(0); // channel mapping family: mono and stereo
        head
    }

    /// The comment header: who wrote it, and what it is called.
    fn tags(title: &str) -> Vec<u8> {
        let vendor = format!("Jatayu, {}", opus::version());
        let mut comments = Vec::new();
        let mut title = title.split_whitespace().collect::<Vec<_>>().join(" ");
        let mut end = title.len().min(TITLE_BYTES);
        while !title.is_char_boundary(end) {
            end -= 1;
        }
        title.truncate(end);
        if !title.is_empty() {
            comments.push(format!("TITLE={title}"));
        }
        let mut tags = b"OpusTags".to_vec();
        tags.extend_from_slice(&(vendor.len() as u32).to_le_bytes());
        tags.extend_from_slice(vendor.as_bytes());
        tags.extend_from_slice(&(comments.len() as u32).to_le_bytes());
        for comment in comments {
            tags.extend_from_slice(&(comment.len() as u32).to_le_bytes());
            tags.extend_from_slice(comment.as_bytes());
        }
        tags
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(rate: u32, hertz: f32, seconds: f32) -> Vec<i16> {
        (0..(rate as f32 * seconds) as usize)
            .map(|i| {
                let t = i as f32 / rate as f32;
                (8000.0 * (2.0 * std::f32::consts::PI * hertz * t).sin()) as i16
            })
            .collect()
    }

    #[test]
    fn a_line_is_sentences_and_the_last_ends_the_line() {
        assert_eq!(
            line_sentences("First thing, said at length. Second one!"),
            ["First thing, said at length.", format!("Second one!{LINE_END}").as_str()]
        );
        // The items of a list are each a line's end.
        let said = line_sentences("Three things:\n- one thing here\n- two things here");
        assert!(said.len() >= 3, "{said:?}");
        assert!(said.iter().all(|s| s.ends_with(LINE_END) || !s.contains("things here")));
        assert!(said.last().unwrap().ends_with(LINE_END));
        // A stranger's braces are only braces.
        assert_eq!(
            line_sentences("Say {Siobhan|shiv-AWN} twice."),
            [format!("Say (Siobhan|shiv-AWN) twice.{LINE_END}")]
        );
        assert!(line_sentences("  ").is_empty());
    }

    #[test]
    fn a_line_is_said_in_clips_as_long_as_may_be_and_never_past_a_paragraph() {
        let long = "a".repeat(150);
        let said = vec![
            "One.".to_string(),
            format!("Two.{LINE_END}"),
            "Three.".to_string(),
            long.clone(),
            long,
        ];
        assert_eq!(clips(&said), vec![&said[0..2], &said[2..4], &said[4..5]]);
        assert!(clips(&[]).is_empty());
    }

    #[test]
    fn a_recording_is_a_file_with_the_format_s_extension() {
        let rate = 24_000;
        let encoded = encode(&sine(rate, 220.0, 1.5), rate, "A title").unwrap();
        assert_eq!(encoded.duration_ms, 1_500);
        #[cfg(feature = "speech")]
        {
            assert_eq!(encoded.extension, "opus");
            assert!(encoded.bytes.starts_with(b"OggS"));
        }
        #[cfg(not(feature = "speech"))]
        {
            assert_eq!(encoded.extension, "wav");
            assert!(encoded.bytes.starts_with(b"RIFF"));
            let back = crate::speech::wav::decode(&encoded.bytes).unwrap();
            assert_eq!((back.sample_rate, back.samples.len()), (rate, rate as usize * 3 / 2));
        }
        assert!(encode(&[], rate, "x").is_err(), "nothing is not a recording");
    }

    #[test]
    fn a_rate_the_format_does_not_take_is_converted() {
        let encoded = encode(&sine(22_050, 220.0, 1.0), 22_050, "T").unwrap();
        #[cfg(feature = "speech")]
        {
            assert_eq!(recording_rate(22_050), 48_000);
            assert_eq!(recording_rate(24_000), 24_000);
            assert!((encoded.duration_ms as i64 - 1_000).abs() <= 25, "{}", encoded.duration_ms);
        }
        #[cfg(not(feature = "speech"))]
        {
            assert_eq!(recording_rate(22_050), 22_050);
            assert_eq!(encoded.duration_ms, 1_000);
        }
    }

    /// Ogg Opus read back with the crates that write it: its packets, where
    /// each page says it has got to, and the sound it decodes to.
    #[cfg(feature = "speech")]
    mod ogg_opus {
        use super::*;
        use ogg::PacketReader;
        use std::io::Cursor;

        struct Read {
            head: Vec<u8>,
            tags: Vec<u8>,
            /// Each audio packet, and the position its page says, if it ends one.
            audio: Vec<(Vec<u8>, Option<u64>)>,
            ends_stream: bool,
            pages: usize,
        }

        fn read(bytes: &[u8]) -> Read {
            let mut reader = PacketReader::new(Cursor::new(bytes.to_vec()));
            let (mut packets, mut pages, mut ends_stream) = (Vec::new(), 0, false);
            while let Some(packet) = reader.read_packet().unwrap() {
                pages += usize::from(packet.first_in_page());
                ends_stream = packet.last_in_stream();
                let position = packet.last_in_page().then(|| packet.absgp_page());
                packets.push((packet.data, position));
            }
            let mut packets = packets.into_iter();
            let head = packets.next().expect("a head").0;
            let tags = packets.next().expect("tags").0;
            Read { head, tags, audio: packets.collect(), ends_stream, pages }
        }

        fn le16(b: &[u8], at: usize) -> u64 {
            u64::from(u16::from_le_bytes([b[at], b[at + 1]]))
        }

        fn le32(b: &[u8], at: usize) -> u64 {
            u64::from(u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]]))
        }

        #[test]
        fn the_file_is_ogg_opus_with_its_head_and_tags() {
            let encoded = encode(&sine(24_000, 220.0, 2.0), 24_000, "Why: a title").unwrap();
            assert!(encoded.bytes.starts_with(b"OggS"));
            // The head is the first page's, alone: "OggS", then 26 bytes of
            // page header and a segment table of one, then the packet.
            assert_eq!(&encoded.bytes[28..36], b"OpusHead");
            let read = read(&encoded.bytes);
            assert_eq!(&read.head[..8], b"OpusHead");
            assert_eq!((read.head[8], read.head[9]), (1, 1), "version 1, mono");
            assert!(le16(&read.head, 10) > 0, "the encoder's delay is the pre-skip");
            assert_eq!(le32(&read.head, 12), 24_000, "the rate it was made at");
            assert_eq!(read.head[18], 0, "mapping family 0");
            assert_eq!(&read.tags[..8], b"OpusTags");
            let vendor = le32(&read.tags, 8) as usize;
            let vendor_text = std::str::from_utf8(&read.tags[12..12 + vendor]).unwrap();
            assert!(vendor_text.starts_with("Jatayu"), "{vendor_text}");
            let at = 12 + vendor;
            assert_eq!(le32(&read.tags, at), 1, "one comment");
            let len = le32(&read.tags, at + 4) as usize;
            assert_eq!(&read.tags[at + 8..at + 8 + len], b"TITLE=Why: a title");
        }

        #[test]
        fn positions_advance_by_a_frame_and_the_last_is_where_the_sound_ends() {
            let seconds = 3.2;
            let encoded = encode(&sine(24_000, 220.0, seconds), 24_000, "T").unwrap();
            let read = read(&encoded.bytes);
            let pre_skip = le16(&read.head, 10);
            assert!(read.ends_stream, "the last packet ends the stream");
            // 20 ms frames: 3.2 s of sound and the delay's worth of padding.
            assert!((160..=162).contains(&read.audio.len()), "{} packets", read.audio.len());
            // A page about every second.
            assert!(read.pages >= 4, "{} pages", read.pages);
            let positions: Vec<u64> = read.audio.iter().filter_map(|(_, p)| *p).collect();
            assert!(positions.len() >= 3);
            assert!(positions.windows(2).all(|w| w[0] < w[1]), "{positions:?}");
            // A full page of fifty packets is 48 000 samples further on.
            assert_eq!(positions[1] - positions[0], 48_000, "{positions:?}");
            assert_eq!(positions[0], pre_skip + 50 * 960);
            // The last is the sound's length in 48 kHz samples past the delay.
            assert_eq!(*positions.last().unwrap(), pre_skip + (seconds * 48_000.0) as u64);
        }

        #[test]
        fn it_decodes_to_the_sound_that_went_in() {
            let rate = 24_000;
            let samples = sine(rate, 440.0, 2.0);
            let encoded = encode(&samples, rate, "T").unwrap();
            let read = read(&encoded.bytes);
            let pre_skip = le16(&read.head, 10) as usize;
            let mut decoder = opus::Decoder::new(48_000, opus::Channels::Mono).unwrap();
            let mut pcm = Vec::new();
            let mut frame = vec![0i16; 5_760];
            for (packet, _) in &read.audio {
                let n = decoder.decode(packet, &mut frame, false).unwrap();
                pcm.extend_from_slice(&frame[..n]);
            }
            let end = *read.audio.last().unwrap().1.as_ref().unwrap() as usize;
            let heard = &pcm[pre_skip..end];
            assert_eq!(heard.len(), 96_000, "two seconds at 48 kHz, nothing added or lost");
            // The tone comes through: as loud as it went in, give or take
            // what a lossy codec does, and at the pitch it had.
            let rms = |s: &[i16]| {
                (s.iter().map(|&x| f64::from(x).powi(2)).sum::<f64>() / s.len() as f64).sqrt()
            };
            let (before, after) = (rms(&samples), rms(&heard[4_800..91_200]));
            assert!((after / before - 1.0).abs() < 0.2, "{before} in, {after} out");
            let crossings =
                heard[4_800..91_200].windows(2).filter(|w| w[0] < 0 && w[1] >= 0).count();
            let hertz = crossings as f64 / (86_400.0 / 48_000.0);
            assert!((hertz - 440.0).abs() < 10.0, "{hertz} Hz");
        }

        #[test]
        fn what_is_not_a_whole_frame_is_still_said() {
            // 20 ms at 24 kHz is 480 samples; this is 7 and a bit frames.
            let samples = sine(24_000, 220.0, 0.151);
            let encoded = encode(&samples, 24_000, "").unwrap();
            let read = read(&encoded.bytes);
            assert_eq!(&read.tags[..8], b"OpusTags");
            assert_eq!(
                le32(&read.tags, 12 + le32(&read.tags, 8) as usize),
                0,
                "no title, no comment"
            );
            let pre_skip = le16(&read.head, 10);
            let end = read.audio.last().unwrap().1.unwrap();
            assert_eq!(end, pre_skip + samples.len() as u64 * 2);
        }

        #[test]
        fn a_recording_sent_as_it_is_made_is_whole_pages_and_one_good_stream() {
            let rate = 24_000;
            let mut recorder = Recorder::new(rate, "Streamed").unwrap();
            let mut sent = Vec::new();
            // Three sentences of odd lengths, each flushed as it ends.
            for (hertz, seconds) in [(220.0, 0.731), (330.0, 1.207), (440.0, 0.4)] {
                recorder.push(&sine(rate, hertz, seconds)).unwrap();
                recorder.flush().unwrap();
                let taken = recorder.take();
                assert!(taken.starts_with(b"OggS"), "a sentence's end is a page's end");
                sent.extend(taken);
            }
            assert!(recorder.take().is_empty(), "nothing twice");
            sent.extend(recorder.finish().unwrap().bytes);
            let read = read(&sent);
            assert!(read.ends_stream, "and the stream is ended properly");
            let pre_skip = le16(&read.head, 10) as usize;
            let mut decoder = opus::Decoder::new(48_000, opus::Channels::Mono).unwrap();
            let mut pcm = Vec::new();
            let mut frame = vec![0i16; 5_760];
            for (packet, _) in &read.audio {
                let n = decoder.decode(packet, &mut frame, false).unwrap();
                pcm.extend_from_slice(&frame[..n]);
            }
            let end = *read.audio.last().unwrap().1.as_ref().unwrap() as usize;
            // What went in, each sentence made a whole number of 20 ms
            // frames with silence: no more than a frame added to each.
            let heard = end - pre_skip;
            let said = ((0.731 + 1.207 + 0.4) * 48_000.0) as usize;
            assert!(heard >= said && heard <= said + 3 * 960, "{heard} for {said}");
            assert!(pcm.len() >= end);
            const { assert!(Recorder::STREAMS) };
            assert_eq!(Recorder::MIME, "audio/ogg");
        }

        #[test]
        fn a_quarter_of_an_hour_is_a_few_megabytes() {
            // Speech-like: a tone that moves, with pauses.
            let rate = 24_000;
            let mut samples = Vec::new();
            for i in 0..90 {
                samples.extend(sine(rate, 150.0 + (i % 7) as f32 * 40.0, 8.0));
                samples.extend(vec![0; rate as usize * 2]);
            }
            let encoded = encode(&samples, rate, "Long").unwrap();
            assert_eq!(encoded.duration_ms, 900_000);
            let megabytes = encoded.bytes.len() as f64 / 1e6;
            assert!(megabytes < 4.5, "{megabytes} MB");
        }
    }
}
