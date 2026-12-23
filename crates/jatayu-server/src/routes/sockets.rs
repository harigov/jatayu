//! What outlives its request: the sockets for voice, dictation, listening and
//! a lent desk, listening in a browser, and what ends them.

use super::*;

/// A voice session for a paired device: its microphone in, this computer's
/// models and assistant, its speaker out, over one WebSocket. See
/// `crate::voice`.
///
/// The token and the agent scope are checked before the upgrade, so a device
/// that may not talk to the assistant is refused with the same `{ code,
/// message }` as any command, not a socket that opens and then closes.
pub(super) async fn voice(
    State((server, transport)): Ctxt,
    headers: HeaderMap,
    upgrade: axum::extract::ws::WebSocketUpgrade,
) -> Answer<Response> {
    check_protocol(&headers)?;
    let Authed { ctx, rt, .. } = authenticate(&server, transport, &headers).await?;
    ctx.require(Scope::Agent)?;
    let service = rt.service.clone();
    // A paired desktop is as much a device as a phone is: revoking either
    // ends its session.
    let holder = Holder::of(transport, &ctx, &headers);
    Ok(upgrade.on_upgrade(move |socket| async move {
        let (frames, out) = crate::voice::axum_socket(socket);
        let frames = crate::voice::until(frames, disallowed(server, holder, rt));
        crate::voice::serve(service, ctx, frames, out).await;
    }))
}

/// `GET /v1/dictation`: dictate from another computer. Its microphone is
/// the audio up; the words come back down. Authenticated exactly as
/// [`voice`] is, and ended the same way when the device is revoked.
pub(super) async fn dictation(
    State((server, transport)): Ctxt,
    headers: HeaderMap,
    upgrade: axum::extract::ws::WebSocketUpgrade,
) -> Answer<Response> {
    check_protocol(&headers)?;
    let Authed { ctx, rt, .. } = authenticate(&server, transport, &headers).await?;
    if !ctx.holds(Scope::Agent) {
        ctx.require(Scope::Keyboard)?;
    }
    let service = rt.service.clone();
    let holder = Holder::of(transport, &ctx, &headers);
    Ok(upgrade.on_upgrade(move |socket| async move {
        let (frames, out) = crate::voice::axum_socket(socket);
        let frames = crate::voice::until(frames, disallowed(server, holder, rt));
        crate::dictation::serve(service, ctx, frames, out).await;
    }))
}

/// `GET /v1/listen`: have this computer read something aloud, played on the
/// caller's speakers. What may be read is checked per source inside, against
/// the caller's scopes, so no scope is asked for here.
pub(super) async fn listen(
    State((server, transport)): Ctxt,
    headers: HeaderMap,
    upgrade: axum::extract::ws::WebSocketUpgrade,
) -> Answer<Response> {
    check_protocol(&headers)?;
    let Authed { ctx, rt, .. } = authenticate(&server, transport, &headers).await?;
    let service = rt.service.clone();
    let holder = Holder::of(transport, &ctx, &headers);
    Ok(upgrade.on_upgrade(move |socket| async move {
        let (frames, out) = crate::voice::axum_socket(socket);
        let frames = crate::voice::until(frames, disallowed(server, holder, rt));
        crate::listen::serve(service, ctx, frames, out).await;
    }))
}

/// `GET /v1/listen/audio`: something read aloud, as an Ogg Opus file sent a
/// sentence at a time as the voice says it, for a browser's media element --
/// which, unlike the page's own audio, a phone goes on playing with its
/// screen locked. A media route: a page's `<audio>` reaches it with the
/// media token. See `crate::listen_stream`.
pub(super) async fn listen_audio(
    State((server, transport)): Ctxt,
    headers: HeaderMap,
    Query(q): Query<crate::listen_stream::AudioQuery>,
) -> Answer<Response> {
    use crate::listen_stream as stream;
    let Authed { ctx, rt, .. } = authenticate_media(&server, transport, &headers).await?;
    let source = stream::source_of(&q)?;
    ctx.require(stream::scope_of(&source))?;
    let name = stream::stream_name(q.stream.as_deref()).unwrap_or_else(|| "unnamed".to_string());
    let timeline = stream::timeline_for(&rt.id.to_string(), &name);
    let holder = Holder::of(transport, &ctx, &headers);
    let stop = disallowed(server.clone(), holder, rt.clone());
    let body =
        stream::start(rt.service.clone(), source, q.from.unwrap_or(0), timeline, stop).await?;
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, jatayu_service::speech::render::Recorder::MIME)
        // Not a file with a length: nothing to ask for a range of, and
        // nothing to keep.
        .header(header::ACCEPT_RANGES, "none")
        .header(header::CACHE_CONTROL, "no-store")
        .header("x-content-type-options", "nosniff")
        .body(axum::body::Body::from_stream(body))
        .map_err(|e| CommandError::new("internal", e.to_string()).into())
}

/// `GET /v1/listen/timeline?stream=…`: where each sentence of a stream begins,
/// its title, and how it is going; told, with `at` and `playing`, where the
/// listener is, which paces the stream. A media route, as the audio is: the
/// report is kept in memory with the stream and writes nothing.
pub(super) async fn listen_timeline(
    State((server, transport)): Ctxt,
    headers: HeaderMap,
    Query(q): Query<crate::listen_stream::TimelineQuery>,
) -> Answer<Response> {
    use crate::listen_stream as stream;
    let Authed { rt, .. } = authenticate_media(&server, transport, &headers).await?;
    let name = stream::stream_name(Some(&q.stream))
        .ok_or_else(|| CommandError::new("invalid", "not a stream's name"))?;
    let line = stream::timeline(&rt.id.to_string(), &name, q.at, q.playing.unwrap_or(0) == 1)
        .ok_or_else(|| CommandError::new("not_found", "no such stream"))?;
    let json =
        serde_json::to_vec(&line).map_err(|e| CommandError::new("internal", e.to_string()))?;
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "application/json")
        .header(header::CACHE_CONTROL, "no-store")
        .body(axum::body::Body::from(json))
        .map_err(|e| CommandError::new("internal", e.to_string()).into())
}

/// `GET /v1/desk`: a desktop paired as a desk lends it to this computer's
/// assistant for as long as the socket is open (see `crate::desk`).
///
/// Refused with a 403 for anything else -- a phone, a browser, the socket --
/// because answering "open this page" or "type this" is what it is to be at
/// a desk, and a paired device only is when the owner said so at pairing.
pub(super) async fn desk_socket(
    State((server, transport)): Ctxt,
    headers: HeaderMap,
    upgrade: axum::extract::ws::WebSocketUpgrade,
) -> Answer<Response> {
    check_protocol(&headers)?;
    let Authed { ctx, rt, .. } = authenticate(&server, transport, &headers).await?;
    let Caller::Desktop(id) = ctx.caller.clone() else {
        return Err(CommandError::new(
            jatayu_service::error::codes::FORBIDDEN,
            "this device is not paired as a desktop",
        )
        .into());
    };
    let service = rt.service.clone();
    Ok(upgrade.on_upgrade(move |socket| async move {
        let (frames, out) = crate::voice::axum_socket(socket);
        let frames =
            crate::voice::until(frames, disallowed(server, Holder::Device(id.clone()), rt));
        crate::desk::serve(service, id, frames, out).await;
    }))
}

/// Who a long-lived socket belongs to, for [`disallowed`] to keep checking.
enum Holder {
    /// A paired device, by its id: it holds the socket while it is paired.
    Device(String),
    /// A browser on web access, by its session's id: while it is signed in.
    Browser(String),
    /// This computer's own socket: nothing to revoke.
    Local,
}

impl Holder {
    fn of(transport: Transport, ctx: &Ctx, headers: &HeaderMap) -> Self {
        if transport == Transport::Web
            && let Some(id) = header_str(headers, crate::web::routes::SESSION_HEADER)
        {
            return Holder::Browser(id);
        }
        match ctx.caller.device_id() {
            Some(id) => Holder::Device(id.to_string()),
            None => Holder::Local,
        }
    }
}

/// Finishes when a voice session stops being allowed: its device revoked, its
/// browser signed out (or its sign-in run out), sharing switched off, or --
/// on a shared server -- its person switched off or removed (`rt.stop`). The
/// token was looked at once, before the upgrade, and a session lasts as long
/// as somebody keeps talking -- so the device is looked for again every few
/// seconds. A browser's sign-in ends after an hour unused; talking is use,
/// so a session keeps it alive while it runs.
async fn disallowed(server: Arc<Server>, holder: Holder, rt: Arc<UserRuntime>) {
    let mut closing = server.closing.subscribe();
    // Subscribed to while `rt` is held, so the sender outlives the wait: a
    // sender that went away would end the session as if it had been stopped.
    let mut stopped = rt.stop.subscribe();
    let mut signed_out = match (&holder, server.sessions.as_ref()) {
        (Holder::Browser(id), Some(sessions)) => Some(sessions.ended(id)),
        // A browser's socket on a server with no sessions is no session.
        (Holder::Browser(_), None) => return,
        _ => None,
    };
    let mut every = tokio::time::interval(std::time::Duration::from_secs(5));
    loop {
        tokio::select! {
            _ = closing.wait_for(|closing| *closing) => return,
            _ = stopped.wait_for(|stopped| *stopped) => return,
            _ = async {
                match signed_out.as_mut() {
                    Some(ended) => { let _ = ended.wait_for(|ended| *ended).await; }
                    None => std::future::pending::<()>().await,
                }
            } => return,
            _ = every.tick() => match &holder {
                Holder::Device(id) => {
                    if !server.registry.holds(id) {
                        return;
                    }
                }
                Holder::Browser(id) => {
                    if !server.sessions.as_ref().is_some_and(|s| s.keep_alive(id)) {
                        return;
                    }
                }
                Holder::Local => {}
            },
        }
    }
}
