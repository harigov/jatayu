//! Whether somebody has finished what they were saying, from how it sounds:
//! Smart Turn v3.2 (Daily's, BSD-2-Clause; github.com/pipecat-ai/smart-turn),
//! written out here by hand.
//!
//! A pause alone cannot tell "Book a table for two." from "Book a table
//! for... two", and so the detector waited 1.2 s after every turn to be sure.
//! Smart Turn hears the turn's last eight seconds and says how likely it is
//! to be over -- the falling pitch of a finished sentence, the held vowel of
//! "and um" -- so a turn that sounds finished is answered after a fifth of a
//! second, and one that does not is given longer. `speech::detect` decides
//! when to ask it and what to do with the answer; this module only answers.
//!
//! # The model
//!
//! Whisper-Tiny's encoder, attention pooling and a small classifier: eight
//! million weights, trained on 23 languages of real and synthetic speech.
//! The weights are read from Daily's own ONNX export of it (fp32, the
//! better of the two they publish), a catalogue model (`local::files`)
//! pinned by hash, so the names its tensors go by (`net::PROJECTIONS`) are
//! the ones in that one file. Nobody chooses it: it is not listed in
//! Settings, and it downloads by itself, 32 MB, the first time somebody
//! talks to the assistant without it -- that conversation ends its turns on
//! a pause, as before, and the next has it. The network
//! ([`net`]) and its spectrogram ([`mel`]) are plain Rust with
//! `matrixmultiply` for the products, as the wake word's are: no second
//! ONNX runtime beside sherpa-onnx's, and the same on every platform.

mod mel;
mod net;
mod onnx;

use crate::error::CommandResult;
use crate::speech::detect::Judge;
use mel::{FRAMES, MELS, Mel, MelWork};
use net::{Net, Work};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

/// Smart Turn's weights and its spectrogram's fixed parts: shared by every
/// [`SmartTurn`] in the process.
pub(crate) struct Model {
    mel: Mel,
    net: Net,
}

impl Model {
    /// The model in an export of Smart Turn v3's ONNX file.
    pub(crate) fn parse(bytes: &[u8]) -> CommandResult<Model> {
        let net = Net::from_tensors(onnx::initializers(bytes)?)?;
        Ok(Model { mel: Mel::new(), net })
    }

    /// The downloaded model, loaded the first time it is asked for and
    /// kept. `None` while it is not downloaded, and then its download is
    /// begun, so the next conversation has it: it is small, and nobody would
    /// know to ask for it. A file that would not load is not read again
    /// until it changes.
    fn installed() -> Option<Arc<Model>> {
        enum Loaded {
            Ready(Arc<Model>),
            /// When the file that would not load was last written.
            Failed(Option<SystemTime>),
        }
        static LOADED: Mutex<Option<Loaded>> = Mutex::new(None);
        let mut loaded = LOADED.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(Loaded::Ready(model)) = &*loaded {
            return Some(model.clone());
        }
        let Some(path) = crate::local::files::turn_detector_path() else {
            download();
            return None;
        };
        let written = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
        if matches!(&*loaded, Some(Loaded::Failed(at)) if *at == written) {
            return None;
        }
        let parsed = std::fs::read(&path)
            .map_err(|e| e.to_string())
            .and_then(|bytes| Model::parse(&bytes).map_err(|e| e.message));
        match parsed {
            Ok(model) => {
                let model = Arc::new(model);
                *loaded = Some(Loaded::Ready(model.clone()));
                Some(model)
            }
            Err(error) => {
                tracing::warn!(%error, path = %path.display(), "could not load the turn detector; ending turns on a pause alone");
                *loaded = Some(Loaded::Failed(written));
                None
            }
        }
    }
}

/// Begin downloading the model in the background, where there is a runtime
/// to download on: there is wherever a detector is built for a conversation.
fn download() {
    if tokio::runtime::Handle::try_current().is_err() {
        return;
    }
    let id = crate::local::files::TURN_DETECTOR_ID;
    if let Err(error) = crate::local::files::start_download(id) {
        tracing::warn!(%error, "could not start downloading the turn detector");
    }
}

/// A [`Judge`] for one detector: the shared model, and working space of its
/// own so that two conversations never wait on each other.
pub(crate) struct SmartTurn {
    model: Arc<Model>,
    features: Vec<f32>,
    mel: MelWork,
    work: Work,
}

impl SmartTurn {
    pub(crate) fn new(model: Arc<Model>) -> Self {
        Self {
            model,
            features: vec![0.0; MELS * FRAMES],
            mel: MelWork::default(),
            work: Work::default(),
        }
    }

    /// The installed model's judge, or `None` while it is not downloaded
    /// (see [`Model::installed`]).
    pub(crate) fn installed() -> Option<Self> {
        Model::installed().map(Self::new)
    }
}

impl Judge for SmartTurn {
    fn finished(&mut self, audio: &[f32]) -> f32 {
        self.model.mel.features(audio, &mut self.features, &mut self.mel);
        self.model.net.probability(&self.features, &mut self.work)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::speech::pcm;

    /// The synthetic sound `scripts` in the reference checks made, from
    /// integers alone so that both sides make it exactly: noise from a
    /// linear congruential generator and two square waves at speech-like
    /// pitches, silent every third half second.
    fn synthetic(samples: usize, seed: u64) -> Vec<f32> {
        let mut s = seed;
        let made: Vec<i16> = (0..samples)
            .map(|i| {
                s = (s * 1_103_515_245 + 12_345) % (1 << 31);
                let noise = ((s >> 16) % 2001) as i32 - 1000;
                let tone = if (i / 40) % 2 == 0 { 3000 } else { -3000 };
                let tone2 = if (i / 73) % 2 == 0 { 1500 } else { -1500 };
                let loud = i32::from((i / 8000) % 3 != 2);
                (noise + loud * (tone + tone2)) as i16
            })
            .collect();
        pcm::to_f32(&made)
    }

    #[test]
    fn the_spectrogram_is_whispers() {
        // What `transformers`' WhisperFeatureExtractor made of the same three
        // seconds: in the zeros in front, and through the sound.
        let mel = Mel::new();
        let mut out = vec![0.0; MELS * FRAMES];
        mel.features(&synthetic(48_000, 7), &mut out, &mut MelWork::default());
        for (band, frame, want) in [
            (0, 0, 0.328_194_02),
            (0, 499, 0.858_988_3),
            (3, 520, 1.660_571),
            (10, 600, 1.181_852_8),
            (25, 650, 1.183_165_8),
            (40, 700, 1.009_289_7),
            (60, 750, 0.993_218_2),
            (79, 560, 0.914_509_7),
            (79, 799, 0.872_306_8),
        ] {
            let got = out[band * FRAMES + frame];
            assert!((got - want).abs() < 2e-4, "band {band} frame {frame}: {got}, not {want}");
        }
    }

    /// The real model, where `JATAYU_TEST_SMART_TURN` names its file: the
    /// download is 32 MB, and no test fetches it.
    fn real_model() -> Option<Arc<Model>> {
        let path = std::env::var_os("JATAYU_TEST_SMART_TURN")?;
        let bytes = std::fs::read(path).expect("the model named in JATAYU_TEST_SMART_TURN");
        Some(Arc::new(Model::parse(&bytes).expect("a turn model")))
    }

    #[test]
    fn the_real_model_says_what_onnx_runtime_does() {
        let Some(model) = real_model() else { return };
        let mut judge = SmartTurn::new(model);
        // ONNX Runtime 1.32's answers for the same sound and the same file.
        for (samples, seed, want) in [(48_000, 7, 0.042_265), (160_000, 11, 0.968_243)] {
            let got = judge.finished(&synthetic(samples, seed));
            assert!((got - want).abs() < 2e-3, "seed {seed}: {got}, not {want}");
        }
    }

    /// Compare against a directory of reference cases: `<name>.i16` and the
    /// features `transformers` made of it, `<name>.mel`. Prints each case's
    /// probability, for comparing by hand with ONNX Runtime's.
    #[test]
    #[ignore = "needs JATAYU_TEST_SMART_TURN and JATAYU_TEST_SMART_TURN_CASES"]
    fn reference_cases() {
        let model = real_model().expect("JATAYU_TEST_SMART_TURN");
        let dir = std::env::var_os("JATAYU_TEST_SMART_TURN_CASES").expect("a directory of cases");
        let mut judge = SmartTurn::new(model.clone());
        let mut names: Vec<_> = std::fs::read_dir(dir)
            .unwrap()
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.extension().is_some_and(|x| x == "i16"))
            .collect();
        names.sort();
        for path in names {
            let bytes = std::fs::read(&path).unwrap();
            let audio: Vec<i16> =
                bytes.as_chunks::<2>().0.iter().map(|b| i16::from_le_bytes(*b)).collect();
            let audio = pcm::to_f32(&audio);
            let want: Vec<f32> = std::fs::read(path.with_extension("mel"))
                .unwrap()
                .as_chunks::<4>()
                .0
                .iter()
                .map(|b| f32::from_le_bytes(*b))
                .collect();
            let mut got = vec![0.0; MELS * FRAMES];
            model.mel.features(&audio, &mut got, &mut MelWork::default());
            let off = got.iter().zip(&want).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
            let started = std::time::Instant::now();
            let p = judge.finished(&audio);
            let took = started.elapsed();
            println!("{} {p:.6} mel off by {off:.2e} in {took:?}", path.display());
            assert!(off < 1e-3, "{}: the spectrogram is off by {off}", path.display());
        }
    }
}
