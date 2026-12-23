//! The panel: the cards in a corner of the screen that Jatayu talks to the
//! person through while they are looking at something else.
//!
//! It is the one surface every part of the shell uses for that: a meeting
//! about to start, with who is coming and what to raise; one being recorded,
//! with a box for the person's own notes and questions; new mail, answered on
//! the card; the action items a meeting's notes found, taken or left one by
//! one; the assistant asking for a yes or an answer; voice typing listening;
//! a conversation started from the talk key. A part of the shell -- an owner
//! -- draws nothing itself. It says what its card holds, a [`Panel`], and is
//! told when something on the card is pressed, ticked or sent
//! ([`on_action`]).
//!
//! # What a card holds
//!
//! A head drawn the same way on every card -- the app's mark and the kind's,
//! a kicker, a title, a count, a meter -- and under it a list of [`Block`]s,
//! each a structured thing drawn as itself: an event as an event, a task as a
//! task, a note as a note, who said what as a conversation with the person on
//! one side and the assistant on the other, the mode and the tool at work as
//! an activity. The page has no code for any one owner; it draws blocks. A
//! new kind of card is an owner putting blocks together, not a new renderer.
//!
//! # Several at once
//!
//! The panel is a stack of cards, one per [`Panel::id`], in the order they
//! were first shown: a meeting offer can arrive while the person is talking
//! to the assistant, and neither should push the other off. Showing a card
//! with an id already up replaces it where it is. The stack is drawn as one
//! window, never taking the keyboard from whatever has it unless the person
//! clicks into a box on a card.
//!
//! # Where it is drawn
//!
//! One page draws the panel everywhere, `ui/src/panel/`, in a webview window
//! of its own ([`window`]), in the theme the main window shows ([`set_theme`]).
//! Everywhere a window can be kept on top and put where it asks, that window
//! is in this process. Wayland allows neither, so there it is this program
//! run again under X11 through XWayland ([`child`]): a small Tauri app with
//! that one window and that same page. Only without XWayland, or if that
//! fails, is it the window in this process, wherever the desktop puts it.
//! Neither decides anything: a press is reported back here, and the owner
//! answers it.
//!
//! The panel opens in the top right of the primary monitor until the person
//! drags it by a card's head; from then on it opens where they left it
//! ([`place`]).
//!
//! # How many are drawn
//!
//! A renderer draws the first [`MAX_SHOWN`] cards of the stack, top to bottom
//! in the order the stack holds them, and under them a quiet "+N more" when
//! the stack is longer ([`shown`] and [`hidden`] say which and how many). The
//! cards that wait are not lost or squeezed in: they are still in the stack,
//! and the first of them is drawn the moment a card above it is taken down --
//! with all its time still to run, if it is one that goes by itself.
//! The newest card goes to the bottom, so a meeting offer arriving in the
//! middle of a conversation with the assistant does not move the card the
//! person is reading.
//!
//! # Going by itself
//!
//! A card with [`Panel::expires`] goes after a while: new mail nobody
//! answered, action items nobody decided. The hub keeps that time -- not the
//! owner, and not the page, of which there may be two in two processes. One
//! clock per card: counting from when its expiry first appears on a card that
//! is drawn, started again when the owner changes it, stopped while the person
//! is reading the card ([`hold`]: the pointer on it, or typing in it) and
//! while it waits under "+N more" -- a card nobody has seen must not go by
//! itself, since its owner may have kept the desktop's notification back for
//! it -- and dropped with the card.
//! When it runs out the owner is told the expiry's action, as if it had been
//! pressed, and then the card is taken down -- unless the owner, told, kept
//! it by giving it another expiry or none. One thread waits for the earliest
//! clock that is counting. What the renderers are sent has the time left
//! filled in, so the page can draw it draining; what owners put up, and what
//! is compared to see whether anything changed, is the owner's own copy.
//!
//! # Closing one
//!
//! Every card has a close button in its head, so a card the person wants
//! nothing to do with can always be put away: it sends [`DISMISS`], and the
//! card's owner answers it as that card's "no thanks" and takes the card
//! down. The page hides the card at once, and shows it again only if the
//! owner has kept it up a few seconds later.
//!
//! # Calling it
//!
//! [`show`], [`update`], [`dismiss`], [`dismiss_owner`], [`level`], [`hold`]
//! and [`set_theme`] never wait: not for a window, not for the main thread,
//! not for another thread that is drawing. They change the stack under its
//! own lock, which is held for the length of a copy and a comparison, and
//! tell a worker thread, which reads the stack as it is when it gets to it
//! and draws that. So they may be called with a lock of the caller's own held
//! -- the shell's global-key handlers run on the main thread on macOS and
//! Windows, and take their owner's lock to answer a key -- without a window
//! that is waiting for that thread being able to hold it up. The one thing to
//! keep out of them is a call to the panel from inside the closure given to
//! [`update`], which runs with the stack locked; and a lock that the closure
//! takes must not be one that a caller of the panel holds while calling it.
//!
//! Because the worker reads the stack when it runs rather than being handed a
//! copy, the renderers converge on the latest stack however many callers
//! change it at once: a change made after the worker read the stack wakes it
//! again.
//!
//! # Levels
//!
//! A card with [`Panel::meter`] set shows how loud the microphone is. Levels
//! come about twenty times a second; they go to the renderer on their own
//! ([`level`], [`LEVEL_EVENT`]) rather than as a whole new stack each time,
//! and only when the level has moved a whole per cent -- a quiet room says the
//! same thing twenty times a second.

#[cfg(target_os = "linux")]
pub mod child;
mod clocks;
mod contract;
mod hub;
// What is only so where the panel has a child process is one file per system.
#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
use linux as platform;
#[cfg(not(target_os = "linux"))]
mod none;
#[cfg(not(target_os = "linux"))]
use none as platform;
pub mod place;
pub mod settings;
pub mod window;

use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

use jatayu_service::error::CommandResult;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};

use clocks::*;
pub use contract::*;
pub use hub::*;

// ---- the stack, in the app ----------------------------------------------------

/// Put `panel` up, or replace the card with its id where it is.
pub fn show(app: &AppHandle, panel: Panel) {
    if panels(app).with(|stack| put(stack, panel)) {
        publish(app);
    }
}

/// Change the card `id` in place. False, and nothing done, if it is not up.
///
/// `edit` runs with the stack locked: it changes the card and nothing else.
pub fn update(app: &AppHandle, id: &str, edit: impl FnOnce(&mut Panel)) -> bool {
    match panels(app).with(|stack| change(stack, id, edit)) {
        Some(true) => {
            publish(app);
            true
        }
        Some(false) => true,
        None => false,
    }
}

/// Take the card `id` down, if it is up.
pub fn dismiss(app: &AppHandle, id: &str) {
    if panels(app).with(|stack| take(stack, id)) {
        publish(app);
    }
}

/// Take down every card `owner` has up.
pub fn dismiss_owner(app: &AppHandle, owner: Owner) {
    if panels(app).with(|stack| take_owner(stack, owner)) {
        publish(app);
    }
}

/// The card `id`, if it is up.
pub fn get(app: &AppHandle, id: &str) -> Option<Panel> {
    panels(app).read(|stack| stack.iter().find(|p| p.id == id).cloned())
}

/// The whole stack, in the order it is drawn, as the owners put it up.
pub fn current(app: &AppHandle) -> Vec<Panel> {
    panels(app).read(<[Panel]>::to_vec)
}

/// The whole stack as the renderers are sent it: each expiry with the time
/// left and whether the card is held filled in by the hub. In the child the
/// stack came that way from the app, and goes on as it came.
fn for_renderers(app: &AppHandle) -> Vec<Panel> {
    if in_child() { current(app) } else { panels(app).drawn(Instant::now()) }
}

/// How loud the microphone is for the card `id`, from 0 to 1. Dropped if the
/// card is not up or has no meter, or if the meter is already there.
///
/// Called about twenty times a second, so it takes two short locks and
/// allocates only when the level has moved.
pub fn level(app: &AppHandle, id: &str, level: f32) {
    let step = per_cent(level);
    if panels(app).heard(id, step) {
        wake(app, Wake::Level(id.to_string(), f32::from(step) / 100.0));
    }
}

/// The stack has changed: tell whoever draws the panel, in time, and the
/// thread that keeps the cards' time.
fn publish(app: &AppHandle) {
    panels(app).forget_level();
    ring(app);
    wake(app, Wake::Stack);
}

// ---- the worker -------------------------------------------------------------------

/// What wakes the thread that keeps the renderers up to date.
#[derive(Debug, Clone, PartialEq)]
enum Wake {
    /// The stack changed; draw it as it is now.
    Stack,
    /// A level for one card's meter.
    Level(String, f32),
}

/// What the worker has been woken for since it last drew: the stack changed,
/// and the latest level of each meter. Many wakes are one job, and the job is
/// always the newest state, never one in the middle of the way to it.
#[derive(Debug, Default, PartialEq)]
struct Batch {
    stack: bool,
    /// Latest level per card, in the order the cards were first heard from.
    levels: Vec<(String, f32)>,
}

impl Batch {
    fn add(&mut self, wake: Wake) {
        match wake {
            Wake::Stack => self.stack = true,
            Wake::Level(id, level) => {
                match self.levels.iter_mut().find(|(known, _)| *known == id) {
                    Some(heard) => heard.1 = level,
                    None => self.levels.push((id, level)),
                }
            }
        }
    }
}

/// Wakes the thread that keeps the renderers up to date.
static WORKER: OnceLock<Sender<Wake>> = OnceLock::new();

fn wake(app: &AppHandle, wake: Wake) {
    let _ = WORKER.get_or_init(|| work(app.clone())).send(wake);
}

/// The thread [`wake`] wakes. One, so what is drawn is drawn in order, and the
/// only thing that ever waits on a window: the callers of the panel never do.
///
/// It reads the stack when it runs, not when it was woken. A change made after
/// it read the stack has woken it again by the time it is done, so the last
/// change is always the last thing drawn -- whichever caller made it, and
/// whichever order the callers got to `wake` in.
fn work(app: AppHandle) -> Sender<Wake> {
    start(move |batch| draw(&app, batch))
}

/// Start a thread that gives `draw` what it has been woken for, a batch at a
/// time, until every sender is gone.
fn start(mut draw: impl FnMut(Batch) + Send + 'static) -> Sender<Wake> {
    let (tx, rx) = channel::<Wake>();
    let spawned = std::thread::Builder::new().name("panel-hub".into()).spawn(move || {
        while let Ok(first) = rx.recv() {
            let mut batch = Batch::default();
            batch.add(first);
            while let Ok(next) = rx.try_recv() {
                batch.add(next);
            }
            draw(batch);
        }
    });
    if let Err(e) = spawned {
        tracing::warn!(error = %e, "the panel's thread could not start");
    }
    tx
}

/// Tell the renderers what the batch says: the stack as it is now, then the
/// levels, so a card drawn afresh has its meter set after it exists.
fn draw(app: &AppHandle, batch: Batch) {
    if batch.stack {
        let stack = for_renderers(app);
        let _ = app.emit_to(window::LABEL, STATE_EVENT, &stack);
        window::refresh(app, !stack.is_empty());
    }
    for (id, level) in batch.levels {
        if window::drawing() {
            let _ = app.emit_to(window::LABEL, LEVEL_EVENT, PanelLevel { id: &id, level });
        }
        platform::level(&id, level);
    }
}

// ---- the clocks' thread -----------------------------------------------------------

/// What wakes the thread that keeps the cards' time: a change to the stack,
/// or a hold, either of which may have moved the earliest deadline. A count
/// of rings, so a ring between the thread looking at the clocks and its
/// starting to wait is not missed.
struct Alarm {
    rung: Mutex<u64>,
    bell: Condvar,
}

impl Alarm {
    fn new() -> Alarm {
        Alarm { rung: Mutex::new(0), bell: Condvar::new() }
    }

    fn rung(&self) -> u64 {
        *self.rung.lock().expect("panel alarm lock")
    }

    fn ring(&self) {
        *self.rung.lock().expect("panel alarm lock") += 1;
        self.bell.notify_all();
    }

    /// Wait until the alarm has rung since it had rung `seen` times, or until
    /// `until`, whichever comes first; with no `until`, for a ring alone.
    fn wait(&self, seen: u64, until: Option<Instant>) {
        let mut rung = self.rung.lock().expect("panel alarm lock");
        while *rung == seen {
            match until {
                None => rung = self.bell.wait(rung).expect("panel alarm lock"),
                Some(at) => {
                    let now = Instant::now();
                    if now >= at {
                        return;
                    }
                    rung = self.bell.wait_timeout(rung, at - now).expect("panel alarm lock").0;
                }
            }
        }
    }
}

/// Wakes the thread that keeps the cards' time.
static ALARM: OnceLock<Arc<Alarm>> = OnceLock::new();

/// Tell the thread that keeps the cards' time to look at the clocks again,
/// starting it the first time. Not in the child, where the app keeps them.
fn ring(app: &AppHandle) {
    if in_child() {
        return;
    }
    ALARM.get_or_init(|| keep_time(app.clone())).ring();
}

/// The thread [`ring`] wakes. It tells the owners of the cards whose time is
/// up, then waits for the earliest clock that is counting to run out, or for
/// a ring -- whichever comes first -- and looks again.
fn keep_time(app: AppHandle) -> Arc<Alarm> {
    let alarm = Arc::new(Alarm::new());
    let ringing = alarm.clone();
    let spawned = std::thread::Builder::new().name("panel-expiry".into()).spawn(move || {
        loop {
            let seen = ringing.rung();
            for (id, action) in panels(&app).due(Instant::now()) {
                expire(&app, &id, &action);
            }
            let next = panels(&app).next_deadline();
            ringing.wait(seen, next);
        }
    });
    if let Err(e) = spawned {
        tracing::warn!(error = %e, "the thread that keeps the panel's time could not start");
    }
    alarm
}

/// The card `id`'s time is up: tell its owner `action`, as a press, and take
/// the card down -- unless the owner kept it, by giving it another expiry or
/// none, or took it down itself.
fn expire(app: &AppHandle, id: &str, action: &str) {
    on_action(app, id, action, false, None);
    if panels(app).ran_out(id) {
        dismiss(app, id);
    }
}

// ---- presses, holds and the theme -------------------------------------------------

/// A button on a card was pressed, a box ticked, or text submitted from an
/// [`Input`] -- or a card's time ran out ([`Expiry::action`]): tell the
/// card's owner. `copied` says the renderer has already put the button's
/// [`Action::copy`] text on the clipboard; `text` is what was typed, for a
/// submit.
///
/// In the panel's child process ([`child`]) nothing here owns a card: the
/// press goes up the pipe to the app, which calls this there.
pub fn on_action(app: &AppHandle, id: &str, action: &str, copied: bool, text: Option<String>) {
    if in_child() {
        platform::pressed(id, action, copied, text);
        return;
    }
    let Some(owner) = get(app, id).map(|p| p.owner) else {
        tracing::debug!(id, action, "a press on a card that is no longer up");
        return;
    };
    // The assistant's own click is not the person's yes.
    if matches!(action, "allow" | "always") && crate::screen::acting() {
        tracing::warn!(id, action, "an answer while the assistant was using the mouse was ignored");
        return;
    }
    match owner {
        Owner::Meeting => crate::offers::on_panel_action(app, id, action),
        Owner::VoiceTyping => crate::voicetyping::on_panel_action(app, action, copied),
        Owner::Talk => crate::talk::on_panel_action(app, action, text),
        Owner::Mail => crate::mailcard::on_panel_action(app, id, action, text),
        Owner::Notes => crate::notescard::on_panel_action(app, id, action, text),
        Owner::Recording => crate::recordcard::on_panel_action(app, id, action, text),
        Owner::Ask => crate::askcard::on_panel_action(app, id, action, text),
    }
}

/// The person is reading the card `id` -- the pointer is on it, or they are
/// typing in it -- or has stopped (`held` false). A card that is held does not
/// go by itself ([`Expiry`]); its clock stops, and goes on from where it was
/// when the card is let go.
///
/// In the child the hold goes up the pipe, to the app that keeps the clocks.
pub fn hold(app: &AppHandle, id: &str, held: bool) {
    if in_child() {
        platform::held(id, held);
        return;
    }
    if panels(app).hold(id, held, Instant::now()) {
        publish(app);
    }
}

/// Whether the card `id` is being read right now: the pointer on it, or a
/// box in it being typed in ([`hold`]). For an owner that ends a card by its
/// own reckoning rather than by an [`Expiry`] -- a conversation on the talk
/// card is not left alone while the person is writing in it. Always false in
/// the child, whose holds go up to the app.
pub fn held(app: &AppHandle, id: &str) -> bool {
    panels(app).held(id)
}

/// A renderer has just (re)loaded its page -- the in-process window's page
/// asking for the stack, or a new child saying it is ready. Whatever held a
/// card before was the renderer that came before it -- a page that reloaded,
/// a child that died -- and will never let go now, so every hold is let go:
/// a card held by nothing would never go by itself.
pub fn renderer_loaded(app: &AppHandle) {
    if panels(app).release_holds(Instant::now()) {
        publish(app);
    }
}

/// The theme the main window is showing, resolved, for the panel to be drawn
/// in. Sent to whatever draws the panel, now and whenever it starts.
pub fn set_theme(app: &AppHandle, theme: Option<String>) {
    if !panels(app).set_theme(theme.clone()) {
        return;
    }
    if !in_child() {
        platform::theme(theme.clone());
    }
    let _ = app.emit_to(window::LABEL, THEME_EVENT, theme);
}

/// The theme last set by [`set_theme`].
pub fn theme(app: &AppHandle) -> Option<String> {
    panels(app).theme()
}

// ---- commands ---------------------------------------------------------------

/// The stack, for a panel page that has only just loaded. In the child, the
/// first time, that is the child ready: its page is up and listening.
#[tauri::command]
pub fn panel_state(app: AppHandle) -> Vec<Panel> {
    if in_child() {
        platform::page_loaded();
        return for_renderers(&app);
    }
    renderer_loaded(&app);
    for_renderers(&app)
}

/// A button pressed, a box ticked or text submitted in the panel page.
#[tauri::command]
pub async fn panel_action(
    app: AppHandle,
    id: String,
    action: String,
    copied: Option<bool>,
    text: Option<String>,
) -> CommandResult<()> {
    on_action(&app, &id, &action, copied.unwrap_or(false), text);
    Ok(())
}

/// The panel page saying how tall its cards are, in logical pixels, so the
/// window can be that tall and no taller -- the space below it stays the
/// desktop's.
#[tauri::command]
pub fn panel_resize(app: AppHandle, height: f64) {
    window::resize(&app, height);
}

/// The page wants the keyboard (`want`: a box on a card was clicked into) or
/// is done with it (the box lost it, or was sent). The panel never takes the
/// keyboard otherwise.
#[tauri::command]
pub fn panel_focus(app: AppHandle, want: bool) {
    window::focus(&app, want);
}

/// The pointer is on the card `id`, or someone is typing in it (`held`), or
/// neither any more. See [`hold`].
#[tauri::command]
pub fn panel_hold(app: AppHandle, id: String, held: bool) {
    hold(&app, &id, held);
}

/// A press on a card's grip: move the window with the pointer. Where it is
/// let go is where the panel opens from then on.
#[tauri::command]
pub fn panel_drag(app: AppHandle) {
    window::drag(&app);
}

/// Put the panel back in its corner and forget where it was moved to.
#[tauri::command]
pub fn panel_reset_place(app: AppHandle) {
    window::reset_place(&app);
}

/// The theme to draw in, for a page that has only just loaded.
#[tauri::command]
pub fn panel_theme(app: AppHandle) -> Option<String> {
    theme(&app)
}

/// The main window saying which theme it shows, resolved. Called by the main
/// window only.
#[tauri::command]
pub fn set_panel_theme(app: AppHandle, theme: Option<String>) {
    set_theme(&app, theme);
}

#[cfg(test)]
mod tests;
