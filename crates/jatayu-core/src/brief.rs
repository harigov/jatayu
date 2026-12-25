//! Briefs: the morning brief, the evening one, the week ahead, and the daily
//! podcast -- what each one is, as a record.
//!
//! A brief's kind, its sections and settings, and the digest a kept brief was
//! written from ([`spec`]), and what is chosen for one ([`chosen`]): a routine and
//! its runs hold these. Building the
//! digest from the vault, the prompt and reading the model's answer are
//! `jatayu_assistant::brief`, on top of this crate.
//!
//! See `docs/plans/briefs.md` for why it is shaped this way.

pub mod chosen;
pub mod spec;
pub use chosen::*;
pub use spec::*;
