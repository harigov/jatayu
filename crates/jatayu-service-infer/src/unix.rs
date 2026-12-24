//! Engine workers on a system with Unix sockets.

use super::{Config, InferError, POOL};

pub use super::client::{Pool, Stream};

pub(super) fn enable_pool(config: Config) -> Result<(), InferError> {
    POOL.set(Pool::new(config)).map_err(|_| InferError::AlreadyEnabled)
}
