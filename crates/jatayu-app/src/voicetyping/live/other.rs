//! Windows and macOS: no field shows words that are not in it yet for
//! somebody else's program, and keys are pressed instead.

pub async fn compose(_text: &str) -> Option<bool> {
    None
}

pub async fn commit(_text: &str) -> super::Put {
    super::Put::Refused
}

pub async fn cancel() {}
