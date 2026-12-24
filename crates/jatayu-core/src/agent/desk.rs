//! The websites somebody has said the assistant may search, as a record:
//! [`SearchSite`], which the settings hold, and what makes one fit to be kept.
//!
//! What is done with them, and with applications and timers, is
//! `jatayu_assistant::desk`.

use crate::error::{Error, Result};
use serde::{Deserialize, Serialize};

/// Where `{query}` goes in a [`SearchSite`]'s address.
pub const QUERY: &str = "{query}";

/// The most search sites somebody may add of their own.
pub const MAX_SEARCH_SITES: usize = 50;

/// The longest a search site's name may be: something said out loud, "my
/// company wiki", not a sentence.
pub const MAX_SITE_NAME_CHARS: usize = 40;

/// The longest a search site's address may be.
pub const MAX_SITE_URL_CHARS: usize = 2_000;

/// A website that can be searched by putting words into its address:
/// "Amazon" and `https://www.amazon.com/s?k={query}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchSite {
    /// What somebody calls it: "Amazon", "Goodreads", "the wiki".
    pub name: String,
    /// The address of its results, with [`QUERY`] where the words go.
    pub url: String,
}

/// Check somebody's own search sites before they are saved: a name to say,
/// an `http` or `https` address with [`QUERY`] in it, no two of the same
/// name.
pub fn validate_sites(own: &[SearchSite]) -> Result<()> {
    if own.len() > MAX_SEARCH_SITES {
        return Err(Error::Invalid(format!("at most {MAX_SEARCH_SITES} search sites")));
    }
    for (i, site) in own.iter().enumerate() {
        let name = site.name.trim();
        if name.is_empty() {
            return Err(Error::Invalid("a search site needs a name".into()));
        }
        if name.chars().count() > MAX_SITE_NAME_CHARS || name.contains(['\n', '\r']) {
            return Err(Error::Invalid(format!(
                "a search site's name is one line of at most {MAX_SITE_NAME_CHARS} characters"
            )));
        }
        if own[..i].iter().any(|other| same_name(&other.name, name)) {
            return Err(Error::Invalid(format!("there are two search sites called {name}")));
        }
        let url = site.url.trim();
        if url.chars().count() > MAX_SITE_URL_CHARS {
            return Err(Error::Invalid(format!("{name}'s address is too long")));
        }
        if !url.contains(QUERY) {
            return Err(Error::Invalid(format!(
                "{name}'s address needs {QUERY} where the words of a search go"
            )));
        }
        let parsed = url::Url::parse(&url.replace(QUERY, "test"))
            .map_err(|_| Error::Invalid(format!("{name}'s address is not a web address")))?;
        if !matches!(parsed.scheme(), "http" | "https") || parsed.host_str().is_none() {
            return Err(Error::Invalid(format!(
                "{name}'s address must start with https:// (or http://)"
            )));
        }
    }
    Ok(())
}

/// A name as compared: lower-case, single-spaced, without a leading "the"
/// or "my", and without `www.`.
pub fn spoken_name(text: &str) -> String {
    let lowered = text.trim().to_lowercase();
    let words: Vec<&str> = lowered.split_whitespace().collect();
    let words = match words.as_slice() {
        ["the" | "my", rest @ ..] if !rest.is_empty() => rest,
        all => all,
    };
    let joined = words.join(" ");
    joined.strip_prefix("www.").map(str::to_string).unwrap_or(joined)
}

/// Whether two names are the same one, said aloud.
pub fn same_name(a: &str, b: &str) -> bool {
    spoken_name(a) == spoken_name(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn own(name: &str, url: &str) -> SearchSite {
        SearchSite { name: name.into(), url: url.into() }
    }

    #[test]
    fn their_own_sites_are_checked_before_they_are_kept() {
        assert!(validate_sites(&[own("Wiki", "https://wiki.example/search?q={query}")]).is_ok());
        assert!(validate_sites(&[own("", "https://a.example/?q={query}")]).is_err());
        assert!(validate_sites(&[own("No query", "https://a.example/")]).is_err());
        assert!(validate_sites(&[own("Script", "javascript:alert({query})")]).is_err());
        assert!(validate_sites(&[own("File", "file:///etc/{query}")]).is_err());
        assert!(validate_sites(&[own("Two\nlines", "https://a.example/?q={query}")]).is_err());
        assert!(
            validate_sites(&[
                own("Wiki", "https://a.example/?q={query}"),
                own("the wiki", "https://b.example/?q={query}"),
            ])
            .is_err()
        );
    }
}
