//! Dictating on a phone: its microphone, with only a conversation to share it
//! with. A phone records no meetings and has no setting for whose voice it
//! hears.

use jatayu_service::error::CommandResult;
use jatayu_service::speech::owner::Strictness;

use super::claim;
use crate::audio::AudioError;
use crate::audio::engine::{AudioEngine, EngineOptions, EngineSink};
use crate::remote::Session;
use crate::state::AppState;

/// All a phone checks is that no conversation holds the microphone and that
/// it is not dictating already.
pub(super) fn reserve(state: &AppState, window: &str) -> CommandResult<()> {
    claim(state.dictation(), state.voice(), window)
}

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
