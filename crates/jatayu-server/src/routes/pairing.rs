//! The handshake, the ways in (pairing, a keyboard's token, signing in,
//! joining, the recovery code) and the mail providers' callback.

use super::*;

// ---- the handshake -------------------------------------------------------

/// What a client asks before it trusts anything.
///
/// Unauthenticated on purpose: it is the call that finds out whether the two
/// builds can talk at all, and refusing it without a token would mean a version
/// mismatch presenting as an authentication failure.
///
/// A server holding several people says nothing about anybody's vault here --
/// nobody has proved who they are -- so it is always `locked`, never open to
/// pairing, and says it is `multi_user`: a client signs in by name instead.
pub(super) async fn hello(State((server, _)): Ctxt) -> Json<Hello> {
    if server.host.is_multi() {
        return Json(Hello {
            name: server.name.clone(),
            protocol: PROTOCOL,
            min_protocol: Some(MIN_PROTOCOL),
            version: Some(env!("CARGO_PKG_VERSION").to_string()),
            fingerprint: server.fingerprint.clone(),
            locked: true,
            pairing: false,
            multi_user: true,
            recovery: true,
            finishes: true,
        });
    }
    Json(Hello {
        name: server.name.clone(),
        protocol: PROTOCOL,
        min_protocol: Some(MIN_PROTOCOL),
        version: Some(env!("CARGO_PKG_VERSION").to_string()),
        fingerprint: server.fingerprint.clone(),
        locked: !server
            .host
            .sole()
            .is_some_and(|rt| rt.service.get().is_some_and(|v| v.is_unlocked())),
        pairing: server.registry.pairing_open(),
        multi_user: false,
        // While pairing is, and only for a vault a code could be for.
        recovery: server.registry.pairing_open()
            && server
                .host
                .sole()
                .is_some_and(|rt| rt.service.get().is_some_and(|v| v.is_encrypted())),
        finishes: true,
    })
}

pub(super) async fn pair(
    State((server, transport)): Ctxt,
    Source(source): Source,
    headers: HeaderMap,
    Json(body): Json<PairRequest>,
) -> Answer<Json<Paired>> {
    check_protocol(&headers)?;
    // Pairing over the local socket would be pointless -- a process that can
    // reach the socket already has everything a token would buy -- and it would
    // be a way to mint a token from a machine that never saw the code.
    if transport == Transport::Socket {
        return Err(CommandError::new("forbidden", "pair over the network, not the socket").into());
    }
    // A code is somebody's on a shared server -- minted for one person, so
    // the device it buys is theirs -- and throttled by where it was sent
    // from, so one address guessing cannot lock everybody else out of
    // pairing. A personal server keeps the one global bucket it always had.
    let throttle = if server.host.is_multi() { source } else { None };
    // The code first, taken out while the password is checked: the password
    // is never tried for somebody who has no code, nothing minted meanwhile
    // can replace it, and a mistyped password puts it back -- as does this
    // request being dropped mid-check, which is what the guard is for.
    let mut held = HeldCode {
        registry: &server.registry,
        code: &body.code,
        taken: Some(server.registry.take_code(&body.code, throttle)?),
    };
    let taken = held.taken.expect("just taken");
    if !taken.password_free {
        server.host.confirm_pairing_password(taken.owner, body.password.as_deref(), source).await?;
    }
    held.taken = None;
    if server.host.is_multi() {
        let (token, device_id, owner) =
            server.registry.pair_taken(taken, &body.device_name, body.scopes, throttle)?;
        // A code that belonged to nobody would have bought a device that
        // reaches nothing. Not left on the list.
        let Some(user) = owner else {
            let _ = server.registry.revoke(&device_id);
            return Err(CommandError::new("bad_code", "that pairing code is not valid").into());
        };
        let handle = server.host.backend().and_then(|b| b.by_id(&user)).map(|e| e.handle);
        if let Ok(rt) = server.host.runtime_for(&user).await {
            server.host.note_connected(&rt, &device_id);
        }
        return Ok(Json(Paired { token, device_id, protocol: PROTOCOL, user: handle }));
    }
    let (token, device_id, _) =
        server.registry.pair_taken(taken, &body.device_name, body.scopes, throttle)?;
    if let Some(rt) = server.host.sole() {
        server.host.note_connected(&rt, &device_id);
    }
    Ok(Json(Paired { token, device_id, protocol: PROTOCOL, user: None }))
}

/// `POST /v1/keyboard/token`: a paired phone (or another fully paired client)
/// minting a keyboard-only child token for itself. Only a client holding the
/// whole vault may do this; the child it gets is limited to `Scope::Keyboard`
/// and revoked whenever its parent is.
pub(super) async fn keyboard_token(
    State((server, transport)): Ctxt,
    headers: HeaderMap,
    Json(body): Json<KeyboardTokenRequest>,
) -> Answer<Json<KeyboardToken>> {
    // Not [`Api`]: a body that is not the JSON this takes is refused first.
    check_protocol(&headers)?;
    let Authed { ctx, .. } = authenticate(&server, transport, &headers).await?;
    if transport == Transport::Web {
        return Err(CommandError::new(
            jatayu_service::error::codes::FORBIDDEN,
            "a browser session may not mint a keyboard token",
        )
        .into());
    }
    let parent = match &ctx.caller {
        Caller::Device(id) | Caller::Desktop(id) => id.clone(),
        _ => {
            return Err(CommandError::new(
                jatayu_service::error::codes::FORBIDDEN,
                "only a paired device may set up a keyboard",
            )
            .into());
        }
    };
    if !ctx.holds(Scope::All) {
        return Err(CommandError::new(
            jatayu_service::error::codes::FORBIDDEN,
            "only a fully paired device may set up a keyboard",
        )
        .into());
    }
    let (token, device_id) = server.registry.issue_keyboard_token(&parent, body.name.as_deref())?;
    Ok(Json(KeyboardToken { token, device_id }))
}

/// `DELETE /v1/keyboard/token`: forget the keyboard's child token on the
/// computer as well as on the phone. The same full-token caller may do it.
pub(super) async fn keyboard_token_revoke(
    State((server, transport)): Ctxt,
    Api(Authed { ctx, .. }): Api,
) -> Answer<Json<KeyboardTokenRevoked>> {
    if transport == Transport::Web {
        return Err(CommandError::new(
            jatayu_service::error::codes::FORBIDDEN,
            "a browser session may not revoke a keyboard token",
        )
        .into());
    }
    let parent = match &ctx.caller {
        Caller::Device(id) | Caller::Desktop(id) => id.clone(),
        _ => {
            return Err(CommandError::new(
                jatayu_service::error::codes::FORBIDDEN,
                "only a paired device may revoke a keyboard token",
            )
            .into());
        }
    };
    if !ctx.holds(Scope::All) {
        return Err(CommandError::new(
            jatayu_service::error::codes::FORBIDDEN,
            "only a fully paired device may revoke a keyboard token",
        )
        .into());
    }
    let revoked = server.registry.revoke_keyboard_tokens(&parent)?;
    Ok(Json(KeyboardTokenRevoked { revoked }))
}

/// `POST /v1/recover`: a new password with the recovery code, and this device
/// paired. See [`Host::recover`], which answers for a server holding several
/// people's vaults. On a server holding one, only while pairing is open, with
/// the link's code as well.
pub(super) async fn recover(
    State((server, transport)): Ctxt,
    Source(source): Source,
    headers: HeaderMap,
    Json(body): Json<RecoverRequest>,
) -> Answer<Json<crate::wire::Enrolled>> {
    check_protocol(&headers)?;
    refuse_the_socket(transport)?;
    if server.host.is_multi() {
        return Ok(Json(server.host.recover(&body, source).await?));
    }
    // Taken out while the recovery code is checked, as `pair` does with the
    // password: a wrong one leaves the link good to try again.
    let code = body.pairing.as_deref().unwrap_or_default();
    let mut held = HeldCode {
        registry: &server.registry,
        code,
        taken: Some(server.registry.take_code(code, None)?),
    };
    let rt = server.host.sole();
    let may_open = rt.as_ref().is_some_and(|rt| rt.allow_remote_unlock());
    let recovery_code = server.host.recover_sole(&body, source, may_open).await?;
    let taken = held.taken.take().expect("taken above and not yet spent");
    let (token, device_id, _) =
        server.registry.pair_taken(taken, &body.device_name, Vec::new(), None)?;
    if let Some(rt) = rt {
        server.host.note_connected(&rt, &device_id);
        if body.sign_out_others {
            match server.registry.sign_out_others(None, Some(&device_id), &rt.id) {
                Ok(count) => {
                    let by = server.registry.device(&device_id).map(|d| d.name);
                    crate::host::note_signed_out(&rt, by.as_deref().unwrap_or_default(), count);
                }
                Err(e) => {
                    tracing::warn!(error = %e.message, "could not sign the other devices out");
                }
            }
        }
    }
    Ok(Json(crate::wire::Enrolled {
        paired: Paired { token, device_id, protocol: PROTOCOL, user: None },
        recovery_code,
    }))
}

/// A pairing code taken out while its password is checked, put back when it
/// is dropped still holding it: a wrong password, or a request that went away
/// before the answer.
struct HeldCode<'a> {
    registry: &'a crate::auth::Registry,
    code: &'a str,
    taken: Option<crate::auth::CodeFor>,
}

impl Drop for HeldCode<'_> {
    fn drop(&mut self) {
        if let Some(taken) = self.taken.take() {
            self.registry.put_back(self.code, taken);
        }
    }
}

/// `POST /v1/login`: sign in by name and password. See [`Host::login`], which
/// is where the care is.
pub(super) async fn login(
    State((server, transport)): Ctxt,
    Source(source): Source,
    headers: HeaderMap,
    Json(body): Json<LoginRequest>,
) -> Answer<Json<Paired>> {
    check_protocol(&headers)?;
    refuse_the_socket(transport)?;
    Ok(Json(server.host.login(body, source).await?))
}

/// `POST /v1/enroll`: join with an invitation. See [`Host::enroll`].
pub(super) async fn enroll(
    State((server, transport)): Ctxt,
    Source(source): Source,
    headers: HeaderMap,
    Json(body): Json<EnrollRequest>,
) -> Answer<Json<crate::wire::Enrolled>> {
    check_protocol(&headers)?;
    refuse_the_socket(transport)?;
    Ok(Json(server.host.enroll(body, source).await?))
}

/// Signing in and joining are things a client does to a server it reached
/// over the network; a process on the local socket has no use for either.
fn refuse_the_socket(transport: Transport) -> Result<(), Failure> {
    if transport == Transport::Socket {
        return Err(
            CommandError::new("forbidden", "sign in over the network, not the socket").into()
        );
    }
    Ok(())
}

#[derive(Deserialize)]
pub(super) struct OauthCallback {
    state: Option<String>,
    code: Option<String>,
    iss: Option<String>,
}

/// `GET /v1/oauth/callback`: a mail provider sent somebody back here after
/// they signed in to it from another device. The `state` names the sign-in
/// that began it, which is one person's service; it is asked, each in turn,
/// and the one that began it finishes.
///
/// Authenticated by nothing but the `state`, which is an unguessable value
/// only the provider and the person's own client were given -- and answered
/// with a page that says only whether it was taken. Nothing the query
/// carried is echoed, so the page can be neither made to say something nor
/// to give a `code` away to whatever it is embedded in.
pub(super) async fn oauth_callback(
    State((server, _)): Ctxt,
    Query(q): Query<OauthCallback>,
) -> Response {
    let taken = match (q.state.as_deref(), q.code.as_deref()) {
        (Some(state), Some(code))
            if state.len() <= 2048
                && code.len() <= 4096
                && q.iss.as_ref().is_none_or(|iss| iss.len() <= 2048) =>
        {
            server.host.deliver_oauth(state, code, q.iss.as_deref())
        }
        _ => false,
    };
    let (status, heading, line) = if taken {
        (StatusCode::OK, "You can go back to Jatayu", "That account is connected.")
    } else {
        (
            StatusCode::BAD_REQUEST,
            "That sign-in did not finish",
            "This link is not one this server is waiting for. Start the sign-in again from Jatayu.",
        )
    };
    let page = format!(
        "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\">\
         <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\
         <title>Jatayu</title></head>\
         <body style=\"font-family: system-ui, sans-serif; max-width: 28rem; margin: 4rem auto; \
         padding: 0 1rem; line-height: 1.5\"><h1>{heading}</h1><p>{line}</p></body></html>"
    );
    Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, "text/html; charset=utf-8")
        .header(header::CACHE_CONTROL, "no-store")
        .header("x-content-type-options", "nosniff")
        // The `code` is in this page's address: nothing it loads, and nobody
        // it links to, is told so.
        .header("referrer-policy", "no-referrer")
        .header(
            header::CONTENT_SECURITY_POLICY,
            "default-src 'none'; style-src 'unsafe-inline'; frame-ancestors 'none'",
        )
        .body(axum::body::Body::from(page))
        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
}
