//! The local AI engines, in processes of their own.
//!
//! The protocol and the pool are `jatayu-service-infer`, whose module docs say
//! how the whole of it works, and are re-exported here. What stays is what
//! needs the crates above that one:
//!
//! ```text
//!   vad       the streaming voice detector, over a worker session
//!   parse     documents read by a worker of the other kind
//!   worker    the other end: what a worker runs
//! ```

pub use jatayu_service_infer::*;

pub mod parse;
pub mod vad;
pub mod worker;

pub use parse::enable_parse;
