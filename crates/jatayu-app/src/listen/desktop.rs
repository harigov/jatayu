//! Listening on a desktop: a meeting being recorded would record what is read,
//! so it keeps listening out.

use std::sync::Mutex;

use jatayu_service::error::{CommandError, CommandResult, codes};

use super::{ListenHandle, claim, end};
use crate::capture::CaptureSlot;
use crate::dictation::DictationHandle;
use crate::state::AppState;
use crate::voice::VoiceHandle;

/// Take the one listening slot for a new session, ending whatever was in it,
/// or say why it cannot be had: a meeting being recorded, a conversation or a
/// dictation. Returns the new session's id.
pub(super) fn reserve(state: &AppState, window: &str) -> CommandResult<u64> {
    reserve_from(state.listen(), state.capture(), state.voice(), state.dictation(), window)
}

/// [`reserve`], from the slots themselves.
///
/// Lock order is capture, voice, dictation, then listening, as everywhere that
/// takes more than one.
fn reserve_from(
    listen: &Mutex<Option<ListenHandle>>,
    capture: &Mutex<Option<CaptureSlot>>,
    voice: &Mutex<Option<VoiceHandle>>,
    dictation: &Mutex<Option<DictationHandle>>,
    window: &str,
) -> CommandResult<u64> {
    let mut recording = capture.lock().unwrap();
    // A recording that ended on its own may not have cleared its slot yet.
    crate::meeting::reclaim_if_ended(&mut recording);
    if recording.is_some() {
        return Err(CommandError::new(
            codes::BUSY,
            "A meeting is being recorded, and it would record this too. Stop recording to listen to something.",
        ));
    }
    let (id, old) = claim(listen, voice, dictation, window)?;
    drop(recording);
    // Outside the locks: dropping the last reference to an engine.
    if let Some(old) = old {
        end(old);
    }
    Ok(id)
}

#[cfg(test)]
mod tests {
    use super::super::ListenInput;
    use super::super::tests::running;
    use super::*;

    fn no_voice() -> Mutex<Option<VoiceHandle>> {
        Mutex::new(None)
    }

    fn no_capture() -> Mutex<Option<CaptureSlot>> {
        Mutex::new(None)
    }

    fn no_dictation() -> Mutex<Option<DictationHandle>> {
        Mutex::new(None)
    }

    #[test]
    fn a_meeting_being_recorded_keeps_listening_out() {
        let listen = Mutex::new(None);
        let capture = Mutex::new(Some(CaptureSlot::Starting));
        let refused = reserve_from(&listen, &capture, &no_voice(), &no_dictation(), "main")
            .expect_err("the recording would hear it");
        assert_eq!(refused.code, codes::BUSY);
        assert!(refused.message.contains("meeting"));
        assert!(listen.lock().unwrap().is_none(), "nothing was reserved");
    }

    #[test]
    fn a_second_start_stops_the_first() {
        let listen = Mutex::new(None);
        let (handle, mut heard, _engine) = running(1, "main");
        *listen.lock().unwrap() = Some(handle);

        let id = reserve_from(&listen, &no_capture(), &no_voice(), &no_dictation(), "app-mail")
            .expect("starting another replaces it");
        assert!(matches!(heard.try_recv(), Ok(ListenInput::Stop)), "the old session was told");
        assert!(
            matches!(&*listen.lock().unwrap(), Some(ListenHandle::Starting { id: now, .. }) if *now == id),
            "the slot is the new start's"
        );
    }
}
