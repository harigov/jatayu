//! What a stretch of time holds and held, counted by code: what a plan has to
//! fit, and what a look back starts from. See `docs/plans/planning.md`.

use jiff::civil::Date;
use serde_json::{Value, json};

use crate::error::Result;
use crate::vault::Vault;

/// The numbers for `from..=to`, both inclusive, as the `period_numbers` tool
/// answers with them.
pub fn numbers(_vault: &Vault, from: Date, to: Date, _tz: &str) -> Result<Value> {
    Ok(json!({ "from": from.to_string(), "to": to.to_string() }))
}
