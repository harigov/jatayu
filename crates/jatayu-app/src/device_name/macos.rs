//! The name a Mac goes by in its own Sharing settings ("Sam's MacBook Air")
//! rather than the host name made from it.

pub(super) fn device_name() -> String {
    if let Some(name) = std::process::Command::new("/usr/sbin/scutil")
        .args(["--get", "ComputerName"])
        .output()
        .ok()
        .filter(|out| out.status.success())
        .map(|out| String::from_utf8_lossy(&out.stdout).trim().to_string())
        .filter(|name| !name.is_empty())
    {
        return name;
    }
    super::host::device_name()
}
