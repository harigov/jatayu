//! Talking to the assistant on a phone: its microphone and speaker, with
//! nothing else to share them with.

use jatayu_service::error::CommandResult;
use jatayu_service::speech::owner::Strictness;
use tauri::AppHandle;

use super::claim;
use crate::audio::AudioError;
use crate::audio::engine::{AudioEngine, EngineOptions, EngineSink};
use crate::remote::Session;
use crate::state::AppState;

/// All a phone checks is that no other conversation holds the slot: it has no
/// recording or dictation to hold the microphone.
pub(super) fn claim_microphone(state: &AppState) -> CommandResult<()> {
    claim(state.voice())
}

/// A phone reads nothing aloud of its own.
pub(super) fn stop_listening(_state: &AppState) {}

/// A phone has no setting for the owner's voice: that is this computer's.
pub(super) fn voice_check() -> Option<Strictness> {
    None
}

/// A phone runs the ordinary filter alone: the models for the stronger ones
/// are the desktop's. See `microphone`.
pub(super) async fn start_engine(
    options: EngineOptions,
    _session: &Session,
    sink: EngineSink,
) -> Result<AudioEngine, AudioError> {
    AudioEngine::start(options, None, sink).await
}

/// Nothing waits for it on a phone.
pub(super) fn screen_shared(_app: &AppHandle) {}
