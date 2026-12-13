//! Talking to the assistant on a desktop: the microphone is shared with
//! recording and dictation, the speakers with reading aloud, and the settings
//! that clean what it hears are this computer's own.

use std::sync::Mutex;

use jatayu_service::error::{CommandError, CommandResult, codes};
use jatayu_service::speech::owner::Strictness;
use tauri::AppHandle;

use super::{VoiceHandle, claim};
use crate::audio::AudioError;
use crate::audio::engine::{AudioEngine, EngineOptions, EngineSink};
use crate::capture::CaptureSlot;
use crate::dictation::DictationHandle;
use crate::remote::Session;
use crate::state::AppState;

/// Take the right to start a conversation, or say why it cannot be had: a
/// recording or dictation holds the microphone.
pub(super) fn claim_microphone(state: &AppState) -> CommandResult<()> {
    reserve(state.voice(), state.capture(), state.dictation())
}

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

/// A conversation the wake word began holds its first turn until this has
/// come, so that turn is about what the window shows -- see
/// `crate::talk::screen_shared`.
pub(super) fn screen_shared(app: &AppHandle) {
    crate::talk::screen_shared(app);
}

/// Claim the one voice slot, or say why it cannot be had.
fn reserve(
    voice: &Mutex<Option<VoiceHandle>>,
    capture: &Mutex<Option<CaptureSlot>>,
    dictation: &Mutex<Option<DictationHandle>>,
) -> CommandResult<()> {
    let mut recording = capture.lock().unwrap();
    // A recording that ended on its own may not have cleared its slot yet.
    crate::meeting::reclaim_if_ended(&mut recording);
    if recording.is_some() {
        return Err(CommandError::new(
            codes::BUSY,
            "A meeting is being recorded, and it has the microphone. Stop recording to talk to the assistant.",
        ));
    }
    if dictation.lock().unwrap().is_some() {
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
