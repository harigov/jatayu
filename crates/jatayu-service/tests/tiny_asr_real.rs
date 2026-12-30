//! TinyASR against its real packs, on speech made by the real local voice:
//! what it hears in a language it is told, what it hears when it has to work
//! the language out, and how long each takes.
//!
//! `#[ignore]`, and gated a second time by `JATAYU_TEST_SPEECH=1`, as
//! `speech_real` is. Needs the `speech` feature. The voice (`phonon`) and the
//! two packs it listens with are small, and are downloaded into `models_dir()`
//! if they are missing; point `XDG_DATA_HOME` at a scratch directory to keep
//! them out of the app's own.

#![cfg(feature = "speech")]

use jatayu_core::llm::ModelSettings;
use jatayu_core::meeting::{LocalModel, SAMPLE_RATE};
use jatayu_core::speech::{LocalVoice, SynthesiserConfig, VoiceConfig};
use jatayu_service::local::files as models;
use jatayu_service::speech::local as speech;
use jatayu_service::speech::synth::{Speech, build_synthesiser};
use std::time::{Duration, Instant};

#[allow(dead_code)]
mod support;

const SAID: &[&str] = &[
    "Please send the quarterly report to Maria before Friday.",
    "The meeting with the Bangalore team moved to half past three.",
    "Remind me to buy coriander, tomatoes and a dozen eggs on the way home.",
];

fn enabled() -> bool {
    std::env::var("JATAYU_TEST_SPEECH").as_deref() == Ok("1")
}

async fn install(id: &str) {
    // Nothing to do, and no error, when it is all there already.
    models::start_download(id).unwrap_or_else(|e| panic!("{id}: {e}"));
    let began = Instant::now();
    while models::progress(id).is_some() {
        assert!(began.elapsed() < Duration::from_secs(600), "{id} took too long");
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    if let Some(error) = models::last_error(id) {
        panic!("{id} did not download: {error}");
    }
}

/// To 16 kHz, averaging what each output sample covers.
fn to_16k(speech: &Speech) -> Vec<i16> {
    let ratio = speech.sample_rate as f64 / f64::from(SAMPLE_RATE);
    let count = (speech.samples.len() as f64 / ratio) as usize;
    (0..count)
        .map(|i| {
            let from = (i as f64 * ratio) as usize;
            let to = (((i + 1) as f64 * ratio) as usize).clamp(from + 1, speech.samples.len());
            let part = &speech.samples[from.min(speech.samples.len() - 1)..to];
            (part.iter().map(|s| i64::from(*s)).sum::<i64>() / part.len() as i64) as i16
        })
        .collect()
}

/// Lower case, letters and digits only, one space between words.
fn plain(text: &str) -> String {
    text.to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// How many of `expected`'s words `heard` has, as a share.
fn words_heard(expected: &str, heard: &str) -> f32 {
    let heard: Vec<String> = plain(heard).split(' ').map(str::to_string).collect();
    let expected = plain(expected);
    let words: Vec<&str> = expected.split(' ').collect();
    words.iter().filter(|w| heard.iter().any(|h| h == *w)).count() as f32 / words.len() as f32
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "real models; set JATAYU_TEST_SPEECH=1"]
async fn tinyasr_hears_what_the_voice_says() {
    if !enabled() {
        eprintln!("JATAYU_TEST_SPEECH is not 1; skipping");
        return;
    }
    // Two packs, so that there is something to tell apart.
    for language in ["en", "te"] {
        install(models::pack_for(language).unwrap().id()).await;
        assert!(models::installed_for(LocalModel::TinyAsr, Some(language)));
    }
    install(LocalVoice::Phonon.id()).await;

    let (svc, _dir) = support::vault::service(None);
    let vault = svc.get().unwrap();
    let settings = ModelSettings {
        voice: Some(VoiceConfig::new(SynthesiserConfig::Local {
            voice: LocalVoice::Phonon,
            speaker: 5,
        })),
        ..Default::default()
    };
    vault.save_model_settings(&settings).unwrap();
    let voice = build_synthesiser(vault.voice_access().unwrap()).await.unwrap();

    let started = Instant::now();
    let recogniser = speech::recogniser_async(LocalModel::TinyAsr).await.unwrap();
    eprintln!("loaded in {:.1?}", started.elapsed());

    for line in SAID {
        let clip = to_16k(&voice.synthesise(line).await.unwrap());
        let seconds = clip.len() as f64 / f64::from(SAMPLE_RATE);
        // Told it is English, then left to tell English from Telugu.
        for language in [Some("en"), None] {
            let r = recogniser.clone();
            let samples = clip.clone();
            let started = Instant::now();
            let heard = tokio::task::spawn_blocking(move || r.transcribe(&samples, language))
                .await
                .unwrap()
                .unwrap()
                .text;
            let took = started.elapsed();
            let share = words_heard(line, &heard);
            eprintln!(
                "  {seconds:.1}s clip, language {language:?}, in {took:.2?} \
                 ({:.1}x real time), {:.0}% of words: {heard:?}",
                seconds / took.as_secs_f64(),
                share * 100.0
            );
            // A model a fraction of Qwen's size misses more.
            assert!(share >= 0.7, "heard {heard:?} for {line:?}");
        }
    }

    let r = recogniser.clone();
    let unknown = tokio::task::spawn_blocking(move || {
        r.transcribe(&vec![0; SAMPLE_RATE as usize], Some("sw"))
    })
    .await
    .unwrap();
    let Err(error) = unknown else { panic!("there is no Swahili pack") };
    assert!(error.message.contains("“sw”"), "{}", error.message);
}
