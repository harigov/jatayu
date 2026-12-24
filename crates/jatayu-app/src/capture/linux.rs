//! Recording a Linux computer's own sound, which takes PipeWire.

pub(super) fn system_unavailable_reason(detail: &str) -> String {
    format!("System audio needs PipeWire; recording your microphone only ({detail}).")
}
