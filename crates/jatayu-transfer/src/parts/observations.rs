//! What apps measured, as one table.
//!
//! ```text
//!   observations/
//!     observations.csv     one row a value
//! ```
//!
//! An observation is one event's numbers together. A row is one of those
//! numbers, so that a spreadsheet can filter one measure and draw it, and the
//! columns about the event are the same on each of its rows. Rows with the
//! same `origin` -- the kind and id of the record they were worked out from --
//! are put back together as the one observation they were.
//!
//! `date`, `time` and `timezone` are for reading; `started_at` is the instant,
//! and is what comes back. `conditions` is what was true at the time, as
//! `mic=Desk mic; group=small`: `true`, `false` and `mixed` mean those, and
//! text that would be taken for one of them, or that holds a `;`, is written
//! in quotes as JSON writes a string.
//!
//! The record itself does not travel -- a transcript least of all -- so an
//! imported observation keeps its origin and opens nothing. Where the
//! transcript is in the vault it is what is true, and an import neither
//! replaces its figures nor puts back ones it has none of.

use crate::text::{Csv, Row, Table};
use crate::{Files, Mode, Options, Part, Portable, Report, Spec};
use jatayu_core::measure::{
    self, Circumstance, Observation, ObservationQuery, ObservedValue, Origin,
};
use jatayu_core::record::RecordKind;
use jatayu_core::store::JournalStore;
use jatayu_core::{Result, TranscriptId};
use jiff::civil::{Date, Time};
use jiff::{Timestamp, tz::TimeZone};
use std::collections::BTreeMap;

pub struct ObservationsPart;
pub static OBSERVATIONS: ObservationsPart = ObservationsPart;

static SPEC: Spec = Spec {
    id: "observations",
    label: "Measurements",
    summary: "The numbers apps measured, such as how you spoke in each meeting, with when \
              and under what conditions.",
    format: "CSV, one row a value",
    media: false,
    imports: true,
};

const FILE: &str = "observations.csv";
const COLUMNS: &[&str] = &[
    "date",
    "time",
    "timezone",
    "measure",
    "value",
    "unit",
    "method",
    "conditions",
    "origin",
    "started_at",
    "ended_at",
    "projector",
    "origin_updated_at",
];

impl Portable for ObservationsPart {
    fn spec(&self) -> &'static Spec {
        &SPEC
    }

    fn tally(&self, store: &dyn JournalStore) -> Result<Option<u64>> {
        let Some(observations) = store.observations() else { return Ok(None) };
        Ok(Some(observations.list_observations(&ObservationQuery::default())?.len() as u64))
    }

    fn export(&self, store: &dyn JournalStore, out: &mut Files<'_>, _opts: &Options) -> Result<()> {
        let Some(observations) = store.observations() else { return Ok(()) };
        let all = observations.list_observations(&ObservationQuery::default())?;
        if all.is_empty() {
            return Ok(());
        }
        let mut csv = Csv::new(COLUMNS);
        for o in &all {
            let zone = TimeZone::get(&o.tz).unwrap_or(TimeZone::UTC);
            let clock = o.at.to_zoned(zone).strftime("%H:%M:%S").to_string();
            let conditions = conditions_text(&o.context);
            for (key, value) in &o.values {
                csv.row(&[
                    o.local_date.to_string(),
                    clock.clone(),
                    o.tz.clone(),
                    key.clone(),
                    value.value.to_string(),
                    measure::find(key).map(|m| m.unit.to_string()).unwrap_or_default(),
                    value.method.clone(),
                    conditions.clone(),
                    o.origin.key(),
                    o.at.to_string(),
                    o.until.map(|t| t.to_string()).unwrap_or_default(),
                    o.projector.to_string(),
                    o.origin_updated_at.to_string(),
                ]);
            }
        }
        out.records(FILE, csv.finish(), all.len() as u64)
    }

    fn import(&self, store: &dyn JournalStore, src: &Part<'_>, mode: Mode) -> Result<Report> {
        let mut report = Report::new(SPEC.id);
        let Some(observations) = store.observations() else {
            report.problem(SPEC.label, "this vault's backend does not keep measurements");
            return Ok(report);
        };

        // Gathered before anything is written: an observation is all of its
        // rows. `None` is one with a row that does not read, which is left
        // out whole rather than saved short of a number.
        let mut arriving: BTreeMap<Origin, Option<Observation>> = BTreeMap::new();
        for (name, text) in src.documents(".csv") {
            let table = Table::parse(text);
            if !["origin", "measure", "value"].iter().all(|c| table.has(c)) {
                report.problem(name, "this is not a table of measurements");
                continue;
            }
            for row in table.rows() {
                let Some(origin) = origin(row.get("origin")) else {
                    report.problem(name, "a row does not say what it came from");
                    continue;
                };
                let held = arriving.entry(origin.clone());
                let read = measured(&row).and_then(|(key, value)| {
                    let event = event(&row, origin.clone())?;
                    Ok((key, value, event))
                });
                match read {
                    Ok((key, value, event)) => {
                        if let Some(o) = held.or_insert_with(|| Some(event)) {
                            o.values.insert(key, value);
                        }
                    }
                    Err(why) => {
                        report.problem(name, format!("{}: {why}", origin.key()));
                        held.insert_entry(None);
                    }
                }
            }
        }

        for incoming in arriving.into_values().flatten() {
            let here = observations.get_observation(&incoming.origin)?;
            let keep = match &here {
                Some(here) => {
                    mode == Mode::Skip
                        || *here == incoming
                        || here.projector > incoming.projector
                        || has_record(store, &incoming.origin)
                }
                None => has_record(store, &incoming.origin),
            };
            if keep {
                report.skipped += 1;
                continue;
            }
            observations.put_observation(&incoming)?;
            report.count(here.is_some(), mode);
        }
        Ok(report)
    }
}

/// Is the transcript an observation was worked out from in this vault? One
/// that is there and will not open counts: it is still not the archive's to
/// speak for.
fn has_record(store: &dyn JournalStore, origin: &Origin) -> bool {
    if origin.kind != RecordKind::Transcript.aad_word() {
        return false;
    }
    let (Some(meetings), Ok(id)) = (store.meetings(), TranscriptId::parse(&origin.id)) else {
        return false;
    };
    !matches!(meetings.get_transcript(id), Err(e) if e.code() == "not_found")
}

/// `transcript:…`, as [`Origin::key`] writes it.
fn origin(text: &str) -> Option<Origin> {
    let (kind, id) = text.trim().split_once(':')?;
    (!kind.is_empty() && !id.is_empty()).then(|| Origin { kind: kind.into(), id: id.into() })
}

/// One row's number.
fn measured(row: &Row<'_>) -> std::result::Result<(String, ObservedValue), &'static str> {
    let key = row.get("measure").trim();
    if key.is_empty() {
        return Err("a row names no measure");
    }
    // `inf` and `nan` parse, and would be saved as something that cannot be
    // read back.
    let value: f64 =
        row.parse("value").filter(|v: &f64| v.is_finite()).ok_or("a row has no number")?;
    if measure::find(key).is_some_and(|m| value < m.range.0 || value > m.range.1) {
        return Err("a number is outside what its measure can be");
    }
    Ok((key.into(), ObservedValue { value, method: row.get("method").into() }))
}

/// What a row says about the event, with no numbers in it yet.
fn event(row: &Row<'_>, origin: Origin) -> std::result::Result<Observation, &'static str> {
    let local_date: Date = row.parse("date").ok_or("a row has no date")?;
    let tz = match row.get("timezone").trim() {
        "" => "UTC",
        tz => tz,
    };
    // A table somebody made by hand may have the day and the clock only.
    let at = match row.parse::<Timestamp>("started_at") {
        Some(at) => at,
        None => {
            let time: Time = row.parse("time").ok_or("a row has no time")?;
            let zone = TimeZone::get(tz).unwrap_or(TimeZone::UTC);
            local_date
                .to_datetime(time)
                .to_zoned(zone)
                .map_err(|_| "a row's time is out of range")?
                .timestamp()
        }
    };
    Ok(Observation {
        origin,
        at,
        until: row.parse("ended_at"),
        tz: tz.into(),
        local_date,
        values: BTreeMap::new(),
        context: parse_conditions(row.get("conditions")).ok_or("the conditions do not read")?,
        // The oldest there could be, so that the vault's own work replaces it.
        projector: row.parse("projector").unwrap_or(0),
        origin_updated_at: row.parse("origin_updated_at").unwrap_or(at),
    })
}

/// `mic=Desk mic; group=small`. See the module docs.
fn conditions_text(context: &BTreeMap<String, Circumstance>) -> String {
    context
        .iter()
        .map(|(key, is)| {
            let is = match is {
                Circumstance::Flag(flag) => flag.to_string(),
                Circumstance::Mixed => "mixed".into(),
                Circumstance::Text(text) if plain(text) => text.clone(),
                Circumstance::Text(text) => serde_json::Value::from(text.as_str()).to_string(),
            };
            format!("{key}={is}")
        })
        .collect::<Vec<_>>()
        .join("; ")
}

/// Can this text be written as it is and read back as the same text?
fn plain(text: &str) -> bool {
    !text.is_empty()
        && text == text.trim()
        && !matches!(text, "true" | "false" | "mixed")
        && !text.starts_with('"')
        && !text.contains(';')
}

/// The reverse of [`conditions_text`]. `None` for a cell that does not read:
/// dropping a condition would set a number beside ones it does not belong
/// with.
fn parse_conditions(cell: &str) -> Option<BTreeMap<String, Circumstance>> {
    let mut out = BTreeMap::new();
    let mut rest = cell.trim();
    while !rest.is_empty() {
        let (key, value) = rest.split_once('=')?;
        let (key, value) = (key.trim(), value.trim_start());
        if key.is_empty() {
            return None;
        }
        let (is, after) = if value.starts_with('"') {
            let mut strings = serde_json::Deserializer::from_str(value).into_iter::<String>();
            let text = strings.next()?.ok()?;
            let after = value[strings.byte_offset()..].trim_start();
            let after = match after.strip_prefix(';') {
                Some(after) => after,
                None if after.is_empty() => after,
                None => return None,
            };
            (Some(Circumstance::Text(text)), after)
        } else {
            let (word, after) = value.split_once(';').unwrap_or((value, ""));
            let is = match word.trim() {
                // Nothing after the `=` is a condition nobody knows.
                "" => None,
                "true" => Some(Circumstance::Flag(true)),
                "false" => Some(Circumstance::Flag(false)),
                "mixed" => Some(Circumstance::Mixed),
                text => Some(Circumstance::Text(text.into())),
            };
            (is, after)
        };
        if let Some(is) = is {
            out.insert(key.to_string(), is);
        }
        rest = after.trim_start();
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conditions_read_the_way_they_are_written() {
        let text = |t: &str| Circumstance::Text(t.into());
        let context: BTreeMap<String, Circumstance> = [
            ("mic", text("Desk mic; the \"good\" one")),
            ("machine", text("true")),
            ("group", text("mixed")),
            ("series", text(" spaced ")),
            ("place", text("")),
            ("call_app", text("\"quoted\"")),
            ("language", text("a=b")),
            ("recogniser", Circumstance::Flag(false)),
            ("activity", Circumstance::Mixed),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v))
        .collect();
        assert_eq!(parse_conditions(&conditions_text(&context)), Some(context));
        assert_eq!(parse_conditions(""), Some(BTreeMap::new()));
    }

    #[test]
    fn conditions_that_do_not_read_are_refused_rather_than_dropped() {
        assert_eq!(parse_conditions("mic"), None);
        assert_eq!(parse_conditions("mic=\"unfinished"), None);
        assert_eq!(parse_conditions("mic=\"a\" b"), None);
        assert_eq!(parse_conditions("mic=; group=small;").map(|c| c.len()), Some(1));
    }
}
