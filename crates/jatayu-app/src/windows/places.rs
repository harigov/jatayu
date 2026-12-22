//! Where each window was, for every arrangement of monitors it has been used
//! with, and where that puts it now. Plain functions over rectangles, tested
//! without a screen; `super::keep` asks the desktop and writes the file.
//!
//! A place is kept *per arrangement* ([`Layout`]): a laptop at a desk with two
//! monitors and the same laptop on a train are two answers to "where does Todo
//! go", and undocking must not lose the first. The desktop itself shoves
//! windows onto what is left when a monitor goes, which would otherwise be
//! remembered as somebody's choice.
//!
//! With an arrangement never seen before, the last place used is carried over:
//! to the same monitor if it can be told, wherever it now is, and otherwise to
//! the primary one, always somewhere it can be reached.
//!
//! Positions are in the desktop's own units: physical pixels on Windows and
//! X11, points on a Mac, and GNOME Shell's coordinates under Wayland. They are
//! never compared across the four, being one machine's.

use std::collections::{BTreeMap, HashMap};

use serde::{Deserialize, Serialize};

use crate::panel::place::{Area, Screen};

/// The arrangements remembered for one window. More than the desks anybody
/// works at, and a bound on the file.
const MAX_LAYOUTS: usize = 8;

/// How much of a window's top edge has to be on a monitor for it to be taken
/// hold of and moved.
const GRIP: f64 = 80.0;
/// How tall that edge is: the interface's top bar.
const BAR: f64 = 40.0;

/// The file: which apps were open in windows of their own, and where every
/// window was.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Kept {
    /// The apps with a window of their own, in the order they were opened.
    pub open: Vec<String>,
    /// By window label, the arrangement used last first.
    pub places: BTreeMap<String, Vec<Place>>,
}

/// One window in one arrangement of monitors.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Place {
    /// Absent where the desktop will not say where anything is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layout: Option<Layout>,
    /// The size of what is in the window, in logical pixels.
    pub width: f64,
    pub height: f64,
    #[serde(default)]
    pub maximized: bool,
    /// Where it is when it is not maximised.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<At>,
}

/// Where a window is, and the monitor that is a place on.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct At {
    pub frame: Bounds,
    /// The monitor most of it was on.
    pub monitor: Bounds,
    /// That monitor's scale, to carry the place to one with another.
    pub scale: f64,
}

/// A rectangle, whole: what is compared from one run to the next.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Bounds {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

impl Bounds {
    fn area(self) -> Area {
        Area {
            x: f64::from(self.x),
            y: f64::from(self.y),
            width: f64::from(self.width),
            height: f64::from(self.height),
        }
    }

    fn of(area: Area) -> Bounds {
        let whole = |n: f64| n.round() as i32;
        Bounds {
            x: whole(area.x),
            y: whole(area.y),
            width: whole(area.width),
            height: whole(area.height),
        }
    }
}

/// An arrangement of monitors: where each is and how big, in no order that
/// depends on which was plugged in first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Layout(Vec<Bounds>);

/// The monitors there are now.
#[derive(Debug, Clone, PartialEq)]
pub struct Monitors {
    pub screens: Vec<Screen>,
    /// Which of them is the primary.
    pub primary: usize,
}

impl Monitors {
    pub fn layout(&self) -> Option<Layout> {
        let mut all: Vec<Bounds> = self.screens.iter().map(|s| Bounds::of(s.bounds)).collect();
        all.sort_unstable();
        (!all.is_empty()).then_some(Layout(all))
    }

    /// The monitor most of `frame` is on.
    fn holding(&self, frame: Area) -> Option<&Screen> {
        self.screens
            .iter()
            .map(|screen| (screen, screen.bounds.shared(&frame)))
            .filter(|(_, shared)| *shared > 0.0)
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(screen, _)| screen)
    }

    /// The monitor that was at `was`: the one there now of the same size, or
    /// the only one of that size if it has been moved about. Two alike with
    /// neither where it was cannot be told apart.
    fn again(&self, was: Bounds) -> Option<&Screen> {
        let same = self.screens.iter().find(|s| Bounds::of(s.bounds) == was);
        same.or_else(|| {
            let mut alike = self.screens.iter().filter(|s| {
                let now = Bounds::of(s.bounds);
                (now.width, now.height) == (was.width, was.height)
            });
            let only = alike.next()?;
            alike.next().is_none().then_some(only)
        })
    }

    fn primary(&self) -> Option<&Screen> {
        self.screens.get(self.primary).or_else(|| self.screens.first())
    }

    /// Whether a window at `frame` can be taken by its top edge and moved.
    fn in_reach(&self, frame: Area) -> bool {
        let bar = Area { height: BAR.min(frame.height), ..frame };
        self.screens.iter().any(|screen| {
            let across = screen.bounds.shared(&bar) / bar.height.max(1.0);
            // Not the sliver left when it was pushed up past the top.
            bar.y >= screen.bounds.y - 1.0 && across >= GRIP.min(bar.width)
        })
    }
}

/// A window as it is now.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Seen {
    /// Its frame, where the desktop says.
    pub frame: Option<Bounds>,
    /// The size of what is in it, in logical pixels.
    pub width: f64,
    pub height: f64,
    pub maximized: bool,
}

/// Where to put a window, and how big to make it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Put {
    /// Its top left corner; absent where nothing is known of it.
    pub at: Option<(i32, i32)>,
    /// The scale of the monitor that is on.
    pub scale: f64,
    pub width: f64,
    pub height: f64,
    pub maximized: bool,
}

impl Kept {
    /// Write down that the window `label` is as `seen`. True if that is news.
    ///
    /// A maximised window's own size and corner say nothing about where it
    /// goes back to, so the ones it had before are kept, on the monitor it has
    /// been maximised on.
    ///
    /// Nor does a window the desktop can say nothing of, such as one that has
    /// been opened and not drawn yet: that one is still going where it was.
    pub fn saw(&mut self, label: &str, seen: Seen, monitors: &Monitors) -> bool {
        let layout = monitors.layout();
        let places = self.places.entry(label.to_string()).or_default();
        let index = places.iter().position(|p| p.layout == layout);
        let before = index.map(|i| &places[i]);
        let place = if seen.maximized {
            // Never seen any other way here: what it was elsewhere will do.
            let last = before.or_else(|| places.first());
            Place {
                layout,
                width: last.map_or(seen.width, |p| p.width),
                height: last.map_or(seen.height, |p| p.height),
                maximized: true,
                at: maximized_at(last.and_then(|p| p.at), seen.frame, monitors),
            }
        } else {
            let at = seen.frame.and_then(|frame| {
                let screen = monitors.holding(frame.area())?;
                Some(At { frame, monitor: Bounds::of(screen.bounds), scale: screen.scale })
            });
            let at = at.or(before.and_then(|p| p.at));
            Place { layout, width: seen.width, height: seen.height, maximized: false, at }
        };
        if index == Some(0) && places[0] == place {
            return false;
        }
        if let Some(index) = index {
            places.remove(index);
        }
        places.insert(0, place);
        places.truncate(MAX_LAYOUTS);
        true
    }

    /// Where the window `label` goes with the monitors there are now, if it
    /// has ever been seen.
    pub fn put(&self, label: &str, monitors: &Monitors) -> Option<Put> {
        let places = self.places.get(label)?;
        let layout = monitors.layout();
        let place = places
            .iter()
            .find(|p| p.layout == layout)
            .or_else(|| places.iter().find(|p| p.at.is_some()))
            .or_else(|| places.first())?;
        let sensible = |n: f64| n.is_finite() && n >= 1.0;
        if !sensible(place.width) || !sensible(place.height) {
            return None;
        }
        let as_is = Put {
            at: None,
            scale: 1.0,
            width: place.width,
            height: place.height,
            maximized: place.maximized,
        };
        let Some(at) = place.at else { return Some(as_is) };
        let Some((frame, scale)) = fit(at, monitors) else { return Some(as_is) };
        // Made smaller for a smaller monitor, and by as much inside.
        let fitted = |logical: f64, was: i32, now: f64| {
            let was = f64::from(was.max(1)) / at.scale * scale;
            if now < was - 1.0 { logical * now / was } else { logical }
        };
        Some(Put {
            at: Some((frame.x.round() as i32, frame.y.round() as i32)),
            scale,
            width: fitted(place.width, at.frame.width, frame.width),
            height: fitted(place.height, at.frame.height, frame.height),
            maximized: place.maximized,
        })
    }

    /// Whether a window at `frame`, maximised or not, is not where it was kept
    /// with these monitors. Not so of one with no place among them.
    fn is_elsewhere(
        &self,
        label: &str,
        layout: &Layout,
        (frame, maximized): (Bounds, bool),
        monitors: &Monitors,
    ) -> bool {
        let places = self.places.get(label).into_iter().flatten();
        let Some(place) = places.into_iter().find(|p| p.layout.as_ref() == Some(layout)) else {
            return false;
        };
        let Some(at) = place.at else { return false };
        let there = if maximized {
            let on = monitors.holding(frame.area()).map(|s| Bounds::of(s.bounds));
            on == Some(at.monitor)
        } else {
            frame == at.frame
        };
        !(there && maximized == place.maximized)
    }

    /// Write down that `section` has a window of its own, or no longer has.
    /// True if that is news.
    pub fn set_open(&mut self, section: &str, open: bool) -> bool {
        let there = self.open.iter().any(|s| s == section);
        if there == open {
            return false;
        }
        if open {
            self.open.push(section.to_string());
        } else {
            self.open.retain(|s| s != section);
        }
        true
    }
}

/// The windows that are where the desktop put them and not where the person
/// did: their places are not written over the ones that are kept.
///
/// A monitor plugged in again finds every window on the one that was left, a
/// desktop too busy to be asked opens them where it likes, and neither is a
/// change of mind. So a window that is somewhere other than its place when it
/// is first seen, or first seen with these monitors, is left out until it moves.
#[derive(Debug, Default)]
pub struct Strays(HashMap<String, Known>);

/// A window as it was when last seen.
#[derive(Debug)]
struct Known {
    layout: Layout,
    /// Where it was found, if that was not its place, and if it was maximised.
    stray: Option<(Bounds, bool)>,
}

impl Strays {
    /// Whether the window `label`, now as `seen`, is one of them.
    pub fn has(&mut self, kept: &Kept, label: &str, seen: &Seen, monitors: &Monitors) -> bool {
        // Not on any monitor is not drawn yet, or not known.
        let on_one = |frame: &Bounds| monitors.holding(frame.area()).is_some();
        let (Some(layout), Some(frame)) = (monitors.layout(), seen.frame.filter(on_one)) else {
            return false;
        };
        let now = (frame, seen.maximized);
        let stray = match self.0.get(label) {
            Some(known) if known.layout == layout => known.stray.filter(|was| *was == now),
            _ => kept.is_elsewhere(label, &layout, now, monitors).then_some(now),
        };
        self.0.insert(label.to_string(), Known { layout, stray });
        stray.is_some()
    }

    /// Forget the windows that are gone: the next of that name is another.
    pub fn keep_only(&mut self, there: impl Fn(&str) -> bool) {
        self.0.retain(|label, _| there(label));
    }
}

/// Where a window maximised as `frame` goes back to: where it was, `before`,
/// carried to the monitor it is maximised on now.
fn maximized_at(before: Option<At>, frame: Option<Bounds>, monitors: &Monitors) -> Option<At> {
    let Some(screen) = frame.and_then(|frame| monitors.holding(frame.area())) else {
        return before;
    };
    let monitor = Bounds::of(screen.bounds);
    match before {
        Some(at) if at.monitor == monitor => Some(at),
        Some(at) => Some(At { frame: Bounds::of(carry(at, screen)), monitor, scale: screen.scale }),
        None => Some(At { frame: Bounds::of(screen.work), monitor, scale: screen.scale }),
    }
}

/// The frame `at` is with these monitors, and the scale of the one it is on.
fn fit(at: At, monitors: &Monitors) -> Option<(Area, f64)> {
    if !(at.scale.is_finite() && at.scale > 0.0) {
        return None;
    }
    let screen = monitors.again(at.monitor);
    if let Some(screen) = screen
        && Bounds::of(screen.bounds) == at.monitor
        && screen.scale == at.scale
        && monitors.in_reach(at.frame.area())
    {
        // Exactly where it was left, over an edge if that is where.
        return Some((at.frame.area(), screen.scale));
    }
    let screen = screen.or_else(|| monitors.primary())?;
    Some((carry(at, screen), screen.scale))
}

/// The frame `at`, as far into `screen` as it was into its own monitor and
/// the same size to look at, kept inside the work area.
fn carry(at: At, screen: &Screen) -> Area {
    let (frame, was, work) = (at.frame.area(), at.monitor.area(), screen.work);
    let ratio = screen.scale / at.scale;
    let width = (frame.width * ratio).min(work.width);
    let height = (frame.height * ratio).min(work.height);
    let x = screen.bounds.x + (frame.x - was.x) * ratio;
    let y = screen.bounds.y + (frame.y - was.y) * ratio;
    Area {
        x: x.min(work.x + work.width - width).max(work.x),
        y: y.min(work.y + work.height - height).max(work.y),
        width,
        height,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screen(x: i32, y: i32, width: u32, height: u32, scale: f64) -> Screen {
        // A bar across the top of each, as GNOME's.
        Screen::new((x, y, width, height), (x, y + 32, width, height - 32), scale)
    }

    fn monitors(screens: &[Screen]) -> Monitors {
        Monitors { screens: screens.to_vec(), primary: 0 }
    }

    fn laptop() -> Screen {
        screen(0, 0, 1920, 1200, 1.0)
    }

    fn desk() -> Monitors {
        monitors(&[laptop(), screen(1920, 0, 2560, 1440, 1.0)])
    }

    fn seen(x: i32, y: i32, width: i32, height: i32) -> Seen {
        Seen {
            frame: Some(Bounds { x, y, width, height }),
            width: f64::from(width),
            height: f64::from(height),
            maximized: false,
        }
    }

    #[test]
    fn a_window_not_drawn_yet_keeps_its_place() {
        let mut kept = Kept::default();
        kept.saw("app-todo", seen(2000, 100, 900, 700), &desk());
        for frame in [None, Some(Bounds { x: 0, y: 0, width: 0, height: 0 })] {
            let undrawn = Seen { frame, ..seen(0, 0, 900, 700) };
            assert!(!kept.saw("app-todo", undrawn, &desk()), "nothing new is known of it");
            assert_eq!(corner(&kept, &desk()), Some((2000, 100)));
        }
    }

    fn corner(kept: &Kept, monitors: &Monitors) -> Option<(i32, i32)> {
        kept.put("app-todo", monitors).unwrap().at
    }

    #[test]
    fn a_window_goes_back_exactly_where_it_was_on_the_second_monitor() {
        let mut kept = Kept::default();
        assert!(kept.saw("app-todo", seen(2400, 300, 900, 700), &desk()));
        assert!(!kept.saw("app-todo", seen(2400, 300, 900, 700), &desk()), "no news");
        let put = kept.put("app-todo", &desk()).unwrap();
        assert_eq!(put.at, Some((2400, 300)));
        assert_eq!((put.width, put.height, put.maximized), (900.0, 700.0, false));
        assert_eq!(kept.put("app-notes", &desk()), None, "never seen");
    }

    #[test]
    fn hanging_over_an_edge_is_kept_as_long_as_it_can_be_taken_hold_of() {
        let mut kept = Kept::default();
        kept.saw("app-todo", seen(-500, 900, 900, 700), &desk());
        assert_eq!(corner(&kept, &desk()), Some((-500, 900)));
        // Forty pixels of it showing, at the far right.
        kept.saw("app-todo", seen(4440, 300, 900, 700), &desk());
        assert_eq!(corner(&kept, &desk()), Some((4480 - 900, 300)));
        // Its top bar above the top.
        kept.saw("app-todo", seen(100, -200, 900, 700), &desk());
        assert_eq!(corner(&kept, &desk()), Some((100, 32)));
    }

    #[test]
    fn undocking_moves_it_where_it_can_be_seen_and_docking_puts_it_back() {
        let mut kept = Kept::default();
        kept.saw("app-todo", seen(2400, 300, 900, 700), &desk());
        let train = monitors(&[laptop()]);
        assert_eq!(corner(&kept, &train), Some((480, 300)), "as far in as it was over there");
        // The desktop put it somewhere, and there it was used.
        kept.saw("app-todo", seen(10, 40, 900, 700), &train);
        assert_eq!(corner(&kept, &train), Some((10, 40)));
        assert_eq!(corner(&kept, &desk()), Some((2400, 300)), "the desk's own place");
    }

    /// What a look does: written down, unless the desktop put it there.
    fn look(kept: &mut Kept, strays: &mut Strays, now: Seen, monitors: &Monitors) {
        if !strays.has(kept, "app-todo", &now, monitors) {
            kept.saw("app-todo", now, monitors);
        }
    }

    #[test]
    fn docking_with_the_app_running_does_not_lose_the_desks_place() {
        let (mut kept, mut strays) = (Kept::default(), Strays::default());
        let train = monitors(&[laptop()]);
        look(&mut kept, &mut strays, seen(2400, 300, 900, 700), &desk());
        // Undocked: the desktop shoves it over, and there it is moved.
        look(&mut kept, &mut strays, seen(10, 40, 900, 700), &train);
        look(&mut kept, &mut strays, seen(50, 60, 900, 700), &train);
        // Docked again, and left where it was, however often it is looked at.
        for _ in 0..3 {
            look(&mut kept, &mut strays, seen(50, 60, 900, 700), &desk());
        }
        assert_eq!(corner(&kept, &desk()), Some((2400, 300)));
        assert_eq!(corner(&kept, &train), Some((50, 60)));
        // Moved by hand, which is a place like any other.
        look(&mut kept, &mut strays, seen(2000, 90, 900, 700), &desk());
        look(&mut kept, &mut strays, seen(50, 60, 900, 700), &desk());
        assert_eq!(corner(&kept, &desk()), Some((50, 60)));
    }

    #[test]
    fn opened_somewhere_else_by_the_desktop_it_keeps_its_place_until_moved() {
        let mut kept = Kept::default();
        kept.saw("app-todo", seen(2400, 300, 900, 700), &desk());
        // The next start, by a desktop that was too busy to be asked.
        let mut strays = Strays::default();
        let undrawn = Seen { width: 900.0, height: 700.0, ..seen(0, 0, 0, 0) };
        look(&mut kept, &mut strays, undrawn, &desk());
        look(&mut kept, &mut strays, seen(350, 116, 900, 700), &desk());
        assert_eq!(corner(&kept, &desk()), Some((2400, 300)));
        // Closed and opened again is another window.
        strays.keep_only(|label| label != "app-todo");
        look(&mut kept, &mut strays, seen(350, 116, 900, 700), &desk());
        assert_eq!(corner(&kept, &desk()), Some((2400, 300)));
        look(&mut kept, &mut strays, seen(360, 116, 900, 700), &desk());
        assert_eq!(corner(&kept, &desk()), Some((360, 116)));
    }

    #[test]
    fn a_maximised_window_is_in_its_place_on_its_own_monitor() {
        let mut kept = Kept::default();
        kept.saw("app-todo", seen(2400, 300, 900, 700), &desk());
        let full = |x, y, w, h| Seen { maximized: true, ..seen(x, y, w, h) };
        kept.saw("app-todo", full(1920, 32, 2560, 1408), &desk());
        let has = |now: Seen| Strays::default().has(&kept, "app-todo", &now, &desk());
        assert!(!has(full(1920, 32, 2560, 1408)));
        assert!(has(full(0, 32, 1920, 1168)), "on the other one");
        assert!(has(seen(2400, 300, 900, 700)), "not maximised yet");
    }

    #[test]
    fn a_monitor_moved_to_the_other_side_takes_its_windows_with_it() {
        let mut kept = Kept::default();
        kept.saw("app-todo", seen(2400, 300, 900, 700), &desk());
        let moved = monitors(&[laptop(), screen(-2560, 0, 2560, 1440, 1.0)]);
        assert_eq!(corner(&kept, &moved), Some((-2560 + 480, 300)));
    }

    #[test]
    fn two_monitors_alike_are_told_apart_by_where_they_are() {
        let pair = monitors(&[screen(0, 0, 2560, 1440, 1.0), screen(2560, 0, 2560, 1440, 1.0)]);
        let mut kept = Kept::default();
        kept.saw("app-todo", seen(2700, 200, 900, 700), &pair);
        assert_eq!(corner(&kept, &pair), Some((2700, 200)));
        // Neither where it was: the primary, rather than a guess.
        let other =
            monitors(&[screen(0, 100, 2560, 1440, 1.0), screen(2560, 100, 2560, 1440, 1.0)]);
        assert_eq!(corner(&kept, &other), Some((140, 300)));
    }

    #[test]
    fn too_big_for_the_monitor_left_is_made_to_fit() {
        let mut kept = Kept::default();
        kept.saw("app-todo", seen(1950, 50, 2400, 1300), &desk());
        let put = kept.put("app-todo", &monitors(&[laptop()])).unwrap();
        assert_eq!(put.at, Some((0, 32)));
        assert_eq!((put.width, put.height), (1920.0, 1168.0));
    }

    #[test]
    fn a_monitor_of_another_scale_shows_it_the_same_size() {
        let sharp = monitors(&[laptop(), screen(1920, 0, 3840, 2160, 2.0)]);
        let mut kept = Kept::default();
        let two = Seen { width: 900.0, height: 700.0, ..seen(2320, 200, 1800, 1400) };
        kept.saw("app-todo", two, &sharp);
        let there = kept.put("app-todo", &sharp).unwrap();
        assert_eq!((there.at, there.scale, there.width), (Some((2320, 200)), 2.0, 900.0));
        let put = kept.put("app-todo", &monitors(&[laptop()])).unwrap();
        assert_eq!((put.at, put.scale), (Some((200, 100)), 1.0));
        assert_eq!((put.width, put.height), (900.0, 700.0), "logical, so unchanged");
    }

    #[test]
    fn maximised_remembers_where_it_goes_back_to_and_on_which_monitor() {
        let mut kept = Kept::default();
        kept.saw("app-todo", seen(200, 100, 900, 700), &desk());
        let full = Seen { maximized: true, ..seen(1920, 32, 2560, 1408) };
        kept.saw("app-todo", full, &desk());
        let put = kept.put("app-todo", &desk()).unwrap();
        assert!(put.maximized);
        assert_eq!(put.at, Some((2120, 100)), "on the monitor it is maximised on");
        assert_eq!((put.width, put.height), (900.0, 700.0));
        // Seen for the first time already maximised.
        let mut kept = Kept::default();
        kept.saw("app-todo", full, &desk());
        assert_eq!(corner(&kept, &desk()), Some((1920, 32)));
    }

    #[test]
    fn a_desktop_that_says_nothing_of_places_still_keeps_the_size() {
        let nowhere = Monitors { screens: Vec::new(), primary: 0 };
        let mut kept = Kept::default();
        kept.saw("main", Seen { frame: None, ..seen(0, 0, 1000, 800) }, &nowhere);
        let put = kept.put("main", &nowhere).unwrap();
        assert_eq!((put.at, put.width, put.height), (None, 1000.0, 800.0));
        // And one that begins to -- the extension was installed -- has only
        // that to go by.
        assert_eq!(kept.put("main", &desk()).unwrap().at, None);
    }

    #[test]
    fn only_so_many_arrangements_are_kept_and_the_latest_are() {
        let mut kept = Kept::default();
        for n in 0..12 {
            let odd = monitors(&[screen(0, 0, 1900 + n, 1200, 1.0)]);
            kept.saw("main", seen(n as i32, 40, 900, 700), &odd);
        }
        assert_eq!(kept.places["main"].len(), MAX_LAYOUTS);
        assert_eq!(kept.places["main"][0].at.unwrap().frame.x, 11);
    }

    #[test]
    fn open_windows_keep_their_order() {
        let mut kept = Kept::default();
        assert!(kept.set_open("todo", true));
        assert!(kept.set_open("notes", true));
        assert!(!kept.set_open("todo", true));
        assert_eq!(kept.open, ["todo", "notes"]);
        assert!(kept.set_open("todo", false));
        assert!(!kept.set_open("todo", false));
        assert_eq!(kept.open, ["notes"]);
    }

    #[test]
    fn the_file_reads_back_and_a_bad_one_moves_nothing() {
        let mut kept = Kept::default();
        kept.set_open("todo", true);
        kept.saw("app-todo", seen(2400, 300, 900, 700), &desk());
        let json = serde_json::to_string(&kept).unwrap();
        assert_eq!(serde_json::from_str::<Kept>(&json).unwrap(), kept);
        assert_eq!(serde_json::from_str::<Kept>("{}").unwrap(), Kept::default());
        kept.places.get_mut("app-todo").unwrap()[0].width = -4.0;
        assert_eq!(kept.put("app-todo", &desk()), None);
    }
}
