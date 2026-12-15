//! Dictating on a desktop: the microphone is shared with recording and voice
//! mode, and the settings that clean what it hears are this computer's own.

use std::sync::Mutex;

use jatayu_service::error::{CommandError, CommandResult, codes};
use jatayu_service::speech::owner::Strictness;

use super::{DictationHandle, abandon, claim};
use crate::audio::AudioError;
use crate::audio::engine::{AudioEngine, EngineOptions, EngineSink};
use crate::capture::CaptureSlot;
use crate::remote::Session;
use crate::state::AppState;
use crate::voice::VoiceHandle;

/// Take the one dictation slot, or say why it cannot be had: a meeting being
/// recorded or a conversation has the microphone.
pub(super) fn reserve(state: &AppState, window: &str) -> CommandResult<()> {
    reserve_from(state.dictation(), state.capture(), state.voice(), window)
}

/// [`reserve`], from the slots themselves.
///
/// Lock order is capture, voice, dictation, as in `voice::reserve`.
fn reserve_from(
    dictation: &Mutex<Option<DictationHandle>>,
    capture: &Mutex<Option<CaptureSlot>>,
    voice: &Mutex<Option<VoiceHandle>>,
    window: &str,
) -> CommandResult<()> {
    let mut recording = capture.lock().unwrap();
    // A recording that ended on its own may not have cleared its slot yet.
    crate::meeting::reclaim_if_ended(&mut recording);
    if recording.is_some() {
        return Err(CommandError::new(
            codes::BUSY,
            "A meeting is being recorded, and it has the microphone. Stop recording to dictate.",
        ));
    }
    claim(dictation, voice, window)
}

/// How strictly this computer's setting wants "only my voice" checked, or
/// `None` for not at all.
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

/// Claim the one dictation slot for voice typing ([`crate::voicetyping`]),
/// which dictates into other applications rather than into a window here but
/// has the same one microphone: while it holds the slot, voice mode, meeting
/// recording, listening and a dictation here are refused as they are for any
/// dictation, and it is refused while any of them is running. Held as a start
/// under `window`, the pill's label, until [`give_back`] -- no session of this
/// module's is ever made from it.
pub(crate) fn claim_for(state: &AppState, window: &str) -> CommandResult<()> {
    reserve_from(state.dictation(), state.capture(), state.voice(), window)
}

/// Give back what [`claim_for`] took.
pub(crate) fn give_back(state: &AppState) {
    abandon(state.dictation());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn slot() -> Mutex<Option<DictationHandle>> {
        Mutex::new(None)
    }

    fn no_voice() -> Mutex<Option<VoiceHandle>> {
        Mutex::new(None)
    }

    #[test]
    fn a_meeting_being_recorded_keeps_dictation_out() {
        let dictation = slot();
        let capture = Mutex::new(Some(CaptureSlot::Starting));
        let refused = reserve_from(&dictation, &capture, &no_voice(), "main")
            .expect_err("one microphone, one user");
        assert_eq!(refused.code, codes::BUSY);
        assert!(refused.message.contains("meeting"));
        assert!(dictation.lock().unwrap().is_none(), "nothing was reserved");
    }
}
