use jiff::Timestamp;

use crate::learning::{Act, CaseSource, Learnable, Learned, LearningCase};
use crate::store::JournalStore;

fn at(seconds: i64) -> Timestamp {
    Timestamp::from_second(1_790_000_000 + seconds).expect("a representable time")
}

/// What each prompt learned round-trips whole, one record a prompt, and its
/// cases come back oldest first, for that prompt and no other.
pub fn learning_round_trips(store: &dyn JournalStore) {
    eprintln!("--- learning conformance suite ---");
    let (mail, day) = (Learnable::MailReplies, Learnable::DayPlan);
    assert!(store.learned(mail).unwrap().is_none());
    let mut learned = Learned::new(mail);
    learned.add_own("Sign off with my first name.", at(0)).unwrap();
    store.put_learned(&learned).unwrap();
    assert_eq!(store.learned(mail).unwrap(), Some(learned.clone()));
    assert!(store.learned(day).unwrap().is_none(), "a record a prompt");
    learned.off = true;
    store.put_learned(&learned).unwrap();
    assert_eq!(store.learned(mail).unwrap(), Some(learned), "replaced, not added");
    store.put_learned(&Learned::new(day)).unwrap();
    assert!(store.learned(mail).unwrap().unwrap().off);

    assert!(store.learning_cases(day, None).unwrap().is_empty());
    let case = |prompt, seconds| {
        LearningCase::new(prompt, Act::Moved, at(seconds)).made("Gym, Monday 07:00 to 08:00")
    };
    let later = case(day, 120);
    let mut first = case(day, 0);
    let other = LearningCase::new(mail, Act::Wrote, at(60)).from(CaseSource::Mail {
        account: crate::id::AccountId::new(),
        message: crate::id::MailMessageId::new(),
    });
    for c in [&later, &first, &other] {
        store.put_learning_case(c).unwrap();
    }
    assert_eq!(store.learning_cases(day, None).unwrap(), vec![first.clone(), later.clone()]);
    assert_eq!(store.learning_cases(mail, None).unwrap(), vec![other.clone()]);
    assert_eq!(store.learning_cases(day, Some(at(120))).unwrap(), vec![later.clone()]);

    first.became = "Gym, Monday 18:00 to 19:00".into();
    store.put_learning_case(&first).unwrap();
    assert_eq!(store.learning_cases(day, None).unwrap(), vec![first.clone(), later.clone()]);

    store.delete_learning_case(later.id).unwrap();
    store.delete_learning_case(later.id).unwrap();
    assert_eq!(store.learning_cases(day, None).unwrap(), vec![first]);
    assert_eq!(store.purge_learning_cases(at(60)).unwrap(), 1, "only what is older");
    assert!(store.learning_cases(day, None).unwrap().is_empty());
    assert_eq!(store.purge_learning_cases(at(61)).unwrap(), 1);
    assert_eq!(store.purge_learning_cases(at(61)).unwrap(), 0);
    eprintln!("--- learning conformance suite passed ---");
}
