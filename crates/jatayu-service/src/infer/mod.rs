//! The local AI engines, in processes of their own.
//!
//! The protocol and the pool are `jatayu-service-infer`, whose module docs say
//! how the whole of it works; the streaming voice detector over a worker's
//! session is `jatayu-models`'; and `parse`, documents read by a worker of the
//! other kind, is with the readers in `jatayu-service-docs`. All are
//! re-exported here. What stays is [`worker`], the other end: what a worker
//! runs, which is engines and readers both.

pub use jatayu_models::infer::*;

pub mod worker;

// Reading a document in a worker is with the readers (`jatayu-service-docs`).
pub use jatayu_service_docs::worker as parse;
pub use parse::enable_parse;

#[cfg(all(test, unix))]
mod parse_tests;
