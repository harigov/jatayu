//! A system nobody has written a watcher for.

use crate::{Unsupported, Watcher};

pub(crate) fn detect() -> Box<dyn Watcher> {
    Box::new(Unsupported(String::from("watching focus is not supported on this operating system")))
}
