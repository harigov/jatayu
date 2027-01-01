//! The engines of a household server, in processes of their own.
//!
//! The protocol and the pool are `jatayu-service-infer`'s; the streaming voice
//! detector over them is here. The worker's own end, which also reads
//! documents, is `jatayu_service::infer::worker`.

pub use jatayu_service_infer::*;

pub mod vad;
