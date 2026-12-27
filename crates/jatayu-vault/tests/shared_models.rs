//! What a person on a shared server agrees to when some of the models they use
//! are the server's.

use std::sync::{Arc, RwLock};

use jatayu_core::crypto::KdfParams;
use jatayu_core::imagegen::ImageAccess;
use jatayu_core::llm::{
    DecisionAccess, LLMConfig, ModelAccess, ModelSettings, ModelTier, SharedModels,
    acknowledgement_covers,
};
use jatayu_core::speech::{SpeechAccess, VoiceAccess};
use jatayu_core::{Error, Result, VaultConfig};

/// A server whose one model is wherever the test last put it.
struct Movable(RwLock<String>);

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
    let config = VaultConfig {
        password: Some("pw".into()),
        kdf: KdfParams::insecure_fast(),
        ..Default::default()
    };
    let v = jatayu_vault::create(dir.path(), config).unwrap();
    let server = Arc::new(Movable(RwLock::new("https://ai.example.com/v1".into())));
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
