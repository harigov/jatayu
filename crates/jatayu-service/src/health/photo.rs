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
    let text = text.trim().replace(',', "");
    let start = text.find(|c: char| c.is_ascii_digit())?;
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

/// The number `text` starts with, and what follows it.
fn leading(text: &str) -> Option<(f64, &str)> {
    let end = text.find(|c: char| !c.is_ascii_digit() && c != '.').unwrap_or(text.len());
    text[..end].trim_end_matches('.').parse().ok().map(|n| (n, &text[end..]))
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
    }
}
