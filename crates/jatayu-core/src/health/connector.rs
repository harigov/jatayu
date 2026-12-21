//! What a connector is, as data: its id, and the description it gives of
//! itself.
//!
//! A connector is one way health data reaches the vault. A few are the
//! application's own -- the Apple export, this app on a phone, typing -- and
//! core names those, because the vault treats them specially (a phone binds
//! its source to itself; a push arrives unasked). `healthAutoExport` remains
//! only so old sources stay intelligible; it no longer receives pushes. Every other connector is somebody else's code behind
//! `jatayu-service`'s `health::connectors` contract, and core knows it only
//! by its id, the [`ConnectorInfo`] it describes itself with, and -- when it
//! is fetched on a timer -- [`HealthSource::fetched`](super::HealthSource)
//! and the sealed state beside its source. That is what lets a connector be
//! added, or one day loaded as a plugin, without a change here. See
//! `docs/plans/health-connectors.md`.

use super::HealthSource;
use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use std::borrow::Cow;

/// The forms and choices a description holds are the source contract's own,
/// so a source's description reaches the interface as it wrote it.
pub use jatayu_sources::{ConnectChoice, FieldKind, FormField, ImportForm, SignInForm, Writes};
use jatayu_sources::{SourceInfo, SourceWay};

/// `record_secrets.owner_kind` of a fetched source's sealed state; the owner
/// id is the source's id. Deleting the source deletes it.
pub const CONNECTOR_STATE_OWNER_KIND: &str = "health-connector";

/// The most a connector's sealed state may be, serialised.
pub const MAX_CONNECTOR_STATE: usize = 64 * 1024;

/// Longest connector id.
pub const MAX_CONNECTOR_ID: usize = 40;

/// Which connector a [`HealthSource`] is, by id: `"appleExport"`,
/// `"libre"`, ... Serialised as the bare string, which is what the enum it
/// replaced serialised as, so stored sources read the same.
///
/// An id is 1 to [`MAX_CONNECTOR_ID`] ASCII letters, digits and dashes
/// ([`Connector::new`]). The consts are the connectors the application
/// itself implements; any other id is one the service's registry knows, or
/// -- a plugin since removed, say -- knows no longer.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(transparent)]
pub struct Connector(#[cfg_attr(feature = "schema", schemars(with = "String"))] Cow<'static, str>);

impl Connector {
    /// Apple Health's `export.zip`, imported from a file.
    pub const APPLE_EXPORT: Connector = Connector(Cow::Borrowed("appleExport"));
    /// Retired: the Health Auto Export iOS app's REST API automations. Kept
    /// so old sources show a readable card; nothing pushes to it now.
    pub const HEALTH_AUTO_EXPORT: Connector = Connector(Cow::Borrowed("healthAutoExport"));
    /// What a person types in here.
    pub const MANUAL: Connector = Connector(Cow::Borrowed("manual"));
    /// HealthKit on an iPhone, read by this app's own phone build with
    /// anchored queries and sent with `record_phone_health`
    /// ([`connect::phone`](super::connect::phone)). The phone binds the
    /// source to its own paired device with `connect_phone_health`, so
    /// `token_id` is that device's registry id.
    pub const APPLE_HEALTH: Connector = Connector(Cow::Borrowed("appleHealth"));
    /// Health Connect on an Android phone, read by this app's own phone
    /// build with change tokens and sent as [`Connector::APPLE_HEALTH`] is.
    /// Health Connect has no cloud API: the phone is the only way to it.
    pub const HEALTH_CONNECT: Connector = Connector(Cow::Borrowed("healthConnect"));

    /// A connector named `id`, or `None` when `id` is not one an id can be.
    pub fn new(id: &str) -> Option<Connector> {
        let ok = (1..=MAX_CONNECTOR_ID).contains(&id.len())
            && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-');
        ok.then(|| Connector(Cow::Owned(id.to_string())))
    }

    /// For a connector's own `const` id, checked by its tests.
    pub const fn from_static(id: &'static str) -> Connector {
        Connector(Cow::Borrowed(id))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The phone app's own connectors, which only `connect_phone_health`
    /// creates and only `record_phone_health` feeds.
    pub fn is_phone(&self) -> bool {
        *self == Connector::APPLE_HEALTH || *self == Connector::HEALTH_CONNECT
    }

    /// A connector that pushes to the application by itself -- this app on a
    /// phone -- so a long silence means something stopped. A fetched source
    /// arrives unasked too, but that is the source's
    /// ([`HealthSource::arrives_unasked`]), not the connector's. Retired
    /// `healthAutoExport` sources are not watched as if they still sent.
    pub fn is_pushed(&self) -> bool {
        self.is_phone()
    }

    /// One of the connectors the application itself implements.
    pub fn is_native(&self) -> bool {
        [
            Connector::APPLE_EXPORT,
            Connector::HEALTH_AUTO_EXPORT,
            Connector::MANUAL,
            Connector::APPLE_HEALTH,
            Connector::HEALTH_CONNECT,
        ]
        .contains(self)
    }
}

impl Default for Connector {
    fn default() -> Self {
        Connector::APPLE_EXPORT
    }
}

impl std::fmt::Display for Connector {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl HealthSource {
    /// Data from this source arrives by itself -- pushed from a phone, or
    /// fetched on a timer -- so a long silence means something stopped (the
    /// app was closed for days, a permission was taken away, a sensor
    /// stopped sharing) and Today and the reminders say so. An export is
    /// imported when somebody chooses to, and typing is typing: neither is
    /// ever "quiet".
    pub fn arrives_unasked(&self) -> bool {
        self.connector.is_pushed() || self.fetched
    }

    /// When this source was last heard from, for saying it went quiet. One
    /// that sends by itself is heard when it sends. A fetched one is asked
    /// every few minutes and answers whether or not its device has anything
    /// new -- a sensor that ended still answers -- so it is heard when it
    /// last brought a reading.
    pub fn heard_at(&self) -> Option<Timestamp> {
        if self.fetched { self.status.newest_sample_at } else { self.status.last_received_at }
    }
}

/// How a connector's data reaches the vault.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum ConnectorWay {
    /// The application's own way: a push endpoint, the phone app, the Apple
    /// export's importer, typing. The description is all there is to it.
    Native,
    /// Fetched by the application on a timer, after the person signs in:
    /// `connect_health_source`, then `sync_health_source` or the loop.
    Fetched,
    /// Read from a file the person chooses: `import_health_file`.
    Imported,
}

/// What a connector says of itself: everything the interface needs to show
/// it and everything the host needs to run it, as data. A plugin's comes
/// from its manifest.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ConnectorInfo {
    pub id: Connector,
    /// What it is called: "FreeStyle Libre". A new source's name when nothing
    /// better is known, a notification's title, "Connect FreeStyle Libre".
    pub name: String,
    /// A card's subtitle: "FreeStyle Libre, through LibreLinkUp".
    pub describe: String,
    /// An icon from the application's own set; the interface falls back to
    /// a plain one for a name it does not have.
    pub icon: String,
    pub way: ConnectorWay,
    /// How often a fetched connector is fetched; 0 for any other.
    #[serde(default)]
    pub every_minutes: u32,
    /// The hosts a fetched connector may reach, exactly
    /// (`"api.libreview.io"`); the host's `Net` refuses any other.
    #[serde(default)]
    pub hosts: Vec<String>,
    /// What a source sends in; the host refuses anything else. Empty for the
    /// application's own ways in, which file through their own paths.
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
    /// How a fetched connector is signed in to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sign_in: Option<SignInForm>,
    /// How an imported connector's file is chosen.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub import: Option<ImportForm>,
}

impl ConnectorInfo {
    /// What the interface is sent for a source's own description, or why
    /// the host will not offer it: an id that is not one, or one of the
    /// application's own.
    pub fn from_source(info: &SourceInfo) -> Result<ConnectorInfo, String> {
        let id =
            Connector::new(&info.id).ok_or_else(|| format!("{:?} is not a source id", info.id))?;
        if id.is_native() {
            return Err(format!("{id} is one of the application's own"));
        }
        Ok(ConnectorInfo {
            id,
            name: info.name.clone(),
            describe: info.describe.clone(),
            icon: info.icon.clone(),
            way: match info.way {
                SourceWay::Fetched => ConnectorWay::Fetched,
                SourceWay::Imported => ConnectorWay::Imported,
            },
            every_minutes: info.every_minutes,
            hosts: info.hosts.clone(),
            writes: info.writes.clone(),
            quiet_words: info.quiet_words.clone(),
            quiet_hint: info.quiet_hint.clone(),
            sign_in: info.sign_in.clone(),
            import: info.import.clone(),
        })
    }
}

/// What `connect_health_source` answers: the source it connected, or --
/// when there was more than one thing to connect to and none was chosen --
/// the choices, with nothing stored.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct HealthConnect {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<HealthSource>,
    #[serde(default)]
    pub choices: Vec<ConnectChoice>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_serialise_as_the_bare_strings_the_enum_did() {
        assert_eq!(serde_json::to_string(&Connector::APPLE_EXPORT).unwrap(), "\"appleExport\"");
        let read: Connector = serde_json::from_str("\"healthConnect\"").unwrap();
        assert_eq!(read, Connector::HEALTH_CONNECT);
        assert!(read.is_phone() && read.is_pushed() && read.is_native());
        let other: Connector = serde_json::from_str("\"libre\"").unwrap();
        assert!(!other.is_native() && !other.is_pushed());
        assert_eq!(other.as_str(), "libre");
    }

    #[test]
    fn an_id_is_short_and_plain() {
        assert!(Connector::new("libre").is_some());
        assert!(Connector::new("oura-ring-2").is_some());
        for bad in ["", "a b", "x/../y", "é", &"a".repeat(MAX_CONNECTOR_ID + 1)] {
            assert!(Connector::new(bad).is_none(), "{bad:?}");
        }
    }
}
