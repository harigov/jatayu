//! Exa, over its API.

use serde_json::{Value, json};

use super::{EngineRequest, SNIPPET_CHARS, Slot, results, text};
use crate::error::{Error, Result};
use crate::websearch::SearchResult;

/// The most asked of Exa, which charges one price for up to ten and then for
/// each one more.
const EXA_MAX_RESULTS: u32 = 10;

pub(super) const SLOT: Slot = Slot {
    label: "Exa",
    field: "exa_key",
    kept: |setup| &setup.exa_key,
    kept_mut: |setup| &mut setup.exa_key,
    given: |change| change.exa_key.as_deref(),
    request,
    parse,
};

fn request(query: &str, limit: u32) -> EngineRequest {
    EngineRequest {
        url: "https://api.exa.ai/search".into(),
        key_header: "x-api-key",
        // Without `contents` a result is a title and an address, and
        // an assistant choosing which page to read has nothing to
        // choose by.
        body: Some(
            json!({
                "query": query,
                "type": "auto",
                "numResults": limit.clamp(1, EXA_MAX_RESULTS),
                "contents": { "highlights": { "maxCharacters": SNIPPET_CHARS } },
            })
            .to_string(),
        ),
    }
}

fn parse(body: &str) -> Result<Vec<SearchResult>> {
    let reply: Value = serde_json::from_str(body)?;
    if !reply["results"].is_array() {
        return Err(Error::Invalid("the answer had no list of results in it".into()));
    }
    Ok(results(&reply["results"], |hit| {
        let quoted: Vec<&str> = hit["highlights"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(str::trim)
            .filter(|words| !words.is_empty())
            .collect();
        (text(hit, "title").to_string(), quoted.join(" \u{2026} "))
    }))
}
