//! Platforms without Unix sockets: nothing starts a worker, and
//! [`super::enable`] refuses, so none of this is reached.

use super::{Config, InferError, Kind, LaneHealth, Reply, Req, Status};
use crate::error::{CommandError, CommandResult, codes};
use std::time::Duration;

pub struct Pool(());

pub struct Stream(());

pub(super) fn enable_pool(_config: Config) -> Result<(), InferError> {
    Err(InferError::Unsupported)
}

fn nothing() -> CommandError {
    CommandError::new(codes::UNSUPPORTED, InferError::Unsupported.to_string())
}

impl Pool {
    pub fn call(&self, _kind: Kind, _req: &Req, _payload: &[u8]) -> CommandResult<Reply> {
        Err(nothing())
    }
    pub fn call_within(
        &self,
        _kind: Kind,
        _req: &Req,
        _payload: &[u8],
        _within: Duration,
    ) -> CommandResult<Reply> {
        Err(nothing())
    }
    pub fn notify(&self, _kind: Kind, _req: &Req) {}
    pub fn open_stream(&self, _kind: Kind, _req: &Req) -> CommandResult<Stream> {
        Err(nothing())
    }
    pub fn status(&self) -> std::sync::Arc<Status> {
        std::sync::Arc::new(Status::default())
    }
    pub fn health(&self) -> Vec<LaneHealth> {
        Vec::new()
    }
    pub fn restart(&self, _kind: Kind) {}
    pub fn running(&self, _kind: Kind) -> bool {
        false
    }
}

impl Stream {
    pub fn session(&self) -> u64 {
        0
    }
    pub fn call(&self, _req: &Req, _payload: &[u8]) -> CommandResult<Reply> {
        Err(nothing())
    }
}
