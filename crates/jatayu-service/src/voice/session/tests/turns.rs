//! Turns: a plain exchange, talking over one, stopping, the goodbye, muting,
//! and what a turn is told about the words it began on.

use super::*;
use crate::voice::session::turn::{SORRY, with_spoken_confidence};

#[tokio::test]
async fn a_plain_exchange() {
    let mut rig =
        Rig::start(vec![short_reply("m1", &format!("{FIRST} {SECOND}"))], &["what is the weather"])
            .await;
    rig.talk();
    rig.play_out().await;

    assert!(
        in_order(
            &rig.states(),
            &[
                VoiceState::Listening,
                VoiceState::Hearing,
                VoiceState::Understanding,
                VoiceState::Thinking,
                VoiceState::Speaking,
                VoiceState::Listening,
            ]
        ),
        "{:?}",
        rig.states()
    );
    assert_eq!(rig.heard_texts(), ["what is the weather"]);
    assert_eq!(*rig.record.prompts.lock().unwrap(), ["what is the weather"]);
    assert_eq!(rig.said().join(" "), format!("{FIRST} {SECOND}"));
    // The words came back before the audio, and the turn's own events
    // reached the screen.
    let heard_at =
        rig.events().iter().position(|e| matches!(e, VoiceEvent::Heard { .. })).expect("heard");
    let started_at = rig
        .events()
        .iter()
        .position(|e| matches!(e, VoiceEvent::Agent { event: AgentEvent::Started { .. } }))
        .expect("started");
    assert!(heard_at < started_at);
    // Everything was heard, so the stored reply is left alone.
    assert_eq!(rig.count(|o| matches!(o, VoiceOutput::Event(VoiceEvent::ReplyCut { .. }))), 0);
    assert!(rig.record.cuts.lock().unwrap().is_empty());
    // The detector was guarded while it spoke, and is open again.
    let modes = rig.modes.clone();
    eventually("guarded then open", move || {
        let modes = modes.lock().unwrap();
        modes.contains(&DetectorMode::Guarded) && modes.last() == Some(&DetectorMode::Open)
    })
    .await;
}

#[tokio::test]
async fn a_barge_in_with_real_words_cuts_the_reply_and_starts_a_new_turn() {
    let mut rig = Rig::start(
        vec![long_reply(), short_reply("m2", "Your calendar is free all day tomorrow.")],
        &["what is the weather", "actually tell me about my calendar tomorrow"],
    )
    .await;
    rig.talk();
    // Two sentences are with the transport; only the first is heard.
    let first = rig.next_play().await;
    rig.next_play().await;
    rig.send(VoiceInput::Played { utterance: first });
    rig.begin();
    rig.until("the pause", |o| matches!(o, VoiceOutput::Pause)).await;
    rig.end();
    rig.until("the new turn", |o| {
        matches!(o, VoiceOutput::Event(VoiceEvent::Heard { text })
            if text == "actually tell me about my calendar tomorrow")
    })
    .await;

    let order: Vec<&str> = rig
        .seen
        .iter()
        .filter_map(|o| match o {
            VoiceOutput::Pause => Some("pause"),
            VoiceOutput::Clear => Some("clear"),
            VoiceOutput::Event(VoiceEvent::ReplyCut { .. }) => Some("cut"),
            VoiceOutput::Event(VoiceEvent::Heard { .. }) => Some("heard"),
            _ => None,
        })
        .collect();
    assert_eq!(order, ["heard", "pause", "clear", "cut", "heard"]);
    assert_eq!(rig.record.cancels.load(Ordering::SeqCst), 1);
    // What was kept is exactly what played: the first sentence.
    let first_said = rig.said()[0].clone();
    assert_eq!(*rig.record.cuts.lock().unwrap(), [("m1".to_string(), first_said.clone())]);
    assert!(rig.events().iter().any(|e| matches!(
        e, VoiceEvent::ReplyCut { message_id, text } if message_id == "m1" && *text == first_said
    )));
    assert_eq!(
        *rig.record.prompts.lock().unwrap(),
        ["what is the weather", "actually tell me about my calendar tomorrow"]
    );
    rig.play_out().await;
}

#[tokio::test]
async fn the_screen_and_what_was_heard_have_the_words_and_the_voice_the_marks() {
    let marked = "Say hello to {Siobhan|shiv-AWN} for me, it has been a while.";
    let mut rig = Rig::start(
        vec![Script {
            events: vec![
                started("m1"),
                delta("Say hello to {Sio"),
                delta("bhan|shiv-AWN} for me, it has been a while. "),
                delta(SECOND),
                delta(" And then"),
            ],
            hang: true,
            finish: Some("m1"),
            error: None,
        }],
        &["say hello", "stop"],
    )
    .await;
    rig.talk();
    let first = rig.next_play().await;
    rig.next_play().await;
    rig.send(VoiceInput::Played { utterance: first });
    rig.begin();
    rig.until("the pause", |o| matches!(o, VoiceOutput::Pause)).await;
    rig.end();
    rig.until("the cut", |o| matches!(o, VoiceOutput::Event(VoiceEvent::ReplyCut { .. }))).await;

    // The voice was handed the mark, to say the name as it is said.
    assert_eq!(rig.said()[0], marked);
    // The screen was shown the name, a piece at a time.
    let shown: String = rig
        .events()
        .iter()
        .filter_map(|e| match e {
            VoiceEvent::Agent { event: AgentEvent::Delta { text } } => Some(text.as_str()),
            _ => None,
        })
        .collect();
    assert!(shown.starts_with("Say hello to Siobhan for me, it has been a while. "), "{shown}");
    assert!(!shown.contains('{') && !shown.contains("shiv"), "{shown}");
    // And what is kept of the reply is what was heard: the words.
    assert_eq!(
        *rig.record.cuts.lock().unwrap(),
        [("m1".to_string(), "Say hello to Siobhan for me, it has been a while.".to_string())]
    );
    rig.play_out().await;
}

#[tokio::test]
async fn a_stop_word_stops_and_starts_nothing() {
    let mut rig = Rig::start(vec![long_reply()], &["what is the weather", "stop"]).await;
    rig.talk();
    rig.next_play().await;
    rig.talk();
    rig.until("the cut", |o| matches!(o, VoiceOutput::Event(VoiceEvent::ReplyCut { .. }))).await;
    rig.until("listening", |o| is_state(o, VoiceState::Listening)).await;

    assert_eq!(rig.record.cancels.load(Ordering::SeqCst), 1);
    assert_eq!(rig.count(|o| matches!(o, VoiceOutput::Clear)), 1);
    // Nothing was heard of it, so nothing is kept.
    assert_eq!(*rig.record.cuts.lock().unwrap(), [("m1".to_string(), String::new())]);
    assert_eq!(rig.heard_texts(), ["what is the weather"], "'stop' is not a message");
    assert_eq!(rig.record.prompts.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn stop_while_speaking_cuts_the_reply_and_ends() {
    let mut rig = Rig::start(vec![long_reply()], &["what is the weather"]).await;
    rig.talk();
    rig.next_play().await;
    rig.send(VoiceInput::Stop);
    // Everything up to the end, and then the output closes.
    while let Some(output) = rig.next().await {
        rig.seen.push(output);
    }

    assert_eq!(rig.record.cancels.load(Ordering::SeqCst), 1);
    assert_eq!(rig.count(|o| matches!(o, VoiceOutput::Clear)), 1);
    assert_eq!(*rig.record.cuts.lock().unwrap(), [("m1".to_string(), String::new())]);
    let order: Vec<&str> = rig
        .seen
        .iter()
        .filter_map(|o| match o {
            VoiceOutput::Clear => Some("clear"),
            VoiceOutput::Event(VoiceEvent::ReplyCut { .. }) => Some("cut"),
            VoiceOutput::Event(VoiceEvent::Ended { error: None }) => Some("ended"),
            _ => None,
        })
        .collect();
    assert_eq!(order, ["clear", "cut", "ended"]);
}

#[tokio::test]
async fn a_closed_input_is_a_stop() {
    let mut rig = Rig::start(Vec::new(), &[]).await;
    let VoiceLink { input, output } = rig.link;
    drop(input);
    rig.link = VoiceLink { input: tokio::sync::mpsc::unbounded_channel().0, output };
    let at =
        rig.until("the end", |o| matches!(o, VoiceOutput::Event(VoiceEvent::Ended { .. }))).await;
    assert!(matches!(&rig.seen[at], VoiceOutput::Event(VoiceEvent::Ended { error: None })));
    assert!(rig.next().await.is_none(), "the output closes after Ended");
}

#[tokio::test]
async fn a_failed_turn_is_reported_and_apologised_for() {
    let failing = Script {
        events: vec![started("m1"), AgentEvent::Failed { message: "boom".to_string() }],
        hang: false,
        finish: None,
        error: Some("boom"),
    };
    let mut rig = Rig::start(vec![failing], &["do something"]).await;
    rig.talk();
    rig.play_out().await;

    let troubles: Vec<_> = rig
        .events()
        .into_iter()
        .filter_map(|e| match e {
            VoiceEvent::Trouble { message } => Some(message.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(troubles, ["boom"], "once, though it failed twice over");
    assert_eq!(rig.said(), [SORRY]);
}

#[tokio::test]
async fn the_assistant_ends_the_conversation_once_its_goodbye_is_heard() {
    let mut rig = Rig::start(vec![goodbye("m1", "Talk soon.")], &["that's it"]).await;
    rig.talk();
    let utterance = rig.next_play().await;
    assert_eq!(rig.said(), ["Talk soon."], "no tool phrase before a goodbye");
    // Still there while it is being said.
    tokio::time::sleep(Duration::from_millis(50)).await;
    while let Ok(output) = rig.link.output.try_recv() {
        let ended = matches!(output, VoiceOutput::Event(VoiceEvent::Ended { .. }));
        assert!(!ended, "it does not end before the goodbye has played");
        rig.seen.push(output);
    }
    rig.send(VoiceInput::Played { utterance });
    let at =
        rig.until("the end", |o| matches!(o, VoiceOutput::Event(VoiceEvent::Ended { .. }))).await;
    assert!(matches!(&rig.seen[at], VoiceOutput::Event(VoiceEvent::Ended { error: None })));
    assert!(rig.next().await.is_none(), "the output closes after Ended");
    assert!(rig.record.cuts.lock().unwrap().is_empty(), "all of the goodbye was heard");
}

#[tokio::test]
async fn talking_just_after_the_goodbye_is_still_heard() {
    let mut rig = Rig::start(
        vec![goodbye("m1", "Talk soon."), short_reply("m2", "Sure.")],
        &["that's it", "oh, one more thing"],
    )
    .await;
    rig.talk();
    let utterance = rig.next_play().await;
    rig.send(VoiceInput::Played { utterance });
    // Within the moment the goodbye is given to leave the speaker.
    rig.talk();
    rig.until("the new words", |o| {
        matches!(o, VoiceOutput::Event(VoiceEvent::Heard { text }) if text == "oh, one more thing")
    })
    .await;
    rig.play_out().await;
    let ended = rig.count(|o| matches!(o, VoiceOutput::Event(VoiceEvent::Ended { .. })));
    assert_eq!(ended, 0, "the session goes on");
}

#[tokio::test]
async fn speaking_over_the_goodbye_carries_the_conversation_on() {
    let mut rig = Rig::start(
        vec![goodbye("m1", &format!("{FIRST} {SECOND}")), short_reply("m2", "Sure.")],
        &["that's it", "actually one more thing"],
    )
    .await;
    rig.talk();
    rig.next_play().await;
    // Talked over: the goodbye is cut, and a new turn takes it back.
    rig.talk();
    rig.until("the new words", |o| {
        matches!(o, VoiceOutput::Event(VoiceEvent::Heard { text }) if text == "actually one more thing")
    })
    .await;
    rig.play_out().await;
    assert_eq!(rig.heard_texts(), ["that's it", "actually one more thing"]);
    assert_eq!(
        rig.count(|o| matches!(o, VoiceOutput::Event(VoiceEvent::Ended { .. }))),
        0,
        "the session goes on"
    );
}

#[tokio::test]
async fn muted_audio_is_not_listened_to() {
    let mut rig = Rig::start(Vec::new(), &["hello"]).await;
    rig.send(VoiceInput::Muted(true));
    rig.talk();
    // Nothing was detected, so nothing happens; unmuted, it does.
    rig.send(VoiceInput::Muted(false));
    rig.talk();
    rig.until("the words", |o| matches!(o, VoiceOutput::Event(VoiceEvent::Heard { .. }))).await;
    assert_eq!(rig.heard_texts(), ["hello"]);
    let heard = rig.states().iter().filter(|s| **s == VoiceState::Hearing).count();
    assert_eq!(heard, 1, "only the unmuted speech was heard");
}

#[tokio::test]
async fn a_microphone_taken_by_a_call_holds_the_conversation_until_it_is_back() {
    let mut rig = Rig::start(Vec::new(), &["hello"]).await;
    rig.send(VoiceInput::Interrupted(true));
    rig.until("the hold", |o| matches!(o, VoiceOutput::Pause)).await;
    rig.until("the state", |o| {
        matches!(o, VoiceOutput::Event(VoiceEvent::State { state: VoiceState::Interrupted }))
    })
    .await;
    // Whatever the call's line sends is nobody talking to us.
    rig.talk();
    rig.send(VoiceInput::Interrupted(false));
    rig.until("the hold let go", |o| matches!(o, VoiceOutput::Resume)).await;
    rig.talk();
    rig.until("the words", |o| matches!(o, VoiceOutput::Event(VoiceEvent::Heard { .. }))).await;
    assert_eq!(rig.heard_texts(), ["hello"]);
    let heard = rig.states().iter().filter(|s| **s == VoiceState::Hearing).count();
    assert_eq!(heard, 1, "only what was said after the call was heard");
}

#[test]
fn a_reply_with_a_tail_still_held_has_unheard_words() {
    let mut turn = TurnState::new(1, Heard::default());
    assert!(!turn.unheard(), "nothing said, nothing missed");
    turn.reply_total = 2;
    turn.reply_played = 2;
    turn.flushed = true;
    assert!(!turn.unheard(), "all of it played");
    turn.reply_played = 1;
    assert!(turn.unheard());
}

/// The thread opened a reply when the words were heard, and has to be told
/// how it ended even if the turn never began.
#[tokio::test]
async fn a_turn_that_fails_before_it_starts_still_ends_on_screen() {
    let failing = Script { events: Vec::new(), hang: false, finish: None, error: Some("no key") };
    let mut rig = Rig::start(vec![failing], &["what is the weather"]).await;
    rig.talk();
    rig.until("the failure", |o| {
        matches!(o, VoiceOutput::Event(VoiceEvent::Agent { event: AgentEvent::Failed { .. } }))
    })
    .await;
}

#[tokio::test]
async fn words_heard_before_the_session_are_its_first_turn() {
    let mut rig = Rig::start(vec![short_reply("m1", FIRST)], &[]).await;
    // What the wake word's listener heard after the name.
    rig.send(VoiceInput::Spoken("  type I won't be available tomorrow ".into()));
    rig.play_out().await;
    assert_eq!(*rig.record.prompts.lock().unwrap(), ["type I won't be available tomorrow"]);
    assert_eq!(rig.heard_texts(), ["type I won't be available tomorrow"]);
    // Nothing of ours was playing: their own words, which may approve.
    assert_eq!(*rig.record.clear.lock().unwrap(), [true]);
    assert_eq!(rig.said(), [FIRST]);
    // Nothing to say starts nothing.
    rig.send(VoiceInput::Spoken("   ".into()));
    tokio::time::sleep(Duration::from_millis(50)).await;
    rig.drain();
    assert_eq!(rig.record.prompts.lock().unwrap().len(), 1);
}

// ---- whether what was said may approve what it asks -----------------------

#[tokio::test]
async fn a_turn_is_told_how_sure_the_recogniser_was_of_its_words() {
    let heard = |text: &str, confidence| HeardWords { text: text.into(), confidence };
    let mut rig = Rig::start_hearing(
        vec![
            short_reply("m1", "Added."),
            short_reply("m2", "Added too."),
            short_reply("m3", "Nothing."),
        ],
        vec![heard("add milk to the list", Some(0.82)), heard("and eggs", None)],
        QUIET,
    )
    .await;
    rig.talk();
    rig.play_out().await;
    rig.talk();
    rig.play_out().await;
    // Words heard before the session opened come with no figure.
    rig.send(VoiceInput::Spoken("what is on today".into()));
    eventually("the third turn", {
        let record = rig.record.clone();
        move || record.confidence.lock().unwrap().len() == 3
    })
    .await;
    assert_eq!(
        *rig.record.prompts.lock().unwrap(),
        ["add milk to the list", "and eggs", "what is on today"]
    );
    assert_eq!(*rig.record.confidence.lock().unwrap(), [Some(0.82), None, None]);
    // And it is said only while a turn is being started.
    assert_eq!(spoken_confidence(), None);
}

#[tokio::test]
async fn words_said_over_a_reply_take_their_figure_to_the_turn_they_begin() {
    let heard = |text: &str, confidence| HeardWords { text: text.into(), confidence };
    let mut rig = Rig::start_hearing(
        vec![long_reply(), short_reply("m2", "Done.")],
        vec![heard("what is the weather", Some(0.9)), heard("tell me about tomorrow", Some(0.4))],
        QUIET,
    )
    .await;
    rig.talk();
    rig.next_play().await;
    // Held while the first turn is stopped, then begun.
    rig.talk();
    eventually("the second turn", {
        let record = rig.record.clone();
        move || record.confidence.lock().unwrap().len() == 2
    })
    .await;
    assert_eq!(*rig.record.confidence.lock().unwrap(), [Some(0.9), Some(0.4)]);
    // However sure the recogniser was, words begun over the reply may
    // still be its echo: the figure changes nothing about that.
    assert_eq!(*rig.record.clear.lock().unwrap(), [true, false]);
}

#[test]
fn the_figure_is_put_back_after_the_call_that_starts_a_turn() {
    assert_eq!(spoken_confidence(), None);
    let inside = with_spoken_confidence(Some(0.3), spoken_confidence);
    assert_eq!(inside, Some(0.3));
    assert_eq!(spoken_confidence(), None);
    // Even when the call panics.
    let caught = std::panic::catch_unwind(|| {
        with_spoken_confidence(Some(0.6), || panic!("the assistant blew up"))
    });
    assert!(caught.is_err());
    assert_eq!(spoken_confidence(), None);
}

#[tokio::test]
async fn words_begun_over_the_assistant_may_not_approve_what_they_ask() {
    let mut rig = Rig::start(
        vec![long_reply(), short_reply("m2", "Done.")],
        &["what is the weather", "delete the dentist task"],
    )
    .await;
    rig.talk();
    rig.next_play().await;
    // Said over the reply: it could be the reply coming back.
    rig.talk();
    eventually("the second turn", {
        let record = rig.record.clone();
        move || record.clear.lock().unwrap().len() == 2
    })
    .await;
    assert_eq!(*rig.record.clear.lock().unwrap(), [true, false]);
}
