//! Every kind of record says whether an export carries it.
//!
//! [`RecordKind::export`] makes a new kind answer. This holds the answer to
//! what is here: a part it names has to exist, and a reason for leaving a
//! kind out has to say something. Without it a new record type is simply
//! never exported and nothing notices.

use jatayu_core::record::{Export, RecordKind};

#[test]
fn every_kind_of_record_names_a_part_or_says_why_not() {
    let parts: Vec<&str> = jatayu_transfer::PARTS.iter().map(|p| p.spec().id).collect();
    for &kind in RecordKind::ALL {
        match kind.export() {
            Export::Part(id) => {
                assert!(parts.contains(&id), "{kind:?} names {id:?}, which is not in PARTS");
            }
            Export::LeftOut(reason) => {
                assert!(!reason.trim().is_empty(), "{kind:?} is left out without a reason");
            }
        }
    }
}
