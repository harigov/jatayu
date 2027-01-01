//! Where this computer's models run, and whether its other programs may use them.
//! Settings → Models → Where models run; the design is `docs/plans/model-server.md`.
//!
//! One or the other. Either the models run in Jatayu, and it can answer other
//! programs on this computer with the ones it has in memory already
//! (`jatayu_model_server`, in this process); or they run on a model server somewhere
//! else, and Jatayu is one of the programs that ask it ([`place`]).
//!
//! It belongs to this computer, whichever vault is open and while none is: the
//! choice is a file in the config directory, with the key to the model server
//! chosen, readable by nobody else. What another program is answered with is the
//! model Jatayu itself uses, which the vault says; that is written down here too, for
//! while it is locked.

use std::sync::{Arc, Mutex};

use jatayu_core::Vault;
use jatayu_model_server::{Config as Listening, Defaults, Server};
use jatayu_models::place;
use jatayu_models::remote::{self, Address};
use jatayu_service::error::{CommandError, CommandResult, codes};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

use crate::state::AppState;

const FILE: &str = "model-server.json";

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Config {
    /// The model server to use. None, and the models run in Jatayu.
    server: Option<Chosen>,
    /// Whether other programs may use the ones in Jatayu.
    shared: bool,
    /// The last model of each kind that Jatayu ran.
    #[serde(deserialize_with = "or_none")]
    last_used: Defaults,
}

/// A model that only a newer Jatayu knows is no reason to forget the rest.
fn or_none<'de, D: serde::Deserializer<'de>>(from: D) -> Result<Defaults, D::Error> {
    let read = serde_json::Value::deserialize(from)?;
    Ok(serde_json::from_value(read).unwrap_or_default())
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Chosen {
    url: String,
    key: String,
}

static CONFIG: Mutex<Option<Config>> = Mutex::new(None);

/// The setting, read once and then kept.
fn config() -> Config {
    change(|_| ()).unwrap_or_default()
}

/// Change the setting, writing it down if it is then another.
fn change(f: impl FnOnce(&mut Config)) -> CommandResult<Config> {
    let mut kept = CONFIG.lock().unwrap_or_else(|e| e.into_inner());
    let before = kept.get_or_insert_with(|| crate::machine_config::load(FILE)).clone();
    let mut after = before.clone();
    f(&mut after);
    if after != before {
        crate::machine_config::save(FILE, &after).map_err(|e| CommandError::new(codes::IO, e))?;
        *kept = Some(after.clone());
    }
    Ok(after)
}

/// What answers other programs, while they may ask.
#[derive(Default)]
struct Sharing {
    server: Option<Server>,
    /// Why it is not answering when it should be.
    problem: Option<String>,
}

/// Locked while it changes, so that two presses of a switch are one after another.
static SHARING: tokio::sync::Mutex<Sharing> =
    tokio::sync::Mutex::const_new(Sharing { server: None, problem: None });

/// Put the setting into effect, as the app starts: before anything loads a model.
pub fn install(app: &AppHandle) {
    if let Some(Chosen { url, key }) = config().server {
        let used = tauri::async_runtime::block_on(async {
            place::use_server(Some(Address::new(&url, &key)?)).await
        });
        if let Err(e) = used {
            tracing::warn!(error = %e.message, "the model server could not be used");
        }
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move { settle(&app, &mut *SHARING.lock().await).await });
}

/// Start or stop answering other programs, as the setting says.
async fn settle(app: &AppHandle, sharing: &mut Sharing) {
    let config = config();
    sharing.problem = None;
    if !config.shared || config.server.is_some() {
        if let Some(server) = sharing.server.take() {
            server.stop().await;
        }
        return;
    }
    if sharing.server.is_some() {
        return;
    }
    let app = app.clone();
    let started = async {
        Server::start(Listening {
            listen: ([127, 0, 0, 1], jatayu_model_server::PORT).into(),
            key: jatayu_model_server::kept_key(&jatayu_vault::config_dir())?,
            defaults: Arc::new(move || in_use(&app)),
            looked_after_here: true,
        })
        .await
    };
    match started.await {
        Ok(server) => sharing.server = Some(server),
        Err(e) => {
            tracing::warn!(error = %e.message, "other programs cannot use the models here");
            sharing.problem = Some(e.message);
        }
    }
}

/// The models Jatayu runs here: what the vault says while it is open, and otherwise
/// what it said last.
fn in_use(app: &AppHandle) -> Defaults {
    let vault = app.state::<AppState>().local_service().and_then(|s| s.require_unlocked().ok());
    let now = vault.map(|vault| chosen(&vault)).unwrap_or_default();
    match change(|config| config.last_used = with(now, config.last_used)) {
        Ok(config) => config.last_used,
        // Not written down; still what is in use.
        Err(_) => with(now, config().last_used),
    }
}

/// What the vault says each kind of work is done with, where that is a model here.
fn chosen(vault: &Vault) -> Defaults {
    let voice = vault.voice_access().ok().map(|v| v.config.synthesiser);
    let (voice, speaker) = match voice {
        Some(jatayu_core::speech::SynthesiserConfig::Local { voice, speaker }) => {
            (Some(voice), Some(speaker))
        }
        _ => (None, None),
    };
    Defaults {
        recogniser: vault.speech_access().ok().and_then(|s| s.config.transcriber.local_model()),
        voice,
        speaker,
        decider: vault.decision_access().ok().and_then(|d| d.config.local_model()),
        painter: vault.image_access().ok().and_then(|i| i.config.generator.local_model()),
    }
}

/// `now`, and `before` for a kind that is done by nothing here now.
fn with(now: Defaults, before: Defaults) -> Defaults {
    let (voice, speaker) = match now.voice {
        Some(_) => (now.voice, now.speaker),
        None => (before.voice, before.speaker),
    };
    Defaults {
        recogniser: now.recogniser.or(before.recogniser),
        voice,
        speaker,
        decider: now.decider.or(before.decider),
        painter: now.painter.or(before.painter),
    }
}

// ---- commands ----------------------------------------------------------------

/// What Settings draws. Mirrors `ModelPlace` in `ui/src/lib/types`.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelPlace {
    /// The address of the model server in use; none, and the models run in Jatayu.
    server: Option<String>,
    /// Whether other programs on this computer may use the ones in Jatayu.
    shared: bool,
    /// What another program is told: where to ask, and with which key. While it is
    /// answering.
    ask_at: Option<String>,
    key: Option<String>,
    /// Why the model server, or what answers other programs, is not answering.
    problem: Option<String>,
}

async fn view(sharing: &Sharing) -> ModelPlace {
    let config = config();
    let problem = match place::server() {
        Some(server) => server.refresh().await.err().map(|e| e.message),
        None => sharing.problem.clone(),
    };
    let answering = sharing.server.as_ref();
    ModelPlace {
        server: config.server.map(|s| s.url),
        shared: config.shared,
        ask_at: answering.map(|s| format!("http://{}/v1", s.address)),
        key: answering
            .and_then(|_| jatayu_model_server::kept_key(&jatayu_vault::config_dir()).ok()),
        problem,
    }
}

#[tauri::command]
pub async fn model_place() -> CommandResult<ModelPlace> {
    Ok(view(&*SHARING.lock().await).await)
}

/// Let other programs on this computer use its models, or stop.
#[tauri::command]
pub async fn share_models(app: AppHandle, on: bool) -> CommandResult<ModelPlace> {
    let mut sharing = SHARING.lock().await;
    change(|config| config.shared = on)?;
    settle(&app, &mut sharing).await;
    Ok(view(&sharing).await)
}

/// A new key for other programs. The one before stops working at once.
#[tauri::command]
pub async fn new_models_key() -> CommandResult<ModelPlace> {
    let sharing = SHARING.lock().await;
    let key = jatayu_model_server::new_key(&jatayu_vault::config_dir())?;
    if let Some(server) = &sharing.server {
        server.set_key(key);
    }
    Ok(view(&sharing).await)
}

/// Run the models on the server at `url` from now on, if it answers and takes `key`.
/// With no `url`, in Jatayu again.
#[tauri::command]
pub async fn use_model_server(
    app: AppHandle,
    url: Option<String>,
    key: Option<String>,
) -> CommandResult<ModelPlace> {
    let mut sharing = SHARING.lock().await;
    let address = url.map(|url| Address::new(&url, &key.unwrap_or_default())).transpose()?;
    if let Some(address) = &address {
        // Stopped first, so that what answers is not this same Jatayu.
        if let Some(server) = sharing.server.take() {
            server.stop().await;
        }
        let answered = async { remote::Server::new(address.clone())?.refresh().await };
        if let Err(e) = answered.await {
            settle(&app, &mut sharing).await;
            return Err(e);
        }
    }
    let chosen = address.clone().map(|Address { url, key }| Chosen { url, key });
    change(|config| config.server = chosen)?;
    place::use_server(address).await?;
    settle(&app, &mut sharing).await;
    Ok(view(&sharing).await)
}

#[cfg(test)]
mod tests {
    use super::*;
    use jatayu_core::meeting::LocalModel;
    use jatayu_core::speech::LocalVoice;

    #[test]
    fn a_kind_that_nothing_here_does_now_is_as_it_last_was() {
        let before = Defaults {
            recogniser: Some(LocalModel::TinyAsr),
            voice: Some(LocalVoice::Kokoro),
            speaker: Some(3),
            ..Defaults::default()
        };
        // Locked, or everything in the cloud.
        assert_eq!(with(Defaults::default(), before), before);
        // Another voice does not keep the speaker of the one before.
        let now = Defaults { voice: Some(LocalVoice::Phonon), ..Defaults::default() };
        let both = with(now, before);
        assert_eq!((both.voice, both.speaker), (Some(LocalVoice::Phonon), None));
        assert_eq!(both.recogniser, Some(LocalModel::TinyAsr));
    }

    #[test]
    fn a_setting_written_by_another_version_is_still_read() {
        let later = r#"{ "shared": true, "later": 1, "lastUsed": { "voice": "later" } }"#;
        let read: Config = serde_json::from_str(later).unwrap();
        assert_eq!(read, Config { shared: true, ..Config::default() });
        let text = serde_json::to_string(&Config {
            last_used: Defaults { voice: Some(LocalVoice::Kokoro), ..Defaults::default() },
            ..read
        });
        assert!(text.unwrap().contains(r#""voice":"kokoro""#));
    }
}
