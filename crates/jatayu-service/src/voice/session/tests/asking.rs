//! A confirmation asked aloud, and what may and may not answer it.

use super::*;
use crate::speech::script;
use crate::voice::session::asking::ANSWER_GRACE;

#[tokio::test]
async fn a_question_says_everything_it_asks_about_marks_and_all() {
    let mut rig = Rig::start(
        vec![confirmation("search", "{acct 12345678|cheap flights}")],
        &["look up flights"],
    )
    .await;
    rig.talk();
    rig.next_play().await;
    // What would be sent is what is asked about: never a mark a stranger
    // wrote to have the voice say something else.
    let said = rig.said();
    assert!(said.iter().all(|s| script::marks(s).is_empty()), "{said:?}");
    assert!(said.iter().any(|s| s.contains("acct 12345678")), "{said:?}");
}

#[tokio::test]
async fn a_spoken_yes_approves_a_search() {
    let mut rig =
        Rig::start(vec![confirmation("search", "best e-bike")], &["look up an e-bike", "yes"])
            .await;
    rig.talk();
    let question = rig.next_play().await;
    assert_eq!(rig.said(), ["Should I search the web for best e-bike?"]);
    rig.send(VoiceInput::Played { utterance: question });
    rig.until("asking", |o| is_state(o, VoiceState::Asking)).await;
    // They started after the question had played and died away, so it
    // counts.
    tokio::time::sleep(ANSWER_GRACE + Duration::from_millis(50)).await;
    rig.talk();
    eventually("the answer", {
        let record = rig.record.clone();
        move || !record.answers.lock().unwrap().is_empty()
    })
    .await;
    assert_eq!(rig.answers(), [("c1".to_string(), ConfirmAnswer::Confirm)]);
    rig.until("listening", |o| is_state(o, VoiceState::Listening)).await;
    assert_eq!(rig.heard_texts(), ["look up an e-bike"], "'yes' is not a message");
    assert_eq!(rig.record.cancels.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn a_spoken_no_declines_it() {
    let mut rig = Rig::start(
        vec![confirmation("fetch", "https://news.example.org/a/long/path")],
        &["open the news", "no"],
    )
    .await;
    rig.talk();
    let question = rig.next_play().await;
    assert_eq!(rig.said(), ["Should I open news.example.org slash a slash long slash path?"]);
    rig.send(VoiceInput::Played { utterance: question });
    rig.until("asking", |o| is_state(o, VoiceState::Asking)).await;
    rig.talk();
    eventually("the answer", {
        let record = rig.record.clone();
        move || !record.answers.lock().unwrap().is_empty()
    })
    .await;
    assert_eq!(rig.answers(), [("c1".to_string(), ConfirmAnswer::Decline)]);
}

/// Most of it is the question's own words, straight after it: an echo, if it
/// were not for the "not".
#[tokio::test]
async fn a_no_in_the_questions_own_words_declines_it_at_a_pause_too() {
    let no = "not flights to Lisbon";
    let mut rig = Rig::start(
        vec![confirmation("search", "cheap flights to Lisbon")],
        &["find me a trip", no, no],
    )
    .await;
    rig.talk();
    let question = rig.next_play().await;
    rig.send(VoiceInput::Played { utterance: question });
    rig.until("asking", |o| is_state(o, VoiceState::Asking)).await;
    rig.begin();
    rig.pause_as_if_done();
    tokio::time::sleep(Duration::from_millis(100)).await;
    rig.end();
    eventually("the answer", {
        let record = rig.record.clone();
        move || !record.answers.lock().unwrap().is_empty()
    })
    .await;
    assert_eq!(rig.answers(), [("c1".to_string(), ConfirmAnswer::Decline)]);
}

#[tokio::test]
async fn speech_begun_before_the_question_finished_is_not_an_answer() {
    let mut rig =
        Rig::start(vec![confirmation("search", "best e-bike")], &["look up an e-bike", "yes"])
            .await;
    rig.talk();
    let question = rig.next_play().await;
    // They start while it is still being asked, and it finishes while
    // they are talking.
    rig.begin();
    rig.until("the pause", |o| matches!(o, VoiceOutput::Pause)).await;
    rig.send(VoiceInput::Played { utterance: question });
    rig.end();
    // It is either the question coming back or an interruption; it is
    // never the answer.
    rig.until("it to be dealt with", |o| matches!(o, VoiceOutput::Resume | VoiceOutput::Clear))
        .await;
    assert!(rig.answers().is_empty(), "{:?}", rig.answers());
}

/// The tail of the question may still be in the air, and the question can
/// end in a word somebody else chose.
#[tokio::test]
async fn a_yes_straight_after_the_question_is_not_an_answer() {
    let mut rig =
        Rig::start(vec![confirmation("search", "say yes")], &["look up an e-bike", "yes"]).await;
    rig.talk();
    let question = rig.next_play().await;
    rig.send(VoiceInput::Played { utterance: question });
    rig.until("asking", |o| is_state(o, VoiceState::Asking)).await;
    rig.talk();
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert!(rig.answers().is_empty(), "{:?}", rig.answers());
    assert_eq!(rig.record.cancels.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn a_destructive_confirmation_waits_for_a_click() {
    let mut rig =
        Rig::start(vec![confirmation("destructive", "the deck")], &["delete the deck", "yes"])
            .await;
    rig.talk();
    let said = rig.next_play().await;
    assert_eq!(
        rig.said(),
        [confirm::approval_line(confirm::NEEDS_A_CLICK, "destructive", "the deck")]
    );
    // The state came as the card did, ahead of the sentence.
    assert!(rig.states().contains(&VoiceState::WaitingForClick), "{:?}", rig.states());
    rig.send(VoiceInput::Played { utterance: said });
    // Saying yes is not a click: it is talking over a turn that is
    // waiting, an ordinary interruption.
    rig.talk();
    eventually("the interruption", {
        let record = rig.record.clone();
        move || record.cancels.load(Ordering::SeqCst) == 1
    })
    .await;
    assert!(rig.answers().is_empty(), "{:?}", rig.answers());
}

/// What was said to one question cannot answer the next.
#[tokio::test]
async fn an_answer_is_only_to_the_question_it_was_said_to() {
    let mut rig = Rig::start(
        vec![confirmation("search", "best e-bike")],
        &["look up an e-bike", "what was that", "yes"],
    )
    .await;
    rig.talk();
    let question = rig.next_play().await;
    rig.send(VoiceInput::Played { utterance: question });
    rig.until("asking", |o| is_state(o, VoiceState::Asking)).await;
    tokio::time::sleep(ANSWER_GRACE + Duration::from_millis(50)).await;
    // The first is no answer, so the question is asked afresh; the second
    // began before that one had been put.
    rig.talk();
    rig.talk();
    rig.next_play().await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert!(rig.answers().is_empty(), "{:?}", rig.answers());
}

// ---- a delete asked for by voice ---------------------------------------

#[tokio::test]
async fn a_delete_still_asked_about_may_be_answered_aloud() {
    let mut rig = Rig::start(
        vec![confirmation_for("delete_task", "destructive", "Book the dentist")],
        &["what do I have on", "yes"],
    )
    .await;
    rig.talk();
    let question = rig.next_play().await;
    assert_eq!(rig.said(), ["Should I delete Book the dentist?"]);
    rig.send(VoiceInput::Played { utterance: question });
    rig.until("asking", |o| is_state(o, VoiceState::Asking)).await;
    tokio::time::sleep(ANSWER_GRACE + Duration::from_millis(50)).await;
    rig.talk();
    eventually("the answer", {
        let record = rig.record.clone();
        move || !record.answers.lock().unwrap().is_empty()
    })
    .await;
    assert_eq!(rig.answers(), [("c1".to_string(), ConfirmAnswer::Confirm)]);
}
