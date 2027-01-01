//! What is taken out of this computer's microphone before anything listens
//! to the person: other people's voices, and noise the ordinary filter
//! leaves behind. Settings → Keyboard & voice.
//!
//! Three switches, each this computer's, beside the wake word's and the talk
//! key's in the config directory -- a room and a microphone belong to a
//! machine, not to a vault:
//!
//! - **Only my voice.** Every utterance is compared with the person's
//!   voiceprint before it is transcribed, and one that is plainly somebody
//!   else's -- the television, a colleague across the room -- is never
//!   heard. The service does it, in [`jatayu_service::speech::owner`]: it
//!   is told the switch here, at start-up and whenever it is changed, and
//!   every stream listening reads it for each utterance.
//! - **Remove other voices.** VoxLock, run over the microphone itself, keeps
//!   the person's voice and takes out everybody else's, even talking over
//!   them. It needs a sample of the person's voice, which recording a
//!   voiceprint keeps, and its model downloaded.
//! - **Stronger noise filter.** DPDFNet in place of the ordinary noise
//!   suppression, for noise that comes and goes: a fan, dishes, a keyboard.
//!
//! The last two run in the audio engine ([`crate::audio::engine`]), on a
//! thread of their own, and only where the microphone listens for the
//! person: voice mode and the talk key, the wake word, voice typing and
//! dictation. A meeting is recorded as it was, everybody in the room
//! included. See `docs/plans/mic-filtering.md`.

use std::sync::Mutex;
use std::sync::mpsc::Receiver;

use jatayu_service::domains::speech::{LocalModelInfo, info};
use jatayu_service::error::{CommandError, CommandResult, codes};
use jatayu_service::local::files;
use jatayu_service::speech::owner::Strictness;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

use crate::audio::engine::Cleanup;
use crate::remote::Session;
use crate::state::AppState;

/// The microphone's settings on this machine. All off until chosen.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Config {
    /// Hear only utterances in the person's own voice.
    pub only_my_voice: bool,
    /// How alike to their voice an utterance must be.
    pub strictness: Strictness,
    /// Take other voices out of the microphone (VoxLock).
    pub isolate_voice: bool,
    /// DPDFNet in place of the ordinary noise suppression.
    pub strong_noise_filter: bool,
}

const FILE: &str = "microphone.json";

/// The setting as last read or saved: read once, then kept, since every
/// microphone that opens asks for it.
static CONFIG: Mutex<Option<Config>> = Mutex::new(None);

pub fn load_config() -> Config {
    let mut kept = CONFIG.lock().unwrap_or_else(|e| e.into_inner());
    kept.get_or_insert_with(|| crate::machine_config::load(FILE)).clone()
}

fn save_config(config: &Config) -> Result<(), String> {
    crate::machine_config::save(FILE, config)?;
    *CONFIG.lock().unwrap_or_else(|e| e.into_inner()) = Some(config.clone());
    Ok(())
}

/// Tell the service what was chosen here, at start-up: it checks the voice
/// of what it hears, and has no file of this computer's to read.
pub fn install(app: &AppHandle) {
    tell_service(app, &load_config());
}

/// How strictly this computer's microphone setting wants "only my voice"
/// checked, or `None` for not at all. What a session on another computer is
/// told when it opens, since that computer has no file of this one's to read.
pub fn voice_check() -> Option<Strictness> {
    let config = load_config();
    config.only_my_voice.then_some(config.strictness)
}

/// Only the service in this process learns it here. A server holding the vault
/// is told with each stream that opens (see [`voice_check`]), because one
/// computer's choice must not become another person's.
fn tell_service(app: &AppHandle, config: &Config) {
    let check = config.only_my_voice.then_some(config.strictness);
    if let Some(service) = app.state::<AppState>().local_service() {
        service.set_voice_check(check);
    }
}

/// What the audio engine runs over a microphone that listens for the person,
/// or `None` for the ordinary filter alone: what is switched on here, as far
/// as its model is downloaded. Asked each time a microphone opens, so a
/// change here is heard by the next one.
///
/// It waits for nothing. Taking out other voices needs the sample of the
/// person's voice, which is wherever their vault is, and a microphone that
/// waited for that to come from another computer would miss what was said
/// meanwhile: it follows, and the engine keeps what it hears until it has it.
pub fn cleanup(session: &Session) -> Option<Cleanup> {
    let (isolate, strong_noise) = filters();
    (isolate || strong_noise)
        .then(|| Cleanup { strong_noise, voice: isolate.then(|| voice_sample(session.clone())) })
}

/// The sample of the person's voice, on its way from `session`'s vault.
/// Nothing comes when none was ever recorded.
fn voice_sample(session: Session) -> Receiver<Vec<i16>> {
    let (found, voice) = std::sync::mpsc::channel();
    tauri::async_runtime::spawn(async move {
        match session.owner_voice().await {
            Ok(owner) => {
                if let Some(sample) = owner.and_then(|o| o.sample) {
                    // A microphone that has closed since has no use for it.
                    let _ = found.send(sample);
                }
            }
            Err(e) => tracing::info!(error = %e, "microphone: no voice sample to isolate"),
        }
    });
    voice
}

/// Which filters a microphone opened now would run, as far as this machine's
/// setting and downloads go: `(voice isolation, noise filter)`. Something
/// that keeps a microphone open looks at it now and then, to open it again
/// once a model has arrived.
pub fn filters() -> (bool, bool) {
    let config = load_config();
    (
        config.isolate_voice && files::voice_isolation_installed(),
        config.strong_noise_filter && files::noise_filter_installed(),
    )
}

// ---- commands ----------------------------------------------------------------

/// What Settings draws for the microphone.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MicrophoneSettings {
    pub only_my_voice: bool,
    pub strictness: Strictness,
    pub isolate_voice: bool,
    pub strong_noise_filter: bool,
    /// A voiceprint of the person has been recorded, to compare with.
    pub voice_recorded: bool,
    /// And a sample of their voice kept with it, which taking out other
    /// voices needs: a voiceprint recorded before that was kept has none.
    pub voice_sample: bool,
    /// Why the filters were last turned off part-way, if they were: this
    /// computer could not keep up with them.
    pub problem: Option<String>,
    /// The two filters' models on this computer: this is where they run,
    /// whichever computer holds the vault.
    pub models: Vec<LocalModelInfo>,
}

const FILTERS: [&str; 2] = [files::VOICE_ISOLATION_ID, files::NOISE_FILTER_ID];

/// The filter `id` names; the models of speech are not this command's.
fn filter_id(id: &str) -> CommandResult<&'static str> {
    FILTERS.into_iter().find(|filter| *filter == id).ok_or_else(|| {
        CommandError::new(codes::INVALID, format!("{id} is not a microphone filter"))
    })
}

async fn settings(app: &AppHandle) -> MicrophoneSettings {
    let config = load_config();
    let session = app.state::<AppState>().session().as_session();
    let owner = session.owner_voice().await.ok().flatten();
    MicrophoneSettings {
        only_my_voice: config.only_my_voice,
        strictness: config.strictness,
        isolate_voice: config.isolate_voice,
        strong_noise_filter: config.strong_noise_filter,
        voice_recorded: owner.is_some(),
        voice_sample: owner.is_some_and(|o| o.sample.is_some()),
        problem: crate::audio::engine::cleanup_trouble(),
        models: FILTERS.into_iter().filter_map(files::spec).map(info).collect(),
    }
}

#[tauri::command]
pub async fn microphone_settings(app: AppHandle) -> CommandResult<MicrophoneSettings> {
    Ok(settings(&app).await)
}

/// Change any of the three switches, or how strict the voice check is;
/// `None` leaves one as it is. The voice check applies to the next utterance
/// heard; the filters to the next microphone that opens, and the wake word's
/// opens again at once when they changed.
#[tauri::command]
pub async fn set_microphone_settings(
    app: AppHandle,
    only_my_voice: Option<bool>,
    strictness: Option<Strictness>,
    isolate_voice: Option<bool>,
    strong_noise_filter: Option<bool>,
) -> CommandResult<MicrophoneSettings> {
    let was = load_config();
    let mut config = was.clone();
    config.only_my_voice = only_my_voice.unwrap_or(config.only_my_voice);
    config.strictness = strictness.unwrap_or(config.strictness);
    config.isolate_voice = isolate_voice.unwrap_or(config.isolate_voice);
    config.strong_noise_filter = strong_noise_filter.unwrap_or(config.strong_noise_filter);
    save_config(&config).map_err(|e| CommandError::new("microphone", e))?;
    tell_service(&app, &config);
    if (config.isolate_voice, config.strong_noise_filter)
        != (was.isolate_voice, was.strong_noise_filter)
    {
        crate::audio::engine::clear_cleanup_trouble();
        crate::wake::relisten(&app);
    }
    Ok(settings(&app).await)
}

/// What to do with a filter's model.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ModelAction {
    Download,
    Cancel,
    Delete,
}

/// Download a filter's model to this computer, stop downloading it, or remove
/// it.
#[tauri::command]
pub async fn microphone_model(
    app: AppHandle,
    id: String,
    action: ModelAction,
) -> CommandResult<MicrophoneSettings> {
    let id = filter_id(&id)?;
    let done = match action {
        ModelAction::Download => files::start_download(id),
        ModelAction::Cancel => {
            files::cancel_download(id);
            Ok(())
        }
        ModelAction::Delete => files::delete(id),
    };
    done.map_err(|e| CommandError::new(codes::INVALID, e))?;
    if action == ModelAction::Delete {
        crate::audio::engine::clear_cleanup_trouble();
        crate::wake::relisten(&app);
    }
    Ok(settings(&app).await)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_filters_models_are_handled_here() {
        assert_eq!(filter_id("noiseFilter").unwrap(), files::NOISE_FILTER_ID);
        assert_eq!(filter_id("voiceIsolation").unwrap(), files::VOICE_ISOLATION_ID);
        for id in ["", "parakeet", "../noiseFilter"] {
            assert_eq!(filter_id(id).unwrap_err().code, codes::INVALID, "{id}");
        }
    }

    #[test]
    fn everything_is_off_until_chosen() {
        let config: Config = serde_json::from_str("{}").unwrap();
        assert_eq!(config, Config::default());
        assert!(!config.only_my_voice && !config.isolate_voice && !config.strong_noise_filter);
        assert_eq!(config.strictness, Strictness::Balanced);
    }

    #[test]
    fn the_file_reads_back_what_was_saved() {
        let config = Config {
            only_my_voice: true,
            strictness: Strictness::Strict,
            isolate_voice: true,
            strong_noise_filter: false,
        };
        let text = serde_json::to_string(&config).unwrap();
        assert!(text.contains("\"onlyMyVoice\":true"), "{text}");
        assert!(text.contains("\"strictness\":\"strict\""), "{text}");
        assert_eq!(serde_json::from_str::<Config>(&text).unwrap(), config);
    }
}
