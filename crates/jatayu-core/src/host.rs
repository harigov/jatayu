//! Whether this process serves one person or several.
//!
//! A personal installation -- the desktop app on its own vault, `jatayu
//! serve` on one vault, the command line -- is [`HostMode::Personal`], and
//! everything behaves exactly as it always has. `jatayu serve --multi-user`
//! sets [`HostMode::MultiUser`] once, before anything else runs, and the
//! behaviour that differs for a server holding several people's vaults
//! (files always sealed, scratch kept in memory, no keychain, model
//! downloads for the administrator only, and so on) reads it from here.
//!
//! A process-wide fact rather than a per-vault one on purpose: it describes
//! the machine, not anybody's data, and it never changes while the process
//! runs. Set it once; a second call is ignored, as `set_app_dirs`'s is.

use std::sync::OnceLock;

/// See the module docs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum HostMode {
    /// One person, as every installation was before servers held several.
    #[default]
    Personal,
    /// A server holding several people's vaults, each under its own key.
    MultiUser,
}

static MODE: OnceLock<HostMode> = OnceLock::new();

/// Fix this process's mode. The first call wins; later ones are ignored.
pub fn set_host_mode(mode: HostMode) {
    let _ = MODE.set(mode);
}

/// This process's mode: [`HostMode::Personal`] unless something set it.
pub fn host_mode() -> HostMode {
    MODE.get().copied().unwrap_or_default()
}

/// Shorthand for `host_mode() == HostMode::MultiUser`.
pub fn is_multi_user() -> bool {
    host_mode() == HostMode::MultiUser
}

/// Where one person's files live on a server holding several people's
/// vaults: handed to their vault ([`crate::Vault::set_layout`]) and service
/// before it opens. A personal installation never makes one, and everything
/// keeps reading the folders it always read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UserLayout {
    /// This person's own directory on the server (`<root>/users/<id>`).
    pub root: std::path::PathBuf,
    /// Their vault directory.
    pub vault: std::path::PathBuf,
    /// Their Files folder: sealed files only, on a multi-user server.
    pub files: std::path::PathBuf,
    /// Where decrypted copies, upload staging, downloads, transcripts,
    /// browser profiles and the like live while in use: memory-backed on a
    /// server (the service's runtime directory), owner-only, wiped at lock.
    pub scratch: std::path::PathBuf,
    /// The backup's local manifest cache.
    pub backup_cache: std::path::PathBuf,
}

/// What the device id of a token issued for an MCP client starts with, put
/// there by the server's authentication and nowhere else.
pub const MCP_DEVICE_ID_PREFIX: &str = "mcp:";

// ---- what a household's administrator allowed ------------------------------

/// The addresses on the server's own network a household may reach, as the
/// administrator listed them on the Server page: an Ollama beside the
/// server, a Nextcloud, a NAS. Each entry is one address (`192.168.1.20`,
/// `fd00::5`), a range (`192.168.1.0/24`), or a host name (`nas.lan`,
/// `ollama`). Empty on a personal installation and on a server whose
/// administrator listed nothing, which is how both always behaved.
///
/// Process-wide, like the mode: it describes the machine's network, and the
/// checks that consult it (`jatayu_service::http`'s private-address guards)
/// are free functions with no vault in reach. Unlike the mode it can change
/// while the process runs -- the administrator edits it on the page.
static HOME_NETWORK: std::sync::RwLock<Vec<HomeEntry>> = std::sync::RwLock::new(Vec::new());

/// Whether the administrator said the database is backed up by its own
/// service (Supabase, RDS), so a person's backup leaves the database dump
/// out. See [`set_database_backed_up_elsewhere`].
static DATABASE_BACKED_UP_ELSEWHERE: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// One entry of [`HOME_NETWORK`], parsed.
#[derive(Debug, Clone, PartialEq, Eq)]
enum HomeEntry {
    /// An address and how many leading bits of it must match: 32 or 128 for
    /// one address.
    Range(std::net::IpAddr, u8),
    /// A host name, lowercased, with no trailing dot.
    Name(String),
}

/// Most entries the list may hold: it is typed by hand.
pub const MAX_HOME_NETWORK: usize = 64;

/// Read one entry as an administrator typed it, or say why it is not one.
pub fn parse_home_entry(raw: &str) -> Result<String, String> {
    home_entry(raw).map(|entry| match entry {
        HomeEntry::Range(ip, bits) if bits == full_bits(ip) => ip.to_string(),
        HomeEntry::Range(ip, bits) => format!("{ip}/{bits}"),
        HomeEntry::Name(name) => name,
    })
}

fn full_bits(ip: std::net::IpAddr) -> u8 {
    if ip.is_ipv4() { 32 } else { 128 }
}

fn home_entry(raw: &str) -> Result<HomeEntry, String> {
    let text = raw.trim().trim_start_matches('[').trim_end_matches(']').trim_end_matches('.');
    if text.is_empty() {
        return Err("an empty line is not an address".into());
    }
    if let Some((addr, bits)) = text.split_once('/') {
        let ip: std::net::IpAddr =
            addr.trim().parse().map_err(|_| format!("{text} is not an address range"))?;
        let bits: u8 =
            bits.trim().parse().map_err(|_| format!("{text} is not an address range"))?;
        if bits > full_bits(ip) {
            return Err(format!("{text} is not an address range"));
        }
        // A range wider than a home network is a way to reach anything.
        let narrowest = if ip.is_ipv4() { 8 } else { 32 };
        if bits < narrowest {
            return Err(format!("{text} is wider than a home network"));
        }
        return Ok(HomeEntry::Range(ip, bits));
    }
    if let Ok(ip) = text.parse::<std::net::IpAddr>() {
        if ip.is_unspecified() {
            return Err(format!("{text} is not one machine"));
        }
        return Ok(HomeEntry::Range(ip, full_bits(ip)));
    }
    let name = text.to_ascii_lowercase();
    let label_ok = |l: &str| {
        !l.is_empty()
            && l.len() <= 63
            && l.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
            && !l.starts_with('-')
            && !l.ends_with('-')
    };
    if name.len() > 253 || !name.split('.').all(label_ok) {
        return Err(format!("{text} is not a host name or an address"));
    }
    Ok(HomeEntry::Name(name))
}

/// Replace the list. Every entry must parse ([`parse_home_entry`]); nothing
/// changes when one does not.
pub fn set_home_network(entries: &[String]) -> Result<(), String> {
    if entries.len() > MAX_HOME_NETWORK {
        return Err(format!("at most {MAX_HOME_NETWORK} addresses"));
    }
    let parsed = entries.iter().map(|e| home_entry(e)).collect::<Result<Vec<_>, _>>()?;
    *HOME_NETWORK.write().unwrap_or_else(|p| p.into_inner()) = parsed;
    Ok(())
}

/// Whether `ip` is one the administrator allowed.
pub fn is_home_address(ip: std::net::IpAddr) -> bool {
    let ip = ip.to_canonical();
    HOME_NETWORK.read().unwrap_or_else(|p| p.into_inner()).iter().any(|entry| match entry {
        HomeEntry::Range(net, bits) => in_range(ip, *net, *bits),
        HomeEntry::Name(_) => false,
    })
}

/// Whether `host` -- a name or an address, as `url::Url::host_str` gives it
/// -- is one the administrator allowed: a listed name exactly, or an address
/// in a listed range.
pub fn is_home_host(host: &str) -> bool {
    let text = host.trim().trim_start_matches('[').trim_end_matches(']').trim_end_matches('.');
    if text.is_empty() {
        return false;
    }
    if let Ok(ip) = text.parse::<std::net::IpAddr>() {
        return is_home_address(ip);
    }
    let name = text.to_ascii_lowercase();
    HOME_NETWORK
        .read()
        .unwrap_or_else(|p| p.into_inner())
        .iter()
        .any(|entry| matches!(entry, HomeEntry::Name(n) if *n == name))
}

fn in_range(ip: std::net::IpAddr, net: std::net::IpAddr, bits: u8) -> bool {
    match (ip, net) {
        (std::net::IpAddr::V4(a), std::net::IpAddr::V4(b)) => {
            let mask = if bits == 0 { 0 } else { u32::MAX << (32 - u32::from(bits)) };
            u32::from(a) & mask == u32::from(b) & mask
        }
        (std::net::IpAddr::V6(a), std::net::IpAddr::V6(b)) => {
            let mask = if bits == 0 { 0 } else { u128::MAX << (128 - u32::from(bits)) };
            u128::from(a) & mask == u128::from(b) & mask
        }
        _ => false,
    }
}

/// Whether a host names a machine on the person's own network rather than on
/// the open internet: this computer, a private (RFC 1918 or unique-local) or
/// link-local address, a Tailscale address (`100.64.0.0/10`,
/// `fd7a:115c:a1e0::/48`, `*.ts.net`), a `.local` or other home-network name,
/// or a bare single-label name such as `nas`.
///
/// Two callers lean on it for opposite reasons. Anything that would send a
/// credential over plain `http://` allows it only for a host this says yes
/// to, because a network the person runs is not one a stranger can read.
/// And the Feed's assistant tool refuses to *follow* such a host, because a
/// source it adds is fetched on a schedule and a private address is the one
/// thing a prompt-injected "follow this feed" must never reach; a person
/// adding their own self-hosted feed does it in the interface instead.
///
/// Textual, with no lookup, so that it answers the same offline and cannot be
/// moved by DNS. It is therefore about what the *name* says: a public name
/// that happens to resolve to a private address is not one of these, which is
/// why a fetch that must not reach the private network also filters what the
/// name resolves to (see `jatayu_service::http::public_client`).
///
/// `host` is as `url::Url::host_str` gives it: an IPv6 literal may keep its
/// brackets. Written against raw octets and segments for the reason
/// `jatayu_service::http::is_forbidden_address` is.
pub fn is_private_network_host(host: &str) -> bool {
    let host = host
        .trim()
        .trim_start_matches('[')
        .trim_end_matches(']')
        .trim_end_matches('.')
        .to_ascii_lowercase();
    if host.is_empty() {
        return false;
    }
    if let Ok(ip) = host.parse::<std::net::IpAddr>() {
        return match ip {
            std::net::IpAddr::V4(v4) => {
                let o = v4.octets();
                o[0] == 127
                    || o == [0, 0, 0, 0]
                    || o[0] == 10
                    || (o[0] == 172 && (16..=31).contains(&o[1]))
                    || (o[0] == 192 && o[1] == 168)
                    || (o[0] == 169 && o[1] == 254)
                    || (o[0] == 100 && (64..=127).contains(&o[1]))
            }
            std::net::IpAddr::V6(v6) => {
                let s = v6.segments();
                s == [0, 0, 0, 0, 0, 0, 0, 1]
                    || s == [0; 8]
                    // fe80::/10 link-local, fec0::/10 (deprecated) site-local,
                    // and fc00::/7 unique-local, which holds Tailscale's
                    // fd7a:115c:a1e0::/48.
                    || s[0] & 0xffc0 == 0xfe80
                    || s[0] & 0xffc0 == 0xfec0
                    || s[0] & 0xfe00 == 0xfc00
            }
        };
    }
    // A name that is all digits and dots but did not parse as an address is
    // not a home-network name; treating it as one would hand a malformed
    // address the exemption.
    if host.chars().all(|c| c.is_ascii_digit() || c == '.') {
        return false;
    }
    !host.contains('.')
        || host.ends_with(".localhost")
        || [".local", ".ts.net", ".lan", ".home.arpa", ".internal"]
            .iter()
            .any(|suffix| host.ends_with(suffix))
}

/// Say whether the database is backed up by its own service. Set by the
/// household server from its settings, at start and when they change.
pub fn set_database_backed_up_elsewhere(yes: bool) {
    DATABASE_BACKED_UP_ELSEWHERE.store(yes, std::sync::atomic::Ordering::SeqCst);
}

/// See [`set_database_backed_up_elsewhere`].
pub fn database_backed_up_elsewhere() -> bool {
    DATABASE_BACKED_UP_ELSEWHERE.load(std::sync::atomic::Ordering::SeqCst)
}

#[cfg(test)]
mod home_network_tests {
    use super::*;

    #[test]
    fn private_network_hosts_are_told_from_public_ones() {
        for host in [
            "localhost",
            "LOCALHOST.",
            "127.1.2.3",
            "169.254.169.254",
            "[fe80::1]",
            "fc00::1",
            "fec0::1",
            "box.local",
            "box.home.arpa",
            "myhost.tailnet.ts.net",
            "router",
        ] {
            assert!(is_private_network_host(host), "{host} should be private");
        }
        for host in ["example.com", "8.8.8.8", "2606:4700::1111", "100.63.255.255", "", "1.2.3"] {
            assert!(!is_private_network_host(host), "{host} should be public");
        }
    }

    #[test]
    fn entries_are_read_as_typed_and_wide_ranges_are_refused() {
        assert_eq!(parse_home_entry(" 192.168.1.20 ").unwrap(), "192.168.1.20");
        assert_eq!(parse_home_entry("192.168.1.0/24").unwrap(), "192.168.1.0/24");
        assert_eq!(parse_home_entry("NAS.lan.").unwrap(), "nas.lan");
        assert_eq!(parse_home_entry("[fd00::5]").unwrap(), "fd00::5");
        for bad in ["", "0.0.0.0", "10.0.0.0/4", "1.2.3.4/33", "bad host", "-x.lan", "a/b"] {
            assert!(parse_home_entry(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn an_address_matches_a_listed_range_or_name_and_nothing_else() {
        set_home_network(&["192.168.1.0/24".into(), "ollama".into(), "fd00::5".into()]).unwrap();
        assert!(is_home_host("192.168.1.77"));
        assert!(is_home_host("OLLAMA"));
        assert!(is_home_host("[fd00::5]"));
        assert!(is_home_address("::ffff:192.168.1.9".parse().unwrap()));
        assert!(!is_home_host("192.168.2.1"));
        assert!(!is_home_host("127.0.0.1"));
        assert!(!is_home_host("ollama.example.com"));
        assert!(set_home_network(&["nope nope".into()]).is_err());
        // A refused list changes nothing.
        assert!(is_home_host("ollama"));
        set_home_network(&[]).unwrap();
        assert!(!is_home_host("ollama"));
    }
}

// ---- the household's sign-in registrations ----------------------------------

/// A provider a household server may hold one sign-in registration for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SignInProvider {
    Google,
    Microsoft,
}

impl SignInProvider {
    pub const ALL: [SignInProvider; 2] = [SignInProvider::Google, SignInProvider::Microsoft];

    /// The provider whose authorization page `auth_url` is, if it is one of
    /// these. Read from the host alone, exactly.
    pub fn for_auth_url(auth_url: &str) -> Option<SignInProvider> {
        let host = url::Url::parse(auth_url).ok()?.host_str()?.to_ascii_lowercase();
        match host.as_str() {
            "accounts.google.com" => Some(SignInProvider::Google),
            "login.microsoftonline.com" => Some(SignInProvider::Microsoft),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            SignInProvider::Google => "Google",
            SignInProvider::Microsoft => "Microsoft",
        }
    }
}

/// One registration with a provider: Google's "Desktop app" type or
/// Microsoft's "Mobile and desktop applications" type, both of which accept a
/// loopback return address on any port, so one serves every device.
#[derive(Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SignInRegistration {
    pub client_id: String,
    /// Google issues one even for a desktop app; Microsoft's public clients
    /// have none.
    #[serde(default)]
    pub client_secret: Option<String>,
}

impl std::fmt::Debug for SignInRegistration {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SignInRegistration")
            .field("client_id", &self.client_id)
            .field("client_secret", &self.client_secret.as_ref().map(|_| "<sealed>"))
            .finish()
    }
}

/// Every registration the household holds, sealed in the system vault.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SignInRegistrations {
    #[serde(default)]
    pub google: Option<SignInRegistration>,
    #[serde(default)]
    pub microsoft: Option<SignInRegistration>,
}

impl SignInRegistrations {
    pub fn get(&self, provider: SignInProvider) -> Option<&SignInRegistration> {
        match provider {
            SignInProvider::Google => self.google.as_ref(),
            SignInProvider::Microsoft => self.microsoft.as_ref(),
        }
    }

    pub fn set(&mut self, provider: SignInProvider, registration: Option<SignInRegistration>) {
        match provider {
            SignInProvider::Google => self.google = registration,
            SignInProvider::Microsoft => self.microsoft = registration,
        }
    }
}
