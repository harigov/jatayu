//! The sums that time what is said to the work.

use crate::voice::session::pacing::{
    FILLER_EARLY, FILLER_LATEST, FILLER_SOONEST, PULSE_LATEST, PULSE_SOONEST, WORTH_FILLING,
    WORTH_PULSE, filler_delay, pulse_delay, spacing,
};
use std::time::Duration;

// ---- timed to the work (6) ---------------------------------------------

#[test]
fn a_long_expected_wait_is_filled_at_once_and_a_short_one_only_if_it_runs_over() {
    // Long enough that words said early would still be ahead of it.
    assert_eq!(filler_delay(Duration::from_secs(4)), FILLER_EARLY);
    assert_eq!(filler_delay(FILLER_EARLY + WORTH_FILLING), FILLER_EARLY);
    // Quick: only once it has run over, and never sooner than the old
    // fixed moment or later than a silence anybody would wonder about.
    assert_eq!(filler_delay(Duration::from_millis(100)), FILLER_SOONEST);
    assert_eq!(filler_delay(Duration::from_millis(1000)), Duration::from_millis(1800));
    let latest = filler_delay(FILLER_EARLY + WORTH_FILLING - Duration::from_millis(1));
    assert!(latest > Duration::from_secs(2) && latest <= FILLER_LATEST, "{latest:?}");
    assert_eq!(filler_delay(Duration::from_secs(1) + FILLER_LATEST), FILLER_EARLY);
}

#[test]
fn the_working_sound_is_left_off_for_a_short_wait_and_comes_for_a_long_one() {
    // Long waits are filled at once.
    assert_eq!(pulse_delay(Duration::from_secs(5)), Duration::ZERO);
    assert_eq!(pulse_delay(WORTH_PULSE), Duration::ZERO);
    // A gap of about a second stays silent unless it runs over.
    assert_eq!(pulse_delay(Duration::from_secs(1)), Duration::from_millis(1800));
    assert_eq!(pulse_delay(Duration::ZERO), PULSE_SOONEST);
    let nearly_long = pulse_delay(WORTH_PULSE - Duration::from_millis(1));
    assert!(nearly_long >= PULSE_SOONEST && nearly_long <= PULSE_LATEST, "{nearly_long:?}");
}

#[test]
fn phrases_come_further_apart_the_more_have_been_said() {
    let again = Duration::from_secs(5);
    assert_eq!(spacing(again, 0), again);
    assert_eq!(spacing(again, 1), again);
    assert_eq!(spacing(again, 2), again * 2);
    assert_eq!(spacing(again, 3), again * 4);
    assert_eq!(spacing(again, u8::MAX), again * 16);
    assert_eq!(spacing(Duration::ZERO, 3), Duration::ZERO);
}
