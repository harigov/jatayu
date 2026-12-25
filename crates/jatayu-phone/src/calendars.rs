//! **The phone's own calendars** (iPhone): iCloud, Google, work, whatever the
//! person set up in the phone's settings, read through EventKit. Read only:
//! nothing here can change one. An Android phone answers
//! [`Error::Unsupported`].
//!
//! The shell chooses which to read and sends them on; see
//! `jatayu_service::phonecal`, whose `PhoneEvent` is what
//! [`Phone::calendar_events`] answers.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tauri::Runtime;

use crate::{Error, NO_ARGS, Phone, Platform, Result, native};

/// Whether the person lets the app read their calendars.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CalendarAccess {
    Granted,
    /// Not asked yet: [`Phone::calendars_allow`] shows the system's question.
    #[default]
    Ask,
    /// Refused, or not allowed on this phone. iOS asks once, so the way back
    /// is the app's page in the phone's settings.
    Denied,
}

/// What a calendar is, as far as whether somebody would want it here.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CalendarKind {
    #[default]
    Own,
    /// A feed the phone subscribes to: holidays, a team's matches.
    Subscribed,
    /// The birthdays the phone reads out of the contacts.
    Birthdays,
}

/// One calendar on the phone.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceCalendar {
    /// EventKit's `calendarIdentifier`, which a full sync of the phone's own
    /// calendars can change.
    pub id: String,
    pub name: String,
    /// `#rrggbb`, or empty.
    #[serde(default)]
    pub color: String,
    /// Where the phone has it from: "iCloud", "Gmail", "On My iPhone".
    #[serde(default)]
    pub account: String,
    #[serde(default)]
    pub kind: CalendarKind,
}

/// The phone's calendars, or why there are none to see.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceCalendars {
    pub access: CalendarAccess,
    /// Empty unless access is [`CalendarAccess::Granted`].
    #[serde(default)]
    pub calendars: Vec<DeviceCalendar>,
}

#[derive(Deserialize)]
struct Events {
    events: Vec<Value>,
}

/// Whether this phone's calendars can be read at all.
pub const CALENDARS: bool = matches!(native::THIS, Some(Platform::Ios));

impl<R: Runtime> Phone<R> {
    /// The calendars on this phone, asking the person nothing.
    pub async fn calendars(&self) -> Result<DeviceCalendars> {
        on_an_iphone()?;
        self.run("calendars", NO_ARGS).await
    }

    /// Show the system's question, when it has not been answered yet, and
    /// answer as [`Phone::calendars`] does afterwards.
    pub async fn calendars_allow(&self) -> Result<DeviceCalendars> {
        on_an_iphone()?;
        self.run("calendarsAllow", NO_ARGS).await
    }

    /// Every occurrence on the calendar `id` between two moments, earliest
    /// first, each a `jatayu_service::phonecal::PhoneEvent` as JSON. Refused,
    /// never empty, when the calendars may not be read or the calendar is not
    /// there: nothing on a calendar is an answer the caller acts on.
    pub async fn calendar_events(&self, id: &str, from_ms: i64, to_ms: i64) -> Result<Vec<Value>> {
        on_an_iphone()?;
        let args = json!({ "id": id, "fromMs": from_ms, "toMs": to_ms });
        let read: Events = self.run("calendarEvents", args).await?;
        Ok(read.events)
    }
}

fn on_an_iphone() -> Result<()> {
    if CALENDARS {
        Ok(())
    } else {
        Err(Error::Unsupported("Only an iPhone’s own calendars can be read".into()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_phones_answer_reads_with_and_without_the_optional_parts() {
        let read: DeviceCalendars = serde_json::from_value(json!({
            "access": "granted",
            "calendars": [
                { "id": "A", "name": "Home", "color": "#1badf8", "account": "iCloud", "kind": "own" },
                { "id": "B", "name": "Birthdays", "kind": "birthdays" },
            ],
        }))
        .unwrap();
        assert_eq!(read.access, CalendarAccess::Granted);
        assert_eq!(read.calendars[1].kind, CalendarKind::Birthdays);
        assert_eq!(read.calendars[1].account, "");
        let asked: DeviceCalendars = serde_json::from_value(json!({ "access": "ask" })).unwrap();
        assert_eq!(asked, DeviceCalendars::default());
    }
}
