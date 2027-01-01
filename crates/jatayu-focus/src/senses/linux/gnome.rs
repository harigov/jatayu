//! GNOME, whose Shell tells no ordinary program what is open or where the
//! keyboard is. Jatayu's extension, inside it, does: `Places` in
//! `extensions/gnome`, asked over D-Bus and answering a caller who knows the
//! token in its config.

use std::time::Duration;

use zbus::blocking::Connection;
use zbus::blocking::connection::Builder;
use zbus::export::serde::Serialize;
use zbus::export::serde::de::DeserializeOwned;
use zbus::zvariant::{DynamicType, Type};

use crate::linux::{failed, read};
use crate::senses::{Field, Open, Rect, Senses, Word};
use crate::{Error, Result};

const SHELL: &str = "org.gnome.Shell";
const PATH: &str = "/app/jatayu/Places";
const INTERFACE: &str = "app.jatayu.Places";

/// Shorter than the watcher's: somebody is waiting to be taken somewhere.
const TIMEOUT: Duration = Duration::from_secs(1);

/// What the extension says of a token that is not the one it was given, and of
/// a locked screen.
const STRANGER: &str = "not the Jatayu app";
const LOCKED: &str = "the screen is locked";

/// How the bus says nobody answers here: no Shell, no extension, or one from
/// before it had `Places`.
const NOBODY: [&str; 5] = [
    "org.freedesktop.DBus.Error.ServiceUnknown",
    "org.freedesktop.DBus.Error.NameHasNoOwner",
    "org.freedesktop.DBus.Error.UnknownObject",
    "org.freedesktop.DBus.Error.UnknownInterface",
    "org.freedesktop.DBus.Error.UnknownMethod",
];

/// x, y, width and height, as the extension sends them.
type Frame = (i32, i32, i32, i32);

/// A window as the extension sends it: id, process, application id, name,
/// title, minimised, an X11 program's, in front, and its frame.
type Row = (String, u32, String, String, String, bool, bool, bool, Frame);

pub(super) struct Gnome {
    key: Word,
    /// Opened at the first question, and again after one that broke it.
    connection: Option<Connection>,
}

impl Gnome {
    pub(super) fn new(key: Word) -> Self {
        Self { key, connection: None }
    }

    fn token(&self) -> Result<String> {
        (self.key)().filter(|key| !key.is_empty()).ok_or_else(unavailable)
    }

    fn ask<B, T>(&mut self, method: &str, body: &B) -> Result<T>
    where
        B: Serialize + DynamicType,
        T: Type + DeserializeOwned,
    {
        let connection = match &self.connection {
            Some(connection) => connection.clone(),
            None => {
                let connection = Builder::session()
                    .and_then(|builder| builder.method_timeout(TIMEOUT).build())
                    .map_err(|e| Error::Unavailable(format!("no D-Bus session bus: {e}")))?;
                self.connection.insert(connection).clone()
            }
        };
        match connection.call_method(Some(SHELL), PATH, Some(INTERFACE), method, body) {
            Ok(reply) => read(&reply),
            Err(zbus::Error::MethodError(name, detail, _)) => {
                Err(refused(name.as_str(), detail.as_deref()))
            }
            Err(e) => {
                self.connection = None;
                Err(failed(format!("{INTERFACE}.{method}: {e}")))
            }
        }
    }
}

impl Senses for Gnome {
    fn windows(&mut self) -> Result<Vec<Open>> {
        let token = self.token()?;
        let rows: Vec<Row> = self.ask("Windows", &(token,))?;
        let own = std::process::id();
        Ok(rows.into_iter().filter_map(|row| open(row, own)).collect())
    }

    fn raise(&mut self, id: &str) -> Result<()> {
        let token = self.token()?;
        if self.ask::<_, bool>("Raise", &(token, id))? {
            Ok(())
        } else {
            Err(Error::Failed(String::from("That window is no longer open.")))
        }
    }

    fn field(&mut self) -> Result<Field> {
        let token = self.token()?;
        let (word, cursor, known): (String, Frame, bool) = self.ask("Field", &(token,))?;
        Ok(field(&word, cursor, known))
    }
}

fn unavailable() -> Error {
    Error::Unavailable(String::from(
        "Jatayu’s GNOME extension isn’t running, or is from before this. Turn it on in \
         Settings, under Screen time, then log out and in.",
    ))
}

/// An error reply, as the crate's error.
fn refused(name: &str, detail: Option<&str>) -> Error {
    match detail {
        Some(LOCKED) => Error::Failed(String::from("The screen is locked.")),
        // An extension with no config yet, or an old one's token: to the
        // person it is not set up.
        Some(STRANGER) => unavailable(),
        _ if NOBODY.contains(&name) => unavailable(),
        _ => failed(format!("{INTERFACE}: {name}: {}", detail.unwrap_or_default())),
    }
}

/// The window of one row, unless it is one of `own`'s, the process asking, or
/// there is nothing at all to call it by.
fn open(row: Row, own: u32) -> Option<Open> {
    let (id, pid, app_id, name, title, minimized, _x11, front, frame) = row;
    if pid == own {
        return None;
    }
    let name = [&name, &app_id, &title].into_iter().find(|word| !word.is_empty())?.clone();
    let at = if minimized { Rect::default() } else { rect(frame) };
    Some(Open { id, app_id, name, title, at, front })
}

/// A word this does not know is one it can’t go by.
fn field(word: &str, cursor: Frame, known: bool) -> Field {
    match word {
        "none" => Field::None,
        "text" => Field::Text { cursor: known.then(|| rect(cursor)), at: None },
        "secret" => Field::Secret,
        _ => Field::Unknown,
    }
}

fn rect((x, y, width, height): Frame) -> Rect {
    Rect { x: x.into(), y: y.into(), width: width.into(), height: height.into() }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(pid: u32, app_id: &str, name: &str, minimized: bool) -> Row {
        let text = String::from;
        let frame = (10, 20, 300, 400);
        (text("7"), pid, text(app_id), text(name), text("Inbox"), minimized, false, true, frame)
    }

    #[test]
    fn a_row_is_a_window() {
        let window = open(row(5, "slack", "Slack", false), 1).expect("a window");
        assert_eq!(
            window,
            Open {
                id: String::from("7"),
                app_id: String::from("slack"),
                name: String::from("Slack"),
                title: String::from("Inbox"),
                at: Rect { x: 10.0, y: 20.0, width: 300.0, height: 400.0 },
                front: true,
            }
        );
    }

    #[test]
    fn this_process_s_windows_are_left_out() {
        assert_eq!(open(row(5, "slack", "Slack", false), 5), None);
    }

    #[test]
    fn a_window_is_always_called_something() {
        let window = open(row(5, "slack", "", false), 1).expect("a window");
        assert_eq!(window.name, "slack");
        let window = open(row(5, "", "", false), 1).expect("a window");
        assert_eq!(window.name, "Inbox");
        let mut nameless = row(5, "", "", false);
        nameless.4.clear();
        assert_eq!(open(nameless, 1), None);
    }

    #[test]
    fn a_minimised_window_is_nowhere() {
        let window = open(row(5, "slack", "Slack", true), 1).expect("a window");
        assert_eq!(window.at, Rect::default());
    }

    #[test]
    fn the_field_goes_by_its_word() {
        let cursor = (1, 2, 3, 4);
        assert_eq!(field("none", cursor, false), Field::None);
        assert_eq!(field("secret", cursor, true), Field::Secret);
        assert_eq!(
            field("text", cursor, true),
            Field::Text { cursor: Some(rect(cursor)), at: None }
        );
        assert_eq!(field("text", cursor, false), Field::Text { cursor: None, at: None });
        assert_eq!(field("unknown", cursor, false), Field::Unknown);
        assert_eq!(field("something new", cursor, true), Field::Unknown);
    }

    #[test]
    fn nobody_answering_is_unavailable() {
        for name in NOBODY {
            assert!(matches!(refused(name, None), Error::Unavailable(_)), "{name}");
        }
        let failed = "app.jatayu.Places.Failed";
        assert!(matches!(refused(failed, Some(STRANGER)), Error::Unavailable(_)));
        assert!(matches!(refused(failed, Some(LOCKED)), Error::Failed(_)));
        assert!(matches!(refused(failed, Some("else")), Error::Failed(_)));
    }
}
