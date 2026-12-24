//! A phone records no meetings, so there is no recording to hold the floor.

/// No value of it can be made: `Floor::capture` is always None here.
pub(crate) enum CaptureSlot {}

pub(super) fn reclaim(_slot: &mut Option<CaptureSlot>) {}
