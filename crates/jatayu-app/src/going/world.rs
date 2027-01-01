//! The guide's world: this computer.

use std::collections::HashSet;
use std::time::{Duration, Instant};

use jatayu_core::going::{Field, Line, Rect, Window, World};
use jatayu_focus::senses;
use jatayu_models::reading::Reader;

use super::changed::{Read, read_again};
use super::sense;
use crate::screen::{self, Held, Place};

/// What is said when something else is in front than was meant.
pub(super) const ANOTHER: &str = "Another window came to the front, so I stopped.";

/// What is kept from one trip to the next.
#[derive(Default)]
pub(super) struct Memory {
    /// The window that was last read.
    seen: Option<(String, Read)>,
    /// When the hand last did something for a trip.
    acted: Option<Instant>,
    /// The applications whose fields have been asked about before. Some begin
    /// to tell of them only once somebody has asked.
    asked: HashSet<String>,
}

/// The computer, for one trip.
pub(super) struct Here<'a> {
    held: Held,
    memory: &'a mut Memory,
}

/// How long an application that has just been asked about its fields for the
/// first time is given to begin telling, and how often it is asked.
const TELLS: Duration = Duration::from_millis(250);
const ASKS: usize = 3;

impl<'a> Here<'a> {
    pub(super) fn new(held: Held, memory: &'a mut Memory) -> Self {
        Self { held, memory }
    }

    /// What the window that was last read looked like.
    pub(super) fn picture(&self) -> Result<(String, u32, u32), String> {
        let (_, read) = self.memory.seen.as_ref().ok_or("There is no picture of it.")?;
        screen::shown(&read.picture)
    }

    /// Where `window` is now: it has to be in front for anything to be done in
    /// it, since a click or a key goes to whatever is.
    async fn there(&self, window: &Window) -> Result<Place, String> {
        let open = sense(|s| s.windows()).await?;
        let now = open.into_iter().find(|w| w.front && w.id == window.id);
        now.map(|w| place(&w.at)).ok_or_else(|| ANOTHER.to_string())
    }

    fn acted(&mut self) {
        self.memory.acted = Some(Instant::now());
    }
}

impl World for Here<'_> {
    async fn windows(&mut self) -> Result<Vec<Window>, String> {
        let open = sense(|s| s.windows()).await?;
        Ok(open.into_iter().map(window).collect())
    }

    async fn raise(&mut self, window: &Window) -> Result<(), String> {
        let id = window.id.clone();
        sense(move |s| s.raise(&id)).await
    }

    async fn field(&mut self, window: &Window) -> Field {
        let first = self.memory.asked.insert(window.app_id.clone());
        let mut asks = if first { ASKS } else { 1 };
        loop {
            let field = sense(|s| s.field()).await.unwrap_or(senses::Field::Unknown);
            asks -= 1;
            if field != senses::Field::Unknown || asks == 0 {
                return in_window(field, window);
            }
            tokio::time::sleep(TELLS).await;
        }
    }

    async fn read(&mut self, window: &Window) -> Result<Vec<Line>, String> {
        let at = self.there(window).await?;
        if at.width < 1.0 || at.height < 1.0 {
            return Err(format!("{} doesn\u{2019}t say where its window is.", window.app));
        }
        let shots = self.held.shots().await?;
        let before = self.memory.seen.take().filter(|(id, _)| *id == window.id).map(|(_, r)| r);
        let (read, scale) = crate::desk::off_thread(move || {
            let reader = Reader::installed()
                .ok_or("What reads the words on the screen hasn\u{2019}t been downloaded yet.")?
                .map_err(|e| e.message)?;
            let (picture, scale) = screen::window_at(&shots, at);
            let read = read_again(before.as_ref(), picture, |p| reader.read(p));
            Ok((read.map_err(|e| e.message)?, scale))
        })
        .await?;
        let units = |pixels: f32| pixels / scale as f32;
        let lines = read
            .lines
            .iter()
            .map(|line| Line {
                text: line.text.clone(),
                at: Rect {
                    x: units(line.x),
                    y: units(line.y),
                    width: units(line.width),
                    height: units(line.height),
                },
            })
            .collect();
        self.memory.seen = Some((window.id.clone(), read));
        Ok(lines)
    }

    async fn click(&mut self, window: &Window, (x, y): (f32, f32)) -> Result<(), String> {
        let at = self.there(window).await?;
        let (x, y) = (f64::from(x), f64::from(y));
        if !(0.0..at.width).contains(&x) || !(0.0..at.height).contains(&y) {
            return Err(format!("That is outside {}\u{2019}s window.", window.app));
        }
        let done = self.held.click(at.x + x, at.y + y).await;
        self.acted();
        done
    }

    async fn press(&mut self, window: &Window, keys: &[String]) -> Result<(), String> {
        self.there(window).await?;
        let done = self.held.keys(keys).await;
        self.acted();
        done
    }

    async fn write(&mut self, window: &Window, text: &str) -> Result<(), String> {
        self.there(window).await?;
        // The guide has seen a field open. Whatever it is by now, it is not
        // one for a password.
        if !matches!(sense(|s| s.field()).await, Ok(senses::Field::Text { .. })) {
            return Err("The keyboard is in no field I can type a name in.".into());
        }
        let done = self.held.write(text).await;
        self.acted();
        done
    }

    async fn touched(&mut self) -> bool {
        match self.memory.acted {
            Some(acted) => screen::touched_since_then(acted).await,
            None => false,
        }
    }

    async fn wait(&mut self, ms: u64) {
        tokio::time::sleep(Duration::from_millis(ms)).await;
    }
}

fn place(at: &senses::Rect) -> Place {
    Place { x: at.x, y: at.y, width: at.width, height: at.height }
}

fn window(open: senses::Open) -> Window {
    Window {
        id: open.id,
        app_id: open.app_id,
        app: open.name,
        title: open.title,
        place: rect(&open.at, 0.0, 0.0),
        front: open.front,
    }
}

/// A rectangle of the desktop, counted from a place on it.
fn rect(at: &senses::Rect, x: f64, y: f64) -> Rect {
    Rect {
        x: (at.x - x) as f32,
        y: (at.y - y) as f32,
        width: at.width as f32,
        height: at.height as f32,
    }
}

/// Where the keyboard is, its cursor and its field counted from the window's own
/// corner. One that is not in the window is left over from another, or from a
/// system that counts from somewhere else: it is not known.
fn in_window(field: senses::Field, window: &Window) -> Field {
    match field {
        senses::Field::None => Field::None,
        senses::Field::Secret => Field::Secret,
        senses::Field::Unknown => Field::Unknown,
        senses::Field::Text { cursor, at } => {
            let (x, y) = (f64::from(window.place.x), f64::from(window.place.y));
            let inside = |at: Option<senses::Rect>| {
                at.map(|at| rect(&at, x, y)).filter(|at| {
                    let (x, y) = at.middle();
                    (0.0..=window.place.width).contains(&x)
                        && (0.0..=window.place.height).contains(&y)
                })
            };
            Field::Text { cursor: inside(cursor), at: inside(at) }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cursor_is_counted_from_its_window_and_one_outside_it_is_not_known() {
        let window = Window {
            place: Rect { x: 100.0, y: 50.0, width: 800.0, height: 600.0 },
            ..Window::default()
        };
        let text = |x: f64, y: f64| {
            let at = senses::Rect { x, y, width: 1.0, height: 20.0 };
            in_window(senses::Field::Text { cursor: Some(at), at: Some(at) }, &window)
        };
        let at = Rect { x: 200.0, y: 500.0, width: 1.0, height: 20.0 };
        assert_eq!(text(300.0, 550.0), Field::Text { cursor: Some(at), at: Some(at) });
        assert_eq!(text(20.0, 550.0), Field::Text { cursor: None, at: None });
        assert_eq!(in_window(senses::Field::Secret, &window), Field::Secret);
    }
}
