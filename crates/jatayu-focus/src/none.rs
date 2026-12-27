//! A system nobody has written a watcher for.

use crate::{Error, Result, Unsupported, Watcher};

pub(crate) fn detect() -> Box<dyn Watcher> {
    Box::new(Unsupported(String::from("watching focus is not supported on this operating system")))
}

/// See [`crate::ScreenLock`].
pub(crate) struct Lock;

impl Lock {
    pub(crate) fn new() -> Self {
        Self
    }

    pub(crate) fn locked(&mut self) -> Result<bool> {
        Err(Error::Unavailable(String::from(
            "whether the screen is locked cannot be told on this operating system",
        )))
    }

    pub(crate) fn idle(&mut self) -> Result<std::time::Duration> {
        Err(Error::Unavailable(String::from(
            "how long this computer has been idle cannot be told on this operating system",
        )))
    }
}
