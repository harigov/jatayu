//! The household server's own settings: the address its links name, the home
//! network people's assistants may reach, and whether the database has
//! backups of its own. One small file in the server's directory, readable
//! before the system vault exists -- links need the address at once -- and
//! changed from the administrator's page.

use jatayu_core::host::{
    MAX_HOME_NETWORK, parse_home_entry, set_database_backed_up_elsewhere, set_home_network,
};
use jatayu_server::admin::wire::{DatabaseInfo, ServerSettings};
use jatayu_service::error::{CommandError, CommandResult, codes};
use jatayu_vault::layout::ServerLayout;
use std::path::{Path, PathBuf};

/// The environment variable that names the database, as the Postgres store
/// reads it. Spelled here because this crate does not link the store itself.
pub(crate) const DATABASE_URL_ENV: &str = "JATAYU_DATABASE_URL";

/// Where the settings are kept.
pub(crate) fn file(layout: &ServerLayout) -> PathBuf {
    layout.server_dir().join("settings.json")
}

/// The saved settings, or the defaults when there are none (or the file is
/// unreadable, which is said once: the server still has to start). Applied to
/// the process, so what the file says is what the checks use from now on.
pub(crate) fn load(layout: &ServerLayout) -> ServerSettings {
    let settings = match std::fs::read(file(layout)) {
        Ok(bytes) => match serde_json::from_slice::<ServerSettings>(&bytes) {
            Ok(s) => s,
            Err(e) => {
                eprintln!("warning: the server's settings file could not be read ({e})");
                ServerSettings::default()
            }
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => ServerSettings::default(),
        Err(e) => {
            eprintln!("warning: the server's settings file could not be read ({e})");
            ServerSettings::default()
        }
    };
    if let Err(e) = apply(&settings) {
        eprintln!("warning: the saved home network was not applied ({e})");
    }
    settings
}

/// Check `settings`, write them and apply them. Returns what was kept, in its
/// normal form.
pub(crate) fn save(
    layout: &ServerLayout,
    settings: ServerSettings,
) -> CommandResult<ServerSettings> {
    let settings = validate(settings).map_err(|m| CommandError::new(codes::INVALID, m))?;
    let json = serde_json::to_vec_pretty(&settings)
        .map_err(|e| CommandError::new(codes::INTERNAL, e.to_string()))?;
    write_private(&file(layout), &json)
        .map_err(|e| CommandError::new(codes::IO, format!("the settings were not saved: {e}")))?;
    apply(&settings).map_err(|m| CommandError::new(codes::INVALID, m))?;
    Ok(settings)
}

/// Hand the settings to the checks that consult them.
pub(crate) fn apply(settings: &ServerSettings) -> Result<(), String> {
    set_database_backed_up_elsewhere(settings.database_backed_up_elsewhere);
    set_home_network(&settings.home_network)
}

/// A temp file beside the target, owner-only, then renamed over it: a crash
/// leaves the old settings or the new, never half of either.
fn write_private(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    let temp = path.with_extension("json.tmp");
    let _ = std::fs::remove_file(&temp);
    let mut out =
        std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&temp)?;
    out.write_all(bytes)?;
    out.sync_all()?;
    drop(out);
    std::fs::rename(&temp, path).inspect_err(|_| {
        let _ = std::fs::remove_file(&temp);
    })
}

/// The settings as they will be kept: the address trimmed and checked, each
/// home-network entry in its normal form, repeats dropped.
pub(crate) fn validate(settings: ServerSettings) -> Result<ServerSettings, String> {
    let public_address = match settings.public_address.as_deref().map(str::trim) {
        None | Some("") => None,
        Some(address) => Some(check_address(address)?),
    };
    if settings.home_network.len() > MAX_HOME_NETWORK {
        return Err(format!("at most {MAX_HOME_NETWORK} home network addresses"));
    }
    let mut home_network: Vec<String> = Vec::new();
    for raw in &settings.home_network {
        if raw.trim().is_empty() {
            continue;
        }
        let one = parse_home_entry(raw)?;
        if !home_network.contains(&one) {
            home_network.push(one);
        }
    }
    Ok(ServerSettings {
        public_address,
        home_network,
        database_backed_up_elsewhere: settings.database_backed_up_elsewhere,
    })
}

/// `host`, `host:port` or `[v6]:port`: nothing a link could not carry.
pub(crate) fn check_address(address: &str) -> Result<String, String> {
    let said = |why: &str| {
        format!(
            "the server's address {why}: use a host name or address, with a port if it is not the usual one"
        )
    };
    if address.len() > 253 {
        return Err(said("is too long"));
    }
    if address.contains("://") || address.contains(['/', '?', '#', '@', '\\']) {
        return Err(said("must not have a scheme, a path or a user name"));
    }
    if address.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(said("must not have spaces in it"));
    }
    let port_ok = |port: &str| port.parse::<u16>().is_ok_and(|p| p > 0);
    if let Some(rest) = address.strip_prefix('[') {
        let (inside, after) =
            rest.split_once(']').ok_or_else(|| said("has an unclosed bracket"))?;
        if inside.parse::<std::net::Ipv6Addr>().is_err() {
            return Err(said("is not an IPv6 address inside its brackets"));
        }
        return match after {
            "" => Ok(address.to_string()),
            _ => match after.strip_prefix(':') {
                Some(port) if port_ok(port) => Ok(address.to_string()),
                _ => Err(said("has a port that is not a number")),
            },
        };
    }
    let (host, port) = match address.split_once(':') {
        None => (address, None),
        Some((host, port)) if !port.contains(':') => (host, Some(port)),
        Some(_) => return Err(said("is a bare IPv6 address; put it in [brackets]")),
    };
    if let Some(port) = port
        && !port_ok(port)
    {
        return Err(said("has a port that is not a number"));
    }
    let name_ok = !host.is_empty()
        && host.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.' || c == '_')
        && !host.starts_with(['.', '-'])
        && !host.contains("..");
    if !name_ok {
        return Err(said("is not a host name or address"));
    }
    Ok(address.to_string())
}

/// `address` with `port` when it names none.
pub(crate) fn with_port(address: &str, port: u16) -> String {
    if address.starts_with('[') {
        return if address.ends_with(']') {
            format!("{address}:{port}")
        } else {
            address.to_string()
        };
    }
    crate::users::host_with_port(address, port)
}

/// Which database people's vaults are on, for the page.
pub(crate) fn database_info() -> DatabaseInfo {
    let url = std::env::var(DATABASE_URL_ENV).unwrap_or_default();
    if url.trim().is_empty() {
        return DatabaseInfo { backend: "sqlite".into(), host: None, dump_available: false };
    }
    DatabaseInfo {
        backend: "postgres".into(),
        host: database_host(&url),
        dump_available: on_path("pg_dump"),
    }
}

/// Whether the server's database is Postgres.
pub(crate) fn uses_postgres() -> bool {
    std::env::var(DATABASE_URL_ENV).is_ok_and(|u| !u.trim().is_empty())
}

/// The host a Postgres address names, with no user, password or port. Reads a
/// `postgres://` URL and a `host=... port=...` string, loosely; `None` when
/// it is neither.
pub(crate) fn database_host(url: &str) -> Option<String> {
    let url = url.trim();
    let host = if let Some((_, rest)) = url.split_once("://") {
        let authority = rest.split(['/', '?']).next().unwrap_or_default();
        let hosts = authority.rsplit_once('@').map_or(authority, |(_, h)| h);
        let first = hosts.split(',').next().unwrap_or_default();
        if let Some(v6) = first.strip_prefix('[') {
            v6.split(']').next().unwrap_or_default().to_string()
        } else {
            first.split(':').next().unwrap_or_default().to_string()
        }
    } else {
        // `host=db port=5432 user=...`, a value possibly in single quotes.
        let mut found = None;
        let mut rest = url;
        while let Some(at) = rest.find('=') {
            let key = rest[..at].rsplit(char::is_whitespace).next().unwrap_or_default();
            let after = rest[at + 1..].trim_start();
            let (value, tail) = if let Some(quoted) = after.strip_prefix('\'') {
                quoted.split_once('\'').unwrap_or((quoted, ""))
            } else {
                after.split_once(char::is_whitespace).unwrap_or((after, ""))
            };
            if key == "host" {
                found = Some(value.split(',').next().unwrap_or_default().to_string());
                break;
            }
            rest = tail;
        }
        found?
    };
    (!host.is_empty()).then_some(host)
}

/// Whether an executable called `name` is in a directory on `PATH`.
fn on_path(name: &str) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::env::var_os("PATH").is_some_and(|paths| {
        std::env::split_paths(&paths).any(|dir| {
            std::fs::metadata(dir.join(name))
                .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings(address: Option<&str>, home: &[&str]) -> ServerSettings {
        ServerSettings {
            public_address: address.map(str::to_string),
            home_network: home.iter().map(|s| s.to_string()).collect(),
            database_backed_up_elsewhere: false,
        }
    }

    #[test]
    fn addresses_are_a_host_with_an_optional_port() {
        for good in [
            "box.example.com",
            "box.example.com:8443",
            "192.168.1.5:7397",
            "[::1]:7397",
            "[fd00::1]",
            "jatayu",
        ] {
            assert_eq!(check_address(good).as_deref(), Ok(good), "{good}");
        }
        let long = "a".repeat(254);
        for bad in [
            "https://box.example.com",
            "box.example.com/x",
            "me@box",
            "box:abc",
            "box:0",
            "box:99999",
            "a b",
            "::1",
            "[::1",
            "[nope]:1",
            ".box",
            "",
            long.as_str(),
        ] {
            assert!(check_address(bad).is_err(), "{bad:?} should be refused");
        }
    }

    #[test]
    fn validation_trims_empties_and_normalises() {
        let kept =
            validate(settings(Some("  box.example.com  "), &["192.168.1.7", " ", "192.168.1.7"]))
                .unwrap();
        assert_eq!(kept.public_address.as_deref(), Some("box.example.com"));
        assert_eq!(kept.home_network.len(), 1, "blank and repeated entries are dropped");
        assert_eq!(validate(settings(Some("   "), &[])).unwrap().public_address, None);
        assert!(validate(settings(None, &["not an address!"])).is_err());
        let many: Vec<String> = (0..=MAX_HOME_NETWORK).map(|i| format!("10.0.0.{i}")).collect();
        assert!(
            validate(ServerSettings { home_network: many, ..Default::default() }).is_err(),
            "too many entries"
        );
    }

    #[test]
    fn settings_round_trip_through_the_file() {
        let tmp = tempfile::tempdir().unwrap();
        let layout = ServerLayout::new(tmp.path(), Some(tmp.path().join("run")));
        layout.ensure().unwrap();
        assert_eq!(load(&layout), ServerSettings::default(), "missing file: defaults");
        let saved =
            save(&layout, settings(Some("box.example.com:8443"), &["192.168.1.7"])).unwrap();
        assert_eq!(load(&layout), saved);
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(file(&layout)).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        assert!(save(&layout, settings(Some("https://x"), &[])).is_err());
        assert_eq!(load(&layout), saved, "a refused save changes nothing");
        // Leave the process-wide home network as other tests expect it.
        let _ = set_home_network(&[]);
    }

    #[test]
    fn the_database_host_is_read_without_its_user_or_password() {
        assert_eq!(
            database_host("postgres://u:secret@db.internal:5432/jatayu").as_deref(),
            Some("db.internal")
        );
        assert_eq!(
            database_host("postgresql://u:p@[::1]:5432/x?sslmode=disable").as_deref(),
            Some("::1")
        );
        assert_eq!(database_host("postgres://db/jatayu").as_deref(), Some("db"));
        assert_eq!(
            database_host("user=u password=p host=db.example port=5432 dbname=x").as_deref(),
            Some("db.example")
        );
        assert_eq!(database_host("host='my db' user=u").as_deref(), Some("my db"));
        assert_eq!(database_host("garbage"), None);
        assert_eq!(database_host("postgres:///x"), None);
    }

    #[test]
    fn a_port_is_added_only_when_there_is_none() {
        assert_eq!(with_port("box.example.com", 7397), "box.example.com:7397");
        assert_eq!(with_port("box.example.com:443", 7397), "box.example.com:443");
        assert_eq!(with_port("[::1]", 7397), "[::1]:7397");
        assert_eq!(with_port("[::1]:9", 7397), "[::1]:9");
    }
}
