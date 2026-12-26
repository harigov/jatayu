//! Talking to the assistant on a phone: its microphone and speaker, which
//! only reading aloud and dictating share.

use jatayu_service::speech::owner::Strictness;
use tauri::AppHandle;

use crate::audio::AudioError;
use crate::audio::engine::{AudioEngine, EngineOptions, EngineSink};
use crate::remote::Session;
use crate::state::AppState;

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

/// A phone's lock keeps nobody from talking: a call is answered on the lock
/// screen, and a conversation goes on with the phone in a pocket. See
/// `docs/mobile.md`.
pub(super) async fn screen_locked() -> bool {
    false
}

/// Nothing waits for it on a phone.
pub(super) fn screen_shared(_app: &AppHandle) {}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use jatayu_service::error::{CommandResult, codes};

    use crate::audio::floor::Floor;
    use crate::dictation::DictationHandle;
    use crate::voice::VoiceHandle;

    /// The conversation's claim, from the slots themselves.
    fn reserve(
        voice: &Mutex<Option<VoiceHandle>>,
        dictation: &Mutex<Option<DictationHandle>>,
    ) -> CommandResult<()> {
        crate::voice::reserve(&Floor {
            voice: Some(voice),
            dictation: Some(dictation),
            ..Floor::default()
        })
    }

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
