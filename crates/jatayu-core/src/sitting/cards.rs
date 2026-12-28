//! The cards of a phone's lock screen: the step somebody is on and those after
//! it, in words ready to show. The phone moves through them by itself as its
//! buttons are pressed, with the app asleep and no signal, so they are made
//! here by pressing Done on a copy of the sitting.

use jiff::{SignedDuration, Timestamp};
use serde::Serialize;

use super::{Act, Amount, STRETCH_LEAD_SECONDS, SessionLook, Sitting, StampedAct, Step, StepKind};
use crate::health::Metric;
use crate::health::units::from_canonical;
use crate::id::SittingId;

/// The most cards handed to a phone at once: a long workout with every lift
/// warmed up for, since a phone with no signal gets no more.
const MAX_CARDS: usize = 160;
/// All that is said when the phone is to show no words.
const HIDDEN: &str = "Session in progress";

/// A sitting as a lock screen shows it.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SittingCards {
    pub sitting: SittingId,
    pub rev: u32,
    pub name: String,
    pub look: SessionLook,
    /// When it began, later by the time it was paused: the phone counts from
    /// here.
    pub started_at: Timestamp,
    pub paused_at: Option<Timestamp>,
    /// The end of the clock on the first card, when one is running.
    pub ends_at: Option<Timestamp>,
    /// Whether the alarm at the end of a clock makes a sound.
    pub sound: bool,
    /// From the current step on. Empty once there is nothing left but to finish.
    pub cards: Vec<SittingCard>,
}

/// One step, as a lock screen shows it. Words that do not apply are empty.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SittingCard {
    pub step: u32,
    pub kind: StepKind,
    pub title: String,
    pub place: String,
    /// The number worth reading from across a room, and its unit.
    pub big: String,
    pub unit: String,
    pub line: String,
    /// "3 of 5", for a status bar.
    pub chip: String,
    pub reps: Option<u32>,
    pub seconds: Option<u32>,
    /// Whether the phone goes on by itself when `seconds` are up.
    pub moves_on: bool,
    /// What the main button says. A question's opens the app, where the
    /// answer is written, and does not end the step.
    pub button: String,
    /// The card Skip leads to; none when it leads past the last one.
    pub after_skip: Option<usize>,
    pub done: usize,
    pub total: usize,
    /// What the phone says when this card's clock runs out, with the app
    /// asleep. None for a card with no clock of its own.
    pub alarm: Option<SittingAlarm>,
}

/// The words of the alarm at the end of a card's clock.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SittingAlarm {
    pub title: String,
    pub body: String,
}

/// The cards of `sitting` at `now`. With `hide` they say nothing of what the
/// session is; `sound`, whether its alarms are heard.
pub fn cards(
    sitting: &Sitting,
    now: Timestamp,
    pounds: bool,
    hide: bool,
    sound: bool,
) -> SittingCards {
    let mut walk = sitting.clone();
    walk.settle(now);
    let ends_at = walk.clock.map(|c| c.ends_at);
    let paused_at = walk.paused_at;
    let paused_seconds = i64::from(walk.paused_seconds);
    let mut cards: Vec<SittingCard> = Vec::new();
    // The step a skip from each card leads to, found among the cards at the end.
    let mut skips = Vec::new();
    while cards.len() < MAX_CARDS
        && let Some(id) = walk.current
        && let Some(step) = walk.step(id)
    {
        let done = pressed(&walk, Act::Done { step: id, did: None }, now);
        let mut card = card(&walk, step, done.current_step(), pounds);
        // Only the first card can have a clock that has been running.
        if cards.is_empty()
            && let Some(clock) = walk.clock
        {
            card.seconds = Some(clock.seconds);
            if clock.ends_at <= now && walk.paused_at.is_none() {
                time_is_up(&mut card, &walk, step, done.current_step(), pounds);
            }
        }
        if hide {
            hide_words(&mut card, &walk, id);
        }
        cards.push(card);
        skips.push(pressed(&walk, Act::Skip { step: id }, now).current);
        if done.current == walk.current {
            break;
        }
        walk = done;
    }
    for i in 0..cards.len() {
        cards[i].after_skip = cards.iter().position(|c| Some(c.step) == skips[i]);
        cards[i].alarm = alarm(&cards[i], cards.get(i + 1), sitting, hide);
    }
    SittingCards {
        sitting: sitting.id,
        rev: sitting.rev,
        name: if hide { HIDDEN.to_string() } else { sitting.name.clone() },
        // Its picture and colour say as much as its name.
        look: if hide { SessionLook::Other } else { sitting.look },
        started_at: walk.started_at + SignedDuration::from_secs(paused_seconds),
        paused_at,
        ends_at,
        sound,
        cards,
    }
}

/// A copy of `sitting` with `act` pressed on it.
fn pressed(sitting: &Sitting, act: Act, now: Timestamp) -> Sitting {
    let mut next = sitting.clone();
    next.act(&StampedAct::new(format!("card-{}", sitting.rev), now, act));
    next
}

/// The card of `step`, with `then` the step Done leads to.
fn card(sitting: &Sitting, step: &Step, then: Option<&Step>, pounds: bool) -> SittingCard {
    let amount = step.amount.filter(|_| step.kind == StepKind::Set);
    let (big, unit) = amount.map_or_else(Default::default, |a| figure(a, pounds));
    // A stretch starts its own clock, as any step with a time does, so to a
    // phone it is one.
    let stretch = sitting.is_stretch(step);
    let timed = step.kind == StepKind::Do && step.seconds.is_some();
    // A rest is counted as the step it is the rest before.
    let counted = if step.is_rest() { then } else { Some(step) };
    SittingCard {
        step: step.id,
        kind: if stretch { StepKind::Do } else { step.kind },
        title: step.what.clone(),
        place: if step.is_rest() {
            match then {
                Some(next) => format!("Then {}", next_words(step, next, pounds)),
                None => sitting.name.clone(),
            }
        } else {
            joined(&count_words(sitting, step), &sitting.name)
        },
        big,
        unit,
        line: match amount {
            Some(a) if a.weight_kg.is_some() && a.reps.is_some() => {
                format!("{} reps", amount_words(a, pounds))
            }
            Some(a) => amount_words(a, pounds),
            None => step.how.clone(),
        },
        chip: counted
            .and_then(|s| count(sitting, s))
            .map_or_else(String::new, |(n, of)| format!("{n} of {of}")),
        reps: amount.and_then(|a| a.reps),
        // A set held for a time waits to be told to start its clock. A stretch
        // has the moment to get into it first.
        seconds: if stretch {
            step.seconds.map(|s| s + STRETCH_LEAD_SECONDS)
        } else {
            step.seconds.filter(|_| matches!(step.kind, StepKind::Rest | StepKind::Do))
        },
        moves_on: step.is_rest(),
        button: if step.is_rest() {
            "Skip rest"
        } else if step.kind == StepKind::Ask {
            "Answer"
        } else if timed {
            "Next step"
        } else {
            "Done"
        }
        .to_string(),
        after_skip: None,
        done: sitting.done(),
        total: sitting.work().count(),
        alarm: None,
    }
}

/// What is said when `card`'s clock runs out, with `next` the card after it: a
/// rest says what follows, a timed step that its time is up.
fn alarm(
    card: &SittingCard,
    next: Option<&SittingCard>,
    sitting: &Sitting,
    hide: bool,
) -> Option<SittingAlarm> {
    let (title, body) = match card.kind {
        StepKind::Rest => next.map(|n| (n.title.clone(), n.place.clone()))?,
        StepKind::Do if card.seconds.is_some() => {
            let what = lower_first(&sitting.step(card.step)?.what);
            (format!("Time’s up: {what}"), card.place.clone())
        }
        _ => return None,
    };
    Some(if hide {
        SittingAlarm { title: "Time’s up".to_string(), body: HIDDEN.to_string() }
    } else {
        SittingAlarm { title, body }
    })
}

/// A step that waits to be ended, past the end of its clock.
fn time_is_up(
    card: &mut SittingCard,
    sitting: &Sitting,
    step: &Step,
    then: Option<&Step>,
    pounds: bool,
) {
    card.title = format!("Time’s up: {}", lower_first(&step.what));
    card.place = match then {
        // The other side has the same name.
        Some(next) if next.kind == StepKind::Set => {
            format!("Then {}", next_words(step, next, pounds))
        }
        Some(next) => {
            joined(&format!("Then {}", lower_first(&next.what)), &count_words(sitting, step))
        }
        None => return,
    };
}

fn hide_words(card: &mut SittingCard, sitting: &Sitting, id: u32) {
    // The place of this step among those to be done; a rest has the next one's.
    let before = sitting.steps.iter().take_while(|s| s.id != id).filter(|s| !s.is_rest()).count();
    card.title = HIDDEN.to_string();
    card.place = format!("Step {} of {}", (before + 1).min(card.total), card.total);
    card.big.clear();
    card.unit.clear();
    card.line.clear();
    card.chip.clear();
    card.reps = None;
}

/// Which one `step` is of how many: its set or round, else its place in the
/// list. None for a lone step.
fn count(sitting: &Sitting, step: &Step) -> Option<(usize, usize)> {
    if step.of > 1 {
        return Some((step.n as usize, step.of as usize));
    }
    let counted = || sitting.work().filter(|s| !s.warmup);
    let total = counted().count();
    let place = counted().position(|s| s.id == step.id)?;
    (total > 1).then_some((place + 1, total))
}

/// "Set 3 of 5", "Round 2 of 4", "4 of 6", or nothing.
fn count_words(sitting: &Sitting, step: &Step) -> String {
    if step.warmup && step.kind == StepKind::Set {
        return warm_up_words(step);
    }
    let Some((n, of)) = count(sitting, step) else { return String::new() };
    match step.kind {
        // "Left side" says which of two it is.
        StepKind::Set if !step.how.is_empty() && step.of == 2 => step.how.clone(),
        StepKind::Set if !step.how.is_empty() => format!("{}, set {n} of {of}", step.how),
        StepKind::Set if step.of > 1 => format!("Set {n} of {of}"),
        _ if step.of > 1 => format!("Round {n} of {of}"),
        _ => format!("{n} of {of}"),
    }
}

/// "Warm-up 2 of 3", or "Warm-up" when there is the one.
fn warm_up_words(step: &Step) -> String {
    if step.of > 1 { format!("Warm-up {} of {}", step.n, step.of) } else { "Warm-up".to_string() }
}

/// What comes after `rest`: "set 4 of 5, 60 kg × 5".
fn next_words(rest: &Step, next: &Step, pounds: bool) -> String {
    if next.kind != StepKind::Set {
        let what = lower_first(&next.what);
        return if next.of > 1 { format!("{what}, round {} of {}", next.n, next.of) } else { what };
    }
    // One that is the only set of its exercise goes by the name alone.
    let which = if next.warmup {
        lower_first(&warm_up_words(next))
    } else if !next.how.is_empty() {
        lower_first(&next.how)
    } else if next.of > 1 {
        format!("set {} of {}", next.n, next.of)
    } else {
        String::new()
    };
    let named = next.exercise != rest.exercise || which.is_empty();
    let what = if named { next.what.clone() } else { String::new() };
    let amount = next.amount.map_or_else(String::new, |amount| amount_words(amount, pounds));
    let parts: Vec<String> =
        [what, which, amount].into_iter().filter(|part| !part.is_empty()).collect();
    parts.join(", ")
}

/// "60 kg × 5", "8 reps", "45 s", "5 km".
fn amount_words(amount: Amount, pounds: bool) -> String {
    let (big, unit) = figure(amount, pounds);
    match amount.reps {
        Some(reps) if amount.weight_kg.is_some() => format!("{big} {unit} × {reps}"),
        _ if big.is_empty() => big,
        _ => format!("{big} {unit}"),
    }
}

/// The number that says most about a set, and its unit.
fn figure(amount: Amount, pounds: bool) -> (String, String) {
    // One decimal, as Health shows a weight; a whole number has none.
    let short = |n: f64| ((n * 10.0).round() / 10.0).to_string();
    let (big, unit) = if let Some(kg) = amount.weight_kg {
        let unit = if pounds { "lb" } else { "kg" };
        (short(from_canonical(Metric::Weight, kg, unit)), unit)
    } else if let Some(reps) = amount.reps {
        (reps.to_string(), if reps == 1 { "rep" } else { "reps" })
    } else if let Some(s) = amount.seconds {
        if s >= 60 && s % 60 == 0 { ((s / 60).to_string(), "min") } else { (s.to_string(), "s") }
    } else if let Some(m) = amount.metres {
        if m >= 1000.0 { (short(m / 1000.0), "km") } else { (short(m), "m") }
    } else {
        return Default::default();
    };
    (big, unit.to_string())
}

/// The parts that say something, with a dot between them.
fn joined(a: &str, b: &str) -> String {
    if a.is_empty() { b.to_string() } else { format!("{a} · {b}") }
}

/// A step's words inside a sentence. One that starts with capitals, "PT", is
/// left as it is.
fn lower_first(words: &str) -> String {
    let mut chars = words.chars();
    let Some(first) = chars.next() else { return String::new() };
    let rest = chars.as_str();
    if rest.starts_with(char::is_uppercase) {
        return words.to_string();
    }
    first.to_lowercase().chain(rest.chars()).collect()
}

#[cfg(test)]
mod tests {
    use super::super::{
        Blueprint, Planned, PlannedSets, Ramp, SavedStep, SittingFrom, StepAsk, steps_of,
    };
    use super::*;
    use crate::health::training::Measure;

    fn t(seconds: i64) -> Timestamp {
        "2026-12-28T18:00:00Z".parse::<Timestamp>().unwrap() + SignedDuration::from_secs(seconds)
    }

    fn sets(name: &str, sets: u32, weight: f64) -> Planned {
        Planned::Sets {
            name: name.into(),
            exercise: String::new(),
            measure: Measure::WeightReps,
            planned: PlannedSets {
                sets,
                reps: Some(5),
                weight_kg: Some(weight),
                ..PlannedSets::default()
            },
            rest_seconds: 180,
            ramp: None,
            stretch: false,
            sides: false,
            why: None,
        }
    }

    /// The same, warmed up to on a bar.
    fn warmed(mut plan: Planned, count: Option<u32>) -> Planned {
        if let Planned::Sets { ramp, .. } = &mut plan {
            *ramp = Some(Ramp { sets: count, bar: true, ..Ramp::default() });
        }
        plan
    }

    fn calf() -> Planned {
        Planned::Sets {
            name: "Calf stretch".into(),
            exercise: String::new(),
            measure: Measure::Time,
            planned: PlannedSets { sets: 2, seconds: Some(30), ..PlannedSets::default() },
            rest_seconds: 0,
            ramp: None,
            stretch: true,
            sides: true,
            why: None,
        }
    }

    /// Two sets warmed up to on a bar, and a stretch held on each side.
    fn warm_and_stretch() -> Sitting {
        begun("Workout A", vec![warmed(sets("Squat", 2, 60.0), Some(2)), calf()])
    }

    #[test]
    fn a_warm_up_and_the_sides_of_a_stretch_are_said_on_the_card() {
        let made = cards(&warm_and_stretch(), t(0), false, false, true);
        let of = |kind: StepKind| made.cards.iter().filter(move |c| c.kind == kind);
        let places: Vec<_> = of(StepKind::Set).map(|c| c.place.as_str()).collect();
        assert_eq!(
            places,
            [
                "Warm-up 1 of 2 · Workout A",
                "Warm-up 2 of 2 · Workout A",
                "Set 1 of 2 · Workout A",
                "Set 2 of 2 · Workout A"
            ]
        );
        let rests: Vec<_> = of(StepKind::Rest).map(|c| c.place.as_str()).collect();
        assert_eq!(rests[0], "Then warm-up 2 of 2, 47.5 kg × 2");
        assert_eq!(rests[1], "Then set 1 of 2, 60 kg × 5");
        // A stretch runs its own clock, with the moment to get into it.
        let holds: Vec<_> = of(StepKind::Do).collect();
        assert_eq!(holds.len(), 2);
        assert_eq!(holds[0].place, "Left side · Workout A");
        assert_eq!(holds[1].place, "Right side · Workout A");
        assert_eq!((holds[0].seconds, holds[0].moves_on), (Some(35), false));
        assert_eq!((holds[0].big.as_str(), holds[0].unit.as_str()), ("30", "s"));
        assert_eq!(holds[0].button, "Done");
        let alarm = holds[0].alarm.as_ref().unwrap();
        assert_eq!(alarm.title, "Time’s up: calf stretch");
    }

    #[test]
    fn the_only_set_of_an_exercise_goes_by_its_name() {
        let plan = vec![sets("Squat", 1, 80.0), warmed(sets("Deadlift", 1, 100.0), Some(1))];
        let made = cards(&begun("Workout A", plan), t(0), false, false, true);
        let rests: Vec<_> = made.cards.iter().filter(|c| c.kind == StepKind::Rest).collect();
        assert_eq!(rests.len(), 1, "after the warm-up");
        assert_eq!(rests[0].place, "Then Deadlift, 100 kg × 5");
    }

    fn begun(name: &str, plan: Vec<Planned>) -> Sitting {
        let mut sitting = Blueprint {
            name: name.into(),
            look: SessionLook::Workout,
            from: SittingFrom::Workout { id: "a".into() },
            goal_id: None,
            task_id: None,
            activity: None,
            plan,
        }
        .sitting(t(0));
        sitting.begin(t(0));
        sitting
    }

    fn workout() -> Sitting {
        begun("Workout A", vec![sets("Squat", 3, 80.0), sets("Barbell row", 2, 50.0)])
    }

    #[test]
    fn the_cards_are_what_pressing_done_would_show() {
        let made = cards(&workout(), t(10), false, false, true);
        assert_eq!(made.cards.len(), 8);
        assert_eq!(made.ends_at, None);
        let set = &made.cards[0];
        assert_eq!((set.title.as_str(), set.place.as_str()), ("Squat", "Set 1 of 3 · Workout A"));
        assert_eq!((set.big.as_str(), set.unit.as_str()), ("80", "kg"));
        assert_eq!((set.line.as_str(), set.chip.as_str()), ("80 kg × 5 reps", "1 of 3"));
        assert_eq!((set.reps, set.seconds, set.button.as_str()), (Some(5), None, "Done"));
        // Skipping a set skips the rest after it too.
        assert_eq!((set.after_skip, set.done, set.total), (Some(2), 0, 5));
        let rest = &made.cards[1];
        assert_eq!(rest.place, "Then set 2 of 3, 80 kg × 5");
        assert_eq!((rest.seconds, rest.moves_on), (Some(180), true));
        assert_eq!(rest.button, "Skip rest");
        assert_eq!((rest.after_skip, rest.done), (Some(2), 1));
        assert_eq!(made.cards[7].after_skip, None);
    }

    #[test]
    fn a_running_rest_says_when_it_ends() {
        let mut sitting = workout();
        let step = sitting.current.unwrap();
        sitting.act(&StampedAct::new("1", t(30), Act::Done { step, did: None }));
        let made = cards(&sitting, t(40), false, false, true);
        assert_eq!(made.ends_at, Some(t(210)));
        assert_eq!(made.cards[0].kind, StepKind::Rest);
        // Once its time is up the cards begin at the set after it.
        assert_eq!(cards(&sitting, t(211), false, false, true).cards[0].kind, StepKind::Set);
    }

    #[test]
    fn weights_are_in_the_persons_unit_with_no_trailing_zeros() {
        let sitting = begun("Workout A", vec![sets("Squat", 1, 135.0 * 0.453_592_37)]);
        assert_eq!(cards(&sitting, t(0), true, false, true).cards[0].line, "135 lb × 5 reps");
    }

    #[test]
    fn a_timed_step_past_its_end_says_so() {
        let steps = [
            SavedStep { what: "Breathe slowly".into(), seconds: Some(300), ..SavedStep::default() },
            SavedStep { what: "One line in the journal".into(), ..SavedStep::default() },
        ];
        let sitting = begun("Wind down", steps_of(&steps, 1));
        let running = &cards(&sitting, t(10), false, false, true).cards[0];
        assert_eq!(running.title, "Breathe slowly");
        assert_eq!(running.button, "Next step");
        let over = &cards(&sitting, t(301), false, false, true).cards[0];
        assert_eq!(over.title, "Time’s up: breathe slowly");
        assert_eq!(over.place, "Then one line in the journal · 1 of 2");
    }

    #[test]
    fn a_question_is_answered_in_the_app() {
        let steps = [
            SavedStep {
                what: "One line in the journal".into(),
                ask: Some(StepAsk::Journal),
                ..SavedStep::default()
            },
            SavedStep { what: "Phone away".into(), ..SavedStep::default() },
        ];
        let made = cards(&begun("Wind down", steps_of(&steps, 1)), t(0), false, false, true);
        let buttons: Vec<_> = made.cards.iter().map(|c| c.button.as_str()).collect();
        assert_eq!(buttons, ["Answer", "Done"]);
        assert_eq!(made.cards[0].after_skip, Some(1));
    }

    #[test]
    fn a_clock_that_runs_out_says_what_follows_or_that_time_is_up() {
        let made = cards(&workout(), t(0), false, false, false);
        assert!(!made.sound);
        assert_eq!(made.cards[0].alarm, None, "a set has no clock");
        let after = &made.cards[2];
        let rest = made.cards[1].alarm.as_ref().unwrap();
        assert_eq!((&rest.title, &rest.body), (&after.title, &after.place));
        let steps = [
            SavedStep { what: "Breathe slowly".into(), seconds: Some(300), ..SavedStep::default() },
            SavedStep {
                what: "One line in the journal".into(),
                ask: Some(StepAsk::Journal),
                ..SavedStep::default()
            },
        ];
        let sitting = begun("Wind down", steps_of(&steps, 1));
        let made = cards(&sitting, t(0), false, false, true);
        assert!(made.sound);
        let timed = made.cards[0].alarm.as_ref().unwrap();
        assert_eq!(timed.title, "Time’s up: breathe slowly");
        assert_eq!(made.cards[1].alarm, None);
        let hidden = cards(&sitting, t(0), false, true, true);
        let words = SittingAlarm { title: "Time’s up".into(), body: HIDDEN.into() };
        assert_eq!(hidden.cards[0].alarm, Some(words));
    }

    #[test]
    fn hidden_cards_say_nothing_of_the_session() {
        let made = cards(&workout(), t(0), false, true, true);
        assert_eq!(made.name, HIDDEN);
        assert_eq!(made.look, SessionLook::Other);
        assert_eq!(made.cards[1].place, "Step 2 of 5");
        for card in &made.cards {
            assert_eq!(card.title, HIDDEN);
            assert!([&card.big, &card.unit, &card.line, &card.chip].iter().all(|w| w.is_empty()));
            assert_eq!(card.reps, None);
        }
    }

    #[test]
    fn a_workout_of_twenty_five_sets_stays_small() {
        let plan = (1..=5).map(|n| sets(&format!("Exercise {n}"), 5, 60.0)).collect();
        let made = cards(&begun("Workout A", plan), t(0), false, false, true);
        assert_eq!(made.cards.len(), 45);
        assert!(serde_json::to_vec(&made).unwrap().len() < 16 * 1024);
    }

    #[test]
    fn a_heavy_workout_is_handed_over_to_its_last_set() {
        let lift = |n: u32| warmed(sets(&format!("Exercise {n}"), 5, 80.0), None);
        let sitting = begun("Workout A", (1..=6).map(lift).collect());
        let made = cards(&sitting, t(0), false, false, true);
        assert_eq!(made.cards.len(), sitting.steps.len());
        assert!(serde_json::to_vec(&made).unwrap().len() < 48 * 1024);
    }

    #[test]
    fn when_a_side_is_up_the_other_one_is_next() {
        let made = cards(&begun("Stretch", vec![calf()]), t(60), false, false, true);
        assert_eq!(made.cards[0].title, "Time’s up: calf stretch");
        assert_eq!(made.cards[0].place, "Then right side, 30 s");
    }
}
