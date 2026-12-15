//! What a source says about itself: everything the interface needs to show
//! it and everything the host needs to run it, as data.

use serde::{Deserialize, Serialize};

/// The longest a source's id may be.
pub const MAX_ID: usize = 40;

/// What a source says of itself. The host checks it before the source is
/// offered ([`crate::testing::conformance::description`] says what is
/// checked), and turns it into what the interface is sent.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "schema"), derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct SourceInfo {
    /// 1 to [`MAX_ID`] of `A-Z a-z 0-9 -`, and none the host keeps for its
    /// own sources. Stored with every connection made from it, so it never
    /// changes once released.
    pub id: String,
    /// What it is called: "FreeStyle Libre". A new connection's name when
    /// nothing better is known, a notification's title, "Connect FreeStyle
    /// Libre".
    pub name: String,
    /// A card's subtitle: "FreeStyle Libre, through LibreLinkUp".
    pub describe: String,
    /// An icon from the application's own set; the interface falls back to
    /// a plain one for a name it does not have.
    pub icon: String,
    pub way: SourceWay,
    /// How often a fetched source is fetched; 0 for an imported one.
    #[serde(default)]
    pub every_minutes: u32,
    /// The hosts a fetched source may reach, exactly (`"api.libreview.io"`):
    /// the [`Net`](crate::Net) it is handed refuses any other.
    #[serde(default)]
    pub hosts: Vec<String>,
    /// What it sends in. The host refuses a batch with anything else in it.
    #[serde(default)]
    pub writes: Writes,
    /// What a quiet notice says is missing: "glucose" makes "No glucose from
    /// Sam since 9:40". Empty says "readings".
    #[serde(default)]
    pub quiet_words: String,
    /// What a quiet notice suggests may have stopped it ("The sensor may
    /// have ended, ..."). Empty says nothing more.
    #[serde(default)]
    pub quiet_hint: String,
    /// How a fetched source is signed in to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sign_in: Option<SignInForm>,
    /// How an imported source's file is chosen.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub import: Option<ImportForm>,
}

/// How a source's data arrives.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "schema"), derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum SourceWay {
    /// Signed in to once, then fetched every [`SourceInfo::every_minutes`]
    /// while the vault is open: [`Fetch`](crate::Fetch).
    Fetched,
    /// A file the person chooses: [`Import`](crate::Import).
    Imported,
}

/// What a source may send in, declared up front. A field per kind of record;
/// a kind not named here is one the source never sends.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "schema"), derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Writes {
    /// Health metrics, as Health names them (`"blood_glucose"`), that its
    /// [`Reading`](crate::Reading)s may be of.
    #[serde(default)]
    pub readings: Vec<String>,
}

/// The sign-in form of a fetched source. Every text here is plain text in
/// which `**bold**` is the only markup: a connector's words are never HTML.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "schema"), derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct SignInForm {
    /// One sentence above the fields.
    pub lead: String,
    /// The disclosure the setup steps sit under ("How to set up
    /// LibreLinkUp"); empty with no steps.
    #[serde(default)]
    pub steps_title: String,
    #[serde(default)]
    pub steps: Vec<String>,
    pub fields: Vec<FormField>,
    /// The question over the choices, when an answer has them ("This account
    /// follows more than one person. Whose glucose is this?").
    #[serde(default)]
    pub choose: String,
    /// Small print under the form.
    #[serde(default)]
    pub note: String,
}

/// One field of a [`SignInForm`]. Every field is required.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "schema"), derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct FormField {
    /// What the value is sent under in `connect_health_source`'s `fields`.
    pub key: String,
    pub label: String,
    pub kind: FieldKind,
    /// The longest value taken, in characters.
    pub max_len: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "schema"), derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum FieldKind {
    Text,
    /// Filled as a username by a password manager.
    Email,
    /// Never shown, never filled in for the person, never kept by the
    /// interface once the form closes.
    Password,
}

/// How an imported source's file is chosen. Plain text with `**bold**`,
/// as [`SignInForm`]'s.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "schema"), derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ImportForm {
    /// The section's heading ("Import a LibreView export").
    pub title: String,
    pub lead: String,
    #[serde(default)]
    pub steps_title: String,
    #[serde(default)]
    pub steps: Vec<String>,
    /// File extensions the chooser offers (`".csv"`).
    pub accept: Vec<String>,
    /// The button's words ("Choose a LibreView .csv…").
    pub button: String,
    /// The largest file taken.
    pub max_bytes: u64,
}

/// One thing to pick from when signing in found several: a person a
/// LibreLinkUp account follows, say.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "schema"), derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ConnectChoice {
    /// What is sent back as `choice`; the connector's own id for it.
    pub id: String,
    pub label: String,
}
