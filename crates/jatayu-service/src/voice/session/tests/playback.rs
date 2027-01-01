//! Speech on its way out: what is said together, and what follows a voice
//! that fails.

use super::*;
use crate::voice::session::playback::TONE_IDS;

#[tokio::test]
async fn sentences_behind_the_first_are_said_together_and_a_clip_cut_off_was_not_heard() {
    // Three whole sentences at once, and the reply still going.
    let reply = Script {
        events: vec![
            started("m1"),
            delta(&format!("{FIRST} Then it clears. By evening it is dry. And on")),
        ],
        hang: true,
        finish: Some("m1"),
        error: None,
    };
    let mut rig = Rig::start(
        vec![reply, short_reply("m2", "Your calendar is free all day tomorrow.")],
        &["what is the weather", "actually tell me about my calendar tomorrow"],
    )
    .await;
    rig.talk();
    let first = rig.next_play().await;
    rig.next_play().await;
    // The first alone, as soon as it could be; the two behind it together.
    assert_eq!(rig.said(), [FIRST, "Then it clears. By evening it is dry."]);

    // The first is heard, and the clip behind it is talked over.
    rig.send(VoiceInput::Played { utterance: first });
    rig.begin();
    rig.until("the pause", |o| matches!(o, VoiceOutput::Pause)).await;
    rig.end();
    rig.until("the new turn", |o| {
        matches!(o, VoiceOutput::Event(VoiceEvent::Heard { text })
            if text == "actually tell me about my calendar tomorrow")
    })
    .await;
    // Neither sentence of the clip was heard, so neither is kept.
    assert_eq!(*rig.record.cuts.lock().unwrap(), [("m1".to_string(), FIRST.to_string())]);
    rig.play_out().await;
}

#[tokio::test]
async fn something_to_say_is_said_without_a_turn() {
    let mut rig = Rig::start(Vec::new(), &[]).await;
    rig.send(VoiceInput::Say(
        "This is your **Morning brief**.\n\nThree things are due today.".into(),
    ));
    rig.play_out().await;
    // The voice is handed the line's end, which it pauses longer after.
    assert_eq!(rig.said(), ["This is your Morning brief.¶", "Three things are due today."]);
    assert!(rig.record.prompts.lock().unwrap().is_empty(), "no turn was run for it");
}

/// No filler, and as long as a test could want for a reply's first words
/// to wait for its second sentence.
const WAITING: Pacing = Pacing { first_wait: Duration::from_secs(60), ..QUIET };

#[tokio::test]
async fn a_reply_s_first_sentence_waits_for_its_second_to_be_said_with_it() {
    let script = Script {
        events: vec![
            started("m1"),
            delta(&format!("{FIRST} Tomor")),
            delta("row it will rain heavily for most of the afternoon. And on"),
        ],
        hang: true,
        finish: Some("m1"),
        error: None,
    };
    let mut rig = Rig::start_paced(vec![script], &["what is the weather"], WAITING).await;
    *rig.record.between.lock().unwrap() = Some(Duration::from_millis(100));
    rig.talk();
    rig.next_play().await;
    // The first was whole a tenth of a second before the second: it
    // waited, and the two were made as one.
    assert_eq!(rig.said(), [format!("{FIRST} {SECOND}")]);
    rig.record.release.notify_one();
    rig.play_out().await;
}

#[tokio::test]
async fn a_reply_that_has_ended_or_called_a_tool_does_not_wait() {
    // Each would wait a minute for a second sentence that never comes.
    let ended = short_reply("m1", FIRST);
    let tool = Script {
        events: vec![
            started("m2"),
            delta("Let me check your calendar."),
            preparing("c1", "list_events"),
        ],
        hang: true,
        finish: Some("m2"),
        error: None,
    };
    let mut rig =
        Rig::start_paced(vec![ended, tool], &["what is the weather", "am I free"], WAITING).await;
    rig.talk();
    rig.play_out().await;
    assert_eq!(rig.said(), [FIRST]);

    rig.talk();
    let checking = rig.next_play().await;
    assert_eq!(rig.said()[1], "Let me check your calendar.");
    rig.send(VoiceInput::Played { utterance: checking });
    rig.record.release.notify_one();
    rig.play_out().await;
}

#[tokio::test]
async fn a_turn_that_stops_short_and_what_is_read_aloud_do_not_wait_at_their_end() {
    // A turn that ends with no end to its reply, after one whole sentence;
    // then one that has a story read, whose one sentence is all it has.
    let short = Script {
        events: vec![started("m1"), delta(&format!("{FIRST} And on"))],
        hang: false,
        finish: None,
        error: None,
    };
    let mut rig = Rig::start_paced(
        vec![short, short_reply("m2", "Here is the Morning Brew.")],
        &["what is the weather", "read it to me"],
        WAITING,
    )
    .await;
    rig.talk();
    rig.play_out().await;
    assert_eq!(rig.said(), [FIRST]);

    *rig.record.read_aloud.lock().unwrap() = vec![ReadAloud::Story(jatayu_core::StoryId::new())];
    rig.record.reading.lock().unwrap().push_back(Ok(vec![piece("Markets rose today.", 0)]));
    rig.talk();
    rig.play_out().await;
    assert_eq!(rig.said()[1..], ["Here is the Morning Brew.", "Markets rose today."]);
}

#[tokio::test]
async fn a_reply_the_voice_cannot_say_sounds_the_trouble_tone_once() {
    let mut rig =
        Rig::start(vec![short_reply("m1", &format!("{FIRST} {SECOND}"))], &["what is the weather"])
            .await;
    rig.voice_fails.store(true, Ordering::SeqCst);
    rig.talk();
    let at = rig
        .until(
            "the tone",
            |o| matches!(o, VoiceOutput::Play { utterance, .. } if *utterance > TONE_IDS - 10),
        )
        .await;
    let VoiceOutput::Play { samples, .. } = &rig.seen[at] else { unreachable!() };
    assert!(samples.iter().any(|s| *s != 0), "a sound, not silence");
    // Played or not, it names nothing of the narrator's.
    rig.send(VoiceInput::Played { utterance: TONE_IDS });
    tokio::time::sleep(Duration::from_millis(200)).await;
    stop_and_drain(&mut rig).await;
    assert_eq!(played_count(&rig), 1, "the tone, once, for both sentences");
}

/// A sentence the voice could not say was not skipped by the person, so the
/// reply they can read stays as it was.
#[tokio::test]
async fn a_voice_that_fails_leaves_the_reply_alone() {
    let mut rig = Rig::start(vec![short_reply("m1", FIRST)], &["what is the weather"]).await;
    rig.voice_fails.store(true, Ordering::SeqCst);
    rig.talk();
    rig.until("the trouble", |o| matches!(o, VoiceOutput::Event(VoiceEvent::Trouble { .. }))).await;
    rig.send(VoiceInput::Stop);
    while let Some(output) = rig.next().await {
        rig.seen.push(output);
    }
    assert!(rig.record.cuts.lock().unwrap().is_empty());
}

/// The first of a sentence is on its way to the speaker before the last of it
/// has been made, and the reply is over when the last has been played.
#[tokio::test]
async fn a_voice_that_can_is_heard_as_it_speaks() {
    let asked = Arc::default();
    let voice = FakeStreamer::new(Arc::clone(&asked), true, false);
    let script = short_reply("m1", FIRST);
    let mut rig =
        Rig::start_saying(vec![script], heard(&["what is new"]), QUIET, voice.clone(), asked).await;
    rig.talk();
    let utterance = rig.next_play().await;
    assert!(matches!(rig.seen.last(), Some(VoiceOutput::Play { more: true, .. })));
    assert_eq!(rig.states().last(), Some(&VoiceState::Speaking), "{:?}", rig.states());

    voice.ends.store(true, Ordering::SeqCst);
    assert_eq!(rig.next_play().await, utterance, "the rest of the same");
    assert!(matches!(rig.seen.last(), Some(VoiceOutput::Play { more: false, .. })));
    rig.send(VoiceInput::Played { utterance });
    rig.until("listening", |o| is_state(o, VoiceState::Listening)).await;
    assert!(rig.record.cuts.lock().unwrap().is_empty(), "all of it was heard");
}

/// Half of it has been heard and the rest cannot be made: they are told, as
/// for one that could not be said at all, and the reply they can read stays.
#[tokio::test]
async fn a_voice_that_breaks_off_in_a_sentence_sounds_the_trouble_tone() {
    let asked = Arc::default();
    let voice = FakeStreamer::new(Arc::clone(&asked), true, false);
    let script = short_reply("m1", FIRST);
    let mut rig =
        Rig::start_saying(vec![script], heard(&["what is new"]), QUIET, voice.clone(), asked).await;
    rig.talk();
    let utterance = rig.next_play().await;
    voice.breaks.store(true, Ordering::SeqCst);
    voice.ends.store(true, Ordering::SeqCst);
    assert_eq!(rig.next_play().await, utterance, "the end of it, such as it is");
    rig.until("the trouble", |o| matches!(o, VoiceOutput::Event(VoiceEvent::Trouble { .. }))).await;
    rig.until(
        "the tone",
        |o| matches!(o, VoiceOutput::Play { utterance, .. } if *utterance > TONE_IDS - 10),
    )
    .await;
    rig.send(VoiceInput::Played { utterance });
    rig.until("listening", |o| is_state(o, VoiceState::Listening)).await;
    stop_and_drain(&mut rig).await;
    assert!(rig.record.cuts.lock().unwrap().is_empty());
}

/// Talked over in the middle of a sentence still being made: it is cleared,
/// and no more of it comes.
#[tokio::test]
async fn a_sentence_interrupted_while_it_is_being_made_is_not_gone_on_with() {
    let asked = Arc::default();
    let voice = FakeStreamer::new(Arc::clone(&asked), true, false);
    let mut rig = Rig::start_saying(
        vec![long_reply()],
        heard(&["what is new", "stop"]),
        QUIET,
        voice.clone(),
        asked,
    )
    .await;
    rig.talk();
    rig.next_play().await;
    rig.talk();
    rig.until("the clear", |o| matches!(o, VoiceOutput::Clear)).await;
    let before = plays(&rig);
    voice.ends.store(true, Ordering::SeqCst);
    tokio::time::sleep(Duration::from_millis(100)).await;
    rig.drain();
    assert_eq!(plays(&rig), before);
    stop_and_drain(&mut rig).await;
}
