//! Which model judges eloquence, and whether its scores are used. See
//! [`crate::meeting::eloquence`].

use super::Vault;
use crate::error::Result;

impl Vault {
    /// The model and rubric in use, as every score names them: the one chosen
    /// in Settings, or the assistant's. `None` when no model is set up.
    pub fn eloquence_method(&self) -> Result<Option<String>> {
        Ok(None)
    }

    /// May the scores be drawn, tracked and compared? Only those made the way
    /// the check passed, or the owner chose to use without it.
    pub fn eloquence_trusted(&self) -> Result<bool> {
        Ok(self
            .eloquence_method()?
            .is_some_and(|m| self.meeting_settings().is_ok_and(|s| s.eloquence.trusted == Some(m))))
    }
}
