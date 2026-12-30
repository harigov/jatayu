//! Numbers as a person says them, in English, for a voice whose model reads
//! figures badly: "$5.50" as "five dollars and fifty cents", "1987" as
//! "nineteen eighty-seven", "B12" as "B twelve".
//!
//! Which voices are handed words is their
//! [`Dialect`](super::script::Dialect)'s to say. Pure text in, text out, and
//! everything that is not a number, a sign or unit belonging to one, or a dash
//! between two, comes through byte for byte. A date written `2026-11-21` is
//! left as it is: its parts are not numbers to be counted.

/// The fewest digits, written with no commas, that are a phone number or an
/// account rather than a quantity, and so are read one by one.
const LONG_RUN: usize = 7;

/// The most digits read as one quantity: to the hundreds of trillions.
const MOST_DIGITS: usize = 15;

/// The years a bare four figures are taken for.
const YEARS: std::ops::RangeInclusive<u64> = 1100..=2099;

const ONES: [&str; 20] = [
    "zero",
    "one",
    "two",
    "three",
    "four",
    "five",
    "six",
    "seven",
    "eight",
    "nine",
    "ten",
    "eleven",
    "twelve",
    "thirteen",
    "fourteen",
    "fifteen",
    "sixteen",
    "seventeen",
    "eighteen",
    "nineteen",
];

const TENS: [&str; 10] =
    ["", "", "twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety"];

/// A currency's sign, and what one and several of it and of its hundredth are
/// called.
struct Currency {
    sign: char,
    unit: [&'static str; 2],
    hundredth: [&'static str; 2],
}

const CURRENCIES: [Currency; 4] = [
    Currency { sign: '$', unit: ["dollar", "dollars"], hundredth: ["cent", "cents"] },
    Currency { sign: '€', unit: ["euro", "euros"], hundredth: ["cent", "cents"] },
    Currency { sign: '£', unit: ["pound", "pounds"], hundredth: ["penny", "pence"] },
    Currency { sign: '₹', unit: ["rupee", "rupees"], hundredth: ["paisa", "paise"] },
];

/// `text` with its numbers in words.
pub fn in_words(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    while let Some(c) = text[at..].chars().next() {
        let before = text[..at].chars().next_back();
        let Some((said, len)) = number_at(&text[at..], before) else {
            out.push(c);
            at += c.len_utf8();
            continue;
        };
        // Glued to letters, as in "B12" or "10km": they are words apart.
        if c.is_ascii_digit() && before.is_some_and(char::is_alphabetic) {
            out.push(' ');
        }
        out.push_str(&said);
        at += len;
        if text[at..].starts_with(char::is_alphabetic) {
            out.push(' ');
        } else if let Some(len) = range_dash(&text[at..]) {
            out.push_str(" to ");
            at += len;
        }
    }
    out
}

/// The number `rest` starts with, in words, and how many bytes of it that
/// took. `before` is what comes ahead of it.
fn number_at(rest: &str, before: Option<char>) -> Option<(String, usize)> {
    let first = rest.chars().next()?;
    if first.is_ascii_digit() {
        let letter_before = before.is_some_and(char::is_alphabetic);
        return Some(figure(rest, letter_before));
    }
    if let Some(currency) = CURRENCIES.iter().find(|c| c.sign == first) {
        return money(&rest[first.len_utf8()..], currency)
            .map(|(said, len)| (said, first.len_utf8() + len));
    }
    // A sign or a leading point counts only where a number can start: not in
    // "GPT-4", nor after a sentence's full stop.
    if !before.is_none_or(|c| c.is_whitespace() || matches!(c, '(' | '[' | '“' | '"')) {
        return None;
    }
    let after = &rest[first.len_utf8()..];
    // Only a sign with a number straight after it, so that a run of dashes is
    // never walked a sign at a time.
    let signs_a_number =
        after.starts_with(|c: char| c.is_ascii_digit() || CURRENCIES.iter().any(|m| m.sign == c));
    let signed = |word: &str| {
        number_at(after, None).map(|(said, len)| (format!("{word} {said}"), first.len_utf8() + len))
    };
    match first {
        '-' | '−' if signs_a_number => signed("minus"),
        '+' if signs_a_number => phone(after)
            .map(|(said, len)| (format!("plus {said}"), 1 + len))
            .or_else(|| signed("plus")),
        '.' => {
            let digits = leading_digits(after);
            (!digits.is_empty())
                .then(|| (format!("point {}", one_by_one(digits)), 1 + digits.len()))
        }
        _ => None,
    }
}

/// A telephone number written from its country code, its groups apart by
/// spaces or hyphens: each group digit by digit.
fn phone(text: &str) -> Option<(String, usize)> {
    let mut groups = Vec::new();
    let mut len = 0;
    loop {
        let gap = usize::from(!groups.is_empty());
        if gap == 1 && !text[len..].starts_with([' ', '-']) {
            break;
        }
        let digits = leading_digits(&text[len + gap..]);
        if digits.is_empty() {
            break;
        }
        groups.push(digits);
        len += gap + digits.len();
    }
    let count: usize = groups.iter().map(|g| g.len()).sum();
    (count >= LONG_RUN)
        .then(|| (groups.iter().map(|g| one_by_one(g)).collect::<Vec<_>>().join(", "), len))
}

/// The number starting with the digit `rest` starts with: a quantity, a time,
/// an ordinal, a decade, a year, a code.
fn figure(rest: &str, letter_before: bool) -> (String, usize) {
    let (digits, mut len) = integer(rest);
    let commas = len != digits.len();
    let after = &rest[len..];
    if !commas {
        if let Some(found) = time(&digits, rest) {
            return found;
        }
        if let Some(found) = hyphened(rest) {
            return found;
        }
    }
    for suffix in ["st", "nd", "rd", "th"] {
        if ends_word(after, suffix) {
            return (ordinal(&whole(&digits)), len + suffix.len());
        }
    }
    if !commas && matches!(digits.len(), 2 | 4) && digits.ends_with('0') && ends_word(after, "s") {
        let said = match digits.parse() {
            Ok(year) if YEARS.contains(&year) => year_words(year),
            _ => whole(&digits),
        };
        return (plural(&said), len + 1);
    }
    let (fraction, taken) = fraction(after);
    len += taken;
    let percent = rest[len..].starts_with('%');
    let mut said = match digits.parse() {
        Ok(year)
            if !commas
                && !percent
                && !letter_before
                && fraction.is_empty()
                && digits.len() == 4
                && YEARS.contains(&year) =>
        {
            year_words(year)
        }
        _ => quantity(&digits, commas),
    };
    said.push_str(&fraction);
    if percent {
        said.push_str(" percent");
        len += 1;
    }
    (said, len)
}

/// The digits at the front of `text`.
fn leading_digits(text: &str) -> &str {
    &text[..text.find(|c: char| !c.is_ascii_digit()).unwrap_or(text.len())]
}

/// The whole number `text` starts with, without its commas, and the bytes it
/// took: a comma belongs to it only ahead of exactly three digits.
fn integer(text: &str) -> (String, usize) {
    let mut digits = leading_digits(text).to_string();
    let mut len = digits.len();
    if digits.len() <= 3 {
        while let Some(group) = text[len..].strip_prefix(',').map(leading_digits)
            && group.len() == 3
        {
            digits.push_str(group);
            len += 1 + group.len();
        }
    }
    (digits, len)
}

/// What follows a whole number after its point, or points as in a version:
/// " point one four", and the bytes it took.
fn fraction(text: &str) -> (String, usize) {
    let mut said = String::new();
    let mut len = 0;
    while let Some(digits) = text[len..].strip_prefix('.').map(leading_digits)
        && !digits.is_empty()
    {
        said.push_str(" point ");
        said.push_str(&one_by_one(digits));
        len += 1 + digits.len();
    }
    (said, len)
}

/// Whether `text` starts with `suffix` and the word ends there.
fn ends_word(text: &str, suffix: &str) -> bool {
    text.strip_prefix(suffix).is_some_and(|rest| !rest.starts_with(char::is_alphanumeric))
}

/// A time of day, `3:45`, or a length of time with its seconds, which is left
/// as it is.
fn time(hours: &str, rest: &str) -> Option<(String, usize)> {
    let colon = |at: usize| {
        let digits = leading_digits(rest.get(at..)?.strip_prefix(':')?);
        (digits.len() == 2).then_some(digits)
    };
    let minutes = colon(hours.len())?;
    let mut len = hours.len() + 3;
    if colon(len).is_some() {
        while colon(len).is_some() {
            len += 3;
        }
        return Some((rest[..len].to_string(), len));
    }
    let hour: u64 = hours.parse().ok().filter(|&h| hours.len() <= 2 && h < 24)?;
    let minute: u64 = minutes.parse().ok().filter(|&m| m < 60)?;
    let half = rest[len..].trim_start().to_ascii_lowercase();
    let of_the_day = ["am", "pm", "a.m", "p.m"].iter().any(|h| ends_word(&half, h));
    let hour_said = cardinal(hour);
    let said = match minute {
        0 if of_the_day => hour_said,
        0 if hour > 12 => format!("{hour_said} hundred"),
        0 => format!("{hour_said} o'clock"),
        1..=9 => format!("{hour_said} oh {}", cardinal(minute)),
        _ => format!("{hour_said} {}", cardinal(minute)),
    };
    Some((said, len))
}

/// Groups of digits joined by hyphens: a date, left as it is; a range or a
/// score; or a telephone number or a code, read digit by digit.
fn hyphened(rest: &str) -> Option<(String, usize)> {
    let mut groups = vec![leading_digits(rest)];
    let mut len = groups[0].len();
    while let Some(digits) = rest[len..].strip_prefix('-').map(leading_digits)
        && !digits.is_empty()
    {
        groups.push(digits);
        len += 1 + digits.len();
    }
    if groups.len() < 2 {
        return None;
    }
    let lengths: Vec<usize> = groups.iter().map(|g| g.len()).collect();
    if lengths == [4, 2, 2] {
        return Some((rest[..len].to_string(), len));
    }
    let value = |g: &str| g.parse::<u64>().unwrap_or(u64::MAX);
    if let [from, to] = groups[..] {
        let years = from.len() == 4
            && to.len() == 4
            && YEARS.contains(&value(from))
            && YEARS.contains(&value(to));
        // The first of a range: the rest of it is read on its own.
        if (years || (from.len() <= 2 && to.len() <= 2)) && value(from) < value(to) {
            let said = if years { year_words(value(from)) } else { whole(from) };
            return Some((format!("{said} to "), from.len() + 1));
        }
        if from.len() <= 2 && to.len() <= 2 {
            return Some((format!("{}-{}", whole(from), whole(to)), len));
        }
    }
    Some((groups.iter().map(|g| one_by_one(g)).collect::<Vec<_>>().join(", "), len))
}

/// How many bytes of `text`, which follows a number, are a dash to another:
/// an en or em dash, or a hyphen standing alone between spaces.
fn range_dash(text: &str) -> Option<usize> {
    let dashed = text.trim_start_matches(' ');
    let spaced = dashed.len() < text.len();
    let after =
        dashed.strip_prefix(['–', '—']).or_else(|| dashed.strip_prefix("- ").filter(|_| spaced))?;
    let next = after.trim_start_matches(' ');
    let number = next.trim_start_matches(|c| CURRENCIES.iter().any(|m| m.sign == c));
    number.starts_with(|c: char| c.is_ascii_digit()).then(|| text.len() - next.len())
}

/// An amount of money, from just after its sign.
fn money(text: &str, currency: &Currency) -> Option<(String, usize)> {
    if !text.starts_with(|c: char| c.is_ascii_digit()) {
        return None;
    }
    let (digits, mut len) = integer(text);
    let commas = len != digits.len();
    let (fraction, taken) = fraction(&text[len..]);
    let pence = text[len..len + taken].strip_prefix('.').filter(|p| p.len() == 2);
    len += taken;
    let count = |n: u64, names: [&'static str; 2]| {
        format!("{} {}", cardinal(n), names[usize::from(n != 1)])
    };
    if let Some((magnitude, taken)) = magnitude(&text[len..]) {
        let said =
            format!("{}{fraction} {magnitude} {}", quantity(&digits, commas), currency.unit[1]);
        return Some((said, len + taken));
    }
    let units = digits.parse::<u64>().ok().filter(|_| digits.len() <= MOST_DIGITS);
    let said = match (units, pence.and_then(|p| p.parse::<u64>().ok())) {
        (Some(0), Some(part)) if part > 0 => count(part, currency.hundredth),
        (Some(units), Some(0)) => count(units, currency.unit),
        (Some(units), Some(part)) => {
            format!("{} and {}", count(units, currency.unit), count(part, currency.hundredth))
        }
        (Some(units), None) if fraction.is_empty() => count(units, currency.unit),
        _ => format!("{}{fraction} {}", quantity(&digits, commas), currency.unit[1]),
    };
    Some((said, len))
}

/// The word for how many an amount is in, written after it: " million",
/// "k", "bn".
fn magnitude(text: &str) -> Option<(&'static str, usize)> {
    for word in ["thousand", "million", "billion", "trillion"] {
        if text.strip_prefix(' ').is_some_and(|rest| ends_word(rest, word)) {
            return Some((word, 1 + word.len()));
        }
    }
    [
        ("bn", "billion"),
        ("k", "thousand"),
        ("K", "thousand"),
        ("M", "million"),
        ("m", "million"),
        ("B", "billion"),
    ]
    .into_iter()
    .find(|(short, _)| ends_word(text, short))
    .map(|(short, word)| (word, short.len()))
}

/// A quantity written as `digits`: digit by digit when it starts with a zero,
/// or is too long to be one.
fn quantity(digits: &str, commas: bool) -> String {
    let code = (digits.len() > 1 && digits.starts_with('0'))
        || (!commas && digits.len() >= LONG_RUN)
        || digits.len() > MOST_DIGITS;
    if code { one_by_one(digits) } else { whole(digits) }
}

/// `digits` as one number, or one by one when there are too many for that.
fn whole(digits: &str) -> String {
    match digits.parse() {
        Ok(n) if digits.len() <= MOST_DIGITS => cardinal(n),
        _ => one_by_one(digits),
    }
}

fn one_by_one(digits: &str) -> String {
    digits
        .chars()
        .filter_map(|c| c.to_digit(10))
        .map(|d| ONES[d as usize])
        .collect::<Vec<_>>()
        .join(" ")
}

/// `n`, below a thousand trillion, in words.
fn cardinal(n: u64) -> String {
    let and_then = |head: String, rest: u64| {
        if rest == 0 { head } else { format!("{head} {}", cardinal(rest)) }
    };
    match n {
        0..20 => ONES[n as usize].to_string(),
        20..100 if n.is_multiple_of(10) => TENS[(n / 10) as usize].to_string(),
        20..100 => format!("{}-{}", TENS[(n / 10) as usize], ONES[(n % 10) as usize]),
        100..1000 => and_then(format!("{} hundred", ONES[(n / 100) as usize]), n % 100),
        _ => {
            let (size, name) = [
                (1_000_000_000_000, "trillion"),
                (1_000_000_000, "billion"),
                (1_000_000, "million"),
                (1000, "thousand"),
            ]
            .into_iter()
            .find(|&(size, _)| n >= size)
            .unwrap_or((1000, "thousand"));
            and_then(format!("{} {name}", cardinal(n / size)), n % size)
        }
    }
}

/// A year as it is said: "nineteen eighty-seven", "two thousand five".
fn year_words(year: u64) -> String {
    let (century, rest) = (year / 100, year % 100);
    match rest {
        _ if (2000..2010).contains(&year) => cardinal(year),
        0 if century % 10 == 0 => cardinal(year),
        0 => format!("{} hundred", cardinal(century)),
        1..=9 => format!("{} oh {}", cardinal(century), cardinal(rest)),
        _ => format!("{} {}", cardinal(century), cardinal(rest)),
    }
}

/// A number in words made an ordinal: its last word changed.
fn ordinal(said: &str) -> String {
    let at = said.rfind([' ', '-']).map_or(0, |i| i + 1);
    let (head, last) = said.split_at(at);
    let last = match last {
        "one" => "first".to_string(),
        "two" => "second".to_string(),
        "three" => "third".to_string(),
        "five" => "fifth".to_string(),
        "eight" => "eighth".to_string(),
        "nine" => "ninth".to_string(),
        "twelve" => "twelfth".to_string(),
        tens if tens.ends_with('y') => format!("{}ieth", &tens[..tens.len() - 1]),
        other => format!("{other}th"),
    };
    format!("{head}{last}")
}

/// A number in words made plural, for a decade: "nineteen nineties".
fn plural(said: &str) -> String {
    match said.strip_suffix('y') {
        Some(stem) => format!("{stem}ies"),
        None => format!("{said}s"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(table: &[(&str, &str)]) {
        for (written, said) in table {
            assert_eq!(in_words(written), *said, "{written:?}");
        }
    }

    #[test]
    fn whole_numbers_are_counted_to_the_trillions() {
        check(&[
            ("0", "zero"),
            ("7 days", "seven days"),
            ("21", "twenty-one"),
            ("100", "one hundred"),
            ("305", "three hundred five"),
            ("1,000", "one thousand"),
            ("25000", "twenty-five thousand"),
            ("1,000,001", "one million one"),
            ("2,500,000,000", "two billion five hundred million"),
            ("3,000,000,000,000", "three trillion"),
            ("1,2,3", "one,two,three"),
            ("I have 3.", "I have three."),
        ]);
    }

    #[test]
    fn decimals_signs_and_versions_say_their_points() {
        check(&[
            ("3.5", "three point five"),
            ("3.14", "three point one four"),
            ("0.5", "zero point five"),
            ("about .5", "about point five"),
            ("1.2.3", "one point two point three"),
            ("-5 degrees", "minus five degrees"),
            ("(−3)", "(minus three)"),
            ("+5%", "plus five percent"),
        ]);
    }

    #[test]
    fn ordinals_change_the_last_word() {
        check(&[
            ("1st", "first"),
            ("2nd", "second"),
            ("3rd", "third"),
            ("5th", "fifth"),
            ("12th", "twelfth"),
            ("20th", "twentieth"),
            ("21st", "twenty-first"),
            ("100th", "one hundredth"),
        ]);
    }

    #[test]
    fn four_figures_that_stand_like_a_year_are_said_as_one() {
        check(&[
            ("1987", "nineteen eighty-seven"),
            ("2026", "twenty twenty-six"),
            ("2005", "two thousand five"),
            ("2000", "two thousand"),
            ("1900", "nineteen hundred"),
            ("1905", "nineteen oh five"),
            ("the 1990s", "the nineteen nineties"),
            ("the 90s", "the nineties"),
            ("2,026", "two thousand twenty-six"),
            ("3000", "three thousand"),
            ("2026%", "two thousand twenty-six percent"),
        ]);
    }

    #[test]
    fn times_are_said_as_on_a_clock() {
        check(&[
            ("3:45", "three forty-five"),
            ("10:00", "ten o'clock"),
            ("10:00 am", "ten am"),
            ("14:00", "fourteen hundred"),
            ("3:05 pm", "three oh five pm"),
            ("3:05pm", "three oh five pm"),
            ("3pm", "three pm"),
            ("1:02:03", "1:02:03"),
            ("3:00–4:00", "three o'clock to four o'clock"),
        ]);
    }

    #[test]
    fn money_is_said_in_its_units() {
        check(&[
            ("$5", "five dollars"),
            ("$1", "one dollar"),
            ("$5.50", "five dollars and fifty cents"),
            ("$0.50", "fifty cents"),
            ("$5.00", "five dollars"),
            ("€20", "twenty euros"),
            ("£1.01", "one pound and one penny"),
            ("₹500", "five hundred rupees"),
            ("$1,250", "one thousand two hundred fifty dollars"),
            ("$1.2 million", "one point two million dollars"),
            ("$5k", "five thousand dollars"),
            ("-$5", "minus five dollars"),
            ("$5–$10", "five dollars to ten dollars"),
            ("a $ sign", "a $ sign"),
        ]);
    }

    #[test]
    fn percentages_and_ranges_read_through() {
        check(&[
            ("50%", "fifty percent"),
            ("3.5%", "three point five percent"),
            ("3–5", "three to five"),
            ("3 — 5 days", "three to five days"),
            ("10 - 15 minutes", "ten to fifteen minutes"),
            ("10-15%", "ten to fifteen percent"),
            ("1990-1995", "nineteen ninety to nineteen ninety-five"),
            ("open 24-7", "open twenty-four-seven"),
            ("5 — and more", "five — and more"),
        ]);
    }

    #[test]
    fn codes_and_phone_numbers_are_read_digit_by_digit() {
        check(&[
            ("007", "zero zero seven"),
            ("5550100", "five five five zero one zero zero"),
            ("555-0100", "five five five, zero one zero zero"),
            ("+1 555 0100", "plus one, five five five, zero one zero zero"),
            ("on 2026-11-21", "on 2026-11-21"),
        ]);
    }

    #[test]
    fn numbers_against_letters_are_set_apart() {
        check(&[
            ("B12", "B twelve"),
            ("GPT-4", "GPT-four"),
            ("H2O", "H two O"),
            ("10km", "ten km"),
            ("4K", "four K"),
            ("B1987", "B one thousand nine hundred eighty-seven"),
        ]);
    }

    #[test]
    fn everything_else_is_left_byte_for_byte() {
        for text in [
            "No numbers here — none… “at all” - really.",
            "a+b, c-d, .env and [laugh]¶",
            "naïve café ½ ٣",
        ] {
            assert_eq!(in_words(text), text);
        }
    }
}
