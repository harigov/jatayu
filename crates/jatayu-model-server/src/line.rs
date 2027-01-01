//! How many may wait for a model of each kind. Past that a program is told to try
//! again, rather than kept holding its audio for an answer that comes too late.

use crate::refuse::{Answer, Refused};
use axum::http::StatusCode;
use jatayu_models::error::codes;
use std::sync::Arc;
use tokio::sync::{OwnedSemaphorePermit, Semaphore};

pub(crate) struct Lines {
    pub hear: Line,
    pub say: Line,
    pub choose: Line,
}

/// Those being answered count too. A Jatayu with a recording to hear sends several
/// pieces at a time, and mail to sort comes many at once; each is small.
impl Default for Lines {
    fn default() -> Self {
        Self { hear: Line::of(32), say: Line::of(32), choose: Line::of(128) }
    }
}

pub(crate) struct Line {
    places: Arc<Semaphore>,
    #[cfg(test)]
    room: usize,
}

impl Line {
    fn of(room: usize) -> Self {
        Self {
            places: Arc::new(Semaphore::new(room)),
            #[cfg(test)]
            room,
        }
    }

    #[cfg(test)]
    pub(crate) fn is_empty(&self) -> bool {
        self.places.available_permits() == self.room
    }

    /// A place in it, given up when dropped.
    pub(crate) fn join(&self) -> Answer<OwnedSemaphorePermit> {
        self.places.clone().try_acquire_owned().map_err(|_| {
            Refused::later(
                StatusCode::TOO_MANY_REQUESTS,
                codes::BUSY,
                "Too much is waiting for this model. Try again in a moment.".into(),
                2,
            )
        })
    }
}
