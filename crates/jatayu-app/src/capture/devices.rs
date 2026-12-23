//! Driving cpal: the streams, and what they hand to the capture thread.

use super::*;

// ---- driving cpal ---------------------------------------------------------

/// What one `cpal` callback (or its error callback) hands to the capture
/// thread. `Audio` is pushed with `try_send` and may be dropped under
/// backpressure; `Error` and `Control` use a blocking `send` -- both are
/// rare, and losing one matters more than losing an audio block.
pub(super) enum Event {
    Audio { track: Track, samples: Vec<f32>, source_rate: u32 },
    Error { track: Track, kind: cpal::ErrorKind, message: String },
    Control(ControlMsg),
}

pub(super) enum ControlMsg {
    Stop { discard: bool },
}

/// Build and start an input stream on `device`, downmixing every callback
/// to mono and pushing it through `tx`. Shared by the microphone (an
/// ordinary input device) and the system track (an output device opened as
/// input -- the loopback trick this module's doc explains).
///
/// `audio::input::open_input` does the work, and its doc has the realtime
/// rules, including the pool of buffers the `SyncSender<Vec<f32>>` this
/// returns alongside the stream refills: the capture thread (`run`, or
/// `record_mic_only`'s own loop) sends a buffer back through it once done
/// reading from it. [`RAW_CHANNEL_CAPACITY`] is also the most blocks that can
/// be in flight at once, so it is the pool's size.
pub(super) fn build_stream(
    device: &cpal::Device,
    config: &SupportedStreamConfig,
    track: Track,
    tx: SyncSender<Event>,
) -> Result<(cpal::Stream, SyncSender<Vec<f32>>), CaptureError> {
    let source_rate = config.sample_rate();
    let tx_err = tx.clone();
    input::open_input(
        device,
        config,
        "stream",
        RAW_CHANNEL_CAPACITY,
        move |samples, _| {
            // Never blocks the realtime callback: a full channel means the
            // capture thread is behind, and dropping this block is a missed
            // fraction of a second, not a stall. A disconnected one means the
            // capture thread is gone, and there is nothing more to do.
            let _ = tx.try_send(Event::Audio { track, samples, source_rate });
        },
        move |e: cpal::Error| {
            let _ = tx_err.try_send(Event::Error { track, kind: e.kind(), message: e.to_string() });
        },
    )
}

pub(super) fn open_mic(
    host: &cpal::Host,
    tx: SyncSender<Event>,
) -> Result<(cpal::Stream, SyncSender<Vec<f32>>), CaptureError> {
    let device =
        host.default_input_device().ok_or_else(|| CaptureError("no microphone found".into()))?;
    let config = device
        .default_input_config()
        .map_err(|e| CaptureError(format!("microphone config: {e}")))?;
    build_stream(&device, &config, Track::Mic, tx)
}

/// Record the microphone alone, for `seconds`, resampled to [`SAMPLE_RATE`]
/// mono and cleaned exactly like a call's mic track, so a voiceprint is taken
/// from the same sound it is later matched against -- what `meeting.rs`'s
/// `voice_enrol` command hands the service. No system track, no chunk
/// framing, no sink: a voiceprint sample is one short clip, not a call, and it
/// must not pick up whoever the microphone is not.
///
/// Blocking for the whole of `seconds`; call this off the async runtime the
/// way every other disk- or device-bound call in this crate is called.
pub fn record_mic_only(seconds: u32) -> Result<Vec<i16>, CaptureError> {
    let host = cpal::default_host();
    if host.default_input_device().is_none() {
        return Err(CaptureError("no microphone found".into()));
    }
    let (tx, rx) = std::sync::mpsc::sync_channel::<Event>(RAW_CHANNEL_CAPACITY);
    // A one-shot clip has no long steady state for the buffer pool to pay
    // off in, so its returned buffers are simply left unreturned -- see
    // `build_stream`'s own doc on the pool; running dry just means it falls
    // back to allocating, exactly as it did before the pool existed.
    let (stream, _returns) = open_mic(&host, tx)?;

    let mut resampler: Option<StreamResampler> = None;
    let mut cleaner = Canceller::new(Cleaning::Noise);
    let mut out: Vec<i16> = Vec::new();
    let deadline = Instant::now() + Duration::from_secs(u64::from(seconds));
    let outcome: Result<(), CaptureError> = (|| {
        while Instant::now() < deadline {
            match rx.recv_timeout(Duration::from_millis(200)) {
                Ok(Event::Audio { track: Track::Mic, samples, source_rate }) => {
                    if resampler.is_none() {
                        resampler = Some(track_resampler(source_rate)?);
                    }
                    let mut resampled = Vec::new();
                    resampler.as_mut().expect("just set").push(&samples, &mut resampled)?;
                    cleaner.process(&resampled, &mut out);
                }
                Ok(Event::Audio { .. }) => {} // the system track, if somehow raised: ignored
                Ok(Event::Error { message, .. }) => return Err(CaptureError(message)),
                Ok(Event::Control(_)) => {}
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
            }
        }
        Ok(())
    })();

    drop(stream);
    outcome?;
    if let Some(mut resampler) = resampler {
        let mut tail = Vec::new();
        resampler.flush(&mut tail)?;
        cleaner.process(&tail, &mut out);
    }
    Ok(out)
}

/// The loopback trick, in one call: open the default *output* device as an
/// input. `supports_input()` is false for a plain output-only device on
/// most backends, so the config comes from the output side instead --
/// `cpal`'s WASAPI and Core Audio backends detect that this is an
/// output-direction device and enable their own loopback mode; PipeWire's
/// host exposes the device as duplex to begin with.
pub(super) fn open_system(
    host: &cpal::Host,
    tx: SyncSender<Event>,
) -> Result<(cpal::Stream, SyncSender<Vec<f32>>), CaptureError> {
    let device = host
        .default_output_device()
        .ok_or_else(|| CaptureError(system_unavailable_reason("no default output device")))?;
    let config = if device.supports_input() {
        device.default_input_config()
    } else {
        device.default_output_config()
    }
    .map_err(|e| CaptureError(system_unavailable_reason(&e.to_string())))?;
    build_stream(&device, &config, Track::System, tx)
        .map_err(|e| CaptureError(system_unavailable_reason(&e.0)))
}

/// Whether a `cpal` error means the stream is dead and must be rebuilt, as
/// opposed to one it already recovered from on its own (`DeviceChanged`: a
/// default-device stream that just silently rerouted) or one worth noting
/// but not acting on (`Xrun`, `RealtimeDenied`).
pub(super) fn needs_reopen(kind: cpal::ErrorKind) -> bool {
    matches!(
        kind,
        cpal::ErrorKind::DeviceNotAvailable
            | cpal::ErrorKind::StreamInvalidated
            | cpal::ErrorKind::HostUnavailable
            | cpal::ErrorKind::BackendError
    )
}
