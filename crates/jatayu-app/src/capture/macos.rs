//! Recording a Mac's own sound, which takes a recent enough macOS.

pub(super) fn system_unavailable_reason(detail: &str) -> String {
    format!("System audio needs macOS 14.6 or later; recording your microphone only ({detail}).")
}
