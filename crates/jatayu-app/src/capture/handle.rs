//! The handle on a recording, its slot, and starting one.

use super::*;

// ---- the capture thread ---------------------------------------------------

/// What a recording needs to know before capture starts: the record
/// `begin_recording` already created, so `append`/`finish` name the right
/// id and auto-stop can watch the right event.
pub struct RecordingHandle {
    pub id: RecordingId,
    pub title: String,
    pub automatic: bool,
    pub template_id: Option<TemplateId>,
    pub event_end: Option<Timestamp>,
}

/// A running (or just-stopped) capture, held by the shell for as long as a
/// recording is in progress. `stop` joins the capture thread, so the sink's
/// `finish`/`discard` has run and every chunk it could send has been sent
/// by the time it returns.
pub struct CaptureHandle {
    control: SyncSender<Event>,
    pub(super) status: Arc<Mutex<Option<CaptureStatus>>>,
    pub(super) join: Option<std::thread::JoinHandle<()>>,
    pub recording_id: RecordingId,
}

impl CaptureHandle {
    pub fn status(&self) -> Option<CaptureStatus> {
        self.status.lock().unwrap().clone()
    }

    /// Whether the capture thread behind this handle has already exited on
    /// its own -- auto-stop past the event's end, a microphone that died
    /// and could not be reopened, a sink error -- without anyone calling
    /// [`stop`](Self::stop). `join` is only ever consumed by `stop` (or
    /// `Drop`'s own send-and-join backstop), so a handle whose thread has
    /// finished while `join` is still `Some` is one nobody has told yet: a
    /// slot still holding it is not "recording" any more, just stale. See
    /// `meeting.rs`'s `begin_headless`, which checks this before refusing a
    /// start as "already in progress".
    pub fn ended_on_its_own(&self) -> bool {
        self.join.as_ref().is_some_and(|j| j.is_finished())
    }

    /// Join a capture thread that has already ended on its own -- see
    /// [`ended_on_its_own`](Self::ended_on_its_own) -- without sending it a
    /// stop signal it no longer needs. Unlike [`stop`](Self::stop) this
    /// never blocks in practice, since the thread is already gone by the
    /// time anything calls this; it exists only so the `JoinHandle` is
    /// reaped rather than simply dropped.
    pub fn reclaim(mut self) {
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }

    /// Stop capture and join its thread, running the sink's `finish` (or
    /// `discard`) to completion first. Blocking -- call this off the async
    /// runtime, the way `jatayu_service::service::blocking` does for
    /// every other disk- or network-bound command.
    pub fn stop(mut self, discard: bool) {
        let _ = self.control.send(Event::Control(ControlMsg::Stop { discard }));
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

#[cfg(test)]
impl CaptureHandle {
    /// A handle wrapped around a thread that is not doing any real capture
    /// -- for `meeting.rs`'s own tests, to put a slot in the state a
    /// capture thread ending on its own (auto-stop, a dead microphone, a
    /// sink error) leaves it in, without opening a real audio device. The
    /// channel is real but talks to nobody: whatever is sent down it is
    /// simply dropped.
    pub fn test_from_thread(recording_id: RecordingId, join: std::thread::JoinHandle<()>) -> Self {
        let (control, _rx) = std::sync::mpsc::sync_channel(1);
        Self { control, status: Arc::new(Mutex::new(None)), join: Some(join), recording_id }
    }
}

impl Drop for CaptureHandle {
    /// A backstop for a `CaptureHandle` dropped without an explicit
    /// [`CaptureHandle::stop`] -- today, only reachable if a bug lets two
    /// starts race past `meeting.rs`'s "already recording" check and the
    /// second's `begin` overwrites the slot holding the first (the reason
    /// that check now reserves its slot *before* the await that begins a
    /// recording, rather than after -- see `meeting.rs`'s `begin_headless`).
    /// This exists behind that fix, not instead of it: belt and braces, so
    /// a capture thread is never simply orphaned, still holding the
    /// microphone and recording to a row nothing will ever call `finish` on,
    /// no matter how a `CaptureHandle` comes to be dropped.
    ///
    /// Sends the same stop signal `stop()` does, but does not block this
    /// thread to join it -- whoever is dropping this handle (an `Option`
    /// being overwritten, mid some other lock) is not expecting to wait for
    /// a capture thread it never asked to stop, and blocking a lock holder
    /// on an audio-thread join is its own way to wedge the app. The join
    /// handle is instead joined on a short-lived helper thread, purely so
    /// the OS thread does not leak; nothing waits on that helper either.
    /// Safe to run even after an ordinary `stop()` already did this same
    /// send-and-join: the channel's receiver is long gone by then, so the
    /// second send is a harmless, immediate `Err`, and `join` is already
    /// `None`.
    fn drop(&mut self) {
        let _ = self.control.send(Event::Control(ControlMsg::Stop { discard: false }));
        if let Some(join) = self.join.take() {
            let _ = std::thread::Builder::new().name("meeting-capture-drop-join".into()).spawn(
                move || {
                    let _ = join.join();
                },
            );
        }
    }
}

/// What the shell holds for the life of a recording -- `AppState::capture`
/// in `jatayu-app`'s own state, or the equivalent in a window-free
/// harness (`meeting_e2e.rs`'s `Harness`). Not just `Option<CaptureHandle>`
/// any more: `Starting` is a placeholder reserved *before* the network
/// round trip `begin_recording` makes, so two starts racing each other
/// cannot both observe an empty slot, both proceed, and have the second
/// overwrite the first's `CaptureHandle` out from under it -- see
/// `meeting.rs`'s `begin_headless`, the only place this is constructed or
/// cleared.
pub enum CaptureSlot {
    /// Reserved: a `begin_recording` call (or the `capture::start` that
    /// follows it) is in flight, but no `CaptureHandle` exists yet. Nothing
    /// to stop and no status to report while a slot is in this state.
    Starting,
    /// Capture is under way (or just stopped, mid-`stop()`, on its way out
    /// of the slot).
    Recording(CaptureHandle),
}

impl CaptureSlot {
    /// The handle, if capture has actually started -- `None` for
    /// `Starting` as well as for an empty slot, so `meeting_status` and the
    /// "already recording" checks can treat "reserved" and "running" alike
    /// without matching on the variant themselves.
    pub fn handle(&self) -> Option<&CaptureHandle> {
        match self {
            CaptureSlot::Recording(handle) => Some(handle),
            CaptureSlot::Starting => None,
        }
    }
}

/// Start capturing. Checks that a microphone exists before doing anything
/// else -- the one failure worth reporting synchronously, since a machine
/// with literally no input device cannot record a call no matter what the
/// system track does. Everything past that (a permission refusal, a device
/// that vanishes moments after open) is reported through `status` and a
/// notification on `events`, because it can only be discovered on the
/// capture thread once streams are actually opened there.
///
/// `app` is `None` for a window-free caller -- an E2E harness driving this
/// module the same way `jatayu-app`'s `meeting::begin` does, but with no
/// Tauri window to emit `STATUS_EVENT`/`STILL_ON_EVENT` to. `status` (and
/// `events`, already `Option`) are how such a caller still observes what is
/// happening.
///
/// `auto_stop_quiet`: `None` turns auto-stop off, as `auto_stop_enabled:
/// false` did before; `Some(quiet)` turns it on with `quiet` as how long
/// both tracks must stay silent past the event's end before acting --
/// [`AUTO_STOP_QUIET`] in production. Threaded through explicitly, rather
/// than read from that constant deep inside [`run`], so a test can shorten
/// it without touching the constant every real caller gets.
pub fn start(
    recording: RecordingHandle,
    sink: Box<dyn ChunkSink>,
    events: Option<Arc<dyn EventSink>>,
    app: Option<AppHandle>,
    auto_stop_quiet: Option<Duration>,
) -> Result<CaptureHandle, CaptureError> {
    let host = cpal::default_host();
    if host.default_input_device().is_none() {
        return Err(CaptureError("no microphone found".into()));
    }

    let (tx, rx) = std::sync::mpsc::sync_channel::<Event>(RAW_CHANNEL_CAPACITY);
    let status = Arc::new(Mutex::new(None));
    let recording_id = recording.id;
    let control = tx.clone();

    let status_for_thread = status.clone();
    let join = std::thread::Builder::new()
        .name("meeting-capture".into())
        .spawn(move || {
            run(recording, sink, tx, rx, status_for_thread, events, app, auto_stop_quiet)
        })
        .map_err(|e| CaptureError(format!("could not start the capture thread: {e}")))?;

    Ok(CaptureHandle { control, status, join: Some(join), recording_id })
}
