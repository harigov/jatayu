//! The stack of cards, without an app.

use super::*;

/// How loud the microphone is for the card `id`, from 0 to 1.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PanelLevel<'a> {
    #[serde(borrow)]
    pub id: &'a str,
    pub level: f32,
}

/// The stack, for the life of the process.
#[derive(Default)]
pub struct Panels {
    /// The cards, and the clocks of those that go by themselves: under one
    /// lock, so a clock is never out of step with its card.
    stack: Mutex<Hub>,
    /// The last level sent on, whole per cents, so one that has not moved is
    /// not sent again. Kept apart from the stack: levels arrive twenty times a
    /// second and must not queue behind a renderer being told about a change.
    last_level: Mutex<Option<(String, u8)>>,
    /// The theme the main window shows, for the panel to be drawn in.
    theme: Mutex<Option<String>>,
}

/// What the stack's lock guards.
#[derive(Default)]
struct Hub {
    pub(super) cards: Vec<Panel>,
    pub(super) clocks: Clocks,
}

impl Panels {
    /// Change the cards. The clocks are brought in line with whatever `f`
    /// did before the lock is let go.
    pub(super) fn with<R>(&self, f: impl FnOnce(&mut Vec<Panel>) -> R) -> R {
        let mut hub = self.stack.lock().expect("panel lock");
        let out = f(&mut hub.cards);
        let Hub { cards, clocks } = &mut *hub;
        clocks.sync(cards, Instant::now());
        out
    }

    /// Look at the cards.
    pub(super) fn read<R>(&self, f: impl FnOnce(&[Panel]) -> R) -> R {
        f(&self.stack.lock().expect("panel lock").cards)
    }

    /// Whether a level of `step` per cent for the card `id` is worth sending:
    /// the card is up with a meter, and the meter is not already there.
    pub(super) fn heard(&self, id: &str, step: u8) -> bool {
        if !self.read(|stack| has_meter(stack, id)) {
            return false;
        }
        let mut last = self.last_level.lock().expect("panel level lock");
        if last.as_ref().is_some_and(|(sent, was)| sent == id && *was == step) {
            return false;
        }
        *last = Some((id.to_string(), step));
        true
    }

    /// Whatever is drawn is about to be told the whole stack, which may draw
    /// a meter afresh: the next level goes out even if it is the last again.
    pub(super) fn forget_level(&self) {
        self.last_level.lock().expect("panel level lock").take();
    }

    /// The card `id` is being read (`held`), or is not any more. True if that
    /// changes what the renderers are told: the card is up and has a clock
    /// that was not already so.
    pub(super) fn hold(&self, id: &str, held: bool, now: Instant) -> bool {
        let mut hub = self.stack.lock().expect("panel lock");
        if !hub.cards.iter().any(|p| p.id == id) {
            return false;
        }
        hub.clocks.hold(id, held, now)
    }

    /// Whether the card `id` is held.
    pub(super) fn held(&self, id: &str) -> bool {
        self.stack.lock().expect("panel lock").clocks.held.contains(id)
    }

    /// Let go of every hold. True if one was on a card with a clock.
    pub(super) fn release_holds(&self, now: Instant) -> bool {
        self.stack.lock().expect("panel lock").clocks.release_all(now)
    }

    /// The cards as the renderers are sent them, at `now`.
    pub(super) fn drawn(&self, now: Instant) -> Vec<Panel> {
        let hub = self.stack.lock().expect("panel lock");
        let mut cards = hub.cards.clone();
        for card in &mut cards {
            hub.clocks.fill(card, now);
        }
        cards
    }

    /// When the next clock runs out, of those counting.
    pub(super) fn next_deadline(&self) -> Option<Instant> {
        self.stack.lock().expect("panel lock").clocks.next()
    }

    /// The cards whose time is up at `now`, each with its expiry's action;
    /// each is told once.
    pub(super) fn due(&self, now: Instant) -> Vec<(String, String)> {
        self.stack.lock().expect("panel lock").clocks.due(now)
    }

    /// Whether the card `id` ran out of time and its owner, told, left it as
    /// it was.
    pub(super) fn ran_out(&self, id: &str) -> bool {
        self.stack.lock().expect("panel lock").clocks.ran_out(id)
    }

    /// Keep `theme`. True if it is not the one kept already.
    pub(super) fn set_theme(&self, theme: Option<String>) -> bool {
        let mut kept = self.theme.lock().expect("panel theme lock");
        if *kept == theme {
            return false;
        }
        *kept = theme;
        true
    }

    pub(super) fn theme(&self) -> Option<String> {
        self.theme.lock().expect("panel theme lock").clone()
    }
}

pub(super) fn panels(app: &AppHandle) -> tauri::State<'_, Panels> {
    app.state::<Panels>()
}

/// Whether this process is the panel's child ([`child`]), which only draws:
/// the app sends it the stack with the time already filled in, and keeps the
/// clocks itself.
pub(super) fn in_child() -> bool {
    platform::is_child()
}

// ---- the stack, without an app ----------------------------------------------
//
// The operations below are the whole of what the stack does. They are plain
// functions on a `Vec<Panel>`, and say whether they changed it, so what they
// promise -- order kept, nothing published when nothing changed -- is tested
// without a window or an `AppHandle`.

/// Put `panel` on the stack: at the bottom, or in place of the card with its
/// id, where that is. True if the stack is not what it was.
pub(super) fn put(stack: &mut Vec<Panel>, panel: Panel) -> bool {
    match stack.iter_mut().find(|p| p.id == panel.id) {
        Some(shown) if *shown == panel => false,
        Some(shown) => {
            *shown = panel;
            true
        }
        None => {
            stack.push(panel);
            true
        }
    }
}

/// Let `edit` alter the card `id`, where it is. `None` if it is not on the
/// stack; otherwise whether `edit` altered anything.
///
/// A card's id is what it is, so one `edit` rewrites is put back: two cards
/// with the same id would answer for each other's buttons.
pub(super) fn change(stack: &mut [Panel], id: &str, edit: impl FnOnce(&mut Panel)) -> Option<bool> {
    let shown = stack.iter_mut().find(|p| p.id == id)?;
    let before = shown.clone();
    edit(shown);
    shown.id.clear();
    shown.id.push_str(id);
    Some(*shown != before)
}

/// Take the card `id` off the stack. True if it was there.
pub(super) fn take(stack: &mut Vec<Panel>, id: &str) -> bool {
    let before = stack.len();
    stack.retain(|p| p.id != id);
    stack.len() != before
}

/// Take every card `owner` has off the stack. True if there were any.
pub(super) fn take_owner(stack: &mut Vec<Panel>, owner: Owner) -> bool {
    let before = stack.len();
    stack.retain(|p| p.owner != owner);
    stack.len() != before
}

/// Whether the stack has a card `id` with a meter.
fn has_meter(stack: &[Panel], id: &str) -> bool {
    stack.iter().any(|p| p.id == id && p.meter)
}

/// A card's buttons in the order they are drawn, left to right: as listed,
/// except that the primary one goes last, rightmost. Owners list the primary
/// first, as the most important; the page does the same (`ui/src/panel/
/// cards.ts`'s `drawnOrder`), and this is the rule written down where the
/// owners can test their cards against it.
#[allow(dead_code)]
pub fn drawn_order(actions: &[Action]) -> Vec<&Action> {
    let (primary, rest): (Vec<&Action>, Vec<&Action>) = actions.iter().partition(|a| a.primary);
    rest.into_iter().chain(primary).collect()
}

/// The cards a renderer draws: the first [`MAX_SHOWN`], top to bottom. The
/// page's rule (`ui/src/panel/cards.ts`'s `visible`), written down here for
/// the same reason as [`drawn_order`], and kept by the clocks: only a card
/// drawn counts down.
pub fn shown(stack: &[Panel]) -> &[Panel] {
    &stack[..stack.len().min(MAX_SHOWN)]
}

/// How many cards wait beyond [`shown`]: the "+N more".
#[allow(dead_code)]
pub fn hidden(stack: &[Panel]) -> usize {
    stack.len().saturating_sub(MAX_SHOWN)
}

/// A level as a whole number of per cents, the finest the meter shows. One
/// that is not a number is silence, as it is when it is below nothing.
pub(super) fn per_cent(level: f32) -> u8 {
    if level.is_nan() { 0 } else { (level.clamp(0.0, 1.0) * 100.0).round() as u8 }
}
