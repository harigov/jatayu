//! What the computer has.

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
use linux as platform;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
use macos as platform;
#[cfg(target_os = "windows")]
mod windows;
#[cfg(target_os = "windows")]
use windows as platform;
#[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
mod none;
#[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
use none as platform;

/// How much memory is fitted, in bytes. `None` where it is not asked or cannot
/// be read, which a caller shows as not known rather than as too little.
pub fn total_memory() -> Option<u64> {
    platform::total_memory()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_computer_has_no_memory() {
        assert_ne!(total_memory(), Some(0));
    }
}
