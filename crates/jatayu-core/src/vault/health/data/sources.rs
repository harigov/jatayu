//! The sources data arrives through, and their state.

use super::*;
use crate::error::{Error, Result};
use crate::health::{CONNECTOR_STATE_OWNER_KIND, Connector, HealthSource, SourceStatus};
use crate::id::HealthSourceId;
use crate::record::RecordKind;
use crate::vault::Vault;
use crate::vault::session::{Domain, pick_domain};
use jiff::Timestamp;

impl Vault {
    // ---- sources --------------------------------------------------------

    pub fn health_sources(&self) -> Result<Vec<HealthSource>> {
        self.with_health(|h| h.list_sources())
    }

    pub fn health_source(&self, id: HealthSourceId) -> Result<HealthSource> {
        self.with_health(|h| h.get_source(id))
    }

    /// Create a source, or rename or pause one. `status` and `token_id` are
    /// never taken from the caller: the first is what arrival learned and the
    /// second is the phone's device id bound by `connect_phone_health_source`,
    /// so a stored source keeps its own and a new one starts with none. A
    /// stored source keeps its connector and its creation time too: what a
    /// connection is does not change under a rename.
    pub fn save_health_source(&self, source: &HealthSource) -> Result<HealthSource> {
        self.writable()?;
        let name = name_text("a connection's name", &source.name)?;
        let now = Timestamp::now();
        let saved = self.write_in(&self.gates.health, |u| {
            let health = u.health()?;
            let held = health.list_sources()?.into_iter().find(|s| s.id == source.id);
            let saved = match held {
                Some(held) => HealthSource { name, paused: source.paused, updated_at: now, ..held },
                None => HealthSource {
                    id: source.id,
                    connector: source.connector.clone(),
                    name,
                    paused: source.paused,
                    status: SourceStatus::default(),
                    token_id: String::new(),
                    fetched: false,
                    created_at: now,
                    updated_at: now,
                },
            };
            health.put_source(&saved)?;
            Ok(saved)
        })?;
        self.wrote(RecordKind::HealthSource, saved.id);
        Ok(saved)
    }

    /// The source a phone's own health reading feeds -- Apple Health on an
    /// iPhone, Health Connect on Android -- bound to that phone: the one of
    /// `connector` whose `token_id` is `device_id`, as it is, or a new one
    /// called `name` and bound to it. Found and made in one write, so a
    /// phone that asks twice at once still gets one source.
    ///
    /// A source found paused is resumed. A phone asks only when Health is
    /// turned on there (or it has no source yet), and turning Health off on
    /// the phone pauses its source here, so that a phone that stopped
    /// sending on purpose is not reported every day as gone quiet. Turned on
    /// again, the phone means to send, whoever paused it; a phone that finds
    /// its source paused at any other time stops rather than asking.
    ///
    /// `device_id` is the phone's own registry id, which the service takes
    /// from the authenticated caller and never from what it was sent: a
    /// phone can bind only itself. One phone has one source per connector;
    /// two phones have one each, and their readings meet in the series,
    /// where the same reading is stored once.
    ///
    /// Refused with `Invalid` for any other connector -- an export source is
    /// imported from the computer -- and for an empty device id or name.
    pub fn connect_phone_health_source(
        &self,
        connector: Connector,
        name: &str,
        device_id: &str,
    ) -> Result<HealthSource> {
        self.writable()?;
        if !connector.is_phone() {
            return Err(Error::Invalid(
                "only Apple Health and Health Connect are connected from a phone".into(),
            ));
        }
        let device_id = device_id.trim();
        if device_id.is_empty() || device_id.chars().count() > MAX_NAME {
            return Err(Error::Invalid("a phone's connection needs the phone's own id".into()));
        }
        let name = name_text("a connection's name", name)?;
        let now = Timestamp::now();
        let (source, changed) = self.write_in(&self.gates.health, |u| {
            let health = u.health()?;
            let held = health
                .list_sources()?
                .into_iter()
                .find(|s| s.connector == connector && s.token_id == device_id);
            if let Some(held) = held {
                if !held.paused {
                    return Ok((held, false));
                }
                let resumed = HealthSource { paused: false, updated_at: now, ..held };
                health.put_source(&resumed)?;
                return Ok((resumed, true));
            }
            let fresh = HealthSource {
                id: HealthSourceId::new(),
                connector,
                name,
                paused: false,
                status: SourceStatus::default(),
                token_id: device_id.to_string(),
                fetched: false,
                created_at: now,
                updated_at: now,
            };
            health.put_source(&fresh)?;
            Ok((fresh, true))
        })?;
        if changed {
            self.wrote(RecordKind::HealthSource, source.id);
        }
        Ok(source)
    }

    /// Delete the connection. What it brought stays. A fetched source's
    /// sealed state goes first: if forgetting it fails, the source is still
    /// there to show it and to be deleted again, rather than a password left
    /// behind with nothing on screen that names it.
    pub fn delete_health_source(&self, id: HealthSourceId) -> Result<()> {
        self.writable()?;
        self.write_in(&self.gates.health, |u| {
            let store = u.store.as_ref();
            if let Some(secrets) = store.secrets() {
                secrets.delete_secret(CONNECTOR_STATE_OWNER_KIND, &id.to_string())?;
            }
            pick_domain(store, Domain::Health, |s| s.health())?.delete_source(id)
        })?;
        self.wrote(RecordKind::HealthSource, id);
        Ok(())
    }

    // ---- a fetched source's sealed state ---------------------------------

    /// Make a fetched source -- one a connector fetches on a timer -- called
    /// `name`, and seal `state` beside it, in one gated section: a fetched
    /// source with no state can never be fetched, and a state with no source
    /// is a password nobody can see. The service signs in before it calls
    /// this, so what is sealed is a sign-in that worked.
    pub fn create_fetched_source(
        &self,
        connector: &Connector,
        name: &str,
        state: &serde_json::Value,
    ) -> Result<HealthSource> {
        self.writable()?;
        let name = name_text("a connection's name", name)?;
        let bytes = sealed_state(state)?;
        let now = Timestamp::now();
        let source = HealthSource {
            id: HealthSourceId::new(),
            connector: connector.clone(),
            name,
            paused: false,
            status: SourceStatus::default(),
            token_id: String::new(),
            fetched: true,
            created_at: now,
            updated_at: now,
        };
        self.write_in(&self.gates.health, |u| {
            let store = u.store.as_ref();
            let secrets = pick_domain(store, Domain::Secrets, |s| s.secrets())?;
            let health = pick_domain(store, Domain::Health, |s| s.health())?;
            secrets.put_secret(CONNECTOR_STATE_OWNER_KIND, &source.id.to_string(), &bytes)?;
            if let Err(e) = health.put_source(&source) {
                // Never leave a password behind for a source that is not there.
                let _ = secrets.delete_secret(CONNECTOR_STATE_OWNER_KIND, &source.id.to_string());
                return Err(e);
            }
            Ok(())
        })?;
        self.wrote(RecordKind::HealthSource, source.id);
        Ok(source)
    }

    /// Replace a fetched source's sealed state: the person signed in again,
    /// or a fetch renewed a session. Refused for a source that is not
    /// fetched, or is not there, so a state is never sealed beside nothing.
    ///
    /// `signed_in_again` -- the person typed it, and it worked -- also clears
    /// the source's `needs_sign_in` and `last_error`, so the card stops
    /// asking before the next batch arrives. A session renewed by the
    /// fetcher leaves the status alone.
    pub fn set_connector_state(
        &self,
        id: HealthSourceId,
        state: &serde_json::Value,
        signed_in_again: bool,
    ) -> Result<()> {
        self.writable()?;
        let bytes = sealed_state(state)?;
        let changed = self.write_in(&self.gates.health, |u| {
            let store = u.store.as_ref();
            let secrets = pick_domain(store, Domain::Secrets, |s| s.secrets())?;
            let health = pick_domain(store, Domain::Health, |s| s.health())?;
            let mut held = health.get_source(id)?;
            if !held.fetched {
                return Err(Error::Invalid("that connection is not one Jatayu fetches".into()));
            }
            secrets.put_secret(CONNECTOR_STATE_OWNER_KIND, &id.to_string(), &bytes)?;
            if signed_in_again && (held.status.needs_sign_in || !held.status.last_error.is_empty())
            {
                held.status.needs_sign_in = false;
                held.status.last_error.clear();
                held.updated_at = Timestamp::now();
                health.put_source(&held)?;
                return Ok(true);
            }
            Ok(false)
        })?;
        if changed {
            self.wrote(RecordKind::HealthSource, id);
        }
        Ok(())
    }

    /// A fetched source's sealed state, whole. **The one door** to it: only
    /// for code about to hand it to the source's connector. Fails, rather
    /// than answering nothing, when there is none.
    pub fn connector_state(&self, id: HealthSourceId) -> Result<serde_json::Value> {
        let bytes =
            self.with_secrets(|s| s.get_secret(CONNECTOR_STATE_OWNER_KIND, &id.to_string()))?;
        let bytes = bytes
            .ok_or_else(|| Error::Invalid("this connection needs you to sign in again".into()))?;
        serde_json::from_slice(&bytes)
            // A fixed message: serde's own would quote the decrypted bytes.
            .map_err(|_| Error::Invalid("the stored sign-in could not be read".into()))
    }

    /// Note on a source what went wrong fetching it -- or, with an empty
    /// `error`, that nothing is wrong any more -- and whether it waits for
    /// the person to sign in again. The source is not counted as heard from:
    /// nothing arrived. Writes nothing, and announces nothing, when both are
    /// as they were, so a fetch failing the same way every few minutes is
    /// not a change every few minutes.
    pub fn note_health_source_problem(
        &self,
        id: HealthSourceId,
        error: &str,
        needs_sign_in: bool,
    ) -> Result<()> {
        self.writable()?;
        let error = capped(error, MAX_ERROR);
        let changed = self.write_in(&self.gates.health, |u| {
            let health = u.health()?;
            let mut held = health.get_source(id)?;
            if held.status.last_error == error && held.status.needs_sign_in == needs_sign_in {
                return Ok(false);
            }
            held.status.last_error = error;
            held.status.needs_sign_in = needs_sign_in;
            health.put_source(&held)?;
            Ok(true)
        })?;
        if changed {
            self.wrote(RecordKind::HealthSource, id);
        }
        Ok(())
    }
}
