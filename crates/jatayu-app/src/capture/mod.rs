//! Native audio capture for meeting notes: two cpal streams, resampled and
//! framed into the chunks `jatayu_service::meeting::spool` expects.
//!
//! See `docs/plans/meeting-notes.md`'s "Decisions already made" and "The
//! shape of it". This module is the app's half of that picture: it owns the
//! microphone and the loopback device, and hands 16 kHz mono PCM to a
//! [`ChunkSink`] -- which, in the shipped app, is [`RecordingSink`], sending
//! it to the service through the same command path the webview uses (see
//! `crate::remote::Session::call`), so in-process and remote-client mode run
//! identical code. `crates/jatayu-app/examples/capture.rs` is the spike
//! that first proved the approach on this machine; its module doc has the
//! findings.
//!
//! # The loopback trick
//!
//! `cpal` 0.18 opens both tracks with the same call: `build_input_stream` on
//! the default *input* device for the microphone, and on the default
//! *output* device for everything else. On Windows this transparently
//! enables WASAPI's loopback mode; on macOS 14.6+ it opens a Core Audio
//! process tap; on Linux, with the `pipewire` feature enabled (Linux only --
//! see `Cargo.toml`), the PipeWire host exposes a sink node as a duplex
//! device, and opening an *input* stream on it sets `STREAM_CAPTURE_SINK`,
//! handing back that sink's monitor (`cpal`'s `host/pipewire/device.rs`, the
//! comment above its `Role::Sink => DeviceDirection::Duplex` match arm).
//! `open_system_stream` below is the one place this crate relies on it.
//!
//! # Threads
//!
//! `cpal`'s data callback runs on the platform's own realtime audio thread
//! and must not block or allocate heavily, so it only downmixes to mono and
//! pushes the result through a bounded channel (dropping the block if the
//! channel is full, rather than ever blocking the audio thread). Everything
//! else -- resampling, chunking, level meters, and the calls a [`ChunkSink`]
//! makes -- happens on one dedicated `std::thread` ("the capture thread"),
//! spawned by [`start`] and joined by [`CaptureHandle::stop`].
//!
//! `cpal::Stream` is not guaranteed `Send` as of 0.18 (that bound arrives in
//! an unreleased version), and some backends are thread-affine regardless
//! (WASAPI's COM apartment, in particular), so every `Stream` this module
//! opens is created, played and dropped on the capture thread and never
//! moves off it. The bounded channel and the shared status the rest of the
//! app reads carry only plain data, which has no such restriction.
//!
//! The input stream itself, the downmix, the resampler and the microphone's
//! cleaning are `crate::audio`'s, which the assistant's voice mode uses too.
//! What stays here is what only a
//! recording does: a second track, reopening a stream that died, level meters
//! and framing into chunks.

use std::collections::VecDeque;
use std::sync::mpsc::{Receiver, SyncSender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use base64::Engine;
use cpal::SupportedStreamConfig;
use cpal::traits::{DeviceTrait, HostTrait};
use jatayu_core::id::{RecordingId, TemplateId};
use jatayu_core::meeting::parts::MicHeard;
use jatayu_core::meeting::{CHUNK_SECONDS, SAMPLE_RATE, Track};
use jatayu_service::error::{CommandResult, codes};
use jatayu_service::events::EventSink;
use jiff::Timestamp;
use serde::Serialize;
use serde_json::{Value, json};
use tauri::{AppHandle, Emitter, Manager};

// What each system says when its sound cannot be recorded, picked once. Each
// file supplies `system_unavailable_reason`: words a person can read, without
// a device model number in them, for why the system track did not open, since
// the reason (and the fix, if there is one) differs by desktop.
#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
use linux as platform;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
use macos as platform;
#[cfg(not(any(target_os = "linux", target_os = "macos")))]
mod other;
#[cfg(not(any(target_os = "linux", target_os = "macos")))]
use other as platform;

mod autostop;
mod devices;
mod frame;
mod handle;
mod mic_log;
mod outbox;
mod run;
mod sink;

pub use autostop::*;
pub use devices::*;
pub use frame::*;
pub use handle::*;
use mic_log::*;
pub(crate) use outbox::say_unsent;
use run::*;
pub use sink::*;

use platform::system_unavailable_reason;

use crate::audio::echo::{Canceller, Cleaning, FRAME};
use crate::audio::input::{self, f32_to_i16};
use crate::audio::resample::StreamResampler;

/// Below this RMS (of a full-scale signal, 0..1) the microphone counts as
/// silent, for the auto-stop decision. High enough that typing or a chair in
/// a room everybody has left does not count as somebody talking.
const MIC_SILENCE_RMS: f32 = 0.02;

/// The same for the system track, which has no room in it: with nothing
/// playing it is digital silence, so anything over about -46 dB is the call.
/// Under the quietest real sentence (about -43 dB; see `LOUD_FACTOR` in
/// `jatayu_core::meeting::hallucination`), so a call played at a low volume
/// is not taken for one that is over.
const SYSTEM_SILENCE_RMS: f32 = 0.005;

/// How much recent audio a level meter averages over.
const LEVEL_WINDOW_MS: u64 = 300;

/// How often `meeting-status` is re-emitted while recording.
pub const STATUS_INTERVAL: Duration = Duration::from_millis(250);

/// How long both tracks must stay quiet, after the event ends, before
/// auto-stop acts. See [`auto_stop_decision`].
pub const AUTO_STOP_QUIET: Duration = Duration::from_secs(120);

/// How long past the event's end, still recording, before the UI is asked
/// whether to keep going (`meeting-still-on`), and how long until it is
/// asked again. Also how long both tracks must stay quiet while another
/// application still has the microphone -- a call can be on and quiet, but one
/// with no sound at all for this long is a program that never let go -- and
/// how long the microphone must where there is no system track to go by.
pub const AUTO_STOP_ASK_AFTER: Duration = Duration::from_secs(30 * 60);

/// How often [`run`] tries to reopen the system track once it has failed --
/// on the first open, or after a `cpal::Error` mid-call. A device that was
/// not there yet (a Bluetooth headset still pairing, PipeWire still
/// starting up) or dropped out and comes back should not need the person to
/// restart the recording to pick it up again; see [`CaptureStatus::system_unavailable`],
/// which this clears on the retry that succeeds.
const SYSTEM_RETRY_INTERVAL: Duration = Duration::from_secs(30);

/// How often [`run`] tries to reopen the microphone after its stream died
/// and one reopen failed -- a headset that dropped out and is reconnecting,
/// a USB device being replugged. Much faster than [`SYSTEM_RETRY_INTERVAL`]:
/// every second without a microphone is a second of the person's own voice
/// missing from the call.
const MIC_REOPEN_INTERVAL: Duration = Duration::from_secs(2);

/// How long [`run`] keeps trying to bring the microphone back, recording the
/// system track meanwhile, before it gives up and finishes the recording with
/// what it has. A headset that died mid-call must not throw away the call so
/// far, and one that does not come back in a minute is not coming back.
pub const MIC_REOPEN_PATIENCE: Duration = Duration::from_secs(60);

/// What to do about a microphone that is not open, this tick.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MicReopen {
    /// Not yet time for another try.
    Wait,
    /// Try to open it now.
    Try,
    /// It has been gone for [`MIC_REOPEN_PATIENCE`]: finish with what there is.
    GiveUp,
}

/// [`MicReopen`] for a microphone that has been gone for `lost_for`, the last
/// try for it being `since_try` ago. Pure, so the timing is testable without
/// a sound card.
fn mic_reopen(lost_for: Duration, since_try: Duration) -> MicReopen {
    if lost_for >= MIC_REOPEN_PATIENCE {
        MicReopen::GiveUp
    } else if since_try >= MIC_REOPEN_INTERVAL {
        MicReopen::Try
    } else {
        MicReopen::Wait
    }
}

/// Blocks in flight between a `cpal` callback and the capture thread. Small
/// on purpose: a full channel means the worker is behind, and dropping the
/// odd block is a click, not a gap you'd notice in a transcript. `try_send`
/// never blocks the realtime callback either way.
const RAW_CHANNEL_CAPACITY: usize = 64;

/// At most this much unsent audio, per track, is kept in memory while a
/// [`ChunkSink`] cannot take a chunk -- the case that matters is a
/// remote-client session whose connection has gone quiet. Recording keeps
/// running past this; the sink gives up and reports it, which the capture
/// thread turns into a stop. See [`RecordingSink`].
const MAX_PENDING: Duration = Duration::from_secs(10 * 60);

const CHUNK_SAMPLES: usize = (CHUNK_SECONDS * SAMPLE_RATE) as usize;

/// A `meeting-status` payload, matching `ui/src/lib/types.ts`'s
/// `CaptureStatus`, field for field.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CaptureStatus {
    pub recording_id: RecordingId,
    pub title: String,
    pub automatic: bool,
    pub elapsed_ms: u64,
    /// 0..1, recent RMS.
    pub mic_level: f32,
    pub system_level: f32,
    /// The call track has been flat this long while the mic was live.
    pub system_silent_ms: u64,
    /// System audio could not be opened on this machine; mic only. Retried
    /// every [`SYSTEM_RETRY_INTERVAL`] in the background -- see [`run`] --
    /// so this clears itself, without a restart, the moment a retry
    /// succeeds.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub system_unavailable: Option<String>,
    /// When auto-stop will act, if armed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub auto_stop_at: Option<Timestamp>,
}

/// The Tauri event carrying [`CaptureStatus`] (or `null`, on stop).
pub const STATUS_EVENT: &str = "meeting-status";

/// Asks the interface whether to keep recording past
/// [`AUTO_STOP_ASK_AFTER`].
pub const STILL_ON_EVENT: &str = "meeting-still-on";

/// Under this much sound, a stream does not make a recording's microphone
/// [`MicHeard::Mixed`]: a device that flickered by as a headset connected.
const MIC_COUNTS_AFTER: Duration = Duration::from_secs(2);

/// How often the microphone's name is asked for again where nothing says the
/// default device moved: see [`looks_again`].
const MIC_LOOK_AGAIN: Duration = Duration::from_secs(20);

/// How long the end of a recording waits for the microphone's name.
const MIC_NAME_WAIT: Duration = Duration::from_secs(2);

/// A plain, displayable error from the capture engine, which is the audio
/// module's: the devices and the resampler it shares with the voice mode
/// report it too.
pub use crate::audio::AudioError as CaptureError;

#[cfg(test)]
mod tests;
