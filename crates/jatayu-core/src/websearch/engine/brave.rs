//! Brave Search: its own index, over its API.

use serde_json::Value;

use super::{EngineRequest, Slot, results, text};
use crate::error::Result;
use crate::websearch::{SearchResult, decode_entities, encode, strip_tags};

/// The most Brave takes in one query. Past either it refuses the search,
/// where the first seventy-five words of a long one would have found the page.
pub(super) const BRAVE_MAX_CHARS: usize = 600;
pub(super) const BRAVE_MAX_WORDS: usize = 75;
/// The most results Brave gives in one answer.
pub(super) const BRAVE_MAX_RESULTS: u32 = 20;

pub(super) const SLOT: Slot = Slot {
    label: "Brave Search",
    field: "brave_key",
    kept: |setup| &setup.brave_key,
    kept_mut: |setup| &mut setup.brave_key,
    given: |change| change.brave_key.as_deref(),
    request,
    parse,
};

fn request(query: &str, limit: u32) -> EngineRequest {
    EngineRequest {
        // Web results alone: the rest of an answer (news, videos, a
        // box of facts) is nothing this reads. Undecorated, because
        // otherwise every word that matched arrives in `<strong>`.
        url: format!(
            "https://api.search.brave.com/res/v1/web/search?q={}&count={}\
             &result_filter=web&text_decorations=false",
            encode(&shortened(query)),
            limit.clamp(1, BRAVE_MAX_RESULTS),
        ),
        key_header: "X-Subscription-Token",
        body: None,
    }
}

/// `query` in as many words and characters as Brave takes.
fn shortened(query: &str) -> String {
    let words: Vec<&str> = query.split_whitespace().take(BRAVE_MAX_WORDS).collect();
    words.join(" ").chars().take(BRAVE_MAX_CHARS).collect()
}

fn parse(body: &str) -> Result<Vec<SearchResult>> {
    let reply: Value = serde_json::from_str(body)?;
    // No `web` at all is a search that found nothing: the filter asks for
    // nothing else.
    Ok(results(&reply["web"]["results"], |hit| {
        // Both are written for a page, so an ampersand is `&amp;`. The tags
        // are asked to stay away and are taken out in case one does not.
        let plain = |field: &str| decode_entities(&strip_tags(text(hit, field)));
        (plain("title"), plain("description"))
    }))
}
