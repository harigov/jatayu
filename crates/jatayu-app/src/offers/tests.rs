use super::*;
use crate::panel::{Block, Panel};
use jatayu_core::Completable;
use jatayu_core::meeting::brief::{MeetingBriefPerson, TalkingPoint};

fn at(secs: i64) -> jiff::Timestamp {
    jiff::Timestamp::from_second(secs).unwrap()
}

// ---- rolling over and rejoining -------------------------------------------

fn roll(
    key: Option<&str>,
    end: Option<jiff::Timestamp>,
    next_start: jiff::Timestamp,
    recorded: bool,
) -> bool {
    should_roll_over(&running(key, None, end), "event:1:b", next_start, recorded, at(NOW))
}

/// A running recording that began an hour ago.
fn running(
    key: Option<&str>,
    event_start: Option<jiff::Timestamp>,
    end: Option<jiff::Timestamp>,
) -> Running {
    Running {
        id: RecordingId::new(),
        title: "Standup".into(),
        key: key.map(str::to_owned),
        event_start,
        end,
        started: at(NOW - 3_600),
        app: None,
        event_id: None,
    }
}

#[test]
fn a_meeting_that_began_before_this_recording_or_its_event_is_not_the_next() {
    // An all-day-ish meeting on now, begun before the recording.
    assert!(!roll(None, None, at(NOW - 7_200), false));
    assert!(!roll(Some("event:1:a"), Some(at(NOW - 60)), at(NOW - 7_200), false));
    // Began before the current event did, though after the recording.
    let current = running(Some("event:1:a"), Some(at(NOW - 3_000)), Some(at(NOW - 60)));
    assert!(!should_roll_over(&current, "event:1:b", at(NOW - 3_300), false, at(NOW)));
    assert!(should_roll_over(&current, "event:1:b", at(NOW - 600), false, at(NOW)));
}

#[test]
fn a_recording_with_no_meeting_rolls_over_to_one_that_has_started_or_is_about_to() {
    assert!(roll(None, None, at(NOW - 600), false));
    assert!(roll(None, None, at(NOW + 90), false));
    assert!(roll(None, None, at(NOW + 120), false));
    // Minutes away: a blip in an ad hoc call does not end it.
    assert!(!roll(None, None, at(NOW + 121), false));
    assert!(!roll(None, None, at(NOW + 240), false));
}

#[test]
fn the_same_meeting_never_rolls_over() {
    assert!(!should_roll_over(
        &running(Some("event:1:a"), None, Some(at(NOW - 3_600))),
        "event:1:a",
        at(NOW - 7_200),
        false,
        at(NOW)
    ));
}

fn running_on(app: Option<&str>) -> Running {
    Running { app: app.map(str::to_owned), ..running(None, None, None) }
}

#[test]
fn a_meeting_that_has_begun_is_a_roll_over_whatever_the_programs() {
    assert_eq!(after_handover(&running_on(Some("Slack")), Some("Slack"), true), Handover::RollOver);
    assert_eq!(
        after_handover(&running_on(Some("Slack")), Some("Google Chrome"), true),
        Handover::RollOver
    );
    assert_eq!(after_handover(&running_on(None), None, true), Handover::RollOver);
}

#[test]
fn two_different_known_programs_are_another_call() {
    assert_eq!(
        after_handover(&running_on(Some("Slack")), Some("Google Chrome"), false),
        Handover::NewCall
    );
    assert_eq!(
        after_handover(&running_on(Some("zoom")), Some("WhatsApp"), false),
        Handover::NewCall
    );
}

#[test]
fn the_same_or_an_unnamed_program_is_not_known_either_way() {
    assert_eq!(after_handover(&running_on(Some("Zoom")), Some("zoom"), false), Handover::Unsure);
    assert_eq!(after_handover(&running_on(Some("Zoom")), None, false), Handover::Unsure);
    assert_eq!(after_handover(&running_on(None), Some("Zoom"), false), Handover::Unsure);
    assert_eq!(after_handover(&running_on(None), None, false), Handover::Unsure);
}

#[test]
fn a_meeting_that_was_just_recorded_is_not_rolled_over_to() {
    assert!(!roll(None, None, at(NOW - 60), true));
    assert!(!roll(Some("event:1:a"), Some(at(NOW - 60)), at(NOW - 60), true));
}

#[test]
fn a_meeting_that_is_not_nearly_over_is_not_left_for_another() {
    // Ends in ten minutes: an overlapping meeting is not this one ending.
    assert!(!roll(Some("event:1:a"), Some(at(NOW + 600)), at(NOW), false));
    // Ends in four: the next one is being joined.
    assert!(roll(Some("event:1:a"), Some(at(NOW + 240)), at(NOW), false));
    // Over already.
    assert!(roll(Some("event:1:a"), Some(at(NOW - 60)), at(NOW), false));
}

#[test]
fn a_meeting_whose_end_is_unknown_is_left_alone() {
    assert!(!roll(Some("event:1:a"), None, at(NOW), false));
}

fn stopped(cause: StopCause) -> LastStop {
    LastStop {
        id: RecordingId::new(),
        at: std::time::Instant::now(),
        cause,
        key: Some("event:1:a".into()),
        app: Some("Zoom".into()),
        near_end: false,
    }
}

#[test]
fn a_call_back_after_a_stop_near_the_meetings_end_is_asked_about() {
    // Left at the end of a meeting, and a call in the same app moments
    // later: the next meeting, as likely as not -- asked, never carried
    // on by itself, whatever the calendar still says is on.
    let last = LastStop { near_end: true, ..stopped(StopCause::CallEnded) };
    assert_eq!(rejoin(&last, MINUTE), Rejoin::Ask);
    let same = Some("event:1:a");
    assert_eq!(
        rejoin_for(Some(&last), Some(&hint(&last)), MINUTE, Some("Zoom"), same, true),
        Rejoin::Ask
    );
}

#[test]
fn a_stop_is_near_the_end_from_five_minutes_before_it() {
    let running = |end: Option<jiff::Timestamp>| Running {
        id: RecordingId::new(),
        title: "Standup".into(),
        key: Some("event:1:a".into()),
        event_start: None,
        end,
        started: at(NOW - 3600),
        app: Some("Zoom".into()),
        event_id: None,
    };
    let near = |end| LastStop::of(running(end), StopCause::CallEnded, at(NOW)).near_end;
    assert!(!near(Some(at(NOW + 20 * 60))), "mid-meeting: a drop-out");
    assert!(near(Some(at(NOW + 4 * 60))));
    assert!(near(Some(at(NOW - 60))), "after the meeting was over");
    assert!(!near(None), "no meeting to be near the end of");
}

fn hint(of: &LastStop) -> ResumeHint {
    ResumeHint { recording_id: of.id, title: "Standup".into(), ended_at: at(NOW) }
}

const MINUTE: std::time::Duration = std::time::Duration::from_secs(60);

/// A rejoin of `last` in `zoom`, ready, with no meeting of its own chosen.
fn rejoin(last: &LastStop, elapsed: std::time::Duration) -> Rejoin {
    rejoin_for(Some(last), Some(&hint(last)), elapsed, Some("zoom"), None, true)
}

#[test]
fn a_call_that_ended_and_is_back_in_the_same_app_carries_on_by_itself() {
    let last = stopped(StopCause::CallEnded);
    assert_eq!(rejoin(&last, MINUTE), Rejoin::Continue);
    // And the meeting chosen is the one that was recorded.
    let again = Some("event:1:a");
    assert_eq!(
        rejoin_for(Some(&last), Some(&hint(&last)), MINUTE, Some("Zoom"), again, true),
        Rejoin::Continue
    );
}

#[test]
fn another_application_or_one_not_named_is_asked_about_not_carried_on() {
    let last = stopped(StopCause::CallEnded);
    let h = hint(&last);
    // Another call app, no meeting involved: the hint is ignored.
    assert_eq!(rejoin_for(Some(&last), Some(&h), MINUTE, Some("Discord"), None, true), Rejoin::No);
    assert_eq!(rejoin_for(Some(&last), Some(&h), MINUTE, None, None, true), Rejoin::No);
    let unnamed = LastStop { app: None, ..stopped(StopCause::CallEnded) };
    assert_eq!(
        rejoin_for(Some(&unnamed), Some(&hint(&unnamed)), MINUTE, None, None, true),
        Rejoin::No
    );
    // Another app but the same meeting chosen: ask.
    let same = Some("event:1:a");
    assert_eq!(rejoin_for(Some(&last), Some(&h), MINUTE, Some("Discord"), same, true), Rejoin::Ask);
}

#[test]
fn a_different_meeting_chosen_or_models_not_ready_is_asked_about() {
    let last = stopped(StopCause::CallEnded);
    let h = hint(&last);
    let other = Some("event:1:z");
    assert_eq!(rejoin_for(Some(&last), Some(&h), MINUTE, Some("Zoom"), other, true), Rejoin::Ask);
    assert_eq!(rejoin_for(Some(&last), Some(&h), MINUTE, Some("Zoom"), None, false), Rejoin::Ask);
}

#[test]
fn a_stop_by_hand_asks_before_carrying_on_when_it_is_the_same_call() {
    for cause in [StopCause::Manual, StopCause::Automatic] {
        let last = stopped(cause);
        assert_eq!(rejoin(&last, MINUTE), Rejoin::Ask);
        let h = hint(&last);
        let same = Some("event:1:a");
        assert_eq!(
            rejoin_for(Some(&last), Some(&h), MINUTE, Some("Other"), same, true),
            Rejoin::Ask
        );
        assert_eq!(
            rejoin_for(Some(&last), Some(&h), MINUTE, Some("Other"), None, true),
            Rejoin::No
        );
    }
}

#[test]
fn a_rejoin_after_the_window_or_of_another_recording_is_not_one() {
    let last = stopped(StopCause::CallEnded);
    assert_eq!(rejoin(&last, 11 * MINUTE), Rejoin::No);
    assert_eq!(rejoin(&last, 10 * MINUTE), Rejoin::Continue);
    let other = stopped(StopCause::CallEnded);
    assert_eq!(
        rejoin_for(Some(&last), Some(&hint(&other)), MINUTE, Some("Zoom"), None, true),
        Rejoin::No
    );
    assert_eq!(rejoin_for(Some(&last), None, MINUTE, Some("Zoom"), None, true), Rejoin::No);
    assert_eq!(rejoin_for(None, Some(&hint(&last)), MINUTE, Some("Zoom"), None, true), Rejoin::No);
    let rolled = stopped(StopCause::Rollover);
    assert_eq!(rejoin(&rolled, MINUTE), Rejoin::No);
}

#[test]
fn an_offer_to_continue_names_the_title_the_recording_keeps() {
    assert_eq!(continued_title("Continue notes for Standup"), "Standup");
    assert_eq!(continued_title("Call on Slack"), "Call on Slack");
}

fn meeting(automatic: bool, ready: bool) -> MeetingOffer {
    MeetingOffer {
        event_id: EventId::new(),
        calendar_id: CalendarId::new(),
        uid: "evt-1@example.com".into(),
        series: None,
        title: "Design sync".into(),
        start: at(1_000),
        end: at(4_600),
        calendar_name: "Work".into(),
        automatic,
        join_url: None,
        ready,
        alone: false,
        auto_record: false,
    }
}

// ---- when capture starts by itself ------------------------------------

/// Only a meeting recorded already is dropped without a word; a computer that
/// does not answer is asked again, and anything unforeseen is told.
#[test]
fn what_a_refused_start_does_next_goes_by_its_code() {
    use super::auto::{Refused, refused};
    assert_eq!(refused("taken"), Refused::Taken);
    assert_eq!(refused("conflict"), Refused::Busy);
    assert_eq!(refused("locked"), Refused::Locked);
    assert_eq!(refused("network"), Refused::Away);
    assert_eq!(refused("unreachable"), Refused::Away);
    assert_eq!(refused("invalid"), Refused::Failed);
}

#[test]
fn an_always_offer_starts_automatically() {
    assert!(starts_automatically(&meeting(true, true)));
}

#[test]
fn an_ask_offer_does_not_start_on_its_own() {
    assert!(!starts_automatically(&meeting(false, true)));
}

#[test]
fn a_ready_offer_is_always_a_card_and_counts_down_only_with_auto_record() {
    for auto_record in [false, true] {
        assert!(card_phase(auto_record, false, true).is_none(), "not ready: set up first");
        assert!(card_phase(auto_record, false, false).is_none());
        assert_eq!(
            card_phase(auto_record, true, false),
            Some(CardPhase::Join),
            "before the call is joined it asks to join, whatever the setting"
        );
    }
    assert_eq!(card_phase(true, true, true), Some(CardPhase::Countdown));
    assert_eq!(
        card_phase(false, true, true),
        Some(CardPhase::Ask),
        "joined with auto-record off: asks, and nothing starts by itself"
    );
}

#[test]
fn a_failed_start_goes_back_to_asking_and_never_to_a_second_countdown() {
    assert_eq!(CardPhase::Join.asking(), CardPhase::Join);
    assert_eq!(CardPhase::Countdown.asking(), CardPhase::Ask);
    assert_eq!(CardPhase::Ask.asking(), CardPhase::Ask);
}

#[test]
fn an_offer_that_is_not_ready_never_starts_on_its_own() {
    assert!(!starts_automatically(&meeting(true, false)));
    assert!(!calendar_payload(&meeting(true, false), OfferSource::Calendar, None).automatic);
}

// ---- keys and payloads -----------------------------------------------

#[test]
fn an_event_offer_is_keyed_by_calendar_and_uid_however_it_was_noticed() {
    let offer = meeting(false, true);
    let by_calendar = calendar_payload(&offer, OfferSource::Calendar, None);
    let by_mic = calendar_payload(&offer, OfferSource::Microphone, Some("Zoom".into()));
    assert_eq!(by_calendar.key, format!("event:{}:evt-1@example.com", offer.calendar_id));
    assert_eq!(by_calendar.key, by_mic.key);
    assert_eq!(by_mic.app.as_deref(), Some("Zoom"));
    assert_eq!(by_mic.source, OfferSource::Microphone);
}

#[test]
fn a_call_with_no_event_is_named_for_the_application() {
    let p = mic_payload(3, Some("Zoom".into()), true);
    assert_eq!(p.key, "mic:3");
    assert_eq!(p.title, "Call on Zoom");
    assert!(p.event_id.is_none() && p.calendar_id.is_none() && p.uid.is_none());
    assert_eq!(mic_payload(4, None, true).title, "Call");
}

#[test]
fn the_payload_keeps_the_wire_names_the_interface_reads() {
    let p = calendar_payload(&meeting(false, true), OfferSource::Calendar, None);
    let v = serde_json::to_value(&p).unwrap();
    assert_eq!(v["source"], "calendar");
    assert!(v.get("calendarName").is_some() && v.get("joinUrl").is_some());
    assert!(v.get("recordingId").is_none());
    assert_eq!(serde_json::to_value(OfferSource::Microphone).unwrap(), "microphone");
}

#[test]
fn answers_read_as_the_interface_spells_them() {
    for (text, answer) in [
        ("take", OfferAnswer::Take),
        ("join", OfferAnswer::Join),
        ("notNow", OfferAnswer::NotNow),
        ("never", OfferAnswer::Never),
    ] {
        assert_eq!(serde_json::from_value::<OfferAnswer>(json!(text)).unwrap(), answer);
    }
}

// ---- what the notification says ----------------------------------------

fn keys(text: &NoticeText) -> Vec<&'static str> {
    text.actions.iter().map(|(k, _)| *k).collect()
}

#[test]
fn a_ready_calendar_offer_asks_to_take_notes() {
    let p = calendar_payload(&meeting(false, true), OfferSource::Calendar, None);
    let text = notice_text(&p, None);
    assert_eq!(text.summary, "Take notes for Design sync?");
    assert_eq!(text.body, "Work \u{b7} starting now");
    assert_eq!(keys(&text), ["take", "notNow"]);
}

#[test]
fn a_join_link_puts_join_first() {
    let mut offer = meeting(false, true);
    offer.join_url = Some("https://meet.example.com/abc".into());
    let text = notice_text(&calendar_payload(&offer, OfferSource::Calendar, None), None);
    assert_eq!(keys(&text), ["join", "take", "notNow"]);
    assert_eq!(text.actions[0].1, "Join & take notes");
}

#[test]
fn a_meeting_the_microphone_noticed_says_which_application() {
    let p = calendar_payload(&meeting(false, true), OfferSource::Microphone, Some("Zoom".into()));
    let text = notice_text(&p, None);
    assert_eq!(text.summary, "Take notes for Design sync?");
    assert_eq!(text.body, "Zoom is using your microphone");
    let anon = calendar_payload(&meeting(false, true), OfferSource::Microphone, None);
    assert_eq!(notice_text(&anon, None).body, "Another app is using your microphone");
}

#[test]
fn a_call_with_no_event_asks_whether_it_is_one() {
    let text = notice_text(&mic_payload(1, Some("Zoom".into()), true), None);
    assert_eq!(text.summary, "Taking a call? Take notes");
    assert_eq!(text.body, "Zoom is using your microphone.");
    assert_eq!(keys(&text), ["take", "notNow"]);
    let anon = notice_text(&mic_payload(2, None, true), None);
    assert_eq!(anon.body, "Another app is using your microphone.");
}

#[test]
fn an_offer_that_is_not_ready_asks_to_set_up_instead() {
    let calendar =
        notice_text(&calendar_payload(&meeting(false, false), OfferSource::Calendar, None), None);
    assert_eq!(calendar.body, "Work \u{b7} starting now. Meeting notes aren’t set up yet.");
    assert_eq!(keys(&calendar), ["setup", "notNow"]);
    assert_eq!(calendar.actions[0].1, "Set up meeting notes");

    let mic = notice_text(&mic_payload(1, Some("Zoom".into()), false), None);
    assert_eq!(mic.body, "Zoom is using your microphone. Meeting notes aren’t set up yet.");
    assert_eq!(keys(&mic), ["setup", "notNow"]);

    // A join link does not bring "Join" back: nothing could be taken.
    let mut offer = meeting(false, false);
    offer.join_url = Some("https://meet.example.com/abc".into());
    let linked = notice_text(&calendar_payload(&offer, OfferSource::Calendar, None), None);
    assert_eq!(keys(&linked), ["setup", "notNow"]);
}

#[test]
fn an_automatic_start_offers_to_stop() {
    let p = calendar_payload(&meeting(true, true), OfferSource::Calendar, None);
    let text = automatic_notice_text(&p, None);
    assert_eq!(text.summary, "Taking notes for Design sync");
    assert_eq!(text.body, "Started automatically");
    assert_eq!(text.actions, [("stop", "Stop recording")]);
}

#[test]
fn a_call_that_ended_says_so_without_buttons() {
    let text = call_ended_text("Design sync", Some("Zoom"));
    assert_eq!(text.summary, "Call ended. Writing your notes.");
    assert_eq!(text.body, "Recording of Design sync stopped when Zoom let go of the microphone.");
    assert!(text.actions.is_empty());
    assert!(call_ended_text("Call", None).body.contains("when the call let go"));
}

// ---- the pending set ----------------------------------------------------

fn pending_event(book: &mut Book, uid: &str, source: OfferSource, end: i64) -> String {
    let mut offer = meeting(false, true);
    offer.uid = uid.into();
    let mut p = calendar_payload(&offer, source, None);
    // One calendar for all of them, so the same `uid` is the same key.
    p.key = format!("event:cal:{uid}");
    let key = p.key.clone();
    book.push(p, Some(at(end)));
    key
}

#[test]
fn a_meeting_is_offered_once_however_it_was_noticed() {
    let mut book = Book::default();
    assert!(book.mark_offered("event:c:u", at(100), at(0)));
    assert!(!book.mark_offered("event:c:u", at(100), at(1)));
    assert!(book.mark_offered("event:c:other", at(100), at(1)));
}

#[test]
fn a_repeating_meeting_with_one_uid_is_offered_again_after_it_is_over() {
    let mut book = Book::default();
    assert!(book.mark_offered("event:c:u", at(100), at(0)));
    assert!(book.mark_offered("event:c:u", at(700), at(500)));
}

#[test]
fn a_meeting_noticed_early_by_the_microphone_can_be_offered_again_once_withdrawn() {
    let mut book = Book::default();
    assert!(book.mark_offered("event:c:u", at(100), at(0)));
    book.forget_offered("event:c:u");
    assert!(book.mark_offered("event:c:u", at(100), at(10)), "the calendar's own offer");
}

#[test]
fn an_offer_held_back_during_a_recording_is_made_after_it_if_still_on() {
    let mut book = Book::default();
    let mut offer = meeting(false, true);
    offer.uid = "b".into();
    let b = calendar_payload(&offer, OfferSource::Calendar, None);
    offer.uid = "c".into();
    let c = calendar_payload(&offer, OfferSource::Calendar, None);
    book.defer(b.clone(), Some(at(100)));
    book.defer(b.clone(), Some(at(100)));
    book.defer(c, Some(at(50)));
    let due: Vec<_> = book.take_deferred(at(60)).into_iter().map(|p| p.payload.key).collect();
    assert_eq!(due, [b.key], "held once, and the meeting already over is dropped");
    assert!(book.take_deferred(at(60)).is_empty(), "taken, not copied");
}

#[test]
fn mic_offers_are_numbered_from_one() {
    let mut book = Book::default();
    assert_eq!(book.next_mic_number(), 1);
    assert_eq!(book.next_mic_number(), 2);
}

#[test]
fn pending_offers_come_oldest_first_and_a_key_is_pending_once() {
    let mut book = Book::default();
    let a = pending_event(&mut book, "a", OfferSource::Calendar, 100);
    let b = pending_event(&mut book, "b", OfferSource::Calendar, 100);
    pending_event(&mut book, "a", OfferSource::Calendar, 100);
    let keys: Vec<_> = book.payloads(at(0)).into_iter().map(|p| p.key).collect();
    assert_eq!(keys, [a, b]);
}

#[test]
fn an_expired_offer_is_not_answerable_or_listed() {
    let mut book = Book::default();
    let key = pending_event(&mut book, "a", OfferSource::Calendar, 100);
    assert!(book.find(&key, at(99)).is_some());
    assert!(book.find(&key, at(100)).is_none());
    assert!(book.payloads(at(100)).is_empty());
    assert!(book.oldest(at(100)).is_none());
}

#[test]
fn settling_removes_only_that_offer() {
    let mut book = Book::default();
    let a = pending_event(&mut book, "a", OfferSource::Calendar, 100);
    let b = pending_event(&mut book, "b", OfferSource::Calendar, 100);
    assert!(book.remove(&a).is_some());
    assert!(book.remove(&a).is_none());
    assert_eq!(book.payloads(at(0))[0].key, b);
}

#[test]
fn the_end_of_a_call_withdraws_the_offers_it_made_and_no_others() {
    let mut book = Book::default();
    let cal = pending_event(&mut book, "cal", OfferSource::Calendar, 100);
    let mic_event = pending_event(&mut book, "mic", OfferSource::Microphone, 100);
    book.push(mic_payload(1, None, true), None);
    let gone = book.take_where(|p| p.payload.source == OfferSource::Microphone);
    let gone: Vec<_> = gone.into_iter().map(|p| p.payload.key).collect();
    assert_eq!(gone, [mic_event, "mic:1".to_string()]);
    assert_eq!(book.payloads(at(0))[0].key, cal);
    assert_eq!(book.payloads(at(0)).len(), 1);
}

#[test]
fn a_recording_starting_withdraws_everything() {
    let mut book = Book::default();
    pending_event(&mut book, "a", OfferSource::Calendar, 100);
    book.push(mic_payload(1, None, true), None);
    assert_eq!(book.take_where(|_| true).len(), 2);
    assert!(book.payloads(at(0)).is_empty());
}

#[test]
fn the_tray_names_the_oldest_offer_that_could_start_a_recording() {
    let mut book = Book::default();
    book.push(mic_payload(1, Some("Zoom".into()), false), None);
    assert!(book.oldest_ready(at(0)).is_none());
    assert!(book.oldest(at(0)).is_some());
    book.push(mic_payload(2, Some("Meet".into()), true), None);
    assert_eq!(book.oldest_ready(at(0)).unwrap().title, "Call on Meet");
}

// ---- the corner card ----------------------------------------------------

fn card(key: &str, phase: CardPhase) -> Card {
    Card { key: key.into(), phase, seconds: 15 }
}

#[test]
fn joining_the_call_moves_the_ask_on() {
    let mut inner = Inner::default();
    let key = pending_event(&mut inner.book, "u", OfferSource::Calendar, 100);
    inner.notice = Some(card(&key, CardPhase::Join));
    assert_eq!(inner.asking(&key, at(0)).map(|p| p.key), Some(key.clone()));
    assert!(inner.asking("event:cal:other", at(0)).is_none(), "another meeting's card");

    inner.notice = Some(card(&key, CardPhase::Countdown));
    assert!(inner.asking(&key, at(0)).is_none(), "counting down already");
    inner.notice = Some(card(&key, CardPhase::Ask));
    assert!(inner.asking(&key, at(0)).is_none(), "asking to take notes already");

    inner.notice = Some(card(&key, CardPhase::Join));
    inner.book.remove(&key);
    assert!(inner.asking(&key, at(0)).is_none(), "answered since");
}

#[test]
fn the_call_ending_finds_the_joined_card_to_take_back() {
    let mut inner = Inner::default();
    let key = pending_event(&mut inner.book, "u", OfferSource::Calendar, 100);
    assert!(inner.joined(at(0)).is_none(), "no card");
    inner.notice = Some(card(&key, CardPhase::Join));
    assert!(inner.joined(at(0)).is_none(), "still asking to join");
    inner.notice = Some(card(&key, CardPhase::Countdown));
    assert_eq!(inner.joined(at(0)).map(|p| p.key), Some(key.clone()));
    inner.notice = Some(card(&key, CardPhase::Ask));
    assert_eq!(inner.joined(at(0)).map(|p| p.key), Some(key.clone()));
    inner.book.remove(&key);
    assert!(inner.joined(at(0)).is_none(), "answered since");
}

#[test]
fn a_press_as_the_countdown_ends_starts_one_recording() {
    let mut inner = Inner::default();
    assert!(inner.claim_start("event:cal:u"), "the countdown");
    assert!(!inner.claim_start("event:cal:u"), "the press at the same moment");
    inner.release_start("event:cal:other");
    assert!(!inner.claim_start("event:cal:u"), "only its own start releases it");
    inner.release_start("event:cal:u");
    assert!(inner.claim_start("event:cal:u"), "tried again after a failure");
}

// ---- what the card says ---------------------------------------------------

/// Five minutes to the start, on a feed that is an hour long, in a zone
/// eight hours behind UTC.
const NOW: i64 = 1_000;

fn pacific() -> TimeZone {
    TimeZone::fixed(jiff::tz::offset(-8))
}

fn payload() -> OfferPayload {
    let mut offer = meeting(false, true);
    offer.start = at(NOW + 300);
    offer.end = at(NOW + 300 + 3_600);
    calendar_payload(&offer, OfferSource::Calendar, None)
}

fn brief_for(p: &OfferPayload) -> MeetingBrief {
    MeetingBrief {
        key: p.key.clone(),
        event_id: p.event_id.unwrap(),
        calendar_id: p.calendar_id.unwrap(),
        uid: p.uid.clone().unwrap(),
        title: p.title.clone(),
        start: p.start.unwrap(),
        end: p.end.unwrap(),
        location: None,
        summary: None,
        open: Vec::new(),
        agenda: Vec::new(),
        people: Vec::new(),
        context: Vec::new(),
        talking_points: Vec::new(),
        sources: Vec::new(),
        written: false,
        gaps: Vec::new(),
        prepared_at: at(NOW),
        tz: String::new(),
        for_you: None,
    }
}

fn person(name: &str, line: &str) -> MeetingBriefPerson {
    MeetingBriefPerson {
        name: name.into(),
        email: None,
        contact: None,
        line: line.into(),
        response: None,
    }
}

fn point(text: &str, with: &str, done: bool) -> TalkingPoint {
    TalkingPoint { task_id: TaskId::new(), text: text.into(), with: with.into(), done }
}

fn draw(phase: CardPhase, p: &OfferPayload, brief: Option<&MeetingBrief>) -> crate::panel::Panel {
    meeting_panel(phase, 12, p, brief, at(NOW), &pacific())
}

/// The buttons, with whether each is the primary one and its mark.
fn ids(panel: &crate::panel::Panel) -> Vec<(&str, &str, bool)> {
    panel.actions.iter().map(|a| (a.id.as_str(), a.label.as_str(), a.primary)).collect()
}

fn icons(panel: &crate::panel::Panel) -> Vec<Option<&str>> {
    panel.actions.iter().map(|a| a.icon.as_deref()).collect()
}

/// The card's event block, if it has one.
fn event(panel: &crate::panel::Panel) -> Option<&crate::panel::EventCard> {
    panel.blocks.iter().find_map(|b| match b {
        Block::Event(e) => Some(e),
        _ => None,
    })
}

/// The card's list headed `heading`.
fn list<'a>(panel: &'a crate::panel::Panel, heading: &str) -> &'a crate::panel::Section {
    panel
        .blocks
        .iter()
        .find_map(|b| match b {
            Block::List(s) if s.heading == heading => Some(s),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no list {heading}: {:?}", panel.blocks))
}

/// The people block's people and whether they are folded.
fn people(panel: &crate::panel::Panel) -> Option<(&[crate::panel::Person], bool)> {
    panel.blocks.iter().find_map(|b| match b {
        Block::People { people, folded, .. } => Some((people.as_slice(), *folded)),
        _ => None,
    })
}

/// What the card holds, top to bottom: each block's kind, or a list's
/// heading, and whether it is folded.
fn shape(panel: &crate::panel::Panel) -> Vec<(String, bool)> {
    panel
        .blocks
        .iter()
        .map(|b| match b {
            Block::Event(_) => ("event".to_string(), false),
            Block::People { folded, .. } => ("people".to_string(), *folded),
            Block::Text { folded, .. } => ("text".to_string(), *folded),
            Block::List(s) => (s.heading.clone(), s.folded),
            other => (format!("{other:?}"), false),
        })
        .collect()
}

fn named(shape: &[(String, bool)]) -> Vec<(&str, bool)> {
    shape.iter().map(|(name, folded)| (name.as_str(), *folded)).collect()
}

#[test]
fn the_join_card_asks_to_join_and_draws_the_meeting_as_an_event() {
    let mut p = payload();
    let card = draw(CardPhase::Join, &p, None);
    assert_eq!(card.id, p.key);
    assert_eq!(card.owner, crate::panel::Owner::Meeting);
    assert_eq!(card.kind, crate::panel::Kind::Meeting);
    assert_eq!(card.tone, crate::panel::Tone::Neutral);
    assert_eq!(card.kicker, "Meeting \u{b7} in 5 min");
    assert_eq!(card.title, "Design sync");
    assert_eq!(card.count, None);
    assert_eq!(card.body, None, "the event says when and where");
    let shown = event(&card).expect("an event");
    // 1_300 and 4_900 seconds after the epoch, eight hours behind it.
    assert_eq!(shown.when, "16:21\u{2013}17:21");
    assert_eq!(shown.date.as_deref(), Some("Today"));
    assert_eq!(shown.calendar.as_deref(), Some("Work"));
    assert_eq!((shown.place.as_deref(), shown.join.as_deref()), (None, None));
    assert!(shown.people.is_empty() && shown.rsvp.is_none());
    assert_eq!(named(&shape(&card)), [("event", false)], "no brief, nothing more");
    assert_eq!(ids(&card), [("take", "Start recording", true), ("notNow", "Not now", false)]);
    assert_eq!(icons(&card), [Some("mic"), Some("close")]);

    p.join_url = Some("https://us02web.zoom.us/j/123".into());
    let card = draw(CardPhase::Join, &p, None);
    assert_eq!(event(&card).unwrap().join.as_deref(), Some("Zoom"));
    assert_eq!(
        ids(&card),
        [
            ("take", "Start recording", false),
            ("join", "Join & start recording", true),
            ("notNow", "Not now", false),
        ]
    );
    assert_eq!(icons(&card), [Some("mic"), Some("join"), Some("close")]);
}

#[test]
fn the_countdown_card_counts_and_asks_for_attention() {
    let p = payload();
    let card = draw(CardPhase::Countdown, &p, None);
    assert_eq!(card.kicker, "Recording starts in");
    assert_eq!(card.count.as_deref(), Some("12s"));
    assert_eq!(card.tone, crate::panel::Tone::Attention);
    assert_eq!(ids(&card), [("take", "Take notes", true), ("notNow", "Cancel", false)]);
    assert_eq!(icons(&card), [Some("mic"), Some("close")]);
    assert!(event(&card).is_some(), "the event is drawn while counting too");
}

#[test]
fn the_ask_card_has_no_countdown_and_nothing_starts_by_itself() {
    let p = payload();
    let card = draw(CardPhase::Ask, &p, None);
    assert_eq!(card.kicker, "Meeting \u{b7} in 5 min");
    assert_eq!(card.count, None);
    assert_eq!(card.tone, crate::panel::Tone::Neutral);
    assert_eq!(ids(&card), [("take", "Take notes", true), ("notNow", "Not now", false)]);
    assert_eq!(icons(&card), [Some("mic"), Some("close")]);
}

#[test]
fn a_call_with_no_event_is_a_call_with_no_time() {
    let p = mic_payload(1, Some("Zoom".into()), true);
    let card = draw(CardPhase::Ask, &p, None);
    assert_eq!(card.kicker, "Call");
    assert_eq!(card.title, "Call on Zoom");
    assert_eq!(card.body, None);
    assert!(card.blocks.is_empty(), "no event to draw: {:?}", card.blocks);
}

#[test]
fn the_kicker_says_when_the_meeting_is_from_where_the_person_stands() {
    let now = at(10_000);
    assert_eq!(timing(at(10_000 + 120), now), "in 2 min");
    assert_eq!(timing(at(10_000 + 20), now), "now");
    assert_eq!(timing(at(10_000), now), "now");
    assert_eq!(timing(at(10_000 - 20), now), "now");
    assert_eq!(timing(at(10_000 + 45), now), "in 1 min");
    assert_eq!(timing(at(10_000 - 180), now), "started 3 min ago");
    assert_eq!(timing(at(10_000 + 3_600), now), "in 1 h");
    assert_eq!(timing(at(10_000 - 3_900), now), "started 1 h 5 min ago");
}

#[test]
fn the_hours_and_the_day_are_the_persons_own() {
    let p = payload();
    let utc = meeting_panel(CardPhase::Join, 0, &p, None, at(NOW), &TimeZone::UTC);
    assert_eq!(event(&utc).unwrap().when, "00:21\u{2013}01:21");
    let local = draw(CardPhase::Join, &p, None);
    assert_eq!(event(&local).unwrap().when, "16:21\u{2013}17:21");

    // 20:00 UTC on Wednesday 25 November 2026 is noon in the Pacific.
    let wednesday: jiff::Timestamp = "2026-11-25T20:00:00Z".parse().unwrap();
    let zone = pacific();
    let day = |start: &str| day_words(start.parse().unwrap(), wednesday, &zone);
    assert_eq!(day("2026-11-26T01:00:00Z"), "Today", "5 pm the same day there");
    assert_eq!(day("2026-11-26T17:00:00Z"), "Tomorrow");
    assert_eq!(day("2026-11-27T17:00:00Z"), "Fri, Nov 27");
    assert_eq!(day_words(wednesday, wednesday, &TimeZone::UTC), "Today");
}

#[test]
fn a_meeting_with_no_end_is_drawn_at_its_start() {
    let mut p = payload();
    p.end = None;
    assert_eq!(event(&draw(CardPhase::Join, &p, None)).unwrap().when, "16:21");
}

#[test]
fn where_it_is_comes_from_the_brief_and_the_service_from_the_link() {
    let mut p = payload();
    p.join_url = Some("https://meet.google.com/abc-defg-hij".into());
    let mut brief = brief_for(&p);
    let card = draw(CardPhase::Join, &p, Some(&brief));
    let shown = event(&card).unwrap();
    assert_eq!(shown.join.as_deref(), Some("Google Meet"));
    assert_eq!(shown.place, None, "the service is drawn once, as the service");

    brief.location = Some("Google Meet".into());
    let card = draw(CardPhase::Join, &p, Some(&brief));
    assert_eq!(event(&card).unwrap().place, None, "a room that is only the service");

    brief.location = Some("  Room 4B  ".into());
    brief.summary = Some("Settle the Q3 budget.".into());
    let card = draw(CardPhase::Join, &p, Some(&brief));
    let shown = event(&card).unwrap();
    assert_eq!(shown.place.as_deref(), Some("Room 4B"));
    assert_eq!(shown.join.as_deref(), Some("Google Meet"));
    assert!(card.blocks.iter().any(|b| matches!(
        b,
        Block::Text { heading: None, text, folded: false } if text == "Settle the Q3 budget."
    )));
}

#[test]
fn the_feedback_for_somebody_coming_sits_under_the_summary_open() {
    let p = payload();
    let mut brief = brief_for(&p);
    brief.summary = Some("Settle the budget.".into());
    brief.for_you = Some("Ask two open questions before you share your view.".into());
    let card = draw(CardPhase::Join, &p, Some(&brief));
    let at = |want: &dyn Fn(&Block) -> bool| card.blocks.iter().position(want);
    let summary = at(&|b| matches!(b, Block::Text { heading: None, .. })).unwrap();
    let for_you =
        at(&|b| matches!(b, Block::Text { heading: Some(h), folded: false, .. } if h == "For you"))
            .unwrap();
    assert_eq!(for_you, summary + 1);

    brief.for_you = Some("  ".into());
    let card = draw(CardPhase::Join, &p, Some(&brief));
    assert!(!card.blocks.iter().any(|b| matches!(b, Block::Text { heading: Some(_), .. })));
}

#[test]
fn a_link_with_no_room_names_its_service_and_an_unknown_one_names_nothing() {
    let mut p = payload();
    p.join_url = Some("https://teams.microsoft.com/l/meetup-join/19".into());
    let card = draw(CardPhase::Join, &p, None);
    assert_eq!(event(&card).unwrap().join.as_deref(), Some("Microsoft Teams"));
    p.join_url = Some("https://evil.example/zoom.us".into());
    let card = draw(CardPhase::Join, &p, None);
    assert_eq!(event(&card).unwrap().join, None);
}

#[test]
fn the_brief_adds_its_parts_in_the_order_that_matters() {
    let p = payload();
    let mut brief = brief_for(&p);
    brief.summary = Some("Settle the budget.".into());
    brief.talking_points = vec![point("Talk about the Q3 budget", "Jake", false)];
    brief.open = vec!["You owe Jake the revised deck".into()];
    brief.agenda = vec!["Budget".into(), "Hiring".into()];
    brief.people = vec![person("Jake", "Head of design at Acme"), person("Petra", "")];
    brief.context = vec!["Last met on 3 November about the launch.".into()];
    let card = draw(CardPhase::Join, &p, Some(&brief));
    assert_eq!(
        named(&shape(&card)),
        [
            ("event", false),
            ("people", false),
            ("text", false),
            ("To raise", false),
            ("Worth covering", false),
            ("Agenda", false),
            ("Context", true),
        ]
    );

    let raise = &list(&card, "To raise").items[0];
    assert_eq!(raise.text, "Talk about the Q3 budget");
    assert_eq!(raise.detail.as_deref(), Some("with Jake"));
    let check = raise.check.as_ref().unwrap();
    assert_eq!(check.action, format!("done:{}", brief.talking_points[0].task_id));
    assert!(!check.done);

    let (with, folded) = people(&card).unwrap();
    assert!(!folded);
    assert_eq!(with[0].name, "Jake");
    assert_eq!(with[0].detail.as_deref(), Some("Head of design at Acme"));
    assert_eq!(with[1].detail, None, "no line, no detail");
}

#[test]
fn the_people_coming_are_faces_on_the_event_with_their_answers() {
    use jatayu_core::mail::AttendeeResponse;
    let p = payload();
    let mut brief = brief_for(&p);
    brief.people = vec![
        MeetingBriefPerson {
            response: Some(AttendeeResponse::Accepted),
            email: Some("jake@acme.com".into()),
            ..person("Jake", "Head of design at Acme")
        },
        MeetingBriefPerson { response: Some(AttendeeResponse::Declined), ..person("Petra", "") },
        person("Sam", ""),
        person("  ", "nobody"),
    ];
    let card = draw(CardPhase::Join, &p, Some(&brief));
    let faces = &event(&card).unwrap().people;
    let seen: Vec<_> = faces.iter().map(|f| (f.name.as_str(), f.status)).collect();
    assert_eq!(
        seen,
        [
            ("Jake", Some(crate::panel::Rsvp::Accepted)),
            ("Petra", Some(crate::panel::Rsvp::Declined)),
            ("Sam", None),
        ],
        "a nameless entry is nobody to draw"
    );
    assert!(faces.iter().all(|f| f.detail.is_none()), "faces; the people block says who");
    assert_eq!(faces[0].email.as_deref(), Some("jake@acme.com"));
    let (with, _) = people(&card).unwrap();
    assert_eq!(with[0].status, Some(crate::panel::Rsvp::Accepted), "and there too");
    assert_eq!(rsvp_of(AttendeeResponse::NeedsAction), crate::panel::Rsvp::NeedsAction);
    assert_eq!(rsvp_of(AttendeeResponse::Tentative), crate::panel::Rsvp::Tentative);
}

#[test]
fn what_is_open_is_worth_covering_unfolded_after_what_to_raise() {
    let p = payload();
    let mut brief = brief_for(&p);
    brief.talking_points = vec![point("Talk about the Q3 budget", "Jake", false)];
    brief.open = vec![
        "You owe Jake the revised deck (you said by 21 Nov)".into(),
        "  ".into(),
        "Still open from last time: who owns the migration".into(),
    ];
    brief.agenda = vec!["Budget".into()];
    brief.context = vec!["Last met on 3 November.".into()];
    let card = draw(CardPhase::Join, &p, Some(&brief));
    assert_eq!(
        named(&shape(&card)),
        [
            ("event", false),
            ("To raise", false),
            ("Worth covering", false),
            ("Agenda", false),
            ("Context", true),
        ]
    );
    let open = list(&card, "Worth covering");
    let texts: Vec<_> = open.items.iter().map(|i| i.text.as_str()).collect();
    assert_eq!(
        texts,
        [
            "You owe Jake the revised deck (you said by 21 Nov)",
            "Still open from last time: who owns the migration"
        ],
        "a blank line is not an item"
    );
    assert!(open.items.iter().all(|i| i.check.is_none()));
}

#[test]
fn a_notification_leads_with_what_is_open_when_there_is_nothing_to_raise() {
    let p = payload();
    let mut brief = brief_for(&p);
    brief.agenda = vec!["Q3 budget".into()];
    brief.summary = Some("Settle the budget.".into());
    brief.open = vec!["".into(), "You owe Jake the deck".into()];
    assert_eq!(brief_line(&brief).as_deref(), Some("Open: You owe Jake the deck"));
    brief.talking_points = vec![point("Hiring", "Jake", false)];
    assert_eq!(brief_line(&brief).as_deref(), Some("To raise: Hiring"), "theirs, first");
    brief.talking_points.clear();
    brief.open.clear();
    assert_eq!(brief_line(&brief).as_deref(), Some("Agenda: Q3 budget"));
}

#[test]
fn a_part_with_nothing_in_it_is_left_out() {
    let p = payload();
    let mut brief = brief_for(&p);
    brief.agenda = vec!["  ".into(), "Budget".into()];
    brief.summary = Some("   ".into());
    let card = draw(CardPhase::Join, &p, Some(&brief));
    assert_eq!(named(&shape(&card)), [("event", false), ("Agenda", false)]);
    assert_eq!(list(&card, "Agenda").items.len(), 1, "a blank line is not an item");
    let bare = draw(CardPhase::Join, &p, Some(&brief_for(&p)));
    assert_eq!(named(&shape(&bare)), [("event", false)]);
}

#[test]
fn the_agenda_is_five_lines_and_many_people_are_folded() {
    let p = payload();
    let mut brief = brief_for(&p);
    brief.agenda = (1..=8).map(|n| format!("Item {n}")).collect();
    brief.people = ["A", "B", "C"].iter().map(|n| person(n, "")).collect();
    let card = draw(CardPhase::Join, &p, Some(&brief));
    let agenda = list(&card, "Agenda");
    assert_eq!(agenda.items.len(), 5);
    assert!(!agenda.folded);
    assert!(!people(&card).unwrap().1, "three people are shown");

    brief.people.push(person("D", ""));
    let card = draw(CardPhase::Join, &p, Some(&brief));
    let (with, folded) = people(&card).unwrap();
    assert!(folded, "four are folded");
    assert_eq!(with.len(), 4);
    assert_eq!(event(&card).unwrap().people.len(), 4, "every face is on the event");
}

#[test]
fn a_ticked_point_is_drawn_ticked() {
    let p = payload();
    let mut brief = brief_for(&p);
    brief.talking_points = vec![point("Budget", "Jake", true), point("Hiring", "Jake", false)];
    let card = draw(CardPhase::Ask, &p, Some(&brief));
    let done: Vec<_> =
        list(&card, "To raise").items.iter().map(|i| i.check.as_ref().unwrap().done).collect();
    assert_eq!(done, [true, false]);
}

#[test]
fn the_brief_is_drawn_on_every_face() {
    let p = payload();
    let mut brief = brief_for(&p);
    brief.agenda = vec!["Budget".into()];
    for phase in [CardPhase::Join, CardPhase::Countdown, CardPhase::Ask] {
        let card = draw(phase, &p, Some(&brief));
        assert_eq!(named(&shape(&card)), [("event", false), ("Agenda", false)], "{phase:?}");
    }
}

#[test]
fn a_card_goes_out_in_the_shape_the_page_reads() {
    let p = payload();
    let mut brief = brief_for(&p);
    brief.agenda = vec!["Budget".into()];
    let json = serde_json::to_value(draw(CardPhase::Join, &p, Some(&brief))).unwrap();
    assert_eq!(json["kind"], "meeting");
    assert_eq!(json["blocks"][0]["type"], "event");
    assert_eq!(json["blocks"][0]["when"], "16:21\u{2013}17:21");
    assert_eq!(json["blocks"][1]["type"], "list");
    assert_eq!(json["actions"][0]["icon"], "mic");
    assert!(json.get("body").is_none(), "absent, not null");
}

// ---- what the card is made from ---------------------------------------------

#[test]
fn a_card_is_drawn_from_the_offer_the_face_and_the_brief_kept() {
    let mut inner = Inner::default();
    let key = pending_event(&mut inner.book, "u", OfferSource::Calendar, 10_000);
    let zone = pacific();
    assert!(inner.panel(&key, at(NOW), &zone).is_none(), "no card up");

    inner.notice = Some(card(&key, CardPhase::Join));
    assert_eq!(inner.panel(&key, at(NOW), &zone).unwrap().id, key);
    assert!(inner.panel("event:cal:other", at(NOW), &zone).is_none(), "another offer's card");
    assert!(inner.panel(&key, at(10_000), &zone).is_none(), "the meeting is over");

    let mut brief = brief_for(&inner.book.find(&key, at(NOW)).unwrap().payload);
    brief.agenda = vec!["Budget".into()];
    brief.key = key.clone();
    inner.keep_brief(brief, at(NOW));
    let panel = inner.panel(&key, at(NOW), &zone).unwrap();
    assert_eq!(list(&panel, "Agenda").items[0].text, "Budget");

    inner.book.remove(&key);
    assert!(inner.panel(&key, at(NOW), &zone).is_none(), "answered since");
}

#[test]
fn a_tick_changes_the_seconds_and_nothing_else_and_only_for_its_own_countdown() {
    let mut inner = Inner::default();
    let key = pending_event(&mut inner.book, "u", OfferSource::Calendar, 10_000);
    let zone = pacific();
    inner.notice = Some(card(&key, CardPhase::Countdown));
    inner.countdown_gen = 7;

    let first = inner.tick(&key, 7, 9, at(NOW), &zone).unwrap();
    assert_eq!(first.count.as_deref(), Some("9s"));
    let second = inner.tick(&key, 7, 8, at(NOW), &zone).unwrap();
    assert_eq!(second.count.as_deref(), Some("8s"));
    assert_eq!(Panel { count: None, ..first }, Panel { count: None, ..second });
    assert_eq!(inner.notice.as_ref().unwrap().seconds, 8, "kept, for a redraw by a brief");

    assert!(inner.tick(&key, 6, 7, at(NOW), &zone).is_none(), "a countdown since replaced");
    assert!(inner.tick("event:cal:other", 7, 7, at(NOW), &zone).is_none());
    inner.notice = None;
    assert!(inner.tick(&key, 7, 7, at(NOW), &zone).is_none(), "cancelled");
}

// ---- briefs kept ----------------------------------------------------------------

#[test]
fn a_brief_is_kept_for_its_offer_and_a_fresher_one_replaces_it() {
    let mut inner = Inner::default();
    let p = payload();
    let mut brief = brief_for(&p);
    inner.keep_brief(brief.clone(), at(NOW));
    assert!(inner.briefs.contains_key(&p.key));
    brief.agenda = vec!["Budget".into()];
    inner.keep_brief(brief, at(NOW));
    assert_eq!(inner.briefs.len(), 1);
    assert_eq!(inner.briefs[&p.key].agenda, ["Budget"]);
}

#[test]
fn a_brief_for_a_meeting_that_is_over_is_not_kept_and_clears_the_old() {
    let mut inner = Inner::default();
    let p = payload();
    let end = p.end.unwrap().as_second();
    inner.keep_brief(brief_for(&p), at(NOW));
    let mut other = brief_for(&p);
    other.key = "event:cal:other".into();
    other.end = at(NOW + 10);
    inner.keep_brief(other.clone(), at(NOW));
    assert_eq!(inner.briefs.len(), 2);

    // The other meeting has ended by now, and a brief for one that has
    // is not worth keeping either.
    inner.keep_brief(other, at(NOW + 20));
    assert_eq!(inner.briefs.keys().collect::<Vec<_>>(), [&p.key], "only the one still on");
    inner.keep_brief(brief_for(&p), at(end + 1));
    assert!(inner.briefs.is_empty());
}

#[test]
fn a_point_ticked_on_the_card_is_ticked_in_the_brief() {
    let mut inner = Inner::default();
    let p = payload();
    let mut brief = brief_for(&p);
    brief.talking_points = vec![point("Budget", "Jake", false), point("Hiring", "Jake", true)];
    let (budget, hiring) = (brief.talking_points[0].task_id, brief.talking_points[1].task_id);
    inner.keep_brief(brief, at(NOW));

    assert_eq!(inner.point(&p.key, budget), Some(false));
    assert_eq!(inner.point(&p.key, hiring), Some(true));
    assert_eq!(inner.point(&p.key, TaskId::new()), None, "not on this card");
    assert_eq!(inner.point("event:cal:other", budget), None, "not this card's brief");

    inner.tick_point(&p.key, budget);
    assert_eq!(inner.point(&p.key, budget), Some(true));
    inner.tick_point("event:cal:other", budget);
}

#[test]
fn a_talking_points_action_names_its_task() {
    let task = TaskId::new();
    assert_eq!(point_of(&format!("done:{task}")), Some(task));
    assert_eq!(point_of("done:not-an-id"), None);
    assert_eq!(point_of("done:"), None);
    assert_eq!(point_of("take"), None);
}

#[test]
fn completing_a_task_edits_what_the_service_sent_and_loses_nothing_of_it() {
    let open = jatayu_core::Task::new("Talk about the Q3 budget");
    let mut sent = serde_json::to_value(&open).unwrap();
    // A field a newer vault's task has and this build does not.
    sent["raisedAt"] = json!({ "room": "4B" });

    mark_done(&mut sent, at(5_000)).unwrap();
    assert_eq!(sent["raisedAt"], json!({ "room": "4B" }), "kept");
    assert_eq!(sent["status"], "done");

    // The same task as `set_status` would have made it, but for the time.
    let done: jatayu_core::Task = serde_json::from_value(sent).unwrap();
    let mut expected = open.clone();
    expected.set_status(TaskStatus::Done);
    assert_eq!(done.status, expected.status);
    assert_eq!(done.completed_at, Some(at(5_000)));
    assert_eq!(done.updated_at, at(5_000));
    let rest = jatayu_core::Task {
        completed_at: None,
        updated_at: open.updated_at,
        status: open.status,
        ..done
    };
    assert_eq!(rest, open, "nothing else changed");
}

#[test]
fn a_task_that_was_finished_already_keeps_the_day_it_was() {
    let mut sent = serde_json::to_value(jatayu_core::Task::new("x")).unwrap();
    sent["status"] = json!("done");
    sent["completedAt"] = json!(at(2_000));
    mark_done(&mut sent, at(9_000)).unwrap();
    assert_eq!(sent["completedAt"], json!(at(2_000)));
    assert_eq!(sent["updatedAt"], json!(at(9_000)));
    assert!(mark_done(&mut json!("not a task"), at(9_000)).is_err());
}

// ---- what the notification says of a brief ------------------------------------------

#[test]
fn a_notification_names_who_is_coming_and_the_first_thing_to_cover() {
    let p = payload();
    let mut brief = brief_for(&p);
    assert_eq!(brief_line(&brief), None, "nothing to say");
    brief.people = vec![person("Jake", "x"), person("Petra", "")];
    assert_eq!(brief_line(&brief).as_deref(), Some("With Jake, Petra"));
    brief.agenda = vec!["".into(), "Q3 budget".into(), "Hiring".into()];
    assert_eq!(brief_line(&brief).as_deref(), Some("With Jake, Petra \u{b7} Agenda: Q3 budget"));
    brief.summary = Some("Settle the budget.".into());
    assert_eq!(
        brief_line(&brief).as_deref(),
        Some("With Jake, Petra \u{b7} Agenda: Q3 budget"),
        "the agenda before the summary"
    );
    brief.agenda.clear();
    assert_eq!(brief_line(&brief).as_deref(), Some("With Jake, Petra \u{b7} Settle the budget."));
}

#[test]
fn what_the_person_promised_to_raise_comes_before_the_agenda() {
    let p = payload();
    let mut brief = brief_for(&p);
    brief.agenda = vec!["Q3 budget".into()];
    brief.talking_points = vec![point("Pay rise", "Jake", true), point("Hiring", "Jake", false)];
    assert_eq!(brief_line(&brief).as_deref(), Some("To raise: Hiring"), "the first open one");
    brief.talking_points[1].done = true;
    assert_eq!(brief_line(&brief).as_deref(), Some("Agenda: Q3 budget"), "none left to raise");
}

#[test]
fn a_long_brief_is_cut_to_fit_a_banner() {
    let p = payload();
    let mut brief = brief_for(&p);
    brief.people = ["Ann", "Bob", "Cat", "Dee", "Eve"].iter().map(|n| person(n, "")).collect();
    brief.agenda = vec!["word ".repeat(60)];
    let line = brief_line(&brief).unwrap();
    assert!(line.starts_with("With Ann, Bob, Cat +2 \u{b7} Agenda: word"));
    assert!(line.chars().count() <= NOTICE_LINE_CHARS, "{line}");
    assert!(line.ends_with('\u{2026}'));
    assert_eq!(shorten("  short  ", 10), "short");
}

#[test]
fn a_notification_carries_the_brief_under_what_it_already_says() {
    let p = payload();
    let mut brief = brief_for(&p);
    brief.people = vec![person("Jake", ""), person("Petra", "")];
    brief.agenda = vec!["Q3 budget".into()];
    let line = "With Jake, Petra \u{b7} Agenda: Q3 budget";

    let ask = notice_text(&p, Some(&brief));
    assert_eq!(ask.body, format!("Work \u{b7} starting now\n{line}"));
    assert_eq!(keys(&ask), ["take", "notNow"], "the buttons are the same");

    let mut not_ready = meeting(false, false);
    not_ready.start = p.start.unwrap();
    let setup =
        notice_text(&calendar_payload(&not_ready, OfferSource::Calendar, None), Some(&brief));
    assert_eq!(
        setup.body,
        format!("Work \u{b7} starting now. Meeting notes aren’t set up yet.\n{line}")
    );

    let auto = automatic_notice_text(&p, Some(&brief));
    assert_eq!(auto.body, format!("Started automatically\n{line}"));

    assert_eq!(notice_text(&p, Some(&brief_for(&p))).body, "Work \u{b7} starting now");
}
