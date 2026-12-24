//! The capture thread.

use super::*;

pub(super) struct TrackState {
    pub(super) track: Track,
    pub(super) resampler: Option<StreamResampler>,
    /// The microphone's: rumble, hum and steady hiss out, as every other
    /// microphone in the app has them taken out. The system track is what was
    /// played, and is left as it came.
    pub(super) cleaner: Option<Canceller>,
    pub(super) framer: ChunkFramer,
    pub(super) meter: LevelMeter,
    pub(super) silence: SilenceTracker,
    pub(super) source_rate: u32,
}

impl TrackState {
    pub(super) fn new(track: Track) -> Self {
        Self {
            track,
            resampler: None,
            cleaner: (track == Track::Mic).then(|| Canceller::new(Cleaning::Noise)),
            framer: ChunkFramer::new(track),
            meter: LevelMeter::new(),
            silence: SilenceTracker::default(),
            source_rate: 0,
        }
    }

    /// A new stream was opened at `elapsed_ms`, in place of a lost one: what
    /// the old one last measured is not how loud things are now, and the gap was
    /// not quiet but unheard. Quiet is counted afresh from here.
    pub(super) fn restart_level(&mut self, elapsed_ms: u64) {
        self.meter = LevelMeter::new();
        self.silence = SilenceTracker { silent_since_ms: Some(elapsed_ms) };
    }

    pub(super) fn ingest(
        &mut self,
        samples: &[f32],
        source_rate: u32,
        elapsed_ms: u64,
        sink: &mut dyn ChunkSink,
    ) -> Result<(), CaptureError> {
        if self.resampler.is_none() || self.source_rate != source_rate {
            self.source_rate = source_rate;
            self.resampler = Some(track_resampler(source_rate)?);
        }
        let mut resampled = Vec::new();
        self.resampler.as_mut().expect("just set").push(samples, &mut resampled)?;
        self.consume(&resampled, elapsed_ms, sink)
    }

    fn consume(
        &mut self,
        resampled_f32: &[f32],
        elapsed_ms: u64,
        sink: &mut dyn ChunkSink,
    ) -> Result<(), CaptureError> {
        let pcm: Vec<i16> = match &mut self.cleaner {
            Some(cleaner) => {
                // Whole 10 ms frames only; the rest waits for the next block,
                // and the few ms of it at the very end are dropped.
                let mut pcm = Vec::with_capacity(resampled_f32.len() + FRAME);
                cleaner.process(resampled_f32, &mut pcm);
                pcm
            }
            None => resampled_f32.iter().map(|&s| f32_to_i16(s)).collect(),
        };
        if pcm.is_empty() {
            return Ok(());
        }
        self.meter.push(&pcm);
        self.silence.update(self.meter.is_silent(self.track), elapsed_ms);
        for chunk in self.framer.push(&pcm, elapsed_ms) {
            sink.append(chunk.track, chunk.seq, chunk.start_ms, chunk.samples)?;
        }
        Ok(())
    }

    pub(super) fn flush(
        &mut self,
        elapsed_ms: u64,
        sink: &mut dyn ChunkSink,
    ) -> Result<(), CaptureError> {
        if let Some(resampler) = &mut self.resampler {
            let mut tail = Vec::new();
            resampler.flush(&mut tail)?;
            self.consume(&tail, elapsed_ms, sink)?;
        }
        if let Some(chunk) = self.framer.flush() {
            sink.append(chunk.track, chunk.seq, chunk.start_ms, chunk.samples)?;
        }
        Ok(())
    }

    /// The stream under this track has died. Send what the framer holds as a
    /// short chunk and forget the resampler, so that audio from a reopened
    /// stream starts a chunk of its own stamped at its own time. Without
    /// this the half-filled chunk keeps the `start_ms` of its first sample and
    /// whatever arrives after the gap (up to a minute later) is appended
    /// straight after it, so those words land far too early.
    pub(super) fn stream_lost(
        &mut self,
        elapsed_ms: u64,
        sink: &mut dyn ChunkSink,
    ) -> Result<(), CaptureError> {
        self.flush(elapsed_ms, sink)?;
        self.resampler = None;
        Ok(())
    }
}

/// `app.emit`, guarded for the window-free case -- see [`start`]'s doc on
/// `app`. A no-op when there is no window to tell.
pub(super) fn emit<T: serde::Serialize + Clone>(app: &Option<AppHandle>, name: &str, payload: T) {
    if let Some(app) = app {
        let _ = app.emit(name, payload);
    }
}

/// How many times [`run`]'s stop path retries `sink.finish()` before
/// leaving the recording for the service's own stale-recording recovery to
/// pick up -- see the comment where this is called.
pub(super) const FINISH_RETRIES: u32 = 4;

/// Retry `sink.finish()` a few times with growing backoff before giving up.
/// Mirrors `RecordingSink::send_with_retry`'s own shape (and, for a
/// `RecordingSink`, sits on top of it: `finish` calls `drain_pending`,
/// which already retries each chunk) but one level up, for the "finish"
/// call itself -- a vault that is briefly unreachable (a remote session's
/// connection stuttering right as the person hangs up) should not cost the
/// whole recording when every chunk might land fine a few seconds later.
///
/// Blocking is fine here: this runs on the capture thread, at the very end
/// of its life, after every chunk has already been sent or given up on.
pub(super) fn finish_with_retry(sink: &mut dyn ChunkSink) -> Result<(), CaptureError> {
    finish_with_retry_from(sink, Duration::from_millis(500))
}

/// [`finish_with_retry`], with the starting backoff broken out so a test
/// can shrink it without a real recording ever needing to.
pub(super) fn finish_with_retry_from(
    sink: &mut dyn ChunkSink,
    mut delay: Duration,
) -> Result<(), CaptureError> {
    let mut last_err = None;
    for attempt in 0..FINISH_RETRIES {
        if attempt > 0 {
            std::thread::sleep(delay);
            delay = (delay * 3).min(Duration::from_secs(10));
        }
        match sink.finish() {
            Ok(()) => return Ok(()),
            Err(e) => last_err = Some(e),
        }
    }
    Err(last_err.expect("looped at least once"))
}

#[allow(clippy::too_many_arguments)]
pub(super) fn run(
    recording: RecordingHandle,
    mut sink: Box<dyn ChunkSink>,
    tx: SyncSender<Event>,
    rx: Receiver<Event>,
    status: Arc<Mutex<Option<CaptureStatus>>>,
    events: Option<Arc<dyn EventSink>>,
    app: Option<AppHandle>,
    auto_stop_quiet: Option<Duration>,
) {
    let started_at = Instant::now();
    let elapsed_ms = || started_at.elapsed().as_millis() as u64;

    if let Err(e) = sink.begin() {
        tracing::warn!(error = %e, "meeting capture: sink refused to begin");
        emit(&app, STATUS_EVENT, Option::<CaptureStatus>::None);
        if let Some(app) = &app {
            crate::recordcard::on_ended(app, recording.id);
        }
        return;
    }

    let host = cpal::default_host();
    tracing::info!(host = %host.id().name(), "meeting capture: starting");

    let (mic_stream, mic_returns) = match open_mic(&host, tx.clone()) {
        Ok((s, returns)) => (Some(s), Some(returns)),
        Err(e) => {
            tracing::warn!(error = %e, "meeting capture: could not open the microphone");
            let _ = sink.discard();
            emit(&app, STATUS_EVENT, Option::<CaptureStatus>::None);
            if let Some(app) = &app {
                crate::recordcard::on_ended(app, recording.id);
            }
            return;
        }
    };

    let mut system_unavailable = None;
    let (system_stream, system_returns) = match open_system(&host, tx.clone()) {
        Ok((s, returns)) => (Some(s), Some(returns)),
        Err(e) => {
            tracing::info!(error = %e, "meeting capture: system audio unavailable, mic only");
            system_unavailable = Some(e.0);
            (None, None)
        }
    };
    let mut mic_stream = mic_stream;
    let mut system_stream = system_stream;
    let mut mic_returns = mic_returns;
    let mut system_returns = system_returns;

    let mut mics = MicLog::default();
    mics.opened(&host);
    let mut mic = TrackState::new(Track::Mic);
    let mut system = TrackState::new(Track::System);
    let mut stopped_reason: Option<String> = None;
    // The microphone died and did not come back within
    // [`MIC_REOPEN_PATIENCE`]. Unlike `stopped_reason` the audio so far is
    // sound, so this ends in a finish, not a discard.
    let mut mic_gave_up: Option<String> = None;
    // When the microphone was lost, and when it was last tried again.
    let mut mic_lost: Option<(Instant, Instant)> = None;
    // Why the last reopen failed, for the notification if it comes to that.
    let mut mic_gave_up_reason: Option<String> = None;
    let mut discard_on_stop = false;
    // Set only by an explicit `ControlMsg::Stop` -- a press of "Stop
    // recording", or `CaptureHandle`'s own `Drop` backstop, which sends the
    // same message. Everything else this loop can break `'outer` for (a
    // dead microphone that could not be reopened, an ingest or sink error,
    // auto-stop past the event's end) leaves this `false`, which is what
    // tells the cleanup below that nobody has been told capture is over yet
    // -- see `clear_stale_slot`.
    let mut explicit_stop = false;
    // When the "still on the call?" question was last put.
    let mut asked_still_on: Option<Instant> = None;
    let mut last_status_emit = Instant::now() - STATUS_INTERVAL;
    let mut last_system_retry = Instant::now();

    'outer: loop {
        match rx.recv_timeout(STATUS_INTERVAL) {
            Ok(Event::Audio { track, samples, source_rate }) => {
                if track == Track::Mic {
                    mics.sound(samples.len(), source_rate);
                }
                let (state, returns) = match track {
                    Track::Mic => (&mut mic, &mic_returns),
                    Track::System => (&mut system, &system_returns),
                };
                let result = state.ingest(&samples, source_rate, elapsed_ms(), sink.as_mut());
                // Hand the buffer back to `build_stream`'s pool now that
                // this thread is done reading it -- see that function's own
                // doc. Best-effort: a full pool (the callback outrunning
                // this thread) just means the buffer is dropped instead of
                // reused, not lost audio.
                if let Some(returns) = returns {
                    let _ = returns.try_send(samples);
                }
                if let Err(e) = result {
                    stopped_reason = Some(e.0);
                    break 'outer;
                }
            }
            Ok(Event::Error { track, kind, message }) => {
                tracing::warn!(?track, ?kind, %message, "meeting capture: stream error");
                // The stream carries on, from whatever is the default now.
                if track == Track::Mic && kind == cpal::ErrorKind::DeviceChanged {
                    mics.opened(&host);
                }
                if needs_reopen(kind) {
                    match track {
                        Track::Mic => {
                            mic_stream = None;
                            if let Err(e) = mic.stream_lost(elapsed_ms(), sink.as_mut()) {
                                stopped_reason = Some(e.0);
                                break 'outer;
                            }
                            // Not reset to `None` here the way `system_returns`
                            // is below: a successful reopen replaces it with a
                            // fresh pool, and a failed one leaves no stream
                            // to send a stale buffer back through.
                            match open_mic(&host, tx.clone()) {
                                Ok((s, returns)) => {
                                    mic_stream = Some(s);
                                    mic_returns = Some(returns);
                                    mic_lost = None;
                                    mic.restart_level(elapsed_ms());
                                    mics.opened(&host);
                                }
                                Err(e) => {
                                    // The system track carries on; the
                                    // microphone is tried again below.
                                    tracing::warn!(error = %e, "meeting capture: the microphone is gone; retrying");
                                    let now = Instant::now();
                                    mic_lost =
                                        Some((mic_lost.map_or(now, |(lost_at, _)| lost_at), now));
                                    mic_gave_up_reason = Some(e.0);
                                }
                            }
                        }
                        Track::System => {
                            system_stream = None;
                            system_returns = None;
                            match open_system(&host, tx.clone()) {
                                Ok((s, returns)) => {
                                    system_stream = Some(s);
                                    system_returns = Some(returns);
                                    system.restart_level(elapsed_ms());
                                }
                                Err(e) => system_unavailable = Some(e.0),
                            }
                        }
                    }
                }
            }
            Ok(Event::Control(ControlMsg::Stop { discard })) => {
                discard_on_stop = discard;
                explicit_stop = true;
                break 'outer;
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                // Nothing arrived this tick. On a backend that stops
                // calling the data callback while idle (WASAPI, notably --
                // see this module's doc), this is what keeps the loop
                // (and `meeting-status`) alive regardless.
            }
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break 'outer,
        }

        // The system track failed to open at all (no `Event::Error` will
        // ever arrive for a stream that never existed) or dropped out and
        // could not be reopened above -- either way, retry it slowly in the
        // background rather than leaving the call mic-only until it is
        // restarted by hand. See `SYSTEM_RETRY_INTERVAL`'s own doc.
        if system_stream.is_none() && last_system_retry.elapsed() >= SYSTEM_RETRY_INTERVAL {
            last_system_retry = Instant::now();
            match open_system(&host, tx.clone()) {
                Ok((s, returns)) => {
                    tracing::info!("meeting capture: system audio became available; reopened");
                    system_stream = Some(s);
                    system_returns = Some(returns);
                    system_unavailable = None;
                    system.restart_level(elapsed_ms());
                }
                Err(e) => system_unavailable = Some(e.0),
            }
        }

        if mic_stream.is_none()
            && let Some((lost_at, last_try)) = mic_lost
        {
            match mic_reopen(lost_at.elapsed(), last_try.elapsed()) {
                MicReopen::Wait => {}
                MicReopen::Try => match open_mic(&host, tx.clone()) {
                    Ok((s, returns)) => {
                        tracing::info!("meeting capture: the microphone is back");
                        mic_stream = Some(s);
                        mic_returns = Some(returns);
                        mic_lost = None;
                        mic.restart_level(elapsed_ms());
                        mics.opened(&host);
                    }
                    Err(e) => {
                        mic_lost = Some((lost_at, Instant::now()));
                        mic_gave_up_reason = Some(e.0);
                    }
                },
                MicReopen::GiveUp => {
                    mic_gave_up = Some(
                        mic_gave_up_reason
                            .take()
                            .unwrap_or_else(|| "the microphone stopped working".into()),
                    );
                    break 'outer;
                }
            }
        }

        if mic_stream.is_some() {
            mics.look_again(host.id().name());
        }

        if last_status_emit.elapsed() >= STATUS_INTERVAL {
            last_status_emit = Instant::now();
            let now_ms = elapsed_ms();
            let now = Timestamp::now();
            // A track with no stream is not quiet, it is not heard: what it
            // last measured must not go on counting as silence.
            let mic_silent =
                if mic_stream.is_some() { mic.silence.silent_for_ms(now_ms) } else { 0 };
            let system_silent =
                if system_stream.is_some() { system.silence.silent_for_ms(now_ms) } else { 0 };
            // With no system track the microphone decides alone, on the longer
            // quiet: a room that has emptied still ends the recording.
            let (others_silent, doubtful) = match &system_stream {
                Some(_) => (system_silent, call_is_on(&app)),
                None => (mic_silent, true),
            };
            let auto_stop_at_value = match auto_stop_quiet {
                Some(quiet) => auto_stop_at(
                    recording.event_end,
                    now,
                    mic_silent,
                    others_silent,
                    doubtful,
                    quiet,
                ),
                None => None,
            };
            let current = CaptureStatus {
                recording_id: recording.id,
                title: recording.title.clone(),
                automatic: recording.automatic,
                elapsed_ms: now_ms,
                mic_level: mic.meter.level(),
                system_level: system.meter.level(),
                system_silent_ms: system_silent,
                system_unavailable: system_unavailable.clone(),
                auto_stop_at: auto_stop_at_value,
            };
            emit(&app, STATUS_EVENT, &current);
            // The panel's recording card: the level for its meter, and
            // whatever else on it the status changes.
            if let Some(app) = &app {
                crate::recordcard::on_status(app, &current);
            }
            *status.lock().unwrap() = Some(current);

            if let Some(quiet) = auto_stop_quiet {
                match auto_stop_decision(
                    recording.event_end,
                    now,
                    mic_silent,
                    others_silent,
                    doubtful,
                    quiet,
                ) {
                    AutoStopDecision::Stop => {
                        tracing::info!(
                            mic_silent_ms = mic_silent,
                            system_silent_ms = system_silent,
                            "meeting capture: past the event's end and quiet; stopping"
                        );
                        break 'outer;
                    }
                    // Not on every tick, or an answer of "keep recording"
                    // would be undone a moment later; but again after a
                    // while, since a locked or reloading window misses it.
                    AutoStopDecision::AskToContinue => {
                        if asked_still_on.is_none_or(|at| at.elapsed() >= AUTO_STOP_ASK_AFTER) {
                            asked_still_on = Some(Instant::now());
                            emit(&app, STILL_ON_EVENT, recording.id);
                        }
                    }
                    AutoStopDecision::Continue => {}
                }
            }
        }
    }

    // Streams are dropped here, on the thread that opened them -- see this
    // module's doc on why they never leave it.
    drop(mic_stream);
    drop(system_stream);

    let now_ms = elapsed_ms();
    if let Some(reason) = &stopped_reason {
        tracing::warn!(error = %reason, "meeting capture: stopped");
        if let Some(events) = &events {
            events.notify(
                jatayu_service::events::Notification::warning("Recording stopped")
                    .body(reason.clone())
                    .domain(jatayu_service::Scope::Meetings)
                    .for_user(),
            );
        }
        let _ = sink.discard();
    } else {
        if let Some(reason) = &mic_gave_up {
            tracing::warn!(error = %reason, "meeting capture: the microphone did not come back; finishing with what was recorded");
            if let Some(events) = &events {
                events.notify(
                    jatayu_service::events::Notification::warning("Recording stopped")
                        .body(mic_lost_text(reason))
                        .domain(jatayu_service::Scope::Meetings)
                        .for_user(),
                );
            }
        }
        let flushed =
            mic.flush(now_ms, sink.as_mut()).and_then(|()| system.flush(now_ms, sink.as_mut()));
        let outcome = if discard_on_stop {
            sink.discard()
        } else {
            match flushed {
                Ok(()) => {
                    sink.heard(mics.heard());
                    finish_with_retry(sink.as_mut())
                }
                Err(e) => {
                    tracing::warn!(error = %e, "meeting capture: could not flush the last chunk");
                    sink.discard()
                }
            }
        };
        // `discard_on_stop`'s own `sink.discard()` above is never retried
        // past whatever `RecordingSink` itself already does (a person who
        // asked to throw a recording away should not be kept waiting on a
        // vault that has gone quiet); only the ordinary "finish" path below
        // gets the extra backoff, because unlike a discard it has real
        // audio worth waiting for.
        if let Err(e) = outcome {
            // `finish_with_retry` exhausted its attempts (or the flush
            // itself failed, in which case `sink.discard()` ran instead and
            // this is *its* error). Either way, nothing here deletes the
            // spool: every chunk `RecordingSink::append` already sent has
            // landed on the vault regardless of what `finish` does next,
            // and the sink is simply dropped, not asked to discard. The
            // service is left holding a row still in `Stage::Recording`
            // with no live capture behind it -- exactly what
            // `jatayu_service::meeting::spool`'s own recovery already
            // exists to notice: once `RECOVERY_STALE` (two minutes) passes
            // with no further chunk appended, `begin`'s own reclaiming pass
            // (or the periodic sweep at the next unlock) moves it on to
            // `Stage::Transcribing` from wherever its last chunk left off,
            // so a fresh recording is never blocked on this for more than
            // that. The notification below says as much, so the person
            // sees the audio as saved rather than lost.
            tracing::warn!(
                error = %e,
                "meeting capture: could not finish the recording after retrying; it will be \
                 recovered automatically"
            );
            if let Some(events) = &events {
                events.notify(
                    jatayu_service::events::Notification::warning(
                        "Recording saved but not finished",
                    )
                    .body("It will be finished automatically once the vault is reachable again.")
                    .domain(jatayu_service::Scope::Meetings)
                    .for_user(),
                );
            }
        }
    }

    *status.lock().unwrap() = None;
    emit(&app, STATUS_EVENT, Option::<CaptureStatus>::None);
    // The recording card comes down however capture ended. An explicit stop
    // took it down already; this is for the rest, and keeps a card for a
    // newer recording up.
    if let Some(app) = &app {
        crate::recordcard::on_ended(app, recording.id);
    }

    // Capture ending on its own -- auto-stop, a dead microphone, a sink
    // error -- is not the same as somebody stopping it: nothing has told
    // the slot holding this handle, or the tray, that there is nothing left
    // to stop. An explicit stop already cleared both itself (`meeting.rs`'s
    // `stop`), so only reach in here when this thread is the one that
    // decided to end.
    if !explicit_stop {
        clear_stale_slot(&app, recording.id);
    }
}

/// Whether another application is in a call on the microphone, where that is
/// watched (see [`crate::micwatch`]); `false` where it is not. Any call, not
/// only one `offers` has linked to this recording: one joined late is not
/// linked, and cutting it off costs more than recording an empty room for
/// [`AUTO_STOP_ASK_AFTER`].
fn call_is_on(app: &Option<AppHandle>) -> bool {
    app.as_ref()
        .and_then(|app| app.try_state::<crate::micwatch::MicWatch>())
        .is_some_and(|m| m.session_active())
}

/// The notification's body when the microphone could not be brought back:
/// the recording is kept, and the person is told so.
pub(super) fn mic_lost_text(reason: &str) -> String {
    format!(
        "The microphone stopped working ({reason}) and did not come back within {} seconds. \
         What was recorded up to then is being written up as notes.",
        MIC_REOPEN_PATIENCE.as_secs()
    )
}

/// Undo what a capture thread ending on its own would otherwise leave
/// stuck: the slot still holding this recording's [`CaptureHandle`] (so
/// every later `meeting_start` is refused as "already in progress", and
/// automatic recordings are silently skipped) and the tray still saying
/// "Stop recording" for a capture that has already stopped.
///
/// Only reaches in when there is a window to reach into -- `app` is `None`
/// for the window-free caller `start`'s own doc describes, and there is
/// nothing here for it to clear; [`crate::meeting::begin_headless`]'s own
/// backstop (a slot whose capture thread has already finished is treated as
/// free) is what recovers that case instead, and is what a window-free test
/// exercises. `recording_id` is compared before clearing even with a
/// window: by the time this runs, the slot might already hold a *different*
/// recording that started after this one ended, and this must never clobber
/// that one.
fn clear_stale_slot(app: &Option<AppHandle>, recording_id: RecordingId) {
    let Some(app) = app else { return };
    let stale = if let Some(state) = app.try_state::<crate::state::AppState>() {
        let mut slot = state.capture().lock().unwrap();
        let stale =
            matches!(&*slot, Some(CaptureSlot::Recording(h)) if h.recording_id == recording_id);
        if stale {
            *slot = None;
        }
        stale
    } else {
        false
    };
    // Gated on the same check as the slot itself: if a newer recording is
    // already under way by the time this runs, the tray is already telling
    // the truth about *that* one, and resetting it here would wrongly say
    // "not recording" out from under a capture that genuinely still is.
    if stale && let Some(tray) = app.try_state::<crate::tray::Tray>() {
        let _ = tray.set_recording(app, None);
    }
    // The offers hub's half of "nothing is recording any more" -- see
    // `offers::on_recording_stopped` -- under the same gate, for the same
    // reason.
    if stale {
        crate::offers::on_recording_stopped(app, crate::offers::StopCause::Automatic);
    }
}
