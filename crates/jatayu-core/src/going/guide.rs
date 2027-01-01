//! Check, take one step, check.
//!
//! Every way to get somewhere is the same three things: is this the window,
//! and may this be done from here; one step; is what should be seen there? A
//! step that cannot be checked is not taken, and one that failed is not tried
//! again. What may never happen, whatever the application does:
//!
//! - nothing is typed unless a field has just taken the keyboard, and it is
//!   the one this opened;
//! - Enter is never pressed on the way, so nothing is sent by mistake;
//! - only a line that says exactly the name is clicked;
//! - no shortcut is pressed from a field, but for an empty message box this
//!   put the keyboard in itself.
//!
//! No model is asked, and no application is known by name. What is done is
//! done by a [`World`], which also stops it, with an error, when the person
//! takes the mouse back or another window comes forward.

use std::future::Future;

use super::map::{AppMap, Key, List, Part, Spot};
use super::names::{as_written, candidates, in_title, is, is_app, plain, titled};
use super::{Arrived, Field, Going, Line, Rect, Standing, Went, Window, keys};

/// The screen, the mouse and the keyboard. Each thing done is done in the
/// window given and nowhere else: a world refuses when another is in front.
pub trait World: Send {
    /// Every open window but Jatayu's own, the one used last first.
    fn windows(&mut self) -> impl Future<Output = Result<Vec<Window>, String>> + Send;
    /// Bring a window to the front, with the keyboard.
    fn raise(&mut self, window: &Window) -> impl Future<Output = Result<(), String>> + Send;
    /// Where the keyboard is, in `window`.
    fn field(&mut self, window: &Window) -> impl Future<Output = Field> + Send;
    /// The words in a window.
    fn read(&mut self, window: &Window) -> impl Future<Output = Result<Vec<Line>, String>> + Send;
    fn click(
        &mut self,
        window: &Window,
        at: (f32, f32),
    ) -> impl Future<Output = Result<(), String>> + Send;
    fn press(
        &mut self,
        window: &Window,
        keys: &[String],
    ) -> impl Future<Output = Result<(), String>> + Send;
    fn write(
        &mut self,
        window: &Window,
        text: &str,
    ) -> impl Future<Output = Result<(), String>> + Send;
    /// Whether the person has used the mouse or keyboard since this last did.
    fn touched(&mut self) -> impl Future<Output = bool> + Send;
    fn wait(&mut self, ms: u64) -> impl Future<Output = ()> + Send;
}

/// Between one look and the next while something is waited for, and how many
/// looks that is: a field takes the keyboard in well under a second or not at
/// all, and a chat can take a few to open.
const BEAT: u64 = 60;
const FIELD_BEATS: usize = 20;
const LOOKS: usize = 8;
const BETWEEN_LOOKS: u64 = 220;

/// How far the cursor has to be from where it was to be in another field.
const ELSEWHERE: f32 = 10.0;

/// How far down a window the name of what is open in it can be, when nothing
/// more is known of where it is.
const TOP: f32 = 150.0;

/// How many names are offered at once, and how many places are kept to go
/// back to.
const OFFERED: usize = 5;
const KEPT: usize = 20;

/// A place, and what shows that it is still the one in front.
#[derive(Debug, Clone)]
struct Place {
    at: Arrived,
    window: Window,
    /// Where the keyboard was left.
    cursor: Option<Rect>,
}

/// Goes places, and remembers where it has been.
#[derive(Debug, Default)]
pub struct Guide {
    been: Vec<Place>,
    /// The last place it went to.
    here: Option<Place>,
    /// The window that was in front when it was asked to go somewhere, and what
    /// was open in it.
    began: Option<String>,
    passed: Option<Place>,
    /// The name it was looking up, for when it is stopped half way.
    looking: Option<Looking>,
}

/// A name that is being looked up, and where that is written.
#[derive(Debug, Clone)]
struct Looking {
    name: String,
    window: String,
    cursor: Rect,
}

/// What came of opening something to type in.
enum Opened {
    /// A field that did not have the keyboard before has it, here.
    Field(Option<Rect>),
    /// The system does not say enough of its fields to tell one from another.
    Untold,
    Nothing,
}

/// Whether the keyboard came to be where it was wanted.
enum Reached {
    There,
    /// It is in a field, and nothing says that it is this one.
    Unsure,
    No,
}

/// What a step came to when it did not get there.
enum Stop {
    /// An answer to give instead.
    Went(Went),
    /// It went wrong, or may not be done: in words for the person.
    Failed(String),
}

impl From<String> for Stop {
    fn from(why: String) -> Self {
        Stop::Failed(why)
    }
}

type Step<T> = Result<T, Stop>;

fn failed<T>(why: impl Into<String>) -> Step<T> {
    Err(Stop::Failed(why.into()))
}

impl Guide {
    /// Go there. `maps` is what is known of each application, and learns from
    /// this what worked and what did not.
    pub async fn go<W: World>(
        &mut self,
        world: &mut W,
        maps: &mut [AppMap],
        going: &Going,
    ) -> Result<Went, String> {
        if *going == Going::Back {
            return self.back(world, maps).await;
        }
        let from = self.elsewhere(world).await;
        let arrived = match going {
            Going::Window { app } => self.window(world, app).await,
            Going::Pick { app, name, list, nth } => {
                self.pick(world, maps, app.as_deref(), name, list.as_deref(), *nth).await
            }
            Going::Land { app, part } => self.land(world, maps, app.as_deref(), part).await,
            Going::Step { app, list, back } => {
                self.step(world, maps, app.as_deref(), list.as_deref(), *back).await
            }
            Going::Back => unreachable!("answered above"),
        };
        match arrived {
            Ok(place) => {
                let at = place.at.clone();
                self.arrive(place, from);
                Ok(Went::There { at })
            }
            Err(Stop::Went(went)) => Ok(went),
            Err(Stop::Failed(why)) => Err(why),
        }
    }

    /// The window they are in, when it is another than it last went to: they
    /// went there themselves, and it is where "back" leads.
    async fn elsewhere<W: World>(&mut self, world: &mut W) -> Option<Place> {
        (self.began, self.passed) = (None, None);
        let window = world.windows().await.ok()?.into_iter().find(|w| w.front)?;
        self.began = Some(window.id.clone());
        if self.here.as_ref().is_some_and(|here| here.window.id == window.id) {
            return None;
        }
        let at = Arrived { app: window.app.clone(), sure: true, ..Arrived::default() };
        Some(Place { at, window, cursor: None })
    }

    /// `place` is where it is now, having gone there `from` a window it had not
    /// gone to itself.
    fn arrive(&mut self, place: Place, from: Option<Place>) {
        let last = self.here.replace(place);
        for before in last.into_iter().chain(from).chain(self.passed.take()) {
            self.remember(before);
        }
    }

    /// Note what is open in `window`, where something else is about to be. Where
    /// they were in that window, they may have opened it themselves, and it is
    /// where "back" leads.
    fn pass(&mut self, window: &Window, open: Option<String>) {
        let open = open.filter(|_| self.began.as_ref() == Some(&window.id));
        self.passed = open.map(|name| {
            let (app, name) = (window.app.clone(), Some(name));
            let at = Arrived { app, name, sure: true, ..Arrived::default() };
            Place { at, window: window.clone(), cursor: None }
        });
    }

    /// Keep a place to go back to, unless it is the one it is at.
    fn remember(&mut self, before: Place) {
        let same = self.here.as_ref().is_some_and(|here| {
            here.window.id == before.window.id
                && (before.at.name.is_none() || here.at.name == before.at.name)
        });
        if same {
            return;
        }
        // The same window with more known of it takes the place of that.
        let less = |last: &mut Place| {
            last.window.id == before.window.id
                && (last.at.name.is_none() || last.at.name == before.at.name)
        };
        self.been.pop_if(less);
        self.been.push(before);
        let over = self.been.len().saturating_sub(KEPT);
        self.been.drain(..over);
    }

    // ---- windows -----------------------------------------------------------

    /// The window to do something in: the application's, brought forward, or
    /// the one in front.
    async fn target<W: World>(&self, world: &mut W, app: Option<&str>) -> Step<Window> {
        let windows = world.windows().await?;
        let window = match app {
            Some(app) => windows.iter().find(|w| is_app(&w.app, app)),
            None => windows.first(),
        };
        let Some(window) = window else {
            return Err(Stop::Went(Went::NotOpen { open: open(&windows) }));
        };
        forward(world, window).await
    }

    async fn window<W: World>(&self, world: &mut W, app: &str) -> Step<Place> {
        let windows = world.windows().await?;
        let of_app: Vec<&Window> = windows.iter().filter(|w| is_app(&w.app, app)).collect();
        let window = match of_app.as_slice() {
            // Said again, it is the other window of it that is wanted.
            [first, second, ..] if first.front => *second,
            [first, ..] => *first,
            [] => {
                let named: Vec<&Window> =
                    windows.iter().filter(|w| titled(&w.title, app)).collect();
                match named.as_slice() {
                    [only] => *only,
                    _ => {
                        let titles = windows.iter().map(|w| w.title.as_str());
                        let names = candidates(titles, app, OFFERED);
                        return Err(Stop::Went(if names.is_empty() {
                            Went::NotOpen { open: open(&windows) }
                        } else {
                            Went::Which { app: String::new(), names, same: false }
                        }));
                    }
                }
            }
        };
        let window = forward(world, window).await?;
        Ok(place(world, window, None, None, true).await)
    }

    // ---- picking -------------------------------------------------------------

    async fn pick<W: World>(
        &mut self,
        world: &mut W,
        maps: &mut [AppMap],
        app: Option<&str>,
        name: &str,
        list: Option<&str>,
        nth: Option<u8>,
    ) -> Step<Place> {
        let windows = world.windows().await?;
        let titled = windows
            .iter()
            .find(|w| app.is_none_or(|app| is_app(&w.app, app)) && titled(&w.title, name));
        let window = match titled {
            Some(window) => forward(world, window).await?,
            None => self.target(world, app).await?,
        };
        self.pick_in(world, maps, window, name, list, nth).await
    }

    /// [`pick`](Self::pick), in `window`, which is in front.
    async fn pick_in<W: World>(
        &mut self,
        world: &mut W,
        maps: &mut [AppMap],
        window: Window,
        name: &str,
        list: Option<&str>,
        nth: Option<u8>,
    ) -> Step<Place> {
        // One whose title says so is there already, and needs no leave.
        if let Some(name) = in_title(&window.title, name).map(str::to_string) {
            return self.settle(world, known(maps, &window), window, &name, true).await;
        }
        let Some(map) = known(maps, &window) else { return first_time(&window) };
        let size = (window.place.width, window.place.height);
        let before = self.tidied(world, &window).await?;
        if let Some(open) = heading(&before, map, size).filter(|h| is(&h.text, name)) {
            let name = as_written(&open.text, name);
            return self.settle(world, Some(map), window, &name, true).await;
        }

        self.pass(&window, open_name(&window, map, &before));

        // On show in its list.
        let list = map.list(list).cloned();
        let strip = list.as_ref().and_then(|l| l.strip);
        let shown: Vec<&Line> = before
            .iter()
            .filter(|l| strip.is_some_and(|s| s.holds(&l.at, size.0)) && is(&l.text, name))
            .collect();
        if let [only] = shown.as_slice() {
            world.click(&window, only.at.middle()).await?;
            let name = as_written(&only.text, name);
            let sure = self.shows(world, &window, map, &name, &before).await?;
            return self.settle(world, Some(map), window, &name, sure).await;
        }

        let Some(list) = list else {
            return failed(format!("I don\u{2019}t know where the names are in {}.", window.app));
        };
        let was = self.field(world, map, &window).await;
        let opened = match was {
            Field::Unknown => None,
            was => match self.open(world, &window, map, &list, was, &before).await {
                Ok(opened) => Some(opened),
                Err(_) if !map.tells => None,
                Err(stop) => return Err(stop),
            },
        };
        let Some((cursor, key)) = opened else {
            // Nothing is typed where it cannot be told where it would go.
            let rows = before.iter().filter(|l| strip.is_some_and(|s| s.holds(&l.at, size.0)));
            let names = candidates(rows.map(|l| l.text.as_str()), name, OFFERED);
            if names.is_empty() {
                return failed(format!(
                    "{} doesn\u{2019}t say where the keyboard is, so I can only go to names I can \
                     see in it, and I can\u{2019}t see {name}.",
                    window.app
                ));
            }
            return Err(Stop::Went(Went::Which { app: window.app, names, same: false }));
        };

        // Looked up.
        self.looking = cursor.map(|cursor| {
            let (name, window) = (name.to_string(), window.id.clone());
            Looking { name, window, cursor }
        });
        world.write(&window, name).await?;
        let row = self.row(world, &window, &before, cursor, name, nth).await;
        let row = match row {
            Ok(row) => row,
            Err(stop) => {
                self.close(world, &window, cursor).await;
                return Err(stop);
            }
        };
        world.click(&window, row.at.middle()).await?;
        self.looking = None;
        let name = &as_written(&row.text, name);
        let sure = self.shows(world, &window, map, name, &before).await?;
        if let Some(key) = key.filter(|key| sure && !key.proved) {
            map.prove(&key.keys);
        }
        self.settle(world, Some(map), window, name, sure).await
    }

    /// Open what a name is looked up in, by its shortcut where that may be
    /// pressed and by clicking otherwise, and say where its cursor is. The
    /// shortcut is returned when it did it.
    async fn open<W: World>(
        &self,
        world: &mut W,
        window: &Window,
        map: &mut AppMap,
        list: &List,
        was: Field,
        before: &[Line],
    ) -> Step<(Option<Rect>, Option<Key>)> {
        let (finder, key) = (&list.finder, &list.key);
        if let Some(key) =
            key.as_ref().filter(|k| k.allowed && self.may_press(was, window, map, before))
        {
            world.press(window, &key.keys).await?;
            match self.new_field(world, window, map, was).await {
                Opened::Field(cursor) => return Ok((cursor, Some(key.clone()))),
                Opened::Untold => return failed(untold(window)),
                Opened::Nothing => map.drop_key(&key.keys),
            }
        }
        let size = (window.place.width, window.place.height);
        let Some(finder) = finder else {
            return match key {
                Some(key) if !key.allowed => Err(not_allowed(window, key)),
                Some(key) => failed(format!(
                    "{} can\u{2019}t be pressed from where the keyboard is in {}, and I don\u{2019}t \
                     know what to click instead.",
                    keys::written(&key.keys),
                    window.app
                )),
                None => {
                    failed(format!("I don\u{2019}t know how to look a name up in {}.", window.app))
                }
            };
        };
        // What a shortcut did may have moved things.
        let lines = if key.is_some() { world.read(window).await? } else { before.to_vec() };
        let Some(at) = finder.find(&lines, size) else { return failed(gone(window)) };
        world.click(window, at).await?;
        match self.new_field(world, window, map, was).await {
            Opened::Field(cursor) => Ok((cursor, None)),
            Opened::Untold => failed(untold(window)),
            Opened::Nothing => failed(format!(
                "I clicked where {} looks names up and nothing to type in opened, so I typed \
                 nothing.",
                window.app
            )),
        }
    }

    /// Wait for a field to take the keyboard that did not have it at `was`.
    async fn new_field<W: World>(
        &self,
        world: &mut W,
        window: &Window,
        map: &mut AppMap,
        was: Field,
    ) -> Opened {
        let mut untold = false;
        for _ in 0..FIELD_BEATS {
            world.wait(BEAT).await;
            let now = self.field(world, map, window).await;
            match another_field(was, now) {
                Some(true) => return Opened::Field(anchor(now)),
                Some(false) => {}
                None => untold = true,
            }
        }
        if untold { Opened::Untold } else { Opened::Nothing }
    }

    /// Wait for the keyboard to be at `spot`, or in another field than at `was`,
    /// after that was clicked.
    async fn reach<W: World>(
        &self,
        world: &mut W,
        window: &Window,
        map: &mut AppMap,
        (spot, lines): (&Spot, &[Line]),
        was: Field,
    ) -> Reached {
        let size = (window.place.width, window.place.height);
        let mut typing = false;
        for _ in 0..FIELD_BEATS {
            world.wait(BEAT).await;
            let now = self.field(world, map, window).await;
            if at_spot(now, spot, lines, size) || another_field(was, now) == Some(true) {
                return Reached::There;
            }
            typing = matches!(now, Field::Text { .. });
        }
        if typing { Reached::Unsure } else { Reached::No }
    }

    /// The row to click for `name`, once it is there, among what was not in
    /// the window `before` it was looked up.
    async fn row<W: World>(
        &self,
        world: &mut W,
        window: &Window,
        before: &[Line],
        cursor: Option<Rect>,
        name: &str,
        nth: Option<u8>,
    ) -> Step<Line> {
        let mut last: Vec<Line> = Vec::new();
        for look in 1..=LOOKS {
            world.wait(BETWEEN_LOOKS).await;
            let mut rows = world.read(window).await?;
            rows.retain(|l| !before.iter().any(|b| same_line(b, l)));
            own_text_out(&mut rows, cursor, name);
            // A list fills in as it is found, so what is there has to be
            // there twice, and nothing is a while in coming.
            let steady =
                rows.len() == last.len() && rows.iter().zip(&last).all(|(a, b)| same_line(a, b));
            last = rows;
            if look > 1 && steady && (last.iter().any(|l| is(&l.text, name)) || look > LOOKS / 2) {
                break;
            }
        }
        let exact: Vec<&Line> = last.iter().filter(|l| is(&l.text, name)).collect();
        match (exact.as_slice(), nth) {
            ([only], _) => Ok((*only).clone()),
            ([], _) => {
                let names = candidates(last.iter().map(|l| l.text.as_str()), name, OFFERED);
                if names.is_empty() {
                    return failed(format!("{} has nothing called {name}.", window.app));
                }
                Err(Stop::Went(Went::Which { app: window.app.clone(), names, same: false }))
            }
            (several, Some(nth)) if (1..=several.len()).contains(&usize::from(nth)) => {
                Ok(several[usize::from(nth) - 1].clone())
            }
            (several, _) => {
                let names = several.iter().map(|row| whole_row(row, &last)).collect();
                Err(Stop::Went(Went::Which { app: window.app.clone(), names, same: true }))
            }
        }
    }

    /// What is in the window, once what it was looking a name up in when it was
    /// stopped is closed, if that is still there with the name in it. What that
    /// lists would be taken for what had been in the window all along.
    async fn tidied<W: World>(&mut self, world: &mut W, window: &Window) -> Step<Vec<Line>> {
        let lines = world.read(window).await?;
        let Some(left) = self.looking.take().filter(|left| left.window == window.id) else {
            return Ok(lines);
        };
        // The cursor is at the end of it, and is read as a letter more.
        let (y, name) = (left.cursor.middle().1, plain(&left.name));
        let there = lines
            .iter()
            .any(|l| (l.at.middle().1 - y).abs() < ELSEWHERE && plain(&l.text).contains(&name));
        if !there {
            return Ok(lines);
        }
        self.close(world, window, Some(left.cursor)).await;
        world.wait(BETWEEN_LOOKS).await;
        Ok(world.read(window).await?)
    }

    /// Close what was opened to look a name up, if it is still that which has
    /// the keyboard.
    async fn close<W: World>(&self, world: &mut W, window: &Window, cursor: Option<Rect>) {
        let now = world.field(window).await;
        let same = match (anchor(now), cursor) {
            (Some(now), Some(was)) => (now.middle().1 - was.middle().1).abs() < ELSEWHERE,
            _ => matches!(now, Field::Text { .. }),
        };
        if same {
            // Whatever it says: there is an answer to give already.
            let _ = world.press(window, &["escape".to_string()]).await;
        }
    }

    /// Whether the window comes to say that `name` is what is open in it: in
    /// its title, or at the top of it where that was not written `before`.
    async fn shows<W: World>(
        &self,
        world: &mut W,
        window: &Window,
        map: &AppMap,
        name: &str,
        before: &[Line],
    ) -> Step<bool> {
        let size = (window.place.width, window.place.height);
        for _ in 0..LOOKS {
            world.wait(BETWEEN_LOOKS).await;
            let windows = world.windows().await?;
            let Some(now) = windows.iter().find(|w| w.front && w.id == window.id) else {
                return failed("Another window came to the front.");
            };
            if titled(&now.title, name) {
                return Ok(true);
            }
            let lines = world.read(window).await?;
            let there = match heading(&lines, map, size) {
                Some(line) => is(&line.text, name),
                None => lines.iter().any(|l| {
                    l.at.y < TOP && is(&l.text, name) && !before.iter().any(|b| same_line(b, l))
                }),
            };
            if there {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Leave the keyboard where people write in this application, once `name`
    /// is open.
    async fn settle<W: World>(
        &self,
        world: &mut W,
        map: Option<&mut AppMap>,
        window: Window,
        name: &str,
        sure: bool,
    ) -> Step<Place> {
        let Some(map) = map else {
            return Ok(place(world, window, Some(name), None, sure).await);
        };
        let Some(main) = map.main().cloned() else {
            return Ok(place(world, window, Some(name), None, sure).await);
        };
        let Some(spot) = &main.spot else {
            return Ok(place(world, window, Some(name), None, sure).await);
        };
        let size = (window.place.width, window.place.height);
        // Most put the keyboard there themselves, a moment after they open.
        let mut was = Field::Unknown;
        for _ in 0..4 {
            world.wait(BEAT).await;
            was = self.field(world, map, &window).await;
            if at_spot(was, spot, &[], size) {
                return Ok(place(world, window, Some(name), Some(&main.name), sure).await);
            }
        }
        let lines = world.read(&window).await?;
        if let Some(at) = spot.find(&lines, size) {
            world.click(&window, at).await?;
            let reached = self.reach(world, &window, map, (spot, &lines), was).await;
            if matches!(reached, Reached::There) {
                return Ok(place(world, window, Some(name), Some(&main.name), sure).await);
            }
        }
        // In some field, and not known to be that one: nothing is to be sent
        // from it unasked.
        let mut place = place(world, window, Some(name), None, sure).await;
        place.at.sure &= !place.at.typing;
        Ok(place)
    }

    // ---- landing -------------------------------------------------------------

    async fn land<W: World>(
        &self,
        world: &mut W,
        maps: &mut [AppMap],
        app: Option<&str>,
        said: &str,
    ) -> Step<Place> {
        let window = self.target(world, app).await?;
        // "The terminal" is a part of some windows and a window of its own
        // beside others.
        let part = known(maps, &window).and_then(|map| map.part(said));
        if app.is_none() && part.is_none() {
            let windows = world.windows().await?;
            if windows.iter().any(|w| is_app(&w.app, said)) {
                return self.window(world, said).await;
            }
        }
        let Some(map) = known(maps, &window) else { return first_time(&window) };
        let size = (window.place.width, window.place.height);
        let lines = world.read(&window).await?;
        let mut was = self.field(world, map, &window).await;
        let name = open_name(&window, map, &lines);
        let Some(part) = map.part(said).cloned() else {
            // Not a part anybody was told of, but it may say its name.
            let named: Vec<&Line> = lines.iter().filter(|l| is(&l.text, said)).collect();
            let [only] = named.as_slice() else {
                return failed(format!("I can\u{2019}t see one {said} in {}.", window.app));
            };
            world.click(&window, only.at.middle()).await?;
            return match self.new_field(world, &window, map, was).await {
                Opened::Field(_) => {
                    Ok(place(world, window, name.as_deref(), Some(said), true).await)
                }
                Opened::Untold | Opened::Nothing => failed(format!(
                    "I clicked {said} in {}, and the keyboard is in no new field.",
                    window.app
                )),
            };
        };
        let there = |field: Field| {
            part.spot.as_ref().is_some_and(|spot| at_spot(field, spot, &lines, size))
        };
        if there(was) {
            return Ok(place(world, window, name.as_deref(), Some(&part.name), true).await);
        }
        let mut led = None;
        if let Some(key) =
            part.key.as_ref().filter(|k| k.allowed && self.may_press(was, &window, map, &lines))
        {
            world.press(&window, &key.keys).await?;
            let opened = self.new_field(world, &window, map, was).await;
            // What the click is measured from now: where the key led, if anywhere.
            was = self.field(world, map, &window).await;
            if there(was) {
                map.prove(&key.keys);
                return Ok(place(world, window, name.as_deref(), Some(&part.name), true).await);
            }
            // In another field, it may be that part all the same: one as tall as
            // a terminal has its cursor anywhere.
            if matches!(opened, Opened::Nothing) {
                map.drop_key(&key.keys);
            } else {
                led = Some(&key.keys);
            }
        }
        let sure = self.click_part(world, map, &window, &part, was).await?;
        if let Some(keys) = led.filter(|_| sure) {
            // The click is where it is. By the fields' own rectangles, the key
            // led to that one or to another.
            match apart(was, self.field(world, map, &window).await) {
                Some(true) => map.drop_key(keys),
                Some(false) => map.prove(keys),
                None => {}
            }
        }
        Ok(place(world, window, name.as_deref(), Some(&part.name), sure).await)
    }

    /// Click where `part` is, and say whether the keyboard is surely in it.
    async fn click_part<W: World>(
        &self,
        world: &mut W,
        map: &mut AppMap,
        window: &Window,
        part: &Part,
        was: Field,
    ) -> Step<bool> {
        let size = (window.place.width, window.place.height);
        let lines = world.read(window).await?;
        let Some(spot) = &part.spot else { return failed(gone(window)) };
        let Some(at) = spot.find(&lines, size) else { return failed(gone(window)) };
        world.click(window, at).await?;
        if was == Field::Unknown {
            return Ok(false);
        }
        match self.reach(world, window, map, (spot, &lines), was).await {
            Reached::There => Ok(true),
            Reached::Unsure => Ok(false),
            Reached::No if !map.tells => Ok(false),
            Reached::No => failed(format!(
                "I clicked where the {} is in {}, and the keyboard is in no field.",
                part.name, window.app
            )),
        }
    }

    // ---- stepping ------------------------------------------------------------

    async fn step<W: World>(
        &mut self,
        world: &mut W,
        maps: &mut [AppMap],
        app: Option<&str>,
        list: Option<&str>,
        back: bool,
    ) -> Step<Place> {
        let window = self.target(world, app).await?;
        let Some(map) = known(maps, &window) else { return first_time(&window) };
        let way = if back { "previous" } else { "next" };
        let found = map.stepping(list, if back { |l| &l.previous } else { |l| &l.next });
        let what = list.or(found.map(|l| l.of.as_str())).unwrap_or("one").to_string();
        let keys = found.and_then(|l| {
            let (there, and_back) =
                if back { (&l.previous, &l.next) } else { (&l.next, &l.previous) };
            Some((there.clone()?, and_back.clone()))
        });
        let Some((key, opposite)) = keys else {
            return failed(format!("I know no shortcut for the {way} {what} in {}.", window.app));
        };
        if !key.allowed {
            return Err(not_allowed(&window, &key));
        }
        // That the name changes is not enough to know it by: archiving something
        // does that too. Going there and back again is, so there has to be a way
        // back before it is first pressed.
        let and_back = match opposite {
            Some(opposite) if !opposite.allowed && !key.proved => {
                return Err(not_allowed(&window, &opposite));
            }
            None if !key.proved => {
                let other = if back { "next" } else { "previous" };
                return failed(format!(
                    "I know {} for the {way} {what} in {}, and no shortcut for the {other} one to \
                     check it by. Tell me that one too.",
                    keys::written(&key.keys),
                    window.app
                ));
            }
            opposite => opposite,
        };
        let before = self.tidied(world, &window).await?;
        let was = self.field(world, map, &window).await;
        if !self.may_press(was, &window, map, &before) {
            return failed(format!(
                "The keyboard is in something in {}, so I didn\u{2019}t press {} there.",
                window.app,
                keys::written(&key.keys)
            ));
        }
        let Some(from) = open_name(&window, map, &before) else {
            return failed(format!(
                "I can\u{2019}t read which {what} is open in {}, so I couldn\u{2019}t tell whether \
                 it changed.",
                window.app
            ));
        };
        self.pass(&window, Some(from.clone()));
        world.press(&window, &key.keys).await?;
        let known = (!key.proved).then_some(before.as_slice());
        let Some(to) = self.another(world, &window, map, &from, known).await? else {
            if key.proved {
                return failed(format!(
                    "I pressed {} in {} and it stayed where it was. This may be the last {what} \
                     there is that way.",
                    keys::written(&key.keys),
                    window.app
                ));
            }
            map.drop_key(&key.keys);
            return failed(format!(
                "I pressed {} in {} and nothing says it went to the {way} {what}, so I won\u{2019}t \
                 use it again.",
                keys::written(&key.keys),
                window.app
            ));
        };
        if let Some(opposite) = and_back.filter(|_| !key.proved) {
            world.press(&window, &opposite.keys).await?;
            let returned = self.another(world, &window, map, &to, known).await?;
            if returned.as_deref().is_none_or(|name| !is(name, &from)) {
                map.drop_key(&key.keys);
                map.drop_key(&opposite.keys);
                return failed(format!(
                    "{} and {} didn\u{2019}t lead there and back in {}, so I won\u{2019}t use them \
                     again.",
                    keys::written(&key.keys),
                    keys::written(&opposite.keys),
                    window.app
                ));
            }
            map.prove(&key.keys);
            map.prove(&opposite.keys);
            world.press(&window, &key.keys).await?;
            if self.another(world, &window, map, &from, known).await?.is_none() {
                return failed(format!("It stayed where it was in {}.", window.app));
            }
        }
        self.settle(world, Some(map), window, &to, true).await
    }

    /// Wait for the window to say that something else is open than `from`, and
    /// say what: something that was written in the window `before`, in its list,
    /// where the key that was pressed has still to be seen to work.
    async fn another<W: World>(
        &self,
        world: &mut W,
        window: &Window,
        map: &AppMap,
        from: &str,
        before: Option<&[Line]>,
    ) -> Step<Option<String>> {
        for _ in 0..LOOKS {
            world.wait(BETWEEN_LOOKS).await;
            let lines = world.read(window).await?;
            if let Some(now) = open_name(window, map, &lines)
                && !is(&now, from)
                && before.is_none_or(|before| before.iter().any(|l| is(&l.text, &now)))
            {
                return Ok(Some(now));
            }
        }
        Ok(None)
    }

    // ---- back ------------------------------------------------------------------

    async fn back<W: World>(&mut self, world: &mut W, maps: &mut [AppMap]) -> Result<Went, String> {
        // From a window they went to themselves, the last place is the one
        // before this.
        let from = self.elsewhere(world).await;
        if from.is_some()
            && let Some(here) = self.here.take()
        {
            self.been.push(here);
        }
        while let Some(before) = self.been.pop() {
            let windows = world.windows().await?;
            let Some(window) = windows.iter().find(|w| w.id == before.window.id) else {
                continue;
            };
            let window = forward(world, window).await.map_err(said)?;
            let gone = match &before.at.name {
                // In that window, whatever another of the same application has
                // open.
                Some(name) => self.pick_in(world, maps, window, name, None, None).await,
                None => Ok(place(world, window, None, None, true).await),
            };
            return match gone {
                Ok(place) => {
                    let at = place.at.clone();
                    // Back again is to where this was asked from.
                    self.arrive(place, from);
                    Ok(Went::There { at })
                }
                Err(Stop::Went(went)) => Ok(went),
                Err(Stop::Failed(why)) => Err(why),
            };
        }
        Err("There is nowhere to go back to.".into())
    }

    // ---- where it is -------------------------------------------------------------

    /// What is in front now, and whether it is still the last place arrived at.
    pub async fn standing<W: World>(
        &self,
        world: &mut W,
        maps: &mut [AppMap],
    ) -> Result<Standing, String> {
        let windows = world.windows().await?;
        let touched = world.touched().await;
        let Some(window) = windows.iter().find(|w| w.front) else {
            return Ok(Standing { touched, at: self.at(), ..Standing::default() });
        };
        let map = known(maps, window);
        // Read only where there is something to make of it.
        let lines = match map {
            Some(_) => world.read(window).await?,
            None => Vec::new(),
        };
        let open = map.as_deref().and_then(|map| open_name(window, map, &lines));
        let here = self.here.as_ref().filter(|here| here.window.id == window.id);
        let mut still = here.is_some();
        if let Some(name) = here.and_then(|here| here.at.name.as_deref()) {
            still = titled(&window.title, name)
                || match &open {
                    Some(open) => is(open, name),
                    None => lines.iter().any(|l| l.at.y < TOP && is(&l.text, name)),
                };
        }
        if let Some(here) = here.filter(|here| still && here.at.typing) {
            let now = world.field(window).await;
            still = match (anchor(now), here.cursor) {
                // Text makes a field grow, and moves the cursor along it.
                (Some(now), Some(was)) => (now.middle().1 - was.middle().1).abs() < GROWN,
                _ => matches!(now, Field::Text { .. }),
            };
        }
        let front = if window.title.is_empty() {
            window.app.clone()
        } else {
            format!("{} ({})", window.app, window.title)
        };
        Ok(Standing {
            front: Some(front),
            window: Some(window.id.clone()),
            app: Some(window.app.clone()),
            open,
            at: self.at(),
            still,
            touched,
        })
    }

    fn at(&self) -> Option<Arrived> {
        self.here.as_ref().map(|here| here.at.clone())
    }

    /// Press Enter in the window that was asked about, and say whether what was
    /// written there has gone. `None` when that cannot be told.
    pub async fn send<W: World>(
        &mut self,
        world: &mut W,
        maps: &mut [AppMap],
        window: &str,
    ) -> Result<Option<bool>, String> {
        let windows = world.windows().await?;
        let Some(window) = windows.iter().find(|w| w.id == window) else {
            return Err("The window to send in has been closed.".into());
        };
        // The answer may have been given on a card, which has the keyboard now.
        if windows.iter().any(|w| w.front && w.id != window.id) {
            return Err("Another window came to the front, so I sent nothing.".into());
        }
        let window = &forward(world, window).await.map_err(said)?;
        // The keyboard is a moment coming back from that card.
        let mut field = world.field(window).await;
        for _ in 0..FIELD_BEATS {
            if field != Field::None {
                break;
            }
            world.wait(BEAT).await;
            field = world.field(window).await;
        }
        match field {
            Field::Secret => return Err("That is a field for a password.".into()),
            Field::None => return Err("The keyboard is in no field there.".into()),
            _ => {}
        }
        let spot = known(maps, window).and_then(|m| m.main()).and_then(|p| p.spot.clone());
        let spot = spot.filter(|spot| spot.words.is_some());
        let size = (window.place.width, window.place.height);
        let empty = match &spot {
            Some(spot) => spot.words_in(&world.read(window).await?, size).is_some(),
            None => false,
        };
        if empty {
            return Err("There is nothing written there to send.".into());
        }
        world.press(window, &["enter".to_string()]).await?;
        let Some(spot) = spot else { return Ok(None) };
        for _ in 0..LOOKS / 2 {
            world.wait(BETWEEN_LOOKS).await;
            // It has been pressed: that the window can no longer be read says
            // nothing of what was sent, and is no reason to press it again.
            let Ok(lines) = world.read(window).await else { return Ok(None) };
            if spot.words_in(&lines, size).is_some() {
                return Ok(Some(true));
            }
        }
        Ok(Some(false))
    }

    // ---- the keyboard --------------------------------------------------------------

    /// Where the keyboard is, and whether this application is one that tells.
    async fn field<W: World>(&self, world: &mut W, map: &mut AppMap, window: &Window) -> Field {
        let field = world.field(window).await;
        map.tells |= matches!(field, Field::Text { .. } | Field::Secret);
        field
    }

    /// Whether a shortcut may be pressed from `field`: from no field, or from
    /// the message box this put the keyboard in, while that is empty and says
    /// so. A terminal is a field, and so is one with a draft in it. That it is in
    /// none is believed only of an application that has said otherwise before.
    fn may_press(&self, field: Field, window: &Window, map: &AppMap, lines: &[Line]) -> bool {
        match field {
            Field::None => map.tells,
            Field::Text { .. } => {
                let size = (window.place.width, window.place.height);
                let put = self.here.as_ref().is_some_and(|here| {
                    here.window.id == window.id && here.at.part.is_some() && here.at.typing
                });
                put && map.main().and_then(|main| main.spot.as_ref()).is_some_and(|spot| {
                    at_spot(field, spot, lines, size) && spot.words_in(lines, size).is_some()
                })
            }
            _ => false,
        }
    }
}

/// Where the keyboard is, as nearly as the system says: its cursor, or the field
/// that is in.
fn anchor(field: Field) -> Option<Rect> {
    match field {
        Field::Text { cursor, at } => cursor.or(at),
        _ => None,
    }
}

/// Whether the keyboard is in another field `now` than at `was`. `None` when it
/// is in one and nothing tells the two apart.
fn another_field(was: Field, now: Field) -> Option<bool> {
    let Field::Text { cursor, at } = now else { return Some(false) };
    let (cursor_was, at_was) = match was {
        Field::None | Field::Secret => return Some(true),
        Field::Unknown => return None,
        Field::Text { cursor, at } => (cursor, at),
    };
    // By the field itself, where that is known: a click in the one that has the
    // keyboard already moves its cursor too.
    if at_was.is_some() && at.is_some() {
        return apart(was, now);
    }
    let ((x, y), (to_x, to_y)) = (cursor_was?.middle(), cursor?.middle());
    Some(far(x, to_x) || far(y, to_y))
}

fn far(a: f32, b: f32) -> bool {
    (a - b).abs() > ELSEWHERE
}

/// Whether two fields are not the same one, by their own rectangles. `None`
/// where those are not known.
fn apart(was: Field, now: Field) -> Option<bool> {
    let (Field::Text { at: Some(a), .. }, Field::Text { at: Some(b), .. }) = (was, now) else {
        return None;
    };
    // One that grew, or that a panel beside it made narrower, keeps an edge each
    // way.
    let across = far(a.x, b.x) && far(a.x + a.width, b.x + b.width);
    let down = far(a.y, b.y) && far(a.y + a.height, b.y + b.height);
    Some(across || down)
}

/// Whether the keyboard is in the field at `spot`: its cursor is beside it, or
/// it is inside the field.
fn at_spot(field: Field, spot: &Spot, lines: &[Line], size: (f32, f32)) -> bool {
    let Field::Text { cursor, at } = field else { return false };
    let beside = cursor.is_some_and(|cursor| spot.is_at(&cursor, lines, size));
    beside
        || at.zip(spot.find(lines, size)).is_some_and(|(at, (x, y))| {
            (at.x..=at.x + at.width).contains(&x) && (at.y..=at.y + at.height).contains(&y)
        })
}

fn untold(window: &Window) -> String {
    format!(
        "I opened where {} looks names up, and it doesn\u{2019}t say whether the keyboard is in it, \
         so I typed nothing.",
        window.app
    )
}

/// How far down a field the cursor can have gone with what was dictated.
const GROWN: f32 = 160.0;

fn open(windows: &[Window]) -> Vec<String> {
    let mut apps: Vec<String> = Vec::new();
    for window in windows {
        if !window.app.is_empty() && !apps.contains(&window.app) {
            apps.push(window.app.clone());
        }
    }
    apps
}

/// What is known of the application `window` is of, once its window has been
/// looked at.
fn known<'a>(maps: &'a mut [AppMap], window: &Window) -> Option<&'a mut AppMap> {
    maps.iter_mut().find(|m| m.id == window.app_id && m.looked)
}

fn first_time<T>(window: &Window) -> Step<T> {
    Err(Stop::Went(Went::FirstTime { app: window.app.clone() }))
}

fn not_allowed(window: &Window, key: &Key) -> Stop {
    Stop::Went(Went::NotAllowed {
        app: window.app.clone(),
        key: keys::written(&key.keys),
        from: key.from.clone(),
    })
}

fn gone(window: &Window) -> String {
    format!(
        "{} doesn\u{2019}t look as it did when I learned it. I\u{2019}d have to look at its window \
         again.",
        window.app
    )
}

fn said(stop: Stop) -> String {
    match stop {
        Stop::Failed(why) => why,
        Stop::Went(_) => "It couldn\u{2019}t be gone back to.".into(),
    }
}

/// Bring `window` to the front and wait until it is there, for somebody who
/// knows which one they mean.
pub async fn bring<W: World>(world: &mut W, window: &Window) -> Result<Window, String> {
    forward(world, window).await.map_err(said)
}

/// Bring `window` to the front and wait until it is there.
async fn forward<W: World>(world: &mut W, window: &Window) -> Step<Window> {
    if window.front {
        return Ok(window.clone());
    }
    world.raise(window).await?;
    for _ in 0..FIELD_BEATS {
        let now = world.windows().await?;
        if let Some(front) = now.into_iter().find(|w| w.front && w.id == window.id) {
            return Ok(front);
        }
        world.wait(BEAT).await;
    }
    failed(format!("{} didn\u{2019}t come to the front.", window.app))
}

async fn place<W: World>(
    world: &mut W,
    window: Window,
    name: Option<&str>,
    part: Option<&str>,
    sure: bool,
) -> Place {
    let field = world.field(&window).await;
    let (typing, cursor) = (matches!(field, Field::Text { .. }), anchor(field));
    let at = Arrived {
        app: window.app.clone(),
        name: name.map(str::to_string),
        part: part.map(str::to_string),
        sure,
        typing,
    };
    Place { at, window, cursor }
}

/// The line at the top that says what is open, where the map knows it.
fn heading<'a>(lines: &'a [Line], map: &AppMap, size: (f32, f32)) -> Option<&'a Line> {
    let (x, y) = map.heading.as_ref()?.find(lines, size)?;
    lines
        .iter()
        .filter(|l| {
            (l.at.middle().1 - y).abs() < l.at.height.max(16.0)
                && l.at.x - 40.0 < x
                && x < l.at.x + l.at.width.max(160.0)
        })
        .min_by(|a, b| {
            let far = |l: &Line| (l.at.middle().1 - y).abs() + (l.at.middle().0 - x).abs() / 8.0;
            far(a).total_cmp(&far(b))
        })
}

/// What is open in the window, by its own account.
fn open_name(window: &Window, map: &AppMap, lines: &[Line]) -> Option<String> {
    let size = (window.place.width, window.place.height);
    heading(lines, map, size).map(|line| line.text.clone())
}

/// The same words in the same place.
fn same_line(a: &Line, b: &Line) -> bool {
    let ((x, y), (to_x, to_y)) = (a.at.middle(), b.at.middle());
    (x - to_x).abs() < 6.0
        && (y - to_y).abs() < 6.0
        && super::names::plain(&a.text) == super::names::plain(&b.text)
}

/// Take what was just typed out of what is read: the line the cursor is on,
/// or, where the cursor is not known, the first that says it.
fn own_text_out(rows: &mut Vec<Line>, cursor: Option<Rect>, name: &str) {
    match cursor {
        Some(cursor) => {
            let (_, y) = cursor.middle();
            rows.retain(|l| (l.at.middle().1 - y).abs() > l.at.height.max(cursor.height) * 0.6);
        }
        None => {
            let first = rows
                .iter()
                .enumerate()
                .filter(|(_, l)| is(&l.text, name))
                .min_by(|a, b| a.1.at.y.total_cmp(&b.1.at.y))
                .map(|(at, _)| at);
            if let Some(first) = first {
                rows.remove(first);
            }
        }
    }
}

/// A row with what stands beside it, to tell two of a name apart by.
fn whole_row(row: &Line, lines: &[Line]) -> String {
    let (_, y) = row.at.middle();
    let beside = lines.iter().filter(|l| {
        l.at.x > row.at.x && (l.at.middle().1 - y).abs() < row.at.height * 0.5 && l.text != row.text
    });
    let beside: Vec<&str> = beside.map(|l| l.text.as_str()).collect();
    if beside.is_empty() { row.text.clone() } else { format!("{}, {}", row.text, beside.join(" ")) }
}
