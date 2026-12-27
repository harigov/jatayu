//! No Unix sockets here, so no process to ask.

use crate::args::Cli;
use jatayu_core::{Error, Result};
use jatayu_server::wire::MyDevice;

const WHY: &str = "`jatayu devices` needs a Unix system; see them in Settings, Devices, instead";

pub(super) fn list(_cli: &Cli, _user: Option<&str>) -> Result<Vec<MyDevice>> {
    Err(Error::Unsupported(WHY))
}

pub(super) fn remove(_cli: &Cli, _user: Option<&str>, _id: &str) -> Result<()> {
    Err(Error::Unsupported(WHY))
}
