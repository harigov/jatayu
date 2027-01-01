//! What somebody calls the places they go to: "browser" for a workspace,
//! "GitHub PRs" for a page. Theirs, so it is in the vault and goes with them
//! to every computer, where a [map](super::map) stays on the one it describes.

use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use super::names::{is, is_app, plain};
use crate::error::{Error, Result};

/// The most names kept, and the longest of each of their parts.
pub const MAX_NAMES: usize = 500;
pub const MAX_LEN: usize = 400;

/// Every name they have given a place. One sealed record.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", default)]
pub struct PlaceNames {
    pub names: Vec<PlaceName>,
}

/// One of them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct PlaceName {
    /// What they say.
    pub says: String,
    /// The application it is in. `None` for a page, which opens in the browser.
    #[serde(default)]
    pub app: Option<String>,
    /// The name it has there, or the page's address.
    pub stands_for: String,
    pub since: Timestamp,
}

impl PlaceName {
    pub fn is_page(&self) -> bool {
        self.app.is_none()
    }
}

/// The additional authenticated data the [`PlaceNames`] record is sealed under.
pub fn place_names_aad() -> Vec<u8> {
    b"jatayu.placeNames.v1".to_vec()
}

impl PlaceNames {
    /// Call it that from now on, in place of anything else of that name in the
    /// same application.
    pub fn call(&mut self, name: PlaceName) -> Result<()> {
        let parts = [Some(&name.says), name.app.as_ref(), Some(&name.stands_for)];
        if parts.into_iter().flatten().any(|p| p.trim().is_empty() || p.len() > MAX_LEN) {
            return Err(Error::Invalid(
                "A name and what it stands for have to say something.".into(),
            ));
        }
        if name.is_page()
            && !["https://", "http://"].iter().any(|scheme| name.stands_for.starts_with(scheme))
        {
            return Err(Error::Invalid("That isn\u{2019}t the address of a page.".into()));
        }
        self.forget(&name.says, name.app.as_deref());
        self.names.push(name);
        let over = self.names.len().saturating_sub(MAX_NAMES);
        self.names.drain(..over);
        Ok(())
    }

    /// What `says` stands for: in `app` when one was named, and wherever they
    /// last used it otherwise.
    pub fn find(&self, says: &str, app: Option<&str>) -> Option<&PlaceName> {
        self.names.iter().rev().find(|name| {
            is(says, &name.says)
                && match (app, &name.app) {
                    (Some(app), Some(known)) => is_app(known, app),
                    (Some(_), None) => false,
                    (None, _) => true,
                }
        })
    }

    /// Say whether there was one to forget.
    pub fn forget(&mut self, says: &str, app: Option<&str>) -> bool {
        let before = self.names.len();
        let same = |a: Option<&str>, b: Option<&str>| a.map(plain) == b.map(plain);
        self.names.retain(|n| plain(&n.says) != plain(says) || !same(n.app.as_deref(), app));
        self.names.len() != before
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn name(says: &str, app: Option<&str>, stands_for: &str) -> PlaceName {
        PlaceName {
            says: says.into(),
            app: app.map(str::to_string),
            stands_for: stands_for.into(),
            since: Timestamp::UNIX_EPOCH,
        }
    }

    #[test]
    fn a_name_is_kept_for_its_application_and_changed_when_said_again() {
        let mut names = PlaceNames::default();
        names.call(name("Nick", Some("Slack"), "Nick Alvarez")).unwrap();
        names.call(name("nick", Some("Signal"), "Nick Brown")).unwrap();
        assert_eq!(names.find("Nick", Some("slack")).unwrap().stands_for, "Nick Alvarez");
        assert_eq!(names.find("nick", None).unwrap().stands_for, "Nick Brown", "the last given");
        names.call(name("NICK", Some("slack"), "Nick Stone")).unwrap();
        assert_eq!(names.names.len(), 2);
        assert_eq!(names.find("nick", Some("Slack")).unwrap().stands_for, "Nick Stone");
        assert!(names.find("nora", None).is_none());
        assert!(names.forget("nick", Some("Slack")) && !names.forget("nick", Some("Slack")));
    }

    #[test]
    fn a_page_has_an_address_and_no_application() {
        let mut names = PlaceNames::default();
        assert!(names.call(name("github prs", None, "javascript:alert(1)")).is_err());
        assert!(names.call(name(" ", None, "https://example.com")).is_err());
        names.call(name("GitHub PRs", None, "https://github.com/pulls")).unwrap();
        assert!(names.find("github prs", None).unwrap().is_page());
        assert!(names.find("github prs", Some("Slack")).is_none());
    }
}
