//! A system whose sound has nothing particular to be said about it.

pub(super) fn system_unavailable_reason(detail: &str) -> String {
    format!("System audio couldn’t be opened; recording your microphone only ({detail}).")
}
