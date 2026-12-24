//! News from background work, and the gap it waits for.

use super::*;
use crate::voice::session::asking::ANSWER_GRACE;
use crate::voice::session::updates::MAX_SAID_TOGETHER;

// ---- updates from background work ---------------------------------------

const DEPLOY: &str = "The deploy is waiting for your approval.";

/// Report each sentence played as it is handed over, until `total` have
/// been in all -- however the session's state moves meanwhile, which a
/// wait for it to be listening cannot follow.
async fn play_until(rig: &mut Rig, total: usize) {
    while plays(rig) < total {
        let utterance = rig.next_play().await;
        rig.send(VoiceInput::Played { utterance });
    }
}

#[tokio::test]
async fn an_update_said_while_idle_has_its_lead_and_is_not_a_turn() {
    let mut rig = Rig::start(Vec::new(), &[]).await;
    rig.send(VoiceInput::Update(format!("**Watch:** {BUILD}")));
    rig.play_out().await;
    let spoken = format!("Watch: {BUILD}");
    assert_eq!(rig.said(), ["An update:", spoken.as_str()]);
    assert!(rig.record.prompts.lock().unwrap().is_empty(), "no turn was run for it");
    assert!(rig.record.cuts.lock().unwrap().is_empty(), "it is no part of a reply");
}

#[tokio::test]
async fn an_update_sent_while_they_talk_waits_until_they_are_done_and_answered() {
    let mut rig = Rig::start(vec![short_reply("m1", FIRST)], &["thanks, that is great"]).await;
    rig.begin();
    rig.until("hearing", |o| is_state(o, VoiceState::Hearing)).await;
    rig.send(VoiceInput::Update(BUILD.into()));
    // Not over them.
    tokio::time::sleep(Duration::from_millis(150)).await;
    rig.drain();
    assert_eq!(plays(&rig), 0, "nothing was said over the person");
    assert!(rig.said().is_empty());

    // Their words are a turn, and the update waits for its reply too.
    rig.end();
    rig.play_out().await;
    assert_eq!(rig.said(), [FIRST], "only the reply so far");
    // Then, after a beat of quiet, the update.
    play_until(&mut rig, 3).await;
    assert_eq!(rig.said(), [FIRST, "An update:", BUILD]);
    assert_eq!(rig.heard_texts(), ["thanks, that is great"], "the update is not a turn");
}

#[tokio::test]
async fn an_update_sent_while_a_turn_runs_is_said_after_the_reply_has_played() {
    // The first sentence is out as soon as it is complete; the second is
    // held by the splitter until the turn ends.
    let running = Script {
        events: vec![started("m1"), delta(&format!("{FIRST} {SECOND}"))],
        hang: true,
        finish: Some("m1"),
        error: None,
    };
    let mut rig = Rig::start(vec![running], &["what is the weather"]).await;
    rig.talk();
    let first = rig.next_play().await;
    rig.send(VoiceInput::Update(BUILD.into()));
    rig.send(VoiceInput::Played { utterance: first });
    tokio::time::sleep(Duration::from_millis(150)).await;
    rig.drain();
    assert_eq!(rig.said(), [FIRST], "the turn is still running, so the update waits");

    rig.record.release.notify_one();
    rig.play_out().await;
    assert_eq!(rig.said(), [FIRST, SECOND], "the reply is finished first");
    play_until(&mut rig, 4).await;
    assert_eq!(rig.said(), [FIRST, SECOND, "An update:", BUILD]);
    // The reply was heard whole, and the update is none of it.
    assert!(rig.record.cuts.lock().unwrap().is_empty());
}

#[tokio::test]
async fn updates_waiting_together_are_said_together_with_the_plural_lead() {
    let mut rig = Rig::start(Vec::new(), &["hold on"]).await;
    rig.begin();
    rig.until("hearing", |o| is_state(o, VoiceState::Hearing)).await;
    rig.send(VoiceInput::Update(BUILD.into()));
    rig.send(VoiceInput::Update(DEPLOY.into()));
    tokio::time::sleep(Duration::from_millis(100)).await;
    rig.drain();
    assert!(rig.said().is_empty());
    // What they said was only "hold on": no turn, and the gap is open.
    rig.end();
    rig.play_out().await;
    assert_eq!(rig.said(), ["A couple of updates:", BUILD, DEPLOY]);
    assert!(rig.record.prompts.lock().unwrap().is_empty());
}

#[tokio::test]
async fn no_update_is_said_while_a_confirmation_waits() {
    let mut rig =
        Rig::start(vec![confirmation("search", "best e-bike")], &["look up an e-bike", "yes"])
            .await;
    rig.talk();
    let question = rig.next_play().await;
    rig.send(VoiceInput::Played { utterance: question });
    rig.until("asking", |o| is_state(o, VoiceState::Asking)).await;
    rig.send(VoiceInput::Update(BUILD.into()));
    tokio::time::sleep(Duration::from_millis(150)).await;
    rig.drain();
    assert_eq!(rig.said(), ["Should I search the web for best e-bike?"], "it waits");

    // Answered, the turn ends, and then it is said.
    tokio::time::sleep(ANSWER_GRACE + Duration::from_millis(50)).await;
    rig.talk();
    play_until(&mut rig, 3).await;
    assert_eq!(rig.said(), ["Should I search the web for best e-bike?", "An update:", BUILD]);
    assert_eq!(rig.answers(), [("c1".to_string(), ConfirmAnswer::Confirm)]);
}

#[tokio::test]
async fn a_muted_session_still_says_updates() {
    // Muting stops the listening, not the speaking.
    let mut rig = Rig::start(Vec::new(), &[]).await;
    rig.send(VoiceInput::Muted(true));
    rig.send(VoiceInput::Update(BUILD.into()));
    rig.play_out().await;
    assert_eq!(rig.said(), ["An update:", BUILD]);
}

#[tokio::test]
async fn more_than_a_few_waiting_updates_are_counted_not_dropped() {
    let mut rig = Rig::start(Vec::new(), &["hold on"]).await;
    rig.begin();
    rig.until("hearing", |o| is_state(o, VoiceState::Hearing)).await;
    let updates: Vec<String> =
        (1..=7).map(|n| format!("Update number {n} is ready for you.")).collect();
    for update in &updates {
        rig.send(VoiceInput::Update(update.clone()));
    }
    rig.end();
    rig.play_out().await;
    let mut want = vec!["A few updates:".to_string()];
    want.extend(updates.iter().take(MAX_SAID_TOGETHER).cloned());
    want.push("And 2 more.".to_string());
    assert_eq!(rig.said(), want);
}

#[tokio::test]
async fn an_update_is_not_said_after_a_goodbye_and_does_not_hold_it_up() {
    let mut rig = Rig::start(vec![goodbye("m1", "Talk soon.")], &["that's it"]).await;
    rig.talk();
    rig.until("understanding", |o| is_state(o, VoiceState::Understanding)).await;
    rig.send(VoiceInput::Update(BUILD.into()));
    let utterance = rig.next_play().await;
    rig.send(VoiceInput::Played { utterance });
    let at =
        rig.until("the end", |o| matches!(o, VoiceOutput::Event(VoiceEvent::Ended { .. }))).await;
    assert!(matches!(&rig.seen[at], VoiceOutput::Event(VoiceEvent::Ended { error: None })));
    assert_eq!(rig.said(), ["Talk soon."], "the goodbye is the last thing said");
}

#[tokio::test]
async fn an_update_talked_over_is_cut_and_not_said_again() {
    let mut rig = Rig::start(Vec::new(), &["stop"]).await;
    rig.send(VoiceInput::Update(BUILD.into()));
    rig.next_play().await;
    eventually("its words are with the voice", || rig.said().len() == 2).await;
    // They talk over it.
    rig.begin();
    rig.until("the pause", |o| matches!(o, VoiceOutput::Pause)).await;
    rig.end();
    rig.until("the clear", |o| matches!(o, VoiceOutput::Clear)).await;
    rig.until("listening", |o| is_state(o, VoiceState::Listening)).await;
    tokio::time::sleep(ECHO_TAIL + Duration::from_millis(300)).await;
    rig.drain();
    assert_eq!(rig.said().len(), 2, "it is not said again");
    assert!(rig.record.prompts.lock().unwrap().is_empty(), "'stop' is not a message");
}

#[tokio::test]
async fn what_an_update_said_counts_for_the_echo_check() {
    let mut rig = Rig::start(Vec::new(), &[BUILD]).await;
    rig.send(VoiceInput::Update(BUILD.into()));
    rig.play_out().await;
    // Their microphone hears it back, just after: no turn is begun on it.
    rig.talk();
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert!(rig.record.prompts.lock().unwrap().is_empty());
    assert!(rig.heard_texts().is_empty());
}
