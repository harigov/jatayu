//! Where framed chunks go.

use super::*;

// ---- the sink --------------------------------------------------------

/// Where framed chunks go. The worker on the capture thread calls this
/// directly and synchronously -- it is *not* the realtime audio thread, so
/// a sink that blocks (a network round trip, a file write) is fine.
pub trait ChunkSink: Send {
    /// Called once, before the first chunk.
    fn begin(&mut self) -> Result<(), CaptureError>;
    /// One chunk of one track. Idempotent on `(track, seq)`: a sink is free
    /// to retry a failed send without risking a duplicate.
    fn append(
        &mut self,
        track: Track,
        seq: u32,
        start_ms: u64,
        samples: Vec<i16>,
    ) -> Result<(), CaptureError>;
    /// The microphone the recording was made with, said before
    /// [`ChunkSink::finish`]; `None` when it cannot be told. Only a sink
    /// with a record to write it on has any use for it.
    fn heard(&mut self, _mic: Option<MicHeard>) {}
    /// Called once, after the last chunk, on an ordinary stop.
    fn finish(&mut self) -> Result<(), CaptureError>;
    /// Called instead of `finish` when the recording is discarded.
    fn discard(&mut self) -> Result<(), CaptureError>;
    /// The vault has turned this recording away for good: sending again is
    /// no use.
    fn refused(&self) -> bool {
        false
    }
    /// The session the audio was going to is over: the app was disconnected
    /// from it.
    fn over(&self) -> bool {
        false
    }
    /// The computer the audio goes to, where it is not this one.
    fn computer(&self) -> Option<String> {
        None
    }
}

/// Whether `code` says the recording will never be taken: it has gone, or it
/// is past taking more.
fn turned_away(code: &str) -> bool {
    code == codes::INVALID || code == codes::NOT_FOUND
}

/// The shipped sink: sends chunks to the service through a plain function
/// call, so it works the same whether that call lands in this process
/// ([`jatayu_service::Service::call`]) or crosses the wire to a paired
/// desktop (`jatayu_server::client::RemoteClient::call`). See
/// `crate::remote::Session::call`, which both of those implement.
///
/// Real-time safety is not a concern here -- this runs on the capture
/// thread, never the audio callback -- but *availability* is: a remote
/// vault can go quiet for minutes at a time (a laptop closing its lid), and
/// recording should not stop just because the last chunk did not land yet.
/// So a failed send is retried with backoff, and if it keeps failing the
/// chunk (and everything after it) waits in `pending` rather than being
/// lost. `pending` is capped at [`MAX_PENDING`] of audio; past that,
/// `append` gives up and reports it, which the capture thread turns into a
/// stop -- an unbounded backlog in memory is worse than losing the tail of
/// a recording nobody can reach anyway.
/// A synchronous way to run a named service command: `name`, args in,
/// answer out, the same shape `Session::call` takes once its `Ctx` and
/// `async` are stripped away. `meeting.rs` builds one of these around a
/// `Session` and `tauri::async_runtime::block_on`, so the same closure
/// serves a local vault and a remote one identically.
pub type CommandCaller = dyn Fn(&str, Value) -> CommandResult<Value> + Send;

pub struct RecordingSink {
    pub(super) call: Box<CommandCaller>,
    pub(super) id: RecordingId,
    pub(super) pending: VecDeque<PendingChunk>,
    pending_ms: u64,
    pub(super) mic: Option<MicHeard>,
    refused: bool,
    computer: Option<String>,
    over: Option<Box<dyn Fn() -> bool + Send>>,
}

pub(super) struct PendingChunk {
    pub(super) track: Track,
    pub(super) seq: u32,
    pub(super) start_ms: u64,
    pub(super) samples: Vec<i16>,
}

impl PendingChunk {
    fn duration_ms(&self) -> u64 {
        self.samples.len() as u64 * 1000 / SAMPLE_RATE as u64
    }
}

impl RecordingSink {
    pub fn new(id: RecordingId, call: Box<CommandCaller>) -> Self {
        Self {
            call,
            id,
            pending: VecDeque::new(),
            pending_ms: 0,
            mic: None,
            refused: false,
            computer: None,
            over: None,
        }
    }

    /// Where the audio goes: `computer`'s name when the vault is on another
    /// one, and `over`, which says once the session it goes through has been
    /// left.
    pub(crate) fn with_host(
        mut self,
        computer: Option<String>,
        over: Box<dyn Fn() -> bool + Send>,
    ) -> Self {
        self.computer = computer;
        self.over = Some(over);
        self
    }

    /// Try once to send one chunk. Transient failures get a few retries with
    /// growing backoff; this is called from the capture thread, not the
    /// audio callback, so blocking here costs nothing but a little latency
    /// on the next chunk.
    pub(super) fn send_with_retry(&self, chunk: &PendingChunk) -> CommandResult<()> {
        let mut delay = Duration::from_millis(50);
        let mut last_err = None;
        for attempt in 0..4 {
            if attempt > 0 {
                std::thread::sleep(delay);
                delay = (delay * 3).min(Duration::from_secs(2));
            }
            match self.send_once(chunk) {
                Ok(()) => return Ok(()),
                Err(e) => last_err = Some(e),
            }
        }
        Err(last_err.expect("looped at least once"))
    }

    fn send_once(&self, chunk: &PendingChunk) -> CommandResult<()> {
        let mut bytes = Vec::with_capacity(chunk.samples.len() * 2);
        for &s in &chunk.samples {
            bytes.extend_from_slice(&s.to_le_bytes());
        }
        let pcm = base64::engine::general_purpose::STANDARD.encode(bytes);
        (self.call)(
            "append_recording_chunk",
            json!({
                "id": self.id,
                "track": chunk.track.as_str(),
                "seq": chunk.seq,
                "startMs": chunk.start_ms,
                "pcm": pcm,
            }),
        )
        .map(|_| ())
    }

    /// Drain as much of the backlog as will go, oldest first. Stops at the
    /// first failure, leaving it (and everything after it) in `pending`.
    pub(super) fn drain_pending(&mut self) {
        while let Some(chunk) = self.pending.front() {
            match self.send_with_retry(chunk) {
                Ok(()) => {
                    let chunk = self.pending.pop_front().expect("front just matched");
                    self.pending_ms = self.pending_ms.saturating_sub(chunk.duration_ms());
                }
                Err(e) => {
                    self.refused |= turned_away(&e.code);
                    break;
                }
            }
        }
    }
}

impl ChunkSink for RecordingSink {
    fn begin(&mut self) -> Result<(), CaptureError> {
        Ok(())
    }

    fn append(
        &mut self,
        track: Track,
        seq: u32,
        start_ms: u64,
        samples: Vec<i16>,
    ) -> Result<(), CaptureError> {
        let chunk = PendingChunk { track, seq, start_ms, samples };
        self.pending_ms += chunk.duration_ms();
        self.pending.push_back(chunk);
        self.drain_pending();
        if self.pending_ms > MAX_PENDING.as_millis() as u64 {
            return Err(CaptureError(format!(
                "{} minutes of audio couldn’t be sent to the vault; stopping",
                MAX_PENDING.as_secs() / 60
            )));
        }
        Ok(())
    }

    fn heard(&mut self, mic: Option<MicHeard>) {
        self.mic = mic;
    }

    fn finish(&mut self) -> Result<(), CaptureError> {
        self.drain_pending();
        if !self.pending.is_empty() {
            return Err(CaptureError("couldn’t send every chunk before finishing".into()));
        }
        let mut args = json!({ "id": self.id });
        if let Some(mic) = &self.mic {
            args["mic"] = json!(mic);
        }
        match (self.call)("finish_recording", args) {
            Ok(_) => Ok(()),
            // Everything was sent, and the computer holding the vault has
            // ended the recording for itself already.
            Err(e) if e.code == codes::INVALID => Ok(()),
            Err(e) => {
                self.refused |= turned_away(&e.code);
                Err(e.into())
            }
        }
    }

    fn discard(&mut self) -> Result<(), CaptureError> {
        (self.call)("discard_recording", json!({ "id": self.id })).map(|_| ()).map_err(Into::into)
    }

    fn refused(&self) -> bool {
        self.refused
    }

    fn over(&self) -> bool {
        self.over.as_ref().is_some_and(|over| over())
    }

    fn computer(&self) -> Option<String> {
        self.computer.clone()
    }
}

/// A sink over plain WAV files, one per track: what the capture spike
/// (`examples/capture.rs`) and this module's own tests write chunks
/// through instead of the service. Never on the path anything shipped
/// takes.
pub struct FileSink {
    pub(super) dir: std::path::PathBuf,
    writers: std::collections::HashMap<Track, hound::WavWriter<std::io::BufWriter<std::fs::File>>>,
}

impl FileSink {
    pub fn new(dir: impl Into<std::path::PathBuf>) -> Self {
        Self { dir: dir.into(), writers: std::collections::HashMap::new() }
    }

    pub(super) fn writer(
        &mut self,
        track: Track,
    ) -> Result<&mut hound::WavWriter<std::io::BufWriter<std::fs::File>>, CaptureError> {
        if !self.writers.contains_key(&track) {
            std::fs::create_dir_all(&self.dir).map_err(|e| CaptureError(e.to_string()))?;
            let path = self.dir.join(format!("{}.wav", track.as_str()));
            let spec = hound::WavSpec {
                channels: 1,
                sample_rate: SAMPLE_RATE,
                bits_per_sample: 16,
                sample_format: hound::SampleFormat::Int,
            };
            let writer =
                hound::WavWriter::create(&path, spec).map_err(|e| CaptureError(e.to_string()))?;
            self.writers.insert(track, writer);
        }
        Ok(self.writers.get_mut(&track).expect("just inserted"))
    }
}

impl ChunkSink for FileSink {
    fn begin(&mut self) -> Result<(), CaptureError> {
        std::fs::create_dir_all(&self.dir).map_err(|e| CaptureError(e.to_string()))
    }

    fn append(
        &mut self,
        track: Track,
        _seq: u32,
        _start_ms: u64,
        samples: Vec<i16>,
    ) -> Result<(), CaptureError> {
        let writer = self.writer(track)?;
        for s in samples {
            writer.write_sample(s).map_err(|e| CaptureError(e.to_string()))?;
        }
        Ok(())
    }

    fn finish(&mut self) -> Result<(), CaptureError> {
        for (_, writer) in self.writers.drain() {
            writer.finalize().map_err(|e| CaptureError(e.to_string()))?;
        }
        Ok(())
    }

    fn discard(&mut self) -> Result<(), CaptureError> {
        self.writers.clear();
        let _ = std::fs::remove_dir_all(&self.dir);
        Ok(())
    }
}
