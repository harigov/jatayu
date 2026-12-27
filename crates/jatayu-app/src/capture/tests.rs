use jatayu_service::error::CommandError;

use super::*;

fn samples(n: usize, value: i16) -> Vec<i16> {
    vec![value; n]
}

// ---- ChunkFramer ---------------------------------------------------

#[test]
fn frames_full_chunks_with_increasing_seq() {
    let mut framer = ChunkFramer::new(Track::Mic);
    let mut chunks = framer.push(&samples(CHUNK_SAMPLES, 100), 0);
    assert_eq!(chunks.len(), 1);
    let first = chunks.remove(0);
    assert_eq!(first.seq, 0);
    assert_eq!(first.start_ms, 0);
    assert_eq!(first.samples.len(), CHUNK_SAMPLES);

    let mut chunks = framer.push(&samples(CHUNK_SAMPLES, 200), 30_000);
    let second = chunks.remove(0);
    assert_eq!(second.seq, 1);
    assert_eq!(second.start_ms, 30_000);
}

#[test]
fn flushes_a_final_partial_chunk_on_stop() {
    let mut framer = ChunkFramer::new(Track::System);
    assert!(framer.push(&samples(100, 1), 0).is_empty());
    let flushed = framer.flush().expect("partial chunk");
    assert_eq!(flushed.seq, 0);
    assert_eq!(flushed.samples.len(), 100);
    assert!(framer.flush().is_none(), "nothing left to flush twice");
}

#[test]
fn reanchors_start_ms_to_wall_clock_at_each_chunk_start() {
    // Feed a chunk's worth of samples but claim, via `now_ms`, that
    // real time took longer than the sample count alone would imply --
    // the way a device that briefly starved the buffer would. The next
    // chunk's `start_ms` must reflect that, not `seq * CHUNK_SECONDS *
    // 1000`.
    let mut framer = ChunkFramer::new(Track::Mic);
    framer.push(&samples(CHUNK_SAMPLES, 1), 0);
    let mut chunks = framer.push(&samples(10, 1), 31_500);
    let partial_start = chunks.pop().map(|_| ()).is_none(); // no full chunk yet
    assert!(partial_start);
    let flushed = framer.flush().unwrap();
    assert_eq!(flushed.start_ms, 31_500, "re-anchored to wall clock, not 30_000");
}

#[test]
fn a_gap_shows_up_as_a_jump_in_the_next_starts_ms() {
    let mut framer = ChunkFramer::new(Track::System);
    framer.push(&samples(CHUNK_SAMPLES, 1), 0);
    // The stream was down for a reopen between chunks; audio resumes
    // well after 30_000ms would have suggested.
    let mut chunks = framer.push(&samples(CHUNK_SAMPLES, 1), 45_000);
    let second = chunks.remove(0);
    assert_eq!(second.start_ms, 45_000);
}

// ---- resampling ------------------------------------------------------

fn sine(rate: u32, seconds: f32, freq: f32, amplitude: f32) -> Vec<f32> {
    let n = (rate as f32 * seconds) as usize;
    (0..n)
        .map(|i| amplitude * (2.0 * std::f32::consts::PI * freq * i as f32 / rate as f32).sin())
        .collect()
}

fn rms(samples: &[f32]) -> f32 {
    (samples.iter().map(|s| s * s).sum::<f32>() / samples.len() as f32).sqrt()
}

#[test]
fn resamples_48k_mono_to_16k() {
    let input = sine(48_000, 1.0, 440.0, 0.5);
    let mut resampler = track_resampler(48_000).unwrap();
    let mut out = Vec::new();
    resampler.push(&input, &mut out).unwrap();
    resampler.flush(&mut out).unwrap();
    // 48kHz -> 16kHz is exactly 3:1; within a chunk or two of a second
    // of input, one second of output at the new rate.
    let expected = SAMPLE_RATE as usize;
    assert!(
        out.len().abs_diff(expected) < 2000,
        "expected roughly {expected} samples, got {}",
        out.len()
    );
    // The tone survives the trip: not silence, not clipped away.
    assert!(rms(&out) > 0.1, "resampled tone should not be near-silent, rms={}", rms(&out));
}

#[test]
fn resamples_44_1k_to_16k() {
    let input = sine(44_100, 0.5, 440.0, 0.5);
    let mut resampler = track_resampler(44_100).unwrap();
    let mut out = Vec::new();
    resampler.push(&input, &mut out).unwrap();
    resampler.flush(&mut out).unwrap();
    let expected = (SAMPLE_RATE as f32 * 0.5) as usize;
    assert!(out.len().abs_diff(expected) < 2000);
}

// ---- level meter / silence -------------------------------------------

#[test]
fn level_meter_reports_silence_and_signal() {
    let mut meter = LevelMeter::new();
    meter.push(&samples(1000, 0));
    assert!(meter.is_silent(Track::Mic));
    meter.push(&samples(1000, i16::MAX));
    assert!(!meter.is_silent(Track::Mic));
    assert!(meter.level() > MIC_SILENCE_RMS);
}

#[test]
fn silence_tracker_measures_continuous_quiet() {
    let mut tracker = SilenceTracker::default();
    assert_eq!(tracker.update(true, 1_000), 0);
    assert_eq!(tracker.update(true, 5_000), 4_000);
    assert_eq!(tracker.update(false, 6_000), 0, "a live sample resets it");
    assert_eq!(tracker.update(true, 6_500), 0, "silence starts fresh again");
}

// ---- auto-stop ---------------------------------------------------------

fn ts(seconds_from_epoch: i64) -> Timestamp {
    Timestamp::from_second(seconds_from_epoch).unwrap()
}

#[test]
fn auto_stop_never_fires_before_the_event_ends() {
    let end = ts(1000);
    let decision = auto_stop_decision(Some(end), ts(999), 999_999, 999_999, false, AUTO_STOP_QUIET);
    assert_eq!(decision, AutoStopDecision::Continue);
}

#[test]
fn auto_stop_waits_for_both_tracks_to_be_quiet() {
    let end = ts(1000);
    // Past the end, but only one track has been quiet long enough.
    let decision = auto_stop_decision(Some(end), ts(1130), 130_000, 10_000, false, AUTO_STOP_QUIET);
    assert_eq!(decision, AutoStopDecision::Continue);
}

#[test]
fn auto_stop_fires_after_two_minutes_of_mutual_quiet() {
    let end = ts(1000);
    let decision =
        auto_stop_decision(Some(end), ts(1130), 125_000, 121_000, false, AUTO_STOP_QUIET);
    assert_eq!(decision, AutoStopDecision::Stop);
}

#[test]
fn auto_stop_asks_after_thirty_minutes_if_still_going() {
    let end = ts(1000);
    let decision = auto_stop_decision(Some(end), ts(1000 + 1800), 0, 0, false, AUTO_STOP_QUIET);
    assert_eq!(decision, AutoStopDecision::AskToContinue);
}

#[test]
fn auto_stop_does_nothing_without_an_event() {
    let decision = auto_stop_decision(None, ts(100_000), 999_999, 999_999, false, AUTO_STOP_QUIET);
    assert_eq!(decision, AutoStopDecision::Continue);
}

#[test]
fn auto_stop_at_is_armed_only_once_both_tracks_are_currently_silent() {
    let end = ts(1000);
    assert_eq!(
        auto_stop_at(Some(end), ts(1010), 0, 5_000, false, AUTO_STOP_QUIET),
        None,
        "mic is currently live"
    );
    let armed = auto_stop_at(Some(end), ts(1010), 5_000, 5_000, false, AUTO_STOP_QUIET);
    assert_eq!(armed, Some(ts(1125)), "two minutes from when both went quiet");
    assert_eq!(
        auto_stop_at(Some(end), ts(1010), 5_000, 5_000, true, AUTO_STOP_QUIET),
        Some(ts(1005 + 1800)),
        "much later while the call is still on"
    );
}

#[test]
fn quiet_before_the_scheduled_end_does_not_count() {
    let end = ts(1000);
    // Ten minutes of quiet as the scheduled end comes: not a reason to
    // stop on the dot.
    let at = |now| auto_stop_decision(Some(end), ts(now), 600_000, 600_000, false, AUTO_STOP_QUIET);
    assert_eq!(at(1000), AutoStopDecision::Continue);
    assert_eq!(at(1119), AutoStopDecision::Continue);
    assert_eq!(at(1120), AutoStopDecision::Stop);
    assert_eq!(
        auto_stop_at(Some(end), ts(1000), 600_000, 600_000, false, AUTO_STOP_QUIET),
        Some(ts(1120)),
        "and what the window says agrees"
    );
}

#[test]
fn a_call_still_on_outlasts_a_long_quiet() {
    let end = ts(1000);
    let at = |now, silent_ms| {
        auto_stop_decision(Some(end), ts(now), silent_ms, silent_ms, true, AUTO_STOP_QUIET)
    };
    assert_eq!(at(1600, 900_000), AutoStopDecision::Continue);
    assert_eq!(at(1000 + 1800, 900_000), AutoStopDecision::AskToContinue);
    assert_eq!(
        at(1000 + 1800, 1_800_000),
        AutoStopDecision::Stop,
        "half an hour without a sound: a program that never let go of the microphone"
    );
}

#[test]
fn a_quiet_call_is_not_silence_but_a_quiet_room_is() {
    let mut meter = LevelMeter::new();
    // About -43 dB, the quietest real sentence measured.
    meter.push(&samples(4_800, 232));
    assert!(!meter.is_silent(Track::System));
    assert!(meter.is_silent(Track::Mic), "in a room, that is a chair or a keyboard");
    meter.push(&samples(4_800, 0));
    assert!(meter.is_silent(Track::System));
}

#[test]
fn a_reopened_stream_counts_its_quiet_from_the_reopening() {
    let mut state = TrackState::new(Track::System);
    state.silence.update(true, 1_000);
    state.meter.push(&samples(1_000, i16::MAX));
    // Lost at some point, and back three minutes later.
    state.restart_level(181_000);
    assert_eq!(state.silence.silent_for_ms(181_000), 0);
    assert_eq!(state.silence.silent_for_ms(186_000), 5_000);
    assert_eq!(state.meter.level(), 0.0);
}

// ---- mic-only fallback --------------------------------------------------

#[test]
fn system_unavailable_reason_names_the_platform() {
    let reason = system_unavailable_reason("no default output device");
    assert!(reason.contains("microphone only"));
    #[cfg(target_os = "linux")]
    assert!(reason.contains("PipeWire"));
}

// ---- ChunkSink implementations -----------------------------------------

struct VecSink {
    chunks: Vec<(Track, u32, u64, usize)>,
    finished: bool,
    discarded: bool,
}

impl VecSink {
    fn new() -> Self {
        Self { chunks: Vec::new(), finished: false, discarded: false }
    }
}

impl ChunkSink for VecSink {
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
        self.chunks.push((track, seq, start_ms, samples.len()));
        Ok(())
    }
    fn finish(&mut self) -> Result<(), CaptureError> {
        self.finished = true;
        Ok(())
    }
    fn discard(&mut self) -> Result<(), CaptureError> {
        self.discarded = true;
        Ok(())
    }
}

#[test]
fn track_state_ingest_frames_and_forwards_to_the_sink() {
    let mut state = TrackState::new(Track::Mic);
    let mut sink = VecSink::new();
    let one_chunk_of_source_audio = sine(48_000, 30.5, 440.0, 0.5);
    state.ingest(&one_chunk_of_source_audio, 48_000, 0, &mut sink).unwrap();
    state.flush(31_000, &mut sink).unwrap();
    assert!(!sink.chunks.is_empty());
    assert_eq!(sink.chunks[0].0, Track::Mic);
    assert_eq!(sink.chunks[0].1, 0);
    // The chunker's own tests cover exact sizing; here just confirm the
    // seam moves data through.
    assert!(sink.chunks.iter().map(|c| c.3).sum::<usize>() > 0);
}

#[test]
fn a_lost_stream_sends_its_partial_chunk_and_the_next_starts_at_its_own_time() {
    let mut state = TrackState::new(Track::Mic);
    let mut sink = VecSink::new();
    state.ingest(&sine(48_000, 2.0, 440.0, 0.5), 48_000, 1_000, &mut sink).unwrap();
    assert!(sink.chunks.is_empty(), "two seconds is not a whole chunk");
    state.stream_lost(3_000, &mut sink).unwrap();
    assert_eq!(sink.chunks.len(), 1, "the partial chunk went out as it was");
    assert_eq!(sink.chunks[0].2, 1_000);

    // The microphone comes back 40 s later.
    state.ingest(&sine(48_000, 2.0, 440.0, 0.5), 48_000, 43_000, &mut sink).unwrap();
    state.flush(45_000, &mut sink).unwrap();
    assert_eq!(sink.chunks.len(), 2);
    assert_eq!(sink.chunks[1].1, 1);
    assert_eq!(sink.chunks[1].2, 43_000, "stamped at its own start, not the old chunk's");
}

#[test]
fn the_microphone_track_is_cleaned_of_rumble_and_the_system_track_is_not() {
    let desk = sine(48_000, 3.0, 20.0, 0.3);
    let mut sink = VecSink::new();
    let (mut mic, mut system) = (TrackState::new(Track::Mic), TrackState::new(Track::System));
    mic.ingest(&desk, 48_000, 0, &mut sink).unwrap();
    system.ingest(&desk, 48_000, 0, &mut sink).unwrap();
    let (mic, system) = (mic.meter.level(), system.meter.level());
    assert!(mic < system / 100.0, "mic {mic}, system {system}");
}

#[test]
fn file_sink_writes_and_can_be_discarded() {
    let dir = std::env::temp_dir().join(format!("jatayu-capture-test-{}", std::process::id()));
    let mut sink = FileSink::new(&dir);
    sink.begin().unwrap();
    sink.append(Track::Mic, 0, 0, vec![0; 1600]).unwrap();
    sink.finish().unwrap();
    assert!(dir.join("mic.wav").exists());
    let _ = std::fs::remove_dir_all(&dir);
}

// ---- finish_with_retry --------------------------------------------------

/// A sink whose `finish` fails `fail_times` times before succeeding --
/// standing in for `RecordingSink::finish` when the vault (or the final
/// `finish_recording` round trip specifically) is briefly unreachable.
struct FlakyFinishSink {
    fail_times: u32,
    attempts: u32,
}

impl ChunkSink for FlakyFinishSink {
    fn begin(&mut self) -> Result<(), CaptureError> {
        Ok(())
    }
    fn append(
        &mut self,
        _track: Track,
        _seq: u32,
        _start_ms: u64,
        _samples: Vec<i16>,
    ) -> Result<(), CaptureError> {
        Ok(())
    }
    fn finish(&mut self) -> Result<(), CaptureError> {
        self.attempts += 1;
        if self.attempts <= self.fail_times {
            Err(CaptureError("vault unreachable".into()))
        } else {
            Ok(())
        }
    }
    fn discard(&mut self) -> Result<(), CaptureError> {
        Ok(())
    }
}

fn stretches(all: &[(Option<&str>, u64)]) -> Vec<(Option<String>, Duration)> {
    all.iter().map(|(n, ms)| (n.map(str::to_string), Duration::from_millis(*ms))).collect()
}

fn named(name: &str) -> Option<MicHeard> {
    Some(MicHeard::Named { name: name.into() })
}

#[test]
fn one_microphone_all_along_is_named_however_often_it_was_reopened() {
    let heard = |all: &[(Option<&str>, u64)]| mic_heard(&stretches(all));
    assert_eq!(heard(&[(Some("Jabra"), 60_000)]), named("Jabra"));
    assert_eq!(heard(&[(Some("Jabra"), 60_000), (Some("Jabra"), 500)]), named("Jabra"));
    // Two short runs of one device are one long enough to count.
    assert_eq!(
        heard(&[(Some("Laptop"), 9_000), (Some("Jabra"), 1_500), (Some("Jabra"), 1_500)]),
        Some(MicHeard::Mixed)
    );
}

#[test]
fn two_microphones_are_mixed_unless_one_was_only_passed_through() {
    let heard = |all: &[(Option<&str>, u64)]| mic_heard(&stretches(all));
    assert_eq!(heard(&[(Some("Laptop"), 30_000), (Some("Jabra"), 30_000)]), Some(MicHeard::Mixed));
    assert_eq!(heard(&[(Some("Laptop"), 1_900), (Some("Jabra"), 30_000)]), named("Jabra"));
    assert_eq!(
        heard(&[(Some("Jabra"), 30_000), (None, 1_000), (Some("Jabra"), 30_000)]),
        named("Jabra")
    );
}

#[test]
fn a_microphone_nobody_could_name_leaves_it_unknown() {
    let heard = |all: &[(Option<&str>, u64)]| mic_heard(&stretches(all));
    assert_eq!(heard(&[]), None);
    assert_eq!(heard(&[(None, 60_000)]), None);
    assert_eq!(heard(&[(None, 60_000), (None, 60_000)]), None);
    assert_eq!(heard(&[(Some("Jabra"), 60_000), (None, 60_000)]), None, "not all along");
}

#[test]
fn a_recording_too_short_to_count_goes_by_what_it_heard_most_of() {
    let heard = |all: &[(Option<&str>, u64)]| mic_heard(&stretches(all));
    assert_eq!(heard(&[(Some("Jabra"), 800)]), named("Jabra"));
    assert_eq!(heard(&[(Some("Laptop"), 300), (Some("Jabra"), 1_200)]), named("Jabra"));
    assert_eq!(heard(&[(None, 800)]), None);
}

#[test]
fn the_name_is_asked_for_again_only_where_a_move_goes_unsaid() {
    let due = MIC_LOOK_AGAIN;
    assert!(looks_again("ALSA", due, false));
    assert!(!looks_again("ALSA", due - Duration::from_millis(1), false));
    assert!(!looks_again("ALSA", due * 3, true), "one look-up at a time");
    for host in ["PipeWire", "CoreAudio", "WASAPI"] {
        assert!(!looks_again(host, due * 3, false), "{host}");
    }
}

/// A log whose look-ups have answered: each stretch's name, length in
/// milliseconds, and whether it was only looked again.
fn log(all: &[(Option<&str>, u64, bool)]) -> MicLog {
    let stretches = all.iter().map(|&(answer, ms, looked_again)| {
        let (tx, name) = std::sync::mpsc::sync_channel(1);
        tx.send(answer.map(str::to_string)).unwrap();
        MicStretch { name, heard: Duration::from_millis(ms), looked_again }
    });
    MicLog { stretches: stretches.collect(), looking: None }
}

#[test]
fn looking_again_finds_a_switch_and_nothing_else() {
    let jabra = Some("Jabra");
    let same = log(&[(jabra, 20_000, false), (jabra, 20_000, true)]);
    assert_eq!(same.heard(), named("Jabra"));
    let moved = log(&[(Some("Laptop"), 20_000, false), (jabra, 20_000, true)]);
    assert_eq!(moved.heard(), Some(MicHeard::Mixed));
}

#[test]
fn a_second_look_that_fails_does_not_lose_the_name() {
    let jabra = Some("Jabra");
    let failed = log(&[(jabra, 20_000, false), (None, 20_000, true), (None, 20_000, true)]);
    assert_eq!(failed.heard(), named("Jabra"));
    // A device that did change and cannot be named is still unknown.
    let changed = log(&[(jabra, 20_000, false), (None, 20_000, false)]);
    assert_eq!(changed.heard(), None);
}

#[test]
fn the_recording_sink_says_the_microphone_only_when_it_knows_it() {
    let sent = Arc::new(Mutex::new(Vec::new()));
    for mic in [None, named("Jabra"), Some(MicHeard::Mixed)] {
        let log = sent.clone();
        let mut sink = RecordingSink::new(
            RecordingId::new(),
            Box::new(move |_, args| {
                log.lock().unwrap().push(args.get("mic").cloned());
                Ok(Value::Null)
            }),
        );
        sink.heard(mic);
        sink.finish().unwrap();
    }
    assert_eq!(
        *sent.lock().unwrap(),
        [None, Some(json!({ "type": "named", "name": "Jabra" })), Some(json!({ "type": "mixed" }))]
    );
}

#[test]
fn a_lost_microphone_is_retried_every_two_seconds_then_given_up_on() {
    let s = Duration::from_secs;
    assert_eq!(mic_reopen(s(0), s(0)), MicReopen::Wait);
    assert_eq!(mic_reopen(s(1), s(1)), MicReopen::Wait);
    assert_eq!(mic_reopen(s(2), s(2)), MicReopen::Try);
    assert_eq!(mic_reopen(s(10), s(1)), MicReopen::Wait);
    assert_eq!(mic_reopen(s(59), s(2)), MicReopen::Try);
    // Out of patience, whether or not a try is due.
    assert_eq!(mic_reopen(s(60), s(0)), MicReopen::GiveUp);
    assert_eq!(mic_reopen(s(90), s(5)), MicReopen::GiveUp);
}

#[test]
fn the_notification_for_a_lost_microphone_says_the_call_was_kept() {
    let text = mic_lost_text("no microphone found");
    assert!(text.contains("no microphone found"));
    assert!(text.contains("60 seconds"));
    assert!(text.contains("written up"));
}

#[test]
fn finish_with_retry_succeeds_once_the_transient_failure_clears() {
    let mut sink = FlakyFinishSink { fail_times: 2, attempts: 0 };
    finish_with_retry_from(&mut sink, Duration::from_millis(1)).unwrap();
    assert_eq!(sink.attempts, 3, "two failures, then the try that finally lands");
}

#[test]
fn finish_with_retry_gives_up_after_its_own_cap_without_discarding() {
    // A sink that never recovers: `finish_with_retry` must stop after
    // `FINISH_RETRIES` attempts (not loop forever) and hand the error
    // back rather than silently swallowing it -- `run`'s caller is what
    // decides not to discard on this error, but this proves the retry
    // loop itself is bounded.
    let mut sink = FlakyFinishSink { fail_times: u32::MAX, attempts: 0 };
    let err = finish_with_retry_from(&mut sink, Duration::from_millis(1)).unwrap_err();
    assert_eq!(sink.attempts, FINISH_RETRIES);
    assert!(err.0.contains("vault unreachable"));
}

// ---- after the recording ends --------------------------------------------

/// What the outbox said, one body per notice.
#[derive(Default)]
struct Said(Mutex<Vec<String>>);

impl EventSink for Said {
    fn notify(&self, notification: jatayu_service::events::Notification) {
        self.0.lock().unwrap().push(notification.body.unwrap_or_default());
    }
}

#[test]
fn a_recording_that_cannot_be_finished_yet_is_kept_and_not_thrown_away() {
    let sink = Box::new(FlakyFinishSink { fail_times: u32::MAX, attempts: 0 });
    assert!(finish_or_keep(sink, Duration::from_millis(1)).is_some());
    let sink = Box::new(FlakyFinishSink { fail_times: 1, attempts: 0 });
    assert!(finish_or_keep(sink, Duration::from_millis(1)).is_none());
}

#[test]
fn the_outbox_sends_until_the_vault_is_back_and_says_it_arrived() {
    let said = Said::default();
    let mut waited = Duration::ZERO;
    let sink = Box::new(FlakyFinishSink { fail_times: 3, attempts: 0 });
    super::outbox::send(sink, Some(&said), "Standup", |step| waited += step);
    assert_eq!(waited, Duration::from_secs(5 + 10 + 20 + 40));
    let said = said.0.lock().unwrap();
    assert_eq!(
        *said,
        [
            "Not all of “Standup” has reached your vault. Keep Jatayu open.",
            "“Standup” has reached your vault.",
        ]
    );
}

#[test]
fn the_outbox_stops_when_the_vault_will_not_take_the_rest() {
    let call = Box::new(|_: &str, _: Value| -> CommandResult<Value> {
        Err(CommandError::new("invalid", "recording is done and cannot take more audio"))
    });
    let mut sink = RecordingSink::new(RecordingId::new(), call);
    sink.append(Track::Mic, 0, 0, vec![1, 2, 3]).unwrap();
    let said = Said::default();
    let mut waited = Duration::ZERO;
    super::outbox::send(Box::new(sink), Some(&said), "Review", |step| waited += step);
    assert_eq!(waited, Duration::from_secs(5), "one try");
    let said = said.0.lock().unwrap();
    assert_eq!(said.last().unwrap(), "The last part of “Review” couldn’t be added.");
}

#[test]
fn the_outbox_gives_up_once_the_app_has_left_that_computer() {
    let call = Box::new(|_: &str, _: Value| -> CommandResult<Value> {
        panic!("nothing is sent to a computer that was left")
    });
    let sink = RecordingSink::new(RecordingId::new(), call)
        .with_host(Some("Study".into()), Box::new(|| true));
    let said = Said::default();
    super::outbox::send(Box::new(sink), Some(&said), "Review", |_| {});
    let said = said.0.lock().unwrap();
    assert_eq!(said.last().unwrap(), "The end of “Review” was not sent to Study.");
}

#[test]
fn a_recording_the_vault_ended_for_itself_counts_as_finished() {
    let call = Box::new(|name: &str, _: Value| -> CommandResult<Value> {
        assert_eq!(name, "finish_recording");
        Err(CommandError::new("invalid", "recording is transcribing and cannot be finished"))
    });
    RecordingSink::new(RecordingId::new(), call).finish().unwrap();
}

// ---- RecordingSink retry/backlog ---------------------------------------

#[test]
fn recording_sink_retries_then_succeeds() {
    let attempts = std::sync::Arc::new(std::sync::atomic::AtomicU32::new(0));
    let attempts_for_closure = attempts.clone();
    let call = Box::new(move |name: &str, _args: Value| -> CommandResult<Value> {
        assert_eq!(name, "append_recording_chunk");
        let n = attempts_for_closure.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        if n < 2 { Err(CommandError::new("transient", "not yet")) } else { Ok(Value::Null) }
    });
    let mut sink = RecordingSink::new(RecordingId::new(), call);
    sink.append(Track::Mic, 0, 0, vec![1, 2, 3]).unwrap();
    assert_eq!(attempts.load(std::sync::atomic::Ordering::SeqCst), 3);
    assert!(sink.pending.is_empty());
}

#[test]
fn recording_sink_buffers_when_the_sink_cannot_take_a_chunk() {
    let call = Box::new(|_: &str, _: Value| -> CommandResult<Value> {
        Err(CommandError::new("network", "unreachable"))
    });
    let mut sink = RecordingSink::new(RecordingId::new(), call);
    // One 30s chunk of silence at 16kHz: below the 10-minute cap on its
    // own, so this should buffer rather than error.
    let one_chunk = vec![0i16; CHUNK_SAMPLES];
    sink.append(Track::Mic, 0, 0, one_chunk).unwrap();
    assert_eq!(sink.pending.len(), 1);
}

#[test]
fn recording_sink_gives_up_past_ten_minutes_of_backlog() {
    let call = Box::new(|_: &str, _: Value| -> CommandResult<Value> {
        Err(CommandError::new("network", "unreachable"))
    });
    let mut sink = RecordingSink::new(RecordingId::new(), call);
    // Five-minute "chunks" -- unrealistic on their own, but all this
    // sink cares about is total duration, and a couple of large ones
    // reach the ten-minute cap in far fewer retry-storms than real 30s
    // chunks would need.
    let five_minutes = vec![0i16; SAMPLE_RATE as usize * 5 * 60];
    let mut last = Ok(());
    for seq in 0..3 {
        // 3 * 5min = 15min, past the 10-minute cap.
        last = sink.append(Track::Mic, seq, seq as u64 * 300_000, five_minutes.clone());
        if last.is_err() {
            break;
        }
    }
    assert!(last.is_err(), "should give up once the backlog passes ten minutes");
}

// ---- real hardware ------------------------------------------------------

/// Opens the real loopback device on this machine and asserts it hears a
/// tone `pw-play` is asked to play to the default sink. Not run by
/// default -- CI, and most dev boxes, have no speakers and no PipeWire
/// session to speak of -- but the one test in this module that exercises
/// the actual claim `docs/plans/meeting-notes.md` makes, rather than a
/// synthetic sine wave. See `examples/capture.rs`'s module doc for the
/// findings this was first verified against, including the one quirk it
/// ran into: a machine with no real output device (a "null"/"dummy"
/// fallback sink) can leave `pw-play`'s *default*-target resolution
/// pointed somewhere its monitor is not, which reads as loopback being
/// broken when it is really an artifact of that machine having no
/// speakers at all. A real desktop's actual default sink does not have
/// this problem.
///
/// Run with `JATAYU_TEST_AUDIO=1 cargo test -p jatayu-app --lib -- \
/// --ignored real_loopback_hears_a_played_tone`.
#[test]
#[ignore = "needs real audio hardware and a PipeWire session"]
fn real_loopback_hears_a_played_tone() {
    if std::env::var("JATAYU_TEST_AUDIO").as_deref() != Ok("1") {
        eprintln!("skipped: set JATAYU_TEST_AUDIO=1 to run this against real hardware");
        return;
    }

    let tone_path = std::env::temp_dir().join("jatayu-capture-test-tone.wav");
    {
        let spec = hound::WavSpec {
            channels: 1,
            sample_rate: 44_100,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        let mut writer = hound::WavWriter::create(&tone_path, spec).unwrap();
        // Two seconds, quiet on purpose -- see this crate's environment
        // rules on keeping test tones short and quiet.
        for s in sine(44_100, 2.0, 440.0, 0.15) {
            writer.write_sample(f32_to_i16(s)).unwrap();
        }
        writer.finalize().unwrap();
    }

    let host = cpal::default_host();
    let (tx, rx) = std::sync::mpsc::sync_channel(RAW_CHANNEL_CAPACITY);
    let (stream, _returns) =
        open_system(&host, tx).expect("the system track should open on a real desktop");

    let mut player = std::process::Command::new("pw-play")
        .arg(&tone_path)
        .spawn()
        .expect("pw-play should be on PATH");

    let mut resampler: Option<StreamResampler> = None;
    let mut heard = Vec::new();
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        match rx.recv_timeout(Duration::from_millis(200)) {
            Ok(Event::Audio { samples, source_rate, .. }) => {
                let resampler =
                    resampler.get_or_insert_with(|| track_resampler(source_rate).unwrap());
                resampler.push(&samples, &mut heard).unwrap();
            }
            Ok(Event::Error { message, .. }) => panic!("stream error: {message}"),
            _ => {}
        }
    }
    drop(stream);
    let _ = player.wait();
    let _ = std::fs::remove_file(&tone_path);

    assert!(!heard.is_empty(), "should have heard something at all");
    assert!(
        rms(&heard) > SYSTEM_SILENCE_RMS,
        "system track should not be silent while a tone plays, rms={}",
        rms(&heard)
    );
}
