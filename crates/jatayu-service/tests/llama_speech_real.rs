//! The voices llama.cpp runs, against the real models: what each says, heard
//! back by the Cohere recognisers, which llama.cpp runs too.
//!
//! `#[ignore]`, and gated a second time by `JATAYU_TEST_SPEECH=1`, as
//! `speech_real` is. Needs the `speech` and `decisions` features, and downloads
//! nothing: it tries the models that are in `models_dir()` and says which were
//! not. `cohereNano` must be, and Telugu is only checked with the TinyASR pack
//! that has it. Point `XDG_DATA_HOME` at a scratch directory whose
//! `jatayu/models` holds them.
//!
//! It runs on the graphics card when there is room, as the app does;
//! `VK_ICD_FILENAMES=/dev/null` keeps it on the processor. `JATAYU_TEST_WAVS`
//! names a directory to keep what was said in: a laugh can only be judged by
//! listening.

#![cfg(all(feature = "speech", feature = "decisions"))]

use jatayu_core::meeting::{LocalModel, SAMPLE_RATE};
use jatayu_core::speech::{LocalVoice, SynthesiserConfig, VoiceAccess, VoiceConfig};
use jatayu_service::local::files as models;
use jatayu_service::speech::local as speech;
use jatayu_service::speech::synth::{Speech, build_synthesiser};
use std::time::Instant;

fn enabled() -> bool {
    std::env::var("JATAYU_TEST_SPEECH").as_deref() == Ok("1")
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

/// Lower case and without punctuation: what two spellings of one sentence
/// share.
fn words(text: &str) -> Vec<String> {
    let plain: String =
        text.to_lowercase().chars().map(|c| if ".,!?-।".contains(c) { ' ' } else { c }).collect();
    plain.split_whitespace().map(str::to_string).collect()
}

/// How many of `expected`'s words `heard` has, as a share.
fn share_heard(expected: &str, heard: &str) -> f32 {
    let (expected, heard) = (words(expected), words(heard));
    expected.iter().filter(|w| heard.contains(w)).count() as f32 / expected.len() as f32
}

async fn hear(model: LocalModel, samples: Vec<i16>, language: &'static str) -> String {
    let recogniser = speech::recogniser_async(model).await.unwrap();
    tokio::task::spawn_blocking(move || recogniser.transcribe(&samples, Some(language)))
        .await
        .unwrap()
        .unwrap()
        .text
}

fn keep(name: &str, speech: &Speech) {
    let Ok(dir) = std::env::var("JATAYU_TEST_WAVS") else { return };
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: speech.sample_rate,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let path = std::path::Path::new(&dir).join(format!("{name}.wav"));
    let mut wav = hound::WavWriter::create(path, spec).unwrap();
    speech.samples.iter().for_each(|s| wav.write_sample(*s).unwrap());
    wav.finalize().unwrap();
}

/// Say `text` by `voice`'s `speaker`, and how it went.
async fn say(voice: LocalVoice, speaker: u32, name: &str, text: &str) -> Speech {
    let config = VoiceConfig::new(SynthesiserConfig::Local { voice, speaker });
    let access = VoiceAccess { config, key: None, pronunciations: Vec::new(), meter: None };
    let built = build_synthesiser(access).await.unwrap();
    let started = Instant::now();
    let speech = built.synthesise(text).await.unwrap_or_else(|e| panic!("{name}: {}", e.message));
    let (took, long) =
        (started.elapsed().as_secs_f32(), speech.samples.len() as f32 / speech.sample_rate as f32);
    println!("{name}: {long:.1}s of speech in {took:.1}s, {:.1}x real time", long / took);
    keep(name, &speech);
    speech
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "runs real models; needs JATAYU_TEST_SPEECH=1"]
async fn what_the_voices_say_is_what_cohere_hears() {
    if !enabled() {
        return;
    }
    let hearing: Vec<LocalModel> = [LocalModel::CohereNano, LocalModel::CohereLarge]
        .into_iter()
        .filter(|model| models::installed(*model))
        .collect();
    assert!(hearing.contains(&LocalModel::CohereNano), "not in {:?}", models::models_dir());

    for voice in LocalVoice::ALL.into_iter().filter(|v| v.on_llama()) {
        if !models::voice_installed(voice) {
            println!("{} is not here; not tried", voice.name());
            continue;
        }
        let speakers = voice.speaker_names().len() as u32;
        for (name, speaker, said, wanted) in [
            // The first is also the load.
            (
                "plain",
                0,
                "Good morning. Your first meeting is with Maria at 10.",
                "good morning your first meeting is with maria at",
            ),
            (
                "acted",
                1.min(speakers - 1),
                "[happy] You finished everything on your list! [laugh] I did not expect that. \
                 [sigh] Now, about tomorrow.",
                "you finished everything on your list i did not expect that now about tomorrow",
            ),
            // As long a clip as a voice is ever handed.
            (
                "long",
                0,
                "The meeting with the design team moved to half past three, so there is time for \
                 lunch with Peter before it, and the train to the coast leaves at seven, which \
                 gives you an hour to pack, call your sister and water the plants.",
                "the meeting with the design team moved to half past three so there is time for \
                 lunch with peter before it and the train to the coast leaves at seven which \
                 gives you an hour to pack call your sister and water the plants",
            ),
        ] {
            let speech = say(voice, speaker, &format!("{}-{name}", voice.id()), said).await;
            for model in &hearing {
                let heard = hear(*model, to_16k(&speech), "en").await;
                println!("  {}: {heard}", model.as_str());
                let share = share_heard(wanted, &heard);
                assert!(share >= 0.8, "{} {name}: {share}: {heard}", voice.id());
            }
        }
    }

    for model in hearing {
        let nothing = hear(model, vec![0; 2 * SAMPLE_RATE as usize], "en").await;
        assert!(nothing.is_empty(), "{} heard {nothing:?} in silence", model.as_str());
    }
}

/// Languages a voice is chosen for, by the speakers it has of them, figures
/// and all.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "runs real models; needs JATAYU_TEST_SPEECH=1"]
async fn other_languages_are_heard_as_they_were_said() {
    if !enabled() {
        return;
    }
    const TELUGU: &str = "నమస్కారం! ఈ రోజు మీ మొదటి సమావేశం పది గంటలకు ఉంది.";
    const FRENCH: &str = "Bonjour. Votre train part à 10 heures et le billet coûte 25 euros.";
    for (voice, speaker, language, hearing, said, least) in [
        (LocalVoice::Zonos3Mini, 10, "te", LocalModel::TinyAsr, TELUGU, 0.5),
        (LocalVoice::Zonos3Mini, 11, "te", LocalModel::TinyAsr, TELUGU, 0.5),
        (LocalVoice::Maya2, 0, "te", LocalModel::TinyAsr, TELUGU, 0.5),
        (LocalVoice::Maya2, 6, "te", LocalModel::TinyAsr, TELUGU, 0.5),
        (LocalVoice::Zonos3Mini, 16, "fr", LocalModel::CohereNano, FRENCH, 0.8),
    ] {
        if !models::voice_installed(voice) || !models::installed_for(hearing, Some(language)) {
            println!("{} or {} is not here; not tried", voice.name(), hearing.as_str());
            continue;
        }
        let name = format!("{}-{language}-{speaker}", voice.id());
        let speech = say(voice, speaker, &name, said).await;
        let heard = hear(hearing, to_16k(&speech), language).await;
        println!("  {heard}");
        let share = share_heard(said, &heard);
        assert!(share >= least, "{name}: {share}: {heard}");
    }
}
