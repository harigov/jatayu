//! What the rest of Jatayu asks of the operating system.
//!
//! A few small things have to be said differently to each system: make this
//! file mine alone, do not outlive me, do not flash a console window, how
//! much memory is there. Each used to be a `#[cfg]` block wherever it was
//! needed, several of them written out three or four times. Here each is one
//! function that can be called anywhere, and what a system does about it is
//! in that system's own file:
//!
//! - [`file`]: who may read a file, whether it can be run, which names are
//!   allowed, where it came from, where the user's cache is;
//! - [`process`]: how a child is started and ended, whether a process is
//!   still running, what this one is;
//! - [`login`]: what is started when the person signs in;
//! - [`appicon`]: an icon of its own for one app of a program;
//! - [`machine`]: what the computer has;
//! - [`account`]: who is signed in to it;
//! - [`screen_recording`]: whether this process may see the screen.
//!
//! The functions say what happens where a system has no such thing, and it is
//! always something a caller can live with: permissions are left alone, a
//! question answers `None`. A caller that must not go on without one --
//! the assistant's browser, the engines' workers -- is a feature with a
//! module per system of its own, as "Platforms: the convention" in
//! `docs/plans/architecture-review.md` describes, and not a function here.
//!
//! No feature's logic belongs in this crate, and it depends on none of
//! ours, so that every crate can use it.

pub mod account;
pub mod appicon;
pub mod file;
pub mod login;
pub mod machine;
pub mod process;
pub mod screen_recording;
