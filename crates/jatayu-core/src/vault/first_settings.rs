//! What a vault somebody has just made starts with, where that is not what an
//! older vault falls back to.
//!
//! A record's `Default` and `#[serde(default)]` answer for vaults that never
//! saved it, new or old, so changing one changes everybody's vault without
//! asking. A choice made for new vaults only is written into them here, once,
//! by whatever makes a vault for a person: the app, `jatayu init`, and a server
//! adding somebody.

use super::Vault;
use crate::error::Result;
use crate::files::FileOrigin;

impl Vault {
    /// Write the first settings of a vault just made for a person. The vault
    /// is unlocked and empty.
    ///
    /// - What is added to a journal or a note is sealed, as the words around it
    ///   are, when the vault has a password. A vault without one has nothing
    ///   to seal it with.
    /// - Nothing is sent to be read by a model, and no picture in a mail is
    ///   fetched, until the person has said so.
    pub fn save_first_settings(&self) -> Result<()> {
        if self.supports_files() {
            let mut files = self.files_settings()?;
            if self.is_encrypted() {
                files.encrypted.extend([FileOrigin::Journal, FileOrigin::Notes]);
            }
            files.describe_pictures = false;
            files.transcribe_recordings = false;
            files.reading_asked = false;
            self.save_files_settings(&files)?;
        }
        if self.supports_mail() {
            let mut images = self.remote_image_settings()?;
            images.automatic = false;
            self.save_remote_image_settings(&images)?;
        }
        Ok(())
    }
}
