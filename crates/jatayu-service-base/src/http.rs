//! The application's one HTTP client, and the two things every caller of it
//! needs to get right.
//!
//! Most features in Jatayu send an ordinary web request through this
//! module's clients, among them: refreshing a subscribed calendar (`jatayu_service::feeds`);
//! syncing a calendar an account already has, over Google's or Microsoft's
//! own API rather than CalDAV (`jatayu_service::accountcal::google`,
//! `jatayu_service::accountcal::graph`); looking up what a book is called
//! (`jatayu_service::websearch`); fetching a remote image a message asked to load
//! (`jatayu_service::mail::view::remote_image`); once a call ends, sending a chunk
//! of speech to whichever remote transcriber the person configured
//! (`jatayu_service::speech::transcribe::openai`,
//! `jatayu_service::speech::transcribe::gemini`); and, when a person asks to leave a
//! mailing list that offers it, the one-click unsubscribe its mail named
//! (`jatayu_service::mail::unsubscribe`). Sharing the client is not about
//! connection pooling; it is about the settings below being decided once. A
//! `Client::builder()` written from scratch elsewhere in the tree is a second
//! timeout, a second redirect policy and a second chance to forget the size
//! cap, and the only sign of the mistake would be a wedged request some
//! months later. An API whose host this application names, and which needs a
//! client of its own, starts from [`pinned_builder`].
//!
//! Two other things in this application open a socket on purpose rather than
//! coming through here. `jatayu_service::local::files` downloads a model archive
//! that can run to hundreds of megabytes over its own client, on its own
//! long timeout, because this one's thirty-second budget would abort a real
//! download before it finished -- see that module's doc for why its caution
//! belongs there and not here. `jatayu_service::llm::client` talks to whichever
//! model the assistant or the quick tier is configured against, over `rig`'s
//! own client rather than this one, for the streaming and tool-calling shape
//! chat needs; `jatayu_service::accountcal::caldav` likewise keeps its own
//! WebDAV-verb client. Mail's IMAP and SMTP connections are not HTTP at all
//! and never come near this module.
//!
//! What is *not* shared, among the features that do use these clients, is the
//! prose, or the extra caution one caller needs that the others do not. A
//! 404 means "that subscription link has been revoked" to a calendar and
//! "nothing was found" to a lookup, so each caller maps status codes itself.
//! A remote image and a one-click unsubscribe link are the two addresses
//! among them that a *stranger* chose rather than the person using this
//! application, so each goes through a client that stays on the open
//! internet ([`public_client`], [`unsubscribe_client`]), with its own check
//! of a literal address and a generic `User-Agent` on top, rather than
//! trusting the far end the way a calendar subscription, an account sync or
//! a transcription request is. See `jatayu_service::feeds::fetch`,
//! `jatayu_service::websearch::get`, `jatayu_service::mail::view::remote_image` and
//! `jatayu_service::mail::unsubscribe`.
//!
//! # What this is allowed to talk to
//!
//! The address the user pasted into a calendar; the calendar API of an
//! account they signed into; the search endpoint behind a button they
//! pressed; an image address a message named -- fetched only once its
//! sender is trusted or the person asks, and only after
//! `jatayu_service::mail::view`'s own checks; the https address a list's
//! `List-Unsubscribe` header named for a one-click POST, only when the
//! person presses Unsubscribe, carrying nothing but RFC 8058's one fixed
//! line, and never a GET of any page -- and, if they chose a remote
//! transcriber over a local one, that transcriber's endpoint: OpenAI's,
//! Google's, or a base URL the person typed in for a compatible server of
//! their own. What travels there is speech only -- VAD cuts silence out
//! locally before anything is sent, per `jatayu_service::speech::transcribe`'s own
//! doc -- and never a voiceprint, which this application does not transmit
//! to anybody. Once a phone has turned the web app's notifications on, the
//! push service of that phone's browser -- Apple's, Google's, Mozilla's or
//! Microsoft's, and only those hosts -- is sent a notification sealed for
//! that browser alone (`jatayu_service::push`). Once a person has saved an Apple
//! push key of their own, the phone app's notifications go to Apple's push
//! service as well -- `api.push.apple.com`, and `api.sandbox.push.apple.com`
//! for a development build of the app, and only those two hosts -- through
//! [`public_client`], over HTTP/2 (which reqwest negotiates over TLS), with
//! the title and body in the clear and a token signed by that key, and
//! never a ringing call's secret (`jatayu_service::push::apns`). The desktop app
//! asks GitHub once
//! a day for the newest release, unless told not to, saying nothing about the
//! person or the vault; that and the download go through a client of its own,
//! in `jatayu-app`'s `updates`. There is no telemetry, no crash reporter and
//! no analytics anywhere in this application.
//! The webview's own network permissions are unchanged and remain none at
//! all — its content security policy still allows `connect-src 'self' ipc:`
//! — so nothing it renders can cause a request of its own; every request
//! this client makes is one a person, not a webview, chose.

use jatayu_core::llm::vendor;
use std::net::{IpAddr, SocketAddr};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use crate::error::{CommandError, CommandResult, codes};

/// Longest a single fetch may take, connection included.
const FETCH_TIMEOUT: Duration = Duration::from_secs(30);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

/// How many redirects to follow.
///
/// Publishers do redirect: `webcal://` links hand out short URLs, Outlook
/// moves feeds between regional hosts, and every image CDN in the world
/// bounces at least once.
const MAX_REDIRECTS: usize = 5;

/// Who this application says it is, on every request that names itself:
/// the shared clients here, a model download, a bank's API, a feed. One
/// spelling, so a publisher's logs see one product rather than five.
///
/// Not every request sends this. A page fetched to be read sends
/// [`BROWSER_USER_AGENT`]; a backup target, an MCP server's OAuth endpoints
/// and a stranger's remote image each send their own, on purpose -- see
/// those call sites.
pub const USER_AGENT: &str =
    concat!("Jatayu/", env!("CARGO_PKG_VERSION"), " (+", env!("CARGO_PKG_REPOSITORY"), ")");

/// The browser-shaped agent a page is fetched under to be read: many sites
/// refuse a bare product name before they serve anything at all. Still says
/// who is asking, inside the parentheses.
pub const BROWSER_USER_AGENT: &str = concat!(
    "Mozilla/5.0 (compatible; Jatayu/",
    env!("CARGO_PKG_VERSION"),
    "; +",
    env!("CARGO_PKG_REPOSITORY"),
    ")"
);

/// What a `402` from OpenRouter means to the person it is for.
pub const OPENROUTER_OUT_OF_CREDIT: &str = "Your OpenRouter credit has run out. \
     Add credit at openrouter.ai/settings/credits.";

/// The code for a request that failed in transport: [`codes::UNREACHABLE`]
/// when it never reached the server -- no connection, or no answer in time --
/// and [`codes::NETWORK`] for anything else that went wrong on the way.
pub fn transport_code(e: &reqwest::Error) -> &'static str {
    if e.is_connect() || e.is_timeout() { codes::UNREACHABLE } else { codes::NETWORK }
}

/// The shared client.
///
/// Built once, on first use. Default features give rustls, HTTP/2 and the
/// platform's own proxy settings, which is the right set: a work calendar
/// behind a corporate proxy is the common case rather than the exotic one.
///
/// On a server holding several people it is not that client. Every caller
/// of this function sends to an address somebody other than the
/// administrator may have named -- an endpoint typed into a model's
/// settings, a calendar server, a model list -- and the server's network is
/// everybody's, so it is the client [`public_client`] is: public addresses
/// only, no proxy, redirects held to the same rule -- plus the administrator's
/// listed home-network addresses ([`PublicOrHome`]), since what a person
/// configures may be an Ollama or a Nextcloud beside the server. (It keeps
/// this client's own user agent, which [`public_client`] does not send.) The few
/// callers that really do mean the server's own network, because the
/// administrator is the one who configured them, ask for [`host_client`].
pub fn client() -> CommandResult<&'static reqwest::Client> {
    if jatayu_core::host::is_multi_user() {
        static CLIENT: OnceLock<Result<reqwest::Client, String>> = OnceLock::new();
        return CLIENT
            .get_or_init(|| {
                reqwest::Client::builder()
                    .timeout(FETCH_TIMEOUT)
                    .connect_timeout(CONNECT_TIMEOUT)
                    .no_proxy()
                    .dns_resolver(Arc::new(PublicOrHome))
                    .redirect(home_redirect_policy(MAX_REDIRECTS, RedirectSchemes::HttpOrHttps))
                    .user_agent(USER_AGENT)
                    .build()
                    .map_err(|e| e.to_string())
            })
            .as_ref()
            .map_err(|e| {
                CommandError::new(codes::NETWORK, format!("could not start the fetcher: {e}"))
            });
    }
    host_client()
}

/// The client for a model service at `endpoint`: a person's own, or one the
/// server's administrator set up.
///
/// [`client`], except that an endpoint on this computer itself (`localhost`,
/// `127.0.0.1`: Ollama, a speech or image engine run next to the server) is
/// reached over [`host_client`] on a server holding several people, since
/// the engines an administrator runs are there. That exemption is a
/// trade-off, not a proof: nothing here can tell an engine the administrator
/// started from another loopback service a person typed a port for, so
/// narrowing it to administrator-configured engines is left to the settings
/// that may write an endpoint (owner-only). An address elsewhere on the
/// server's network, a LAN or a tailnet, stays out of reach -- including one
/// written as a number, which the resolver filter in [`client`] never sees
/// and which is refused here before any request is built.
pub fn model_client(endpoint: &str) -> CommandResult<&'static reqwest::Client> {
    if jatayu_core::llm::is_loopback(endpoint) {
        return host_client();
    }
    if jatayu_core::host::is_multi_user() {
        let with_scheme;
        let text = if endpoint.contains("://") {
            endpoint
        } else {
            with_scheme = format!("http://{endpoint}");
            &with_scheme
        };
        if let Some(host) =
            reqwest::Url::parse(text).ok().and_then(|u| u.host_str().map(String::from))
        {
            refuse_private_host(&host)?;
        }
    }
    client()
}

/// The shared client with no address filter: the one that reaches the
/// computer's own network and honours its proxy settings, whatever the
/// host's mode. [`client`] is this on a personal installation.
///
/// For the few requests that go where the *administrator* sent them and no
/// one else could change: an ntfy server on the tailnet
/// (`jatayu-server`'s wake notices), or an engine the administrator runs on
/// loopback. Never for an address a person typed.
pub fn host_client() -> CommandResult<&'static reqwest::Client> {
    static CLIENT: OnceLock<Result<reqwest::Client, String>> = OnceLock::new();
    CLIENT
        .get_or_init(|| {
            reqwest::Client::builder()
                .timeout(FETCH_TIMEOUT)
                .connect_timeout(CONNECT_TIMEOUT)
                .redirect(reqwest::redirect::Policy::limited(MAX_REDIRECTS))
                // Saying who we are is the polite thing to appear in
                // somebody's logs, and several publishers vary the document
                // by user agent more often than you would hope.
                .user_agent(USER_AGENT)
                .build()
                .map_err(|e| e.to_string())
        })
        .as_ref()
        .map_err(|e| CommandError::new(codes::NETWORK, format!("could not start the fetcher: {e}")))
}

/// The client for addresses a stranger chose: a message's remote images.
///
/// A check before the request is not enough on its own, for two reasons this
/// client exists to close. A redirect is a second address the far end picks
/// after the check has passed, and the shared client follows up to
/// [`MAX_REDIRECTS`] of them anywhere. And a name resolved once for the check
/// is resolved again by the connection, so a server answering a public
/// address the first time and `127.0.0.1` the second (DNS rebinding) walks
/// straight past it. So here the filter is *inside* the fetch: every name is
/// resolved by [`PublicOnly`], which drops private answers before a socket
/// can use them, and every redirect hop whose host is a literal address is
/// refused by the redirect policy -- the one case a resolver never sees. No
/// proxy, because a proxy resolves names itself and would be a way around
/// both.
pub fn public_client() -> CommandResult<&'static reqwest::Client> {
    static CLIENT: OnceLock<Result<reqwest::Client, String>> = OnceLock::new();
    CLIENT
        .get_or_init(|| {
            reqwest::Client::builder()
                .timeout(FETCH_TIMEOUT)
                .connect_timeout(CONNECT_TIMEOUT)
                .no_proxy()
                .dns_resolver(Arc::new(PublicOnly))
                .redirect(public_redirect_policy(MAX_REDIRECTS, RedirectSchemes::HttpOrHttps))
                .build()
                .map_err(|e| e.to_string())
        })
        .as_ref()
        .map_err(|e| CommandError::new(codes::NETWORK, format!("could not start the fetcher: {e}")))
}

/// The client for an address a *person* typed: a calendar subscription, a
/// followed feed.
///
/// On a personal installation the machine is the person's own, so their
/// home network is theirs to reach. On a server holding several people it
/// is everybody's network, and an address one of them types must not be a
/// way to knock on its loopback, its LAN or its tailnet and read the answer
/// in an error: resolver and redirect policy stay on the open internet.
/// That is now what [`client`] already does, so this is [`client`]; the name
/// stays for the call sites where the address is a person's, which say so.
pub fn person_client() -> CommandResult<&'static reqwest::Client> {
    client()
}

/// Whether `host`, as a person typed it for a mail or calendar server, names
/// somewhere on this computer or a private network: a numeric address in a
/// private range ([`is_forbidden_address`]) or a name that says so
/// ([`jatayu_core::is_private_network_host`] -- `localhost`, one-label
/// names, `.local`, `.lan`, a tailnet's `.ts.net`). Textual, so a public name
/// pointing inward is not caught here; see [`refuse_private_host`].
pub fn names_private_host(host: &str) -> bool {
    let host = host.trim();
    // On a household server the administrator lists what people may reach.
    if jatayu_core::host::is_home_host(host) {
        return false;
    }
    literal_ip(host).is_some_and(|ip| is_forbidden_address(ip, false))
        || jatayu_core::is_private_network_host(host)
        || match numeric_ipv4(host) {
            None => false,
            Some(None) => true,
            Some(Some(ip)) => is_forbidden_address(ip.into(), false),
        }
}

/// What a host made only of digits, dots and hex digits after `0x` means as
/// an address, the way `inet_aton` and a browser read it: `127.1`,
/// `0177.0.0.1`, `0x7f.1` and `2130706433` are all loopback, though none is
/// the canonical four-number form [`literal_ip`] parses.
///
/// `None` when the host is not that shape (an ordinary name, or a canonical
/// address, which [`literal_ip`] handles); `Some(None)` when it is that shape
/// but means no address -- a part out of range, a stray digit -- which the
/// caller treats as private rather than guess; `Some(Some(ip))` otherwise.
fn numeric_ipv4(host: &str) -> Option<Option<std::net::Ipv4Addr>> {
    let host = host.trim_end_matches('.');
    let numeric = |part: &str| {
        let hex = part.strip_prefix("0x").or_else(|| part.strip_prefix("0X"));
        !part.is_empty()
            && match hex {
                Some(rest) => rest.chars().all(|c| c.is_ascii_hexdigit()),
                None => part.chars().all(|c| c.is_ascii_digit()),
            }
    };
    let parts: Vec<&str> = host.split('.').collect();
    if parts.len() > 4 || !parts.iter().all(|p| numeric(p)) {
        return None;
    }
    // A canonical dotted quad is `literal_ip`'s to judge.
    if host.parse::<std::net::Ipv4Addr>().is_ok() {
        return None;
    }
    let value = |part: &str| -> Option<u64> {
        if let Some(rest) = part.strip_prefix("0x").or_else(|| part.strip_prefix("0X")) {
            u64::from_str_radix(if rest.is_empty() { "0" } else { rest }, 16).ok()
        } else if part.len() > 1 && part.starts_with('0') {
            u64::from_str_radix(&part[1..], 8).ok()
        } else {
            part.parse().ok()
        }
    };
    let numbers: Option<Vec<u64>> = parts.iter().map(|p| value(p)).collect();
    let Some(numbers) = numbers else { return Some(None) };
    let (last, leading) = numbers.split_last()?;
    // Every part but the last is one byte; the last fills what is left.
    let room = 8 * (4 - leading.len() as u32);
    if leading.iter().any(|&n| n > 255) || *last >= (1u64 << room) {
        return Some(None);
    }
    let mut address = *last;
    for (i, &n) in leading.iter().enumerate() {
        address |= n << (8 * (3 - i as u32));
    }
    Some(Some(std::net::Ipv4Addr::from(address as u32)))
}

/// On a server holding several people, refuse a mail or calendar server a
/// person named that is on the server's own network. Their sync connects from
/// the server, so such an address would be a way to probe it by the errors
/// that come back. Always `Ok` on a personal installation, where the
/// network is the person's. A name that merely *resolves* inward is not
/// caught: the connectors resolve it themselves.
pub fn refuse_private_host(host: &str) -> CommandResult<()> {
    if jatayu_core::host::is_multi_user() && names_private_host(host) {
        return Err(CommandError::new(
            codes::INVALID,
            "this server is shared, so it cannot connect to an address on its own network; \
             use a server on the internet",
        ));
    }
    Ok(())
}

/// The client for an RFC 8058 one-click unsubscribe: a POST to an address a
/// stranger's mail named, so [`public_client`]'s guards -- [`PublicOnly`],
/// no proxy -- and one more: no redirect is followed at all. RFC 8058 has
/// the sender answer the POST itself, and a redirect after a POST turns into
/// a GET of somewhere else, which is exactly the background fetch of an
/// unsubscribe page this must never make. https only, as a one-click link
/// always is, and no `Referer` (there is no page it came from); no cookie
/// store is built in, so none is kept or sent either. See
/// `jatayu_service::mail::unsubscribe`.
pub fn unsubscribe_client() -> CommandResult<&'static reqwest::Client> {
    static CLIENT: OnceLock<Result<reqwest::Client, String>> = OnceLock::new();
    CLIENT
        .get_or_init(|| {
            reqwest::Client::builder()
                .timeout(FETCH_TIMEOUT)
                .connect_timeout(CONNECT_TIMEOUT)
                .no_proxy()
                .dns_resolver(Arc::new(PublicOnly))
                .redirect(reqwest::redirect::Policy::none())
                .https_only(true)
                .referer(false)
                .build()
                .map_err(|e| e.to_string())
        })
        .as_ref()
        .map_err(|e| CommandError::new(codes::NETWORK, format!("could not start the fetcher: {e}")))
}

/// A client builder for a host this application names: no redirect is
/// followed, the shared timeouts and agent, and https only.
///
/// `https_only` false is for a test's server on this machine: plain http, and
/// no proxy from the environment, which would only stand between a test and
/// its own server.
pub fn pinned_builder(https_only: bool) -> reqwest::ClientBuilder {
    let builder = reqwest::Client::builder()
        .timeout(FETCH_TIMEOUT)
        .connect_timeout(CONNECT_TIMEOUT)
        .redirect(reqwest::redirect::Policy::none())
        .https_only(https_only)
        .user_agent(USER_AGENT);
    if https_only { builder } else { builder.no_proxy() }
}

/// Where a service this application names the host of is reached. A shipped
/// build has only [`Origin::Real`], so nothing in it can point a person's
/// credentials at another host.
#[derive(Debug, Clone)]
pub enum Origin {
    Real,
    /// A test's own server, by base address. Tests only.
    #[cfg(any(test, feature = "test-http"))]
    Fake(String),
}

impl Origin {
    /// The address to ask: `real`, the service's own, or the test's server.
    pub fn base<'a>(&'a self, real: &'a str) -> &'a str {
        match self {
            Origin::Real => real,
            #[cfg(any(test, feature = "test-http"))]
            Origin::Fake(base) => base,
        }
    }

    /// False only for a test's server, which speaks plain http.
    pub fn https_only(&self) -> bool {
        matches!(self, Origin::Real)
    }
}

/// For the tests of this crate and of those above it.
#[cfg(any(test, feature = "test-http"))]
pub mod testing {
    /// Serve `app` on a port of this machine the system picks, and answer the
    /// server's base address. It lasts as long as the test's runtime.
    pub async fn serve(app: axum::Router) -> String {
        let listener =
            tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("a port on this machine");
        let port = listener.local_addr().expect("the port it was given").port();
        tokio::spawn(async move {
            axum::serve(listener, app).await.ok();
        });
        format!("http://127.0.0.1:{port}")
    }
}

/// The client for an API this application names the host of and sends one of
/// the person's keys to, in a header of that API's own.
///
/// [`client`], but no redirect is followed: the fetcher takes an
/// `Authorization` header off before a hop to another host, and knows nothing
/// of an `X-Subscription-Token`, so one answer pointing elsewhere would carry
/// the key there. https only, for the same key's sake.
pub fn keyed_client() -> CommandResult<&'static reqwest::Client> {
    static CLIENT: OnceLock<Result<reqwest::Client, String>> = OnceLock::new();
    CLIENT
        .get_or_init(|| {
            // Only a test's own server, on this machine, speaks http. The
            // feature is for the tests of the crates above this one, which
            // see this crate built without `cfg(test)`.
            pinned_builder(!cfg!(any(test, feature = "test-http")))
                .build()
                .map_err(|e| e.to_string())
        })
        .as_ref()
        .map_err(|e| CommandError::new(codes::NETWORK, format!("could not start the fetcher: {e}")))
}

/// Which schemes a redirect hop may move to, for [`public_redirect_policy`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RedirectSchemes {
    /// `http` or `https` -- [`public_client`]'s rule.
    HttpOrHttps,
    /// `https` only -- an OAuth exchange with a server on the internet.
    HttpsOnly,
}

/// Follow at most `max` hops, only over the schemes `schemes` allows, and
/// never to a literal private address -- the hop a resolver never sees.
///
/// The one redirect rule for every client that must stay on the open
/// internet: [`public_client`]'s, and the MCP connections' OAuth client.
/// The refusals' wording is what `reqwest` reports as the error's source.
pub fn public_redirect_policy(max: usize, schemes: RedirectSchemes) -> reqwest::redirect::Policy {
    redirect_policy(max, schemes, false)
}

/// [`public_redirect_policy`] for what a person configured: a hop to a
/// literal address the administrator listed as the home network is let
/// through. Every other private literal is still refused.
pub fn home_redirect_policy(max: usize, schemes: RedirectSchemes) -> reqwest::redirect::Policy {
    redirect_policy(max, schemes, true)
}

fn redirect_policy(
    max: usize,
    schemes: RedirectSchemes,
    allow_home: bool,
) -> reqwest::redirect::Policy {
    reqwest::redirect::Policy::custom(move |attempt| {
        if attempt.previous().len() >= max {
            return attempt.error("too many redirects");
        }
        let url = attempt.url();
        match schemes {
            RedirectSchemes::HttpOrHttps if url.scheme() != "http" && url.scheme() != "https" => {
                return attempt.error("a redirect left http");
            }
            RedirectSchemes::HttpsOnly if url.scheme() != "https" => {
                return attempt.error("a redirect left https");
            }
            _ => {}
        }
        if names_forbidden_literal(url)
            && !(allow_home && url.host_str().is_some_and(jatayu_core::host::is_home_host))
        {
            return attempt.error("a redirect pointed at a private network");
        }
        attempt.follow()
    })
}

/// The address `host` names by itself, when it is a numeric one: `127.0.0.1`,
/// `::1` and `[::1]` (as `Url::host_str` spells an IPv6 host) parse; a name
/// does not, and is left to [`PublicOnly`] to resolve.
pub fn literal_ip(host: &str) -> Option<IpAddr> {
    host.trim_start_matches('[').trim_end_matches(']').parse().ok()
}

/// Whether `url`'s host is a numeric address on this computer or a private
/// network ([`is_forbidden_address`], loopback included) -- the one case a
/// resolver never sees, because nothing is resolved.
pub fn names_forbidden_literal(url: &reqwest::Url) -> bool {
    url.host_str().and_then(literal_ip).is_some_and(|ip| is_forbidden_address(ip, false))
}

/// A resolver that answers only with addresses on the open internet.
///
/// A name whose every answer is private resolves to an error; a name with a
/// mix has its private answers removed, so the connection cannot fall back
/// to one of them.
///
/// The one such resolver: every client that must stay on the open internet
/// installs this one, with no proxy (a proxy resolves names itself).
pub struct PublicOnly;

impl reqwest::dns::Resolve for PublicOnly {
    fn resolve(&self, name: reqwest::dns::Name) -> reqwest::dns::Resolving {
        Box::pin(async move {
            let found: Vec<SocketAddr> = tokio::net::lookup_host((name.as_str(), 0))
                .await?
                .filter(|addr| !is_forbidden_address(addr.ip(), false))
                .collect();
            if found.is_empty() {
                return Err("that address points at a private network, or at nothing".into());
            }
            let addrs: reqwest::dns::Addrs = Box::new(found.into_iter());
            Ok(addrs)
        })
    }
}

/// [`PublicOnly`], except that the administrator's home network may be
/// reached too: an answer in a listed range is kept, and every answer for a
/// listed *name* is kept, so a name on the home network resolves to its
/// private address. For what a person configured on a household server (see
/// [`client`]); never for an address a stranger chose.
pub struct PublicOrHome;

/// Whether a resolver answering `ip` for `name` may keep it.
pub fn public_or_home_keeps(name: &str, ip: IpAddr) -> bool {
    !is_forbidden_address(ip, false)
        || jatayu_core::host::is_home_address(ip)
        || jatayu_core::host::is_home_host(name)
}

impl reqwest::dns::Resolve for PublicOrHome {
    fn resolve(&self, name: reqwest::dns::Name) -> reqwest::dns::Resolving {
        Box::pin(async move {
            let found: Vec<SocketAddr> = tokio::net::lookup_host((name.as_str(), 0))
                .await?
                .filter(|addr| public_or_home_keeps(name.as_str(), addr.ip()))
                .collect();
            if found.is_empty() {
                return Err("that address points at a private network, or at nothing".into());
            }
            let addrs: reqwest::dns::Addrs = Box::new(found.into_iter());
            Ok(addrs)
        })
    }
}

/// Read a response body, refusing to grow past `max_bytes`.
///
/// Chunked rather than `.bytes()`, which would allocate whatever the server
/// decided to send. Both the advertised length and the actual arrival are
/// checked, because the first is a claim and the second is a fact.
///
/// `too_large` is called only when the cap is hit, so the caller's message
/// can name the thing that was too big.
pub async fn read_capped(
    mut response: reqwest::Response,
    max_bytes: usize,
    too_large: impl Fn() -> String,
) -> CommandResult<Vec<u8>> {
    if response.content_length().is_some_and(|n| n as usize > max_bytes) {
        return Err(CommandError::new(codes::TOO_LARGE, too_large()));
    }
    let mut body: Vec<u8> = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|e| transport(&e))? {
        if body.len() + chunk.len() > max_bytes {
            return Err(CommandError::new(codes::TOO_LARGE, too_large()));
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

/// A transport failure, with the URL taken out of it.
///
/// Callers with better words for their own situation should use those; this
/// is the floor, and its job is the redaction rather than the phrasing.
pub fn transport(e: &reqwest::Error) -> CommandError {
    CommandError::new(codes::NETWORK, format!("the request failed: {}", strip_url(&e.to_string())))
}

/// The host to name in an error about a request to `base_url` -- never the
/// whole address, which for a compatible server can carry a credential in
/// its path the way a calendar subscription link does. The address as given
/// when it does not parse, which is still more use to somebody checking their
/// own Settings entry than nothing.
pub fn host_of(base_url: &str) -> String {
    reqwest::Url::parse(base_url)
        .ok()
        .and_then(|u| u.host_str().map(str::to_string))
        .unwrap_or_else(|| base_url.to_string())
}

/// A request to a model's `host` that failed on the way, in words that name
/// it.
///
/// [`codes::NETWORK`] whatever went wrong, not [`transport_code`]'s split:
/// meeting notes retry a chunk on `NETWORK` (`meeting::pipeline::retry`), and
/// a transcriber that could not be reached is worth asking again.
pub fn transport_to(host: &str, e: &reqwest::Error) -> CommandError {
    let message = if e.is_timeout() {
        format!("{host} did not answer in time")
    } else if e.is_connect() {
        format!("could not reach {host}")
    } else {
        // Still stripped: a compatible server's base URL can carry a path the
        // person typed, and `reqwest` puts the request URL into most of its
        // own `Display` output.
        format!("the request to {host} failed: {}", strip_url(&e.to_string()))
    };
    CommandError::new(codes::NETWORK, message)
}

/// An answer outside 2xx from a model's `host`, for the statuses that mean
/// the same at every one: a refused key, a rate limit, trouble at their end.
/// `service` is what it does for this app -- "image", "voice",
/// "transcription". Each caller says first what a 404, a 400 or a 413 means
/// for its own request.
///
/// The body is not read: a compatible server is under no obligation to send
/// anything harmless, and what was sent has no business being echoed back.
pub fn status_error(host: &str, status: reqwest::StatusCode, service: &str) -> CommandError {
    match status.as_u16() {
        401 | 403 => CommandError::new(codes::FORBIDDEN, format!("the {service} key was refused")),
        // Out of credit, which only the person can fix, and only there.
        402 if vendor::host_on_domain(host, vendor::OPENROUTER_HOST) => {
            CommandError::new(codes::FORBIDDEN, OPENROUTER_OUT_OF_CREDIT)
        }
        429 => CommandError::new(
            codes::RATE_LIMITED,
            format!("the {service} service is rate limiting this key, or its quota is used up"),
        ),
        500..=599 => CommandError::new(
            codes::NETWORK,
            format!("{host} is having {service} trouble ({status})"),
        ),
        _ => CommandError::new(codes::NETWORK, format!("{host} answered {status}")),
    }
}

/// Remove anything that looks like a URL from an error message.
///
/// `reqwest` interpolates the request URL into most of its `Display` output,
/// and a calendar subscription URL is a bearer token — anyone holding one
/// can read that calendar until it is revoked. It must not end up in
/// `last_error`, which the interface shows and which is stored in the vault
/// beside (but separately from) the sealed copy of the URL itself.
///
/// It applies to search requests too, for a smaller reason that is still a
/// reason: a query is something the person typed, and their notes about what
/// they are reading do not belong in a log file.
pub fn strip_url(message: &str) -> String {
    message
        .split_whitespace()
        .map(|word| {
            let lower = word.to_ascii_lowercase();
            if lower.contains("http://") || lower.contains("https://") {
                "(the address)"
            } else {
                word
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Loopback, link-local, unspecified, broadcast, RFC 1918 private, and
/// carrier-grade NAT (RFC 6598) addresses -- everything a residential or
/// office network hands out to something that is not meant to be reached
/// from the open internet, plus the addresses that mean "this machine"
/// rather than any of those. Written against raw octets and segments rather
/// than the standard library's own `is_private`/`is_unique_local` family:
/// several of those stabilised well after this application's minimum
/// supported Rust version (`docs/`'s own note that local `rustc` lags CI),
/// and the ranges themselves are fixed by the RFCs regardless of which
/// release of the standard library happens to name them.
///
/// Also refuses the address ranges that exist specifically to disguise a
/// private or reserved address as something this filter would not
/// recognise on sight: `0.0.0.0/8` ("this network"), `192.0.0.0/24` and
/// `198.18.0.0/15` (both reserved by IANA for protocol testing and
/// benchmarking, never a real host), the `224.0.0.0/4` multicast range up
/// through `240.0.0.0/4` ("reserved for future use" -- neither is a unicast
/// address a single server could answer from, so nothing legitimate is ever
/// lost by refusing both), and three IPv6 shapes that carry an IPv4 address
/// inside an IPv6 one: the deprecated "IPv4-compatible" form (`::a.b.c.d`,
/// distinct from [`ipv4_mapped`]'s `::ffff:a.b.c.d` -- `::127.0.0.1` is
/// this, not that), NAT64's well-known prefix (`64:ff9b::/96`,
/// [RFC 6052](https://www.rfc-editor.org/rfc/rfc6052)), and 6to4
/// (`2002::/16`, [RFC 3056](https://www.rfc-editor.org/rfc/rfc3056)). Each of
/// the three is decoded to the `Ipv4Addr` it names and recursed into, the
/// same as `ipv4_mapped` already did, rather than blocked outright -- a
/// NAT64 gateway naming a public address must still be reachable, only the
/// address it actually names has to be checked, the same as any other one.
pub fn is_forbidden_address(ip: IpAddr, allow_loopback: bool) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            let o = v4.octets();
            let loopback = o[0] == 127;
            if allow_loopback && loopback {
                return false;
            }
            loopback
                || o[0] == 0
                || o == [255, 255, 255, 255]
                || o[0] == 10
                || (o[0] == 172 && (16..=31).contains(&o[1]))
                || (o[0] == 192 && o[1] == 168)
                || (o[0] == 192 && o[1] == 0 && o[2] == 0)
                || (o[0] == 169 && o[1] == 254)
                || (o[0] == 100 && (64..=127).contains(&o[1]))
                || (o[0] == 198 && (18..=19).contains(&o[1]))
                || o[0] >= 224
        }
        IpAddr::V6(v6) => {
            let segments = v6.segments();
            let loopback = segments == [0, 0, 0, 0, 0, 0, 0, 1];
            if allow_loopback && loopback {
                return false;
            }
            if loopback || segments == [0; 8] {
                return true;
            }
            if let Some(mapped) = ipv4_mapped(&segments) {
                return is_forbidden_address(IpAddr::V4(mapped), allow_loopback);
            }
            if let Some(embedded) = ipv4_compatible(&segments) {
                return is_forbidden_address(IpAddr::V4(embedded), allow_loopback);
            }
            if let Some(embedded) = nat64_embedded(&segments) {
                return is_forbidden_address(IpAddr::V4(embedded), allow_loopback);
            }
            if let Some(embedded) = six_to_four_embedded(&segments) {
                return is_forbidden_address(IpAddr::V4(embedded), allow_loopback);
            }
            // `fe80::/10`, link-local, and `fc00::/7`, unique local -- the
            // IPv6 counterparts of `169.254.0.0/16` and the RFC 1918 ranges
            // above -- and the three that are easy to forget because nothing
            // ordinary lives there: `fec0::/10`, the deprecated site-local
            // range some stacks still route inside a site; `ff00::/8`,
            // multicast, which is never one server's address (the IPv4
            // `224.0.0.0/4` refusal above, said again); and `64:ff9b:1::/48`,
            // NAT64's *local-use* prefix (RFC 8215), which unlike the
            // well-known `64:ff9b::/96` is a site's own and carries no
            // promise that the low 32 bits are a public address, so it is
            // refused whole rather than decoded.
            let seg0 = segments[0];
            (seg0 & 0xffc0 == 0xfe80)
                || (seg0 & 0xfe00 == 0xfc00)
                || (seg0 & 0xffc0 == 0xfec0)
                || (seg0 & 0xff00 == 0xff00)
                || (seg0 == 0x0064 && segments[1] == 0xff9b && segments[2] == 0x0001)
        }
    }
}

/// `::ffff:a.b.c.d` unpacked to the `Ipv4Addr` it maps, without
/// `Ipv6Addr::to_ipv4_mapped` -- see [`is_forbidden_address`]'s docs on
/// avoiding methods this crate's minimum Rust version might not have yet.
fn ipv4_mapped(segments: &[u16; 8]) -> Option<std::net::Ipv4Addr> {
    if segments[0..5] == [0, 0, 0, 0, 0] && segments[5] == 0xffff {
        let a = (segments[6] >> 8) as u8;
        let b = (segments[6] & 0xff) as u8;
        let c = (segments[7] >> 8) as u8;
        let d = (segments[7] & 0xff) as u8;
        Some(std::net::Ipv4Addr::new(a, b, c, d))
    } else {
        None
    }
}

/// `::a.b.c.d`, the deprecated "IPv4-compatible IPv6 address": the top 96
/// bits are zero and the low 32 carry the address outright, with no `0xffff`
/// marker segment the way [`ipv4_mapped`]'s shape has one. `::1` (IPv6's own
/// loopback) and `::` (unspecified) both also have a zero top, but
/// [`is_forbidden_address`] checks and returns for both before this ever
/// runs, so this needs no special case for either.
fn ipv4_compatible(segments: &[u16; 8]) -> Option<std::net::Ipv4Addr> {
    if segments[0..6] == [0, 0, 0, 0, 0, 0] {
        let a = (segments[6] >> 8) as u8;
        let b = (segments[6] & 0xff) as u8;
        let c = (segments[7] >> 8) as u8;
        let d = (segments[7] & 0xff) as u8;
        Some(std::net::Ipv4Addr::new(a, b, c, d))
    } else {
        None
    }
}

/// `64:ff9b::/96`, NAT64's well-known prefix: the last 32 bits are the IPv4
/// address a translating gateway is standing in for. See
/// [`is_forbidden_address`]'s docs on why this is decoded and recursed into
/// rather than the whole prefix simply being refused.
fn nat64_embedded(segments: &[u16; 8]) -> Option<std::net::Ipv4Addr> {
    if segments[0] == 0x0064 && segments[1] == 0xff9b && segments[2..6] == [0, 0, 0, 0] {
        let a = (segments[6] >> 8) as u8;
        let b = (segments[6] & 0xff) as u8;
        let c = (segments[7] >> 8) as u8;
        let d = (segments[7] & 0xff) as u8;
        Some(std::net::Ipv4Addr::new(a, b, c, d))
    } else {
        None
    }
}

/// `2002::/16`, 6to4: the 32 bits right after the `2002` prefix are the IPv4
/// address being tunnelled. See [`is_forbidden_address`]'s docs on why this
/// is decoded and recursed into rather than the whole prefix simply being
/// refused.
fn six_to_four_embedded(segments: &[u16; 8]) -> Option<std::net::Ipv4Addr> {
    if segments[0] == 0x2002 {
        let a = (segments[1] >> 8) as u8;
        let b = (segments[1] & 0xff) as u8;
        let c = (segments[2] >> 8) as u8;
        let d = (segments[2] & 0xff) as u8;
        Some(std::net::Ipv4Addr::new(a, b, c, d))
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A server on this machine, answering anything with a redirect to
    /// `location`, or with a one-byte body when `location` is empty.
    async fn local_server(location: &'static str) -> u16 {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            while let Ok((mut socket, _)) = listener.accept().await {
                let mut buf = [0u8; 1024];
                let _ = socket.read(&mut buf).await;
                let reply = if location.is_empty() {
                    "HTTP/1.1 200 OK\r\ncontent-length: 1\r\n\r\nx".to_string()
                } else {
                    format!(
                        "HTTP/1.1 302 Found\r\nlocation: {location}\r\ncontent-length: 0\r\n\r\n"
                    )
                };
                let _ = socket.write_all(reply.as_bytes()).await;
            }
        });
        port
    }

    /// What every site and service we ask sees us as, read off the wire and
    /// built from the workspace manifest, so a release does not edit this.
    /// `env!` answers an empty repository for a crate that does not inherit
    /// it, and that would be sent without anything else noticing.
    #[tokio::test]
    async fn the_client_names_the_app_its_version_and_its_home() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let manifest = include_str!("../../../Cargo.toml");
        let written = |key: &str| {
            let line = manifest.lines().find(|l| l.starts_with(&format!("{key} = ")));
            line.and_then(|l| l.split('"').nth(1)).unwrap()
        };
        let (version, repository) = (written("version"), written("repository"));
        assert!(repository.starts_with("https://"), "no home: {repository:?}");

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let asked = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut request = Vec::new();
            let mut buf = [0u8; 1024];
            while !request.windows(4).any(|w| w == b"\r\n\r\n") {
                let n = socket.read(&mut buf).await.unwrap();
                assert!(n > 0, "the request ended early");
                request.extend_from_slice(&buf[..n]);
            }
            let reply = b"HTTP/1.1 200 OK\r\ncontent-length: 0\r\n\r\n";
            socket.write_all(reply).await.unwrap();
            String::from_utf8(request).unwrap()
        });
        client().unwrap().get(format!("http://127.0.0.1:{port}/")).send().await.unwrap();
        let request = asked.await.unwrap();
        let sent = request.lines().find_map(|l| l.strip_prefix("user-agent: "));
        assert_eq!(sent, Some(format!("Jatayu/{version} (+{repository})").as_str()));
        assert_eq!(
            BROWSER_USER_AGENT,
            format!("Mozilla/5.0 (compatible; Jatayu/{version}; +{repository})")
        );
    }

    #[tokio::test]
    async fn a_name_that_resolves_to_this_machine_is_never_connected_to() {
        let port = local_server("").await;
        let client = public_client().unwrap();
        let err = client.get(format!("http://localhost:{port}/")).send().await;
        assert!(err.is_err(), "localhost must not resolve through the public client");
    }

    #[tokio::test]
    async fn the_unsubscribe_client_never_posts_over_plain_http() {
        // Answers 200 to anything, so only the client itself can refuse.
        let port = local_server("").await;
        let client = unsubscribe_client().unwrap();
        let sent = client.post(format!("http://127.0.0.1:{port}/")).body("x").send().await;
        assert!(sent.is_err(), "a one-click POST is https only");
    }

    #[tokio::test]
    async fn a_redirect_to_a_private_address_is_not_followed() {
        // The first hop is a literal loopback address the caller's own check
        // would have refused; here the point is the second hop, which only
        // the redirect policy sees.
        let port = local_server("http://10.0.0.1/secret").await;
        let client = reqwest::Client::builder()
            .no_proxy()
            .redirect(public_redirect_policy(MAX_REDIRECTS, RedirectSchemes::HttpOrHttps))
            .build()
            .unwrap();
        let err = client.get(format!("http://127.0.0.1:{port}/")).send().await.unwrap_err();
        assert!(err.is_redirect(), "expected the redirect to be refused, got {err}");
    }

    #[test]
    fn an_error_message_never_carries_the_address() {
        // The bug this exists to prevent: a subscription token, which is a
        // bearer credential, ending up in `last_error` -- a field the
        // interface displays and the logs record.
        let leaky = "error sending request for url \
             (https://calendar.example.com/private/secrettoken/basic.ics): timed out";
        let cleaned = strip_url(leaky);
        assert!(!cleaned.contains("secrettoken"), "got {cleaned:?}");
        assert!(!cleaned.contains("calendar.example.com"), "got {cleaned:?}");
        assert!(cleaned.contains("timed out"), "the useful half must survive: {cleaned:?}");
    }

    #[test]
    fn a_search_query_is_redacted_the_same_way() {
        let leaky = "error sending request for url \
             (https://html.duckduckgo.com/html/?q=my%20divorce%20lawyer): timed out";
        assert!(!strip_url(leaky).contains("divorce"));
    }

    // ---- finding 9: SSRF filter gaps ---------------------------------------

    #[test]
    fn the_newly_added_ipv4_ranges_are_forbidden() {
        let forbidden = [
            "0.0.0.0",
            "0.1.2.3",
            "192.0.0.1",
            "198.18.0.1",
            "198.19.255.255",
            "224.0.0.1", // multicast
            "240.0.0.1", // reserved
            "255.255.255.255",
        ];
        for addr in forbidden {
            let ip: IpAddr = addr.parse().unwrap();
            assert!(is_forbidden_address(ip, false), "{addr} should be forbidden");
        }
        // 198.18.0.0/15's neighbours must not be caught by an off-by-one.
        assert!(!is_forbidden_address("198.17.255.255".parse().unwrap(), false));
        assert!(!is_forbidden_address("198.20.0.0".parse().unwrap(), false));
    }

    #[test]
    fn an_ipv4_compatible_ipv6_loopback_is_forbidden() {
        // `::127.0.0.1` -- distinct from `::ffff:127.0.0.1` (`ipv4_mapped`'s
        // own shape) in that it carries no `0xffff` marker segment at all.
        let ip: IpAddr = "::127.0.0.1".parse().unwrap();
        assert!(is_forbidden_address(ip, false));
    }

    #[test]
    fn an_ipv4_compatible_ipv6_public_address_is_not_forbidden() {
        // The embedded address is decoded and checked on its own merits,
        // not blocked just for being an IPv4-compatible IPv6 address.
        let ip: IpAddr = "::93.184.216.34".parse().unwrap();
        assert!(!is_forbidden_address(ip, false));
    }

    #[test]
    fn a_nat64_embedded_private_address_is_forbidden() {
        // `64:ff9b::7f00:1` -- NAT64's well-known prefix wrapping
        // `127.0.0.1`.
        let ip: IpAddr = "64:ff9b::7f00:1".parse().unwrap();
        assert!(is_forbidden_address(ip, false));
    }

    #[test]
    fn a_nat64_embedded_public_address_is_not_forbidden() {
        // `93.184.216.34` == `5db8:d822`.
        let ip: IpAddr = "64:ff9b::5db8:d822".parse().unwrap();
        assert!(!is_forbidden_address(ip, false));
    }

    #[test]
    fn a_6to4_embedded_private_address_is_forbidden() {
        // `2002:0a00:0001::` embeds `10.0.0.1`.
        let ip: IpAddr = "2002:a00:1::".parse().unwrap();
        assert!(is_forbidden_address(ip, false));
    }

    #[test]
    fn ipv6_multicast_site_local_and_local_use_nat64_are_forbidden() {
        for addr in [
            "ff02::1",
            "ff00::",
            "ffff::1",
            "fec0::1",
            "feff::1",
            "64:ff9b:1::1",
            "64:ff9b:1:ffff::5db8:d822",
        ] {
            let ip: IpAddr = addr.parse().unwrap();
            assert!(is_forbidden_address(ip, false), "{addr} should be forbidden");
            assert!(is_forbidden_address(ip, true), "{addr} stays forbidden with loopback allowed");
        }
        // Neighbours of each range stay reachable: global unicast just below
        // multicast, and the well-known NAT64 prefix, which is decoded.
        for addr in ["fbff::1", "64:ff9b:2::1", "64:ff9a:1::1", "2606:4700::1111"] {
            let ip: IpAddr = addr.parse().unwrap();
            assert!(!is_forbidden_address(ip, false), "{addr} should be allowed");
        }
    }

    #[test]
    fn a_6to4_embedded_public_address_is_not_forbidden() {
        // `2002:5db8:d822::` embeds `93.184.216.34`.
        let ip: IpAddr = "2002:5db8:d822::".parse().unwrap();
        assert!(!is_forbidden_address(ip, false));
    }

    #[test]
    fn a_typed_mail_host_on_a_private_network_is_named_as_one() {
        for inward in [
            "127.0.0.1",
            "localhost",
            "10.1.2.3",
            "100.100.1.1",
            "fd7a:115c:a1e0::1",
            "nas",
            "box.local",
        ] {
            assert!(names_private_host(inward), "{inward}");
        }
        for outward in ["imap.gmail.com", "93.184.216.34", "mail.example.org"] {
            assert!(!names_private_host(outward), "{outward}");
        }
    }

    #[test]
    fn a_personal_install_may_name_its_own_network() {
        assert!(!jatayu_core::host::is_multi_user());
        assert!(refuse_private_host("192.168.1.5").is_ok());
        // Spellings a resolver reads as an address though no parser of the
        // canonical form does.
        for inward in ["127.1", "0177.0.0.1", "0x7f.1", "2130706433", "10.1", "0xc0a80001", "08.1"]
        {
            assert!(names_private_host(inward), "{inward}");
        }
        for outward in ["8.8.8.8", "134744072", "example.com", "1.example.com"] {
            assert!(!names_private_host(outward), "{outward}");
        }
    }
    /// The home network is the one process-wide list, so this is the only test
    /// that sets it, with addresses no other test uses.
    #[test]
    fn a_listed_home_address_passes_the_checks_a_stranger_still_fails() {
        jatayu_core::host::set_home_network(&["10.77.88.0/24".into(), "ollama.lan".into()])
            .unwrap();
        assert!(!names_private_host("10.77.88.5"));
        assert!(!names_private_host("ollama.lan"));
        assert!(names_private_host("10.77.89.5"));
        assert!(names_private_host("other.lan"));

        let listed: IpAddr = "10.77.88.5".parse().unwrap();
        let unlisted: IpAddr = "10.77.89.5".parse().unwrap();
        assert!(public_or_home_keeps("anything.example", listed));
        assert!(!public_or_home_keeps("anything.example", unlisted));
        // A listed name keeps every answer it resolves to.
        assert!(public_or_home_keeps("ollama.lan", unlisted));
        assert!(public_or_home_keeps("anything.example", "93.184.216.34".parse().unwrap()));
        // A stranger-facing client has no such allowance: `PublicOnly` and the
        // plain redirect rule judge the address alone.
        assert!(is_forbidden_address(listed, false));
        assert!(names_forbidden_literal(&reqwest::Url::parse("http://10.77.88.5/").unwrap()));

        jatayu_core::host::set_home_network(&[]).unwrap();
        assert!(names_private_host("10.77.88.5"));
    }
}
