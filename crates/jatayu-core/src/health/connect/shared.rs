//! Date and unit helpers shared by the Apple export and phone Health readers.

use jiff::Timestamp;
use jiff::civil::DateTime;
use jiff::tz::Offset;

/// `2024-02-06 14:30:00 -0800` → the instant and its offset in minutes.
///
/// Also reads RFC 3339 (`2024-02-06T14:30:00-08:00`, `...Z`, with
/// fractional seconds), which is what a FHIR file or a GPX track writes. A
/// time with no offset is refused rather than guessed at: assuming UTC would
/// put a reading hours away from the day it was taken on.
pub fn parse_date(s: &str) -> Option<(Timestamp, i16)> {
    let s = s.trim();
    let field = |from: usize, to: usize| -> Option<i32> {
        let digits = s.get(from..to)?;
        if digits.bytes().all(|b| b.is_ascii_digit()) { digits.parse().ok() } else { None }
    };
    let byte_is = |i: usize, want: &[u8]| s.as_bytes().get(i).is_some_and(|b| want.contains(b));
    if !(byte_is(4, b"-")
        && byte_is(7, b"-")
        && byte_is(10, b" Tt")
        && byte_is(13, b":")
        && byte_is(16, b":"))
    {
        return None;
    }
    let mut rest = s.get(19..)?;
    let mut nanos = 0;
    if let Some(fraction) = rest.strip_prefix('.') {
        let digits = fraction.bytes().take_while(u8::is_ascii_digit).count();
        // Nanoseconds: the first nine digits, padded on the right.
        let kept = &fraction[..digits.min(9)];
        nanos = kept.parse::<i32>().ok()? * 10i32.pow(9 - kept.len() as u32);
        rest = &fraction[digits..];
    }
    let datetime = DateTime::new(
        i16::try_from(field(0, 4)?).ok()?,
        i8::try_from(field(5, 7)?).ok()?,
        i8::try_from(field(8, 10)?).ok()?,
        i8::try_from(field(11, 13)?).ok()?,
        i8::try_from(field(14, 16)?).ok()?,
        i8::try_from(field(17, 19)?).ok()?,
        nanos,
    )
    .ok()?;
    let seconds = offset_seconds(rest)?;
    let instant = Offset::from_seconds(seconds).ok()?.to_timestamp(datetime).ok()?;
    Some((instant, i16::try_from(seconds / 60).ok()?))
}

/// `Z`, `-0800`, `+05:30` or `+01` as seconds east of UTC.
fn offset_seconds(s: &str) -> Option<i32> {
    let s = s.trim();
    if s.eq_ignore_ascii_case("z") || s.eq_ignore_ascii_case("utc") {
        return Some(0);
    }
    let sign = match s.as_bytes().first()? {
        b'+' => 1,
        b'-' => -1,
        _ => return None,
    };
    let digits: String = s[1..].chars().filter(|c| *c != ':').collect();
    if !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let (hours, minutes) = match digits.len() {
        2 => (digits.parse::<i32>().ok()?, 0),
        4 => (digits[..2].parse::<i32>().ok()?, digits[2..].parse::<i32>().ok()?),
        _ => return None,
    };
    (minutes < 60).then_some(sign * (hours * 3600 + minutes * 60))
}

/// Energy in kilocalories. Empty means kilocalories already. `None` for a
/// unit this does not know.
pub(crate) fn energy_kcal(value: f64, unit: &str) -> Option<f64> {
    match unit.trim() {
        "" | "kcal" | "Cal" | "kilocalorie" | "kilocalories" => Some(value),
        "cal" => Some(value / 1000.0),
        "kJ" | "kj" => Some(value / 4.184),
        "J" => Some(value / 4184.0),
        _ => None,
    }
}

/// A length in metres. `None` for a unit this does not know, and for no unit
/// at all: a distance of 5 might be kilometres or miles.
pub(crate) fn length_m(value: f64, unit: &str) -> Option<f64> {
    let factor = match unit.trim().to_ascii_lowercase().as_str() {
        "m" | "meter" | "meters" | "metre" | "metres" => 1.0,
        "km" | "kilometer" | "kilometers" | "kilometre" | "kilometres" => 1000.0,
        "mi" | "mile" | "miles" => 1609.344,
        "yd" | "yard" | "yards" => 0.9144,
        "ft" | "foot" | "feet" => 0.3048,
        "cm" => 0.01,
        "in" | "inch" | "inches" => 0.0254,
        _ => return None,
    };
    Some(value * factor)
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::Timestamp;

    fn at(s: &str) -> Timestamp {
        s.parse().unwrap()
    }

    fn near(got: Option<f64>, want: f64) -> bool {
        got.is_some_and(|v| (v - want).abs() < 1e-9)
    }

    #[test]
    fn dates_in_the_apps_format_carry_their_offset() {
        let (t, offset) = parse_date("2024-02-06 14:30:00 -0800").unwrap();
        assert_eq!(t, at("2024-02-06T22:30:00Z"));
        assert_eq!(offset, -480);
        let (t, offset) = parse_date("2024-02-06 08:00:00 +0530").unwrap();
        assert_eq!(t, at("2024-02-06T02:30:00Z"));
        assert_eq!(offset, 330);
    }

    #[test]
    fn rfc_3339_dates_are_read_too() {
        let (t, offset) = parse_date("2024-02-06T14:30:00-08:00").unwrap();
        assert_eq!(t, at("2024-02-06T22:30:00Z"));
        assert_eq!(offset, -480);
        assert_eq!(parse_date("2024-02-06T14:30:00Z"), Some((at("2024-02-06T14:30:00Z"), 0)));
        let (t, _) = parse_date("2024-02-06T14:30:00.250+01:00").unwrap();
        assert_eq!(t, at("2024-02-06T13:30:00.25Z"));
    }

    #[test]
    fn a_date_that_is_not_one_is_none() {
        for bad in [
            "",
            "yesterday",
            "2024-02-06",
            "2024-02-06 14:30:00",
            "2024-13-06 14:30:00 -0800",
            "2024-02-06 14:30:00 PST",
            "2024-02-06 14:3é:00 -0800",
        ] {
            assert_eq!(parse_date(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn units_become_kilocalories_and_metres() {
        assert_eq!(energy_kcal(100.0, "kcal"), Some(100.0));
        assert!(near(energy_kcal(418.4, "kJ"), 100.0));
        assert_eq!(energy_kcal(5.0, "furlongs"), None);
        assert!(near(length_m(5.0, "km"), 5000.0));
        assert!(near(length_m(1.0, "mi"), 1609.344));
        assert!(near(length_m(1234.0, "cm"), 12.34));
        assert_eq!(length_m(5.0, ""), None);
    }
}
