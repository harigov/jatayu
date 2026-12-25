//! Every way there is to read a page, tried in turn.
//!
//! What `read_web_page` runs. Most pages are had by asking for them, which is
//! quick and costs nothing. A site that refuses that, or sends a page that is
//! only scripts, is opened in a browser nobody sees and read there
//! ([`crate::browser::reader`]). And when that is refused too, there is the
//! person's own browser ([`crate::browser::own`]), which is only used when
//! the model asks for it by name, because the person may have to be asked
//! first.
//!
//! What is left after that is to say so. The model is told what was tried and
//! what it can do next, in the error itself, because that is where it looks
//! when a page will not open.

use std::sync::Arc;

use crate::browser::BrowserState;
use crate::browser::own::OwnBrowser;
use crate::browser::reader::{self, Unread};
use crate::error::{CommandError, CommandResult, codes};
use crate::webpage::refusal::Refusal;
use crate::webpage::{self, Attempt, Page};

/// What may be tried for a page that refuses a plain request, in one turn.
#[derive(Clone)]
pub struct Ways {
    /// The browser nobody sees.
    pub unseen: Unseen,
    /// The person's own, when one is connected.
    pub own: Option<Arc<OwnBrowser>>,
}

/// Whether the browser nobody sees may be used.
#[derive(Clone)]
pub enum Unseen {
    /// Yes, with profiles kept where this person's are.
    On(Arc<BrowserState>),
    /// There is one, and the person has not switched it on.
    Off,
    /// This device has none.
    Missing,
}

/// Read `address`, by whichever way it opens.
pub async fn read(address: &str, ways: &Ways) -> CommandResult<Page> {
    let (refusal, thin) = match webpage::attempt(address).await? {
        Attempt::Read(page) => return Ok(page),
        Attempt::Thin(page) => (Refusal::Blank, Some(page)),
        Attempt::Refused(refusal) => (refusal, None),
    };
    let refusal = match &ways.unseen {
        Unseen::On(browsers) => match reader::read(address, browsers.profiles()).await {
            Ok(page) => return Ok(page),
            // The browser's is the later word on it, unless all it can say
            // is that it saw nothing.
            Err(Unread::Refused(Refusal::Blank)) => refusal,
            Err(Unread::Refused(refusal)) => refusal,
            Err(Unread::Failed(e)) => {
                tracing::info!(error = %e, "a page could not be opened in a browser");
                refusal
            }
        },
        Unseen::Off | Unseen::Missing => refusal,
    };
    // A page with a line or two on it may be all there is to it.
    if let Some(page) = thin.filter(|page| !page.text.is_empty()) {
        return Ok(page);
    }
    Err(CommandError::new(codes::NETWORK, refused(refusal, ways)))
}

/// Read `address` in the person's own browser. The gate has settled that it
/// may be (`ConfirmGate::own_browser_question`).
pub async fn read_in_theirs(address: &str, ways: &Ways) -> CommandResult<Page> {
    let own = ways.own.as_ref().ok_or_else(|| {
        CommandError::new(codes::NETWORK, crate::browser::own::NOT_CONNECTED.to_string())
    })?;
    own.read(address).await.map_err(|e| {
        CommandError::new(
            codes::NETWORK,
            format!(
                "{e} There is no other way to this page: do not try it again. Look for another \
                 that says the same, or say plainly that you could not read it."
            ),
        )
    })
}

/// What the model is told when nothing worked, or nothing else was allowed.
fn refused(refusal: Refusal, ways: &Ways) -> String {
    let mut words = refusal.words();
    if matches!(ways.unseen, Unseen::On(_)) {
        words.push_str(" It was tried in a private browser as well.");
    }
    if ways.own.is_some() {
        words.push_str(
            " Their own browser can probably open it: read_web_page again with this address and \
             their_browser true, if the page matters. They may be asked first.",
        );
        return words;
    }
    if matches!(ways.unseen, Unseen::Off) {
        words.push_str(
            " A private browser might be let in, and is switched off: they can turn on \
             \u{201c}Let Jatayu use a browser\u{201d} in Settings \u{2192} Web search \u{2192} \
             Access. Tell them that once, at most.",
        );
    }
    words.push_str(
        " Do not try the address again. Look for another page that says the same; if what they \
         need is only here, say plainly that this site would not show it to you, and never guess \
         at what it says.",
    );
    words
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ways(unseen: Unseen, own: bool) -> Ways {
        Ways { unseen, own: own.then(Arc::default) }
    }

    #[test]
    fn the_model_is_told_only_of_what_is_there_to_try() {
        let on = || Unseen::On(Arc::default());
        let said = refused(Refusal::Status(403), &ways(on(), true));
        assert!(said.contains("403") && said.contains("their_browser"), "{said}");
        assert!(!said.contains("Settings"), "{said}");

        let said = refused(Refusal::Check, &ways(on(), false));
        assert!(!said.contains("their_browser") && !said.contains("Settings"), "{said}");
        assert!(said.contains("another page"), "{said}");

        let said = refused(Refusal::Check, &ways(Unseen::Off, false));
        assert!(said.contains("Settings"), "{said}");
        let said = refused(Refusal::Check, &ways(Unseen::Missing, false));
        assert!(!said.contains("Settings") && !said.contains("private browser"), "{said}");
    }
}
