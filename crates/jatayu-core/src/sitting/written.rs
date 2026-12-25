//! Sets as people write them: "5×5 @ 140 kg", "3x8-10 60kg", "3 × 60 s",
//! "20 min". A goal's plan wrote its sessions this way before a session's items
//! had fields of their own, and plans still arrive in words.

use super::PlannedSets;

const POUND: f64 = 0.453_592_37;

/// What some words about sets came to.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Written {
    pub planned: PlannedSets,
    /// How long to rest between them, when it was said: "5×5 @ 140 kg, rest 3
    /// min".
    pub rest_seconds: Option<u32>,
}

/// The sets some words mean, or `None` when they are not sets. Only what is
/// understood whole counts: "5×5, then stretch" is a thing to do, not five sets
/// of five.
pub fn parse_sets(text: &str) -> Option<Written> {
    let mut words = Words::new(text);
    let mut out = PlannedSets::default();

    // Up to two numbers with a times between: sets, then reps or a time.
    let first = words.number()?;
    if words.eat(&["×", "x", "*", "sets of", "sets x", "sets ×", "sets"]) {
        out.sets = whole(first, 20)?;
        let second = words.number()?;
        // "8-10": the top of the range is what is aimed for.
        let second = if words.eat(&["-", "–", "to"]) { words.number()? } else { second };
        match words.unit() {
            Some(Unit::Seconds(each)) => out.seconds = whole(second * each, 8 * 3600),
            Some(Unit::Metres(each)) => out.metres = Some(second * each),
            Some(Unit::Kilograms(_)) => return None,
            None => {
                words.eat(&["reps", "rep"]);
                out.reps = Some(whole(second, 1000)?);
            }
        }
    } else {
        // One number needs a unit to mean anything: "20 min", "5 km".
        out.sets = 1;
        match words.unit()? {
            Unit::Seconds(each) => out.seconds = whole(first * each, 8 * 3600),
            Unit::Metres(each) => out.metres = Some(first * each),
            Unit::Kilograms(_) => return None,
        }
    }

    words.eat(&["each side", "per side", "each leg", "each arm", "each"]);
    words.eat(&["@", "at", "with", ",", "·"]);
    if let Some(weight) = words.number() {
        match words.unit() {
            Some(Unit::Kilograms(each)) => out.weight_kg = Some(weight * each),
            _ => return None,
        }
    }
    words.eat(&[",", "·", "with"]);
    let mut rest_seconds = None;
    if words.eat(&["rest"]) {
        let rest = words.number()?;
        let Some(Unit::Seconds(each)) = words.unit() else { return None };
        rest_seconds = whole(rest * each, 3600);
        words.eat(&["between sets", "between"]);
    }
    words.done().then_some(Written { planned: out, rest_seconds })
}

fn whole(n: f64, max: u32) -> Option<u32> {
    let n = n.round();
    (n >= 1.0 && n <= f64::from(max)).then_some(n as u32)
}

enum Unit {
    Seconds(f64),
    Metres(f64),
    Kilograms(f64),
}

struct Words {
    text: String,
}

impl Words {
    fn new(text: &str) -> Self {
        Self { text: text.trim().trim_end_matches('.').to_lowercase() }
    }

    fn done(&self) -> bool {
        self.text.is_empty()
    }

    fn drop(&mut self, bytes: usize) {
        self.text = self.text[bytes..].trim_start().to_string();
    }

    fn number(&mut self) -> Option<f64> {
        let mut end = 0;
        let mut dots = 0;
        for (i, c) in self.text.char_indices() {
            if c == '.' && dots == 0 && i > 0 {
                dots += 1;
            } else if !c.is_ascii_digit() {
                break;
            }
            end = i + 1;
        }
        let n = self.text.get(..end)?.parse().ok()?;
        self.drop(end);
        Some(n)
    }

    /// Take the first of `words` it starts with. A word made of letters has to
    /// end there: "at" is not the start of "attempt".
    fn eat(&mut self, words: &[&str]) -> bool {
        for word in words {
            if let Some(after) = self.text.strip_prefix(word) {
                let letters = word.chars().next_back().is_some_and(char::is_alphabetic);
                // "5x5": a times sign may stand against a number.
                if letters && after.chars().next().is_some_and(char::is_alphabetic) {
                    continue;
                }
                let bytes = word.len();
                self.drop(bytes);
                return true;
            }
        }
        false
    }

    fn unit(&mut self) -> Option<Unit> {
        const UNITS: &[(&[&str], Unit)] = &[
            (&["seconds", "second", "secs", "sec", "s"], Unit::Seconds(1.0)),
            (&["minutes", "minute", "mins", "min"], Unit::Seconds(60.0)),
            (&["hours", "hour", "h"], Unit::Seconds(3600.0)),
            (&["kilometers", "kilometres", "km", "k"], Unit::Metres(1000.0)),
            (&["miles", "mile", "mi"], Unit::Metres(1609.344)),
            (&["meters", "metres", "m"], Unit::Metres(1.0)),
            (&["kilograms", "kgs", "kg"], Unit::Kilograms(1.0)),
            (&["pounds", "lbs", "lb"], Unit::Kilograms(POUND)),
        ];
        for (words, unit) in UNITS {
            if self.eat(words) {
                return Some(match unit {
                    Unit::Seconds(n) => Unit::Seconds(*n),
                    Unit::Metres(n) => Unit::Metres(*n),
                    Unit::Kilograms(n) => Unit::Kilograms(*n),
                });
            }
        }
        None
    }
}

/// Sets in words, as a plan has always written them: "5×5 @ 140 kg".
pub fn sets_words(planned: &PlannedSets) -> String {
    let number = |n: f64| {
        let rounded = (n * 100.0).round() / 100.0;
        format!("{rounded}")
    };
    let each = match (planned.reps, planned.seconds, planned.metres) {
        (Some(reps), _, _) => reps.to_string(),
        (_, Some(s), _) if s >= 60 && s % 60 == 0 => format!("{} min", s / 60),
        (_, Some(s), _) => format!("{s} s"),
        (_, _, Some(m)) if m >= 1000.0 => format!("{} km", number(m / 1000.0)),
        (_, _, Some(m)) => format!("{} m", number(m)),
        _ => String::new(),
    };
    let mut out = match (planned.sets, each.as_str(), planned.reps) {
        (0 | 1, each, None) if !each.is_empty() => each.to_string(),
        (sets, "", _) => format!("{sets} sets"),
        (sets, each, Some(_)) => format!("{sets}×{each}"),
        (sets, each, None) => format!("{sets} × {each}"),
    };
    if let Some(weight) = planned.weight_kg {
        out.push_str(&format!(" @ {} kg", number(weight)));
    }
    out
}
