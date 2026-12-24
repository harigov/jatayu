//! What runs in an engine worker.
//!
//! The same binary as the server, started as `jatayu __infer` (see
//! `jatayu-cli`'s `main`, which hands over to [`main`] before it parses
//! anything). Its standard input is the socket to the server; the server's
//! first frame says which [`Kind`] of worker it is, whether the server is a
//! multi-user one, where the models are and how many threads to use.
//!
//! The worker holds the engines in the same `Resident`s a personal
//! installation does -- so the idle sweep, the decision model's turnstile and
//! the graphics-card fallback all run unchanged, here -- and answers one
//! request at a time per thread. It is never given a key, a vault or a
//! password: audio, prompt text and model names are all that reach it.
//!
//! A worker of [`Kind::Parse`] runs no engine at all: it reads documents
//! ([`parse`]) under a memory limit, and the same entry point answers it.
//!
//! # Surviving and not surviving
//!
//! Each request runs on a thread of its own under `catch_unwind`: a Rust
//! panic becomes an error reply that names no detail (a panic message can quote
//! what the request held). A native abort -- the very thing the worker is
//! for -- takes the worker down and the server notes it, fails what was
//! running and starts another. When the socket closes, the server is gone and
//! the worker exits.
//!
//! A worker is hardened against leaving anything behind: it is not
//! dumpable and its core files are limited to nothing, since a core would hold
//! whatever it was in the middle of reading.
//!
//! # Heartbeat
//!
//! A thread of its own sends a pulse every second and the worker's status
//! when it changes (and every five seconds regardless), so the server can tell
//! a stuck engine from a quiet worker, and answers "is the decision model
//! loaded" without asking.

// What a worker does, reached only from `unix`: a system without one
// has no use for any of it.
#[cfg(unix)]
mod decide;
#[cfg(unix)]
mod dispatch;
#[cfg(unix)]
mod fake;
#[cfg(unix)]
mod parse;
#[cfg(unix)]
mod speech;
#[cfg(unix)]
mod synth;
#[cfg(unix)]
mod vad;

// The entry `jatayu __infer` runs, which returns when the server has gone.
#[cfg(unix)]
mod unix;
#[cfg(unix)]
use unix as platform;
#[cfg(not(unix))]
mod none;
#[cfg(not(unix))]
use none as platform;

pub use platform::main;
