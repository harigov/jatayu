//! `jatayu devices`: what is paired with a vault that is being served, and
//! removing one.
//!
//! Like `jatayu pair`, this opens no vault: the device list belongs to the
//! process serving it, which this asks over the control socket it answers on.
//! With `--user` it is one person's devices on a server holding several
//! people's vaults, and the server's files do when it is not running.

use crate::args::{Cli, DevicesCmd};
use jatayu_core::{Error, Result};
use jatayu_server::wire::MyDevice;

#[cfg(unix)]
mod unix;
#[cfg(unix)]
use unix as platform;
#[cfg(not(unix))]
mod none;
#[cfg(not(unix))]
use none as platform;

pub(crate) fn devices(cli: &Cli, cmd: &DevicesCmd) -> Result<()> {
    match cmd {
        DevicesCmd::List { user } => {
            let devices = platform::list(cli, user.as_deref())?;
            if devices.is_empty() {
                println!("no devices are paired");
            }
            for device in &devices {
                println!("{}", row(device));
            }
            Ok(())
        }
        DevicesCmd::Remove { device, user } => {
            let devices = platform::list(cli, user.as_deref())?;
            let found = named(&devices, device)?;
            platform::remove(cli, user.as_deref(), &found.id)?;
            println!("removed {}", found.name);
            Ok(())
        }
    }
}

/// One device as `devices list` prints it.
fn row(device: &MyDevice) -> String {
    let seen = device.last_seen.to_zoned(jiff::tz::TimeZone::system()).strftime("%Y-%m-%d %H:%M");
    let expired = if device.expired { " (has to connect again)" } else { "" };
    format!("{}  {}  last seen {seen}{expired}  {}", device.name, device.kind.label(), device.id)
}

/// The device `wanted` names, by id or else by name. A name two of them have
/// is not guessed between.
fn named<'a>(devices: &'a [MyDevice], wanted: &str) -> Result<&'a MyDevice> {
    if let Some(found) = devices.iter().find(|d| d.id == wanted) {
        return Ok(found);
    }
    let wanted = wanted.trim();
    let called: Vec<&MyDevice> =
        devices.iter().filter(|d| d.name.eq_ignore_ascii_case(wanted)).collect();
    match called.as_slice() {
        [only] => Ok(*only),
        [] => Err(Error::Invalid(format!(
            "there is no device called {wanted:?}: `jatayu devices list` shows them"
        ))),
        several => Err(Error::Invalid(format!(
            "several devices are called {wanted:?}; say which by its id: {}",
            several.iter().map(|d| d.id.as_str()).collect::<Vec<_>>().join(", ")
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use jatayu_server::wire::DeviceKind;

    fn device(id: &str, name: &str) -> MyDevice {
        MyDevice {
            id: id.into(),
            name: name.into(),
            kind: DeviceKind::Device,
            created: jiff::Timestamp::UNIX_EPOCH,
            last_seen: jiff::Timestamp::UNIX_EPOCH,
            expired: false,
            current: false,
        }
    }

    #[test]
    fn a_device_is_found_by_its_id_or_by_a_name_only_it_has() {
        let devices = [device("a1", "Pixel"), device("b2", "Tablet"), device("c3", "tablet")];
        assert_eq!(named(&devices, "b2").unwrap().id, "b2");
        assert_eq!(named(&devices, "pixel").unwrap().id, "a1");
        assert!(named(&devices, "Tablet").unwrap_err().to_string().contains("b2, c3"));
        assert!(named(&devices, "laptop").is_err());
    }
}
