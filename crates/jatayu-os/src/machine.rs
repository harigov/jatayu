//! What the computer has.

/// How much memory is fitted, in bytes. Only Linux is asked so far; `None`
/// elsewhere, which a caller shows as not known rather than as too little.
pub fn total_memory() -> Option<u64> {
    platform::total_memory()
}

#[cfg(target_os = "linux")]
mod platform {
    pub fn total_memory() -> Option<u64> {
        super::memtotal(&std::fs::read_to_string("/proc/meminfo").ok()?)
    }
}

#[cfg(not(target_os = "linux"))]
mod platform {
    pub fn total_memory() -> Option<u64> {
        None
    }
}

/// `MemTotal` from `/proc/meminfo`, which is in kibibytes.
#[cfg(any(target_os = "linux", test))]
fn memtotal(meminfo: &str) -> Option<u64> {
    let line = meminfo.lines().find(|l| l.starts_with("MemTotal:"))?;
    let kib: u64 = line.split_whitespace().nth(1)?.parse().ok()?;
    Some(kib * 1024)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_memory_fitted_is_read_from_meminfo() {
        let text = "MemFree:  12 kB\nMemTotal:       65536 kB\nMemAvailable: 9 kB\n";
        assert_eq!(memtotal(text), Some(64 * 1024 * 1024));
        assert_eq!(memtotal("MemFree: 12 kB\n"), None);
        assert_eq!(total_memory().is_some(), cfg!(target_os = "linux"));
    }
}
