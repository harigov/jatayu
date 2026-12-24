//! The local AI engines, in processes of their own.
//!
//! The protocol and the pool are `jatayu-service-infer`, whose module docs say
//! how the whole of it works, and are re-exported here, as is `parse`,
//! documents read by a worker of the other kind, which is with the readers in
//! `jatayu-service-docs`. What stays is what needs the crates above those:
//!
//! ```text
//!   vad       the streaming voice detector, over a worker session
//!   worker    the other end: what a worker runs
//! ```

pub use jatayu_service_infer::*;

pub mod vad;
pub mod worker;

// Reading a document in a worker is with the readers (`jatayu-service-docs`).
pub use jatayu_service_docs::worker as parse;
pub use parse::enable_parse;

#[cfg(all(test, unix))]
mod parse_tests;
