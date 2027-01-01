//! Models that run on this computer: [`jatayu_models::local`], and the
//! questions mail sorting times one with.

pub use jatayu_models::local::*;

pub mod samples;

/// The decision models, with [`samples`](super::samples) beside them.
pub mod decide {
    pub use super::samples;
    pub use jatayu_models::local::decide::*;
}
