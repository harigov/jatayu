//! Commands: the one that answers with a value, the one that answers with a
//! stream, and the gate in front of those that derive a key.

use super::*;
use jatayu_core::activity::SecurityEvent;
use jatayu_service::error::CommandResult;
use tracing::Instrument;

// ---- commands ------------------------------------------------------------

pub(super) async fn call(
    State((server, transport)): Ctxt,
    Path(name): Path<String>,
    headers: HeaderMap,
    Api(Authed { mut ctx, rt, user }): Api,
    body: axum::body::Body,
) -> Answer<Response> {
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

    // The person's own device list is the registry's, which no service
    // reaches either: listed, and removed from, on a server of one person or
    // of several. See `crate::auth::Registry::my_devices`.
    if matches!(name.as_str(), "list_my_devices" | "remove_my_device" | "sign_out_other_devices") {
        let answer = own_devices(&server, &rt, user, &ctx, &name, args)?;
        return Ok(Json(answer).into_response());
    }

    // Deriving a key is the one thing whose *cost* is the attack. Each
    // attempt burns 64 MiB of Argon2 by design, so they run one at a time and
    // a device that keeps guessing is turned away. See `auth`.
    //
    // Which commands do is declared beside each one -- see
    // [`jatayu_service::command::Secret`] for why each does. They all go
    // through the same gate and count against the same lockout.
    if let Some(secret) = jatayu_service::command::find(&name).and_then(|c| c.secret) {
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
        let not_a_guess = outcome.as_ref().is_err_and(|e| !is_a_guess(secret, &e.code));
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
        // A new password, on a shared server: what the other devices kept to
        // open the vault with goes, so each asks for it once. The password is
        // changed by now, so a list that would not be written is said to the
        // log and not to the person.
        if outcome.is_ok()
            && matches!(name.as_str(), "change_password" | "reset_password_with_recovery")
            && let Some(user) = user
            && let Err(e) = server.registry.clear_other_unlocks(Some(&user), caller.device_id())
        {
            tracing::warn!(error = %e.message, "could not clear what other devices kept to unlock");
        }
        return Ok(Json(outcome?).into_response());
    }

    // This person's own cap first, so that one person's runaway client is
    // paid for by them and not by whoever is next in the listener's queue.
    //
    // One sent again waits for the first, which has its place still: with a
    // place of its own as well, a few slow ones on a connection that died would
    // leave room for nothing else.
    if rt.service.is_repeat(&ctx, &name, &args) {
        return Ok(Json(rt.service.call(ctx, &name, args).await?).into_response());
    }
    let own = rt.in_flight().acquire_owned().await.ok();
    let permit = server.in_flight.clone().acquire_owned().await.ok();
    let named = ctx.request_id.is_some();
    let work = async move {
        let _held = (own, permit);
        rt.service.call(ctx, &name, args).await
    };
    let answer = if named { to_its_end(work).await } else { work.await };
    Ok(Json(answer?).into_response())
}

/// Run `work` in a task of its own, so that it goes on when the connection it
/// came on is gone: this handler is then dropped, in the middle of whatever it
/// was waiting for. The same request, sent again on a new connection with the
/// same id, is answered from this one (`jatayu_service::idempotency`), which is
/// what [`Hello::finishes`] promises a client.
async fn to_its_end(
    work: impl Future<Output = CommandResult<Value>> + Send + 'static,
) -> CommandResult<Value> {
    match tokio::spawn(work.in_current_span()).await {
        Ok(answer) => answer,
        Err(e) if e.is_panic() => std::panic::resume_unwind(e.into_panic()),
        Err(_) => Err(CommandError::new(
            jatayu_service::error::codes::RETRY,
            "Jatayu is closing on that computer. Try again.",
        )),
    }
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
            if !jatayu_assistant::tools::is_mcp_device_id(id)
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
            if outcome.as_ref().is_err_and(|e| e.code == codes::BAD_PASSWORD) {
                jatayu_service::activity::note_security(
                    &rt.service,
                    &ctx,
                    SecurityEvent::WrongPassword,
                    "",
                    false,
                );
            }
            let wrap = outcome?;
            let device = ctx.caller.device_id().unwrap_or_default();
            if !server.registry.set_unlock(device, wrap)? {
                return Err(CommandError::new("unauthorized", "this device is not paired"));
            }
            // The right password, just typed on this device: the proof a
            // later change of who is trusted asks for.
            server.registry.record_proof(&ctx.caller);
            jatayu_service::activity::note_security(
                &rt.service,
                &ctx,
                SecurityEvent::DeviceUnlockOn,
                "",
                true,
            );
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
            if outcome.is_ok() {
                jatayu_service::activity::note_security(
                    &rt.service,
                    &ctx,
                    SecurityEvent::UnlockedByDevice,
                    "",
                    true,
                );
            }
            serde_json::to_value(outcome?)
                .map_err(|e| CommandError::new(codes::INTERNAL, e.to_string()))
        }
        _ => {
            // Nothing to take away is nothing to write down.
            if server.registry.clear_unlock(&device)? {
                jatayu_service::activity::note_security(
                    &rt.service,
                    &ctx,
                    SecurityEvent::DeviceUnlockOff,
                    "",
                    true,
                );
            }
            Ok(Value::Null)
        }
    }
}

/// `list_my_devices`, `remove_my_device` and `sign_out_other_devices`: what a
/// person does with their own devices from any of them.
///
/// Only ever the caller's own -- everything paired on a server of one person,
/// the rows naming them on a shared one. Asked by a device or a browser signed
/// in to the whole vault: never a token with a narrower scope (an extension, a
/// keyboard) or one minted for an MCP client.
fn own_devices(
    server: &Arc<Server>,
    rt: &Arc<UserRuntime>,
    user: Option<jatayu_core::id::UserId>,
    ctx: &Ctx,
    name: &str,
    args: Value,
) -> Result<Value, CommandError> {
    use jatayu_service::error::codes;

    let signed_in = match &ctx.caller {
        Caller::Device(id) | Caller::Desktop(id) => !jatayu_assistant::tools::is_mcp_device_id(id),
        Caller::Socket => true,
        _ => false,
    };
    if !signed_in || !ctx.holds(Scope::All) {
        return Err(CommandError::new(
            codes::FORBIDDEN,
            "only a device signed in to the whole vault may see or remove your devices",
        ));
    }
    let current = ctx.caller.device_id();
    let internal = |e: serde_json::Error| CommandError::new(codes::INTERNAL, e.to_string());

    match name {
        "list_my_devices" => {
            serde_json::to_value(server.registry.my_devices(user.as_ref(), current))
                .map_err(internal)
        }
        "remove_my_device" => {
            #[derive(Deserialize)]
            struct Remove {
                id: String,
            }
            let Remove { id } = serde_json::from_value(args)
                .map_err(|e| CommandError::new(codes::INVALID, format!("{name}: {e}")))?;
            let gone = server.registry.device(&id).map(|d| d.name);
            if !server.registry.remove_own(user.as_ref(), &id)? {
                return Err(CommandError::new(codes::NOT_FOUND, "that device is not on your list"));
            }
            let gone = gone.unwrap_or_default();
            jatayu_service::activity::note_security(
                &rt.service,
                ctx,
                SecurityEvent::DeviceRemoved,
                &gone,
                true,
            );
            Ok(Value::Null)
        }
        _ => {
            let removed = server.registry.sign_out_others(user.as_ref(), current, &rt.id)?;
            crate::host::note_signed_out(rt, &jatayu_service::activity::device_words(ctx), removed);
            Ok(json!({ "removed": removed }))
        }
    }
}

/// Does a failure with `code` count as a wrong guess at what `secret` says a
/// key was derived from? See [`Secret`].
pub(super) fn is_a_guess(secret: Secret, code: &str) -> bool {
    use jatayu_service::error::codes;
    match secret {
        Secret::AnyFailureGuesses => true,
        Secret::OnlyBadPassword => code == codes::BAD_PASSWORD,
        Secret::AllButInvalid => code != codes::INVALID,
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
    Api(Authed { ctx, rt, .. }): Api,
    body: axum::body::Body,
) -> Answer<Response> {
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
    let holder = Holder::of(transport, &ctx, &headers);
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
    // A turn outlasts the request that proved who asked for it: what it says
    // stops reaching a device that has been removed.
    let lines = futures::StreamExt::take_until(lines, disallowed(server, holder, rt));

    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "application/x-ndjson")
        .body(axum::body::Body::from_stream(lines))
        .map_err(|e| CommandError::new("internal", e.to_string()).into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::sync::oneshot;

    #[tokio::test]
    async fn a_command_goes_on_when_its_caller_has_gone() {
        let (answers, answered) = oneshot::channel();
        let (done, heard) = oneshot::channel();
        let work = async move {
            let value = answered.await.unwrap();
            done.send(()).unwrap();
            Ok(value)
        };
        let mut asked = Box::pin(to_its_end(work));
        assert!(futures::poll!(asked.as_mut()).is_pending());
        drop(asked);
        answers.send(Value::Null).unwrap();
        heard.await.expect("it was done all the same");
    }
}
