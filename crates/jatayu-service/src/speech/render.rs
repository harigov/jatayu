//! A script said aloud into an audio file in the files folder: an article to
//! listen to, the daily podcast. See `docs/plans/podcasts.md` (phase 2) and
//! `jatayu_core::news::script`.
//!
//! Each line goes to its speaker's voice ([`crate::speech::synth`]) a few
//! sentences at a time: the splitter that cuts a reply for voice mode cuts
//! each line, the last sentence of a line is marked as ending it, and as many
//! sentences in a row as fit in one clip are said together
//! ([`joins`](crate::speech::text::joins)), so the voice carries one on into
//! the next. The voice's [`Delivery`](crate::speech::synth) leaves the pause
//! after each clip that its ending asks for -- a beat at a full stop, longer
//! where a paragraph or an item of a list ends. A change of speaker is given
//! a little more. What comes back is written as
//! Opus in an Ogg file -- a few megabytes for a quarter of an hour -- with the
//! `speech` feature, or WAV without it, and kept in the files folder.
//!
//! # What a script is said in
//!
//! The configured voice (Settings → Models), at the pace chosen there. A
//! [`ScriptSpeaker`](jatayu_core::news::script::ScriptSpeaker) that names a speaker of
//! the voice on this computer is said by that speaker when the configured
//! voice is one on this computer that has it ([`speaker_number`]); any other
//! speaker, and every speaker when the voice is a remote one, is the
//! configured voice. So a script with two hosts is two voices where there
//! are two to be had, and one voice where there is not.
//!
//! Everything said is [`inert`](crate::speech::script::inert): a script is
//! written from somebody else's words, and a `{word|respelling}` in it is
//! only text. The person's own pronunciations apply as they do everywhere.
//!
//! # Encoding
//!
//! A [`Recorder`] takes samples as they are made and keeps only what has been
//! encoded, so an hour of speech is tens of megabytes of Opus and not
//! hundreds of PCM. [`encode`] is the same over samples already in hand. Opus
//! takes 8, 12, 16, 24 and 48 kHz; a voice at another rate is made 48 kHz
//! ([`recording_rate`]).

use crate::error::{CommandError, CommandResult, codes};
use crate::service::{Service, blocking};
use crate::speech::script::LINE_END;
use crate::speech::synth::{Synthesiser, build_synthesiser_with};
use jatayu_core::FileEntry;
use jatayu_core::files::{FileOrigin, ImportOptions, MediaInfo};
use jatayu_core::news::script::Script;
use jatayu_core::speech::SynthesiserConfig;
pub use jatayu_models::speech::record::{Encoded, Recorder, at_rate, encode, recording_rate};
use jatayu_models::speech::record::{clips, line_sentences, say_clip};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

/// Said after a line when the next is another speaker's, over and above the
/// pause that ended the line: the beat a person leaves before answering.
const SPEAKER_CHANGE: Duration = Duration::from_millis(250);

/// Say `script` and keep it as `<dir>/<name>.<ext>` in the files folder
/// (origin Feed), answering the file. `progress` hears the fraction done, by
/// how much of the text has been said.
///
/// `dir` is relative to the files folder and `name` has no extension, which
/// is the format's to give: `opus` with the `speech` feature, `wav` without.
/// The file is left for the caller to link and announce. Refuses, in a
/// sentence, a vault another copy has for writing, a voice that is not set up
/// or not downloaded, and a script with nothing in it to say. A caller that
/// stops waiting for this -- the task was told to stop -- drops it, and
/// nothing is written.
pub async fn render_script(
    svc: &Arc<Service>,
    script: &Script,
    dir: &str,
    name: &str,
    progress: &(dyn Fn(f32) + Send + Sync),
) -> CommandResult<FileEntry> {
    let vault = svc.require_unlocked()?;
    if !vault.is_writable() {
        return Err(CommandError::new(
            codes::VAULT_IN_USE,
            "another copy of Jatayu has this vault open for writing, so nothing can be \
             saved here.",
        ));
    }
    let voices = Voices::for_script(svc, script).await?;
    let recorded = record(&voices, script, progress).await?;
    store(svc, recorded, dir, name).await
}

// ---- the voices ---------------------------------------------------------------

/// Who says what: a voice for each speaker that has one of its own, and the
/// configured voice for every other.
struct Voices {
    configured: Arc<dyn Synthesiser>,
    own: HashMap<String, Arc<dyn Synthesiser>>,
}

impl Voices {
    /// The voices `script` is said in. The configured voice is built first,
    /// so that what is missing is said in the words every other feature uses.
    async fn for_script(svc: &Arc<Service>, script: &Script) -> CommandResult<Self> {
        let configured = svc.speech_synthesiser().await?;
        let mut voices = Self { configured, own: HashMap::new() };
        if script.speakers.iter().all(|s| s.voice.is_none()) {
            return Ok(voices);
        }
        let vault = svc.require_unlocked()?;
        let access = blocking(move || Ok(vault.voice_access()?)).await?;
        let book = svc.pronunciations();
        book.set(&access.pronunciations);
        // A speaker is made once however many say it.
        let mut made: HashMap<u32, Arc<dyn Synthesiser>> = HashMap::new();
        for speaker in &script.speakers {
            let Some(number) = speaker_number(&access.config.synthesiser, speaker.voice.as_deref())
            else {
                continue;
            };
            let SynthesiserConfig::Local { voice, .. } = access.config.synthesiser else {
                continue;
            };
            let said_by = match made.get(&number) {
                Some(said_by) => said_by.clone(),
                None => {
                    let mut own = access.clone();
                    own.config.synthesiser = SynthesiserConfig::Local { voice, speaker: number };
                    let said_by = build_synthesiser_with(own, book.clone()).await?;
                    made.insert(number, said_by.clone());
                    said_by
                }
            };
            voices.own.insert(speaker.id.clone(), said_by);
        }
        Ok(voices)
    }

    fn of(&self, speaker: &str) -> &dyn Synthesiser {
        self.own.get(speaker).unwrap_or(&self.configured).as_ref()
    }
}

/// The speaker of the configured voice that a script's speaker asks for, when
/// it asks for one the voice has and it is not the one already configured:
/// the voice on this computer's speaker by that name, in any case. `None` is
/// the configured voice -- nothing asked for, a remote voice, or a speaker
/// this voice does not have.
pub fn speaker_number(configured: &SynthesiserConfig, wanted: Option<&str>) -> Option<u32> {
    let wanted = wanted?.trim();
    let SynthesiserConfig::Local { voice, speaker } = configured else { return None };
    let at = voice.speaker_names().iter().position(|n| n.eq_ignore_ascii_case(wanted))?;
    let at = u32::try_from(at).ok()?;
    (at != *speaker).then_some(at)
}

// ---- saying -------------------------------------------------------------------

/// Everything `script` says, in order, recorded.
async fn record(
    voices: &Voices,
    script: &Script,
    progress: &(dyn Fn(f32) + Send + Sync),
) -> CommandResult<Encoded> {
    let lines: Vec<(&str, Vec<String>)> = script
        .lines
        .iter()
        .map(|l| (l.speaker.as_str(), line_sentences(&l.text)))
        .filter(|(_, said)| !said.is_empty())
        .collect();
    // Progress is by how much text has been said, which is how long it takes.
    let total: usize = lines.iter().flat_map(|(_, s)| s).map(|s| weight(s)).sum::<usize>().max(1);
    let mut done = 0;
    let mut recorder: Option<Recorder> = None;
    let mut last_speaker: Option<&str> = None;
    for (speaker, said) in &lines {
        let voice = voices.of(speaker);
        for clip in clips(said) {
            for speech in say_clip(voice, clip).await? {
                let recorder = match &mut recorder {
                    Some(recorder) => recorder,
                    None => recorder
                        .insert(Recorder::new(recording_rate(speech.sample_rate), &script.title)?),
                };
                let samples = at_rate(speech, recorder.rate())?;
                // The beat before an answer comes ahead of the answer, after
                // the pause that ended what was said before it.
                if last_speaker.is_some_and(|last| last != *speaker) {
                    recorder.push(&silence(recorder.rate(), SPEAKER_CHANGE))?;
                }
                recorder.push(&samples)?;
                last_speaker = Some(speaker);
            }
            done += clip.iter().map(|s| weight(s)).sum::<usize>();
            progress((done as f32 / total as f32).min(1.0));
        }
    }
    recorder
        .ok_or_else(|| CommandError::new(codes::INVALID, "there is nothing in it to say"))?
        .finish()
}

/// How much saying a sentence is, to count progress by.
fn weight(sentence: &str) -> usize {
    sentence.chars().filter(|&c| c != LINE_END).count().max(1)
}

fn silence(rate: u32, length: Duration) -> Vec<i16> {
    vec![0; (length.as_secs_f64() * f64::from(rate)).round() as usize]
}

// ---- keeping ------------------------------------------------------------------

/// Put `recorded` in the files folder as `<dir>/<name>.<extension>`.
///
/// Its length is written into the file's media information here, because the
/// folder's own reader only knows the lengths of MP4 films and a recording
/// that has none cannot be shown with how long it takes. The file is not
/// handed to that reader for the same reason: what it learned would be
/// nothing, and would replace this.
async fn store(
    svc: &Arc<Service>,
    recorded: Encoded,
    dir: &str,
    name: &str,
) -> CommandResult<FileEntry> {
    let vault = svc.require_unlocked()?;
    let file_name = format!("{name}.{}", recorded.extension);
    let options = ImportOptions {
        dir: Some(dir.to_string()),
        name: Some(file_name.clone()),
        origin: FileOrigin::Feed,
        encrypted: None,
    };
    blocking(move || {
        let file = vault.import_bytes(&recorded.bytes, &file_name, &options)?;
        let media = MediaInfo { duration_ms: Some(recorded.duration_ms), ..file.media.clone() };
        Ok(vault.save_file_derived(file.id, media, None, None)?)
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::speech::script;
    use crate::speech::synth::Speech;
    use crate::speech::transcribe::BoxFuture;
    use jatayu_core::news::script::NARRATOR;
    use jatayu_core::speech::LocalVoice;
    use std::sync::Mutex;

    /// A voice that says every sentence as a tone as long as its text, and
    /// remembers what it was handed.
    struct Tone {
        hertz: f32,
        rate: u32,
        heard: Mutex<Vec<String>>,
    }

    impl Tone {
        fn new(hertz: f32, rate: u32) -> Arc<Self> {
            Arc::new(Self { hertz, rate, heard: Mutex::new(Vec::new()) })
        }

        fn heard(&self) -> Vec<String> {
            self.heard.lock().unwrap().clone()
        }
    }

    impl Synthesiser for Tone {
        fn synthesise<'a>(&'a self, text: &'a str) -> BoxFuture<'a, CommandResult<Speech>> {
            self.heard.lock().unwrap().push(text.to_string());
            let shown = script::shown(text);
            let count = shown.trim().chars().count().max(1);
            // Ten milliseconds a letter, and the pause a line's end asks for.
            let length = count * self.rate as usize / 100;
            let mut samples: Vec<i16> = (0..length)
                .map(|i| {
                    let t = i as f32 / self.rate as f32;
                    (8000.0 * (2.0 * std::f32::consts::PI * self.hertz * t).sin()) as i16
                })
                .collect();
            if text.trim_end().ends_with(LINE_END) {
                samples.extend(vec![0; self.rate as usize / 2]);
            }
            let rate = self.rate;
            Box::pin(async move { Ok(Speech { samples, sample_rate: rate }) })
        }
    }

    /// A voice that fails as it is told to.
    struct Failing {
        code: &'static str,
        times: Mutex<u32>,
    }

    impl Synthesiser for Failing {
        fn synthesise<'a>(&'a self, _text: &'a str) -> BoxFuture<'a, CommandResult<Speech>> {
            let mut times = self.times.lock().unwrap();
            let result = if *times > 0 {
                *times -= 1;
                Err(CommandError::new(self.code, "no"))
            } else {
                Ok(Speech { samples: vec![1000; 2400], sample_rate: 24_000 })
            };
            Box::pin(async move { result })
        }
    }

    /// A voice that will not say two sentences at once, and remembers what it
    /// was handed.
    #[derive(Default)]
    struct OneAtATime(Mutex<Vec<String>>);

    impl Synthesiser for OneAtATime {
        fn synthesise<'a>(&'a self, text: &'a str) -> BoxFuture<'a, CommandResult<Speech>> {
            self.0.lock().unwrap().push(text.to_string());
            let result = if text.contains(". ") {
                Err(CommandError::new(codes::INVALID, "one at a time"))
            } else {
                Ok(Speech { samples: vec![1000; 2400], sample_rate: 24_000 })
            };
            Box::pin(async move { result })
        }
    }

    fn voices(configured: Arc<dyn Synthesiser>) -> Voices {
        Voices { configured, own: HashMap::new() }
    }

    fn no_progress() -> impl Fn(f32) + Send + Sync {
        |_| {}
    }

    // ---- who says it ------------------------------------------------------------

    #[test]
    fn a_speaker_that_names_one_of_the_voice_s_is_that_speaker() {
        let local = SynthesiserConfig::Local { voice: LocalVoice::Phonon, speaker: 0 };
        assert_eq!(speaker_number(&local, Some("Miles")), Some(5));
        assert_eq!(speaker_number(&local, Some(" miles ")), Some(5), "in any case");
        assert_eq!(speaker_number(&local, Some("Harper")), None, "the one already chosen");
        assert_eq!(speaker_number(&local, Some("Nobody")), None, "a voice that is not there");
        assert_eq!(speaker_number(&local, None), None);
        let kokoro = SynthesiserConfig::Local { voice: LocalVoice::Kokoro, speaker: 0 };
        assert_eq!(speaker_number(&kokoro, Some("af_bella")), Some(2));
        assert_eq!(speaker_number(&kokoro, Some("Miles")), None, "Phonon's speaker, not Kokoro's");
        let remote = SynthesiserConfig::OpenAi { model: "tts-1".into(), voice: "alloy".into() };
        assert_eq!(speaker_number(&remote, Some("Miles")), None);
    }

    // ---- saying -----------------------------------------------------------------

    #[tokio::test]
    async fn sentences_the_voice_will_not_say_together_are_said_one_at_a_time() {
        let voice = Arc::new(OneAtATime::default());
        let script = Script::narrated("T", "One thing here. Another thing there.");
        let said = record(&voices(voice.clone()), &script, &no_progress()).await.unwrap();
        assert_eq!(
            *voice.0.lock().unwrap(),
            [
                format!("One thing here. Another thing there.{LINE_END}"),
                "One thing here.".to_string(),
                format!("Another thing there.{LINE_END}"),
            ]
        );
        assert!(said.duration_ms >= 190, "both said: {} ms", said.duration_ms);
    }

    #[tokio::test]
    async fn every_line_goes_to_its_speaker_s_voice_its_sentences_together() {
        let (a, b) = (Tone::new(220.0, 24_000), Tone::new(330.0, 24_000));
        let mut voices = voices(a.clone());
        voices.own.insert("sam".into(), b.clone());
        let script = Script::parse(
            "Talk",
            "Welcome to the show, everyone. Glad to be here.\n\nSAM: Thanks for having me.\n\nBack to it now.",
            NARRATOR,
        );
        let said = record(&voices, &script, &no_progress()).await.unwrap();
        assert_eq!(
            a.heard(),
            [
                format!("Welcome to the show, everyone. Glad to be here.{LINE_END}"),
                format!("Back to it now.{LINE_END}"),
            ]
        );
        assert_eq!(b.heard(), [format!("Thanks for having me.{LINE_END}")]);
        assert!(said.duration_ms > 2_000, "{} ms", said.duration_ms);
    }

    #[tokio::test]
    async fn a_new_speaker_is_given_a_beat_before_answering() {
        let rate = 24_000u32;
        let (a, b) = (Tone::new(220.0, rate), Tone::new(330.0, rate));
        let mut two_voices = voices(a.clone());
        two_voices.own.insert("sam".into(), b);
        let talk = Script::parse("T", "One.\n\nSAM: Two.\n\nThree.", NARRATOR);
        let talk = record(&two_voices, &talk, &no_progress()).await.unwrap();
        // The same words said by one speaker have no beats in them.
        let alone = Script::narrated("T", "One.\n\nTwo.\n\nThree.");
        let alone = record(&voices(a), &alone, &no_progress()).await.unwrap();
        let beats = talk.duration_ms as i64 - alone.duration_ms as i64;
        assert!(
            (beats - 2 * SPEAKER_CHANGE.as_millis() as i64).abs() <= 5,
            "two changes of speaker leave two beats: {beats} ms"
        );
    }

    #[tokio::test]
    async fn progress_is_the_share_of_the_text_said() {
        let seen = Mutex::new(Vec::new());
        let tone = Tone::new(220.0, 24_000);
        let script = Script::narrated("T", "Aaaaaaaaaa.\n\nBbbbbbbbbbbbbbbbbbbb.");
        record(&voices(tone), &script, &|f| seen.lock().unwrap().push(f)).await.unwrap();
        let seen = seen.into_inner().unwrap();
        assert_eq!(seen.len(), 2);
        assert!(seen[0] > 0.2 && seen[0] < 0.5, "{seen:?}: a third of the letters");
        assert!((seen[1] - 1.0).abs() < 1e-6, "{seen:?}");
        assert!(seen.windows(2).all(|w| w[0] <= w[1]));
    }

    #[tokio::test]
    async fn another_rate_is_converted_to_the_first() {
        // The second speaker's voice speaks at another rate.
        let (a, b) = (Tone::new(220.0, 24_000), Tone::new(330.0, 16_000));
        let mut voices = voices(a);
        voices.own.insert("sam".into(), b);
        let script = Script::parse("T", "Hello there you.\n\nSAM: Hello there you.", NARRATOR);
        let said = record(&voices, &script, &no_progress()).await.unwrap();
        // Each is sixteen letters at ten milliseconds each and half a second
        // of silence, and the beat between: as long as that at either rate.
        let expected = 2 * (160 + 500) + SPEAKER_CHANGE.as_millis() as i64;
        assert!(
            (said.duration_ms as i64 - expected).abs() < 40,
            "{} ms, not about {expected} ms",
            said.duration_ms
        );
    }

    #[tokio::test]
    async fn a_sentence_the_voice_refuses_is_skipped_and_one_it_fails_on_is_tried_again() {
        let script = Script::narrated("T", "Something to say.");
        // Refused: nothing in the render, and so nothing to keep.
        let refused = Arc::new(Failing { code: codes::INVALID, times: Mutex::new(9) });
        let err = record(&voices(refused), &script, &no_progress()).await.err().unwrap();
        assert_eq!(err.code, codes::INVALID);
        assert!(err.message.contains("nothing"), "{}", err.message);
        // Failed once: said the second time.
        let flaky = Arc::new(Failing { code: codes::NETWORK, times: Mutex::new(1) });
        let said = record(&voices(flaky), &script, &no_progress()).await.unwrap();
        assert!(said.duration_ms > 0);
        // Failed twice: the render fails, and says why.
        let down = Arc::new(Failing { code: codes::NETWORK, times: Mutex::new(9) });
        let err = record(&voices(down), &script, &no_progress()).await.err().unwrap();
        assert_eq!(err.code, codes::NETWORK);
    }

    #[tokio::test]
    async fn a_script_with_nothing_to_say_is_refused() {
        let script = Script::narrated("T", "   ");
        let err =
            record(&voices(Tone::new(220.0, 24_000)), &script, &no_progress()).await.err().unwrap();
        assert_eq!(err.code, codes::INVALID);
    }

    // ---- encoding ---------------------------------------------------------------

    // ---- into the files folder ----------------------------------------------------

    mod into_a_vault {
        use super::*;
        use jatayu_core::VaultConfig;
        use jatayu_core::files::{FileKind, FileStatus};

        struct Fixture {
            svc: Arc<Service>,
            folder: tempfile::TempDir,
            _home: tempfile::TempDir,
        }

        fn fixture() -> Fixture {
            let (home, folder) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
            let config = VaultConfig { password: None, ..Default::default() };
            let vault = jatayu_vault::create(home.path(), config).unwrap();
            let svc = Arc::new(Service::new());
            let vault = svc.set(vault);
            vault.set_up_files_folder(Some(folder.path())).unwrap();
            Fixture { svc, folder, _home: home }
        }

        #[tokio::test]
        async fn a_script_becomes_a_file_of_the_feed_with_its_length() {
            let f = fixture();
            let (a, b) = (Tone::new(220.0, 24_000), Tone::new(330.0, 24_000));
            let mut voices = voices(a);
            voices.own.insert("sam".into(), b);
            let script = Script::parse(
                "Why: a test",
                "Welcome to the show, everyone.\n\nSAM: Thanks for having me on.",
                NARRATOR,
            );
            let seen = Mutex::new(Vec::new());
            let recorded =
                record(&voices, &script, &|f| seen.lock().unwrap().push(f)).await.unwrap();
            let file = store(&f.svc, recorded, "Feed/Audio/The Show", "2026-11-22 Why - a test")
                .await
                .unwrap();

            let ext = if cfg!(feature = "speech") { "opus" } else { "wav" };
            let name = format!("2026-11-22 Why - a test.{ext}");
            assert_eq!(file.path(), Some(format!("Feed/Audio/The Show/{name}").as_str()));
            assert_eq!(file.origin, FileOrigin::Feed);
            assert_eq!(file.kind, FileKind::Audio);
            assert!(matches!(file.status, FileStatus::Present));
            let on_disk =
                std::fs::read(f.folder.path().join("Feed/Audio/The Show").join(&name)).unwrap();
            assert_eq!(on_disk.len() as u64, file.size);
            assert!(on_disk.starts_with(if cfg!(feature = "speech") { b"OggS" } else { b"RIFF" }));
            let length = file.media.duration_ms.expect("its length is kept with it");
            assert!(
                (1_700..1_900).contains(&length),
                "{length} ms: two lines, their pauses and a beat"
            );
            // What the catalog holds is what was written.
            let vault = f.svc.require().unwrap();
            assert_eq!(vault.file(file.id).unwrap().media.duration_ms, Some(length));
            assert_eq!(seen.into_inner().unwrap().last().copied(), Some(1.0));
        }

        #[tokio::test]
        async fn a_clash_of_names_is_not_an_overwrite() {
            let f = fixture();
            let tone = Tone::new(220.0, 24_000);
            let script = Script::narrated("T", "Something to say.");
            let again = || async {
                let recorded =
                    record(&voices(tone.clone()), &script, &no_progress()).await.unwrap();
                store(&f.svc, recorded, "Feed/Audio/Show", "Same name").await.unwrap()
            };
            let (first, second) = (again().await, again().await);
            assert_ne!(first.id, second.id);
            assert_ne!(first.path(), second.path());
        }

        #[tokio::test]
        async fn a_locked_vault_refuses_before_anything_is_said() {
            let svc = Arc::new(Service::new());
            let script = Script::narrated("T", "Something to say.");
            let err = render_script(&svc, &script, "Feed/Audio", "x", &no_progress())
                .await
                .err()
                .unwrap();
            assert_eq!(err.code, codes::NO_VAULT);
        }
    }
}
