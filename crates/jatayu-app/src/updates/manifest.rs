//! What a release says about itself, and whether to believe it.
//!
//! Every release carries a `latest.json` ([`Envelope`]): a description of the
//! release as text, and a signature over exactly that text. The text
//! ([`Manifest`]) names the version and, for each kind of installer, where it
//! is, how long it is and its SHA-256. One signature therefore covers all of
//! it: a file that was swapped does not match its sum, and an old release
//! cannot be passed off as a new one, since its version is inside what was
//! signed.
//!
//! The signature is minisign's, made in the release workflow by
//! `tauri signer sign` and checked against `updater.pub`, which is built in.
//! That file is empty until a key has been made (`scripts/updater-key.sh`),
//! and a build without a key looks for nothing.
//!
//! `scripts/update-manifest.mjs` writes what is read here.

use std::collections::BTreeMap;

use base64::Engine;
use jiff::Timestamp;
use minisign_verify::{PublicKey, Signature};
use semver::Version;
use serde::{Deserialize, Serialize};

/// The public half of the key releases are signed with, as
/// `tauri signer generate` writes it.
const PUBLIC_KEY: &str = include_str!("../../updater.pub");

/// `latest.json` as it is downloaded.
#[derive(Debug, Deserialize)]
struct Envelope {
    /// The manifest, as the text that was signed.
    signed: String,
    /// minisign's signature over it, base64 around the usual text.
    signature: String,
}

/// A release.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Manifest {
    pub version: Version,
    pub published: Option<Timestamp>,
    /// Its page, with what changed and every download.
    pub page: String,
    /// Installers by `<system>-<processor>-<kind>`: `linux-x86_64-deb`,
    /// `macos-aarch64-app`. See [`Platform`].
    pub files: BTreeMap<String, File>,
}

/// One installer.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct File {
    pub name: String,
    pub url: String,
    pub size: u64,
    /// Lowercase hex.
    pub sha256: String,
}

/// How this copy of the app was installed, which decides how it is replaced.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Deb,
    Rpm,
    AppImage,
    Msi,
    Nsis,
    App,
}

impl Kind {
    fn name(self) -> &'static str {
        match self {
            Kind::Deb => "deb",
            Kind::Rpm => "rpm",
            Kind::AppImage => "appimage",
            Kind::Msi => "msi",
            Kind::Nsis => "nsis",
            Kind::App => "app",
        }
    }
}

/// Where this copy runs: what its downloads are called in a manifest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Platform {
    pub os: &'static str,
    pub arch: &'static str,
    /// `None` for a copy no installer put here, such as one built from source.
    pub kind: Option<Kind>,
}

/// The public key, or `None` while there is none.
pub fn public_key() -> Option<PublicKey> {
    parse_key(PUBLIC_KEY)
}

fn unwrap_base64(text: &str) -> Option<String> {
    let bytes = base64::engine::general_purpose::STANDARD.decode(text.trim()).ok()?;
    String::from_utf8(bytes).ok()
}

pub(super) fn parse_key(text: &str) -> Option<PublicKey> {
    PublicKey::decode(&unwrap_base64(text)?).ok()
}

/// The manifest in `body`, if `key` signed it.
pub fn read(body: &[u8], key: &PublicKey) -> Result<Manifest, String> {
    let envelope: Envelope =
        serde_json::from_slice(body).map_err(|e| format!("it could not be read: {e}"))?;
    let signature = unwrap_base64(&envelope.signature)
        .and_then(|text| Signature::decode(&text).ok())
        .ok_or("its signature could not be read")?;
    // `false`: only the current kind of signature, over a hash of the text.
    key.verify(envelope.signed.as_bytes(), &signature, false)
        .map_err(|_| "it was not signed by the people who make Jatayu")?;
    let manifest: Manifest =
        serde_json::from_str(&envelope.signed).map_err(|e| format!("it could not be read: {e}"))?;
    Ok(manifest)
}

/// What a release means to one copy of the app.
#[derive(Debug, Clone, PartialEq)]
pub struct Offer {
    pub version: Version,
    pub published: Option<Timestamp>,
    pub page: String,
    /// The installer that replaces this copy; `None` when there is nothing
    /// that does, and the person has to fetch one from the page.
    pub file: Option<(Kind, File)>,
}

/// What `manifest` offers a copy at version `current` on `platform`: nothing
/// when it is no newer, or was not built for this kind of computer at all.
pub fn offer(manifest: &Manifest, current: &Version, platform: &Platform) -> Option<Offer> {
    if manifest.version <= *current {
        return None;
    }
    let here = format!("{}-{}-", platform.os, platform.arch);
    if !manifest.files.keys().any(|key| key.starts_with(&here)) {
        return None;
    }
    let file = platform.kind.and_then(|kind| {
        let file = manifest.files.get(&format!("{here}{}", kind.name()))?;
        Some((kind, file.clone()))
    });
    Some(Offer {
        version: manifest.version.clone(),
        published: manifest.published,
        page: manifest.page.clone(),
        file,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A throwaway key, and `latest.json` as `scripts/update-manifest.mjs`
    /// and `tauri signer sign` made it with that key. Remade by the commands
    /// in `tests/fixtures/updates/README.md`.
    const KEY: &str = include_str!("../../tests/fixtures/updates/test.pub");
    const LATEST: &str = include_str!("../../tests/fixtures/updates/latest.json");

    fn read_fixture() -> Manifest {
        read(LATEST.as_bytes(), &parse_key(KEY).unwrap()).unwrap()
    }

    fn linux(kind: Option<Kind>) -> Platform {
        Platform { os: "linux", arch: "x86_64", kind }
    }

    /// A key file that is not empty has to be a key: a typo in it would ship
    /// an app that can never be updated, and say nothing.
    #[test]
    fn the_built_in_key_is_absent_or_a_key() {
        assert!(PUBLIC_KEY.trim().is_empty() || public_key().is_some(), "updater.pub is not a key");
    }

    #[test]
    fn what_the_workflow_writes_is_read() {
        let manifest = read_fixture();
        assert_eq!(manifest.version, Version::parse("9.9.9-alpha.2").unwrap());
        assert!(manifest.published.is_some());
        let keys: Vec<&str> = manifest.files.keys().map(String::as_str).collect();
        assert_eq!(
            keys,
            [
                "linux-x86_64-appimage",
                "linux-x86_64-deb",
                "linux-x86_64-rpm",
                "macos-aarch64-app",
                "windows-x86_64-msi",
                "windows-x86_64-nsis",
            ]
        );
        let deb = &manifest.files["linux-x86_64-deb"];
        assert_eq!(deb.name, "Jatayu_9.9.9-alpha.2_amd64.deb");
        assert!(deb.url.starts_with("https://github.com/"), "{}", deb.url);
        assert!(deb.url.ends_with(&deb.name), "{}", deb.url);
        assert_eq!(deb.sha256.len(), 64);
        assert!(deb.size > 0);
    }

    #[test]
    fn a_changed_manifest_is_refused() {
        let key = parse_key(KEY).unwrap();
        let changed = LATEST.replace("9.9.9-alpha.2", "9.9.9-alpha.3");
        assert_ne!(changed, LATEST);
        let why = read(changed.as_bytes(), &key).unwrap_err();
        assert!(why.contains("not signed"), "{why}");
        assert!(read(b"<html>not found</html>", &key).is_err());
        assert!(read(br#"{"signed":"{}","signature":"AAAA"}"#, &key).is_err());
    }

    #[test]
    fn only_a_newer_release_is_offered() {
        let manifest = read_fixture();
        let offered = |current: &str| {
            offer(&manifest, &Version::parse(current).unwrap(), &linux(Some(Kind::Deb))).is_some()
        };
        assert!(offered("1.0.0"));
        assert!(offered("9.9.9-alpha.1"));
        assert!(!offered("9.9.9-alpha.2"));
        // The release itself comes after its alphas.
        assert!(!offered("9.9.9-alpha.10"));
        assert!(!offered("9.9.9"));
    }

    #[test]
    fn each_install_gets_its_own_kind_of_file() {
        let manifest = read_fixture();
        let current = Version::new(1, 0, 0);
        let file = |platform: Platform| {
            offer(&manifest, &current, &platform).unwrap().file.map(|(_, file)| file.name)
        };
        assert!(file(linux(Some(Kind::AppImage))).unwrap().ends_with(".AppImage"));
        assert!(file(linux(Some(Kind::Rpm))).unwrap().ends_with(".rpm"));
        // Built from source: told of it, and replaces itself with nothing.
        assert_eq!(file(linux(None)), None);
        let mac = Platform { os: "macos", arch: "aarch64", kind: Some(Kind::App) };
        assert!(file(mac).unwrap().ends_with(".app.tar.gz"));
    }

    #[test]
    fn a_release_with_nothing_for_this_computer_is_not_mentioned() {
        let arm = Platform { os: "linux", arch: "aarch64", kind: Some(Kind::Deb) };
        assert_eq!(offer(&read_fixture(), &Version::new(1, 0, 0), &arm), None);
    }
}
