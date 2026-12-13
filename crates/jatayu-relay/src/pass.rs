//! The pass a phone is given: where to push to it, sealed so that only this
//! relay can read it.
//!
//! The phone hands its pass to its person's computer, which sends it with
//! every push. Holding one lets you send that phone a notification, and
//! nothing else: it does not say what the phone's address is, and the phone
//! shows nothing of a notification that was not sealed for it.
//!
//! Passes stop working after [`LIFETIME_SECONDS`], so one that leaked does not
//! work for ever; the app asks for a new one well before that.

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use ring::aead::{Aad, CHACHA20_POLY1305, LessSafeKey, NONCE_LEN, Nonce, UnboundKey};
use ring::rand::{SecureRandom, SystemRandom};
use serde::{Deserialize, Serialize};

/// How long a pass works: 180 days.
pub const LIFETIME_SECONDS: i64 = 180 * 24 * 60 * 60;

/// The longest text looked at as a pass.
const MAX_CHARS: usize = 2048;

/// The first byte of every pass, so the format can change.
const VERSION: u8 = 1;

/// Where a phone is reached.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Address {
    /// The platform's name ([`crate::platform::Platform::name`]).
    #[serde(rename = "p")]
    pub platform: String,
    /// What its push service calls the phone.
    #[serde(rename = "t")]
    pub token: String,
    /// Apple's development environment. Other platforms have no such thing.
    #[serde(rename = "s", default)]
    pub sandbox: bool,
}

#[derive(Serialize, Deserialize)]
struct Inside {
    #[serde(flatten)]
    address: Address,
    /// When it stops working, in seconds since 1970.
    #[serde(rename = "e")]
    expires: i64,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Refused {
    /// Not made by this relay, or made with another secret.
    Unknown,
    Expired,
}

/// Makes and opens passes with the relay's secret.
pub struct Passes {
    key: LessSafeKey,
    rng: SystemRandom,
}

impl Passes {
    pub fn new(secret: &[u8; 32]) -> Self {
        let key = UnboundKey::new(&CHACHA20_POLY1305, secret).expect("a 32-byte key");
        Self { key: LessSafeKey::new(key), rng: SystemRandom::new() }
    }

    /// A pass for `address`, and when it stops working.
    pub fn make(&self, address: &Address, now: i64) -> Result<(String, i64), String> {
        let expires = now + LIFETIME_SECONDS;
        let mut sealed = serde_json::to_vec(&Inside { address: address.clone(), expires })
            .map_err(|e| e.to_string())?;
        let mut nonce = [0u8; NONCE_LEN];
        self.rng.fill(&mut nonce).map_err(|_| "no randomness for a pass".to_string())?;
        self.key
            .seal_in_place_append_tag(
                Nonce::assume_unique_for_key(nonce),
                Aad::from([VERSION]),
                &mut sealed,
            )
            .map_err(|_| "could not seal a pass".to_string())?;
        let mut pass = vec![VERSION];
        pass.extend_from_slice(&nonce);
        pass.extend_from_slice(&sealed);
        Ok((URL_SAFE_NO_PAD.encode(pass), expires))
    }

    pub fn open(&self, pass: &str, now: i64) -> Result<Address, Refused> {
        if pass.len() > MAX_CHARS {
            return Err(Refused::Unknown);
        }
        let bytes = URL_SAFE_NO_PAD.decode(pass).map_err(|_| Refused::Unknown)?;
        let Some((&[VERSION], rest)) = bytes.split_first_chunk::<1>() else {
            return Err(Refused::Unknown);
        };
        let (nonce, sealed) = rest.split_first_chunk::<NONCE_LEN>().ok_or(Refused::Unknown)?;
        let mut sealed = sealed.to_vec();
        let open = self
            .key
            .open_in_place(Nonce::assume_unique_for_key(*nonce), Aad::from([VERSION]), &mut sealed)
            .map_err(|_| Refused::Unknown)?;
        let inside: Inside = serde_json::from_slice(open).map_err(|_| Refused::Unknown)?;
        if inside.expires <= now {
            return Err(Refused::Expired);
        }
        Ok(inside.address)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn address() -> Address {
        Address { platform: "ios".into(), token: "ab".repeat(32), sandbox: true }
    }

    #[test]
    fn a_pass_opens_to_the_address_until_it_expires() {
        let passes = Passes::new(&[7; 32]);
        let (pass, expires) = passes.make(&address(), 1_000).unwrap();
        assert_eq!(expires, 1_000 + LIFETIME_SECONDS);
        assert_eq!(passes.open(&pass, expires - 1), Ok(address()));
        assert_eq!(passes.open(&pass, expires), Err(Refused::Expired));
    }

    #[test]
    fn a_pass_does_not_show_the_address_and_no_two_are_alike() {
        let passes = Passes::new(&[7; 32]);
        let (one, _) = passes.make(&address(), 0).unwrap();
        let (two, _) = passes.make(&address(), 0).unwrap();
        assert_ne!(one, two);
        let bytes = URL_SAFE_NO_PAD.decode(&one).unwrap();
        assert!(!String::from_utf8_lossy(&bytes).contains("abab"));
    }

    #[test]
    fn a_pass_changed_or_made_by_another_relay_is_refused() {
        let passes = Passes::new(&[7; 32]);
        let (pass, _) = passes.make(&address(), 0).unwrap();
        assert_eq!(Passes::new(&[8; 32]).open(&pass, 1), Err(Refused::Unknown));
        let bytes = URL_SAFE_NO_PAD.decode(&pass).unwrap();
        for i in 0..bytes.len() {
            let mut changed = bytes.clone();
            changed[i] ^= 1;
            let changed = URL_SAFE_NO_PAD.encode(changed);
            assert_eq!(passes.open(&changed, 1), Err(Refused::Unknown), "byte {i}");
        }
        for nonsense in ["", "AQ", "not a pass", &"A".repeat(5000)] {
            assert_eq!(passes.open(nonsense, 1), Err(Refused::Unknown));
        }
    }
}
