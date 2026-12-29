//! When Jatayu was used, from which device, and what was done on it; and what
//! decides who can get in -- the rows of [`jatayu_core::activity`] that are
//! about people rather than Jatayu.
//!
//! # Things decided here
//!
//! - **A stretch of use is one row a device**, ended by ten quiet minutes, and
//!   inside it a line for each app on screen. A quiet of two minutes or more
//!   starts a new line, so somebody else's two minutes at an open laptop are
//!   on the row even when its owner was there just before.
//! - **Use is what a screen says**: a `touch` that names the app being looked
//!   at ([`on_screen`]), and a command that says what was done
//!   ([`did`]). A poll is not use, nor is hands-free voice, nor
//!   anything the assistant or another AI tool does.
//! - **Written when there is something new in it, else once a minute**, and
//!   before a lock ([`keep_before_lock`]).
//! - **Nothing here fails or holds up what it is about.** Rows are written on
//!   the blocking pool after the act.
//! - **While the vault is locked nothing can be sealed**, so what happens then
//!   waits in a small file ([`Vault::hold_event`]).

mod names;

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use jatayu_core::Vault;
use jatayu_core::activity::{
    Activity, ActivityKind, ActivityPart, ActivityRecord, HeldEvent, MAX_PARTS, SecurityEvent,
};
use jatayu_core::record::RecordKind;
use jiff::{SignedDuration, Timestamp};

pub(crate) use names::{app_of, name_of};

use crate::ctx::{Caller, Ctx};
use crate::service::{Service, blocking};

/// How long nothing may happen on a device before its next use is another row.
const ENDS_AFTER: SignedDuration = SignedDuration::from_mins(10);

/// How long an app may go unseen before it is a line of its own again.
const QUIET: SignedDuration = SignedDuration::from_mins(2);

/// How often a row is written while nothing new is in it.
const WRITE_EVERY: SignedDuration = SignedDuration::from_mins(1);

/// How far back the same thing done to the same record again is the same line:
/// a note saved as it is written is one edit.
const SAME_LINE: SignedDuration = SignedDuration::from_mins(30);

/// What a command says it did, for the row of whoever did it. See
/// [`crate::command::Command::records`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Records {
    /// It deletes what its `id:` or `ids:` names: "Deleted a note, “Trip”".
    Deletes(Thing),
    /// It makes or changes what its `id:` or `ids:` names: "Added a note,
    /// “Trip”" when nothing was there before, else "Edited".
    Saves(Thing),
    /// A sentence of its own, for what has no one record: "Sent mail".
    Says(&'static str),
}

/// What sort of thing, as a sentence names it: "a note", "notes".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Thing {
    pub one: &'static str,
    pub many: &'static str,
    pub kind: RecordKind,
}

/// What a command was about to act on, read before it ran: afterwards a
/// deleted thing has no name.
pub(crate) struct Before {
    records: Records,
    ids: Vec<String>,
    /// The first one's name, or `None` when there was nothing there.
    name: Option<String>,
}

/// One device's stretch of use under way.
struct Stretch {
    row: Activity,
    /// The last time anything happened on it.
    last: Timestamp,
    written: Timestamp,
}

/// The stretches under way, by device.
#[derive(Default)]
pub(crate) struct Uses(Mutex<HashMap<String, Stretch>>);

impl Uses {
    fn change(
        &self,
        device: &str,
        name: &str,
        now: Timestamp,
        change: impl FnOnce(&mut Activity) -> bool,
    ) -> Vec<Activity> {
        let mut write = Vec::new();
        let mut all = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let over = all.get(device).is_some_and(|s| {
            now.duration_since(s.last) >= ENDS_AFTER || s.row.parts.len() >= MAX_PARTS
        });
        // Its last minute may not be written yet.
        if over
            && let Some(before) = all.remove(device)
            && before.written < before.last
        {
            write.push(before.row);
        }
        let stretch = all.entry(device.to_string()).or_insert_with(|| {
            let mut row = Activity::new(ActivityKind::Use, now, format!("Used on {name}"));
            row.device = name.to_string();
            row.source = "use".into();
            Stretch { row, last: now, written: Timestamp::MIN }
        });
        stretch.last = now;
        stretch.row.until = Some(now);
        let new = change(&mut stretch.row);
        if new || now.duration_since(stretch.written) >= WRITE_EVERY {
            stretch.written = now;
            write.push(stretch.row.clone());
        }
        write
    }

    /// Activity was cleared at `now`: what is done from here on is a row of
    /// its own, since one that began before would not be kept.
    fn begin_again(&self, now: Timestamp) {
        let mut all = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        all.retain(|_, stretch| stretch.row.at >= now);
    }

    /// Every stretch as it is, forgotten here.
    fn take(&self) -> Vec<Activity> {
        let mut all = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        all.drain().map(|(_, stretch)| stretch.row).collect()
    }
}

/// `app` is on screen at `now`. Says whether that is a new line.
fn seen(row: &mut Activity, app: &str, now: Timestamp) -> bool {
    let screen = row.parts.iter_mut().rev().find(|p| p.text.is_empty());
    if let Some(last) = screen {
        let recent = now.duration_since(last.until.unwrap_or(last.at)) < QUIET;
        if recent {
            last.until = Some(now);
        }
        if recent && last.app == app {
            return false;
        }
    }
    let mut part = ActivityPart::new(now, "");
    part.app = app.to_string();
    part.until = Some(now);
    row.add(part);
    true
}

/// `part` was done. Says whether that is a new line rather than more of one.
fn done(row: &mut Activity, part: ActivityPart, weighty: bool) -> bool {
    let verb = |p: &ActivityPart| p.text.split(' ').next().unwrap_or_default().to_string();
    let same = row.parts.iter_mut().rev().find(|p| {
        part.record.is_some()
            && p.record == part.record
            && (verb(p) == verb(&part) || (verb(p) == "Added" && verb(&part) == "Edited"))
            && part.at.duration_since(p.until.unwrap_or(p.at)) < SAME_LINE
    });
    if let Some(same) = same {
        same.until = Some(part.at);
        // The name may have been typed since; what was added stays added.
        same.text = match verb(same) == "Added" {
            true => part.text.replacen("Edited", "Added", 1),
            false => part.text,
        };
        return false;
    }
    row.weighty |= weighty;
    // The same again with no record to tell one from the next -- mail put away
    // conversation by conversation -- is one line that counts.
    let last = row.parts.iter_mut().rev().find(|p| !p.text.is_empty());
    if let Some(last) = last
        && part.record.is_none()
        && last.record.is_none()
        && let Some(times) = times(&last.text, &part.text)
        && part.at.duration_since(last.until.unwrap_or(last.at)) < SAME_LINE
    {
        last.text = format!("{}, {} times", part.text, times + 1);
        last.until = Some(part.at);
        return true;
    }
    row.add(part);
    true
}

/// How many times `line` says `text` was done; `None` when it says something
/// else.
fn times(line: &str, text: &str) -> Option<u32> {
    match line.strip_prefix(text)? {
        "" => Some(1),
        more => more.strip_prefix(", ")?.strip_suffix(" times")?.parse().ok(),
    }
}

impl Before {
    /// Read what `records` needs before the command runs. Blocking.
    pub(crate) fn read(vault: &Vault, records: Records, ids: Vec<String>) -> Self {
        let name = match records {
            Records::Deletes(thing) | Records::Saves(thing) => {
                ids.first().and_then(|id| name_of(vault, thing.kind, id))
            }
            Records::Says(_) => None,
        };
        Self { records, ids, name }
    }

    /// The line it makes once the command has run. Blocking.
    fn line(self, vault: &Vault, now: Timestamp) -> Option<ActivityPart> {
        let quoted = |name: &str| match name.trim() {
            "" => String::new(),
            name => format!(", “{}”", jatayu_core::activity::clip(name, 120)),
        };
        let (thing, text) = match self.records {
            Records::Says(text) => return Some(ActivityPart::new(now, text)),
            Records::Deletes(thing) => match self.ids.len() {
                // Nothing there to delete: nothing happened.
                0 => return None,
                1 => (thing, format!("Deleted {}{}", thing.one, quoted(&self.name?))),
                n => (thing, format!("Deleted {n} {}", thing.many)),
            },
            Records::Saves(thing) => match self.ids.len() {
                0 => return None,
                1 => {
                    let verb = if self.name.is_some() { "Edited" } else { "Added" };
                    let name = name_of(vault, thing.kind, &self.ids[0]).unwrap_or_default();
                    (thing, format!("{verb} {}{}", thing.one, quoted(&name)))
                }
                n => (thing, format!("Changed {n} {}", thing.many)),
            },
        };
        let mut part = ActivityPart::new(now, text);
        part.app = app_of(thing.kind).into();
        // One that is gone is not something to open.
        if let (Records::Saves(_), [id]) = (self.records, self.ids.as_slice()) {
            let kind = crate::events::Kind::try_from(thing.kind).ok();
            let kind = kind.and_then(|kind| serde_json::to_value(kind).ok());
            if let Some(serde_json::Value::String(kind)) = kind {
                part.record = Some(ActivityRecord { kind, id: id.clone() });
            }
        }
        Some(part)
    }
}

/// What the device this call came from is called.
pub fn device_words(ctx: &Ctx) -> String {
    match (&ctx.device_name, &ctx.caller) {
        (Some(name), _) => name.clone(),
        (None, Caller::Local | Caller::Window(_)) => crate::backup::host_name(),
        (None, Caller::Socket) => {
            format!("{}, from the command line", crate::backup::host_name())
        }
        (None, _) => "Another device".into(),
    }
}

/// Somebody is looking at `app` on the device this call came from.
pub(crate) fn on_screen(svc: &Service, ctx: &Ctx, app: &str) {
    let Some(device) = ctx.device_key() else { return };
    // A section's name and nothing else: it comes from the caller.
    if app.is_empty() || app.len() > 20 || !app.chars().all(|c| c.is_ascii_lowercase()) {
        return;
    }
    let now = svc.now();
    let rows = uses(svc).change(device, &device_words(ctx), now, |row| seen(row, app, now));
    if let (false, Some(vault)) = (rows.is_empty(), svc.get()) {
        off_the_loop(move || rows.into_iter().for_each(|row| vault.record_activity(row)));
    }
}

/// Something was done from the device this call came from. Blocking.
pub(crate) fn did(svc: &Service, ctx: &Ctx, vault: &Vault, before: Before) {
    let Some(device) = ctx.device_key() else { return };
    let now = svc.now();
    let weighty = !matches!(before.records, Records::Saves(_));
    let Some(part) = before.line(vault, now) else { return };
    let rows = uses(svc).change(device, &device_words(ctx), now, |row| done(row, part, weighty));
    rows.into_iter().for_each(|row| vault.record_activity(row));
}

/// Forget everything but security. Blocking.
pub(crate) fn clear(svc: &Service, vault: &Vault) -> jatayu_core::Result<u64> {
    let now = svc.now();
    let cleared = vault.clear_activity(now)?;
    uses(svc).begin_again(now);
    Ok(cleared)
}

/// Something that decides who can get in, or what leaves, whether it
/// worked or not. `detail` is what it was about: a device's name, an
/// address, never a secret.
pub fn note_security(svc: &Service, ctx: &Ctx, event: SecurityEvent, detail: &str, ok: bool) {
    note_security_on(svc, &device_words(ctx), event, detail, ok);
}

/// [`note_security`] for what no call brought: the app itself, or
/// the server.
pub fn note_security_on(svc: &Service, device: &str, event: SecurityEvent, detail: &str, ok: bool) {
    let Some(vault) = svc.get() else { return };
    let now = svc.now();
    let (device, detail) = (device.to_string(), detail.to_string());
    off_the_loop(move || {
        if vault.is_unlocked() {
            vault.record_activity(event.row(&device, &detail, ok, now));
        } else {
            vault.hold_event(HeldEvent::new(event, &device, ok, now));
        }
    });
}

/// Write what is not written yet, while there is still a key: the notices
/// the router has not saved and the stretches of use under way. Called
/// just before a vault locks or closes, with the lock gate held where
/// there is one.
pub async fn keep_before_lock(svc: &Service, vault: &Arc<Vault>) {
    crate::notices::save_now(svc, vault).await;
    let (uses, vault) = (uses(svc), vault.clone());
    let written = blocking(move || {
        for row in uses.take() {
            vault.record_activity(row);
        }
        Ok(())
    });
    let _ = written.await;
}

fn uses(svc: &Service) -> Arc<Uses> {
    svc.state.uses.clone()
}

/// On the blocking pool when there is one to run on, and nobody waits for it.
fn off_the_loop(write: impl FnOnce() + Send + 'static) {
    match tokio::runtime::Handle::try_current() {
        Ok(pool) => drop(pool.spawn_blocking(write)),
        Err(_) => write(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(minute: i64) -> Timestamp {
        Timestamp::from_second(1_798_000_000 + minute * 60).unwrap()
    }

    fn lines(row: &Activity) -> Vec<(String, i64)> {
        let minutes = |p: &ActivityPart| p.until.unwrap_or(p.at).duration_since(p.at).as_mins();
        row.parts.iter().map(|p| (format!("{}{}", p.app, p.text), minutes(p))).collect()
    }

    #[test]
    fn a_quiet_two_minutes_is_a_gap_and_ten_is_another_row() {
        let uses = Uses::default();
        let look = |app: &'static str, minute: i64| {
            uses.change("local", "work-laptop", at(minute), |row| seen(row, app, at(minute)))
        };
        assert_eq!(look("notes", 0).len(), 1);
        assert_eq!(look("notes", 1).len(), 1, "a minute since it was written");
        look("mail", 2);
        look("mail", 3);
        // Quiet, then somebody again.
        let row = look("mail", 6).remove(0);
        assert_eq!(
            lines(&row),
            [("notes".into(), 2), ("mail".into(), 1), ("mail".into(), 0)],
            "a gap is a new line though the app is the same"
        );
        let next = look("money", 20);
        assert_eq!(next.len(), 1, "the one before was written as it ended");
        assert_ne!(next[0].id, row.id);
        assert_eq!(next[0].at, at(20));
    }

    #[test]
    fn what_a_stretch_had_not_written_is_written_when_the_next_begins() {
        let uses = Uses::default();
        let soon = at(0) + SignedDuration::from_secs(20);
        let edit = |text: &str, at: Timestamp| {
            let mut part = ActivityPart::new(at, text);
            part.record = Some(ActivityRecord { kind: "note".into(), id: "n1".into() });
            uses.change("local", "work-laptop", at, |row| done(row, part, false))
        };
        assert_eq!(edit("Added a note", at(0)).len(), 1);
        assert!(edit("Edited a note, “Trip”", soon).is_empty(), "within the minute");
        let rows = edit("Edited a note, “Trip”", at(15));
        assert_eq!(rows.len(), 2);
        assert_eq!(
            (rows[0].parts[0].text.as_str(), rows[0].until),
            ("Added a note, “Trip”", Some(soon))
        );
        assert_eq!(rows[1].at, at(15));
    }

    #[test]
    fn use_after_clearing_is_a_row_of_its_own() {
        let uses = Uses::default();
        let look = |minute: i64| {
            uses.change("local", "work-laptop", at(minute), |row| seen(row, "notes", at(minute)))
        };
        look(0);
        uses.begin_again(at(1));
        assert_eq!(look(1)[0].at, at(1), "one that began before would not be kept");
    }

    #[test]
    fn a_note_saved_as_it_is_written_is_one_line() {
        let mut row = Activity::new(ActivityKind::Use, at(0), "Used on work-laptop");
        let edit = |text: &str, minute: i64| {
            let mut part = ActivityPart::new(at(minute), text);
            part.record = Some(ActivityRecord { kind: "note".into(), id: "n1".into() });
            part
        };
        assert!(done(&mut row, edit("Added a note", 0), false));
        assert!(!done(&mut row, edit("Edited a note, “Tr”", 1), false));
        assert!(!done(&mut row, edit("Edited a note, “Trip”", 2), false));
        assert_eq!(lines(&row), [("Added a note, “Trip”".into(), 2)]);
        assert!(done(&mut row, ActivityPart::new(at(3), "Deleted a note, “Trip”"), true));
        assert!(row.weighty);
        for minute in 4..7 {
            done(&mut row, ActivityPart::new(at(minute), "Archived mail"), true);
        }
        assert_eq!(lines(&row).last().unwrap(), &("Archived mail, 3 times".into(), 2));
    }
}
