//! Talking to the assistant on a desktop: the microphone is shared with
//! recording and dictation, the speakers with reading aloud, and the settings
//! that clean what it hears are this computer's own.

use jatayu_service::speech::owner::Strictness;
use tauri::AppHandle;

use crate::audio::AudioError;
use crate::audio::engine::{AudioEngine, EngineOptions, EngineSink};
use crate::remote::Session;
use crate::state::AppState;

/// The speakers are this conversation's now, and its microphone would
/// otherwise hear whatever was being read.
pub(super) fn stop_listening(state: &AppState) {
    crate::listen::stop_listening(state);
}

pub(super) fn voice_check() -> Option<Strictness> {
    crate::microphone::voice_check()
}

/// With the models the microphone's settings ask for. See `microphone`.
pub(super) async fn start_engine(
    options: EngineOptions,
    session: &Session,
    sink: EngineSink,
) -> Result<AudioEngine, AudioError> {
    let cleanup = crate::microphone::cleanup(session).await;
    AudioEngine::start(options, cleanup, sink).await
}

/// Whether the screen is locked, behind which no conversation begins: whoever
/// is talking need not be the owner. See `crate::screenlock`.
pub(super) async fn screen_locked() -> bool {
    crate::screenlock::locked().await
}

/// A conversation the wake word began holds its first turn until this has
/// come, so that turn is about what the window shows -- see
/// `crate::talk::screen_shared`.
pub(super) fn screen_shared(app: &AppHandle) {
    crate::talk::screen_shared(app);
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use jatayu_service::error::{CommandResult, codes};

    use crate::audio::floor::Floor;
    use crate::capture::CaptureSlot;
    use crate::dictation::DictationHandle;
    use crate::voice::VoiceHandle;

    /// The conversation's claim, from the slots themselves.
    fn reserve(
        voice: &Mutex<Option<VoiceHandle>>,
        capture: &Mutex<Option<CaptureSlot>>,
        dictation: &Mutex<Option<DictationHandle>>,
    ) -> CommandResult<()> {
        crate::voice::reserve(&Floor {
            capture: Some(capture),
            voice: Some(voice),
            dictation: Some(dictation),
            listen: None,
        })
    }

    fn slot() -> Mutex<Option<VoiceHandle>> {
        Mutex::new(None)
    }

    fn no_capture() -> Mutex<Option<CaptureSlot>> {
        Mutex::new(None)
    }

    fn no_dictation() -> Mutex<Option<DictationHandle>> {
        Mutex::new(None)
    }

    #[test]
    fn a_meeting_being_recorded_keeps_voice_out() {
        let voice = slot();
        let capture = Mutex::new(Some(CaptureSlot::Starting));
        let refused =
            reserve(&voice, &capture, &no_dictation()).expect_err("one microphone, one user");
        assert_eq!(refused.code, codes::BUSY);
        assert!(refused.message.contains("meeting"));
        assert!(voice.lock().unwrap().is_none(), "nothing was reserved");
    }

    #[test]
    fn dictating_keeps_voice_out() {
        let voice = slot();
        let dictation =
            Mutex::new(Some(DictationHandle::Starting(crate::dictation::Held::default())));
        let refused =
            reserve(&voice, &no_capture(), &dictation).expect_err("one microphone, one user");
        assert_eq!(refused.code, codes::BUSY);
        assert!(refused.message.contains("dictating"));
        assert!(voice.lock().unwrap().is_none(), "nothing was reserved");
    }
}
