//! What the vault keeps for searching the web: which engine is asked, and the
//! person's own keys for the two that want one -- see
//! [`crate::websearch::engine`].
//!
//! One sealed secret rather than a settings row, because two thirds of it are
//! keys and the rest is which of them to use. Kept in the secrets table every
//! store already has, so it needs no schema step, and goes into a backup with
//! the others.

use super::Vault;
use crate::error::{Error, Result};
use crate::store::JournalStore;
use crate::websearch::engine::{
    WEB_SEARCH_OWNER_ID, WEB_SEARCH_OWNER_KIND, WebSearchChange, WebSearchInfo, WebSearchSetup,
};

impl Vault {
    /// Which engine a web search asks, and whether each key is set. Never a
    /// key.
    pub fn web_search_info(&self) -> Result<WebSearchInfo> {
        Ok(self.web_search_setup()?.info())
    }

    /// The engine and the keys themselves -- only for code about to make a
    /// search. DuckDuckGo and no keys for a vault that has never been told,
    /// for a backend with nowhere to keep one, and for a record that no
    /// longer reads: refusing that one would refuse every change to it too,
    /// and leave nobody a way to put it right.
    pub fn web_search_setup(&self) -> Result<WebSearchSetup> {
        self.read(|u| read(u.store.as_ref()))
    }

    /// Make `change`, and answer what that left. Read and written under one
    /// lock, so that two windows each changing one thing both do.
    pub fn change_web_search(&self, change: &WebSearchChange) -> Result<WebSearchInfo> {
        self.writable()?;
        self.write(|u| {
            let store = u.store.as_ref();
            let setup = read(store)?.changed(change)?;
            let secrets = store.secrets().ok_or(Error::Unsupported("storing an API key"))?;
            // As it was before anybody chose, so the row goes too: a vault
            // with no keys says nothing about having had one.
            if setup == WebSearchSetup::default() {
                secrets.delete_secret(WEB_SEARCH_OWNER_KIND, WEB_SEARCH_OWNER_ID)?;
            } else {
                let bytes = serde_json::to_vec(&setup)
                    .map_err(|_| Error::Invalid("the keys could not be sealed".into()))?;
                secrets.put_secret(WEB_SEARCH_OWNER_KIND, WEB_SEARCH_OWNER_ID, &bytes)?;
            }
            Ok(setup.info())
        })
    }
}

fn read(store: &dyn JournalStore) -> Result<WebSearchSetup> {
    let Some(secrets) = store.secrets() else { return Ok(WebSearchSetup::default()) };
    let kept = secrets.get_secret(WEB_SEARCH_OWNER_KIND, WEB_SEARCH_OWNER_ID)?;
    Ok(kept.map(|bytes| opened(&bytes)).unwrap_or_default())
}

/// The record as it was sealed, or as it was before there was one when it no
/// longer reads.
fn opened(bytes: &[u8]) -> WebSearchSetup {
    serde_json::from_slice(bytes).unwrap_or_else(|_| {
        // Not serde's own message, which would quote the decrypted bytes.
        tracing::warn!("the stored web search keys could not be read; going on without them");
        WebSearchSetup::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::websearch::engine::Engine;

    #[test]
    fn a_record_that_no_longer_reads_is_one_to_start_again_from() {
        let kept = opened(br#"{"engine":"exa","exaKey":"k"}"#);
        assert_eq!((kept.engine, kept.key(Engine::Exa)), (Engine::Exa, Some("k")));
        for bytes in [&b""[..], b"not json", br#"{"exaKey":7}"#] {
            assert_eq!(opened(bytes), WebSearchSetup::default());
        }
    }
}
