//! Which microphone a recording heard.

use super::*;

// ---- which microphone -----------------------------------------------------

/// One run of the microphone's sound from one device: a stream as it was
/// opened, or as the platform moved it to another device.
pub(super) struct MicStretch {
    /// The device's name, once the look-up has answered.
    pub(super) name: Receiver<Option<String>>,
    /// How much sound came while it was the one open.
    pub(super) heard: Duration,
    /// Asked only in case the device had moved, not because a stream was
    /// opened or moved: an answer that does not come says nothing.
    pub(super) looked_again: bool,
}

/// The microphone a recording is being made with, over every stream it has
/// had.
#[derive(Default)]
pub(super) struct MicLog {
    pub(super) stretches: Vec<MicStretch>,
    /// The latest look-up: its thread, and when it was started.
    pub(super) looking: Option<(std::thread::JoinHandle<()>, Instant)>,
}

impl MicLog {
    /// A stream was opened, or moved to another device: ask what the
    /// microphone is now, on a thread of its own, since the answer can mean
    /// running a sound server's tool.
    pub(super) fn opened(&mut self, host: &cpal::Host) {
        // What the platform calls the device. On Linux that is a placeholder,
        // and the desk asks the sound server instead.
        let device = host
            .default_input_device()
            .and_then(|d| d.description().ok())
            .map(|d| d.name().to_string());
        self.look_up(device, false);
    }

    /// Ask again where the platform does not say the default device moved, so
    /// that a switch part way through still shows. Does nothing until
    /// [`looks_again`] says it is time.
    pub(super) fn look_again(&mut self, host: &str) {
        let due = self
            .looking
            .as_ref()
            .is_some_and(|(thread, at)| looks_again(host, at.elapsed(), !thread.is_finished()));
        if due {
            // No device name from the platform: where this happens it is a
            // placeholder, which the look-up does not use.
            self.look_up(None, true);
        }
    }

    fn look_up(&mut self, device: Option<String>, looked_again: bool) {
        let (tx, name) = std::sync::mpsc::sync_channel(1);
        let looked = std::thread::Builder::new().name("meeting-mic-name".into()).spawn(move || {
            let _ = tx.send(crate::desk::microphone_name(device));
        });
        match looked {
            Ok(thread) => self.looking = Some((thread, Instant::now())),
            Err(e) => tracing::debug!(
                error = %e,
                "meeting capture: could not look up the microphone's name"
            ),
        }
        self.stretches.push(MicStretch { name, heard: Duration::ZERO, looked_again });
    }

    pub(super) fn sound(&mut self, samples: usize, source_rate: u32) {
        if let Some(stretch) = self.stretches.last_mut()
            && source_rate > 0
        {
            stretch.heard += Duration::from_secs_f64(samples as f64 / f64::from(source_rate));
        }
    }

    /// What the recording was made with, waiting up to [`MIC_NAME_WAIT`] in
    /// all for names still being looked up.
    pub(super) fn heard(self) -> Option<MicHeard> {
        let deadline = Instant::now() + MIC_NAME_WAIT;
        let mut stretches: Vec<(Option<String>, Duration)> = Vec::new();
        for stretch in self.stretches {
            let left = deadline.saturating_duration_since(Instant::now());
            let name = stretch.name.recv_timeout(left).ok().flatten();
            match stretches.last_mut() {
                // Nothing said the device changed, so this sound is still
                // that of the one before.
                Some((_, heard)) if name.is_none() && stretch.looked_again => {
                    *heard += stretch.heard;
                }
                _ => stretches.push((name, stretch.heard)),
            }
        }
        mic_heard(&stretches)
    }
}

/// Whether to ask for the microphone's name again: on cpal's ALSA host, which
/// never reports that the default device moved, [`MIC_LOOK_AGAIN`] after the
/// last look and never while that one is still `looking`.
pub(super) fn looks_again(host: &str, since_last: Duration, looking: bool) -> bool {
    host == "ALSA" && !looking && since_last >= MIC_LOOK_AGAIN
}

/// [`MicHeard`] for the stretches of a recording, in order: each device's
/// name, where it is known, and how much sound came from it.
///
/// Stretches next to each other with one name are one, so reopening a device
/// is not a change. Those of [`MIC_COUNTS_AFTER`] or more decide: two names
/// among them is mixed, one is that name, and one beside a long stretch of an
/// unknown device is unknown, since it was not that one all along. A recording
/// with no such stretch goes by the one with the most sound.
pub(super) fn mic_heard(stretches: &[(Option<String>, Duration)]) -> Option<MicHeard> {
    let mut joined: Vec<(Option<&str>, Duration)> = Vec::new();
    for (name, heard) in stretches {
        match joined.last_mut() {
            Some((last, total)) if name.is_some() && *last == name.as_deref() => *total += *heard,
            _ => joined.push((name.as_deref(), *heard)),
        }
    }
    let long: Vec<Option<&str>> =
        joined.iter().filter(|(_, heard)| *heard >= MIC_COUNTS_AFTER).map(|(n, _)| *n).collect();
    if long.is_empty() {
        let most = joined.iter().max_by_key(|(_, heard)| *heard)?.0?;
        return Some(MicHeard::Named { name: most.to_string() });
    }
    let mut names: Vec<&str> = long.iter().copied().flatten().collect();
    names.sort_unstable();
    names.dedup();
    match names.as_slice() {
        [] => None,
        [name] if long.iter().all(Option::is_some) => {
            Some(MicHeard::Named { name: name.to_string() })
        }
        [_] => None,
        _ => Some(MicHeard::Mixed),
    }
}
