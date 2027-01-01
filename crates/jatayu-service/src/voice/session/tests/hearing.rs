//! What is made of the words heard: echoes, goodbyes and what is not meant.

use super::*;
use crate::voice::session::asking::ANSWER_GRACE;

#[tokio::test]
async fn a_barge_in_that_was_only_an_echo_resumes() {
    let mut rig = Rig::start(vec![long_reply()], &["what is the weather", FIRST]).await;
    rig.talk();
    rig.next_play().await;
    // Something that is the assistant's own sentence comes back.
    rig.begin();
    rig.until("the pause", |o| matches!(o, VoiceOutput::Pause)).await;
    rig.end();
    rig.until("the resume", |o| matches!(o, VoiceOutput::Resume)).await;

    assert_eq!(rig.record.cancels.load(Ordering::SeqCst), 0, "the turn went on");
    assert_eq!(rig.count(|o| matches!(o, VoiceOutput::Clear)), 0);
    assert_eq!(rig.heard_texts(), ["what is the weather"], "nothing new was announced");
}

/// Waiting to see whether more follows is for somebody who is saying
/// something: a cough or an "um" is over at the first pause after it.
#[tokio::test]
async fn an_um_over_a_reply_holds_it_up_only_until_the_first_pause() {
    for murmur in ["um", "mm-hmm", FIRST] {
        let mut rig = Rig::start(vec![long_reply()], &["what is the weather", murmur]).await;
        rig.talk();
        rig.next_play().await;
        rig.begin();
        rig.until("the pause", |o| matches!(o, VoiceOutput::Pause)).await;
        rig.pause_as_if_done();
        // They are never said to have stopped.
        rig.until("the resume", |o| matches!(o, VoiceOutput::Resume)).await;
        assert_eq!(rig.record.cancels.load(Ordering::SeqCst), 0, "{murmur}: the turn went on");
        assert_eq!(rig.heard_texts(), ["what is the weather"], "{murmur}");
        stop_and_drain(&mut rig).await;
    }
}

/// Somebody who begins with the reply's own words has more to say about them.
#[tokio::test]
async fn words_of_the_reply_that_sound_unfinished_are_waited_on() {
    let begins = "The weather today is sunny";
    let all = "The weather today is sunny but tell me about next week instead please";
    let mut rig = Rig::start(vec![long_reply()], &["what is the weather", begins, all]).await;
    rig.talk();
    rig.next_play().await;
    rig.begin();
    rig.until("the pause", |o| matches!(o, VoiceOutput::Pause)).await;
    rig.pause();
    tokio::time::sleep(Duration::from_millis(100)).await;
    rig.drain();
    assert_eq!(rig.count(|o| matches!(o, VoiceOutput::Resume)), 0);
    rig.end();
    eventually("the turn is stopped", || rig.record.cancels.load(Ordering::SeqCst) == 1).await;
    stop_and_drain(&mut rig).await;
}

#[tokio::test]
async fn words_over_a_reply_are_waited_for_at_a_pause() {
    for words in ["stop", "no the other one"] {
        let mut rig = Rig::start(vec![long_reply()], &["what is the weather", words, words]).await;
        rig.talk();
        rig.next_play().await;
        rig.begin();
        rig.until("the pause", |o| matches!(o, VoiceOutput::Pause)).await;
        rig.pause();
        tokio::time::sleep(Duration::from_millis(100)).await;
        rig.drain();
        assert_eq!(rig.count(|o| matches!(o, VoiceOutput::Resume)), 0, "{words}");
        rig.end();
        eventually("the turn is stopped", || rig.record.cancels.load(Ordering::SeqCst) == 1).await;
        stop_and_drain(&mut rig).await;
    }
}

/// With nothing held up, "um" is how a question begins.
#[tokio::test]
async fn an_um_while_only_listening_is_waited_on() {
    let mut rig =
        Rig::start(vec![short_reply("m1", FIRST)], &["um", "um what is the weather"]).await;
    rig.begin();
    rig.pause();
    tokio::time::sleep(Duration::from_millis(100)).await;
    rig.end();
    rig.play_out().await;
    assert_eq!(rig.heard_texts(), ["um what is the weather"]);
}

#[tokio::test]
async fn words_that_could_not_be_made_out_are_said_to_be_once_in_a_while() {
    let mut rig = Rig::start(Vec::new(), &[FAILS_TO_HEAR, FAILS_TO_HEAR]).await;
    rig.talk();
    let sorry = rig.next_play().await;
    assert_eq!(rig.said(), [MISHEARD]);
    rig.send(VoiceInput::Played { utterance: sorry });
    rig.until("listening", |o| is_state(o, VoiceState::Listening)).await;
    // A recogniser that has broken fails again: once is enough.
    rig.talk();
    rig.until("the trouble", |o| matches!(o, VoiceOutput::Event(VoiceEvent::Trouble { .. }))).await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    rig.drain();
    assert_eq!(rig.said(), [MISHEARD]);
    assert!(rig.record.prompts.lock().unwrap().is_empty(), "no turn begins on nothing");
}

/// Played means handed to the device, so the last words of a reply can come
/// back after it, and must not become the next question.
#[tokio::test]
async fn the_tail_of_a_reply_is_not_taken_for_the_person() {
    let mut rig = Rig::start(vec![short_reply("m1", FIRST)], &["what is the weather", FIRST]).await;
    rig.talk();
    rig.play_out().await;
    rig.talk();
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(*rig.record.prompts.lock().unwrap(), ["what is the weather"]);
}

// ---- a plain goodbye, said --------------------------------------------------

#[tokio::test]
async fn a_plain_goodbye_over_a_reply_stops_it_and_ends_the_conversation() {
    let mut rig =
        Rig::start(vec![long_reply()], &["what is the weather", "okay, that's all, thanks"]).await;
    rig.talk();
    rig.next_play().await;
    // Said over the reply: it is stopped exactly as a stop word stops it.
    rig.talk();
    rig.until("the clear", |o| matches!(o, VoiceOutput::Clear)).await;
    let goodbye = rig.next_play().await;
    assert_eq!(rig.record.cancels.load(Ordering::SeqCst), 1);
    eventually("the stored reply is cut to nothing", || {
        *rig.record.cuts.lock().unwrap() == [("m1".to_string(), String::new())]
    })
    .await;
    // The session's own goodbye, not the model's: no turn was run for it.
    assert!(said_for(&rig, Errand::Goodbye), "{:?}", rig.said());
    assert_eq!(*rig.record.prompts.lock().unwrap(), ["what is the weather"]);
    assert_eq!(rig.heard_texts(), ["what is the weather"], "it is nobody's message");
    // Once it has been heard, it ends.
    tokio::time::sleep(Duration::from_millis(50)).await;
    rig.drain();
    assert_eq!(rig.count(|o| matches!(o, VoiceOutput::Event(VoiceEvent::Ended { .. }))), 0);
    rig.send(VoiceInput::Played { utterance: goodbye });
    let at =
        rig.until("the end", |o| matches!(o, VoiceOutput::Event(VoiceEvent::Ended { .. }))).await;
    assert!(matches!(&rig.seen[at], VoiceOutput::Event(VoiceEvent::Ended { error: None })));
    assert_eq!(rig.record.prompts.lock().unwrap().len(), 1, "nothing began a turn");
}

#[tokio::test]
async fn a_plain_goodbye_while_idle_ends_the_conversation_without_asking_the_model() {
    let mut rig = Rig::start(
        vec![short_reply("m1", FIRST)],
        &["what is the weather", "I don't have anything else"],
    )
    .await;
    rig.talk();
    rig.play_out().await;
    rig.talk();
    let goodbye = rig.next_play().await;
    assert!(said_for(&rig, Errand::Goodbye), "{:?}", rig.said());
    rig.send(VoiceInput::Played { utterance: goodbye });
    rig.until("the end", |o| matches!(o, VoiceOutput::Event(VoiceEvent::Ended { .. }))).await;
    assert_eq!(*rig.record.prompts.lock().unwrap(), ["what is the weather"]);
    assert_eq!(rig.heard_texts(), ["what is the weather"]);
    assert_eq!(rig.record.cancels.load(Ordering::SeqCst), 0, "nothing was running");
}

#[tokio::test]
async fn a_goodbye_said_to_a_spoken_question_ends_the_conversation_and_approves_nothing() {
    let mut rig = Rig::start(
        vec![confirmation("fetch", "https://news.example.org/a/long/path")],
        &["open the news", "that's all"],
    )
    .await;
    rig.talk();
    let question = rig.next_play().await;
    rig.send(VoiceInput::Played { utterance: question });
    rig.until("asking", |o| is_state(o, VoiceState::Asking)).await;
    rig.talk();
    let goodbye = rig.next_play().await;
    assert!(said_for(&rig, Errand::Goodbye), "{:?}", rig.said());
    rig.send(VoiceInput::Played { utterance: goodbye });
    rig.until("the end", |o| matches!(o, VoiceOutput::Event(VoiceEvent::Ended { .. }))).await;
    assert!(
        rig.answers().iter().all(|(_, answer)| *answer != ConfirmAnswer::Confirm),
        "a goodbye is not a yes: {:?}",
        rig.answers()
    );
    assert_eq!(*rig.record.prompts.lock().unwrap(), ["open the news"]);
}

#[tokio::test]
async fn bare_thanks_and_a_that_is_it_are_left_to_the_model() {
    let mut rig = Rig::start(
        vec![short_reply("m1", FIRST), short_reply("m2", "Sure."), short_reply("m3", "Yes.")],
        &["what is the weather", "no thanks", "that's it"],
    )
    .await;
    rig.talk();
    rig.play_out().await;
    rig.talk();
    rig.play_out().await;
    rig.talk();
    rig.play_out().await;
    // Each was a turn, answered by the model, which has the question.
    assert_eq!(
        *rig.record.prompts.lock().unwrap(),
        ["what is the weather", "no thanks", "that's it"]
    );
    assert!(!said_for(&rig, Errand::Goodbye));
}

#[tokio::test]
async fn thanks_and_goodbyes_over_the_goodbye_do_not_carry_the_conversation_on() {
    let mut rig = Rig::start(
        vec![goodbye("m1", &format!("{FIRST} {SECOND}"))],
        &["that's it", "thanks", "bye"],
    )
    .await;
    rig.talk();
    rig.next_play().await;
    let last = rig.next_play().await;
    // The turn is over, and the conversation is ending.
    tokio::time::sleep(Duration::from_millis(50)).await;
    // Said back to it: heard, and let go. The goodbye goes on.
    rig.talk();
    rig.until("the resume", |o| matches!(o, VoiceOutput::Resume)).await;
    rig.talk();
    rig.until("the second resume", |o| matches!(o, VoiceOutput::Resume)).await;
    assert_eq!(rig.record.cancels.load(Ordering::SeqCst), 0);
    assert_eq!(rig.count(|o| matches!(o, VoiceOutput::Clear)), 0);
    assert_eq!(rig.heard_texts(), ["that's it"], "neither began a turn");
    rig.send(VoiceInput::Played { utterance: last });
    let at =
        rig.until("the end", |o| matches!(o, VoiceOutput::Event(VoiceEvent::Ended { .. }))).await;
    assert!(matches!(&rig.seen[at], VoiceOutput::Event(VoiceEvent::Ended { error: None })));
    assert_eq!(rig.record.prompts.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn a_goodbye_said_by_the_session_is_not_taken_back_by_thanks_either() {
    let mut rig = Rig::start(
        vec![short_reply("m1", FIRST)],
        &["what is the weather", "that's all", "thank you"],
    )
    .await;
    rig.talk();
    rig.play_out().await;
    rig.talk();
    let goodbye = rig.next_play().await;
    // "Thank you", back to the goodbye.
    rig.talk();
    tokio::time::sleep(Duration::from_millis(100)).await;
    rig.send(VoiceInput::Played { utterance: goodbye });
    rig.until("the end", |o| matches!(o, VoiceOutput::Event(VoiceEvent::Ended { .. }))).await;
    assert_eq!(*rig.record.prompts.lock().unwrap(), ["what is the weather"]);
}

// ---- what is not meant ------------------------------------------------------------

#[tokio::test]
async fn a_word_or_two_of_what_was_just_said_is_the_room_and_not_the_person() {
    let mut rig =
        Rig::start(vec![long_reply()], &["what is the weather", "quite warm", "town"]).await;
    rig.talk();
    rig.next_play().await;
    for _ in 0..2 {
        rig.begin();
        rig.until("the pause", |o| matches!(o, VoiceOutput::Pause)).await;
        rig.end();
        rig.until("the resume", |o| matches!(o, VoiceOutput::Resume)).await;
    }
    assert_eq!(rig.record.cancels.load(Ordering::SeqCst), 0, "the turn went on");
    assert_eq!(rig.count(|o| matches!(o, VoiceOutput::Clear)), 0);
    assert_eq!(rig.heard_texts(), ["what is the weather"]);
}

#[tokio::test]
async fn a_stop_word_the_reply_happens_to_contain_still_stops_it() {
    let reply = Script {
        events: vec![started("m1"), delta("Please wait while I check that for you. And on the")],
        hang: true,
        finish: Some("m1"),
        error: None,
    };
    let mut rig = Rig::start(vec![reply], &["what is the weather", "wait"]).await;
    rig.talk();
    rig.next_play().await;
    rig.talk();
    rig.until("the cut", |o| matches!(o, VoiceOutput::Event(VoiceEvent::ReplyCut { .. }))).await;
    assert_eq!(rig.record.cancels.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn a_word_that_is_not_the_assistants_is_a_barge_in_however_short() {
    let mut rig =
        Rig::start(vec![long_reply(), short_reply("m2", "Sure.")], &["what is the weather", "no"])
            .await;
    rig.talk();
    rig.next_play().await;
    rig.talk();
    rig.until(
        "the new turn",
        |o| matches!(o, VoiceOutput::Event(VoiceEvent::Heard { text }) if text == "no"),
    )
    .await;
    assert_eq!(rig.record.cancels.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn a_murmur_over_a_reply_lets_it_go_on() {
    let mut rig =
        Rig::start(vec![long_reply()], &["what is the weather", "Mm-hmm.", "Uh-huh."]).await;
    rig.talk();
    rig.next_play().await;
    for _ in 0..2 {
        rig.begin();
        rig.until("the pause", |o| matches!(o, VoiceOutput::Pause)).await;
        rig.end();
        rig.until("the resume", |o| matches!(o, VoiceOutput::Resume)).await;
    }
    assert_eq!(rig.record.cancels.load(Ordering::SeqCst), 0, "the reply went on");
    assert_eq!(rig.count(|o| matches!(o, VoiceOutput::Clear)), 0);
    assert_eq!(rig.heard_texts(), ["what is the weather"]);
}

#[tokio::test]
async fn a_yes_after_the_reply_is_an_answer_and_not_a_murmur() {
    let mut rig = Rig::start(
        vec![short_reply("m1", FIRST), short_reply("m2", "Sure.")],
        &["what is the weather", "yes"],
    )
    .await;
    rig.talk();
    rig.play_out().await;
    // Not over it, nor the end of it.
    tokio::time::sleep(ECHO_TAIL + Duration::from_millis(300)).await;
    rig.talk();
    rig.until(
        "the new turn",
        |o| matches!(o, VoiceOutput::Event(VoiceEvent::Heard { text }) if text == "yes"),
    )
    .await;
    assert_eq!(*rig.record.prompts.lock().unwrap(), ["what is the weather", "yes"]);
}

#[tokio::test]
async fn nothing_but_a_filler_is_nothing() {
    let mut rig =
        Rig::start(vec![short_reply("m1", "It is noon.")], &["Um.", "Hmm...", "what time is it"])
            .await;
    rig.talk();
    rig.talk();
    tokio::time::sleep(Duration::from_millis(100)).await;
    rig.drain();
    assert!(rig.record.prompts.lock().unwrap().is_empty());
    assert!(rig.heard_texts().is_empty());
    assert_eq!(rig.states().last(), Some(&VoiceState::Listening));
    // And what follows is heard as usual.
    rig.talk();
    rig.play_out().await;
    assert_eq!(rig.heard_texts(), ["what time is it"]);
}

#[tokio::test]
async fn a_filler_is_not_an_unclear_answer_to_a_question() {
    let mut rig =
        Rig::start(vec![confirmation("search", "best e-bike")], &["look up an e-bike", "um"]).await;
    rig.talk();
    let question = rig.next_play().await;
    rig.send(VoiceInput::Played { utterance: question });
    rig.until("asking", |o| is_state(o, VoiceState::Asking)).await;
    tokio::time::sleep(ANSWER_GRACE + Duration::from_millis(50)).await;
    rig.talk();
    tokio::time::sleep(Duration::from_millis(100)).await;
    rig.drain();
    // The question was not asked again.
    assert_eq!(rig.said(), ["Should I search the web for best e-bike?"]);
    assert!(rig.answers().is_empty());
}

// ---- the listening chime ------------------------------------------------------------

#[tokio::test]
async fn the_chime_is_played_and_the_words_just_after_it_are_their_own() {
    let mut rig = Rig::start(vec![short_reply("m1", "Fine.")], &["type I'm running late"]).await;
    rig.send(VoiceInput::Chime);
    rig.until("the chime", |o| matches!(o, VoiceOutput::Chime)).await;
    // Straight after it: what they say once they hear it is clear to
    // approve what they ask for, as "type ..." needs.
    rig.talk();
    rig.play_out().await;
    assert_eq!(*rig.record.clear.lock().unwrap(), [true]);
    assert_eq!(rig.count(|o| matches!(o, VoiceOutput::Chime)), 1, "once");
}
