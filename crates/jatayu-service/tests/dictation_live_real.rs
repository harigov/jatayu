//! Dictated words come while they are being said, with a real recogniser on
//! this computer: a recording is fed to a dictation at the speed it was spoken,
//! and what the session says is printed with when it was said.
//!
//! Needs the speech kit, a recogniser, and a recording of somebody talking,
//! 16 kHz 16-bit mono with no header, in `JATAYU_TEST_RECORDING`. The
//! recogniser is Qwen unless `JATAYU_TEST_MODEL` names another. Run with
//! `--ignored --nocapture`.

#![cfg(feature = "speech")]

use jatayu_core::llm::ModelSettings;
use jatayu_core::meeting::{LocalModel, SAMPLE_RATE};
use jatayu_core::speech::{SpeechConfig, TranscriberConfig};
use jatayu_service::local::files as models;
use jatayu_service::speech::dictate::{DictationEvent, DictationInput};
use std::time::{Duration, Instant};

#[allow(dead_code)]
mod support;

/// How much of the recording is said.
const SECONDS: usize = 25;

#[tokio::test(flavor = "multi_thread")]
#[ignore = "runs a real recogniser; needs JATAYU_TEST_SPEECH=1 and a recording"]
async fn words_come_while_they_are_being_said() {
    if std::env::var("JATAYU_TEST_SPEECH").as_deref() != Ok("1") {
        return;
    }
    let path = std::env::var("JATAYU_TEST_RECORDING").expect("JATAYU_TEST_RECORDING");
    let name = std::env::var("JATAYU_TEST_MODEL").unwrap_or_else(|_| "qwen3Asr06b".into());
    let model: LocalModel = serde_json::from_value(serde_json::json!(name)).expect("a model");
    assert!(models::installed(model), "{name} is not installed");
    let raw = std::fs::read(path).unwrap();
    let samples: Vec<i16> = raw
        .chunks(2)
        .filter_map(|pair| pair.try_into().ok())
        .map(i16::from_le_bytes)
        .take(SECONDS * SAMPLE_RATE as usize)
        .collect();

    let (svc, _dir) = support::vault::service(None);
    let settings = ModelSettings {
        speech: Some(SpeechConfig::new(TranscriberConfig::Local { model })),
        ..Default::default()
    };
    svc.get().unwrap().save_model_settings(&settings).unwrap();
    let mut link = svc.dictation_open().await.expect("dictation opens");
    let input = link.input.clone();
    let began = Instant::now();
    tokio::spawn(async move {
        let every = Duration::from_millis(30);
        let mut tick = tokio::time::interval(every);
        for block in samples.chunks(SAMPLE_RATE as usize * 30 / 1000) {
            tick.tick().await;
            let _ = input.send(DictationInput::Audio(block.to_vec()));
        }
        let _ = input.send(DictationInput::Stop);
    });

    let (mut guesses, mut settled) = (0, 0);
    let said = loop {
        match link.events.recv().await.expect("the session ended without saying so") {
            DictationEvent::Heard { text, pending } => {
                if pending.is_empty() {
                    settled += 1
                } else {
                    guesses += 1
                }
                let (fixed, at) = (&text[..text.len() - pending.len()], began.elapsed());
                println!("{:6.2} s  {}|{pending}", at.as_secs_f32(), tail(fixed));
            }
            DictationEvent::Ended { text, .. } => break text,
            _ => {}
        }
    };
    println!("{guesses} guesses, {settled} settled\n{said}");
    assert!(guesses > settled, "words came only at the end of each sentence");
}

fn tail(text: &str) -> String {
    let skip = text.chars().count().saturating_sub(30);
    text.chars().skip(skip).collect()
}
