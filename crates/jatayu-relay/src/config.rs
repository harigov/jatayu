//! The relay's settings, all from the environment, all checked before it
//! starts: a relay that starts is one that is set up.
//!
//! A platform is on when its settings are there.

use std::net::SocketAddr;
use std::sync::Arc;

use crate::pass::Passes;
use crate::platform::Platform;
use crate::platform::apple::{Apple, AppleVoip, Hosts};
use crate::platform::google::Google;

pub struct Config {
    pub listen: SocketAddr,
    /// Whether callers reach this through a proxy that says who they are in
    /// `X-Forwarded-For`. Off, that header is somebody's own word.
    pub behind_proxy: bool,
    pub passes: Passes,
    pub platforms: Vec<Arc<dyn Platform>>,
}

impl Config {
    /// `get` reads one variable: `std::env::var`, or a test's own.
    pub fn read(get: impl Fn(&str) -> Option<String>) -> Result<Self, String> {
        let get = |name: &str| get(name).map(|v| v.trim().to_string()).filter(|v| !v.is_empty());
        let need = |name: &str| get(name).ok_or(format!("{name} is not set"));

        let listen = match (get("JATAYU_RELAY_LISTEN"), get("PORT")) {
            (Some(listen), _) => listen,
            // What Cloud Run and its like say it in.
            (None, Some(port)) => format!("0.0.0.0:{port}"),
            (None, None) => "0.0.0.0:8080".into(),
        };
        let listen = listen
            .parse()
            .map_err(|_| format!("{listen:?} is not an address and port to listen on"))?;

        let secret = unhex(&need("JATAYU_RELAY_SECRET")?).ok_or(
            "JATAYU_RELAY_SECRET must be 64 hex digits: make one with `openssl rand -hex 32`",
        )?;

        let mut platforms: Vec<Arc<dyn Platform>> = Vec::new();
        if let Some(key) = get("JATAYU_RELAY_APNS_KEY") {
            let key_id = need("JATAYU_RELAY_APNS_KEY_ID")?;
            let team_id = need("JATAYU_RELAY_APNS_TEAM_ID")?;
            let topic = need("JATAYU_RELAY_APNS_TOPIC")?;
            let http = crate::http_client()?;
            platforms.push(Arc::new(Apple::new(
                http.clone(),
                Hosts::default(),
                &key,
                &key_id,
                &team_id,
                &topic,
            )?));
            platforms.push(Arc::new(AppleVoip::new(
                http,
                Hosts::default(),
                &key,
                &key_id,
                &team_id,
                &topic,
            )?));
        }
        if let Some(project) = get("JATAYU_RELAY_FCM_PROJECT") {
            let credentials = get("JATAYU_RELAY_FCM_CREDENTIALS");
            platforms.push(Arc::new(Google::new(
                crate::http_client()?,
                &project,
                credentials.as_deref(),
            )?));
        }
        if platforms.is_empty() {
            return Err(
                "no push service is set up: set JATAYU_RELAY_APNS_KEY or JATAYU_RELAY_FCM_PROJECT"
                    .into(),
            );
        }

        Ok(Self {
            listen,
            behind_proxy: get("JATAYU_RELAY_BEHIND_PROXY").is_some_and(|v| v == "1"),
            passes: Passes::new(&secret),
            platforms,
        })
    }
}

fn unhex(text: &str) -> Option<[u8; 32]> {
    if text.len() != 64 || !text.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let mut out = [0u8; 32];
    for (i, byte) in out.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&text[i * 2..i * 2 + 2], 16).ok()?;
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A throwaway key that signs nothing real: the one `jatayu-service`'s
    /// tests use, as the base64 alone.
    const KEY: &str = "MIGHAgEAMBMGByqGSM49AgEGCCqGSM49AwEHBG0wawIBAQQgc4pGBIk5K3JU6y2Q\
        LYReJj4z936n7+fdtBzwETRoQ/uhRANCAASdT61WUOLjqtXXRp+AHozr7M+V1WNb\
        XZG/3RSgAqdb2DiCkew1dG/vLAbK5CBdlYb82iecluGhV+y7hjXez4Cy";

    fn read(change: &[(&str, &str)]) -> Result<Config, String> {
        let secret = "ab".repeat(32);
        let mut vars = std::collections::HashMap::from([
            ("JATAYU_RELAY_SECRET", secret.as_str()),
            ("JATAYU_RELAY_APNS_KEY", KEY),
            ("JATAYU_RELAY_APNS_KEY_ID", "ABC123DEFG"),
            ("JATAYU_RELAY_APNS_TEAM_ID", "TEAM123456"),
            ("JATAYU_RELAY_APNS_TOPIC", "app.example"),
        ]);
        vars.extend(change.iter().copied());
        Config::read(|name| vars.get(name).map(|v| v.to_string()))
    }

    #[test]
    fn a_whole_setup_is_read() {
        let config = read(&[]).unwrap();
        assert_eq!(config.listen.port(), 8080);
        assert!(!config.behind_proxy);
        let names: Vec<_> = config.platforms.iter().map(|p| p.name()).collect();
        assert_eq!(names, ["ios", "ios-voip"]);
        assert_eq!(read(&[("PORT", "9000")]).unwrap().listen.port(), 9000);
        let pem = format!("-----BEGIN PRIVATE KEY-----\r\n{KEY}\r\n-----END PRIVATE KEY-----\r\n");
        assert!(read(&[("JATAYU_RELAY_APNS_KEY", &pem)]).is_ok());
    }

    #[test]
    fn fcm_is_on_when_its_project_is_set() {
        let config =
            read(&[("JATAYU_RELAY_APNS_KEY", ""), ("JATAYU_RELAY_FCM_PROJECT", "jatayu-cloud")])
                .unwrap();
        let names: Vec<_> = config.platforms.iter().map(|p| p.name()).collect();
        assert_eq!(names, ["android"]);
    }

    #[test]
    fn what_is_missing_or_wrong_is_named_and_the_key_never_shown() {
        for (name, value) in [
            ("JATAYU_RELAY_SECRET", ""),
            ("JATAYU_RELAY_SECRET", "short"),
            ("JATAYU_RELAY_APNS_KEY", ""),
            ("JATAYU_RELAY_APNS_KEY", "MIGHAgEA"),
            ("JATAYU_RELAY_APNS_KEY_ID", "short"),
            ("JATAYU_RELAY_APNS_TEAM_ID", ""),
            ("JATAYU_RELAY_APNS_TOPIC", ""),
            ("JATAYU_RELAY_LISTEN", "somewhere"),
        ] {
            let why = read(&[(name, value)]).err().unwrap_or_else(|| panic!("{name}={value}"));
            assert!(!why.contains("MIGH"), "{why}");
        }
    }
}
