//! Who is calling: the protocol header, the token or the browser's session, and
//! what a narrow token is turned away from.

use super::*;

/// Where a request came from, when the listener knows: the address of the
/// peer of a TLS connection, which is what throttles are keyed by. `None`
/// over the socket, in a test that calls the router directly, and for
/// anything else that never had one.
pub(super) struct Source(pub(super) Option<std::net::IpAddr>);

impl<S: Send + Sync> FromRequestParts<S> for Source {
    type Rejection = std::convert::Infallible;

    async fn from_request_parts(
        parts: &mut axum::http::request::Parts,
        _: &S,
    ) -> Result<Self, Self::Rejection> {
        Ok(Source(parts.extensions.get::<ConnectInfo<std::net::SocketAddr>>().map(|c| c.0.ip())))
    }
}

/// Refuse a client built against a different command table.
///
/// The message is read on the other device, so it is worded from there and
/// says which side is behind. This version's own client says it itself
/// (`client::check_protocol`); these words are for one from another version.
pub(super) fn check_protocol(headers: &HeaderMap) -> Result<(), Failure> {
    let Some(raw) = header_str(headers, wire_headers::PROTOCOL) else {
        return Err(CommandError::new(
            "protocol",
            format!(
                "this request did not say which protocol it speaks; this server speaks {PROTOCOL}"
            ),
        )
        .into());
    };
    match raw.parse::<u32>() {
        Ok(n) if n == PROTOCOL => Ok(()),
        Ok(theirs) => {
            tracing::info!(theirs, ours = PROTOCOL, "refused a client of another protocol");
            Err(CommandError::new(
                "protocol",
                if theirs < PROTOCOL {
                    "this copy of Jatayu is older than the one on the computer holding your \
                     vault. Update Jatayu on this device, then try again."
                } else {
                    "the computer holding your vault has an older version of Jatayu than this \
                     one. Update Jatayu there, then try again."
                },
            )
            .into())
        }
        Err(_) => Err(CommandError::new("protocol", "the protocol header was not a number").into()),
    }
}

/// The caller of an app route: the protocol header first, then the token.
///
/// In a handler's signature it comes after `Path`, `Query` and a socket's
/// upgrade, and before a raw body: those are read in the order they are
/// written, and an address that cannot be read is answered before anybody is
/// asked who they are (`what_is_refused_first_does_not_change`). A route with
/// a body read into a type cannot use it, because that body is read after
/// every extractor here; it calls the two checks itself.
///
/// Scopes are not checked here: each handler says which it asks for.
pub(super) struct Api(pub(super) Authed);

impl FromRequestParts<(Arc<Server>, Transport)> for Api {
    type Rejection = Failure;

    async fn from_request_parts(
        parts: &mut axum::http::request::Parts,
        (server, transport): &(Arc<Server>, Transport),
    ) -> Result<Self, Self::Rejection> {
        check_protocol(&parts.headers)?;
        authenticate(server, *transport, &parts.headers).await.map(Api)
    }
}

/// The caller of a route that answers media, as [`authenticate_media`] finds
/// them. Placed in a signature as [`Api`] is.
pub(super) struct Media(pub(super) Authed);

impl FromRequestParts<(Arc<Server>, Transport)> for Media {
    type Rejection = Failure;

    async fn from_request_parts(
        parts: &mut axum::http::request::Parts,
        (server, transport): &(Arc<Server>, Transport),
    ) -> Result<Self, Self::Rejection> {
        authenticate_media(server, *transport, &parts.headers).await.map(Media)
    }
}

/// What a call over the local socket runs as: the person themselves, holding
/// everything, since the operating system already said who is on the other end.
pub(crate) fn socket_ctx() -> Ctx {
    Ctx {
        caller: Caller::Socket,
        scopes: vec![Scope::All],
        proved_at: None,
        request_id: None,
        window: None,
        user: None,
    }
}

/// Who is calling.
///
/// Over the socket, nobody had to prove anything: the peer is a process
/// belonging to this user, which is a stronger statement than any token. Over
/// the network, a bearer token is required and is what carries the scopes.
///
/// # Not an MCP token
///
/// An MCP client's token is a row in the same device list a paired phone's
/// is -- one list, so revoking either is the same act -- but it is a key to
/// the MCP endpoint and nothing else. That endpoint is where its limits live:
/// the switch for destructive tools, each account's own MCP access, a tool
/// catalogue filtered to match. Accepted here, the same token reached the
/// whole command table with none of them. So it is refused by kind, from the
/// identity [`Registry::authenticate`] stamped on it, not from anything the
/// request says about itself. A device paired before rows were marked counts
/// as MCP too -- see `auth::Device::mcp` -- and pairs again, hence the message.
pub(super) async fn authenticate(
    server: &Arc<Server>,
    transport: Transport,
    headers: &HeaderMap,
) -> Result<Authed, Failure> {
    match transport {
        Transport::Socket => {
            // On a shared server the socket is the administrator's, with a
            // router of its own that never reaches a person's service (see
            // `crate::serve_admin_socket`): nothing here may be answered
            // from it, whatever the peer's credentials.
            if server.host.is_multi() {
                return Err(CommandError::new(
                    "forbidden",
                    "the local socket is not a way into anybody's vault on a shared server",
                )
                .into());
            }
            let rt = server
                .host
                .sole()
                .ok_or_else(|| CommandError::new("internal", "this server has nobody's vault"))?;
            Ok(Authed { user: None, ctx: socket_ctx(), rt })
        }
        Transport::Network => {
            let token = bearer(headers, Leniency::Exact).ok_or_else(|| {
                CommandError::new("unauthorized", "this request carried no device token")
            })?;
            let mut authed = server.host.authenticate(token).await?;
            if let Caller::Device(id) = &authed.ctx.caller
                && jatayu_core::agent::tools::is_mcp_device_id(id)
            {
                return Err(CommandError::new(
                    "forbidden",
                    "this token was issued for an MCP client, and those only work on the MCP \
                     endpoint. If this is a device you paired, pair it again.",
                )
                .into());
            }
            // Which window of the device this is, for the origin its changes
            // are stamped with -- never an identity. Only a paired device
            // gets one (the MCP tokens were refused above, the socket and a
            // browser are not read here), and a value a window could not
            // have sent is ignored.
            authed.ctx.window = headers
                .get(wire_headers::WINDOW)
                .and_then(|v| v.to_str().ok())
                .and_then(wire_headers::window_value)
                .map(str::to_string);
            // Not counted as the owner being here: a window left open on a
            // phone refetches on its own, overnight included. The assistant
            // counts the `touch` a real keystroke or tap sends instead.
            Ok(authed)
        }
        Transport::Web => web_session(server, headers, false),
    }
}

/// [`authenticate`], for the routes that answer media -- an attachment, a
/// message body, a picture inside one, a story.
///
/// The same for a paired device or the socket. A browser may reach these
/// with the media token instead of the cookie (see `crate::web::session`
/// for why the token exists), and without the protocol header, which an
/// `<img>` cannot send. These routes only read.
pub(super) async fn authenticate_media(
    server: &Arc<Server>,
    transport: Transport,
    headers: &HeaderMap,
) -> Result<Authed, Failure> {
    if transport == Transport::Web {
        return web_session(server, headers, true);
    }
    check_protocol(headers)?;
    authenticate(server, transport, headers).await
}

/// The session web access's gatekeeper found for this request.
///
/// Only ever from the two headers the gatekeeper sets -- it removes any copy
/// a client sent before it looks. `media` says whether the media token is
/// enough, or the cookie is needed.
///
/// A vault that is no longer unlocked ends every session here too, not only
/// through `crate::web::WebSink`: a lock that some path forgot to announce
/// must not leave a browser holding a session into the next unlock.
///
/// On a shared server the session says whose it is, and that person's
/// runtime answers; the lock that ends sessions ends only theirs. On a
/// personal one the runtime is the only one there is, and every session is
/// its.
fn web_session(server: &Arc<Server>, headers: &HeaderMap, media: bool) -> Result<Authed, Failure> {
    use crate::web::routes::{ACCESS_HEADER, SESSION_HEADER};
    let sessions = server
        .sessions
        .as_ref()
        .ok_or_else(|| CommandError::new("internal", "this server has no browser sessions"))?;
    let signed_out = || CommandError::new("unauthorized", "this browser is not signed in");
    let id = header_str(headers, SESSION_HEADER).ok_or_else(signed_out)?;
    let access = header_str(headers, ACCESS_HEADER).unwrap_or_default();
    if access != "full" && !(media && access == "media") {
        return Err(signed_out().into());
    }
    let (rt, session) = if server.host.is_multi() {
        let session = sessions.by_id(&id).ok_or_else(signed_out)?;
        let rt = server.host.resolve(&session.user).ok_or_else(signed_out)?;
        let Some(vault) = rt.service.get().filter(|v| v.is_unlocked()) else {
            sessions.close_user(&session.user);
            return Err(signed_out().into());
        };
        if !sessions.belongs_to(&rt.id, vault.path()) {
            return Err(signed_out().into());
        }
        (rt, session)
    } else {
        let rt = server
            .host
            .sole()
            .ok_or_else(|| CommandError::new("internal", "this server has nobody's vault"))?;
        let Some(vault) = rt.service.get().filter(|v| v.is_unlocked()) else {
            sessions.close_all();
            return Err(signed_out().into());
        };
        // A session opened on the vault that was open before this one -- the
        // desktop opening or creating another underneath a running server --
        // is no key to this one. `belongs_to` ends every such session.
        if !sessions.belongs_to(&rt.id, vault.path()) {
            return Err(signed_out().into());
        }
        let session = sessions.by_id(&id).ok_or_else(signed_out)?;
        (rt, session)
    };
    let user = server.host.is_multi().then_some(rt.id);
    Ok(Authed {
        user,
        ctx: Ctx {
            caller: Caller::Device(crate::web::routes::origin_of(&session.id, headers)),
            scopes: vec![Scope::All],
            proved_at: Some(session.proved_at),
            request_id: None,
            window: None,
            user,
        },
        rt,
    })
}

/// Does this caller hold only scopes that never read a record directly --
/// the collectors' and the browser extension's? `Ask` is among them: it
/// reaches the vault only through a read-only assistant turn, never through
/// a route that hands records back.
fn write_only(ctx: &Ctx) -> bool {
    !ctx.scopes.is_empty()
        && ctx.scopes.iter().all(|s| {
            matches!(
                s,
                Scope::Heartbeats
                    | Scope::HealthIngest
                    | Scope::Clip
                    | Scope::Ask
                    | Scope::Keyboard
            )
        })
}

/// Turn a write-only caller away from a route that only reads.
pub(super) fn refuse_write_only(ctx: &Ctx) -> Result<(), Failure> {
    if write_only(ctx) {
        return Err(CommandError::new(
            jatayu_service::error::codes::FORBIDDEN,
            "this token cannot read",
        )
        .into());
    }
    Ok(())
}
