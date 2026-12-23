//! Commands: the one that answers with a value, the one that answers with a
//! stream, and the gate in front of those that derive a key.

use super::*;

// ---- commands ------------------------------------------------------------

pub(super) async fn call(
    State((server, transport)): Ctxt,
    Path(name): Path<String>,
    headers: HeaderMap,
    body: axum::body::Body,
) -> Answer<Response> {
    check_protocol(&headers)?;
    let Authed { mut ctx, rt, user } = authenticate(&server, transport, &headers).await?;
    ctx.request_id = request_id(&headers);
    let body = read_body(body, MAX_JSON_BYTES).await?;

    let args: Value = if body.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&body)
            .map_err(|e| CommandError::new("invalid", format!("{name}: {e}")))?
    };

    // How a person is reached while their vault is locked: set, read, rotated
    // and tested here, in the directory, because nothing in a vault can be
    // read when the notice is sent. Only on a shared server; on a personal
    // one these names are not commands, as they never were.
    if let Some(answer) = crate::wake::intercept(&server.host, user, &ctx, &name, &args).await {
        return Ok(Json(answer?).into_response());
    }

    // A device unlocking the person's vault after the server restarted, from
    // a key of its own: the server's half of it lives beside the device's
    // row in the registry, which no service reaches, so it is answered here.
    // Only on a shared server -- a personal one has the keychain, and answers
    // these as it always did, which is not at all.
    if server.host.is_multi()
        && matches!(
            name.as_str(),
            "enable_device_unlock" | "unlock_device" | "disable_device_unlock"
        )
    {
        let answer = device_unlock(&server, &rt, user, ctx, &name, args).await?;
        return Ok(Json(answer).into_response());
    }

    // Deriving a key is the one thing whose *cost* is the attack. Each
    // attempt burns 64 MiB of Argon2 by design, so they run one at a time and
    // a device that keeps guessing is turned away. See `auth`.
    //
    // Every command that does it is here -- see `derives_a_key` for the list
    // and why each is on it. Whatever else they do, each is a guess at the
    // same secret for the same price, so each goes through the same gate and
    // counts against the same lockout. A command that was cheaper to guess
    // through than `unlock` would simply become the way in.
    if derives_a_key(&name) {
        // ...but they are not the same *policy*. `--no-remote-unlock` says a
        // sealed vault is opened at the machine holding it and nowhere else.
        // Applied to `verify_password` as well, it locked people out of a
        // vault that was already open: a remote window whose own screen timed
        // out could never answer for itself again, and there was nothing to do
        // at the host either, because the vault it holds was never locked.
        //
        // So the refusal is `unlock`'s, plus the one case where the others
        // would be a way around it -- a sealed vault, where an answer of "yes,
        // that is the password" is exactly the thing the flag is keeping on
        // the other machine. `change_password` gives that answer too, and
        // replaces the password on a right guess besides. With the vault open
        // there is no such answer to buy: the caller is already holding a
        // token that reads it.
        let sealed = rt.service.get().is_none_or(|v| !v.is_unlocked());
        // On a shared server there is nobody at the machine: the network is
        // the only way in, so the policy is not asked.
        if !(server.host.is_multi() || rt.allow_remote_unlock())
            && transport == Transport::Network
            && (name == "unlock" || sealed)
        {
            return Err(CommandError::new(
                "forbidden",
                "this vault must be unlocked on the machine holding it",
            )
            .into());
        }
        let gate = server.registry.unlock_gate(&ctx.caller).await?;
        let caller = ctx.caller.clone();
        let outcome = rt.service.call(ctx, &name, args).await;
        // `change_password` can fail before it has guessed at anything -- a
        // new password too short to accept, a vault opened read-only -- and
        // somebody who mistyped the *new* password has not guessed at the old
        // one. Only a verdict on `current` counts for or against them.
        let not_a_guess = outcome.as_ref().is_err_and(|e| !is_a_guess(&name, &e.code));
        if !not_a_guess {
            gate.record(outcome.is_ok());
        }
        // A right password from a paired desktop is the proof its later
        // calls carry (`Ctx::proved_at`), which is what lets it change who
        // is trusted. Every command in this branch takes the password, and
        // only one that succeeded is a proof.
        if outcome.is_ok() {
            server.registry.record_proof(&caller);
        }
        return Ok(Json(outcome?).into_response());
    }

    // This person's own cap first, so that one person's runaway client is
    // paid for by them and not by whoever is next in the listener's queue.
    let _own = rt.in_flight().acquire_owned().await.ok();
    let _permit = server.in_flight.clone().acquire_owned().await.ok();
    let value = rt.service.call(ctx, &name, args).await?;
    Ok(Json(value).into_response())
}

/// `enable_device_unlock`, `unlock_device` and `disable_device_unlock`: the
/// server's half of letting a person's own device open their vault after the
/// server restarted, without the server ever holding anything that opens it
/// alone. See `jatayu_core::vault::device_key` for the wrap itself.
///
/// What is kept here is the wrap beside the device's row in the registry --
/// the vault's key under a key only the device has -- and goes when the row
/// goes. Only a device signed in as this person may ask, and never an MCP
/// token or a browser; each one that takes a secret goes through the same
/// unlock gate a password does, and a wrong device key is counted as a wrong
/// guess exactly as a wrong password is.
async fn device_unlock(
    server: &Arc<Server>,
    rt: &Arc<UserRuntime>,
    user: Option<jatayu_core::id::UserId>,
    ctx: Ctx,
    name: &str,
    args: Value,
) -> Result<Value, CommandError> {
    use jatayu_service::domains::vault as vault_domain;
    use jatayu_service::error::codes;

    let device = match &ctx.caller {
        // Not a browser session either: its caller id is the session's, no
        // device row backs it, and a key kept "for the device" would hang
        // off nothing. Refused here, before any Argon2 runs.
        Caller::Device(id) | Caller::Desktop(id)
            if !jatayu_core::agent::tools::is_mcp_device_id(id)
                && !crate::web::session::is_session_id(id) =>
        {
            id.clone()
        }
        _ => {
            return Err(CommandError::new(
                codes::FORBIDDEN,
                "only a device you signed in on may keep a key to your vault",
            ));
        }
    };
    ctx.require(Scope::All)?;
    // `""` on a personal server; the person's id on a shared one. It is in
    // the wrap's authenticated data, so a wrap cannot be moved to another
    // person's row.
    let user = user.map(|u| u.to_string()).unwrap_or_default();
    let invalid = |e: serde_json::Error| CommandError::new(codes::INVALID, format!("{name}: {e}"));

    match name {
        "enable_device_unlock" => {
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct Enable {
                password: String,
                device_key: String,
            }
            let Enable { password, device_key } = serde_json::from_value(args).map_err(invalid)?;
            let vault = rt.service.require_unlocked()?;
            if !vault.is_encrypted() {
                return Err(CommandError::new(
                    codes::INVALID,
                    "this vault has no password, so there is nothing for a device to unlock",
                ));
            }
            let gate = server.registry.unlock_gate(&ctx.caller).await?;
            let outcome =
                vault_domain::wrap_device_key(&rt.service, password, device_key, user, device)
                    .await;
            match &outcome {
                Ok(_) => gate.record(true),
                Err(e) if e.code == codes::BAD_PASSWORD => gate.record(false),
                // Not a guess at the password: a key that is the wrong shape.
                Err(_) => {}
            }
            drop(gate);
            let wrap = outcome?;
            let device = ctx.caller.device_id().unwrap_or_default();
            if !server.registry.set_unlock(device, wrap)? {
                return Err(CommandError::new("unauthorized", "this device is not paired"));
            }
            // The right password, just typed on this device: the proof a
            // later change of who is trusted asks for.
            server.registry.record_proof(&ctx.caller);
            Ok(Value::Null)
        }
        "unlock_device" => {
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct Key {
                device_key: String,
            }
            let Key { device_key } = serde_json::from_value(args).map_err(invalid)?;
            // Already open -- another device unlocked it first -- is the
            // answer the caller wanted, and costs nothing.
            if rt.service.get().is_some_and(|v| v.is_unlocked()) {
                return rt.service.call(ctx, "status", Value::Null).await;
            }
            let wrap = server.registry.unlock_of(&device).ok_or_else(|| {
                CommandError::new(
                    codes::NO_DEVICE_KEY,
                    "this device has not been set up to unlock your vault; enter your password",
                )
            })?;
            let gate = server.registry.unlock_gate(&ctx.caller).await?;
            let outcome =
                vault_domain::unlock_with_device_wrap(&rt.service, wrap, device_key, user, device)
                    .await;
            match &outcome {
                Ok(_) => gate.record(true),
                // A wrong key is a guess like a wrong password, and counts.
                Err(e) if e.code == codes::BAD_DEVICE_KEY => gate.record(false),
                Err(_) => {}
            }
            drop(gate);
            serde_json::to_value(outcome?)
                .map_err(|e| CommandError::new(codes::INTERNAL, e.to_string()))
        }
        _ => {
            server.registry.clear_unlock(&device)?;
            Ok(Value::Null)
        }
    }
}

/// The commands that derive a key from a password the caller sent, and so go
/// through [`Registry::unlock_gate`].
///
/// One list, so the gate and the refusal in [`call`] cannot disagree about it.
/// `unlock` opens the vault. `verify_password` opens nothing -- it is what a
/// client asks when its own screen locked and the vault behind it never
/// closed -- but costs the same derivation. `change_password` derives a key
/// from `current` to unwrap the vault's own, whether or not the vault is open,
/// which made it an ungated way to ask "is this the password?" that also
/// replaced the password on a right answer.
///
/// The recovery commands are the same thing under another name:
/// `reset_password_with_recovery` derives from a code a caller sent and
/// replaces the password on a right one -- while the vault is sealed, which
/// is what makes it a way around the unlock policy if it were left off --
/// and `set_recovery_code` and `clear_recovery_code` each check the password
/// with a derivation of their own.
pub(super) fn derives_a_key(name: &str) -> bool {
    matches!(
        name,
        "unlock"
            | "verify_password"
            | "change_password"
            | "set_recovery_code"
            | "clear_recovery_code"
            | "reset_password_with_recovery"
    )
}

/// Does a failure with `code` from `name` count as a wrong guess at what it
/// derived a key from?
///
/// Every failure does -- except those that failed before guessing at anything:
/// a new password too short to accept, a vault opened read-only. Only a
/// verdict on the secret itself counts for or against somebody, which for
/// the commands that take a second argument besides it is `bad_password`.
/// A recovery code that is the wrong shape is `invalid` and is not a guess;
/// whatever else a wrong code answers with is, so that no spelling of "wrong"
/// escapes the count.
pub(super) fn is_a_guess(name: &str, code: &str) -> bool {
    use jatayu_service::error::codes;
    match name {
        "change_password" | "set_recovery_code" | "clear_recovery_code" => {
            code == codes::BAD_PASSWORD
        }
        "reset_password_with_recovery" => code != codes::INVALID,
        _ => true,
    }
}

/// The one command that answers with a stream.
///
/// Newline-delimited JSON rather than server-sent events, and the difference
/// matters: this is the *response to one request*, not a subscription. A client
/// reads lines until the body ends, and the body ending is how it knows the turn
/// is over -- no terminal event to miss, no reconnection to get wrong.
///
/// Kept off `/v1/call` deliberately. A route that sometimes answered with a
/// value and sometimes with a stream would oblige every client to look at the
/// content type before it knew how to read the body.
pub(super) async fn stream(
    State((server, transport)): Ctxt,
    Path(name): Path<String>,
    headers: HeaderMap,
    body: axum::body::Body,
) -> Answer<Response> {
    check_protocol(&headers)?;
    let Authed { ctx, rt, .. } = authenticate(&server, transport, &headers).await?;
    if name != "send_message" {
        return Err(CommandError::new(
            "unknown_command",
            format!("{name} does not answer with a stream"),
        )
        .into());
    }
    // A turn's arguments are a prompt and references -- pictures arrive
    // through `put_blob` first -- so a command's limit is plenty.
    let body = read_body(body, MAX_JSON_BYTES).await?;
    let args: Value = if body.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&body)
            .map_err(|e| CommandError::new("invalid", format!("{name}: {e}")))?
    };

    // A generous buffer, and a lossy one by construction: if a client stops
    // reading, the sender fills up and the turn's own progress is what slows.
    // That is the right way round -- the vault's work should never be dropped
    // to keep a stream tidy.
    let (tx, rx) = tokio::sync::mpsc::unbounded_channel::<Value>();
    let service = rt.service.clone();
    tokio::spawn(async move {
        let sender = tx.clone();
        let sink: jatayu_service::agent::Sink = Arc::new(move |event| {
            let _ = sender.send(serde_json::to_value(event).unwrap_or(Value::Null));
        });
        if let Err(e) = service.send_message(ctx, args, sink).await {
            // The turn failed before the harness could say so itself. The
            // client is drawing a spinner, so the last thing down the pipe has
            // to be terminal whatever happened.
            let _ = tx.send(json!({ "type": "failed", "message": e.message }));
        }
    });

    let lines = futures::stream::unfold(rx, |mut rx| async move {
        let value = rx.recv().await?;
        let mut line = serde_json::to_vec(&value).unwrap_or_default();
        line.push(b'\n');
        Some((Ok::<_, std::convert::Infallible>(axum::body::Bytes::from(line)), rx))
    });

    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "application/x-ndjson")
        .body(axum::body::Body::from_stream(lines))
        .map_err(|e| CommandError::new("internal", e.to_string()).into())
}
