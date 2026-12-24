//! The Qwen3-ASR recognisers against the real models, on speech made by
//! the real local voice: what each hears, and how long it takes, beside
//! Parakeet's.
//!
//! `#[ignore]`, and gated a second time by `JATAYU_TEST_SPEECH=1`, as
//! `speech_real` is. Needs the `speech` and `decisions` features, and the
//! models in `models_dir()`: `qwen3Asr17b`, `qwen3Asr06b`, `parakeetV3` and
//! `phonon` (the voice is downloaded if it is missing; the recognisers are
//! not, being gigabytes). Point `XDG_DATA_HOME` at a scratch directory whose
//! `jatayu/models` holds them.
//!
//! Where it runs: on the graphics card when there is room, as the app does.
//! `VK_ICD_FILENAMES=/dev/null` hides every Vulkan driver, which keeps it on
//! the processor.
//!
//! [`many_clips_at_once_say_what_they_say_alone`] needs only `qwen3Asr06b` and
//! `speechKit`, and a recording of somebody talking, at
//! `JATAYU_TEST_RECORDING`: 16 kHz mono 16-bit samples with no header, as
//! `ffmpeg -i talk.mp3 -ac 1 -ar 16000 -f s16le talk.pcm` makes. It prints how
//! long the recording takes at each number of clips at once, which is what
//! `speech::qwen`'s numbers were chosen from.

#![cfg(all(feature = "speech", feature = "decisions"))]

use jatayu_core::llm::ModelSettings;
use jatayu_core::meeting::{LocalModel, SAMPLE_RATE};
use jatayu_core::speech::words::Expected;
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

async fn install_voice() {
    if !models::voice_installed(LocalVoice::Phonon) {
        models::start_download(LocalVoice::Phonon.id()).expect("the download starts");
    }
    let began = Instant::now();
    while !models::voice_installed(LocalVoice::Phonon) {
        if let Some(error) = models::last_error(LocalVoice::Phonon.id()) {
            panic!("the voice did not download: {error}");
        }
        assert!(began.elapsed() < Duration::from_secs(300), "the voice took too long");
        tokio::time::sleep(Duration::from_millis(200)).await;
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
async fn qwen_hears_what_the_voice_says() {
    if !enabled() {
        eprintln!("JATAYU_TEST_SPEECH is not 1; skipping");
        return;
    }
    for model in [LocalModel::Qwen3Asr17b, LocalModel::Qwen3Asr06b, LocalModel::ParakeetV3] {
        assert!(
            models::installed(model),
            "{} is not in {:?}",
            model.as_str(),
            models::models_dir()
        );
    }
    install_voice().await;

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
    let mut clips = Vec::new();
    for line in SAID {
        clips.push(to_16k(&voice.synthesise(line).await.unwrap()));
    }
    // Over a minute of all three, a second's pause between them, so the
    // recogniser has to cut it into windows.
    let pause = vec![0i16; SAMPLE_RATE as usize];
    let long: Vec<i16> =
        (0..4).flat_map(|_| clips.iter().flat_map(|c| c.iter().chain(&pause)).copied()).collect();
    let long_said = SAID.join(" ").repeat(4);

    for model in [LocalModel::Qwen3Asr17b, LocalModel::Qwen3Asr06b, LocalModel::ParakeetV3] {
        let started = Instant::now();
        let recogniser = speech::recogniser_async(model).await.unwrap();
        let loaded = started.elapsed();
        let gpu = recogniser.gpu().unwrap_or_else(|| "the processor".to_string());
        eprintln!("{}: loaded on {gpu} in {loaded:.1?}", model.as_str());

        for (line, clip) in SAID.iter().zip(&clips) {
            let r = recogniser.clone();
            let samples = clip.clone();
            let started = Instant::now();
            let heard = tokio::task::spawn_blocking(move || r.transcribe(&samples, Some("en")))
                .await
                .unwrap()
                .unwrap()
                .text;
            let took = started.elapsed();
            let seconds = clip.len() as f64 / f64::from(SAMPLE_RATE);
            let share = words_heard(line, &heard);
            eprintln!(
                "  {:.1}s clip in {took:.2?} ({:.1}x real time), {:.0}% of words: {heard:?}",
                seconds,
                seconds / took.as_secs_f64(),
                share * 100.0
            );
            assert!(share >= 0.8, "{} heard {heard:?} for {line:?}", model.as_str());
        }

        // Undetected language, a long clip.
        let r = recogniser.clone();
        let samples = long.clone();
        let started = Instant::now();
        let heard = tokio::task::spawn_blocking(move || r.transcribe(&samples, None))
            .await
            .unwrap()
            .unwrap();
        let took = started.elapsed();
        let seconds = long.len() as f64 / f64::from(SAMPLE_RATE);
        let share = words_heard(&long_said, &heard.text);
        eprintln!(
            "  {seconds:.0}s clip, language not given, in {took:.2?} ({:.1}x real time), \
             {:.0}% of words",
            seconds / took.as_secs_f64(),
            share * 100.0
        );
        assert!(share >= 0.8, "{} heard {:?}", model.as_str(), heard.text);
        assert!(
            plain(&heard.text).matches("coriander").count() >= 3,
            "every window was heard: {:?}",
            heard.text
        );

        // What "Check speed" measures.
        let r = recogniser.clone();
        let noise: Vec<i16> = (0..10 * SAMPLE_RATE as usize)
            .map(|i| ((i.wrapping_mul(2_654_435_761) % 2000) as i16) - 1000)
            .collect();
        let started = Instant::now();
        tokio::task::spawn_blocking(move || r.transcribe_timed(&noise)).await.unwrap().unwrap();
        eprintln!("  check speed: {:.1}x real time", 10.0 / started.elapsed().as_secs_f64());
    }
}

/// Cut at the pauses, into pieces of about ten seconds: a conversation's turns.
fn pieces(samples: &[i16]) -> Vec<Vec<i16>> {
    const LONGEST_MS: u64 = 12_000;
    let mut spans: Vec<(u64, u64)> = Vec::new();
    for (from, until) in speech::speech_kit().unwrap().vad(samples) {
        match spans.last_mut() {
            Some(last) if until - last.0 <= LONGEST_MS => last.1 = until,
            _ => spans.push((from, until)),
        }
    }
    let at = |ms: u64| ((ms * u64::from(SAMPLE_RATE) / 1000) as usize).min(samples.len());
    spans.into_iter().map(|(from, until)| samples[at(from)..at(until)].to_vec()).collect()
}

/// `clips` heard by `at_once` threads, in order, and how long it took.
fn heard_at_once(
    recogniser: &speech::Recogniser,
    clips: &[Vec<i16>],
    at_once: usize,
) -> (Vec<String>, Duration) {
    let next = std::sync::atomic::AtomicUsize::new(0);
    let heard = std::sync::Mutex::new(vec![String::new(); clips.len()]);
    let nothing = Expected::default();
    let started = Instant::now();
    std::thread::scope(|scope| {
        for _ in 0..at_once {
            scope.spawn(|| {
                loop {
                    let i = next.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                    let Some(clip) = clips.get(i) else { return };
                    let text =
                        recogniser.transcribe_together(clip, Some("en"), &nothing).unwrap().text;
                    heard.lock().unwrap()[i] = text;
                }
            });
        }
    });
    (heard.into_inner().unwrap(), started.elapsed())
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "real models; set JATAYU_TEST_SPEECH=1"]
async fn many_clips_at_once_say_what_they_say_alone() {
    let Some(path) = std::env::var_os("JATAYU_TEST_RECORDING").filter(|_| enabled()) else {
        eprintln!("JATAYU_TEST_SPEECH is not 1, or there is no JATAYU_TEST_RECORDING; skipping");
        return;
    };
    let samples: Vec<i16> = std::fs::read(path)
        .unwrap()
        .as_chunks::<2>()
        .0
        .iter()
        .map(|b| i16::from_le_bytes(*b))
        .collect();
    let recogniser = speech::recogniser_async(LocalModel::Qwen3Asr06b).await.unwrap();
    tokio::task::spawn_blocking(move || {
        let clips = pieces(&samples);
        let seconds = clips.iter().map(Vec::len).sum::<usize>() as f64 / f64::from(SAMPLE_RATE);
        eprintln!(
            "{} clips, {seconds:.0}s, on {}",
            clips.len(),
            recogniser.gpu().unwrap_or_else(|| "the processor".into())
        );

        let started = Instant::now();
        let alone: Vec<String> =
            clips.iter().map(|c| recogniser.transcribe(c, Some("en")).unwrap().text).collect();
        let one_by_one = started.elapsed();
        eprintln!("  one by one: {one_by_one:.1?}, {:.0}x", seconds / one_by_one.as_secs_f64());

        let said = alone.join(" ");
        // Each twice, a round of all of them at a time, and the quicker kept:
        // whatever else the computer is doing slows some of them.
        const AT_ONCE: [usize; 5] = [2, 4, 8, 12, 16];
        let mut quickest = [Duration::MAX; AT_ONCE.len()];
        for round in 0..2 {
            for (at_once, quickest) in AT_ONCE.into_iter().zip(&mut quickest) {
                let (heard, took) = heard_at_once(&recogniser, &clips, at_once);
                *quickest = took.min(*quickest);
                let same = heard.iter().zip(&alone).filter(|(a, b)| plain(a) == plain(b)).count();
                let share = words_heard(&said, &heard.join(" "));
                eprintln!(
                    "  round {round}, {at_once}: {took:.1?}, {same} of {} the same",
                    clips.len()
                );
                assert!(share >= 0.97, "{at_once} at once heard only {:.1}%", share * 100.0);
                assert!(same * 10 >= clips.len() * 8, "{at_once} at once: too many clips differ");
            }
        }
        for (at_once, took) in AT_ONCE.into_iter().zip(quickest) {
            eprintln!("  {at_once} at once: {took:.1?}, {:.0}x", seconds / took.as_secs_f64());
        }

        // Somebody talking meanwhile does not wait for the rest to finish.
        std::thread::scope(|scope| {
            let crowd = scope.spawn(|| heard_at_once(&recogniser, &clips, 12).1);
            std::thread::sleep(one_by_one / 20);
            let mut waits = Vec::new();
            while !crowd.is_finished() && waits.len() < 10 {
                let started = Instant::now();
                let text = recogniser.transcribe(&clips[0], Some("en")).unwrap().text;
                waits.push(started.elapsed());
                assert_eq!(plain(&text), plain(&alone[0]));
            }
            let all = crowd.join().unwrap();
            let longest = waits.iter().max().copied().unwrap_or_default();
            eprintln!("  a person meanwhile waited {longest:.2?} at most, of {all:.1?}");
            assert!(longest < all / 2, "somebody talking waited {longest:.1?} of {all:.1?}");
        });
    })
    .await
    .unwrap();
}
