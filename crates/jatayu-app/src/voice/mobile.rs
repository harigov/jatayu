//! Talking to the assistant on a phone: its microphone and speaker, which
//! only reading aloud and dictating share.

use std::sync::Mutex;

use jatayu_service::error::{CommandError, CommandResult, codes};
use jatayu_service::speech::owner::Strictness;
use tauri::AppHandle;

use super::{VoiceHandle, claim};
use crate::audio::AudioError;
use crate::audio::engine::{AudioEngine, EngineOptions, EngineSink};
use crate::dictation::DictationHandle;
use crate::remote::Session;
use crate::state::AppState;

/// Take the right to start a conversation, or say why it cannot be had: a
/// dictation holds the microphone. A phone has no recording to hold it too.
pub(super) fn claim_microphone(state: &AppState) -> CommandResult<()> {
    reserve(state.voice(), state.dictation())
}

/// The speaker is this conversation's now, and its microphone would otherwise
/// hear whatever was being read.
pub(super) fn stop_listening(state: &AppState) {
    crate::listen::stop_listening(state);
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

/// Nothing waits for it on a phone.
pub(super) fn screen_shared(_app: &AppHandle) {}

/// Claim the one voice slot, or say why it cannot be had. Dictation's slot
/// stays locked while the voice slot is taken, in the order dictation's own
/// claim takes them, so the two cannot both get the microphone.
fn reserve(
    voice: &Mutex<Option<VoiceHandle>>,
    dictation: &Mutex<Option<DictationHandle>>,
) -> CommandResult<()> {
    let dictating = dictation.lock().unwrap();
    if dictating.is_some() {
        return Err(CommandError::new(
            codes::BUSY,
            "You are dictating, and it has the microphone. Finish dictating to talk to the assistant.",
        ));
    }
    claim(voice)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dictating_keeps_voice_out() {
        let voice = Mutex::new(None);
        let dictation =
            Mutex::new(Some(DictationHandle::Starting(crate::dictation::Held::default())));
        let refused = reserve(&voice, &dictation).expect_err("one microphone, one user");
        assert_eq!(refused.code, codes::BUSY);
        assert!(refused.message.contains("dictating"));
        assert!(voice.lock().unwrap().is_none(), "nothing was reserved");
    }

    #[test]
    fn nothing_else_keeps_voice_out() {
        let voice = Mutex::new(None);
        reserve(&voice, &Mutex::new(None)).expect("a phone has no recording to refuse it");
        assert!(voice.lock().unwrap().is_some());
    }
}
