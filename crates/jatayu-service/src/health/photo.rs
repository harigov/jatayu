//! What Health's readers of photographs share: the model a tier runs on, the
//! one-shot structured request about pictures
//! ([`crate::quick::run_prompt_with_pictures`]), and a number as a model writes
//! one. Meals ([`super::meal`]), supplement labels ([`super::label`]), body
//! check-ins ([`super::body`]) and scanned lab pages ([`super::extract`]) use them.

use crate::error::{CommandError, CommandResult, codes};
use crate::pictures::{self, Prepared};
use crate::service::blocking;
use jatayu_core::Vault;
use jatayu_core::id::FileId;
use jatayu_core::llm::{ModelAccess, ModelTier};
use serde_json::Value;
use std::sync::Arc;
use std::time::Duration;

/// The photograph `photo`, made the size a model is shown and written again,
/// which is what takes where and on what it was taken out of it. One that
/// cannot be decoded here (an iPhone's HEIC, a camera's raw) is read from the small
/// copy the camera left in it, or the one in the files catalog.
pub(super) async fn prepared(vault: &Arc<Vault>, photo: FileId) -> CommandResult<Prepared> {
    let vault = vault.clone();
    blocking(move || {
        let bytes = vault.health_file_bytes(photo)?;
        pictures::prepare(&bytes).or_else(|e| {
            let small = vault.file_thumbnail(photo).ok().flatten();
            small.and_then(|small| pictures::prepare(&small).ok()).ok_or(e)
        })
    })
    .await
}

/// `value` as a number between nought and `max`, whether the model wrote it as
/// a number or as words with one in them: "150", "150 g", "about 1,200". A range
/// ("150-200 g") is the middle of it.
pub(super) fn bounded(value: &Value, max: f64) -> Option<f64> {
    let n = match value {
        Value::Number(n) => n.as_f64()?,
        Value::String(s) => written(s)?,
        _ => return None,
    };
    (n.is_finite() && (0.0..=max).contains(&n)).then_some(n)
}

/// The number written in `text`. Nothing for one below nought, or for words
/// with no number in them.
fn written(text: &str) -> Option<f64> {
    let text = text.trim();
    let start = text.find(|c: char| c.is_ascii_digit() || matches!(c, '½' | '¼' | '¾'))?;
    if text[..start].trim_end().ends_with(['-', '−']) {
        return None;
    }
    let (first, rest) = leading(&text[start..])?;
    let rest = rest.trim_start();
    let second = rest
        .strip_prefix(['-', '–', '—'])
        .or_else(|| rest.strip_prefix("to "))
        .and_then(|to| leading(to.trim_start()));
    Some(match second {
        Some((second, _)) if second >= first => f64::midpoint(first, second),
        _ => first,
    })
}

/// The number `text` starts with, and what follows it: "150", "4,5", "1,500",
/// "1/2", "1 1/2" or "2½".
fn leading(text: &str) -> Option<(f64, &str)> {
    if let Some(found) = fraction(text) {
        return Some(found);
    }
    let end =
        text.find(|c: char| !c.is_ascii_digit() && !matches!(c, '.' | ',')).unwrap_or(text.len());
    let digits = text[..end].trim_end_matches(['.', ',']);
    let rest = &text[end..];
    let n: f64 = pointed(digits).parse().ok()?;
    // A fraction after a whole number is part of it.
    if digits.bytes().all(|b| b.is_ascii_digit())
        && let Some((part, rest)) = fraction(rest.trim_start())
    {
        return Some((n + part, rest));
    }
    Some((n, rest))
}

/// The fraction `text` starts with: ½, ¼, ¾, or one under a whole written "1/2".
fn fraction(text: &str) -> Option<(f64, &str)> {
    for (sign, value) in [('½', 0.5), ('¼', 0.25), ('¾', 0.75)] {
        if let Some(rest) = text.strip_prefix(sign) {
            return Some((value, rest));
        }
    }
    let whole = |text: &str| {
        let end = text.find(|c: char| !c.is_ascii_digit()).unwrap_or(text.len());
        text[..end].parse::<f64>().ok().map(|n| (n, end))
    };
    let (over, end) = whole(text)?;
    let text = text[end..].strip_prefix('/')?;
    let (under, end) = whole(text)?;
    (over < under).then(|| (over / under, &text[end..]))
}

/// `digits` with a point for its decimal mark and no other. Of a comma and a
/// point, the later is the mark. Commas alone part thousands only with three
/// digits after each and more than a nought before.
fn pointed(digits: &str) -> String {
    match (digits.rfind(','), digits.rfind('.')) {
        (None, _) => digits.to_string(),
        (Some(comma), Some(point)) if point > comma => digits.replace(',', ""),
        (Some(_), Some(_)) => digits.replace('.', "").replace(',', "."),
        (Some(_), None) => {
            let mut groups = digits.split(',');
            let before = groups.next().unwrap_or_default();
            if !matches!(before, "" | "0") && groups.all(|group| group.len() == 3) {
                digits.replace(',', "")
            } else {
                digits.replacen(',', ".", 1)
            }
        }
    }
}

/// The model `tier` runs on and its key, or the sentence for why there is
/// none. The same door the writing help goes through: a feature the person
/// asked for by name, not an assistant turn, so the assistant's own switch is
/// not consulted.
pub(super) async fn model(vault: &Arc<Vault>, tier: ModelTier) -> CommandResult<ModelAccess> {
    let vault = vault.clone();
    blocking(move || {
        vault.model_access(tier).map_err(|e| CommandError::new(codes::QUICK, e.to_string()))
    })
    .await
}

/// One request, no tools but `submit`, tool choice forced -- what
/// [`crate::quick::run_prompt_within`] does, for a message that has `pictures`
/// after its `text`: [`crate::quick::run_prompt_with_pictures`] against the
/// model `access` names.
pub(super) async fn ask_with_pictures(
    access: &ModelAccess,
    system: &str,
    text: &str,
    pictures: &[Prepared],
    schema: Value,
    within: Duration,
) -> CommandResult<Value> {
    let client = crate::llm::client_for(access).map_err(|e| {
        CommandError::new(codes::QUICK, format!("couldn’t reach your AI provider: {e}"))
    })?;
    crate::quick::run_prompt_with_pictures(
        client,
        &access.config.model,
        system,
        text,
        pictures,
        schema,
        within,
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_number_is_read_however_a_model_writes_it() {
        let read = |v: Value| bounded(&v, 3000.0);
        assert_eq!(read(json!(150)), Some(150.0));
        assert_eq!(read(json!("150")), Some(150.0));
        assert_eq!(read(json!("150 g")), Some(150.0));
        assert_eq!(read(json!("150g")), Some(150.0));
        assert_eq!(read(json!("about 1,200 kcal")), Some(1200.0));
        assert_eq!(read(json!("4.5")), Some(4.5));
        assert_eq!(read(json!("150-200 g")), Some(175.0), "the middle of a range");
        assert_eq!(read(json!("150 to 200")), Some(175.0));
        assert_eq!(read(json!("-5")), None);
        assert_eq!(read(json!(-5)), None);
        assert_eq!(read(json!("lots")), None);
        assert_eq!(read(json!("9000 g")), None, "more than may be");
        assert_eq!(read(json!(null)), None);
        assert_eq!(read(json!("150-250 g")), Some(200.0));
    }

    #[test]
    fn a_comma_is_a_decimal_mark_unless_it_parts_thousands() {
        let read = |text: &str| bounded(&json!(text), 3000.0);
        assert_eq!(read("4,5 g"), Some(4.5));
        assert_eq!(read("0,125"), Some(0.125));
        assert_eq!(read("1,500 kcal"), Some(1500.0));
        assert_eq!(read("1.234,5"), Some(1234.5));
        assert_eq!(read("1,234.5"), Some(1234.5));
        assert_eq!(read("2,5-3,5 g"), Some(3.0));
        assert_eq!(read("150, or so"), Some(150.0));
    }

    #[test]
    fn a_fraction_is_read_alone_or_after_a_whole_number() {
        let read = |text: &str| bounded(&json!(text), 3000.0);
        assert_eq!(read("1/2"), Some(0.5));
        assert_eq!(read("1 1/2 cups"), Some(1.5));
        assert_eq!(read("½ bowl"), Some(0.5));
        assert_eq!(read("2¼"), Some(2.25));
        assert_eq!(read("about 1 ¾ cup"), Some(1.75));
        assert_eq!(read("½ to 1"), Some(0.75));
        assert_eq!(read("-½"), None);
        assert_eq!(read("1/0"), Some(1.0), "nothing is divided by nought");
        assert_eq!(read("≈ é"), None);
    }
}
