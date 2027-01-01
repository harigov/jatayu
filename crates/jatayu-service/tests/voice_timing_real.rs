//! How long somebody waits for an answer, against the real models: from the
//! last of their words to the first sound of a reply, with only the language
//! model and the sound devices replaced -- the model answering as fast as one
//! over the network does, and the speaker taking as long as speech does.
//!
//! It prints what it finds and asserts only what must hold on any computer:
//! that each reply is spoken. The numbers behind `docs/plans/voice-latency.md`
//! are its. `#[ignore]`, and gated a second time by `JATAYU_TEST_SPEECH=1`; it
//! uses the models that are in the models folder and downloads none.
//! `JATAYU_TEST_TOOLS=0` or `1` times only the turns with that many tools.

#![cfg(feature = "speech")]

use jatayu_core::ConversationId;
use jatayu_core::llm::ModelSettings;
use jatayu_core::meeting::{LocalModel, SAMPLE_RATE};
use jatayu_core::speech::{
    LocalVoice, SpeechConfig, SynthesiserConfig, TranscriberConfig, VoiceConfig,
};
use jatayu_service::Service;
use jatayu_service::agent::AgentEvent;
use jatayu_service::local::files as models;
use jatayu_service::speech::synth::{Speech, build_synthesiser};
use jatayu_service::voice::{VoiceEvent, VoiceInput, VoiceLink, VoiceOutput, VoiceState};
use serde_json::{Value, json};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;
use tokio::sync::mpsc::UnboundedSender;
use tokio::time::Instant;

#[allow(dead_code)]
mod support;

const ASKED: &str = "What do I still have to do today?";
const REPLY: &str = "You have three things left today, and the first of them is calling the \
     dentist before five. After that there is the shopping, which you said could wait until \
     tomorrow. The last one is a short walk with Petra in the evening.";

/// The model's first word comes this long after it is asked, and the rest of
/// them this far apart.
const FIRST_WORD: Duration = Duration::from_millis(1000);
const EACH_WORD: Duration = Duration::from_millis(25);

/// How much of a reply in pieces a speaker waits for before it starts: the
/// desktop's own (`jatayu-app`'s `audio::playback`).
const LEAD: f64 = 0.2;

/// A model on loopback that takes its time. The first `tools` of what it is
/// asked are answered with a look at the tasks, and the rest with [`REPLY`].
async fn fake_model(tools: usize) -> String {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let asked: Arc<AtomicUsize> = Arc::default();
    tokio::spawn(async move {
        while let Ok((mut socket, _)) = listener.accept().await {
            let asked = asked.clone();
            tokio::spawn(async move {
                let mut data = Vec::new();
                let mut chunk = vec![0u8; 16 * 1024];
                loop {
                    let n = socket.read(&mut chunk).await.unwrap_or(0);
                    data.extend_from_slice(&chunk[..n]);
                    if let Some(end) = data.windows(4).position(|w| w == b"\r\n\r\n") {
                        let head = String::from_utf8_lossy(&data[..end]).to_lowercase();
                        let length = head
                            .lines()
                            .find_map(|l| l.strip_prefix("content-length:"))
                            .and_then(|v| v.trim().parse::<usize>().ok())
                            .unwrap_or(0);
                        if data.len() >= end + 4 + length {
                            break;
                        }
                    }
                    if n == 0 {
                        return;
                    }
                }
                // What a turn asks is streamed; anything else (a chat's name)
                // is not what is being timed.
                if !String::from_utf8_lossy(&data).contains("\"stream\":true") {
                    let _ = socket
                        .write_all(
                            b"HTTP/1.1 503 No\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                        )
                        .await;
                    return;
                }
                let head = "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: \
                            close\r\n\r\n";
                let _ = socket.write_all(head.as_bytes()).await;
                tokio::time::sleep(FIRST_WORD).await;
                if asked.fetch_add(1, Ordering::SeqCst) < tools {
                    let call = json!({ "role": "assistant", "tool_calls": [{
                        "index": 0, "id": "call_1", "type": "function",
                        "function": { "name": "list_tasks", "arguments": "{}" },
                    }] });
                    let _ = socket.write_all(frame(call, None).as_bytes()).await;
                    let _ = socket.write_all(frame(json!({}), Some("tool_calls")).as_bytes()).await;
                } else {
                    for word in REPLY.split_inclusive(' ') {
                        let said = frame(json!({ "role": "assistant", "content": word }), None);
                        let _ = socket.write_all(said.as_bytes()).await;
                        let _ = socket.flush().await;
                        tokio::time::sleep(EACH_WORD).await;
                    }
                    let _ = socket.write_all(frame(json!({}), Some("stop")).as_bytes()).await;
                }
                let _ = socket.write_all(b"data: [DONE]\n\n").await;
                let _ = socket.shutdown().await;
            });
        }
    });
    format!("http://127.0.0.1:{port}/v1")
}

fn frame(delta: Value, finish: Option<&str>) -> String {
    let chunk = json!({
        "id": "chatcmpl-test",
        "object": "chat.completion.chunk",
        "created": 0,
        "model": "scripted",
        "choices": [{ "index": 0, "delta": delta, "finish_reason": finish }],
    });
    format!("data: {chunk}\n\n")
}

fn service(endpoint: &str, voice: LocalVoice) -> (Arc<Service>, tempfile::TempDir) {
    let (svc, dir) = support::vault::service(None);
    let vault = svc.get().unwrap();
    vault
        .save_agent_settings(&jatayu_core::AgentSettings {
            enabled: true,
            timezone: Some("UTC".into()),
            ..Default::default()
        })
        .unwrap();
    let mut settings = ModelSettings::default();
    settings.medium.connection.base_url = Some(endpoint.to_string());
    settings.medium.model.model = "scripted".into();
    let hears = TranscriberConfig::Local { model: LocalModel::CohereNano };
    settings.speech = Some(SpeechConfig::new(hears));
    settings.voice = Some(VoiceConfig::new(SynthesiserConfig::Local { voice, speaker: 0 }));
    vault.save_model_settings(&settings).unwrap();
    (svc, dir)
}

/// To 16 kHz, averaging what each output sample covers.
fn to_16k(speech: &Speech) -> Vec<i16> {
    let ratio = f64::from(speech.sample_rate) / f64::from(SAMPLE_RATE);
    (0..(speech.samples.len() as f64 / ratio) as usize)
        .map(|i| {
            let from = (i as f64 * ratio) as usize;
            let to = (((i + 1) as f64 * ratio) as usize).clamp(from + 1, speech.samples.len());
            let part = &speech.samples[from..to];
            (part.iter().map(|s| i64::from(*s)).sum::<i64>() / part.len() as i64) as i16
        })
        .collect()
}

/// A microphone: `said`, then a quiet room, as fast as time goes by. Answers
/// when the last of `said` went in.
fn talk(input: UnboundedSender<VoiceInput>, said: Vec<i16>) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(Duration::from_millis(30));
        let quiet = vec![0i16; 480];
        for chunk in said.chunks(480).chain(std::iter::repeat(quiet.as_slice())) {
            tick.tick().await;
            if input.send(VoiceInput::Audio(chunk.to_vec())).is_err() {
                break;
            }
        }
    })
}

/// A speaker: when what it has been handed will have been played.
#[derive(Default)]
struct Speaker {
    now: Option<Playing>,
    /// Silence in the middle of an utterance, for want of its next piece.
    dry: Duration,
}

/// The utterance being handed over.
struct Playing {
    utterance: u64,
    /// When all of it so far has been played, or once it starts would be.
    ends: Instant,
    /// How much of it is here while there is too little to start with.
    in_hand: Option<Duration>,
}

impl Speaker {
    /// Take a piece. When the first of its utterance is heard, if this is what
    /// lets it start; and when all handed over so far has been played.
    fn take(&mut self, utterance: u64, seconds: f64, more: bool) -> (Option<Instant>, Instant) {
        let now = Instant::now();
        let length = Duration::from_secs_f64(seconds);
        let free = self.now.as_ref().map_or(now, |p| p.ends);
        let playing = match self.now.take() {
            Some(playing) if playing.utterance == utterance => playing,
            _ => Playing { utterance, ends: free, in_hand: Some(Duration::ZERO) },
        };
        let (heard, ends, in_hand) = match playing.in_hand {
            None => {
                self.dry += now.saturating_duration_since(playing.ends);
                (None, playing.ends.max(now) + length, None)
            }
            Some(here) if more && (here + length).as_secs_f64() < LEAD => {
                (None, playing.ends, Some(here + length))
            }
            Some(here) => {
                let begins = playing.ends.max(now);
                (Some(begins), begins + here + length, None)
            }
        };
        self.now = Some(Playing { utterance, ends, in_hand });
        (heard, ends)
    }
}

/// What one turn took, from the last of the question.
#[derive(Debug, Default)]
struct Took {
    understood: Duration,
    /// The first sound of anything: a phrase, or the reply.
    sound: Duration,
    /// The reply's first word on screen, and heard.
    text: Duration,
    reply: Duration,
    dry: Duration,
}

/// Ask `question` and listen until the reply is over.
async fn ask(link: &mut VoiceLink, question: &[i16]) -> Took {
    let begun = Instant::now();
    let said = Duration::from_secs_f64(question.len() as f64 / f64::from(SAMPLE_RATE));
    let asked = begun + said;
    let microphone = talk(link.input.clone(), question.to_vec());
    let mut took = Took::default();
    let mut speaker = Speaker::default();
    let (mut text, mut finished, mut replying) = (None, false, false);
    loop {
        let output = tokio::time::timeout(Duration::from_secs(60), link.output.recv())
            .await
            .expect("the session went quiet")
            .expect("the session ended");
        let now = asked.elapsed();
        match output {
            VoiceOutput::Event(VoiceEvent::Heard { text }) => {
                println!("    heard {text:?}");
                took.understood = now;
            }
            VoiceOutput::Event(VoiceEvent::Agent { event }) => match event {
                AgentEvent::Delta { .. } if text.is_none() => {
                    text = Some(now);
                    took.text = now;
                }
                AgentEvent::Finished { .. } => finished = true,
                AgentEvent::Failed { message } => panic!("the turn failed: {message}"),
                _ => {}
            },
            VoiceOutput::Event(VoiceEvent::Trouble { message }) => panic!("trouble: {message}"),
            VoiceOutput::Play { utterance, samples, sample_rate, more } => {
                let seconds = samples.len() as f64 / f64::from(sample_rate.max(1));
                let (heard, ends) = speaker.take(utterance, seconds, more);
                if let Some(heard) = heard {
                    let at = heard.saturating_duration_since(asked);
                    println!("    utterance {utterance}: here at {now:.2?}, heard at {at:.2?}");
                }
                if !more {
                    let over = ends.saturating_duration_since(asked);
                    println!("    utterance {utterance}: whole at {now:.2?}, over at {over:.2?}");
                }
                if let Some(heard) = heard {
                    let heard = heard.saturating_duration_since(asked);
                    if took.sound.is_zero() {
                        took.sound = heard;
                    }
                    if text.is_some() && !replying {
                        replying = true;
                        took.reply = heard;
                    }
                }
                if !more {
                    let input = link.input.clone();
                    tokio::spawn(async move {
                        tokio::time::sleep_until(ends).await;
                        let _ = input.send(VoiceInput::Played { utterance });
                    });
                }
            }
            VoiceOutput::Event(VoiceEvent::State { state: VoiceState::Listening })
                if finished && replying =>
            {
                break;
            }
            _ => {}
        }
    }
    microphone.abort();
    took.dry = speaker.dry;
    took
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "runs real models, in real time; needs JATAYU_TEST_SPEECH=1"]
async fn how_long_an_answer_takes_to_be_heard() {
    if std::env::var("JATAYU_TEST_SPEECH").as_deref() != Ok("1") {
        return;
    }
    // What the session itself says of each stage, beside what is timed here.
    let _ = tracing_subscriber::fmt().with_max_level(tracing::Level::INFO).try_init();
    let voice = match std::env::var("JATAYU_TEST_VOICE").as_deref() {
        Ok("kokoro") => LocalVoice::Kokoro,
        Ok("phonon") => LocalVoice::Phonon,
        _ => LocalVoice::Zonos3Mini,
    };
    for needed in [voice, LocalVoice::Phonon] {
        assert!(models::voice_installed(needed), "{} is needed", needed.id());
    }
    assert!(models::installed(LocalModel::CohereNano), "Cohere Nano is needed");

    // The question, in another voice.
    let question = {
        let (svc, _dir) = service("http://127.0.0.1:9/v1", LocalVoice::Phonon);
        let phonon = build_synthesiser(svc.get().unwrap().voice_access().unwrap()).await.unwrap();
        let mut samples = to_16k(&phonon.synthesise(ASKED).await.unwrap());
        // From its last word, not from the quiet a voice leaves after it.
        let last = samples.iter().rposition(|s| s.unsigned_abs() > 600).unwrap_or(0);
        samples.truncate(last + 1);
        samples
    };

    let only = std::env::var("JATAYU_TEST_TOOLS").ok().and_then(|n| n.parse().ok());
    for tools in only.map_or(vec![0, 1], |n: usize| vec![n]) {
        println!("{} tool(s), {}:", tools, voice.id());
        let endpoint = fake_model(tools).await;
        let (svc, _dir) = service(&endpoint, voice);
        let mut link = svc.voice_open(ConversationId::new()).await.expect("the session opens");
        // Models loading are not what is being timed: a first turn of nobody's,
        // and time for the phrases to be made.
        tokio::time::sleep(Duration::from_secs(12)).await;
        for round in 0..if tools == 0 { 3 } else { 1 } {
            let took = ask(&mut link, &question).await;
            println!("  {round}: {took:.2?}");
            assert!(took.reply > Duration::ZERO, "the reply was spoken");
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
        let _ = link.input.send(VoiceInput::Stop);
    }
}
