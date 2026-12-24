//! Dictation.

use super::*;
use crate::voice::session::dictation::SORRY_TYPING;

#[tokio::test]
async fn words_not_made_out_while_dictating_are_not_apologised_for() {
    let mut rig = dictating(&[FAILS_TO_HEAR, "stop dictating"], Vec::new()).await;
    rig.talk();
    rig.until("the trouble", |o| matches!(o, VoiceOutput::Event(VoiceEvent::Trouble { .. }))).await;
    rig.talk();
    rig.until("the end of the dictation", is_dictation_over).await;
    assert!(!rig.said().iter().any(|s| s == MISHEARD), "{:?}", rig.said());
    stop_and_drain(&mut rig).await;
}

// ---- dictation ------------------------------------------------------------------------

/// A session in the middle of a dictation: its first turn handed the
/// microphone over, and said "Go ahead." Then `more` is heard in turn, and
/// the assistant's `scripts` are for the turns after it.
async fn dictating(more: &[&str], scripts: Vec<Script>) -> Rig {
    let mut heard = vec!["take this down"];
    heard.extend(more);
    let mut all = vec![short_reply("m1", "Go ahead.")];
    all.extend(scripts);
    let mut rig = Rig::start(all, &heard).await;
    rig.record.dictate.store(true, Ordering::SeqCst);
    rig.talk();
    rig.play_out().await;
    rig
}

fn typed(rig: &Rig) -> Vec<String> {
    rig.record.typed.lock().unwrap().clone()
}

/// Each dictation begun (true) and ended (false), in order.
fn dictations(rig: &Rig) -> Vec<bool> {
    rig.events()
        .into_iter()
        .filter_map(|e| match e {
            VoiceEvent::Dictation { active } => Some(*active),
            _ => None,
        })
        .collect()
}

fn is_dictation_over(output: &VoiceOutput) -> bool {
    matches!(output, VoiceOutput::Event(VoiceEvent::Dictation { active: false }))
}

#[tokio::test]
async fn a_turn_that_hands_over_the_microphone_begins_a_dictation_that_types_what_is_said() {
    let mut rig =
        dictating(&["Dear Bob.", "I won't be in, um, tomorrow.", "stop dictating"], Vec::new())
            .await;
    assert_eq!(dictations(&rig), [true]);
    for _ in 0..3 {
        rig.talk();
    }
    rig.until("the end of the dictation", is_dictation_over).await;

    // In order, each as the one before it left the line.
    assert_eq!(typed(&rig), ["Dear Bob.", " I won't be in, tomorrow."]);
    let told: Vec<&str> = rig
        .events()
        .into_iter()
        .filter_map(|e| match e {
            VoiceEvent::Typed { text } => Some(text.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(told, ["Dear Bob.", " I won't be in, tomorrow."]);
    assert_eq!(dictations(&rig), [true, false]);
    // No turn began for any of it, "stop dictating" included, and nothing
    // was announced as theirs.
    assert_eq!(*rig.record.prompts.lock().unwrap(), ["take this down"]);
    assert_eq!(rig.heard_texts(), ["take this down"]);
    eventually("it says it is typed", || said_for(&rig, Errand::Typed)).await;
    assert_eq!(rig.count(|o| matches!(o, VoiceOutput::Event(VoiceEvent::Ended { .. }))), 0);
}

#[tokio::test]
async fn a_spoken_new_paragraph_is_typed_as_a_blank_line_and_the_next_words_begin_it() {
    let mut rig = dictating(
        &[
            "First point. New paragraph. Second point.",
            "New paragraph.",
            "third point",
            "that's all",
        ],
        Vec::new(),
    )
    .await;
    for _ in 0..4 {
        rig.talk();
    }
    rig.until("the end of the dictation", is_dictation_over).await;
    assert_eq!(typed(&rig), ["First point.\n\nSecond point.", "\n\n", "Third point"]);
    // "That's all" ended the dictation, not the conversation.
    assert_eq!(rig.count(|o| matches!(o, VoiceOutput::Event(VoiceEvent::Ended { .. }))), 0);
    eventually("it says it is typed", || said_for(&rig, Errand::Typed)).await;
}

#[tokio::test]
async fn once_it_is_over_what_is_said_is_a_turn_again() {
    let mut rig = dictating(
        &["Dear Bob.", "stop dictating", "what time is it"],
        vec![short_reply("m2", "It is noon.")],
    )
    .await;
    rig.talk();
    rig.talk();
    rig.until("the end of the dictation", is_dictation_over).await;
    rig.talk();
    rig.until("the new turn", |o| {
        matches!(o, VoiceOutput::Event(VoiceEvent::Heard { text }) if text == "what time is it")
    })
    .await;
    assert_eq!(*rig.record.prompts.lock().unwrap(), ["take this down", "what time is it"]);
    assert_eq!(typed(&rig), ["Dear Bob."]);
}

#[tokio::test]
async fn what_was_said_before_stop_dictating_is_typed_before_it_is_over() {
    let mut rig = dictating(&["Dear Bob.", "I will be late.", "stop dictating"], Vec::new()).await;
    // Slow enough that the last is said while the first is still going in.
    *rig.record.type_takes.lock().unwrap() = Some(Duration::from_millis(150));
    for _ in 0..3 {
        rig.talk();
    }
    rig.until("the end of the dictation", is_dictation_over).await;
    assert_eq!(typed(&rig), ["Dear Bob.", " I will be late."]);
    // Both were told before it ended, and "typed" came after.
    let order: Vec<&str> = rig
        .events()
        .into_iter()
        .filter_map(|e| match e {
            VoiceEvent::Typed { .. } => Some("typed"),
            VoiceEvent::Dictation { active: false } => Some("over"),
            _ => None,
        })
        .collect();
    assert_eq!(order, ["typed", "typed", "over"]);
}

#[tokio::test]
async fn typing_that_fails_ends_the_dictation_and_says_so() {
    let mut rig = dictating(
        &["Dear Bob.", "more words", "what time is it"],
        vec![short_reply("m2", "It is noon.")],
    )
    .await;
    *rig.record.type_fails.lock().unwrap() = Some("There is nothing to type into.".into());
    // Slow enough that the next is said before this one has failed.
    *rig.record.type_takes.lock().unwrap() = Some(Duration::from_millis(150));
    rig.talk();
    rig.talk();
    rig.until("the end of the dictation", is_dictation_over).await;
    let troubles: Vec<_> = rig
        .events()
        .into_iter()
        .filter_map(|e| match e {
            VoiceEvent::Trouble { message } => Some(message.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(troubles, ["There is nothing to type into."]);
    eventually("it says sorry", || rig.said().iter().any(|s| s == SORRY_TYPING)).await;
    // What was waiting behind it was dropped, and nothing was told as typed.
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(typed(&rig), ["Dear Bob."]);
    assert_eq!(rig.count(|o| matches!(o, VoiceOutput::Event(VoiceEvent::Typed { .. }))), 0);
    // And what is said after it is a turn.
    rig.talk();
    rig.until("the new turn", |o| {
        matches!(o, VoiceOutput::Event(VoiceEvent::Heard { text }) if text == "what time is it")
    })
    .await;
    assert_eq!(*rig.record.prompts.lock().unwrap(), ["take this down", "what time is it"]);
}

#[tokio::test]
async fn the_assistants_own_go_ahead_coming_back_is_not_typed() {
    let mut rig = Rig::start(
        vec![short_reply("m1", "Go ahead.")],
        &["take this down", "go ahead", "Dear Bob.", "stop dictating"],
    )
    .await;
    rig.record.dictate.store(true, Ordering::SeqCst);
    rig.talk();
    let go_ahead = rig.next_play().await;
    tokio::time::sleep(Duration::from_millis(50)).await;
    // Heard while it is still playing: it is the speaker, not the person.
    rig.begin();
    rig.until("the pause", |o| matches!(o, VoiceOutput::Pause)).await;
    rig.end();
    rig.until("the resume", |o| matches!(o, VoiceOutput::Resume)).await;
    rig.send(VoiceInput::Played { utterance: go_ahead });
    rig.talk();
    rig.talk();
    rig.until("the end of the dictation", is_dictation_over).await;
    assert_eq!(typed(&rig), ["Dear Bob."]);
}

#[tokio::test]
async fn an_answer_a_moment_after_the_reply_is_a_turn_and_not_its_echo() {
    let mut rig = Rig::start(
        vec![
            short_reply("m1", "Want it on Thursday or Friday?"),
            short_reply("m2", "Yes, I can do that. Is there anything else?"),
            short_reply("m3", "Sure."),
        ],
        &["book the dentist", "Friday", "yes"],
    )
    .await;
    // Each said straight after the reply, inside the end of it, and made
    // of words the reply had in it.
    rig.talk();
    rig.play_out().await;
    rig.talk();
    rig.play_out().await;
    rig.talk();
    rig.play_out().await;
    assert_eq!(*rig.record.prompts.lock().unwrap(), ["book the dentist", "Friday", "yes"]);
}

#[tokio::test]
async fn the_dictation_tool_is_not_given_a_filler_phrase() {
    let script = Script {
        events: vec![
            started("m1"),
            preparing("c1", crate::voice::DICTATE_TOOL),
            AgentEvent::ToolStarted {
                call_id: "c1".into(),
                name: crate::voice::DICTATE_TOOL.into(),
                arguments: serde_json::json!({}),
            },
            delta("Go ahead."),
        ],
        hang: false,
        finish: Some("m1"),
        error: None,
    };
    let mut rig = Rig::start(vec![script], &["take this down"]).await;
    rig.record.dictate.store(true, Ordering::SeqCst);
    rig.talk();
    rig.play_out().await;
    assert_eq!(rig.said(), ["Go ahead."], "no \"Okay, one sec.\" in front of it");
    assert_eq!(dictations(&rig), [true]);
}

#[tokio::test]
async fn a_goodbye_after_stopping_a_dictation_waits_for_what_is_still_being_typed() {
    let mut rig = dictating(&["Dear Bob.", "stop dictating", "bye"], Vec::new()).await;
    // Longer than the goodbye is given to leave the speaker.
    *rig.record.type_takes.lock().unwrap() = Some(GOODBYE_TAIL + Duration::from_secs(1));
    for _ in 0..3 {
        rig.talk();
    }
    let goodbye = rig.next_play().await;
    rig.send(VoiceInput::Played { utterance: goodbye });
    rig.until("the end", |o| matches!(o, VoiceOutput::Event(VoiceEvent::Ended { .. }))).await;
    // Typed before it ended, not dropped by it.
    assert_eq!(typed(&rig), ["Dear Bob."]);
    let order: Vec<&str> = rig
        .events()
        .into_iter()
        .filter_map(|e| match e {
            VoiceEvent::Typed { .. } => Some("typed"),
            VoiceEvent::Dictation { active: false } => Some("over"),
            VoiceEvent::Ended { .. } => Some("ended"),
            _ => None,
        })
        .collect();
    assert_eq!(order, ["typed", "over", "ended"]);
}

#[tokio::test]
async fn that_is_all_and_goodbye_in_one_ends_the_dictation_and_the_conversation() {
    let mut rig = dictating(&["Dear Bob.", "That's all, bye."], Vec::new()).await;
    rig.talk();
    rig.talk();
    rig.until("the end of the dictation", is_dictation_over).await;
    let goodbye = rig.next_play().await;
    assert_eq!(typed(&rig), ["Dear Bob."]);
    assert!(said_for(&rig, Errand::Goodbye), "{:?}", rig.said());
    assert!(!said_for(&rig, Errand::Typed), "{:?}", rig.said());
    rig.send(VoiceInput::Played { utterance: goodbye });
    rig.until("the end", |o| matches!(o, VoiceOutput::Event(VoiceEvent::Ended { .. }))).await;
    assert_eq!(*rig.record.prompts.lock().unwrap(), ["take this down"]);
}

#[tokio::test]
async fn a_plain_goodbye_after_the_name_is_not_put_to_the_model() {
    let mut rig = Rig::start(vec![short_reply("m1", "Sure.")], &[]).await;
    rig.send(VoiceInput::Spoken("that's all, bye".into()));
    let goodbye = rig.next_play().await;
    assert!(said_for(&rig, Errand::Goodbye), "{:?}", rig.said());
    rig.send(VoiceInput::Played { utterance: goodbye });
    rig.until("the end", |o| matches!(o, VoiceOutput::Event(VoiceEvent::Ended { .. }))).await;
    assert!(rig.record.prompts.lock().unwrap().is_empty(), "no turn was run");
    assert!(rig.heard_texts().is_empty());
}

#[tokio::test]
async fn a_filler_after_the_name_is_nothing() {
    let mut rig = Rig::start(vec![short_reply("m1", "Sure.")], &[]).await;
    rig.send(VoiceInput::Spoken("um".into()));
    rig.send(VoiceInput::Spoken("Hmm...".into()));
    tokio::time::sleep(Duration::from_millis(100)).await;
    rig.drain();
    assert!(rig.record.prompts.lock().unwrap().is_empty());
    assert!(rig.heard_texts().is_empty());
    // And a real one still is the first turn.
    rig.send(VoiceInput::Spoken("what time is it".into()));
    rig.play_out().await;
    assert_eq!(*rig.record.prompts.lock().unwrap(), ["what time is it"]);
}

#[tokio::test]
async fn saying_goodbye_in_the_middle_of_a_dictation_types_what_came_first_and_ends() {
    let mut rig = dictating(&["Dear Bob.", "bye"], Vec::new()).await;
    rig.talk();
    rig.talk();
    rig.until("the end of the dictation", is_dictation_over).await;
    let goodbye = rig.next_play().await;
    assert_eq!(typed(&rig), ["Dear Bob."]);
    assert!(said_for(&rig, Errand::Goodbye), "{:?}", rig.said());
    assert!(!said_for(&rig, Errand::Typed), "{:?}", rig.said());
    rig.send(VoiceInput::Played { utterance: goodbye });
    rig.until("the end", |o| matches!(o, VoiceOutput::Event(VoiceEvent::Ended { .. }))).await;
    assert_eq!(*rig.record.prompts.lock().unwrap(), ["take this down"]);
}

#[tokio::test]
async fn words_from_before_the_session_are_dictated_too() {
    let rig = dictating(&[], Vec::new()).await;
    rig.send(VoiceInput::Spoken("Dear Bob.".into()));
    eventually("it is typed", || typed(&rig) == ["Dear Bob."]).await;
    assert_eq!(*rig.record.prompts.lock().unwrap(), ["take this down"], "no turn began");
}

#[tokio::test]
async fn nothing_is_said_over_a_dictation() {
    let mut rig = dictating(&["stop dictating"], Vec::new()).await;
    rig.send(VoiceInput::Update(BUILD.into()));
    tokio::time::sleep(ECHO_TAIL + Duration::from_millis(300)).await;
    rig.drain();
    assert_eq!(rig.said(), ["Go ahead."], "the update waits");
    // Once it is over, it is said, after what says it is.
    rig.talk();
    let typed_phrase = rig.next_play().await;
    rig.send(VoiceInput::Played { utterance: typed_phrase });
    tokio::time::sleep(ECHO_TAIL + Duration::from_millis(300)).await;
    eventually("the update", || rig.said().iter().any(|s| s == BUILD)).await;
}

#[tokio::test]
async fn a_dictation_the_session_ends_in_the_middle_of_is_over_before_it_is() {
    let mut rig = dictating(&[], Vec::new()).await;
    rig.send(VoiceInput::Stop);
    while let Some(output) = rig.next().await {
        rig.seen.push(output);
    }
    let order: Vec<&str> = rig
        .events()
        .into_iter()
        .filter_map(|e| match e {
            VoiceEvent::Dictation { active: true } => Some("begun"),
            VoiceEvent::Dictation { active: false } => Some("over"),
            VoiceEvent::Ended { .. } => Some("ended"),
            _ => None,
        })
        .collect();
    assert_eq!(order, ["begun", "over", "ended"]);
}

#[tokio::test]
async fn a_turn_talked_over_does_not_begin_a_dictation() {
    let reply = Script {
        events: vec![started("m1"), delta("Go ahead, I'm listening. And on the")],
        hang: true,
        finish: Some("m1"),
        error: None,
    };
    let mut rig =
        Rig::start(vec![reply, short_reply("m2", "Sure.")], &["take this down", "stop"]).await;
    rig.record.dictate.store(true, Ordering::SeqCst);
    rig.talk();
    rig.next_play().await;
    rig.talk();
    rig.until("the cut", |o| matches!(o, VoiceOutput::Event(VoiceEvent::ReplyCut { .. }))).await;
    rig.until("listening", |o| is_state(o, VoiceState::Listening)).await;
    assert!(dictations(&rig).is_empty(), "{:?}", dictations(&rig));
}
