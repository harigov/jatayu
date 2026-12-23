//! The task that holds the deck. See `super`.
//!
//! One task owns the [`Deck`] and is told everything in turn: the page's
//! orders, what the native player says, the microphone taken and given back.
//! What the deck says to do it does in order, each call to the phone after
//! the one before. Two things are done beside it, because they can be slow
//! and nothing may wait on them. A piece of the file the player asks for is
//! read at once, in a task of its own: a load can be waiting for those very
//! bytes. Progress is sent by a second task, one report after another, so a
//! computer that is slow to answer holds up only the reports.

use std::future::Future;
use std::sync::{Arc, Mutex, OnceLock, PoisonError, Weak};
use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use jatayu_core::BlobId;
use jatayu_core::id::FileId;
use jatayu_phone::{MAX_READ, PhoneExt, PlayerBytes, PlayerEvent, PlayerFailure, PlayerLoad};
use jatayu_service::Ctx;
use jatayu_service::error::{CommandError, CommandResult, codes};
use jatayu_service::service::Service;
use jiff::Timestamp;
use serde_json::json;
use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::{mpsc, oneshot};

use super::deck::{Act, Deck, Failure, FailureReason, Heard, PageOrder, Report, Snapshot, Track};
use crate::audio;
use crate::phone::background;
use crate::phone::native::{NATIVE_LIMIT, ask};
use crate::protocol::{self, FileRoute};
use crate::remote::Remote;
use crate::state::{AppState, SessionHandle};

/// The event that tells the page the state.
const EVENT: &str = "phone-player";
/// The event that tells the page what a report left written.
const PROGRESS_EVENT: &str = "phone-player-progress";
/// The origin the service sees the reports come from.
const ORIGIN: &str = "phone-player";

/// How often a piece of a file is tried: a connection has to come back after
/// the phone was asleep. All of it together is within the 30 seconds the
/// native players wait for a piece.
const READ_TRIES: u32 = 3;
/// The wait before the second try, doubled before each one after.
const READ_WAIT: Duration = Duration::from_millis(500);
/// The longest one try may take.
const READ_LIMIT: Duration = Duration::from_secs(9);

const REPORT_TRIES: u32 = 3;
const REPORT_WAIT: Duration = Duration::from_secs(2);
/// How long the page is kept waiting for reports to be written down.
const WRITTEN_LIMIT: Duration = Duration::from_secs(3);

/// The lock screen's picture is asked for at this width.
const ARTWORK_WIDTH: u32 = 512;
/// The largest picture taken as it is, when no smaller copy is made of it.
const ARTWORK_WHOLE: u64 = 4 * 1024 * 1024;

enum Message {
    Orders(Vec<PageOrder>, oneshot::Sender<Snapshot>),
    Snapshot(oneshot::Sender<Snapshot>),
    Heard(Heard),
    Hold(bool),
    /// The app is in front again.
    Front,
}

/// What the reporting task is handed, in order.
enum Queued {
    Report(Owner, Report),
    /// Say so once everything before this has been sent.
    Written(oneshot::Sender<()>),
}

static TASK: OnceLock<mpsc::UnboundedSender<Message>> = OnceLock::new();

/// How many [`Quiet`]s there are.
static QUIET: Mutex<usize> = Mutex::new(0);

fn tell_task(message: Message) {
    if let Some(task) = TASK.get() {
        // The task lives as long as the process does.
        let _ = task.send(message);
    }
}

/// What something with a microphone holds while it runs: the player is paused
/// and stays so until the last one is dropped.
pub struct Quiet(());

impl Quiet {
    pub fn take() -> Quiet {
        let mut count = QUIET.lock().unwrap_or_else(PoisonError::into_inner);
        *count += 1;
        // Told under the lock, so that a give and a take cannot cross.
        if *count == 1 {
            tell_task(Message::Hold(true));
        }
        Quiet(())
    }
}

impl Drop for Quiet {
    fn drop(&mut self) {
        let mut count = QUIET.lock().unwrap_or_else(PoisonError::into_inner);
        *count = count.saturating_sub(1);
        if *count == 0 {
            tell_task(Message::Hold(false));
        }
    }
}

/// Start the player's tasks and watch the native player, once, as the app
/// starts.
pub fn start(app: &AppHandle) {
    let (task, messages) = mpsc::unbounded_channel();
    if TASK.set(task).is_err() {
        return;
    }
    let (reports, queue) = mpsc::unbounded_channel();
    tauri::async_runtime::spawn(send_reports(app.clone(), queue));
    let player = Player {
        app: app.clone(),
        deck: Deck::default(),
        holds_session: false,
        owner: None,
        reports,
    };
    tauri::async_runtime::spawn(player.run(messages));
}

/// The app came to the front: the page was told nothing while it was behind.
pub fn came_to_front() {
    tell_task(Message::Front);
}

/// The page's orders, taken in order. Answers the state after them.
#[tauri::command]
pub async fn player_order(_app: AppHandle, orders: Vec<PageOrder>) -> CommandResult<Snapshot> {
    answer(|reply| Message::Orders(orders, reply)).await
}

/// The state now.
#[tauri::command]
pub async fn player_snapshot(_app: AppHandle) -> CommandResult<Snapshot> {
    answer(Message::Snapshot).await
}

async fn answer(
    message: impl FnOnce(oneshot::Sender<Snapshot>) -> Message,
) -> CommandResult<Snapshot> {
    let (reply, answered) = oneshot::channel();
    tell_task(message(reply));
    answered.await.map_err(|_| CommandError::new(codes::IO, "The phone's player is not running"))
}

fn now() -> i64 {
    Timestamp::now().as_millisecond()
}

fn session(app: &AppHandle) -> SessionHandle {
    app.state::<AppState>().session()
}

/// Which vault a track was loaded from. Held weakly: it keeps nothing alive,
/// and no later session can be given the same address.
#[derive(Clone)]
enum Owner {
    Local(Weak<Service>),
    Remote(Weak<Remote>),
}

impl Owner {
    fn of(session: &SessionHandle) -> Owner {
        match session {
            SessionHandle::Local(service) => Owner::Local(Arc::downgrade(service)),
            SessionHandle::Remote(remote) => Owner::Remote(Arc::downgrade(remote)),
        }
    }

    fn is(&self, session: &SessionHandle) -> bool {
        match (self, session) {
            (Owner::Local(mine), SessionHandle::Local(service)) => {
                std::ptr::eq(mine.as_ptr(), Arc::as_ptr(service))
            }
            (Owner::Remote(mine), SessionHandle::Remote(remote)) => {
                std::ptr::eq(mine.as_ptr(), Arc::as_ptr(remote))
            }
            _ => false,
        }
    }
}

struct Player {
    app: AppHandle,
    deck: Deck,
    /// What the audio session was last told.
    holds_session: bool,
    /// Whose the loaded track is, and what the deck moves on to after it.
    owner: Option<Owner>,
    reports: mpsc::UnboundedSender<Queued>,
}

impl Player {
    async fn run(mut self, mut messages: mpsc::UnboundedReceiver<Message>) {
        // Before the first order, so that nothing the player says is missed.
        let watcher = self.app.clone();
        let watching = ask(&self.app, Some(NATIVE_LIMIT), move |app| async move {
            app.phone().watch_player(move |event| said(&watcher, event)).await
        })
        .await;
        if let Err(e) = watching {
            tracing::warn!(error = %e, "player: the phone's player cannot be heard");
        }
        while let Some(message) = messages.recv().await {
            match message {
                Message::Orders(orders, reply) => {
                    // The page goes on to read what these wrote down.
                    let written = orders
                        .iter()
                        .any(|order| matches!(order, PageOrder::Finish | PageOrder::Flush));
                    for order in orders {
                        let owner = matches!(order, PageOrder::Load { .. })
                            .then(|| Owner::of(&session(&self.app)));
                        let acts = self.deck.order(order, now());
                        self.carry_out(acts).await;
                        // Only now: what a load reports first is of the
                        // track before it.
                        if owner.is_some() {
                            self.owner = owner;
                        }
                    }
                    let state = self.deck.snapshot();
                    if written {
                        self.answer_once_written(reply, state);
                    } else {
                        // A page that has gone does not need the answer.
                        let _ = reply.send(state);
                    }
                }
                Message::Snapshot(reply) => {
                    let _ = reply.send(self.deck.snapshot());
                }
                Message::Heard(heard) => {
                    let acts = self.deck.heard(heard, now());
                    self.carry_out(acts).await;
                }
                Message::Hold(held) => {
                    let acts = self.deck.hold(held, now());
                    self.carry_out(acts).await;
                }
                Message::Front => self.tell_page(),
            }
        }
    }

    /// Answer once every report so far has been sent, or has taken too long.
    /// Beside the task, which goes on with the next order meanwhile.
    fn answer_once_written(&self, reply: oneshot::Sender<Snapshot>, state: Snapshot) {
        let (sent, all_sent) = oneshot::channel();
        // The reporting task lives as long as this one.
        let _ = self.reports.send(Queued::Written(sent));
        tauri::async_runtime::spawn(async move {
            let _ = tokio::time::timeout(WRITTEN_LIMIT, all_sent).await;
            let _ = reply.send(state);
        });
    }

    async fn carry_out(&mut self, acts: Vec<Act>) {
        // Ahead of the calls to the phone: the session has to be the
        // player's before it plays.
        let holds = self.deck.holds_session();
        if holds != self.holds_session {
            self.holds_session = holds;
            audio::platform::player_holds_session(holds);
        }
        for act in acts {
            match act {
                Act::Load { track, play, volume, skip_back_ms, skip_forward_ms, has_next } => {
                    let Track {
                        key,
                        file_id,
                        title,
                        source,
                        artwork,
                        start_ms,
                        duration_ms,
                        speed,
                        ..
                    } = track;
                    let load = PlayerLoad {
                        key: key.clone(),
                        file: file_id.to_string(),
                        title,
                        source,
                        duration_ms,
                        start_ms,
                        play,
                        speed,
                        volume,
                        skip_back_ms,
                        skip_forward_ms,
                        has_next,
                    };
                    let loaded = self
                        .native(move |app| async move { app.phone().player_load(&load).await })
                        .await;
                    if !loaded {
                        refused(key.clone());
                    }
                    if let Some(address) = artwork {
                        tauri::async_runtime::spawn(show_picture(self.app.clone(), key, address));
                    }
                }
                Act::Play => {
                    let played =
                        self.native(|app| async move { app.phone().player_play().await }).await;
                    if let Some(track) = self.deck.snapshot().track.filter(|_| !played) {
                        refused(track.key);
                    }
                }
                Act::Pause => {
                    self.native(|app| async move { app.phone().player_pause().await }).await;
                }
                Act::Seek(ms) => {
                    self.native(move |app| async move { app.phone().player_seek(ms).await }).await;
                }
                Act::Speed(speed) => {
                    self.native(move |app| async move { app.phone().player_speed(speed).await })
                        .await;
                }
                Act::Volume(volume) => {
                    self.native(move |app| async move { app.phone().player_volume(volume).await })
                        .await;
                }
                Act::HasNext(has_next) => {
                    self.native(
                        move |app| async move { app.phone().player_has_next(has_next).await },
                    )
                    .await;
                }
                Act::SkipLengths { back_ms, forward_ms } => {
                    self.native(move |app| async move {
                        app.phone().player_skip_lengths(back_ms, forward_ms).await
                    })
                    .await;
                }
                Act::Hold(held) => {
                    self.native(move |app| async move { app.phone().player_hold(held).await })
                        .await;
                }
                Act::Unload => {
                    let keep = audio::platform::session_in_use();
                    self.native(move |app| async move { app.phone().player_unload(keep).await })
                        .await;
                }
                Act::Report(report) => {
                    if let Some(owner) = &self.owner {
                        // The reporting task lives as long as this one.
                        let _ = self.reports.send(Queued::Report(owner.clone(), report));
                    }
                }
                Act::Tell => self.tell_page(),
            }
        }
    }

    /// Ask the phone's player for something. Answers whether it did it.
    async fn native<F, Fut>(&self, call: F) -> bool
    where
        F: FnOnce(AppHandle) -> Fut,
        Fut: Future<Output = jatayu_phone::Result<()>> + Send + 'static,
    {
        let done = ask(&self.app, Some(NATIVE_LIMIT), call).await;
        if let Err(e) = &done {
            tracing::warn!(error = %e, "player: the phone did not do as it was told");
        }
        done.is_ok()
    }

    /// Only while the app is in front: events for a sleeping page pile up.
    fn tell_page(&self) {
        if background::in_front()
            && let Err(e) = self.app.emit(EVENT, self.deck.snapshot())
        {
            tracing::debug!(error = %e, "player: the page was not told");
        }
    }
}

/// The phone would not load or play `key`, and so will say nothing of it.
fn refused(key: String) {
    let message = "The phone\u{2019}s player did not start.".to_string();
    let failure = Failure { reason: FailureReason::Other, message };
    tell_task(Message::Heard(Heard::Failed { key, failure }));
}

/// Something the native player said.
fn said(app: &AppHandle, event: PlayerEvent) {
    let heard = match event {
        // Not through the deck's task, which may be waiting on a load that is
        // waiting on these.
        PlayerEvent::Read { request, file, start, len } => {
            tauri::async_runtime::spawn(answer_read(app.clone(), request, file, start, len));
            return;
        }
        PlayerEvent::State { key, position_ms, duration_ms, playing, buffering } => {
            Heard::State { key, position_ms, duration_ms, playing, buffering }
        }
        PlayerEvent::Seeked { key, from_ms, to_ms } => Heard::Seeked { key, from_ms, to_ms },
        PlayerEvent::Ended { key } => Heard::Ended { key },
        PlayerEvent::Failed { key, reason, message } => {
            tracing::info!(?reason, %message, "player: the phone could not play");
            let reason = match reason {
                PlayerFailure::Read => FailureReason::Read,
                PlayerFailure::Unsupported => FailureReason::Unsupported,
            };
            Heard::Failed { key, failure: Failure { reason, message } }
        }
        PlayerEvent::Next { key } => Heard::Next { key },
    };
    tell_task(Message::Heard(heard));
}

/// Hand the player the piece of a file it asked for, or why there is none.
async fn answer_read(app: AppHandle, request: u64, file: String, start: u64, len: u64) {
    let bytes = read_piece(&app, request, &file, start, len.clamp(1, MAX_READ))
        .await
        .unwrap_or_else(|error| PlayerBytes {
            request,
            total: 0,
            mime: String::new(),
            data: String::new(),
            error: Some(error),
        });
    let answered =
        ask(
            &app,
            Some(NATIVE_LIMIT),
            move |app| async move { app.phone().player_bytes(&bytes).await },
        )
        .await;
    if let Err(e) = answered {
        tracing::warn!(error = %e, "player: the phone did not take a piece of the file");
    }
}

async fn read_piece(
    app: &AppHandle,
    request: u64,
    file: &str,
    start: u64,
    len: u64,
) -> Result<PlayerBytes, String> {
    let id = FileId::parse(file).map_err(|e| e.to_string())?;
    let range = format!("bytes={start}-{}", start.saturating_add(len - 1));
    let mut tries = 0;
    let part = loop {
        tries += 1;
        let route = FileRoute { id, version: None };
        let read = protocol::read_file(Some(session(app)), route, Some(range.clone()));
        let (again, why) = match tokio::time::timeout(READ_LIMIT, read).await {
            Ok(Ok(part)) => break part,
            Ok(Err(refused)) => (
                !refused.status().is_client_error(),
                String::from_utf8_lossy(refused.body()).into_owned(),
            ),
            Err(_) => (true, "the file took too long to read".to_string()),
        };
        if !again || tries == READ_TRIES {
            tracing::warn!(%why, "player: a piece of the file could not be read");
            return Err(why);
        }
        tokio::time::sleep(READ_WAIT * (1 << (tries - 1))).await;
    };
    // A small file may come whole, and a range past the end comes from the
    // top: only what was asked for is handed on.
    let asked = start
        .checked_sub(part.plan.start)
        .filter(|_| start < part.plan.total)
        .and_then(|skip| usize::try_from(skip).ok())
        .and_then(|skip| part.bytes.get(skip..))
        .unwrap_or_default();
    let asked = &asked[..asked.len().min(usize::try_from(len).unwrap_or(usize::MAX))];
    Ok(PlayerBytes {
        request,
        total: part.plan.total,
        data: STANDARD.encode(asked),
        mime: part.mime,
        error: None,
    })
}

/// Put the track's picture beside its title on the lock screen. No picture is
/// no error.
async fn show_picture(app: AppHandle, key: String, address: String) {
    let Some(picture) = picture(&app, &address).await else { return };
    let data = STANDARD.encode(picture);
    let shown = ask(&app, Some(NATIVE_LIMIT), move |app| async move {
        app.phone().player_artwork(&key, &data).await
    })
    .await;
    if let Err(e) = shown {
        tracing::debug!(error = %e, "player: the picture was not taken");
    }
}

/// The picture at the page's address for it, small when a smaller copy can be
/// made.
async fn picture(app: &AppHandle, address: &str) -> Option<Vec<u8>> {
    let id = address.split('?').next()?.rsplit('/').next()?;
    match session(app) {
        SessionHandle::Remote(remote) => {
            if let Some(small) = remote.client.blob_scaled(id, ARTWORK_WIDTH).await.ok()? {
                return Some(small);
            }
            let len = remote.client.blob_len(id).await.ok()?;
            if len > ARTWORK_WHOLE {
                return None;
            }
            remote.client.blob_range(id, 0, len).await.ok()
        }
        SessionHandle::Local(service) => {
            let id = BlobId::parse(id).ok()?;
            let vault = service.get().filter(|vault| vault.is_unlocked())?;
            if let Some(small) = service.scaled_blob(&vault, id, ARTWORK_WIDTH).await {
                return Some(small.to_vec());
            }
            let whole = tauri::async_runtime::spawn_blocking(move || {
                let len = service.blob_len(id).ok()?;
                if len > ARTWORK_WHOLE {
                    return None;
                }
                service.blob_range(id, 0, len).ok()
            });
            whole.await.ok()?
        }
    }
}

/// Send the reports, each after the one before it.
async fn send_reports(app: AppHandle, mut queue: mpsc::UnboundedReceiver<Queued>) {
    while let Some(queued) = queue.recv().await {
        let (owner, report) = match queued {
            Queued::Report(owner, report) => (owner, report),
            Queued::Written(sent) => {
                let _ = sent.send(());
                continue;
            }
        };
        for attempt in 1..=REPORT_TRIES {
            let now = session(&app);
            // Another vault is open: this is not its to be told.
            if !owner.is(&now) {
                break;
            }
            let sent = now
                .as_session()
                .call(Ctx::window(ORIGIN), "record_progress", json!({ "progress": &report }))
                .await;
            match sent {
                Ok(record) => {
                    if background::in_front()
                        && let Err(e) = app.emit(PROGRESS_EVENT, record)
                    {
                        tracing::debug!(error = %e, "player: the page was not told of progress");
                    }
                    break;
                }
                Err(e) => {
                    tracing::debug!(error = %e.message, attempt, "player: progress was not taken");
                    if attempt < REPORT_TRIES {
                        tokio::time::sleep(REPORT_WAIT * attempt).await;
                    }
                }
            }
        }
    }
}
