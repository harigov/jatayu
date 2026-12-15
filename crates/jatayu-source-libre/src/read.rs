//! FreeStyle Libre: LibreLinkUp's answers and LibreView's CSV export.
//!
//! Two formats arrive here, from two places. LibreLinkUp is the follower
//! app's API (`/llu/connections` and `/llu/connections/{id}/graph`); it is
//! unofficial, so [`patients`] and [`graph`] read only the few fields they
//! need and treat anything else as absent rather than as an error.
//! LibreView's "Download glucose data" is a CSV of the whole history, which
//! LibreLinkUp's twelve hours do not reach; a person downloads it by hand.
//! See `docs/plans/libre.md`.
//!
//! Both end as blood-glucose readings with the **seconds dropped**. The API
//! reports `FactoryTimestamp` to the second and the CSV to the minute, and a
//! reading seen by both must be one sample, not two. `FactoryTimestamp` is
//! UTC; `Timestamp` is the phone's local clock in the same shape, so the
//! offset is their difference. The CSV has only local wall time with no
//! zone, so [`libreview_csv`] places it in the zone it is given.
//!
//! The CSV's date order depends on the account's locale (`30-05-2025` or
//! `05-30-2025`). It is decided once per file, never per row: the order
//! under which every row is a real date, then the one whose newest reading
//! is not in the future, then day-first, which is Abbott's default outside
//! the US. Headings are translated, so columns are read by position.
//!
//! Units are passed as `mg/dL` or `mmol/L` and the vault converts. Nothing
//! in here logs a value: an unreadable entry is counted in the batch.

use jatayu_sources::{Batch, ConnectChoice, ConnectorError, Reading};
use jiff::Timestamp;
use jiff::civil::DateTime;
use jiff::tz::TimeZone;
use serde_json::Value;

/// What a reading's device is called when the answer names no sensor.
/// Health's name for glucose.
pub(crate) const METRIC: &str = "blood_glucose";

pub const DEVICE: &str = "FreeStyle Libre";

/// The people a LibreLinkUp account follows, from the whole body of
/// `GET /llu/connections` (`{"status":0,"data":[Connection, ...]}`), in the
/// order given. A connection without a `patientId` is passed over.
pub(crate) fn patients(body: &Value) -> Vec<ConnectChoice> {
    let Some(list) = body.get("data").and_then(Value::as_array) else { return Vec::new() };
    list.iter()
        .filter_map(|c| {
            let id = c.get("patientId")?.as_str()?.trim();
            if id.is_empty() {
                return None;
            }
            let part = |key: &str| c.get(key).and_then(Value::as_str).unwrap_or("").trim();
            let name = format!("{} {}", part("firstName"), part("lastName")).trim().to_string();
            let name = if name.is_empty() { DEVICE.to_string() } else { name };
            Some(ConnectChoice { id: id.to_string(), label: name })
        })
        .collect()
}

/// Every glucose reading in the whole body of
/// `GET /llu/connections/{patientId}/graph`.
///
/// The live reading (`glucoseMeasurement`, and `glucoseItem` where the
/// answer has one) is usually also the last of `graphData`; it is read
/// anyway, and the vault drops the duplicate.
pub(crate) fn graph(body: &Value) -> Batch {
    let mut batch = Batch::default();
    let Some(data) = body.get("data") else { return batch };
    if let Some(items) = data.get("graphData").and_then(Value::as_array) {
        items.iter().for_each(|item| read_item(&mut batch, item));
    }
    if let Some(connection) = data.get("connection") {
        for key in ["glucoseMeasurement", "glucoseItem"] {
            if let Some(item) = connection.get(key).filter(|v| v.is_object()) {
                read_item(&mut batch, item);
            }
        }
    }
    batch
}

fn read_item(batch: &mut Batch, item: &Value) {
    let text = |key: &str| item.get(key).and_then(Value::as_str);
    let factory = text("FactoryTimestamp").and_then(|s| parse_stamp(s, Order::Mdy));
    let value =
        item.get("ValueInMgPerDl").and_then(Value::as_f64).filter(|v| v.is_finite() && *v > 0.0);
    let (Some(factory), Some(value)) = (factory, value) else {
        batch.rejected += 1;
        return;
    };
    let Some(start) = as_utc(minute(factory)) else {
        batch.rejected += 1;
        return;
    };
    // The offset comes from the un-truncated times; both are naive, so their
    // difference is how far the phone's clock was from UTC.
    let offset_min = text("Timestamp")
        .and_then(|s| parse_stamp(s, Order::Mdy))
        .and_then(|local| Some(as_utc(local)?.as_second() - as_utc(factory)?.as_second()))
        .map(|secs| ((secs as f64 / 900.0).round() as i64) * 15)
        .filter(|min| min.abs() <= 840)
        .unwrap_or(0) as i16;
    batch.readings.push(Reading {
        metric: METRIC.into(),
        start,
        end: start,
        value,
        unit: "mg/dL".into(),
        device: DEVICE.into(),
        offset_min,
    });
}

/// A civil time read as if it were UTC.
fn as_utc(dt: DateTime) -> Option<Timestamp> {
    dt.to_zoned(TimeZone::UTC).ok().map(|z| z.timestamp())
}

/// The same minute with the seconds dropped.
fn minute(dt: DateTime) -> DateTime {
    DateTime::new(dt.year(), dt.month(), dt.day(), dt.hour(), dt.minute(), 0, 0).unwrap_or(dt)
}

/// Which way round `04-05-2025` reads.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Order {
    Dmy,
    Mdy,
}

/// `12/30/2022 4:47:40 PM`, `20-09-2026 14:44`, `2026.09.20 2:44 p.m.`.
///
/// A date, then one or more spaces, then a time: `H:MM` or `HH:MM`, with
/// `:SS` optional, and `AM`/`PM` (any case, dots allowed) optional. Date
/// parts are split by `-`, `/` or `.`; four digits first means year first,
/// whatever `order` says. 12 AM is hour 0 and 12 PM is hour 12.
fn parse_stamp(s: &str, order: Order) -> Option<DateTime> {
    let (date, time) = s.trim().split_once(char::is_whitespace)?;
    let digits = |p: &str| -> Option<i32> {
        if (1..=4).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_digit()) {
            p.parse().ok()
        } else {
            None
        }
    };
    let parts: Vec<&str> = date.trim_end_matches(',').split(['-', '/', '.']).collect();
    let [a, b, c] = parts[..] else { return None };
    let (y, m, d) = if a.len() == 4 {
        (digits(a)?, digits(b)?, digits(c)?)
    } else if c.len() == 4 {
        match order {
            Order::Dmy => (digits(c)?, digits(b)?, digits(a)?),
            Order::Mdy => (digits(c)?, digits(a)?, digits(b)?),
        }
    } else {
        return None;
    };
    let lower = time.trim().to_ascii_lowercase().replace('.', "");
    let (clock, meridiem) = match lower.strip_suffix("am") {
        Some(rest) => (rest, Some(false)),
        None => match lower.strip_suffix("pm") {
            Some(rest) => (rest, Some(true)),
            None => (lower.as_str(), None),
        },
    };
    let fields: Vec<&str> = clock.trim().split(':').collect();
    if !(2..=3).contains(&fields.len()) {
        return None;
    }
    let mut hms = fields.iter().map(|f| {
        let f = f.trim();
        if (1..=2).contains(&f.len()) && f.bytes().all(|b| b.is_ascii_digit()) {
            f.parse::<i32>().ok()
        } else {
            None
        }
    });
    let mut hour = hms.next()??;
    let min = hms.next()??;
    let sec = hms.next().unwrap_or(Some(0))?;
    if let Some(pm) = meridiem {
        if !(1..=12).contains(&hour) {
            return None;
        }
        hour = hour % 12 + if pm { 12 } else { 0 };
    }
    DateTime::new(
        i16::try_from(y).ok()?,
        i8::try_from(m).ok()?,
        i8::try_from(d).ok()?,
        i8::try_from(hour).ok()?,
        i8::try_from(min).ok()?,
        i8::try_from(sec).ok()?,
        0,
    )
    .ok()
}

/// Every reading in a LibreView glucose export, local times read in `zone`.
///
/// Refuses a file with no header row, with a sentence the person can act
/// on. Inside the file, a row whose type or value or date cannot be read is
/// counted in [`Batch::rejected`], and a record type that is not
/// glucose (ketones, insulin, food, notes) in [`Batch::skipped`].
pub(crate) fn libreview_csv(text: &str, zone: &TimeZone) -> Result<Batch, ConnectorError> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let rows: Vec<Vec<String>> = text.lines().map(split_line).collect();
    let Some(header_at) = find_header(&rows) else {
        return Err(ConnectorError::refused(
            "that is not a LibreView glucose export: no header row with \"Device Timestamp\" and \
             \"Record Type\" was found",
        ));
    };
    let header = &rows[header_at];
    let mmol = |i: usize| header.get(i).is_some_and(|h| h.to_ascii_lowercase().contains("mmol"));
    let historic = if mmol(4) { "mmol/L" } else { "mg/dL" };
    let strip = match header.get(14) {
        Some(h) if !h.trim().is_empty() => {
            if mmol(14) {
                "mmol/L"
            } else {
                "mg/dL"
            }
        }
        _ => historic,
    };

    let mut batch = Batch::default();
    // Readings waiting for the file's date order: (when, value, unit, source).
    let mut pending: Vec<(&str, f64, &'static str, String)> = Vec::new();
    for row in &rows[header_at + 1..] {
        if row.iter().all(|c| c.trim().is_empty()) {
            continue;
        }
        let cell = |i: usize| row.get(i).map(|c| c.trim()).unwrap_or("");
        let Ok(kind) = cell(3).parse::<i64>() else {
            batch.rejected += 1;
            continue;
        };
        let (index, unit) = match kind {
            0 => (4, historic),
            1 => (5, historic),
            2 => (14, strip),
            3 => skip_row(&mut batch, "ketone"),
            4 => skip_row(&mut batch, "insulin"),
            5 => skip_row(&mut batch, "food"),
            6 => skip_row(&mut batch, "notes"),
            n => skip_row(&mut batch, &format!("record type {n}")),
        };
        if index == 0 {
            continue;
        }
        let Some(value) = glucose_value(cell(index)) else {
            batch.rejected += 1;
            continue;
        };
        let device: String = cell(0).chars().take(100).collect();
        let source = if device.is_empty() { DEVICE.to_string() } else { device };
        pending.push((cell(2), value, unit, source));
    }

    let order = choose_order(pending.iter().map(|p| p.0), zone);
    for (when, value, unit, source) in pending {
        let placed = parse_stamp(when, order).and_then(|dt| place(minute(dt), zone));
        let Some((start, offset_min)) = placed else {
            batch.rejected += 1;
            continue;
        };
        batch.readings.push(Reading {
            metric: METRIC.into(),
            start,
            end: start,
            value,
            unit: unit.into(),
            device: source,
            offset_min,
        });
    }
    Ok(batch)
}

/// Counts a passed-over record type and answers `(0, "")`, which the caller
/// reads as "no glucose here".
fn skip_row(batch: &mut Batch, what: &str) -> (usize, &'static str) {
    *batch.skipped.entry(what.to_string()).or_insert(0) += 1;
    (0, "")
}

/// A glucose cell: a positive number, with a comma accepted as the decimal
/// mark. `LO`, `HI` and an empty cell are not readings.
fn glucose_value(cell: &str) -> Option<f64> {
    let cell = cell.trim();
    let value: f64 = if cell.contains('.') {
        cell.parse().ok()?
    } else {
        cell.replacen(',', ".", 1).parse().ok()?
    };
    (value.is_finite() && value > 0.0).then_some(value)
}

/// Decide day-first or month-first once for the whole file.
fn choose_order<'a>(whens: impl Iterator<Item = &'a str>, zone: &TimeZone) -> Order {
    let whens: Vec<&str> = whens.collect();
    let now = Timestamp::now();
    // For one order: how many rows are real dates, and the newest of them.
    let tally = |order: Order| {
        let times: Vec<Timestamp> = whens
            .iter()
            .filter_map(|w| parse_stamp(w, order))
            .filter_map(|dt| place(dt, zone))
            .map(|(ts, _)| ts)
            .collect();
        (times.len(), times.into_iter().max())
    };
    let (dmy, mdy) = (tally(Order::Dmy), tally(Order::Mdy));
    let total = whens.len();
    match (dmy.0 == total, mdy.0 == total) {
        (true, false) => Order::Dmy,
        (false, true) => Order::Mdy,
        (true, true) => {
            let future = |t: Option<Timestamp>| t.is_some_and(|t| t > now);
            // A twelve-hour clock is LibreView's American format, which puts
            // the month first; everywhere else it writes the day first.
            let twelve_hour = whens.iter().any(|w| {
                let w = w.to_ascii_lowercase();
                w.contains("am") || w.contains("pm") || w.contains("a.m") || w.contains("p.m")
            });
            match (future(dmy.1), future(mdy.1)) {
                (true, false) => Order::Mdy,
                (false, true) => Order::Dmy,
                _ if twelve_hour => Order::Mdy,
                _ => Order::Dmy,
            }
        }
        (false, false) => {
            if mdy.0 > dmy.0 {
                Order::Mdy
            } else {
                Order::Dmy
            }
        }
    }
}

/// A local wall time in `zone`: a time the clock skips moves forward, a
/// repeated one takes the earlier. The offset is the zone's, in minutes.
fn place(dt: DateTime, zone: &TimeZone) -> Option<(Timestamp, i16)> {
    let zoned = zone.to_ambiguous_zoned(dt).compatible().ok()?;
    Some((zoned.timestamp(), i16::try_from(zoned.offset().seconds() / 60).ok()?))
}

/// The header row: one whose cells name `Device Timestamp` or `Record Type`;
/// or, in a translated file, the first row whose fourth cell is not a record
/// type but whose next row's is.
fn find_header(rows: &[Vec<String>]) -> Option<usize> {
    let head = &rows[..rows.len().min(10)];
    let named = head.iter().position(|r| {
        r.iter()
            .any(|c| matches!(c.trim().to_lowercase().as_str(), "device timestamp" | "record type"))
    });
    named.or_else(|| {
        let small = |r: &Vec<String>| {
            r.get(3).and_then(|c| c.trim().parse::<u8>().ok()).filter(|n| *n < 10)
        };
        (0..head.len()).find(|&i| {
            small(&rows[i]).is_none() && rows.get(i + 1).is_some_and(|next| small(next).is_some())
        })
    })
}

/// One CSV line into cells. A cell may be double-quoted, with `""` for a
/// quote and commas inside; a quote left open runs to the end of the line.
fn split_line(line: &str) -> Vec<String> {
    let mut cells = Vec::new();
    let mut cell = String::new();
    let mut quoted = false;
    let mut chars = line.trim_end_matches('\r').chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                cell.push('"');
                chars.next();
            }
            '"' => quoted = !quoted,
            ',' if !quoted => cells.push(std::mem::take(&mut cell)),
            c => cell.push(c),
        }
    }
    cells.push(cell);
    cells
}

#[cfg(test)]
mod tests {
    use super::*;
    use jatayu_sources::ErrorKind;
    use serde_json::json;

    fn ts(s: &str) -> Timestamp {
        s.parse().unwrap()
    }

    fn item(factory: &str, local: &str, mg: Value) -> Value {
        json!({"FactoryTimestamp": factory, "Timestamp": local, "type": 1,
               "ValueInMgPerDl": mg, "Value": 6.4, "GlucoseUnits": 0})
    }

    #[test]
    fn patients_zero_one_two_and_missing_names() {
        assert!(patients(&json!({"status": 0, "data": []})).is_empty());
        assert!(patients(&json!({"status": 0})).is_empty());
        let one = patients(
            &json!({"data": [{"patientId": "p1", "firstName": "Ada", "lastName": "Lovelace"}]}),
        );
        assert_eq!(one, vec![ConnectChoice { id: "p1".into(), label: "Ada Lovelace".into() }]);
        let many = patients(&json!({"data": [
            {"patientId": "p1", "firstName": "Ada"},
            {"firstName": "No", "lastName": "Id"},
            {"patientId": "", "firstName": "Empty"},
            {"patientId": "p2", "firstName": " ", "lastName": "Byron "},
            {"patientId": "p3"},
        ]}));
        let got: Vec<_> = many.iter().map(|p| (p.id.as_str(), p.label.as_str())).collect();
        assert_eq!(got, [("p1", "Ada"), ("p2", "Byron"), ("p3", "FreeStyle Libre")]);
    }

    #[test]
    fn graph_reads_history_and_live_reading() {
        let body = json!({"status": 0, "data": {
        "connection": {"glucoseMeasurement":
            item("12/30/2022 4:52:41 PM", "12/30/2022 5:52:41 PM", json!(120))},
        "activeSensors": [],
        "graphData": [
            item("12/30/2022 4:47:40 PM", "12/30/2022 5:47:40 PM", json!(115)),
            item("12/30/2022 4:42:40 PM", "12/30/2022 5:42:40 PM", json!(112.0)),
        ]}});
        let batch = graph(&body);
        assert_eq!(batch.readings.len(), 3);
        assert_eq!(batch.rejected, 0);
        let first = &batch.readings[0];
        assert_eq!(first.metric, METRIC);
        assert_eq!(first.value, 115.0);
        assert_eq!(first.unit, "mg/dL");
        assert_eq!(first.device, DEVICE);
        assert_eq!(first.start, ts("2022-12-30T16:47:00Z"));
        assert_eq!(first.end, first.start);
        assert_eq!(first.offset_min, 60);
        assert_eq!(batch.readings[2].value, 120.0);
        assert_eq!(batch.readings[2].start, ts("2022-12-30T16:52:00Z"));
    }

    #[test]
    fn graph_offsets_across_midnight_and_half_hours() {
        // US Eastern, local clock on the previous day.
        let a = graph(&json!({"data": {"graphData": [
            item("1/1/2023 2:10:05 AM", "12/31/2022 9:10:05 PM", json!(90))]}}));
        assert_eq!(a.readings[0].offset_min, -300);
        assert_eq!(a.readings[0].start, ts("2023-01-01T02:10:00Z"));
        // India, +5:30, and a clock a few seconds out rounds to the quarter hour.
        let b = graph(&json!({"data": {"graphData": [
            item("6/15/2024 6:30:00 PM", "6/16/2024 12:00:07 AM", json!(90))]}}));
        assert_eq!(b.readings[0].offset_min, 330);
    }

    #[test]
    fn graph_twelve_hour_edges_and_zero_padding() {
        let batch = graph(&json!({"data": {"graphData": [
            item("1/2/2023 12:05:00 AM", "1/2/2023 12:05:00 AM", json!(100)),
            item("1/2/2023 12:05:00 PM", "1/2/2023 12:05:00 PM", json!(101)),
            item("01/02/2023 01:05:09 PM", "01/02/2023 01:05:09 PM", json!(102)),
        ]}}));
        let starts: Vec<_> = batch.readings.iter().map(|s| s.start).collect();
        assert_eq!(
            starts,
            [ts("2023-01-02T00:05:00Z"), ts("2023-01-02T12:05:00Z"), ts("2023-01-02T13:05:00Z")]
        );
    }

    #[test]
    fn graph_rejects_bad_items_and_keeps_the_rest() {
        let mut no_local = item("1/2/2023 3:00:00 PM", "", json!(95));
        no_local.as_object_mut().unwrap().remove("Timestamp");
        let far = item("1/2/2023 3:00:00 PM", "1/3/2023 11:00:00 PM", json!(96));
        let batch = graph(&json!({"data": {"graphData": [
            item("garbage", "1/2/2023 3:00:00 PM", json!(100)),
            item("1/2/2023 3:00:00 PM", "1/2/2023 3:00:00 PM", json!(0)),
            item("1/2/2023 3:00:00 PM", "1/2/2023 3:00:00 PM", json!("LO")),
            item("1/2/2023 3:00:00 PM", "1/2/2023 3:00:00 PM", Value::Null),
            no_local,
            far,
        ]}}));
        assert_eq!(batch.rejected, 4);
        assert_eq!(batch.readings.len(), 2);
        assert_eq!(batch.readings[0].offset_min, 0);
        assert_eq!(batch.readings[1].offset_min, 0, "32 hours away is not an offset");
    }

    #[test]
    fn graph_without_data_is_empty() {
        for body in [json!({"status": 0}), json!({"status": 0, "data": {}}), json!([])] {
            let batch = graph(&body);
            assert!(batch.readings.is_empty());
            assert_eq!(batch.rejected, 0);
        }
    }

    const HEADER: &str = "Device,Serial Number,Device Timestamp,Record Type,Historic Glucose \
        mg/dL,Scan Glucose mg/dL,Non-numeric Rapid-Acting Insulin,Rapid-Acting Insulin (units),\
        Non-numeric Food,Carbohydrates (grams),Carbohydrates (servings),Non-numeric Long-Acting \
        Insulin,Long-Acting Insulin (units),Notes,Strip Glucose mg/dL,Ketone mmol/L,Meal Insulin \
        (units),Correction Insulin (units),User Change Insulin (units)";

    fn file(rows: &[&str]) -> String {
        let mut s =
            String::from("Glucose Data,Generated on,30-05-2025 09:31 UTC,Generated by,Someone\n");
        s.push_str(HEADER);
        for r in rows {
            s.push('\n');
            s.push_str(r);
        }
        s
    }

    fn utc() -> TimeZone {
        TimeZone::UTC
    }

    #[test]
    fn csv_mgdl_day_first_with_bom_and_crlf() {
        let text = format!(
            "\u{feff}{}\n",
            file(&[
                "FreeStyle Libre 3,ABC123,20-09-2026 14:44,0,76,,,,,,,,,,,,,,",
                "FreeStyle Libre 3,ABC123,20-09-2026 14:49,0,\"78\",,,,,,,,,,,,,,",
                "",
                "FreeStyle Libre 3,ABC123,20-09-2026 14:52,1,,81,,,,,,,,,,,,,",
            ])
            .replace('\n', "\r\n")
        );
        let batch =
            libreview_csv(&text, &TimeZone::posix("CET-1CEST,M3.5.0,M10.5.0/3").unwrap()).unwrap();
        assert_eq!(batch.readings.len(), 3);
        assert_eq!(batch.rejected, 0);
        assert!(batch.skipped.is_empty());
        let s = &batch.readings[0];
        assert_eq!(
            (s.value, s.unit.as_str(), s.device.as_str()),
            (76.0, "mg/dL", "FreeStyle Libre 3")
        );
        assert_eq!(s.start, ts("2026-09-20T12:44:00Z"));
        assert_eq!(s.offset_min, 120);
        assert_eq!(batch.readings[1].value, 78.0);
        assert_eq!(batch.readings[2].value, 81.0);
    }

    #[test]
    fn csv_us_month_first_twelve_hour() {
        let text = file(&[
            "FreeStyle Libre,S1,09/20/2026 2:44 PM,0,100,,,,,,,,,,,,,,",
            "FreeStyle Libre,S1,09/21/2026 12:05 AM,0,101,,,,,,,,,,,,,,",
            "FreeStyle Libre,S1,09/21/2026 12:10 pm,0,102,,,,,,,,,,,,,,",
            "FreeStyle Libre,S1,9/21/2026 1:15:30 p.m.,0,103,,,,,,,,,,,,,,",
        ]);
        let batch = libreview_csv(&text, &utc()).unwrap();
        let got: Vec<_> = batch.readings.iter().map(|s| s.start).collect();
        assert_eq!(
            got,
            [
                ts("2026-09-20T14:44:00Z"),
                ts("2026-09-21T00:05:00Z"),
                ts("2026-09-21T12:10:00Z"),
                ts("2026-09-21T13:15:00Z")
            ]
        );
    }

    #[test]
    fn csv_year_first_and_separators() {
        let text = file(&[
            "D,S,2026.09.20 08:05,0,100,,,,,,,,,,,,,,",
            "D,S,2026/09/20  08:10:59,0,101,,,,,,,,,,,,,,",
        ]);
        let batch = libreview_csv(&text, &utc()).unwrap();
        assert_eq!(batch.readings[0].start, ts("2026-09-20T08:05:00Z"));
        assert_eq!(batch.readings[1].start, ts("2026-09-20T08:10:00Z"));
    }

    #[test]
    fn csv_mmol_unit_comes_from_the_header() {
        let text = file(&["D,S,20-09-2026 14:44,0,4.2,,,,,,,,,,,,,,"])
            .replace("Historic Glucose mg/dL", "Historic Glucose mmol/L")
            .replace("Strip Glucose mg/dL", "Strip Glucose mmol/L");
        let batch = libreview_csv(&text, &utc()).unwrap();
        assert_eq!(batch.readings[0].unit, "mmol/L");
        assert_eq!(batch.readings[0].value, 4.2);
        // A comma decimal mark, quoted.
        let comma = text.replace("0,4.2,", "0,\"4,6\",");
        assert_eq!(libreview_csv(&comma, &utc()).unwrap().readings[0].value, 4.6);
    }

    #[test]
    fn csv_date_order_is_settled_once_for_the_file() {
        // 05-04 alone could be either, but the 25th only reads day-first.
        let text = file(&[
            "D,S,05-04-2025 10:00,0,100,,,,,,,,,,,,,,",
            "D,S,25-04-2025 10:00,0,101,,,,,,,,,,,,,,",
        ]);
        let batch = libreview_csv(&text, &utc()).unwrap();
        assert_eq!(batch.rejected, 0);
        assert_eq!(batch.readings[0].start, ts("2025-04-05T10:00:00Z"));
        // And the same ambiguous pair with a 25 in the month slot reads month-first.
        let text = file(&[
            "D,S,04-05-2025 10:00,0,100,,,,,,,,,,,,,,",
            "D,S,04-25-2025 10:00,0,101,,,,,,,,,,,,,,",
        ]);
        let batch = libreview_csv(&text, &utc()).unwrap();
        assert_eq!(batch.readings[0].start, ts("2025-04-05T10:00:00Z"));
    }

    #[test]
    fn csv_ambiguous_dates_with_a_twelve_hour_clock_read_month_first() {
        let text = "Glucose Data,Generated on,01-12-2026 09:00 AM UTC,Generated by,Someone\n\
                    Device,Serial Number,Device Timestamp,Record Type,Historic Glucose mg/dL\n\
                    FreeStyle Libre 3,SN,01-05-2026 9:15 PM,0,101\n";
        let batch = libreview_csv(text, &TimeZone::UTC).unwrap();
        let when = batch.readings[0].start.to_zoned(TimeZone::UTC);
        assert_eq!((when.month(), when.day(), when.hour()), (1, 5, 21));
    }

    #[test]
    fn csv_ambiguous_dates_prefer_day_first_and_not_the_future() {
        let text = file(&["D,S,04-05-2025 10:00,0,100,,,,,,,,,,,,,,"]);
        let batch = libreview_csv(&text, &utc()).unwrap();
        assert_eq!(batch.readings[0].start, ts("2025-05-04T10:00:00Z"));
        // 02-11 is 2 Nov (past) either way round in 2099? Both future: tie goes day-first.
        let future = file(&["D,S,02-11-2099 10:00,0,100,,,,,,,,,,,,,,"]);
        let batch = libreview_csv(&future, &utc()).unwrap();
        assert_eq!(batch.readings[0].start, ts("2099-11-02T10:00:00Z"));
    }

    #[test]
    fn csv_unreadable_dates_count_as_rejected() {
        let text = file(&[
            "D,S,25-04-2025 10:00,0,100,,,,,,,,,,,,,,",
            "D,S,04-25-2025 10:00,0,101,,,,,,,,,,,,,,",
            "D,S,not a date,0,102,,,,,,,,,,,,,,",
        ]);
        let batch = libreview_csv(&text, &utc()).unwrap();
        assert_eq!(batch.readings.len(), 1);
        assert_eq!(batch.rejected, 2);
    }

    #[test]
    fn csv_record_types() {
        let text = file(&[
            "D,S,20-09-2026 08:00,1,,90,,,,,,,,,,,,,",
            "D,S,20-09-2026 08:01,2,,,,,,,,,,,110,,,,",
            "D,S,20-09-2026 08:02,3,,,,,,,,,,,,1.2,,,",
            "D,S,20-09-2026 08:03,4,,,,,,,,,,,,,,,",
            "D,S,20-09-2026 08:04,5,,,,,,,,,,,,,,,",
            "D,S,20-09-2026 08:05,6,,,,,,,,,,,,,,,",
            "D,S,20-09-2026 08:06,9,,,,,,,,,,,,,,,",
            "D,S,20-09-2026 08:07,0,LO,,,,,,,,,,,,,,",
            "D,S,20-09-2026 08:08,0,HI,,,,,,,,,,,,,,",
            "D,S,20-09-2026 08:09,0,,,,,,,,,,,,,,,",
            "D,S,20-09-2026 08:10,0,0,,,,,,,,,,,,,,",
            "D,S,20-09-2026 08:11,x,5,,,,,,,,,,,,,,",
            ",,20-09-2026 08:12,0,77,,,,,,,,,,,,,,",
        ]);
        let batch = libreview_csv(&text, &utc()).unwrap();
        let values: Vec<_> = batch.readings.iter().map(|s| s.value).collect();
        assert_eq!(values, [90.0, 110.0, 77.0]);
        assert_eq!(batch.readings[2].device, DEVICE);
        assert_eq!(batch.rejected, 5);
        let skipped: Vec<_> = batch.skipped.iter().map(|(k, v)| (k.as_str(), *v)).collect();
        assert_eq!(
            skipped,
            [("food", 1), ("insulin", 1), ("ketone", 1), ("notes", 1), ("record type 9", 1)]
        );
    }

    #[test]
    fn csv_clock_changes_in_london() {
        let london = TimeZone::posix("GMT0BST,M3.5.0/1,M10.5.0").unwrap();
        let text = file(&[
            // 01:30 on 29 March 2026 does not exist: moved forward to 02:30 BST.
            "D,S,29-03-2026 01:30,0,100,,,,,,,,,,,,,,",
            // 01:30 on 25 October 2026 happens twice: the earlier, still BST.
            "D,S,25-10-2026 01:30,0,101,,,,,,,,,,,,,,",
            "D,S,25-10-2026 03:00,0,102,,,,,,,,,,,,,,",
        ]);
        let batch = libreview_csv(&text, &london).unwrap();
        assert_eq!(batch.readings[0].start, ts("2026-03-29T01:30:00Z"));
        assert_eq!(batch.readings[0].offset_min, 60);
        assert_eq!(batch.readings[1].start, ts("2026-10-25T00:30:00Z"));
        assert_eq!(batch.readings[1].offset_min, 60);
        assert_eq!(batch.readings[2].start, ts("2026-10-25T03:00:00Z"));
        assert_eq!(batch.readings[2].offset_min, 0);
    }

    #[test]
    fn csv_translated_header_is_found_by_position() {
        let text = "Glukosewerte,Erstellt am,30-05-2025 09:31 UTC,Erstellt von,Jemand\n\
            Gerät,Seriennummer,Gerätezeitstempel,Aufzeichnungstyp,Glukosewert-Verlauf mmol/L,\
            Glukose-Scan mmol/L,Insulin,Einheiten\n\
            FreeStyle Libre 2,XYZ,20.09.2026 14:44,0,5.1,,,\n\
            FreeStyle Libre 2,XYZ,20.09.2026 14:49,1,,5.3,,\n";
        let batch =
            libreview_csv(text, &TimeZone::posix("CET-1CEST,M3.5.0,M10.5.0/3").unwrap()).unwrap();
        assert_eq!(batch.readings.len(), 2);
        assert_eq!(batch.readings[0].unit, "mmol/L");
        assert_eq!(batch.readings[0].start, ts("2026-09-20T12:44:00Z"));
        assert_eq!(batch.readings[1].value, 5.3);
    }

    #[test]
    fn csv_header_only_is_empty_and_other_text_is_refused() {
        let batch = libreview_csv(&file(&[]), &utc()).unwrap();
        assert!(batch.readings.is_empty());
        for text in ["", "hello world", "a,b,c\n1,2,3\n", "{\"data\": []}"] {
            let err = libreview_csv(text, &utc()).unwrap_err();
            assert_eq!(err.kind, ErrorKind::Refused);
            assert!(err.words.contains("not a LibreView glucose export"));
        }
    }

    #[test]
    fn csv_cells_with_quotes_and_commas() {
        assert_eq!(split_line("a,\"b,c\",\"d\"\"e\",,f\r"), ["a", "b,c", "d\"e", "", "f"]);
        assert_eq!(split_line("\"open,never closed"), ["open,never closed"]);
    }
}
