//! What the mail and notes cards say alike.

use super::Expiry;

/// What the hub tells a card's owner when its time is up.
pub(crate) const EXPIRE: &str = "expire";

/// A card that goes by itself after `after_ms`, telling its owner [`EXPIRE`].
pub(crate) fn expiry(after_ms: u64) -> Expiry {
    Expiry { after_ms, action: EXPIRE.into(), remaining_ms: 0, held: false }
}

/// `text` cut to `most` characters, with an ellipsis where it was cut.
pub(crate) fn clip(text: &str, most: usize) -> String {
    if text.chars().count() <= most {
        return text.to_string();
    }
    let cut: String = text.chars().take(most).collect();
    format!("{}\u{2026}", cut.trim_end())
}

/// A service's error as a card says it: a sentence, capitalised.
pub(crate) fn sentence(message: &str) -> String {
    let message = message.trim();
    let mut chars = message.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => "Something went wrong".into(),
    }
}
