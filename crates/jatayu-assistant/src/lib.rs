//! The assistant of **Jatayu**: what it can do and what it is told.
//!
//! It stands on `jatayu_core`, which holds the records -- the assistant's own
//! among them: settings, conversations, memories and skills -- and which cannot
//! name anything here. So editing a tool or a prompt rebuilds neither the
//! records nor storage. Like the core it opens no socket and starts no task;
//! `jatayu_service` owns those.
//!
//! - [`tools`] -- the catalogue, and `dispatch`, the one way a call is run.
//! - [`prompt`] -- what the model is told before and with a turn.
//! - [`onscreen`] -- what the person has in front of them, described.
//! - [`desk`] -- what may be done with the computer, decided offline.
//! - [`brief`] -- the digest a brief is written from, its prompt and answer.
//! - [`dream`] -- the nightly reading of the vault.
//! - [`learned`] -- what was learned about the person, as a prompt carries it.
//! - [`period_numbers`] -- what happened in a period, counted.

pub mod brief;
pub mod desk;
pub mod dream;
pub mod learned;
pub mod onscreen;
pub mod period_numbers;
pub mod prompt;
pub mod tools;

#[cfg(test)]
mod skill_library_tests;
