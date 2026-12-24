//! Reading aloud.

use super::*;
use crate::voice::session::reading::{COULD_NOT_READ, READ_AHEAD};

// ---- reading aloud -----------------------------------------------------

#[tokio::test]
async fn what_a_turn_asks_to_have_read_is_read_after_its_reply() {
    let mut rig =
        Rig::start(vec![short_reply("m1", "Here is the Morning Brew.")], &["read it to me"]).await;
    let story = jatayu_core::StoryId::new();
    *rig.record.read_aloud.lock().unwrap() = vec![ReadAloud::Story(story)];
    rig.record.reading.lock().unwrap().push_back(Ok(vec![
        piece("Markets rose today. ", 0),
        piece("Oil fell.", 0),
        piece("In other news, it rained.", 1),
    ]));
    rig.talk();
    rig.play_out().await;
    assert_eq!(*rig.record.opened.lock().unwrap(), [ReadAloud::Story(story)]);
    // The reply was heard whole before the reading went on.
    let heard_whole = rig
        .seen
        .iter()
        .position(|o| {
            matches!(
                o,
                VoiceOutput::Event(VoiceEvent::ReplyHeard { message_id }) if message_id == "m1"
            )
        })
        .expect("the reply was heard whole");
    let plays: Vec<usize> = rig
        .seen
        .iter()
        .enumerate()
        .filter(|(_, o)| matches!(o, VoiceOutput::Play { .. }))
        .map(|(at, _)| at)
        .collect();
    assert!(heard_whole < plays[2], "before the second clip of the reading played");
    // What waited behind the reading's first sentence was said together.
    assert_eq!(
        rig.said(),
        ["Here is the Morning Brew.", "Markets rose today.", "Oil fell. In other news, it rained."]
    );
    // Nothing of it is the reply, so nothing of the reply is cut.
    assert!(rig.record.cuts.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_reading_is_asked_for_only_a_little_ahead_and_stopped_by_talking() {
    let mut rig = Rig::start(vec![short_reply("m1", "Here it is.")], &["read it", "stop"]).await;
    *rig.record.read_aloud.lock().unwrap() = vec![ReadAloud::Story(jatayu_core::StoryId::new())];
    let pieces: Vec<Piece> =
        (0..40).map(|i| piece(&format!("Sentence number {i} is here."), i)).collect();
    rig.record.reading.lock().unwrap().push_back(Ok(pieces));
    rig.talk();
    // The reply, then the first of the reading.
    let reply = rig.next_play().await;
    rig.send(VoiceInput::Played { utterance: reply });
    rig.next_play().await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    let pulled = rig.record.pulled.load(Ordering::SeqCst);
    assert!(pulled <= READ_AHEAD + 1, "only a little ahead: {pulled}");
    // Talking over it with "stop" ends it.
    rig.talk();
    rig.until("cleared", |o| matches!(o, VoiceOutput::Clear)).await;
    rig.until("listening", |o| is_state(o, VoiceState::Listening)).await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(rig.record.pulled.load(Ordering::SeqCst), pulled, "and nothing more is read");
    assert!(rig.said().len() < 10, "{:?}", rig.said());
}

#[tokio::test]
async fn a_reading_that_cannot_be_opened_says_why_and_the_next_is_read() {
    let mut rig = Rig::start(vec![short_reply("m1", "Here they are.")], &["read them"]).await;
    *rig.record.read_aloud.lock().unwrap() = vec![
        ReadAloud::Story(jatayu_core::StoryId::new()),
        ReadAloud::Story(jatayu_core::StoryId::new()),
        ReadAloud::Story(jatayu_core::StoryId::new()),
    ];
    {
        let mut reading = rig.record.reading.lock().unwrap();
        reading.push_back(Err(CommandError::new(
            codes::INVALID,
            "There is nothing in this email to read.",
        )));
        reading.push_back(Err(CommandError::new(codes::NOT_FOUND, "story 0192f8b2 not found")));
        reading.push_back(Ok(vec![piece("The second one is here.", 0)]));
    }
    rig.talk();
    rig.play_out().await;
    assert_eq!(rig.record.opened.lock().unwrap().len(), 3, "each in turn");
    assert_eq!(
        rig.said(),
        [
            "Here they are.",
            "There is nothing in this email to read.",
            COULD_NOT_READ,
            "The second one is here."
        ],
        "a sentence meant for a person is said, a vault's error is not"
    );
}

#[tokio::test]
async fn a_reading_that_fails_before_any_of_it_is_read_does_not_say_the_rest() {
    let mut rig = Rig::start(vec![short_reply("m1", "Here it is.")], &["read it"]).await;
    *rig.record.read_aloud.lock().unwrap() = vec![ReadAloud::Story(jatayu_core::StoryId::new())];
    // What the model writes, gone wrong at once.
    *rig.record.fail_reading.lock().unwrap() = true;
    rig.talk();
    rig.play_out().await;
    assert_eq!(rig.said(), ["Here it is.", COULD_NOT_READ]);
}
