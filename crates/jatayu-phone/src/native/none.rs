//! A computer: the crate builds, being a workspace member, and every command
//! answers that it is for a phone.

use std::convert::Infallible;
use std::marker::PhantomData;

use serde::{Serialize, de::DeserializeOwned};
use tauri::{Runtime, plugin::PluginApi};

use crate::{Error, Platform, Result};

pub const THIS: Option<Platform> = None;
pub const APP_WORDS_ALL: bool = false;

pub struct Native<R: Runtime>(PhantomData<fn() -> R>);

pub fn register<R: Runtime>(_api: PluginApi<R, ()>) -> std::result::Result<Native<R>, Infallible> {
    Ok(Native(PhantomData))
}

impl<R: Runtime> Native<R> {
    pub async fn run<T: DeserializeOwned>(
        &self,
        command: &str,
        _payload: impl Serialize,
    ) -> Result<T> {
        Err(Error::Unsupported(format!("{command} is for a phone")))
    }
}
