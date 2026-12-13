//! The host name, where the system has nothing better to call it.

/// The host name, because that is what somebody looking at a list of paired
/// devices at two in the morning will recognise. Not an identifier of any kind:
/// it is shown to the person who owns both machines and to nobody else.
///
/// Neither `HOSTNAME` nor /etc/hostname exists on a Mac or on Windows, so
/// before the system's own host name was the last resort every one of them was
/// "A computer".
pub(super) fn device_name() -> String {
    std::env::var("HOSTNAME")
        .ok()
        .filter(|h| !h.trim().is_empty())
        .or_else(|| {
            std::fs::read_to_string("/etc/hostname")
                .ok()
                .map(|h| h.trim().to_string())
                .filter(|h| !h.is_empty())
        })
        .or_else(|| {
            let host = gethostname::gethostname().to_string_lossy().trim().to_string();
            (!host.is_empty()).then_some(host)
        })
        .unwrap_or_else(|| "A computer".to_string())
}
