//! The models: which ones this vault asks, where they are, and the keys that
//! reach them. See [`crate::llm`] for the shape and the reasoning.
//!
//! Application settings rather than a domain's, so they sit on the store's
//! base trait as the profile does, and the keys are one sealed map in the
//! [`SecretStore`]. Nothing here hands a key out except
//! [`Vault::model_access`], which is the one door a caller about to open a
//! socket goes through.

use std::collections::BTreeMap;

use super::Vault;
use crate::error::{Error, Result};
use crate::imagegen::{ImageAccess, ImageConfig};
use crate::llm::{
    DecisionAccess, LLMConfig, MODEL_KEYS_OWNER_ID, MODEL_KEYS_OWNER_KIND, ModelAccess, ModelKeys,
    ModelSettings, ModelSlot, ModelSources, ModelTier, SERVER_ACK_PREFIX, SharedModels,
    server_acknowledgement,
};
use crate::speech::{SpeechAccess, SpeechConfig, VoiceAccess, VoiceConfig};
use crate::store::JournalStore;

impl Vault {
    /// Which models this vault asks for.
    pub fn model_settings(&self) -> Result<ModelSettings> {
        self.read(|u| Ok(Models::read(u.store.as_ref())?.settings))
    }

    /// The key filed under `endpoint`, spelt as the models spell it (no
    /// trailing slash), whether or not any model points there yet: what lets
    /// the setup wizard list a provider's models with a key typed on an
    /// earlier step. Opened here and handed to the caller, who must never
    /// log or echo it.
    pub fn model_key_at(&self, endpoint: &str) -> Result<Option<String>> {
        self.read(|u| {
            let models = Models::read(u.store.as_ref())?;
            Ok(models.key_for(endpoint.trim_end_matches('/')).map(str::to_string))
        })
    }

    /// The models, and which of the endpoints they name have a key stored --
    /// what Settings → Models draws, read together so the two cannot
    /// disagree. The keys are opened to answer, inside this function, and
    /// only the endpoints leave it. The speech model's endpoint is among
    /// them, so its card can say a key is stored too, and so is that of the
    /// eloquence model, chosen under Meetings.
    pub fn model_settings_and_keyed(&self) -> Result<(ModelSettings, Vec<String>)> {
        self.read(|u| {
            let models = Models::read(u.store.as_ref())?;
            let eloquence = eloquence_endpoint(u.store.as_ref())?;
            let mut endpoints = models.settings.all_endpoints();
            if let Some(e) = eloquence.as_deref().filter(|e| !endpoints.contains(e)) {
                endpoints.push(e);
            }
            let keyed = endpoints
                .into_iter()
                .filter(|e| models.key_for(e).is_some())
                .map(str::to_string)
                .collect();
            Ok((models.settings, keyed))
        })
    }

    /// Replace the models.
    ///
    /// Two things happen with the write, and belong with it rather than
    /// with whoever called: keys for endpoints no card points at any
    /// more are forgotten, so a key cannot linger out of sight and come back
    /// into use when a model is pointed back (the endpoint of the eloquence
    /// model, chosen under Meetings, counts as pointed at); and if the endpoints mail may
    /// go to changed, every account's mail acknowledgement is cleared, since
    /// what each person agreed to was "my mail may go to *these*" -- unless
    /// the change only took endpoints away (a decision model moved to this
    /// computer, a tier switched off). Somebody who agreed to more has
    /// agreed to less, so an acknowledgement of the old list is moved to the
    /// new one instead of being cleared out from under the mail features
    /// that rely on it. The speech, voice and image models count for both
    /// rules: what they are sent can be a person's words, so one moved to a
    /// new address clears the tick like a tier does. An acknowledgement that
    /// names only a server's endpoints is left as it is: nothing it names
    /// changed.
    pub fn save_model_settings(&self, settings: &ModelSettings) -> Result<()> {
        self.writable()?;
        // Any save from this build has seen the reasoning default, so the
        // one-time upgrade never runs again over what the person chose here
        // -- even an earlier build later saving this record without the field.
        let mut settings = settings.clone();
        settings.reasoning_defaults = Some(true);
        let (before, fewer) = self.write(|u| {
            let store = u.store.as_ref();
            let old = Models::read(store)?.settings;
            settings.validate_changed_from(&old)?;
            let before = old.acknowledgement_name();
            let fewer = settings.all_endpoints().iter().all(|e| old.all_endpoints().contains(e));
            store.put_model_settings(&settings)?;
            forget_unused_keys(store)?;
            Ok((before, fewer))
        })?;
        let after = settings.acknowledgement_name();
        if before != after && self.supports_accounts() {
            for mut account in self.accounts()? {
                let Some(ack) = account.assistant_provider_acknowledged.take() else { continue };
                let of_a_server =
                    ack.split(", ").filter(|e| e.starts_with(SERVER_ACK_PREFIX)).count();
                if of_a_server == ack.split(", ").count() {
                    continue;
                }
                if fewer && ack == before {
                    account.assistant_provider_acknowledged = Some(after.clone());
                } else if fewer && of_a_server > 0 {
                    account.assistant_provider_acknowledged = Some(ack);
                }
                self.save_account(&account)?;
            }
        }
        Ok(())
    }

    /// Bring a vault saved before the default reasoning effort up to it, once:
    /// an unset Medium effort becomes [`DEFAULT_ASSISTANT_EFFORT`], and the
    /// marker is written so a later choice of the provider's default is left
    /// alone. Answers whether it changed anything; saves nothing otherwise.
    pub fn upgrade_model_settings(&self) -> Result<usize> {
        self.writable()?;
        self.write(|u| {
            let store = u.store.as_ref();
            let models = Models::read(store)?;
            let mut settings = models.settings.clone();
            if !settings.bring_reasoning_defaults_up_to_date() {
                return Ok(0);
            }
            settings.validate_changed_from(&models.settings)?;
            store.put_model_settings(&settings)?;
            Ok(1)
        })
    }

    /// Store the key for the endpoint `slot` points at, replacing any key
    /// stored for it before.
    ///
    /// By card rather than by address, so that where a key goes is decided by
    /// the saved settings and not by whoever is calling: the pane saves the
    /// address first and the key second. Every other card at the same
    /// endpoint uses the same key from then on -- see [`crate::llm`].
    pub fn set_model_key(&self, slot: impl Into<ModelSlot>, key: &str) -> Result<()> {
        let slot = slot.into();
        self.writable()?;
        let key = key.trim();
        if key.is_empty() {
            return Err(Error::Invalid("an API key can’t be empty".into()));
        }
        self.write(|u| {
            let store = u.store.as_ref();
            let settings = Models::read(store)?.settings;
            let endpoint = key_endpoint(&settings, slot)?;
            let mut keys = read_keys(store)?;
            keys.insert(endpoint.to_string(), key.to_string());
            write_keys(store, &keys)
        })
    }

    /// Forget the key for the endpoint `slot` points at -- which is every
    /// card's at that endpoint, since they share it.
    pub fn clear_model_key(&self, slot: impl Into<ModelSlot>) -> Result<()> {
        let slot = slot.into();
        self.writable()?;
        self.write(|u| {
            let store = u.store.as_ref();
            let settings = Models::read(store)?.settings;
            let endpoint = key_endpoint(&settings, slot)?;
            let mut keys = read_keys(store)?;
            if keys.remove(endpoint).is_some() {
                write_keys(store, &keys)?;
            }
            Ok(())
        })
    }

    /// The model `tier`'s work runs on, with the key it needs.
    ///
    /// Deliberately the *only* way out for a model key: a caller asking for
    /// this is announcing that it is about to open a socket. Everything that
    /// merely wants to draw the settings calls [`Vault::model_settings`] and
    /// gets no key.
    ///
    /// Large resolves to Medium when it is not set, and Small to nothing --
    /// see [`ModelSettings::resolve`]. Fails rather than returning a keyless
    /// configuration when a key is needed, so "nothing happens" cannot be a
    /// state the interface has to diagnose. Which *feature* may ask is not
    /// decided here: the assistant's switch, the quick-ask policy and mail's
    /// own gate are each checked by the door that serves them -- mail's
    /// against [`ModelAccess::acknowledgement`], the snapshot this answer was
    /// read from.
    ///
    /// On a server holding several people's vaults, a tier the person has
    /// not set is answered by the server's models ([`SharedModels`]) with
    /// the server's key, and its acknowledgement names the server's endpoints
    /// ([`server_acknowledgement`]); one they set names their own. Large unset
    /// follows Medium, as it always does: the server answers for it only if
    /// Medium is the server's too.
    pub fn model_access(&self, tier: ModelTier) -> Result<ModelAccess> {
        let shared = self.shared_models();
        let own = self.read(|u| {
            let models = Models::read(u.store.as_ref())?;
            if shared.is_some() && serves_tier(&models.settings, tier) {
                return Ok(None);
            }
            let mut access = self.own_model_access(&models, tier)?;
            if shared.is_some() {
                access.acknowledgement = own_in_use(&models.settings);
            }
            Ok(Some(access))
        })?;
        match (own, shared) {
            (Some(access), _) => Ok(access),
            (None, Some(shared)) => {
                let mut access = shared.model_access(tier)?;
                access.acknowledgement = self.server_access_acknowledgement(
                    shared.as_ref(),
                    Some(access.config.endpoint()),
                )?;
                Ok(access)
            }
            (None, None) => Err(no_server_models()),
        }
    }

    /// [`Vault::model_access`] from this person's own settings.
    fn own_model_access(&self, models: &Models, tier: ModelTier) -> Result<ModelAccess> {
        let (used, config) =
            models.settings.resolve(tier).ok_or_else(|| switched_off(tier.into()))?;
        llm_access(models, config, used.label().to_lowercase(), used)
    }

    /// The assistant's model on a spoken turn: the person's own Voice mode
    /// card when it has one, else their Medium model, with the key where that
    /// model points.
    ///
    /// A voice turn is an ordinary assistant turn, so it may use every tool
    /// Medium does, including mail; its endpoint therefore counts in
    /// [`ModelSettings::acknowledgement_name`] like a tier's.
    ///
    /// On a server holding several people's vaults, an unset Voice mode and
    /// unset Medium are answered by the server's own, as Large is.
    pub fn voice_mode_access(&self) -> Result<ModelAccess> {
        let shared = self.shared_models();
        let own = self.read(|u| {
            let models = Models::read(u.store.as_ref())?;
            if shared.is_some()
                && models.settings.voice_mode_unset()
                && models.settings.medium_unset()
            {
                return Ok(None);
            }
            let mut access = own_voice_mode_access(&models)?;
            if shared.is_some() {
                access.acknowledgement = own_in_use(&models.settings);
            }
            Ok(Some(access))
        })?;
        match (own, shared) {
            (Some(access), _) => Ok(access),
            (None, Some(shared)) => {
                let mut access = shared.voice_mode_access()?;
                access.acknowledgement = self.server_access_acknowledgement(
                    shared.as_ref(),
                    Some(access.config.endpoint()),
                )?;
                Ok(access)
            }
            (None, None) => Err(no_server_models()),
        }
    }

    /// The decision model, with the key it needs -- [`Vault::model_access`]
    /// for the one card that is not a tier, and on the same terms: the only
    /// way its key leaves the vault, failing rather than answering keyless
    /// when a key is needed, and carrying the acknowledgement of the same
    /// read so mail's gate checks the snapshot the request is made under.
    ///
    /// Not switched on is an error, as Small's is: mail sorting reads it as
    /// "sort on the small model instead".
    ///
    /// Unset on a server's vault, the server's decision model answers, with
    /// the server's acknowledgement.
    pub fn decision_access(&self) -> Result<DecisionAccess> {
        let shared = self.shared_models();
        let own = self.read(|u| {
            let models = Models::read(u.store.as_ref())?;
            if shared.is_some() && models.settings.decision_unset() {
                return Ok(None);
            }
            let mut access = Self::own_decision_access(&models)?;
            if shared.is_some() {
                access.acknowledgement = own_in_use(&models.settings);
            }
            Ok(Some(access))
        })?;
        match (own, shared) {
            (Some(access), _) => Ok(access),
            (None, Some(shared)) => {
                let mut access = shared.decision_access()?;
                access.acknowledgement =
                    self.server_access_acknowledgement(shared.as_ref(), access.config.endpoint())?;
                Ok(access)
            }
            (None, None) => Err(no_server_models()),
        }
    }

    /// [`Vault::decision_access`] from this person's own settings.
    fn own_decision_access(models: &Models) -> Result<DecisionAccess> {
        {
            let config = models
                .settings
                .decision
                .as_ref()
                .ok_or_else(|| switched_off(ModelSlot::Decision))?;
            config.validate().map_err(|e| match e {
                Error::Invalid(why) => Error::Invalid(format!(
                    "The sorting model isn’t working: {why}. Check it in Settings → Models."
                )),
                other => other,
            })?;
            // A model on this computer has no endpoint, so no key either.
            let endpoint = config.endpoint();
            let key = endpoint.and_then(|e| models.key_for(e)).map(str::to_string);
            if key.is_none() && config.needs_key() {
                return Err(Error::Invalid(format!(
                    "Add an API key for {} in Settings → Models.",
                    endpoint.unwrap_or_default()
                )));
            }
            Ok(DecisionAccess {
                config: config.clone(),
                key,
                acknowledgement: models.settings.acknowledgement_name(),
                meter: None,
            })
        }
    }

    /// The speech model, with the key it needs -- [`Vault::model_access`] for
    /// the card that turns speech into text, and on the same terms: the only
    /// way its key leaves the vault, so every transcriber is built from what
    /// this answers, and failing rather than answering keyless when a key is
    /// needed, so "nothing was transcribed" is never the first sign of a
    /// missing one. No acknowledgement rides along: speech carries no mail.
    ///
    /// Not switched on is an error, as Small's is.
    ///
    /// Unset on a server's vault, the server's speech model answers.
    ///
    /// A choice of this device's own ([`Vault::set_device_speech`]) comes
    /// before both.
    pub fn speech_access(&self) -> Result<SpeechAccess> {
        self.speech_access_for(self.device_speech().speech)
    }

    /// [`Vault::speech_access`] for a device that chose `device` for itself
    /// -- this one, or one connected to the vault from elsewhere -- and the
    /// vault's choice for one that chose nothing.
    ///
    /// The language is the vault's unless the device named one: a device
    /// chooses who listens, and the person speaks what they speak.
    pub fn speech_access_for(&self, device: Option<SpeechConfig>) -> Result<SpeechAccess> {
        if let Some(mut config) = device {
            return self.read(|u| {
                let models = Models::read(u.store.as_ref())?;
                if config.language.is_none() {
                    config.language =
                        models.settings.speech.as_ref().and_then(|s| s.language.clone());
                }
                let (config, key) = card_access(&models, Some(&config), ModelSlot::Speech)?;
                Ok(SpeechAccess { config, key, meter: None })
            });
        }
        let shared = self.shared_models();
        let own = self.read(|u| {
            let models = Models::read(u.store.as_ref())?;
            if shared.is_some() && models.settings.speech_unset() {
                return Ok(None);
            }
            // A recogniser on this computer has no endpoint, so no key.
            let (config, key) =
                card_access(&models, models.settings.speech.as_ref(), ModelSlot::Speech)?;
            Ok(Some(SpeechAccess { config, key, meter: None }))
        })?;
        match (own, shared) {
            (Some(access), _) => Ok(access),
            (None, Some(shared)) => shared.speech_access(),
            (None, None) => Err(no_server_models()),
        }
    }

    /// The voice, with the key it needs -- [`Vault::speech_access`] for the
    /// card that turns the assistant's words into speech, on the same terms.
    ///
    /// With the person's pronunciations, which are the assistant's settings'
    /// -- and none when this vault's backend keeps no assistant, or they
    /// cannot be read: the voice still speaks, for Listen and a call as much
    /// as for the assistant.
    ///
    /// Unset on a server's vault, the server's voice speaks -- with *this*
    /// person's pronunciations, which are theirs and not the server's.
    ///
    /// A choice of this device's own comes before both.
    pub fn voice_access(&self) -> Result<VoiceAccess> {
        self.voice_access_for(self.device_speech().voice)
    }

    /// [`Vault::voice_access`] for a device that chose `device` for itself:
    /// see [`Vault::speech_access_for`].
    pub fn voice_access_for(&self, device: Option<VoiceConfig>) -> Result<VoiceAccess> {
        let shared = self.shared_models();
        let own = self.read(|u| {
            let models = Models::read(u.store.as_ref())?;
            if let Some(voice) = &device {
                return card_access(&models, Some(voice), ModelSlot::Voice).map(Some);
            }
            if shared.is_some() && models.settings.voice_unset() {
                return Ok(None);
            }
            card_access(&models, models.settings.voice.as_ref(), ModelSlot::Voice).map(Some)
        })?;
        let served = match (&own, &shared) {
            (None, Some(shared)) => Some(shared.voice_access()?),
            _ => None,
        };
        let pronunciations = match self.supports_agent().then(|| self.agent_settings()) {
            Some(Ok(settings)) => settings.pronunciations,
            Some(Err(e)) => {
                tracing::warn!(error = %e, "could not read how words are to be said");
                Vec::new()
            }
            None => Vec::new(),
        };
        if let Some(mut access) = served {
            access.pronunciations = pronunciations;
            return Ok(access);
        }
        let (config, key) = own.ok_or_else(no_server_models)?;
        Ok(VoiceAccess { config, key, pronunciations, meter: None })
    }

    /// The picture model, with the key it needs -- [`Vault::speech_access`]
    /// for the card that makes a picture, on the same terms.
    ///
    /// Unset on a server's vault, the server's picture model answers.
    pub fn image_access(&self) -> Result<ImageAccess> {
        let shared = self.shared_models();
        let own = self.read(|u| {
            let models = Models::read(u.store.as_ref())?;
            if shared.is_some() && models.settings.image_unset() {
                return Ok(None);
            }
            let (config, key) =
                card_access(&models, models.settings.image.as_ref(), ModelSlot::Image)?;
            Ok(Some(ImageAccess { config, key, meter: None }))
        })?;
        match (own, shared) {
            (Some(access), _) => Ok(access),
            (None, Some(shared)) => shared.image_access(),
            (None, None) => Err(no_server_models()),
        }
    }

    /// Which slots the server answers for, and what the server's models are,
    /// keyless: what Settings → Models needs to say "the server's" beside a
    /// card. On a personal installation `shared` is false and nothing is
    /// listed. The person's own settings stay [`Vault::model_settings`]'s.
    pub fn model_sources(&self) -> Result<ModelSources> {
        let Some(shared) = self.shared_models() else {
            return Ok(ModelSources {
                shared: false,
                slots: Vec::new(),
                settings: None,
                acknowledgement: None,
            });
        };
        let own = self.model_settings()?;
        let server = shared.model_settings()?;
        let slots = ModelSlot::ALL
            .into_iter()
            .filter(|slot| own.is_unset(*slot) && served_by(&server, *slot, &own))
            .collect();
        let acknowledgement = Some(joined(server_in_use(&own, &server)));
        Ok(ModelSources { shared: true, slots, settings: Some(server), acknowledgement })
    }

    /// What somebody is asked to agree to before mail is read: every endpoint
    /// their models run on. `own` is this vault's settings. On a personal
    /// installation that is [`ModelSettings::acknowledgement_name`]; on a
    /// server of several people it takes in the server's, marked as the
    /// server's, for the slots they left to it.
    pub fn acknowledgement_to_ask(&self, own: &ModelSettings) -> String {
        let Some(shared) = self.shared_models() else { return own.acknowledgement_name() };
        // A server's vault that cannot be read just now has nothing to add,
        // and Settings still opens.
        let Ok(server) = shared.model_settings() else { return own.acknowledgement_name() };
        let mut named = own_endpoints(own);
        named.extend(server_in_use(own, &server));
        joined(named)
    }

    /// The acknowledgement `tier`'s work will be asked under, without opening
    /// a key: what a feature checks before it spends anything, ahead of
    /// [`Vault::model_access`].
    pub fn mail_acknowledgement(&self, tier: ModelTier) -> Result<String> {
        let own = self.model_settings()?;
        let Some(shared) = self.shared_models() else { return Ok(own.acknowledgement_name()) };
        if !serves_tier(&own, tier) {
            return Ok(own_in_use(&own));
        }
        let server = shared.model_settings()?;
        let mut named = server_in_use(&own, &server);
        named.extend(server.resolve(tier).map(|(_, c)| server_acknowledgement(c.endpoint())));
        Ok(joined(named))
    }

    /// What a request to a server's model at `endpoint` is made under: the
    /// server's endpoints this person's models run on, so that moving any of
    /// them asks again.
    fn server_access_acknowledgement(
        &self,
        shared: &dyn SharedModels,
        endpoint: Option<&str>,
    ) -> Result<String> {
        let own = self.model_settings()?;
        let mut named = server_in_use(&own, &shared.model_settings()?);
        named.extend(endpoint.map(server_acknowledgement));
        Ok(joined(named))
    }

    /// The speech model as chosen, and whether a key is stored for where it
    /// points -- what meeting notes need to say whether they could run,
    /// without the key itself ever leaving this function. `None` when no
    /// speech model is chosen.
    ///
    /// This device's own choice when it has one ([`Vault::set_device_speech`]),
    /// since that is what would run.
    pub fn speech_and_keyed(&self) -> Result<(Option<SpeechConfig>, bool)> {
        let device = self.device_speech().speech;
        self.read(|u| {
            let models = Models::read(u.store.as_ref())?;
            let speech = device.or_else(|| models.settings.speech.clone());
            let keyed = speech
                .as_ref()
                .and_then(SpeechConfig::endpoint)
                .is_some_and(|e| models.key_for(e).is_some());
            Ok((speech, keyed))
        })
    }

    /// What this device hears and speaks with instead of the vault's choice
    /// -- none by default. Kept in memory only: the app that opened the vault
    /// here keeps it in its own settings and hands it over, so that a choice
    /// made for one device never changes another's. Asked for at every
    /// [`Vault::speech_access`] and [`Vault::voice_access`], so a change
    /// reaches whatever is built next.
    pub fn set_device_speech(&self, choice: crate::speech::DeviceSpeech) {
        *self.device_speech.write().unwrap_or_else(|e| e.into_inner()) = choice;
    }

    /// This device's own choice, as last handed over.
    pub fn device_speech(&self) -> crate::speech::DeviceSpeech {
        self.device_speech.read().unwrap_or_else(|e| e.into_inner()).clone()
    }
}

/// A language-model card's configuration checked and turned into a
/// [`ModelAccess`], with the key for where it points. `name` is how an error
/// names the card ("medium", "voice mode").
fn llm_access(
    models: &Models,
    config: &LLMConfig,
    name: String,
    tier: ModelTier,
) -> Result<ModelAccess> {
    config.validate().map_err(|e| match e {
        Error::Invalid(why) => Error::Invalid(format!(
            "The {name} model isn’t working: {why}. Check it in Settings → Models."
        )),
        other => other,
    })?;
    let key = models.key_for(config.endpoint()).map(str::to_string);
    if key.is_none() && config.needs_key() {
        return Err(Error::Invalid(format!(
            "Add an API key for {} in Settings → Models.",
            config.endpoint()
        )));
    }
    Ok(ModelAccess {
        tier,
        config: config.clone(),
        key,
        acknowledgement: models.settings.acknowledgement_name(),
        meter: None,
    })
}

/// [`Vault::voice_mode_access`] from this person's own settings: the Voice
/// mode card when set, otherwise Medium -- capped at the voice default so a
/// high typed-chat effort does not become silence on a call.
fn own_voice_mode_access(models: &Models) -> Result<ModelAccess> {
    match &models.settings.voice_mode {
        Some(config) => llm_access(models, config, "voice mode".into(), ModelTier::Medium),
        None => {
            let mut config = models.settings.medium.clone();
            let cap = crate::llm::DEFAULT_VOICE_EFFORT;
            if config.model.reasoning_effort.is_some_and(|effort| effort > cap) {
                config.model.reasoning_effort = Some(cap);
            }
            llm_access(models, &config, "everyday".into(), ModelTier::Medium)
        }
    }
}

/// Whether the server answers for `tier`: the person has not set it. Large
/// unset follows Medium, so it is the server's only when Medium is too --
/// somebody who chose their own Medium has told Large where to run.
fn serves_tier(own: &ModelSettings, tier: ModelTier) -> bool {
    match tier {
        ModelTier::Large => own.large_unset() && own.medium_unset(),
        ModelTier::Medium => own.medium_unset(),
        ModelTier::Small => own.small_unset(),
    }
}

/// Whether the server really has something to answer for `slot` -- an unset
/// optional slot the server has not set either is nobody's, and is not drawn
/// as the server's. Large and Medium always resolve.
fn served_by(server: &ModelSettings, slot: ModelSlot, own: &ModelSettings) -> bool {
    match slot {
        ModelSlot::Large => serves_tier(own, ModelTier::Large),
        ModelSlot::Medium => true,
        ModelSlot::Small => !server.small_unset(),
        ModelSlot::VoiceMode => own.voice_mode_unset() && own.medium_unset(),
        ModelSlot::Decision => !server.decision_unset(),
        ModelSlot::Speech => !server.speech_unset(),
        ModelSlot::Voice => !server.voice_unset(),
        ModelSlot::Image => !server.image_unset(),
    }
}

/// The endpoints this person's own cards point at, leaving out the slots
/// nobody set.
fn own_endpoints(own: &ModelSettings) -> Vec<String> {
    ModelSlot::ALL
        .into_iter()
        .filter(|slot| !own.is_unset(*slot))
        .filter_map(|slot| own.endpoint_of(slot).map(str::to_string))
        .collect()
}

/// [`own_endpoints`] as an acknowledgement names them.
fn own_in_use(own: &ModelSettings) -> String {
    joined(own_endpoints(own))
}

/// The server's endpoints for the slots this person left to it, marked as the
/// server's.
fn server_in_use(own: &ModelSettings, server: &ModelSettings) -> Vec<String> {
    ModelSlot::ALL
        .into_iter()
        .filter(|slot| own.is_unset(*slot) && served_by(server, *slot, own))
        .filter_map(|slot| server.endpoint_of(slot).map(server_acknowledgement))
        .collect()
}

/// Endpoints as an acknowledgement spells them: each once, in order, joined as
/// [`ModelSettings::acknowledgement_name`] joins them.
fn joined(mut named: Vec<String>) -> String {
    named.sort_unstable();
    named.dedup();
    named.join(", ")
}

/// The models and their keys, as one read sees them.
struct Models {
    settings: ModelSettings,
    keys: ModelKeys,
}

impl Models {
    /// Read the models as they stand: the defaults where none were saved.
    fn read(store: &dyn JournalStore) -> Result<Models> {
        let keys = read_keys(store)?;
        let settings = store.model_settings()?.unwrap_or_default();
        Ok(Models { settings, keys })
    }

    fn key_for(&self, endpoint: &str) -> Option<&str> {
        self.keys.get(endpoint).map(String::as_str)
    }
}

/// The sealed key map, or an empty one -- including on a backend with no
/// secret store, which has nowhere a key could be.
fn read_keys(store: &dyn JournalStore) -> Result<ModelKeys> {
    let Some(secrets) = store.secrets() else { return Ok(BTreeMap::new()) };
    match secrets.get_secret(MODEL_KEYS_OWNER_KIND, MODEL_KEYS_OWNER_ID)? {
        Some(bytes) => serde_json::from_slice(&bytes)
            .map_err(|e| Error::Invalid(format!("couldn’t read your API keys. {e}"))),
        None => Ok(BTreeMap::new()),
    }
}

/// Seal the key map, or delete the row when it is empty, so a vault with no
/// keys holds no row that says it once had some.
fn write_keys(store: &dyn JournalStore, keys: &ModelKeys) -> Result<()> {
    let secrets = store.secrets().ok_or(Error::Unsupported("storing an API key"))?;
    if keys.is_empty() {
        return secrets.delete_secret(MODEL_KEYS_OWNER_KIND, MODEL_KEYS_OWNER_ID);
    }
    let bytes = serde_json::to_vec(keys)
        .map_err(|e| Error::Invalid(format!("couldn’t encrypt your API keys. {e}")))?;
    secrets.put_secret(MODEL_KEYS_OWNER_KIND, MODEL_KEYS_OWNER_ID, &bytes)
}

/// Where the eloquence model of its own is, if one is chosen under Meetings:
/// the one model that is not in the models' settings.
fn eloquence_endpoint(store: &dyn JournalStore) -> Result<Option<String>> {
    let Some(meetings) = store.meetings() else { return Ok(None) };
    Ok(meetings.meeting_settings()?.eloquence.model.map(|m| m.endpoint().to_string()))
}

/// Forget every key at an endpoint no model points at.
pub(super) fn forget_unused_keys(store: &dyn JournalStore) -> Result<()> {
    let settings = Models::read(store)?.settings;
    let endpoints = settings.all_endpoints();
    let eloquence = eloquence_endpoint(store)?;
    let mut keys = read_keys(store)?;
    let had = keys.len();
    keys.retain(|endpoint, _| {
        endpoints.contains(&endpoint.as_str()) || eloquence.as_deref() == Some(endpoint)
    });
    if keys.len() == had { Ok(()) } else { write_keys(store, &keys) }
}

/// Where a key set on `slot`'s card is filed: the endpoint it points at.
/// A decision or speech model on this computer points at none, and says so
/// rather than reading as switched off.
fn key_endpoint(settings: &ModelSettings, slot: ModelSlot) -> Result<&str> {
    if slot == ModelSlot::Decision && settings.decision.as_ref().is_some_and(|d| d.is_local()) {
        return Err(Error::Invalid("the sorting model on this computer needs no key".into()));
    }
    if slot == ModelSlot::Speech
        && settings.speech.as_ref().is_some_and(|s| s.transcriber.local_model().is_some())
    {
        return Err(Error::Invalid("a speech model on this computer needs no key".into()));
    }
    if slot == ModelSlot::Voice
        && settings.voice.as_ref().is_some_and(|v| v.synthesiser.local_voice().is_some())
    {
        return Err(Error::Invalid("a voice on this computer needs no key".into()));
    }
    if slot == ModelSlot::Image
        && settings.image.as_ref().is_some_and(|image| image.generator.local_model().is_some())
    {
        return Err(Error::Invalid("an image model on this computer needs no key".into()));
    }
    settings.endpoint_of(slot).ok_or_else(|| switched_off(slot))
}

/// A card that is not one of the tiers and carries no mail: the speech
/// model, the voice and the picture model. What [`card_access`] needs of each.
trait Card: Clone {
    /// How errors name it: "the voice cannot be used".
    const WHAT: &'static str;
    fn validate(&self) -> Result<()>;
    fn endpoint(&self) -> Option<&str>;
    fn needs_key(&self) -> bool;
}

impl Card for SpeechConfig {
    const WHAT: &'static str = "the speech model";
    fn validate(&self) -> Result<()> {
        SpeechConfig::validate(self)
    }
    fn endpoint(&self) -> Option<&str> {
        SpeechConfig::endpoint(self)
    }
    fn needs_key(&self) -> bool {
        SpeechConfig::needs_key(self)
    }
}

impl Card for VoiceConfig {
    const WHAT: &'static str = "the voice";
    fn validate(&self) -> Result<()> {
        VoiceConfig::validate(self)
    }
    fn endpoint(&self) -> Option<&str> {
        VoiceConfig::endpoint(self)
    }
    fn needs_key(&self) -> bool {
        VoiceConfig::needs_key(self)
    }
}

impl Card for ImageConfig {
    const WHAT: &'static str = "the image model";
    fn validate(&self) -> Result<()> {
        ImageConfig::validate(self)
    }
    fn endpoint(&self) -> Option<&str> {
        ImageConfig::endpoint(self)
    }
    fn needs_key(&self) -> bool {
        ImageConfig::needs_key(self)
    }
}

/// `card` as saved, and the key filed for where it points: switched off is
/// an error, a card that does not validate is one, and so is one that needs
/// a key and has none -- so a missing key is never first noticed as nothing
/// happening.
fn card_access<C: Card>(
    models: &Models,
    card: Option<&C>,
    slot: ModelSlot,
) -> Result<(C, Option<String>)> {
    let config = card.ok_or_else(|| switched_off(slot))?;
    config.validate().map_err(|e| match e {
        Error::Invalid(why) => {
            Error::Invalid(format!("Check {} in Settings → Models: {why}.", C::WHAT))
        }
        other => other,
    })?;
    let endpoint = config.endpoint();
    let key = endpoint.and_then(|e| models.key_for(e)).map(str::to_string);
    if key.is_none() && config.needs_key() {
        return Err(Error::Invalid(format!(
            "Add an API key for {} in Settings → Models.",
            endpoint.unwrap_or_default()
        )));
    }
    Ok((config.clone(), key))
}

/// Deferred to the server's models when there are none: cannot happen, as a
/// door defers only when it holds them, but a door never panics.
fn no_server_models() -> Error {
    Error::Invalid("the server’s models aren’t available".into())
}

fn switched_off(slot: ModelSlot) -> Error {
    Error::Invalid(format!(
        "Set up the {} model first, in Settings → Models.",
        slot.label().to_lowercase()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crypto::KdfParams;
    use crate::imagegen::ImageAccess;
    use crate::llm::{LLMConfig, SharedModels, acknowledgement_covers};
    use crate::speech::{SpeechAccess, VoiceAccess};
    use crate::vault::VaultConfig;
    use std::sync::Arc;

    /// A server that has a small model, with a key, and nothing else.
    struct Server;

    impl SharedModels for Server {
        fn model_access(&self, tier: ModelTier) -> Result<ModelAccess> {
            if tier == ModelTier::Small {
                Ok(ModelAccess {
                    tier,
                    config: LLMConfig::small(),
                    key: Some("the-servers-key".into()),
                    acknowledgement: "api.example.com".into(),
                    meter: None,
                })
            } else {
                Err(Error::Invalid("the server's other tiers".into()))
            }
        }
        fn decision_access(&self) -> Result<DecisionAccess> {
            Err(Error::Invalid("the server's decision model".into()))
        }
        fn speech_access(&self) -> Result<SpeechAccess> {
            Err(Error::Invalid("the server's speech model".into()))
        }
        fn voice_access(&self) -> Result<VoiceAccess> {
            Err(Error::Invalid("the server's voice".into()))
        }
        fn image_access(&self) -> Result<ImageAccess> {
            Err(Error::Invalid("the server's picture model".into()))
        }
        fn model_settings(&self) -> Result<ModelSettings> {
            Ok(ModelSettings { small: Some(LLMConfig::small()), ..ModelSettings::default() })
        }
    }

    fn vault(dir: &std::path::Path) -> Vault {
        let config = VaultConfig {
            name: "Test".into(),
            backend: "memory".into(),
            settings: Default::default(),
            password: Some("pw".into()),
            kdf: KdfParams::insecure_fast(),
            auto_lock_seconds: 0,
            forget_key_seconds: 0,
        };
        Vault::create(dir, config, crate::testing::registry()).unwrap()
    }

    fn message(e: Result<impl std::fmt::Debug>) -> String {
        e.unwrap_err().to_string()
    }

    #[test]
    fn without_a_server_every_door_answers_from_the_vault_alone() {
        let dir = tempfile::tempdir().unwrap();
        let v = vault(dir.path());
        assert!(message(v.model_access(ModelTier::Small)).contains("Set up the fast model"));
        assert!(message(v.decision_access()).contains("Set up the sorting model"));
        assert!(message(v.speech_access()).contains("Set up the speech model"));
        let sources = v.model_sources().unwrap();
        assert!(!sources.shared && sources.slots.is_empty() && sources.settings.is_none());
    }

    #[test]
    fn with_a_server_an_unset_slot_is_answered_by_it_and_the_consent_is_the_servers() {
        let dir = tempfile::tempdir().unwrap();
        let v = vault(dir.path());
        v.set_shared_models(Some(Arc::new(Server)));

        let small = v.model_access(ModelTier::Small).unwrap();
        assert_eq!(small.key.as_deref(), Some("the-servers-key"));
        assert_eq!(small.acknowledgement, "server:https://api.openai.com/v1");
        // Medium is at its default, so it is the server's to answer for too.
        assert!(message(v.model_access(ModelTier::Medium)).contains("the server's other tiers"));
        assert!(message(v.decision_access()).contains("the server's decision model"));
        assert!(message(v.speech_access()).contains("the server's speech model"));
        assert!(message(v.voice_access()).contains("the server's voice"));
        assert!(message(v.image_access()).contains("the server's picture model"));

        let sources = v.model_sources().unwrap();
        assert!(sources.shared);
        assert!(sources.slots.contains(&ModelSlot::Small));
        assert!(sources.slots.contains(&ModelSlot::Medium));
        // The server has no decision model, so it is not drawn as its.
        assert!(!sources.slots.contains(&ModelSlot::Decision));
        assert_eq!(sources.acknowledgement.as_deref(), Some("server:https://api.openai.com/v1"));
        // The person's own settings are still only theirs.
        assert!(v.model_settings().unwrap().small.is_none());
    }

    /// A server whose one model is wherever the test last put it.
    struct Movable(std::sync::RwLock<String>);

    impl Movable {
        fn medium(&self) -> LLMConfig {
            let mut config = LLMConfig::medium();
            config.connection.base_url = Some(self.0.read().unwrap().clone());
            config
        }
    }

    impl SharedModels for Movable {
        fn model_access(&self, tier: ModelTier) -> Result<ModelAccess> {
            Ok(ModelAccess {
                tier,
                config: self.medium(),
                key: Some("the-servers-key".into()),
                acknowledgement: String::new(),
                meter: None,
            })
        }
        fn decision_access(&self) -> Result<DecisionAccess> {
            Err(Error::Invalid("no decision model".into()))
        }
        fn speech_access(&self) -> Result<SpeechAccess> {
            Err(Error::Invalid("no speech model".into()))
        }
        fn voice_access(&self) -> Result<VoiceAccess> {
            Err(Error::Invalid("no voice".into()))
        }
        fn image_access(&self) -> Result<ImageAccess> {
            Err(Error::Invalid("no picture model".into()))
        }
        fn model_settings(&self) -> Result<ModelSettings> {
            Ok(ModelSettings { medium: self.medium(), ..ModelSettings::default() })
        }
    }

    #[test]
    fn what_a_member_agrees_to_takes_in_the_servers_models_until_one_moves() {
        let dir = tempfile::tempdir().unwrap();
        let v = vault(dir.path());
        let server = Arc::new(Movable(std::sync::RwLock::new("https://ai.example.com/v1".into())));
        v.set_shared_models(Some(server.clone()));
        let mut own = ModelSettings::default();
        let mut small = LLMConfig::small();
        small.connection.base_url = Some("http://127.0.0.1:11434/v1".into());
        own.small = Some(small);
        v.save_model_settings(&own).unwrap();

        let asked = v.acknowledgement_to_ask(&v.model_settings().unwrap());
        assert_eq!(asked, "http://127.0.0.1:11434/v1, server:https://ai.example.com/v1");
        let theirs = v.model_access(ModelTier::Small).unwrap().acknowledgement;
        let servers = v.model_access(ModelTier::Medium).unwrap().acknowledgement;
        assert!(acknowledgement_covers(&asked, &theirs));
        assert!(acknowledgement_covers(&asked, &servers));
        assert_eq!(v.mail_acknowledgement(ModelTier::Small).unwrap(), theirs);
        assert_eq!(v.mail_acknowledgement(ModelTier::Medium).unwrap(), servers);

        *server.0.write().unwrap() = "https://elsewhere.example.com/v1".into();
        let moved = v.model_access(ModelTier::Medium).unwrap().acknowledgement;
        assert!(!acknowledgement_covers(&asked, &moved));
        let kept = v.model_access(ModelTier::Small).unwrap().acknowledgement;
        assert!(acknowledgement_covers(&asked, &kept));
    }

    #[test]
    fn a_slot_the_person_set_is_not_the_servers() {
        let default = ModelSettings::default();
        let mut own = default.clone();
        own.small = Some(LLMConfig::small());
        assert!(serves_tier(&default, ModelTier::Small));
        assert!(!serves_tier(&own, ModelTier::Small));
        // Large follows Medium: their own Medium keeps Large on it.
        assert!(serves_tier(&default, ModelTier::Large));
        own.medium.model.model = "mine".into();
        assert!(!serves_tier(&own, ModelTier::Medium));
        assert!(!serves_tier(&own, ModelTier::Large));
        own.large = Some(LLMConfig::large());
        assert!(!serves_tier(&own, ModelTier::Large));
    }
}
