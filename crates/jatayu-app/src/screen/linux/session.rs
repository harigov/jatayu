//! The portal sessions that let this process see the screen and use the
//! mouse and keyboard, and what is done through them.
//!
//! There are two kinds, each with a restore token of its own so that the
//! desktop asks once and not again:
//!
//! - looking only: a ScreenCast session on the monitors. This is all that
//!   "what is on my screen?" needs, and it does not show the desktop's
//!   "being controlled" mark.
//! - controlling: a RemoteDesktop session for keyboard and pointer with the
//!   monitors selected on the same session, which is how the portal expects
//!   a pointer to be placed on a stream. A picture taken while it is open is
//!   taken through it, so that a person is never asked twice in one turn.
//!
//! A person can end either from the desktop's own stop-sharing button, and no
//! call announces it. So every failed call is taken to mean the session is
//! gone: it is dropped, input says so in a sentence, and a picture opens a
//! session again, once.
//!
//! Tokens are kept in a small file of this feature's own, private to the
//! owner like the other per-computer settings, because a RemoteDesktop token
//! is a standing grant to press keys in any window.

use std::time::{Duration, Instant};

use ashpd::desktop::remote_desktop::{
    Axis, DeviceType, KeyState, RemoteDesktop, SelectDevicesOptions,
};
use ashpd::desktop::screencast::{
    CursorMode, IsScreencastSession, Screencast, SelectSourcesOptions, SourceType, Stream,
};
use ashpd::desktop::{PersistMode, Session, SessionPortal};
use ashpd::enumflags2::BitFlags;
use jatayu_service::desk::screen::MouseButton;
use serde::{Deserialize, Serialize};

use super::capture;
use crate::desk::off_thread;
use crate::screen::{Place, Shot};

/// The file the two restore tokens are kept in, in the config directory.
const TOKENS_FILE: &str = "screen-portal.json";

/// A session that took this long to start waited on the person: the
/// desktop's dialog was up. Same reasoning as the writing help's.
const ASKED_AFTER: Duration = Duration::from_millis(400);

/// How much longer to wait after being asked before pressing anything: the
/// dialog has to close and the keyboard find its way back.
const ASKED_SETTLE: Duration = Duration::from_millis(600);

/// The mouse pointer is left out of the picture, as on other systems. It rests
/// on what was clicked last, over the letters of whatever is there now, and a
/// name is then read without them.
const POINTER: CursorMode = CursorMode::Hidden;

const NO_LOOK: &str = "Seeing the screen wasn’t allowed.";
const NO_HAND: &str = "Using the mouse and keyboard wasn’t allowed.";
const NO_DEVICES: &str = "The desktop shared the screen but not the mouse and keyboard. Ask them to \
                          turn on \u{201c}Allow Remote Interaction\u{201d} in its dialog the next time \
                          it asks, then try again.";
const LOOK_BROKEN: &str = "The desktop wouldn’t share the screen.";
const HAND_BROKEN: &str = "The desktop wouldn’t share the mouse and keyboard.";
const STOPPED: &str = "The desktop stopped sharing the mouse and keyboard, so nothing was pressed. \
                       Ask again, and the person will be asked to allow it.";
const NOT_ON_A_SCREEN: &str = "That place isn’t on any screen.";
const NOT_A_KEY: &str = "That isn’t a key Jatayu can press.";

/// What each kind of session was last given to start again without asking.
#[derive(Debug, Default, Serialize, Deserialize)]
struct Tokens {
    #[serde(default)]
    look: Option<String>,
    #[serde(default)]
    control: Option<String>,
}

/// Why a session did not start.
enum Failure {
    /// The person said no.
    Cancelled,
    /// The person shared the screen, and left the switch for the rest off.
    NoDevices,
    /// Anything else, for the log.
    Other(String),
}

impl From<ashpd::Error> for Failure {
    fn from(e: ashpd::Error) -> Self {
        match e {
            ashpd::Error::Response(ashpd::desktop::ResponseError::Cancelled) => Self::Cancelled,
            other => Self::Other(other.to_string()),
        }
    }
}

/// A session, closed however it is let go of: one that is only dropped stays
/// open at the portal, with its mark in the top bar and whatever key was down
/// still down.
struct Open<S: SessionPortal + Send + Sync + 'static>(Option<Session<S>>);

impl<S: SessionPortal + Send + Sync + 'static> Open<S> {
    async fn close(mut self) {
        if let Some(session) = self.0.take() {
            let _ = session.close().await;
        }
    }
}

impl<S: SessionPortal + Send + Sync + 'static> std::ops::Deref for Open<S> {
    type Target = Session<S>;
    fn deref(&self) -> &Session<S> {
        // Taken only by `close` and `drop`, which have it whole.
        self.0.as_ref().expect("an open session")
    }
}

impl<S: SessionPortal + Send + Sync + 'static> Drop for Open<S> {
    fn drop(&mut self) {
        if let Some(session) = self.0.take() {
            tauri::async_runtime::spawn(async move {
                let _ = session.close().await;
            });
        }
    }
}

/// One shared monitor.
struct Monitor {
    node: u32,
    /// Top left, in the desktop's logical units; a stream that says nothing
    /// is taken to be at the origin.
    at: (i32, i32),
    /// Logical size, when the desktop says.
    size: Option<(i32, i32)>,
}

impl Monitor {
    fn of(stream: &Stream) -> Self {
        Self {
            node: stream.pipe_wire_node_id(),
            at: stream.position().unwrap_or((0, 0)),
            size: stream.size().filter(|(w, h)| *w > 0 && *h > 0),
        }
    }

    /// Where on this monitor the desktop place `(x, y)` is, when it is on it.
    fn locate(&self, x: f64, y: f64) -> Option<(f64, f64)> {
        let (left, top) = (f64::from(self.at.0), f64::from(self.at.1));
        let (dx, dy) = (x - left, y - top);
        let inside = dx >= 0.0
            && dy >= 0.0
            && self.size.is_none_or(|(w, h)| dx < f64::from(w) && dy < f64::from(h));
        inside.then_some((dx, dy))
    }
}

fn monitors_of(streams: &[Stream]) -> Vec<Monitor> {
    streams.iter().map(Monitor::of).collect()
}

/// A session for looking only.
struct Look {
    portal: Screencast,
    session: Open<Screencast>,
    monitors: Vec<Monitor>,
}

/// A session for the mouse and keyboard, with the monitors beside them.
struct Held {
    remote: RemoteDesktop,
    cast: Screencast,
    session: Open<RemoteDesktop>,
    monitors: Vec<Monitor>,
}

/// The screen's eyes and hand: whichever sessions are open.
#[derive(Default)]
pub(in crate::screen) struct Hand {
    look: Option<Look>,
    control: Option<Held>,
}

impl Hand {
    pub(in crate::screen) fn new(_app: &tauri::AppHandle) -> Self {
        Self::default()
    }

    /// A picture of every monitor, through the controlling session when one
    /// is open and otherwise through a looking one, opened if need be and
    /// kept. A session that fails is dropped and opened again, once.
    pub(in crate::screen) async fn shots(&mut self) -> Result<Vec<Shot>, String> {
        if let Some(held) = &self.control {
            match grab(&held.cast, &held.session, &held.monitors).await {
                Ok(shots) => return Ok(shots),
                Err(e) => {
                    tracing::warn!(error = %e, "the controlling session could not be pictured");
                    self.close_control().await;
                }
            }
        }
        let mut last = LOOK_BROKEN.to_string();
        for _ in 0..2 {
            let look = match self.look.take() {
                Some(look) => look,
                None => open_look().await?,
            };
            match grab(&look.portal, &look.session, &look.monitors).await {
                Ok(shots) => {
                    self.look = Some(look);
                    return Ok(shots);
                }
                Err(e) => {
                    tracing::warn!(error = %e, "the looking session could not be pictured");
                    look.session.close().await;
                    last = e;
                }
            }
        }
        Err(last)
    }

    /// Be ready to press things. `true` when the person had to be asked, in
    /// which case their dialog has gone by the time this returns.
    pub(in crate::screen) async fn take(&mut self) -> Result<bool, String> {
        if self.control.is_some() {
            return Ok(false);
        }
        // One kind of session at a time: the desktop shows its mark for
        // each, and the controlling one sees as well.
        if let Some(look) = self.look.take() {
            look.session.close().await;
        }
        let (held, asked) = open_control().await?;
        self.control = Some(held);
        if asked {
            tokio::time::sleep(ASKED_SETTLE).await;
        }
        Ok(asked)
    }

    /// End whatever is open.
    pub(in crate::screen) async fn let_go(&mut self) {
        if let Some(look) = self.look.take() {
            look.session.close().await;
        }
        self.close_control().await;
    }

    async fn close_control(&mut self) {
        if let Some(held) = self.control.take() {
            held.session.close().await;
        }
    }

    /// Settle an input call's outcome: a failure means the session is gone.
    fn after(&mut self, result: Result<(), ashpd::Error>) -> Result<(), String> {
        result.map_err(|e| {
            tracing::warn!(error = %e, "an input was refused; the session is taken to be gone");
            self.control = None;
            STOPPED.to_string()
        })
    }

    /// Put the pointer at `(x, y)` of the desktop.
    pub(in crate::screen) async fn move_to(&mut self, x: f64, y: f64) -> Result<(), String> {
        let Some(held) = &self.control else { return Err(STOPPED.into()) };
        let (node, rx, ry) = held
            .monitors
            .iter()
            .find_map(|m| m.locate(x, y).map(|(rx, ry)| (m.node, rx, ry)))
            .ok_or(NOT_ON_A_SCREEN)?;
        let result = held
            .remote
            .notify_pointer_motion_absolute(&held.session, node, rx, ry, Default::default())
            .await;
        self.after(result)
    }

    pub(in crate::screen) async fn button(
        &mut self,
        button: MouseButton,
        down: bool,
    ) -> Result<(), String> {
        let Some(held) = &self.control else { return Err(STOPPED.into()) };
        let result = held
            .remote
            .notify_pointer_button(
                &held.session,
                evdev_button(button),
                state(down),
                Default::default(),
            )
            .await;
        self.after(result)
    }

    /// Turn the wheel: `down` and `right` in notches.
    pub(in crate::screen) async fn wheel(&mut self, down: i32, right: i32) -> Result<(), String> {
        let Some(held) = &self.control else { return Err(STOPPED.into()) };
        let result = async {
            for (axis, steps) in [(Axis::Vertical, down), (Axis::Horizontal, right)] {
                if steps != 0 {
                    held.remote
                        .notify_pointer_axis_discrete(
                            &held.session,
                            axis,
                            steps,
                            Default::default(),
                        )
                        .await?;
                }
            }
            Ok(())
        }
        .await;
        self.after(result)
    }

    /// Press or let go of the key `name` -- one of the service's key names,
    /// or a single character.
    pub(in crate::screen) async fn key(&mut self, name: &str, down: bool) -> Result<(), String> {
        let keysym = keysym_named(name).ok_or(NOT_A_KEY)?;
        let Some(held) = &self.control else { return Err(STOPPED.into()) };
        let result = held
            .remote
            .notify_keyboard_keysym(&held.session, keysym, state(down), Default::default())
            .await;
        self.after(result)
    }

    /// Type exactly `c`: pressed and let go.
    pub(in crate::screen) async fn character(&mut self, c: char) -> Result<(), String> {
        let keysym = keysym_of(c);
        let Some(held) = &self.control else { return Err(STOPPED.into()) };
        let result = async {
            for down in [true, false] {
                held.remote
                    .notify_keyboard_keysym(&held.session, keysym, state(down), Default::default())
                    .await?;
            }
            Ok(())
        }
        .await;
        self.after(result)
    }
}

fn state(down: bool) -> KeyState {
    if down { KeyState::Pressed } else { KeyState::Released }
}

/// `BTN_LEFT`, `BTN_RIGHT` and `BTN_MIDDLE` of `linux/input-event-codes.h`.
fn evdev_button(button: MouseButton) -> i32 {
    match button {
        MouseButton::Left => 0x110,
        MouseButton::Right => 0x111,
        MouseButton::Middle => 0x112,
    }
}

/// The X keysym that types `c`: Latin-1 characters are their own, the line
/// break and tab are their keys, and anything else is the Unicode keysym.
fn keysym_of(c: char) -> i32 {
    match c {
        '\n' | '\r' => 0xff0d,
        '\t' => 0xff09,
        c if (c as u32) < 0x100 => c as i32,
        c => i32::try_from(0x0100_0000 + c as u32).unwrap_or(0x20),
    }
}

/// The keysym of a key as the service names it. A single character is
/// pressed as its lowercase self: the chord's shift key makes the capital.
fn keysym_named(name: &str) -> Option<i32> {
    let mut chars = name.chars();
    if let (Some(only), None) = (chars.next(), chars.next()) {
        return (!only.is_control()).then(|| keysym_of(only.to_lowercase().next().unwrap_or(only)));
    }
    let named = match name {
        "ctrl" => 0xffe3,
        "shift" => 0xffe1,
        "alt" => 0xffe9,
        "cmd" => 0xffeb,
        "enter" => 0xff0d,
        "tab" => 0xff09,
        "escape" => 0xff1b,
        "space" => 0x20,
        "backspace" => 0xff08,
        "delete" => 0xffff,
        "up" => 0xff52,
        "down" => 0xff54,
        "left" => 0xff51,
        "right" => 0xff53,
        "home" => 0xff50,
        "end" => 0xff57,
        "pageup" => 0xff55,
        "pagedown" => 0xff56,
        "insert" => 0xff63,
        _ => {
            let n: i32 = name.strip_prefix('f')?.parse().ok()?;
            if !(1..=12).contains(&n) {
                return None;
            }
            0xffbe + n - 1
        }
    };
    Some(named)
}

// ---- Opening ---------------------------------------------------------------

fn load_tokens() -> Tokens {
    crate::machine_config::load(TOKENS_FILE)
}

/// Keep `token` as the one for next time, when there is one and it is new.
fn keep_token(token: Option<String>, of: impl FnOnce(&mut Tokens) -> &mut Option<String>) {
    let Some(token) = token else { return };
    let mut tokens = load_tokens();
    let slot = of(&mut tokens);
    if slot.as_deref() == Some(token.as_str()) {
        return;
    }
    *slot = Some(token);
    if let Err(e) = crate::machine_config::save(TOKENS_FILE, &tokens) {
        tracing::warn!(error = %e, "could not keep a screen permission's restore token");
    }
}

/// Start with `token`; if the desktop refuses it for any reason but the
/// person's no, start again without. Portals normally just ask again, but
/// one that errors would otherwise leave the feature stuck for good.
async fn with_fallback<T, F, Fut>(token: Option<String>, start: F) -> Result<T, Failure>
where
    F: Fn(Option<String>) -> Fut,
    Fut: std::future::Future<Output = Result<T, Failure>>,
{
    match start(token.clone()).await {
        Err(Failure::Other(e)) if token.is_some() => {
            tracing::warn!(error = %e, "a restore token was refused; asking afresh");
            start(None).await
        }
        other => other,
    }
}

async fn open_look() -> Result<Look, String> {
    crate::portal::register().await;
    let token = load_tokens().look;
    match with_fallback(token, |t| async move { start_look(t.as_deref()).await }).await {
        Ok((look, token, asked)) => {
            keep_token(token, |t| &mut t.look);
            // Their dialog is not what they asked about.
            if asked {
                tokio::time::sleep(ASKED_SETTLE).await;
            }
            Ok(look)
        }
        Err(Failure::Cancelled | Failure::NoDevices) => Err(NO_LOOK.into()),
        Err(Failure::Other(e)) => {
            tracing::warn!(error = %e, "the screen could not be shared");
            Err(LOOK_BROKEN.into())
        }
    }
}

async fn open_control() -> Result<(Held, bool), String> {
    crate::portal::register().await;
    let token = load_tokens().control;
    match with_fallback(token, |t| async move { start_control(t.as_deref()).await }).await {
        Ok((held, token, asked)) => {
            keep_token(token, |t| &mut t.control);
            Ok((held, asked))
        }
        Err(Failure::Cancelled) => Err(NO_HAND.into()),
        Err(Failure::NoDevices) => Err(NO_DEVICES.into()),
        Err(Failure::Other(e)) => {
            tracing::warn!(error = %e, "the mouse and keyboard could not be shared");
            Err(HAND_BROKEN.into())
        }
    }
}

/// A looking session, its new restore token, and whether the person was
/// asked.
async fn start_look(token: Option<&str>) -> Result<(Look, Option<String>, bool), Failure> {
    let portal = Screencast::new().await?;
    let session = Open(Some(portal.create_session(Default::default()).await?));
    let started = async {
        portal
            .select_sources(
                &session,
                SelectSourcesOptions::default()
                    .set_sources(BitFlags::from(SourceType::Monitor))
                    .set_multiple(true)
                    .set_cursor_mode(POINTER)
                    .set_persist_mode(PersistMode::ExplicitlyRevoked)
                    .set_restore_token(token),
            )
            .await?;
        let asking = Instant::now();
        let streams = portal.start(&session, None, Default::default()).await?.response()?;
        Ok::<_, Failure>((streams, asking.elapsed()))
    }
    .await;
    let (streams, took) = match started {
        Ok(started) => started,
        Err(e) => {
            session.close().await;
            return Err(e);
        }
    };
    let monitors = monitors_of(streams.streams());
    if monitors.is_empty() {
        session.close().await;
        return Err(Failure::Other("the desktop shared no monitor".into()));
    }
    let token = streams.restore_token().map(str::to_string);
    Ok((Look { portal, session, monitors }, token, took > ASKED_AFTER))
}

/// A controlling session, its new restore token, and whether the person was
/// asked.
async fn start_control(token: Option<&str>) -> Result<(Held, Option<String>, bool), Failure> {
    let remote = RemoteDesktop::new().await?;
    let cast = Screencast::new().await?;
    let session = Open(Some(remote.create_session(Default::default()).await?));
    let started = async {
        remote
            .select_devices(
                &session,
                SelectDevicesOptions::default()
                    .set_devices(DeviceType::Keyboard | DeviceType::Pointer)
                    .set_persist_mode(PersistMode::ExplicitlyRevoked)
                    .set_restore_token(token),
            )
            .await?;
        cast.select_sources(
            &session,
            SelectSourcesOptions::default()
                .set_sources(BitFlags::from(SourceType::Monitor))
                .set_multiple(true)
                .set_cursor_mode(POINTER),
        )
        .await?;
        let asking = Instant::now();
        let selected = remote.start(&session, None, Default::default()).await?.response()?;
        Ok::<_, Failure>((selected, asking.elapsed()))
    }
    .await;
    let (selected, took) = match started {
        Ok(started) => started,
        Err(e) => {
            session.close().await;
            return Err(e);
        }
    };
    let monitors = monitors_of(selected.streams());
    let devices = selected.devices();
    if !devices.contains(DeviceType::Keyboard) || !devices.contains(DeviceType::Pointer) {
        session.close().await;
        return Err(Failure::NoDevices);
    }
    if monitors.is_empty() {
        session.close().await;
        return Err(Failure::Other("the desktop shared no monitor".into()));
    }
    let token = selected.restore_token().map(str::to_string);
    Ok((Held { remote, cast, session, monitors }, token, took > ASKED_AFTER))
}

/// A picture of each of `monitors`, each through a PipeWire connection of its
/// own, which a descriptor can be used for once.
async fn grab<S: IsScreencastSession>(
    portal: &Screencast,
    session: &Session<S>,
    monitors: &[Monitor],
) -> Result<Vec<Shot>, String> {
    let mut remotes = Vec::new();
    for m in monitors {
        let fd = portal.open_pipe_wire_remote(session, Default::default()).await.map_err(|e| {
            tracing::debug!(error = %e, "could not open the PipeWire remote");
            "The screen couldn’t be pictured.".to_string()
        })?;
        remotes.push((fd, m.node));
    }
    let images = off_thread(move || capture::all(remotes)).await?;
    Ok(monitors
        .iter()
        .zip(images)
        .map(|(m, image)| {
            let (width, height) = m
                .size
                .map(|(w, h)| (f64::from(w), f64::from(h)))
                .unwrap_or((f64::from(image.width()), f64::from(image.height())));
            let place = Place { x: f64::from(m.at.0), y: f64::from(m.at.1), width, height };
            Shot { place, image }
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keysyms_follow_the_x_rules() {
        assert_eq!(keysym_of('a'), 0x61);
        assert_eq!(keysym_of('é'), 0xe9);
        assert_eq!(keysym_of('\n'), 0xff0d);
        assert_eq!(keysym_of('€'), 0x0100_20ac);
        assert_eq!(keysym_named("A"), Some(0x61));
        assert_eq!(keysym_named("enter"), Some(0xff0d));
        assert_eq!(keysym_named("f1"), Some(0xffbe));
        assert_eq!(keysym_named("f12"), Some(0xffc9));
        assert_eq!(keysym_named("f13"), None);
        assert_eq!(keysym_named("nonsense"), None);
    }

    #[test]
    fn every_key_name_has_a_keysym() {
        for name in jatayu_service::desk::screen::KEY_NAMES {
            assert!(keysym_named(name).is_some(), "{name}");
        }
    }

    #[test]
    fn a_monitor_owns_the_places_on_it_and_a_missing_position_is_the_origin() {
        let right = Monitor { node: 2, at: (1920, 0), size: Some((1280, 720)) };
        assert_eq!(right.locate(1930.0, 10.0), Some((10.0, 10.0)));
        assert_eq!(right.locate(100.0, 10.0), None);
        assert_eq!(right.locate(1920.0 + 1280.0, 10.0), None);
        let lone = Monitor { node: 1, at: (0, 0), size: None };
        assert_eq!(lone.locate(5.0, 6.0), Some((5.0, 6.0)));
    }
}
