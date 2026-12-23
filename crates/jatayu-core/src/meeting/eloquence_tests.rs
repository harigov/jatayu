use super::*;
use crate::id::{NoteId, TranscriptId};
use crate::meeting::parts::TranscriptPart;
use crate::meeting::{Attribution, Speaker};

const OWNER: u16 = 0;
const OTHER: u16 = 1;

fn speaker(key: u16, how: Attribution) -> Speaker {
    Speaker {
        key,
        label: format!("Speaker {key}"),
        email: None,
        voiceprint_id: None,
        how,
        centroid: Vec::new(),
        embedding_model: String::new(),
    }
}

/// `n` words, each its own: `w7-0 w7-1 ...`.
fn saying(tag: usize, n: usize) -> String {
    (0..n).map(|i| format!("w{tag}-{i}")).collect::<Vec<_>>().join(" ")
}

/// A finished part of a call, so that lines of the owner's alone are theirs.
fn call_part() -> TranscriptPart {
    TranscriptPart {
        recording_id: None,
        offset_ms: 0,
        started_at: Timestamp::UNIX_EPOCH,
        ended_at: None,
        tz: "UTC".into(),
        is_final: true,
        in_room: false,
        recogniser: String::new(),
        call_app: Some("Zoom".into()),
        machine: None,
        invited: None,
        series: None,
        mic: None,
        mic_speech: None,
        system_speech: None,
    }
}

fn transcript(lines: &[(u16, String)]) -> Transcript {
    let now = Timestamp::UNIX_EPOCH;
    Transcript {
        id: TranscriptId::new(),
        note_id: NoteId::new(),
        recording_id: None,
        language: None,
        backend: String::new(),
        speakers: vec![speaker(OWNER, Attribution::Owner), speaker(OTHER, Attribution::Unknown)],
        segments: lines
            .iter()
            .enumerate()
            .map(|(i, (who, text))| Segment {
                start_ms: i as u64 * 1_000,
                end_ms: i as u64 * 1_000 + 900,
                speaker: *who,
                text: text.clone(),
                level_db: None,
                pitch: None,
            })
            .collect(),
        room: false,
        parts: vec![call_part()],
        eloquence: None,
        eloquence_check: None,
        left_out: false,
        created_at: now,
        updated_at: now,
    }
}

/// `turns` turns of the owner's, each one line of `words`, each after a
/// question of somebody else's.
fn meeting(turns: usize, words: usize) -> Transcript {
    let lines: Vec<(u16, String)> = (0..turns)
        .flat_map(|i| [(OTHER, format!("and then {i}?")), (OWNER, saying(i, words))])
        .collect();
    transcript(&lines)
}

#[test]
fn under_four_hundred_words_there_is_no_sample() {
    assert_eq!(sample(&meeting(1, 399)), None);
    assert_eq!(sample(&meeting(1, 400)).map(|s| s.words()), Some(400));
    assert_eq!(sample(&transcript(&[])), None);
}

#[test]
fn a_room_or_nobody_as_the_owner_is_not_sampled() {
    let mut room = meeting(10, 60);
    room.room = true;
    assert_eq!(sample(&room), None);
    let mut nobody = meeting(10, 60);
    nobody.speakers[0].how = Attribution::Unknown;
    assert_eq!(sample(&nobody), None);
}

#[test]
fn a_short_meeting_is_taken_whole_with_what_was_said_before_each_turn() {
    let s = sample(&meeting(10, 60)).unwrap();
    assert_eq!(s.words(), 600);
    let message = s.message();
    assert_eq!(message.matches("OWNER: ").count(), 10);
    assert!(message.contains("OTHERS (context, not to be judged): and then 3?\nOWNER: w3-0 "));
    assert!(message.contains(crate::prompt::UNTRUSTED_OPEN));
}

#[test]
fn a_long_meeting_is_sampled_from_start_to_end_in_order() {
    let t = meeting(120, 20);
    let s = sample(&t).unwrap();
    assert!((MIN_WORDS..=MAX_WORDS).contains(&s.words()), "{}", s.words());
    assert_eq!(Some(&s), sample(&t).as_ref(), "the same every time");
    let taken: Vec<usize> = s
        .blocks
        .iter()
        .flat_map(|b| &b.lines)
        .map(|l| l[1..l.find('-').unwrap()].parse().unwrap())
        .collect();
    assert!(taken.is_sorted());
    // Twenty of the hundred and twenty turns are in each stretch.
    for stretch in 0..6 {
        assert!(taken.iter().any(|t| t / 20 == stretch), "nothing from stretch {stretch}");
    }
}

#[test]
fn the_longer_turns_are_the_ones_taken() {
    let lines: Vec<(u16, String)> = (0..120)
        .flat_map(|i| {
            let words = if i % 10 == 5 { 90 } else { 8 };
            [(OTHER, "right".to_string()), (OWNER, saying(i, words))]
        })
        .collect();
    let s = sample(&transcript(&lines)).unwrap();
    let longest = s.blocks.iter().filter(|b| words::count(&b.lines[0]) == 90).count();
    assert!(longest >= 6, "{longest} of the long turns");
}

#[test]
fn one_long_turn_gives_whole_lines_from_all_along_it() {
    let lines: Vec<(u16, String)> = (0..100).map(|i| (OWNER, saying(i, 25))).collect();
    let s = sample(&transcript(&lines)).unwrap();
    assert!((MIN_WORDS..=MAX_WORDS).contains(&s.words()), "{}", s.words());
    let taken: Vec<&String> = s.blocks.iter().flat_map(|b| &b.lines).collect();
    assert!(taken.iter().all(|l| words::count(l) == 25), "whole lines");
    assert!(taken.first().unwrap().starts_with("w0-"));
    assert!(taken.iter().any(|l| l.starts_with("w84-") || l.starts_with("w83-")));
}

#[test]
fn words_all_at_one_end_of_a_meeting_are_still_sampled() {
    let mut lines: Vec<(u16, String)> = (0..40).map(|i| (OTHER, saying(i, 50))).collect();
    lines.extend((0..30).map(|i| (OWNER, saying(100 + i, 30))));
    let s = sample(&transcript(&lines)).unwrap();
    assert!((MIN_WORDS..=MAX_WORDS).contains(&s.words()), "{}", s.words());
    // The context is the last forty words said before the turn.
    assert_eq!(words::count(&s.blocks[0].before), 40);
    assert!(s.blocks[0].before.ends_with("w39-49"));
}

#[test]
fn a_few_very_long_lines_still_reach_the_fewest_words() {
    let lines: Vec<(u16, String)> = (0..3).map(|i| (OWNER, saying(i, 500))).collect();
    assert_eq!(sample(&transcript(&lines)).map(|s| s.words()), Some(500));
}

#[test]
fn context_in_a_script_without_spaces_is_cut_by_character() {
    assert_eq!(last_words("\u{65e5}\u{672c}\u{8a9e}\u{3067}\u{3059}", 2), "\u{3067}\u{3059}");
    assert_eq!(last_words("one two three", 2), "two three");
    assert_eq!(last_words("", 2), "");
}

fn answer(quote: &str) -> Value {
    let area = json!({ "quote": quote, "score": 6, "why": "Plain." });
    json!({
        "clarity": area, "concision": area, "structure": area, "wording": area,
        "suggestion": "Lead with the answer.",
    })
}

fn judged() -> Sample {
    let mut lines = vec![(OTHER, "Can we ship it on the second Friday?".to_string())];
    lines.push((OWNER, "Well, I think we can ship".to_string()));
    lines.push((OWNER, "it on Friday, yes.".to_string()));
    lines.extend((0..8).map(|i| (OWNER, saying(i, 50))));
    sample(&transcript(&lines)).unwrap()
}

#[test]
fn a_quote_is_read_past_case_punctuation_spacing_and_a_line_break() {
    let s = judged();
    let kept = parse(&answer("\"we can SHIP it on   friday\""), &s).unwrap();
    assert_eq!(kept.areas[0].quote, "we can SHIP it on   friday");
    let e = kept.into_eloquence("m".into(), Timestamp::UNIX_EPOCH);
    assert_eq!(e.overall(), 6.0);
    assert_eq!(e.method(), "m/rubric.1");
    assert_eq!(e.judged_from, s.judged_from());
    assert_eq!(e.suggestion, "Lead with the answer.");
    assert!(parse(&answer("OWNER: we can ship it"), &s).is_ok());
}

#[test]
fn a_quote_that_is_not_the_owners_fails_the_answer() {
    let s = judged();
    for quote in [
        // Somebody else's words.
        "ship it on the second Friday",
        // Nobody's.
        "we will ship it on Monday",
        // Too short to show anything.
        "I think",
        "",
        // Words of theirs from two different places.
        "Well, I think we can ship it on Friday, yes, w5-0 w5-1",
    ] {
        let refused = parse(&answer(quote), &s).unwrap_err();
        assert_eq!(refused, "the quote for clarity is not the owner's words", "{quote:?}");
    }
    // One bad quote among four is enough.
    let mut one = answer("we can ship it");
    one["wording"]["quote"] = json!("on the second Friday");
    assert!(parse(&one, &s).unwrap_err().contains("wording"));
}

#[test]
fn a_score_outside_the_scale_is_refused_and_one_inside_kept_to_half_a_mark() {
    let s = judged();
    let with = |score: Value| {
        let mut a = answer("we can ship it");
        a["structure"]["score"] = score;
        parse(&a, &s).map(|j| j.scores()[2])
    };
    for bad in [json!(0.5), json!(0), json!(10.5), json!(-3), json!(11), json!("7"), json!(null)] {
        assert!(with(bad.clone()).is_err(), "{bad}");
    }
    assert_eq!(with(json!(1)), Ok(1.0));
    assert_eq!(with(json!(10)), Ok(10.0));
    assert_eq!(with(json!(6.3)), Ok(6.5));
    assert_eq!(with(json!(6.2)), Ok(6.0));
}

#[test]
fn an_answer_missing_an_area_is_refused_and_a_long_suggestion_dropped() {
    let s = judged();
    let mut missing = answer("we can ship it");
    missing.as_object_mut().unwrap().remove("concision");
    assert_eq!(parse(&missing, &s).unwrap_err(), "no concision");
    assert!(parse(&json!("seven"), &s).is_err());

    let mut long = answer("we can ship it");
    long["suggestion"] = json!(saying(1, 41));
    assert_eq!(parse(&long, &s).unwrap().suggestion, "");
}

#[test]
fn a_score_is_held_back_until_rated_or_trusted() {
    let mut t = meeting(10, 60);
    let s = sample(&t).unwrap();
    let kept = parse(&answer("w1-0 w1-1 w1-2"), &s).unwrap();
    assert!(!held_back(&t, None), "no score");
    let score = kept.into_eloquence("m".into(), Timestamp::UNIX_EPOCH);
    let method = score.method();
    t.eloquence = Some(score);
    assert!(held_back(&t, None));
    assert!(held_back(&t, Some("another/rubric.1")), "made another way");
    assert!(!held_back(&t, Some(&method)));
    t.eloquence_check = Some(EloquenceCheck { again: Some([5.0; 4]), own: None, seen: false });
    assert!(held_back(&t, None));
    t.eloquence_check = Some(EloquenceCheck { again: None, own: Some(4), seen: false });
    assert!(!held_back(&t, None));
}

/// A meeting whose four areas are spread around `overall`, scored again
/// `off` higher, and rated `own`.
fn checked(overall: f64, off: f64, own: Option<u8>) -> Checked {
    let first = [overall - 0.5, overall + 0.5, overall, overall];
    Checked { first, again: first.map(|s| s + off), own }
}

/// Thirty meetings from 3 to 8, rated in the same order.
fn good() -> Vec<Checked> {
    (0..30).map(|i| checked(3.0 + (i % 6) as f64, 0.0, Some(3 + (i % 6) as u8))).collect()
}

#[test]
fn a_check_with_everything_in_order_passes() {
    let r = report(&good(), 40);
    assert!(r.passed, "{:?}", r.short_on);
    assert_eq!((r.meetings, r.rated, r.repeat, r.all_one_number), (30, 30, 0.0, 0.0));
    assert!((r.agreement.unwrap() - 1.0).abs() < 1e-9);
}

#[test]
fn nearly_all_of_thirty_meetings_are_needed_and_twelve_of_fewer() {
    assert!(report(&good()[..25], 30).passed, "five newer ones do not undo a check");
    assert!(!report(&good()[..24], 30).passed);
    assert!(report(&good()[..24], 29).passed);
    assert!(report(&good()[..12], 20).passed);
    let eleven = report(&good()[..11], 20);
    assert_eq!(eleven.short_on.len(), 2, "scored and rated: {:?}", eleven.short_on);
}

#[test]
fn twelve_of_them_have_to_be_rated() {
    let rated = |n: usize| {
        let mut m = good();
        m.iter_mut().skip(n).for_each(|m| m.own = None);
        report(&m, 30)
    };
    assert!(rated(12).passed, "{:?}", rated(12).short_on);
    assert!(!rated(11).passed);
    assert_eq!(rated(11).rated, 11);
}

#[test]
fn meetings_have_to_differ_twice_as_much_as_two_scorings_of_one() {
    // Overalls 5, 6 and 7 ten times each: the middle difference between two
    // is one mark.
    let three = |off: f64| {
        let m: Vec<Checked> =
            (0..30).map(|i| checked(5.0 + (i % 3) as f64, off, Some(5 + (i % 3) as u8))).collect();
        report(&m, 30)
    };
    assert_eq!(three(0.5).spread, 1.0);
    assert!(three(0.5).passed, "{:?}", three(0.5).short_on);
    assert!(!three(0.625).passed);
    assert_eq!(three(-0.625).repeat, 0.625);
}

#[test]
fn meetings_have_to_differ_by_half_a_mark_however_steady_the_scoring() {
    let apart = |by: f64| {
        let m: Vec<Checked> = (0..30)
            .map(|i| checked(5.0 + if i % 2 == 0 { 0.0 } else { by }, 0.0, Some(5 + (i % 2) as u8)))
            .collect();
        report(&m, 30)
    };
    // Of the pairs, 225 differ and 210 do not, so the middle one differs.
    assert_eq!(apart(0.5).spread, 0.5);
    assert!(apart(0.5).passed, "{:?}", apart(0.5).short_on);
    assert!(!apart(0.375).passed);
}

#[test]
fn the_order_has_to_agree_with_the_owners() {
    let mut backwards = good();
    backwards.iter_mut().for_each(|m| m.own = m.own.map(|o| 11 - o));
    let r = report(&backwards, 30);
    assert!((r.agreement.unwrap() + 1.0).abs() < 1e-9);
    assert_eq!(r.short_on.len(), 1, "{:?}", r.short_on);

    // With ties: ranks 1.5 1.5 3 4 against 1 2 3 4 is 4.5 over the root of
    // 4.5 times 5.
    let tied = spearman(&[1.0, 1.0, 2.0, 3.0], &[1.0, 2.0, 3.0, 4.0]).unwrap();
    assert!((tied - (4.5f64 / 5.0).sqrt()).abs() < 1e-9, "{tied}");
}

#[test]
fn the_four_areas_may_be_one_number_in_half_of_the_meetings_and_no_more() {
    let flat = |n: usize| {
        let mut m = good();
        for m in m.iter_mut().take(n) {
            let overall = mean(&m.first);
            m.first = [overall; 4];
            m.again = [overall; 4];
        }
        report(&m, 30)
    };
    assert!(flat(15).passed, "{:?}", flat(15).short_on);
    assert!(!flat(16).passed);
    assert_eq!(flat(15).all_one_number, 0.5);
}

#[test]
fn scores_all_the_same_tell_nothing() {
    let m = vec![checked(6.0, 0.0, Some(6)); 30];
    let r = report(&m, 30);
    assert_eq!((r.spread, r.repeat, r.agreement), (0.0, 0.0, None));
    assert!(!r.passed);
    assert_eq!(r.short_on.len(), 2, "too alike, and no order: {:?}", r.short_on);
}

#[test]
fn ratings_all_the_same_give_no_order_to_agree_with() {
    let mut m = good();
    m.iter_mut().for_each(|m| m.own = Some(7));
    let r = report(&m, 30);
    assert_eq!(r.agreement, None);
    assert_eq!(r.short_on.len(), 1, "{:?}", r.short_on);
}

#[test]
fn a_check_of_nothing_says_so_without_dividing_by_it() {
    let r = report(&[], 0);
    assert_eq!((r.meetings, r.rated, r.spread, r.repeat, r.all_one_number), (0, 0, 0.0, 0.0, 0.0));
    assert!(!r.passed);
}

#[test]
fn a_microphone_alone_that_nothing_says_was_a_call_is_not_judged() {
    let mut t = transcript(&[(OWNER, saying(1, 500))]);
    let score = parse(&answer("w1-0 w1-1 w1-2"), &sample(&t).unwrap())
        .unwrap()
        .into_eloquence("m".into(), Timestamp::UNIX_EPOCH);
    t.eloquence = Some(score);
    assert!(held_back(&t, None));

    t.parts[0].call_app = None;
    assert_eq!(sample(&t), None);
    assert_eq!(judged_from(&t), "");
    assert!(!held_back(&t, None), "nothing is shown, so nothing is to be rated first");
    let method = t.eloquence.as_ref().map(Eloquence::method);
    assert_eq!(crate::meeting::speaking::for_interface(t, method.as_deref()).eloquence, None);
}
