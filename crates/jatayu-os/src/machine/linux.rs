//! Linux says in `/proc/meminfo`.

pub fn total_memory() -> Option<u64> {
    memtotal(&std::fs::read_to_string("/proc/meminfo").ok()?)
}

/// `MemTotal` from `/proc/meminfo`, which is in kibibytes.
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
        assert!(total_memory().is_some());
    }
}
