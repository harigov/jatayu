//! Sessions gone through step by step, and the saved ones.

use jiff::Timestamp;

use crate::sitting::{
    Blueprint, SavedSession, SessionLook, SittingFrom, StampedAct, kit, steps_of,
};
use crate::store::JournalStore;

/// Sittings round-trip whole, the latest first, and the open ones can be asked
/// for alone; saved sessions round-trip oldest first.
pub fn sittings_round_trip(store: &dyn JournalStore) {
    eprintln!("--- sittings conformance suite ---");
    assert!(store.sittings(false).unwrap().is_empty());
    let at = |seconds: i64| Timestamp::from_second(1_790_000_000 + seconds).unwrap();

    let focus = kit("focus").unwrap();
    let sitting = |seconds: i64| {
        let mut sitting = Blueprint {
            name: "Focus".into(),
            look: SessionLook::Focus,
            from: SittingFrom::Kit { id: "focus".into() },
            goal_id: None,
            task_id: None,
            activity: None,
            plan: steps_of(&focus.steps, focus.rounds),
        }
        .sitting(at(seconds));
        sitting.begin(at(seconds));
        sitting
    };
    let (mut first, second) = (sitting(0), sitting(60));
    store.put_sitting(&first).unwrap();
    store.put_sitting(&second).unwrap();
    assert_eq!(store.sittings(false).unwrap(), vec![second.clone(), first.clone()]);
    assert_eq!(store.sitting(first.id).unwrap(), first);

    assert!(first.act(&StampedAct::new("a", at(90), crate::sitting::Act::Drop)));
    store.put_sitting(&first).unwrap();
    assert_eq!(store.sittings(true).unwrap(), vec![second.clone()], "only what is under way");
    assert_eq!(store.sittings(false).unwrap().len(), 2, "replaced, not added");

    store.delete_sitting(first.id).unwrap();
    store.delete_sitting(first.id).unwrap();
    assert!(store.sitting(first.id).is_err());
    store.delete_sitting(second.id).unwrap();

    assert!(store.saved_sessions().unwrap().is_empty());
    let mut evening = SavedSession::new("Wind down", SessionLook::WindDown, at(0));
    evening.steps = kit("wind-down").unwrap().steps;
    let mut trip = SavedSession::new("Leave for a trip", SessionLook::Checklist, at(1));
    trip.steps = kit("leave-for-a-trip").unwrap().steps;
    store.put_saved_session(&trip).unwrap();
    store.put_saved_session(&evening).unwrap();
    assert_eq!(store.saved_sessions().unwrap(), vec![evening.clone(), trip.clone()]);
    evening.rounds = 2;
    store.put_saved_session(&evening).unwrap();
    assert_eq!(store.saved_sessions().unwrap(), vec![evening.clone(), trip.clone()]);
    store.delete_saved_session(evening.id).unwrap();
    store.delete_saved_session(trip.id).unwrap();
    eprintln!("--- sittings conformance suite passed ---");
}
