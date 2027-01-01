//! What is said while the assistant works, and the working sound.

use super::*;
use crate::voice::session::filler::MAX_PHRASES;
use crate::voice::session::pacing::{FILLER_SOONEST, OVERRUN, PULSE_SOONEST};

#[tokio::test]
async fn a_tool_is_announced_once() {
    let script = Script {
        events: vec![
            started("m1"),
            AgentEvent::ToolPreparing { call_id: "c1".into(), name: "web_search".into() },
            AgentEvent::ToolStarted {
                call_id: "c1".into(),
                name: "web_search".into(),
                arguments: serde_json::json!({}),
            },
            AgentEvent::ToolPreparing { call_id: "c2".into(), name: "read_web_page".into() },
        ],
        hang: false,
        finish: Some("m1"),
        error: None,
    };
    let mut rig = Rig::start(vec![script], &["search for it"]).await;
    rig.talk();
    rig.play_out().await;
    let said = rig.said();
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(Errand::Web.phrases().contains(&said[0].as_str()), "{said:?}");
    // A phrase of the session's own is not the reply, so it is not kept.
    assert!(rig.record.cuts.lock().unwrap().is_empty());
}

/// Fillers soon, and another phrase as soon as the last has played.
const EAGER: Pacing = Pacing {
    filler: Filler::After(Duration::from_millis(50)),
    again_after: Duration::ZERO,
    ..QUIET
};

#[tokio::test]
async fn a_turn_slow_to_say_anything_thinks_aloud_before_the_working_sound() {
    let mut rig =
        Rig::start_paced(vec![long_reply_after_a_tool()], &["what is the weather"], EAGER).await;
    rig.talk();
    let at = rig.next_play().await;
    // Said in place of the working sound, which held off for it.
    let states = working_at_each_state(&rig.seen);
    assert!(states.contains(&(VoiceState::Thinking, false)), "{states:?}");
    assert!(!states.contains(&(VoiceState::Thinking, true)), "{states:?}");
    let said = rig.said();
    assert!(said.iter().any(|s| Errand::Thinking.phrases().contains(&s.as_str())), "{said:?}");
    // Once it has played and the turn works on, the working sound has it.
    rig.send(VoiceInput::Played { utterance: at });
    rig.until("working", |o| matches!(o, VoiceOutput::Working(true))).await;
    rig.send(VoiceInput::Stop);
    while let Some(output) = rig.next().await {
        rig.seen.push(output);
    }
    assert_eq!(played_count(&rig), 1, "one filler, however long it works");
}

#[tokio::test]
async fn a_quick_reply_comes_with_nothing_in_front_of_it() {
    let slow_filler = Pacing { filler: Filler::After(Duration::from_secs(30)), ..QUIET };
    let mut rig = Rig::start_paced(
        vec![short_reply("m1", &format!("{FIRST} {SECOND}"))],
        &["what is the weather"],
        slow_filler,
    )
    .await;
    rig.talk();
    rig.play_out().await;
    assert_eq!(played_count(&rig), 2, "the reply's two sentences, and nothing else");
    // The filler it did not need was only rehearsed.
    let said = rig.said();
    assert!(
        said.iter()
            .all(|s| s == FIRST || s == SECOND || Errand::Thinking.phrases().contains(&s.as_str()))
    );
}

#[tokio::test]
async fn a_model_that_says_it_is_checking_is_not_echoed() {
    let script = Script {
        events: vec![
            started("m1"),
            delta("Let me check your calendar."),
            preparing("c1", "list_events"),
            delta("You're free at three."),
        ],
        hang: false,
        finish: Some("m1"),
        error: None,
    };
    let mut rig = Rig::start(vec![script], &["am I free"]).await;
    rig.talk();
    rig.play_out().await;
    // Its words before the call, said before the call and not again in
    // front of the answer, with nothing of the session's own beside them.
    assert_eq!(rig.said(), ["Let me check your calendar.", "You're free at three."]);
}

#[tokio::test]
async fn each_tool_after_a_wait_has_its_own_words_up_to_a_few() {
    let script = Script {
        events: vec![
            started("m1"),
            preparing("c1", "list_events"),
            preparing("c2", "search_mail"),
            preparing("c3", "web_search"),
            preparing("c4", "list_tasks"),
            preparing("c5", "list_notes"),
        ],
        hang: false,
        finish: Some("m1"),
        error: None,
    };
    // No filler, which would be one of the few.
    let pacing = Pacing { again_after: Duration::ZERO, ..QUIET };
    let mut rig = Rig::start_paced(vec![script], &["get me ready for tomorrow"], pacing).await;
    *rig.record.between.lock().unwrap() = Some(Duration::from_millis(150));
    rig.talk();
    rig.play_out().await;
    let said = rig.said();
    assert_eq!(said.len(), MAX_PHRASES as usize, "{said:?}");
    for (phrase, errand) in said.iter().zip([Errand::Calendar, Errand::Mail, Errand::Web]) {
        assert!(errand.phrases().contains(&phrase.as_str()), "{phrase} for {errand:?}");
    }
}

#[tokio::test]
async fn a_conversation_being_ended_does_not_think_aloud_before_its_goodbye() {
    // The goodbye is written slower than the filler would come, and the
    // tool that ends the conversation is called before it would.
    let pacing = Pacing {
        filler: Filler::After(Duration::from_millis(300)),
        again_after: Duration::ZERO,
        ..QUIET
    };
    let mut rig = Rig::start_paced(vec![goodbye("m1", "Talk soon.")], &["that's it"], pacing).await;
    *rig.record.between.lock().unwrap() = Some(Duration::from_millis(200));
    rig.talk();
    let utterance = rig.next_play().await;
    rig.send(VoiceInput::Played { utterance });
    rig.until("the end", |o| matches!(o, VoiceOutput::Event(VoiceEvent::Ended { .. }))).await;
    assert_eq!(played_count(&rig), 1, "the goodbye alone: {:?}", rig.said());
    assert_eq!(rig.said().last().map(String::as_str), Some("Talk soon."));
}

/// Words said for a wait, as [`QUIET`] but saying nothing first.
const QUICK: Pacing = Pacing { expect: QUICK_WORK, ..QUIET };

#[tokio::test]
async fn a_model_expected_to_answer_quickly_is_not_kept_waiting_by_a_filler() {
    let pacing = Pacing { filler: Filler::Expected, ..QUICK };
    let reply = Script {
        events: vec![started("m1"), delta(&format!("{FIRST} {SECOND}"))],
        hang: false,
        finish: Some("m1"),
        error: None,
    };
    let mut rig = Rig::start_paced(vec![reply], &["what is the weather"], pacing).await;
    // Later than a quick model usually is, and before it is said to have
    // run over.
    *rig.record.between.lock().unwrap() = Some(Duration::from_millis(500));
    rig.talk();
    rig.play_out().await;
    assert_eq!(played_count(&rig), 2, "the reply alone: {:?}", rig.said());
}

#[tokio::test]
async fn a_model_expected_to_be_slow_thinks_aloud_at_once() {
    let pacing = Pacing { filler: Filler::Expected, ..QUIET };
    let slow = Script { events: vec![started("m1")], hang: true, finish: None, error: None };
    let mut rig = Rig::start_paced(vec![slow], &["what is the weather"], pacing).await;
    let asked = Instant::now();
    rig.talk();
    rig.next_play().await;
    assert!(asked.elapsed() < FILLER_SOONEST, "said at once, not after the old wait");
    let said = rig.said();
    assert!(said.iter().any(|s| Errand::Thinking.phrases().contains(&s.as_str())), "{said:?}");
    stop_and_drain(&mut rig).await;
}

/// A phrase that would have to be made first is a phrase in front of the
/// answer: it is left out.
#[tokio::test]
async fn a_phrase_that_is_not_ready_is_not_said() {
    let pacing = Pacing { filler: Filler::Expected, ..QUIET };
    let slow = || Script { events: vec![started("m1")], hang: true, finish: None, error: None };
    for ready in [false, true] {
        let asked = Arc::default();
        let voice = FakeStreamer::new(Arc::clone(&asked), ready, ready);
        let mut rig =
            Rig::start_saying(vec![slow()], heard(&["what is new"]), pacing, voice, asked).await;
        // Long enough for some of them to be made, by a voice that can.
        tokio::time::sleep(Duration::from_millis(150)).await;
        rig.talk();
        tokio::time::sleep(Duration::from_millis(400)).await;
        rig.drain();
        assert_eq!(plays(&rig), usize::from(ready), "{:?}", rig.said());
        stop_and_drain(&mut rig).await;
    }
}

#[tokio::test]
async fn phrases_are_made_only_while_nothing_else_is_going_on() {
    let pacing = Pacing { filler: Filler::Expected, ..QUIET };
    let asked = Arc::default();
    let voice = FakeStreamer::new(Arc::clone(&asked), false, false);
    let script = short_reply("m1", FIRST);
    let mut rig =
        Rig::start_saying(vec![script], heard(&["what is new"]), pacing, voice.clone(), asked)
            .await;
    eventually("a phrase begun", || !rig.said().is_empty()).await;
    assert_eq!(rig.said().len(), 1, "one at a time");
    // The answer does not wait behind the phrase, which would never be done.
    rig.talk();
    eventually("the answer asked for", || rig.said().iter().any(|s| s == FIRST)).await;
    voice.begins.store(true, Ordering::SeqCst);
    voice.ends.store(true, Ordering::SeqCst);
    rig.play_out().await;
    assert_eq!(plays(&rig), 2, "the two halves of the answer, and nothing else");
}

#[tokio::test]
async fn a_decision_model_picks_the_kind_of_work_the_filler_fits() {
    let pacing = Pacing { filler: Filler::After(Duration::from_millis(100)), ..QUIET };
    let slow = Script { events: vec![started("m1")], hang: true, finish: None, error: None };
    let mut rig = Rig::start_paced(vec![slow], &["how is the weather today"], pacing).await;
    *rig.record.errand_choice.lock().unwrap() = Some(Errand::Weather);
    // Wait for the thinking phrase rehearsed at start, then watch only
    // what is made for this turn.
    eventually("a rehearsed thinking phrase", || {
        rig.said().iter().any(|s| Errand::Thinking.phrases().contains(&s.as_str()))
    })
    .await;
    let before = rig.said().len();
    rig.talk();
    rig.next_play().await;
    let made = rig.said()[before..].to_vec();
    assert!(made.iter().any(|s| Errand::Weather.phrases().contains(&s.as_str())), "{made:?}");
    assert!(made.iter().all(|s| !Errand::Thinking.phrases().contains(&s.as_str())), "{made:?}");
    {
        let requests = rig.record.errand_requests.lock().unwrap();
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0].0, "how is the weather today");
        assert!(requests[0].2 > Duration::ZERO, "the expected wait is given");
    }
    stop_and_drain(&mut rig).await;
}

#[tokio::test]
async fn a_filler_with_no_decision_model_is_dealt_as_before() {
    let pacing = Pacing { filler: Filler::After(Duration::from_millis(100)), ..QUIET };
    let slow = Script { events: vec![started("m1")], hang: true, finish: None, error: None };
    let mut rig = Rig::start_paced(vec![slow], &["what is the weather"], pacing).await;
    rig.talk();
    rig.next_play().await;
    let said = rig.said();
    assert!(said.iter().any(|s| Errand::Thinking.phrases().contains(&s.as_str())), "{said:?}");
    assert_eq!(rig.record.errand_requests.lock().unwrap().len(), 1);
    stop_and_drain(&mut rig).await;
}

#[tokio::test]
async fn a_reply_whose_words_are_arriving_is_not_held_up_by_a_filler() {
    let pacing = Pacing { filler: Filler::After(Duration::from_millis(300)), ..QUIET };
    let writing = Script {
        events: vec![
            started("m1"),
            delta("The weather"),
            delta(" today is sunny"),
            delta(" and warm."),
        ],
        hang: false,
        finish: Some("m1"),
        error: None,
    };
    let mut rig = Rig::start_paced(vec![writing], &["what is the weather"], pacing).await;
    // Its first words come before the filler would, its first sentence
    // well after.
    *rig.record.between.lock().unwrap() = Some(Duration::from_millis(200));
    rig.talk();
    rig.play_out().await;
    assert_eq!(played_count(&rig), 1, "the reply alone: {:?}", rig.said());
    assert_eq!(rig.said().last().map(String::as_str), Some("The weather today is sunny and warm."));
}

fn tool_run(call_id: &str, tool: &str) -> [AgentEvent; 3] {
    [
        preparing(call_id, tool),
        AgentEvent::ToolStarted {
            call_id: call_id.into(),
            name: tool.into(),
            arguments: serde_json::json!({}),
        },
        AgentEvent::ToolFinished {
            call_id: call_id.into(),
            name: tool.into(),
            ok: true,
            summary: String::new(),
            mail_link: None,
            files: Vec::new(),
            links: Vec::new(),
        },
    ]
}

#[tokio::test]
async fn a_tool_expected_to_be_quick_has_no_words_in_front_of_its_answer() {
    let mut events = vec![started("m1")];
    events.extend(tool_run("c1", "list_events"));
    events.push(delta("You're free at three."));
    let script = Script { events, hang: false, finish: Some("m1"), error: None };
    let mut rig = Rig::start_paced(vec![script], &["am I free"], QUICK).await;
    *rig.record.between.lock().unwrap() = Some(Duration::from_millis(50));
    rig.talk();
    rig.play_out().await;
    assert_eq!(rig.said(), ["You're free at three."]);
}

#[tokio::test]
async fn a_tool_expected_to_be_quick_that_runs_over_has_its_words_late() {
    let script = Script {
        events: vec![started("m1"), preparing("c1", "web_search")],
        hang: true,
        finish: Some("m1"),
        error: None,
    };
    let mut rig = Rig::start_paced(vec![script], &["look it up"], QUICK).await;
    let asked = Instant::now();
    rig.talk();
    rig.next_play().await;
    // The tool and the model after it, and then the overrun.
    assert!(asked.elapsed() >= Duration::from_millis(200) + OVERRUN, "{:?}", asked.elapsed());
    let said = rig.said();
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(Errand::Web.phrases().contains(&said[0].as_str()), "{said:?}");
    stop_and_drain(&mut rig).await;
}

#[tokio::test]
async fn a_tool_heard_of_twice_has_its_words_once() {
    let mut events = vec![started("m1")];
    events.extend(tool_run("c1", "web_search"));
    let script = Script { events, hang: true, finish: Some("m1"), error: None };
    // No spacing: only knowing it is the same tool keeps a second phrase
    // from following the first once that has played.
    let pacing = Pacing { again_after: Duration::ZERO, ..QUIET };
    let mut rig = Rig::start_paced(vec![script], &["look it up"], pacing).await;
    *rig.record.between.lock().unwrap() = Some(Duration::from_millis(150));
    rig.talk();
    let first = rig.next_play().await;
    rig.send(VoiceInput::Played { utterance: first });
    tokio::time::sleep(Duration::from_millis(400)).await;
    rig.drain();
    assert_eq!(rig.said().len(), 1, "{:?}", rig.said());
    stop_and_drain(&mut rig).await;
}

#[tokio::test]
async fn a_wait_long_past_what_it_usually_takes_is_said_to_be_slow() {
    let pacing = Pacing { slow_after: Some(Duration::from_millis(300)), ..QUICK };
    let stuck = Script { events: vec![started("m1")], hang: true, finish: None, error: None };
    let mut rig = Rig::start_paced(vec![stuck], &["what is the weather"], pacing).await;
    rig.talk();
    let slow = rig.next_play().await;
    let said = rig.said();
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(Errand::Slow.phrases().contains(&said[0].as_str()), "{said:?}");
    // Not again straight after: the working sound has the floor.
    rig.send(VoiceInput::Played { utterance: slow });
    tokio::time::sleep(Duration::from_millis(600)).await;
    rig.drain();
    assert_eq!(rig.said().len(), 1, "{:?}", rig.said());
    stop_and_drain(&mut rig).await;
}

#[tokio::test]
async fn a_provider_asked_again_is_said_to_be_only_if_it_does_not_answer_at_once() {
    let retrying = |id: &'static str, then: Vec<AgentEvent>, hang: bool| {
        let mut events = vec![started(id), AgentEvent::Retrying { text: String::new() }];
        events.extend(then);
        Script { events, hang, finish: Some(id), error: None }
    };
    let quick = retrying("m1", vec![delta("Here it is.")], false);
    let stuck = retrying("m2", Vec::new(), true);
    let pacing = Pacing { retry_grace: Some(Duration::from_millis(400)), ..QUIET };
    let mut rig =
        Rig::start_paced(vec![quick, stuck], &["what is the weather", "and tomorrow"], pacing)
            .await;
    *rig.record.between.lock().unwrap() = Some(Duration::from_millis(100));
    rig.talk();
    rig.play_out().await;
    assert_eq!(rig.said(), ["Here it is."]);

    rig.talk();
    rig.next_play().await;
    let said = rig.said();
    assert_eq!(said.len(), 2, "{said:?}");
    assert!(Errand::Retrying.phrases().contains(&said[1].as_str()), "{said:?}");
    stop_and_drain(&mut rig).await;
}

#[tokio::test]
async fn a_tool_with_no_moment_for_words_as_it_is_written_has_them_as_it_starts() {
    let events = vec![
        started("m1"),
        preparing("c1", "web_search"),
        AgentEvent::ToolStarted {
            call_id: "c1".into(),
            name: "web_search".into(),
            arguments: serde_json::json!({}),
        },
    ];
    let script = Script { events, hang: true, finish: Some("m1"), error: None };
    let mut rig = Rig::start_paced(vec![script], &["look it up"], EAGER).await;
    *rig.record.between.lock().unwrap() = Some(Duration::from_millis(300));
    rig.talk();
    // "Let me think" is still playing as the call is written.
    let thinking = rig.next_play().await;
    tokio::time::sleep(Duration::from_millis(400)).await;
    rig.send(VoiceInput::Played { utterance: thinking });
    rig.next_play().await;
    let said = rig.said();
    assert_eq!(said.len(), 2, "{said:?}");
    assert!(Errand::Web.phrases().contains(&said[1].as_str()), "{said:?}");
    stop_and_drain(&mut rig).await;
}

#[tokio::test]
async fn tools_in_quick_succession_share_one_phrase() {
    let script = Script {
        events: vec![
            started("m1"),
            preparing("c1", "list_events"),
            preparing("c2", "search_mail"),
            preparing("c3", "web_search"),
        ],
        hang: false,
        finish: Some("m1"),
        error: None,
    };
    let mut rig = Rig::start(vec![script], &["get me ready for tomorrow"]).await;
    *rig.record.between.lock().unwrap() = Some(Duration::from_millis(100));
    rig.talk();
    rig.play_out().await;
    let said = rig.said();
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(Errand::Calendar.phrases().contains(&said[0].as_str()), "{said:?}");
}

// ---- the sound of working ---------------------------------------------

/// Whether the working sound was on as each state was announced.
fn working_at_each_state(seen: &[VoiceOutput]) -> Vec<(VoiceState, bool)> {
    let mut on = false;
    let mut out = Vec::new();
    for output in seen {
        match output {
            VoiceOutput::Working(now) => on = *now,
            VoiceOutput::Event(VoiceEvent::State { state }) => out.push((*state, on)),
            _ => {}
        }
    }
    out
}

#[tokio::test]
async fn the_working_sound_plays_while_it_thinks_and_never_while_listening() {
    let mut rig =
        Rig::start(vec![short_reply("m1", &format!("{FIRST} {SECOND}"))], &["what is the weather"])
            .await;
    rig.talk();
    rig.play_out().await;
    let states = working_at_each_state(&rig.seen);
    assert!(
        states.iter().any(|(s, on)| *s == VoiceState::Thinking && *on),
        "it works out loud: {states:?}"
    );
    for (state, on) in &states {
        match state {
            VoiceState::Thinking => {
                assert!(*on, "{state:?} in {states:?}");
            }
            // A quick transcription or a reply's first words being made
            // are left in silence until they run on.
            VoiceState::Understanding | VoiceState::Speaking => {}
            _ => assert!(!*on, "{state:?} in {states:?}"),
        }
    }
    // Off by the time anything is played, and off at the end.
    let first_play = rig.seen.iter().position(|o| matches!(o, VoiceOutput::Play { .. }));
    assert!(
        !rig.seen.iter().skip(first_play.unwrap()).any(|o| matches!(o, VoiceOutput::Working(true))),
        "no pulse once the reply is playing"
    );
    let last = rig.seen.iter().rev().find_map(|o| match o {
        VoiceOutput::Working(on) => Some(*on),
        _ => None,
    });
    assert_eq!(last, Some(false));
}

#[tokio::test]
async fn the_working_sound_stops_when_they_talk_again() {
    let mut rig = Rig::start(vec![long_reply_after_a_tool()], &["what is the weather"]).await;
    rig.talk();
    rig.until("working", |o| matches!(o, VoiceOutput::Working(true))).await;
    // Nothing is said, so the detector stays open: a short "stop" said
    // while a slow tool runs is heard.
    assert!(!rig.modes.lock().unwrap().contains(&DetectorMode::Guarded));
    rig.begin();
    let at = rig.until("hearing", |o| is_state(o, VoiceState::Hearing)).await;
    assert!(
        rig.seen[..at].iter().rev().find_map(|o| match o {
            VoiceOutput::Working(on) => Some(*on),
            _ => None,
        }) == Some(false),
        "off before they are heard"
    );
    rig.send(VoiceInput::Stop);
    while let Some(output) = rig.next().await {
        rig.seen.push(output);
    }
}

/// A turn that is still working, with nothing said yet.
fn long_reply_after_a_tool() -> Script {
    Script { events: vec![started("m1")], hang: true, finish: Some("m1"), error: None }
}

#[tokio::test]
async fn a_gap_of_a_second_is_left_without_the_working_sound() {
    let mut rig = Rig::start_paced(vec![short_reply("m1", "Yes.")], &["is it ready"], QUICK).await;
    *rig.record.between.lock().unwrap() = Some(Duration::from_millis(300));
    rig.talk();
    rig.play_out().await;
    assert!(
        !rig.seen.iter().any(|o| matches!(o, VoiceOutput::Working(true))),
        "a short wait is silent: {:?}",
        rig.seen
    );
}

#[tokio::test]
async fn a_quick_wait_that_runs_on_gets_the_working_sound_after_a_while() {
    let stuck = Script { events: vec![started("m1")], hang: true, finish: None, error: None };
    let mut rig = Rig::start_paced(vec![stuck], &["what is the weather"], QUICK).await;
    let asked = Instant::now();
    rig.talk();
    rig.until("working", |o| matches!(o, VoiceOutput::Working(true))).await;
    assert!(asked.elapsed() >= PULSE_SOONEST, "{:?}", asked.elapsed());
    assert!(asked.elapsed() < Duration::from_secs(3), "{:?}", asked.elapsed());
    stop_and_drain(&mut rig).await;
}
