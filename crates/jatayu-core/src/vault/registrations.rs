//! The household's sign-in registrations, kept in the server's own (system)
//! vault beside its backup key and the shared models' keys.
//!
//! See [`crate::host::SignInRegistrations`]. Sealed in the per-record secret
//! store, so the client secret is as private as everything else that vault
//! holds, and a person's device never sees it: the server fills it in when
//! it exchanges a person's code.

use super::Vault;
use crate::error::{Error, Result};
use crate::host::{SignInProvider, SignInRegistration, SignInRegistrations};

const OWNER_KIND: &str = "sign-in-registrations";
const OWNER_ID: &str = "household";

impl Vault {
    /// The registrations, or none set.
    pub fn sign_in_registrations(&self) -> Result<SignInRegistrations> {
        let bytes = self.with_secrets(|s| s.get_secret(OWNER_KIND, OWNER_ID))?;
        match bytes {
            Some(bytes) => serde_json::from_slice(&bytes).map_err(|e| {
                Error::Invalid(format!("the sign-in registrations could not be read: {e}"))
            }),
            None => Ok(SignInRegistrations::default()),
        }
    }

    /// Keep `registration` for `provider`, or forget the one there is when
    /// `None`. A blank client id is refused; a blank secret is no secret.
    pub fn set_sign_in_registration(
        &self,
        provider: SignInProvider,
        registration: Option<SignInRegistration>,
    ) -> Result<SignInRegistrations> {
        self.writable()?;
        let registration = match registration {
            None => None,
            Some(r) => {
                let client_id = r.client_id.trim().to_string();
                if client_id.is_empty() || client_id.len() > 512 {
                    return Err(Error::Invalid("give it a client id".into()));
                }
                let client_secret =
                    r.client_secret.map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
                if client_secret.as_ref().is_some_and(|s| s.len() > 512) {
                    return Err(Error::Invalid("that client secret is too long".into()));
                }
                Some(SignInRegistration { client_id, client_secret })
            }
        };
        let mut all = self.sign_in_registrations()?;
        all.set(provider, registration);
        let bytes = zeroize::Zeroizing::new(serde_json::to_vec(&all)?);
        self.with_secrets(|s| {
            if all == SignInRegistrations::default() {
                s.delete_secret(OWNER_KIND, OWNER_ID)
            } else {
                s.put_secret(OWNER_KIND, OWNER_ID, &bytes)
            }
        })?;
        Ok(all)
    }
}
