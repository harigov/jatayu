//! This computer's screen, mouse and keyboard, for the assistant.
//!
//! "What do you think of this design?" needs a picture of what is on the
//! screen; "open the second one and rename it" needs the mouse and the
//! keyboard. The service decides when either is wanted and asks the person
//! first (`jatayu_service::desk::screen_tools`); this is the part that does
//! it. `docs/plans/screen.md` has the whole design.
//!
//! What is here is the same everywhere: several monitors made into one
//! picture, a place on that picture turned back into a place on the desktop,
//! a click or a chord made of presses and releases, and noticing that the
//! person has taken the mouse back. The system's own part -- [`platform`] --
//! only takes pictures and presses things.
//!
//! # Taking the mouse back
//!
//! No system lets an application watch the mouse everywhere, and Wayland is
//! strictest of all. Each does say how long ago the last input was, though,
//! and this module knows when its own last was: input later than that is the
//! person's. So before each thing it does it looks, and stops when they have
//! touched anything -- see [`touched_since`]. [`Act`]s that follow an answer
//! they were just asked for are excused, since the answer was a click. A
//! screen lent to another computer excuses one only when this computer saw
//! that answer itself ([`answered_here`]).
//!
//! # Its own windows
//!
//! A hand that can click anywhere can click "Allow" on the assistant's own
//! cards. Answers given while the hand is moving, and for a moment after,
//! are refused: see [`acting`].

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
use linux as platform;
#[cfg(any(target_os = "macos", target_os = "windows"))]
mod direct;
#[cfg(any(target_os = "macos", target_os = "windows"))]
use direct as platform;

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use image::{RgbImage, RgbaImage, imageops};
use jatayu_focus::{Backend, Watcher};
use jatayu_service::desk::screen::{
    Act, Area, Control, LONGEST_SIDE, MouseButton, Sight, Start, Within,
};
use tauri::{AppHandle, Manager};

/// A monitor: where it is on the desktop and what is on it. Places and sizes
/// are the desktop's own units, which on a scaled monitor are not pixels.
pub(crate) struct Shot {
    pub place: Place,
    pub image: RgbaImage,
}

/// A rectangle of the desktop, in its own units.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Place {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// The window with the keyboard, as assistive technology is told of it.
#[derive(Debug, Default)]
pub(crate) struct Front {
    pub app: Option<String>,
    pub title: Option<String>,
    pub controls: Vec<Control>,
}

/// How long the controls of the window in front are waited for: they are a
/// help, and a picture without them is still an answer.
const FRONT_WITHIN: Duration = Duration::from_millis(1500);

/// How long the hand is kept ready after the last thing it did. While it is,
/// the desktop shows its own "being controlled" mark.
const KEPT_FOR: Duration = Duration::from_secs(20);

/// Between the parts of a gesture: an application that polls the pointer
/// must see each.
const BEAT: Duration = Duration::from_millis(25);

/// Between characters typed, so that none is lost by an application that is
/// slow to read them.
const KEYSTROKE: Duration = Duration::from_millis(4);

/// After the last of several acts, so that what they did is on the screen by
/// the time it is looked at.
const SETTLE: Duration = Duration::from_millis(500);

/// How long the hand keeps still to find out whether the person is using the
/// mouse or keyboard too, and how much later than its own last input another
/// has to be to be theirs: longer than an input takes to arrive.
const GAP: Duration = Duration::from_millis(150);
const SLACK: Duration = Duration::from_millis(60);

/// How many characters are typed between one such pause and the next: under
/// half a second's.
const AT_A_TIME: usize = 60;

/// What is said when the person moved the mouse or pressed a key meanwhile.
const TOOK_IT_BACK: &str = "They used the mouse or keyboard themselves, so this stopped. Don’t \
                            carry on: say where you got to and ask whether to continue.";

/// What is said when the turn this was for was stopped.
const STOPPED: &str = "Stopped.";

/// What is said when a key would go to Jatayu's own window.
const OWN_WINDOW: &str = "Jatayu’s own window has the keyboard, so nothing was typed. Open or \
                          click the application it is meant for first.";

/// The screen and the hand on it. One for the app's life; one thing at a time.
#[derive(Clone)]
pub(crate) struct Screen {
    app: AppHandle,
    inner: Arc<tokio::sync::Mutex<Inner>>,
    /// Counts uses, so that letting go waits for the last.
    uses: Arc<AtomicU64>,
    /// Counts stops: acts begun before the latest go no further.
    stops: Arc<AtomicU64>,
    /// Worked by another computer's assistant.
    lent: bool,
}

struct Inner {
    hand: platform::Hand,
    /// When the hand last did something, this turn.
    acted: Option<Instant>,
    /// The whole desktop as it was last pictured: what a place is a fraction
    /// of.
    whole: Option<Place>,
}

impl Screen {
    pub(crate) fn new(app: AppHandle) -> Self {
        let inner = Inner { hand: platform::Hand::new(&app), acted: None, whole: None };
        Self {
            app,
            inner: Arc::new(tokio::sync::Mutex::new(inner)),
            uses: Arc::default(),
            stops: Arc::default(),
            lent: false,
        }
    }

    /// This screen as lent to another computer.
    pub(crate) fn lent(self) -> Self {
        Self { lent: true, ..self }
    }

    /// What can be done here: whether the screen can be seen, and whether
    /// the mouse and keyboard can be used. Cheap.
    pub(crate) fn abilities() -> (bool, bool) {
        platform::abilities()
    }

    /// A picture of the whole desktop, or of `area` of it at its own
    /// sharpness, with what the window in front is.
    pub(crate) async fn see(&self, area: Option<Area>) -> Result<Sight, String> {
        let shots = {
            let mut inner = self.inner.lock().await;
            let shots = inner.hand.shots().await?;
            inner.whole = Some(whole_of(&shots).ok_or("There is no screen to look at.")?);
            shots
        };
        self.let_go_later();
        let picture = crate::desk::off_thread(move || picture_of(&shots, area));
        let front = async {
            // A part looked at closer is of a screen whose controls it has
            // already been told.
            if area.is_some() {
                return Front::default();
            }
            tokio::time::timeout(FRONT_WITHIN, platform::front()).await.unwrap_or_default()
        };
        // Most applications tell assistive technology nothing until they are
        // asked for their controls; the window system knows them all.
        let (picture, front, window) =
            tokio::join!(picture, front, async { crate::going::in_front().await.ok().flatten() });
        let (jpeg, width, height) = picture?;
        Ok(Sight {
            jpeg,
            width,
            height,
            app: front.app.or_else(|| window.as_ref().map(|w| w.name.clone())),
            title: front.title.or_else(|| window.as_ref().map(|w| w.title.clone())),
            window: window.map(|w| w.id),
            controls: front.controls,
        })
    }

    /// Do `acts`, in order, stopping at the first that fails or when the
    /// person takes the mouse back or another application comes to the front.
    pub(crate) async fn act(&self, acts: Vec<Act>, start: Start) -> Result<(), String> {
        let this = self.clone();
        let stops = self.stops.load(Ordering::Acquire);
        // On a task of its own: a turn that is stopped drops this call where
        // it stands, and a gesture dropped half way is a button left down.
        // What stops it is `stop`, between one thing and the next.
        let doing =
            tauri::async_runtime::spawn(async move { this.perform(acts, start, stops).await });
        doing.await.unwrap_or_else(|e| {
            tracing::warn!(error = %e, "using the computer did not finish");
            Err("That didn’t finish.".to_string())
        })
    }

    /// Stop what is being done, at the end of the gesture it is in.
    pub(crate) fn stop(&self) {
        self.stops.fetch_add(1, Ordering::AcqRel);
    }

    async fn perform(&self, acts: Vec<Act>, start: Start, stops: u64) -> Result<(), String> {
        let stopped = || self.stops.load(Ordering::Acquire) != stops;
        let mut inner = self.inner.lock().await;
        let asked = inner.hand.take().await?;
        // Another computer saying they have just answered is not enough to
        // forget that the mouse moved: this one has to have seen it.
        let answered = start.answered && (!self.lent || take_answer(inner.acted));
        if answered || asked {
            inner.acted = None;
        }
        let _moving = Moving::begin();
        let mut result = Ok(());
        // Their yes may have been in Jatayu's own window, which is then what is
        // in front: a click goes where it was meant to all the same, and
        // brings the application back.
        let from_ours = answered && self.own_window_focused();
        for (nth, act) in acts.iter().enumerate() {
            if stopped() {
                result = Err(STOPPED.to_string());
                break;
            }
            if inner.touched().await {
                result = Err(TOOK_IT_BACK.to_string());
                break;
            }
            // What a click did to the windows has had the pause just now to
            // happen in; a key goes wherever the keyboard is by then.
            let keyed = matches!(act, Act::Type { .. } | Act::Keys { .. } | Act::Press { .. });
            if (keyed || (nth == 0 && !from_ours))
                && let Within::App { name, window } = &start.within
                && let Some(now) = elsewhere(name.as_deref(), window.as_deref()).await
            {
                result = Err(moved_on(now.as_deref()));
                break;
            }
            if matches!(act, Act::Type { .. } | Act::Keys { .. }) && self.own_window_focused() {
                result = Err(OWN_WINDOW.to_string());
                break;
            }
            result = inner.perform(&self.app, act, &stopped).await;
            if result.is_err() {
                break;
            }
        }
        if result.is_ok() {
            tokio::time::sleep(SETTLE).await;
        }
        drop(inner);
        self.let_go_later();
        result
    }

    fn own_window_focused(&self) -> bool {
        self.app.webview_windows().values().any(|w| w.is_focused().unwrap_or(false))
    }

    /// Give the mouse and keyboard back once nothing has used them for
    /// [`KEPT_FOR`].
    fn let_go_later(&self) {
        let mine = self.uses.fetch_add(1, Ordering::AcqRel) + 1;
        let this = self.clone();
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(KEPT_FOR).await;
            if this.uses.load(Ordering::Acquire) != mine {
                return;
            }
            let mut inner = this.inner.lock().await;
            if this.uses.load(Ordering::Acquire) == mine {
                inner.hand.let_go().await;
                inner.acted = None;
            }
        });
    }
}

/// What is said when what was looked at is no longer what is in front.
fn moved_on(now: Option<&str>) -> String {
    let now = now.map(|app| format!(" ({app})")).unwrap_or_default();
    format!(
        "Another window is in front now{now}, so this stopped before doing anything in it. Look \
         at the screen again before going on."
    )
}

/// Whether something else is in front than `window` of the application `name`,
/// and what. By the window, where this desktop tells windows apart; by the
/// application's name, which two windows share and some have none of, where it
/// does not.
async fn elsewhere(name: Option<&str>, window: Option<&str>) -> Option<Option<String>> {
    if let Some(window) = window
        && let Ok(now) = crate::going::in_front().await
    {
        let same = now.as_ref().is_some_and(|now| now.id == window);
        return (!same).then(|| now.map(|now| now.name));
    }
    let now = front_app().await;
    (now.as_deref() != name).then_some(now)
}

async fn front_app() -> Option<String> {
    tokio::time::timeout(FRONT_WITHIN, platform::front_app()).await.unwrap_or_default()
}

impl Inner {
    /// The hand has just done something itself.
    fn moved(&mut self) {
        self.acted = Some(Instant::now());
    }

    /// Whether the person has used the mouse or keyboard since the hand last
    /// did something. Waits out [`GAP`] first: what comes while the hand is
    /// still is not the hand's.
    async fn touched(&self) -> bool {
        let Some(acted) = self.acted else { return false };
        tokio::time::sleep(GAP.saturating_sub(acted.elapsed())).await;
        touched(acted).await
    }

    async fn perform(
        &mut self,
        app: &AppHandle,
        act: &Act,
        stopped: &(dyn Fn() -> bool + Sync),
    ) -> Result<(), String> {
        match act {
            Act::Click { x, y, button, times } => {
                self.point(*x, *y).await?;
                self.press(*button, *times).await
            }
            Act::Drag { x, y, to_x, to_y } => {
                self.point(*x, *y).await?;
                self.hold(MouseButton::Left, true).await?;
                // In steps: a drag is not noticed as one until it has moved.
                let mut moved = Ok(());
                for step in 1..=10 {
                    let along = f64::from(step) / 10.0;
                    moved = self.point(x + (to_x - x) * along, y + (to_y - y) * along).await;
                    if moved.is_err() {
                        break;
                    }
                }
                // Let go whatever happened: a button left down is the
                // person's to find.
                self.hold(MouseButton::Left, false).await.and(moved)
            }
            Act::Scroll { at, down, right } => {
                if let Some((x, y)) = at {
                    self.point(*x, *y).await?;
                }
                self.hand.wheel((*down).clamp(-50, 50), (*right).clamp(-50, 50)).await?;
                self.moved();
                Ok(())
            }
            Act::Type { text } => self.write(app, text, stopped).await,
            Act::Keys { keys } => self.chord(keys).await,
            Act::Press { control } => platform::press(control.clone()).await,
        }
    }

    async fn write(
        &mut self,
        app: &AppHandle,
        text: &str,
        stopped: &(dyn Fn() -> bool + Sync),
    ) -> Result<(), String> {
        for run in runs_of(text) {
            if stopped() {
                return Err(STOPPED.to_string());
            }
            match run {
                "\n" => self.chord(&["enter".to_string()]).await?,
                "\t" => self.chord(&["tab".to_string()]).await?,
                // Not every keyboard has every character, and one it has not is
                // dropped without a word: such a run goes in as a dictation
                // does.
                run if !run.chars().all(platform::has_key) => {
                    crate::voicetyping::paste::paste(app, run, None).await?;
                    self.moved();
                }
                run => {
                    for (nth, c) in run.chars().enumerate() {
                        if stopped() {
                            return Err(STOPPED.to_string());
                        }
                        if nth % AT_A_TIME == AT_A_TIME - 1 && self.touched().await {
                            return Err(TOOK_IT_BACK.to_string());
                        }
                        self.hand.character(c).await?;
                        self.moved();
                        tokio::time::sleep(KEYSTROKE).await;
                    }
                }
            }
        }
        Ok(())
    }

    /// Press `button` where the pointer is, `times` times.
    async fn press(&mut self, button: MouseButton, times: u8) -> Result<(), String> {
        for _ in 0..times.clamp(1, 3) {
            self.hold(button, true).await?;
            tokio::time::sleep(BEAT).await;
            self.hold(button, false).await?;
            tokio::time::sleep(BEAT).await;
        }
        Ok(())
    }

    /// Put the pointer at a fraction of the desktop as it was last pictured.
    async fn point(&mut self, x: f64, y: f64) -> Result<(), String> {
        let whole = self.whole.ok_or("Look at the screen first.")?;
        let (x, y) = (x.clamp(0.0, 1.0), y.clamp(0.0, 1.0));
        // Not the very last unit, which is past the edge.
        let x = whole.x + (x * whole.width).min(whole.width - 1.0);
        let y = whole.y + (y * whole.height).min(whole.height - 1.0);
        self.point_at(x, y).await
    }

    /// Put the pointer at a place on the desktop, in its own units.
    async fn point_at(&mut self, x: f64, y: f64) -> Result<(), String> {
        self.hand.move_to(x, y).await?;
        self.moved();
        tokio::time::sleep(BEAT).await;
        Ok(())
    }

    async fn hold(&mut self, button: MouseButton, down: bool) -> Result<(), String> {
        let held = self.hand.button(button, down).await;
        self.moved();
        held
    }

    /// Press `keys` in order and let go in the opposite one -- of every one
    /// that went down, whatever failed: a Ctrl left down changes everything
    /// the person types next.
    async fn chord(&mut self, keys: &[String]) -> Result<(), String> {
        let mut held = Vec::new();
        let mut result = Ok(());
        for key in keys {
            result = self.hand.key(key, true).await;
            if result.is_err() {
                break;
            }
            held.push(key);
        }
        tokio::time::sleep(BEAT).await;
        for key in held.into_iter().rev() {
            let up = self.hand.key(key, false).await;
            result = result.and(up);
        }
        self.moved();
        // So that what comes next -- a turn of the wheel, above all -- is not
        // taken with a Ctrl that has only just gone up.
        tokio::time::sleep(BEAT).await;
        result
    }
}

// ---- a step at a time ------------------------------------------------------

/// The screen and the hand, held for somebody who looks between one thing and
/// the next and knows which window they mean: see [`crate::going`]. What stops
/// [`Screen::act`] stops this too.
pub(crate) struct Held {
    screen: Screen,
    inner: tokio::sync::OwnedMutexGuard<Inner>,
    /// How many stops there had been when this began.
    stops: u64,
    /// The hand has been taken, and is moving.
    moving: Option<Moving>,
}

impl Screen {
    pub(crate) async fn hold(&self) -> Held {
        let stops = self.stops.load(Ordering::Acquire);
        let inner = self.inner.clone().lock_owned().await;
        Held { screen: self.clone(), inner, stops, moving: None }
    }
}

impl Held {
    pub(crate) async fn shots(&mut self) -> Result<Vec<Shot>, String> {
        self.inner.hand.shots().await
    }

    /// Before each thing done: nobody has stopped this or taken the mouse back.
    async fn ready(&mut self) -> Result<(), String> {
        if self.moving.is_none() {
            let asked = self.inner.hand.take().await?;
            // What began this was theirs: said, typed or pressed. Lent to
            // another computer, this one has to have seen that.
            if asked || !self.screen.lent || take_answer(self.inner.acted) {
                self.inner.acted = None;
            }
            self.moving = Some(Moving::begin());
        }
        if self.screen.stops.load(Ordering::Acquire) != self.stops {
            return Err(STOPPED.to_string());
        }
        if self.inner.touched().await {
            return Err(YOURS.to_string());
        }
        Ok(())
    }

    /// Click at a place on the desktop, in its own units.
    pub(crate) async fn click(&mut self, x: f64, y: f64) -> Result<(), String> {
        self.ready().await?;
        self.inner.point_at(x, y).await?;
        self.inner.press(MouseButton::Left, 1).await
    }

    pub(crate) async fn keys(&mut self, keys: &[String]) -> Result<(), String> {
        self.ready().await?;
        self.inner.chord(keys).await
    }

    pub(crate) async fn write(&mut self, text: &str) -> Result<(), String> {
        self.ready().await?;
        let (stops, began) = (self.screen.stops.clone(), self.stops);
        let app = self.screen.app.clone();
        self.inner.write(&app, text, &move || stops.load(Ordering::Acquire) != began).await
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        self.screen.let_go_later();
    }
}

/// What is said when the person used the mouse or keyboard on the way.
const YOURS: &str = "You used the mouse or keyboard yourself, so I stopped.";

/// Whether the person has used the mouse or keyboard since `acted`, other than
/// to say something to Jatayu: what they said then is about what is in front of
/// them.
pub(crate) async fn touched_since_then(acted: Instant) -> bool {
    let at = |at: &Mutex<Option<Instant>>| *at.lock().unwrap_or_else(|e| e.into_inner());
    let (answered, typed) = (at(&ANSWERED).map(|at| at + LET_GO), at(&TYPED));
    touched([answered, typed].into_iter().flatten().fold(acted, Instant::max)).await
}

/// How long after a key was pressed to say something it may still be let go,
/// where the desktop says nothing of that.
const LET_GO: Duration = Duration::from_millis(600);

/// `text` as it is typed: each line break and tab by itself, since each is a
/// key, and what is between them.
fn runs_of(text: &str) -> Vec<&str> {
    text.split_inclusive(['\n', '\t'])
        .flat_map(|part| match part.char_indices().last() {
            Some((at, '\n' | '\t')) => [&part[..at], &part[at..]],
            _ => [part, ""],
        })
        .map(|run| run.trim_end_matches('\r'))
        .filter(|run| !run.is_empty())
        .collect()
}

// ---- the person's own hand -----------------------------------------------

/// Whether the person has used the mouse or keyboard since the hand last did
/// something at `acted`. Never, where this system does not say or the hand
/// has not moved yet.
async fn touched(acted: Instant) -> bool {
    // Taken before asking, not after: the asking takes time of its own, which
    // would read as that much of somebody else's input.
    let since = acted.elapsed();
    let idle = crate::desk::off_thread(|| Ok(idle())).await.ok().flatten();
    idle.is_some_and(|idle| touched_since(since, idle))
}

/// The last input was `idle` ago and the hand's own last `since` ago: was it
/// somebody else's? The hand's own counts as input on every system, so what
/// is looked for is one clearly later.
fn touched_since(since: Duration, idle: Duration) -> bool {
    since > idle + SLACK
}

/// How long since the last input, where the system says so to the moment.
/// Blocking.
fn idle() -> Option<Duration> {
    static WATCHER: OnceLock<Mutex<Box<dyn Watcher>>> = OnceLock::new();
    let watcher = WATCHER.get_or_init(|| Mutex::new(jatayu_focus::detect()));
    let mut watcher = watcher.lock().unwrap_or_else(|e| e.into_inner());
    // The others are told only once somebody has been idle for a while.
    let exact = matches!(
        watcher.backend(),
        Backend::Gnome | Backend::X11 | Backend::MacOs | Backend::Windows
    );
    if exact { watcher.idle().ok() } else { None }
}

// ---- what they have said here -----------------------------------------------

/// When the person last answered or asked something at this computer -- a yes
/// on a card or in a window, a message sent, the talk key -- and no lent screen
/// has used it yet.
static ANSWERED: Mutex<Option<Instant>> = Mutex::new(None);

/// The person has just answered or asked, here. Not counted while the hand
/// moves: that press may be its own.
pub(crate) fn answered_here() {
    if !acting() {
        *ANSWERED.lock().unwrap_or_else(|e| e.into_inner()) = Some(Instant::now());
    }
}

/// When something was last typed here for them: what they dictated, or asked to
/// have written. Kept apart from [`ANSWERED`]: it is no answer, so a lent screen
/// is not given on the strength of it.
static TYPED: Mutex<Option<Instant>> = Mutex::new(None);

/// What they said has just been typed here. The keys were Jatayu's and no sign
/// of the mouse being taken back.
pub(crate) fn typed_here() {
    *TYPED.lock().unwrap_or_else(|e| e.into_inner()) = Some(Instant::now());
}

/// Use up their last answer here, and say whether it excuses what they touched
/// since the hand last moved at `moved`.
fn take_answer(moved: Option<Instant>) -> bool {
    excuses(ANSWERED.lock().unwrap_or_else(|e| e.into_inner()).take(), moved)
}

/// An answer excuses a touch when it came after the hand's last move.
fn excuses(answered: Option<Instant>, moved: Option<Instant>) -> bool {
    answered.is_some_and(|at| moved.is_none_or(|moved| at > moved))
}

// ---- its own windows -------------------------------------------------------

/// How long after the hand's last move an answer is still taken for its own.
const ACTING_FOR: Duration = Duration::from_millis(400);

#[derive(Default)]
struct Acting {
    moving: u32,
    ended: Option<Instant>,
}

static ACTING: Mutex<Acting> = Mutex::new(Acting { moving: 0, ended: None });

/// Whether the hand is moving, or only just stopped: an answer to one of the
/// assistant's own questions that arrives now may be the assistant's own
/// click, and is not one.
pub(crate) fn acting() -> bool {
    let acting = ACTING.lock().unwrap_or_else(|e| e.into_inner());
    acting.moving > 0 || acting.ended.is_some_and(|at| at.elapsed() < ACTING_FOR)
}

/// Held while the hand moves, and let go even when the turn is cancelled
/// half way.
struct Moving;

impl Moving {
    fn begin() -> Self {
        ACTING.lock().unwrap_or_else(|e| e.into_inner()).moving += 1;
        Self
    }
}

impl Drop for Moving {
    fn drop(&mut self) {
        let mut acting = ACTING.lock().unwrap_or_else(|e| e.into_inner());
        acting.moving = acting.moving.saturating_sub(1);
        acting.ended = Some(Instant::now());
    }
}

// ---- the picture -------------------------------------------------------------

/// The rectangle all the monitors fit in.
fn whole_of(shots: &[Shot]) -> Option<Place> {
    let mut places = shots.iter().map(|s| s.place);
    let first = places.next()?;
    let (mut left, mut top) = (first.x, first.y);
    let (mut right, mut bottom) = (first.x + first.width, first.y + first.height);
    for p in places {
        left = left.min(p.x);
        top = top.min(p.y);
        right = right.max(p.x + p.width);
        bottom = bottom.max(p.y + p.height);
    }
    let whole = Place { x: left, y: top, width: right - left, height: bottom - top };
    (whole.width >= 1.0 && whole.height >= 1.0).then_some(whole)
}

/// The desktop, or `area` of it, as one JPEG in base64 and its size. No
/// larger than [`LONGEST_SIDE`], and no larger than the sharpest monitor
/// makes it.
fn picture_of(shots: &[Shot], area: Option<Area>) -> Result<(String, u32, u32), String> {
    let whole = whole_of(shots).ok_or("There is no screen to look at.")?;
    let part = area.map_or(whole, |a| part_of(whole, a));
    let scale = sharpest(shots).min(f64::from(LONGEST_SIDE) / part.width.max(part.height));
    jpeg_of(part_at(shots, part, scale))
}

/// How many pixels the sharpest monitor has to one of the desktop's units.
fn sharpest(shots: &[Shot]) -> f64 {
    shots
        .iter()
        .map(|s| f64::from(s.image.width()) / s.place.width.max(1.0))
        .fold(0.1_f64, f64::max)
}

/// `part` of the desktop, `scale` pixels to each of its units. What no monitor
/// shows is black.
fn part_at(shots: &[Shot], part: Place, scale: f64) -> RgbImage {
    let pixels = |units: f64| ((units * scale).round() as u32).max(1);
    let (width, height) = (pixels(part.width), pixels(part.height));
    let mut canvas = RgbaImage::new(width, height);
    for shot in shots {
        let Some(seen) = overlap(shot.place, part) else { continue };
        // What of this monitor is wanted, in its own pixels.
        let across = f64::from(shot.image.width()) / shot.place.width;
        let up = f64::from(shot.image.height()) / shot.place.height;
        let from = imageops::crop_imm(
            &shot.image,
            ((seen.x - shot.place.x) * across) as u32,
            ((seen.y - shot.place.y) * up) as u32,
            ((seen.width * across).round() as u32).max(1),
            ((seen.height * up).round() as u32).max(1),
        )
        .to_image();
        let sized = imageops::resize(
            &from,
            pixels(seen.width),
            pixels(seen.height),
            imageops::FilterType::Triangle,
        );
        imageops::replace(
            &mut canvas,
            &sized,
            ((seen.x - part.x) * scale).round() as i64,
            ((seen.y - part.y) * scale).round() as i64,
        );
    }
    image::DynamicImage::ImageRgba8(canvas).into_rgb8()
}

/// A window at `part` of the desktop, as sharp as its words need to be read,
/// and how many pixels that is to a unit.
pub(crate) fn window_at(shots: &[Shot], part: Place) -> (RgbImage, f64) {
    /// More is slower to read and no surer.
    const ENOUGH: f64 = 1.5;
    let scale = sharpest(shots).min(ENOUGH);
    (part_at(shots, part, scale), scale)
}

/// `picture` as a JPEG in base64, no longer than [`LONGEST_SIDE`], and its
/// size.
pub(crate) fn shown(picture: &RgbImage) -> Result<(String, u32, u32), String> {
    let longest = picture.width().max(picture.height());
    if longest <= LONGEST_SIDE {
        return jpeg_of(picture.clone());
    }
    let sized = |side: u32| (side * LONGEST_SIDE / longest).max(1);
    jpeg_of(imageops::resize(
        picture,
        sized(picture.width()),
        sized(picture.height()),
        imageops::FilterType::Triangle,
    ))
}

fn jpeg_of(rgb: RgbImage) -> Result<(String, u32, u32), String> {
    use base64::Engine;
    let (width, height) = rgb.dimensions();
    let mut jpeg = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 82)
        .encode_image(&rgb)
        .map_err(|e| format!("The picture of the screen couldn’t be made: {e}"))?;
    Ok((base64::engine::general_purpose::STANDARD.encode(&jpeg), width, height))
}

/// `area` of `whole`, kept inside it and never too small to be a picture.
fn part_of(whole: Place, area: Area) -> Place {
    let x = area.x.clamp(0.0, 0.98);
    let y = area.y.clamp(0.0, 0.98);
    let width = area.width.clamp(0.02, 1.0 - x);
    let height = area.height.clamp(0.02, 1.0 - y);
    Place {
        x: whole.x + x * whole.width,
        y: whole.y + y * whole.height,
        width: width * whole.width,
        height: height * whole.height,
    }
}

fn overlap(a: Place, b: Place) -> Option<Place> {
    let (x, y) = (a.x.max(b.x), a.y.max(b.y));
    let width = (a.x + a.width).min(b.x + b.width) - x;
    let height = (a.y + a.height).min(b.y + b.height) - y;
    (width > 0.0 && height > 0.0).then_some(Place { x, y, width, height })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_break_and_a_tab_are_keys_of_their_own() {
        assert_eq!(runs_of("one\r\ntwo\t\tthree"), ["one", "\n", "two", "\t", "\t", "three"]);
        assert_eq!(runs_of("café\n"), ["café", "\n"]);
        assert!(runs_of("").is_empty());
    }
    use base64::Engine;
    use image::Rgba;

    fn shot(x: f64, y: f64, width: f64, height: f64, scale: f64, colour: [u8; 4]) -> Shot {
        let image =
            RgbaImage::from_pixel((width * scale) as u32, (height * scale) as u32, Rgba(colour));
        Shot { place: Place { x, y, width, height }, image }
    }

    fn decoded(jpeg: &str) -> image::RgbImage {
        let bytes = base64::engine::general_purpose::STANDARD.decode(jpeg).unwrap();
        image::load_from_memory(&bytes).unwrap().into_rgb8()
    }

    #[test]
    fn two_monitors_are_one_picture_each_in_its_place() {
        // The second is to the left of the first, and twice as sharp.
        let shots = [
            shot(0.0, 0.0, 400.0, 300.0, 1.0, [250, 0, 0, 255]),
            shot(-400.0, 0.0, 400.0, 300.0, 2.0, [0, 0, 250, 255]),
        ];
        assert_eq!(
            whole_of(&shots),
            Some(Place { x: -400.0, y: 0.0, width: 800.0, height: 300.0 })
        );
        let (jpeg, width, height) = picture_of(&shots, None).unwrap();
        assert_eq!((width, height), (1568, 588), "as sharp as fits");
        let picture = decoded(&jpeg);
        let (left, right) = (picture.get_pixel(200, 300), picture.get_pixel(1300, 300));
        assert!(left[2] > 200 && left[0] < 50, "{left:?}");
        assert!(right[0] > 200 && right[2] < 50, "{right:?}");
    }

    #[test]
    fn a_part_is_shown_at_its_own_sharpness() {
        let shots = [shot(0.0, 0.0, 3840.0, 2160.0, 1.0, [9, 9, 9, 255])];
        let (_, width, height) = picture_of(&shots, None).unwrap();
        assert_eq!((width, height), (1568, 882));
        let quarter = Area { x: 0.5, y: 0.5, width: 0.25, height: 0.25 };
        let (_, width, height) = picture_of(&shots, Some(quarter)).unwrap();
        assert_eq!((width, height), (960, 540), "its own pixels, never blown up");
        let silly = Area { x: 2.0, y: -1.0, width: 9.0, height: 0.0 };
        assert!(picture_of(&shots, Some(silly)).is_ok());
    }

    #[test]
    fn nothing_to_look_at_is_said() {
        assert!(picture_of(&[], None).is_err());
    }

    #[test]
    fn input_after_the_hands_own_is_the_persons() {
        let ms = Duration::from_millis;
        assert!(!touched_since(ms(1000), ms(1000)), "the hand's own");
        assert!(!touched_since(ms(1000), ms(950)), "near enough to be its own");
        assert!(!touched_since(ms(1000), ms(60_000)), "its own does not count here");
        assert!(touched_since(ms(5000), ms(200)), "they moved the mouse just now");
    }

    #[test]
    fn only_an_answer_since_the_hand_last_moved_excuses_a_touch() {
        let moved = Instant::now();
        let later = moved + Duration::from_secs(1);
        assert!(excuses(Some(later), Some(moved)));
        assert!(excuses(Some(moved), None), "the hand has not moved");
        assert!(!excuses(Some(moved), Some(later)), "an answer from before");
        assert!(!excuses(None, Some(moved)), "none seen here");
        assert!(!excuses(None, None));
    }

    #[test]
    fn an_answer_during_a_move_is_not_the_persons() {
        let moving = Moving::begin();
        assert!(acting());
        drop(moving);
        assert!(acting(), "nor just after");
    }
}
