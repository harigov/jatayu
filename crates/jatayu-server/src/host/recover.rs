//! A new password with the recovery code, from a device that holds nothing
//! yet: what is left when the password is forgotten and no paired device is
//! at hand.
//!
//! It does what `reset_password_with_recovery` does for the vault, takes back
//! what devices kept to unlock it, and opens the vault as signing in would.
//! On a server of several people `/v1/recover` then pairs the device; a
//! browser (`/web/recover`) makes no device and opens a session instead,
//! which is its route's to do. A wrong name, a vault with no recovery code and a wrong code are
//! one answer, throttled and timed as a wrong password is. Nothing here
//! writes the code down anywhere.

use super::*;
use crate::wire::RecoverRequest;

/// What a wrong name, a vault with no recovery code and a wrong code read as.
const NOT_THIS_CODE: &str = "that name and recovery code do not match";
/// The same, where there is no name to have wrong.
const NOT_THE_CODE: &str = "that recovery code does not match";

impl Host {
    /// `/v1/recover` on a server holding several people's vaults: see the
    /// module docs. Signs nobody out unless the request asks for it.
    pub async fn recover(
        &self,
        request: &RecoverRequest,
        source: Option<IpAddr>,
    ) -> CommandResult<Enrolled> {
        let started = Instant::now();
        let outcome = self.recover_named(request, source).await;
        wait_until(login_deadline(started, jitter_ms())).await;
        outcome
    }

    async fn recover_named(
        &self,
        request: &RecoverRequest,
        source: Option<IpAddr>,
    ) -> CommandResult<Enrolled> {
        // The code is used up before the device is paired, and its answer
        // carries the only copy of the next one.
        let (entry, rt, recovery_code) =
            self.reset_named(request, source, true, || self.registry.can_pair()).await?;
        let (token, device_id) = self.registry.issue_for(
            &entry.id,
            &request.device_name,
            vec![Scope::All],
            request.desktop,
        )?;
        self.prove(&device_id, request.desktop);
        self.note_connected(&rt, &device_id);
        if let Some(old) = request.replaces.as_deref().filter(|old| *old != device_id)
            && let Err(e) = self.registry.revoke_replaced(&entry.id, old)
        {
            tracing::warn!(error = %e.message, "could not revoke the device this one replaced");
        }
        if request.sign_out_others {
            match self.registry.sign_out_others(Some(&entry.id), Some(&device_id), &entry.id) {
                Ok(count) => {
                    let by = said_name(&request.device_name, "Another device");
                    note_signed_out(&rt, &by, count);
                }
                Err(e) => {
                    tracing::warn!(error = %e.message, "could not sign the other devices out");
                }
            }
        }
        Ok(Enrolled {
            paired: Paired {
                token,
                device_id,
                protocol: PROTOCOL,
                user: Some(entry.handle.clone()),
            },
            recovery_code,
        })
    }

    /// `/web/recover` on a server holding several people's vaults: the new
    /// password and nothing paired. `may_open` is whether a browser may open
    /// a locked vault. Answers whose it was and the new recovery code.
    pub(crate) async fn recover_in_browser(
        &self,
        request: &RecoverRequest,
        source: Option<IpAddr>,
        may_open: bool,
    ) -> CommandResult<(Arc<UserRuntime>, String)> {
        let started = Instant::now();
        let outcome = self.reset_named(request, source, may_open, || Ok(())).await;
        wait_until(login_deadline(started, jitter_ms())).await;
        outcome.map(|(_, rt, code)| (rt, code))
    }

    /// Change the password of the person `request` names. `ready` is asked
    /// whoever was named, before the code is tried: what the caller does next
    /// must be able to happen.
    async fn reset_named(
        &self,
        request: &RecoverRequest,
        source: Option<IpAddr>,
        may_open: bool,
        ready: impl FnOnce() -> CommandResult<()>,
    ) -> CommandResult<(UserEntry, Arc<UserRuntime>, String)> {
        let Some(backend) = &self.backend else {
            return Err(CommandError::new(codes::UNSUPPORTED, "this server holds one vault"));
        };
        // Asked before anybody is looked up, so that what is said of the new
        // password is the same whoever was named.
        jatayu_vault::validate_password(&request.password)?;
        let not_right = || CommandError::new(codes::BAD_PASSWORD, NOT_THIS_CODE);
        let handle = request.user.as_deref().unwrap_or_default().trim().to_lowercase();
        let entry = backend.by_handle(&handle).filter(|entry| entry.active);
        let counted_as = entry.as_ref().map_or_else(|| stand_in(&handle), |e| e.id);
        let caller = login_caller(&counted_as, source);
        // As signing in is: see `Host::sign_in`.
        let backoff = self.person_backoff(&counted_as);
        if !backoff.is_zero() {
            tokio::time::sleep(backoff).await;
        }
        let gate = self.registry.unlock_gate(&caller).await?;
        ready()?;
        let section = Instant::now();
        let pad = self.sign_in_pad();
        let Some(entry) = entry.filter(|_| {
            request.password.len() <= MAX_PASSWORD_BYTES && request.code.len() <= MAX_PASSWORD_BYTES
        }) else {
            self.record_guess(&gate, &counted_as, false);
            drop(gate);
            self.pad_sign_in(section, pad).await;
            return Err(not_right());
        };
        let rt = self.runtime_for(&entry.id).await?;
        // A vault this caller may not open reads as a wrong code, as signing
        // in does: that it is locked is not a stranger's to learn.
        if !may_open && rt.service.get().is_none_or(|v| !v.is_unlocked()) {
            self.record_guess(&gate, &entry.id, false);
            drop(gate);
            self.pad_sign_in(section, pad).await;
            return Err(not_right());
        }
        let ctx = Ctx {
            caller,
            scopes: vec![Scope::All],
            proved_at: None,
            request_id: None,
            window: None,
            device_name: Some(said_name(&request.device_name, "Another device")),
            user: Some(entry.id),
        };
        let outcome = reset(&rt, ctx.clone(), request).await;
        match &outcome {
            Ok(_) => {
                self.record_guess(&gate, &entry.id, true);
                self.observe_sign_in(section.elapsed());
            }
            Err(e) if is_wrong_code(&e.code) => {
                self.record_guess(&gate, &entry.id, false);
                self.observe_sign_in(section.elapsed());
            }
            // Not a guess: the vault could not be asked, for a reason that is
            // not the code's.
            Err(_) => {}
        }
        drop(gate);
        let recovery_code = match outcome {
            Ok(code) => code,
            Err(e) if is_wrong_code(&e.code) => {
                self.pad_sign_in(section, pad).await;
                return Err(not_right());
            }
            Err(e) => return Err(e),
        };
        // From here the password is changed and the code just answered is the
        // only copy of the new one: nothing that is merely tidying may lose it.
        if let Err(e) = self.registry.clear_other_unlocks(Some(&entry.id), None) {
            tracing::warn!(error = %e.message, "could not clear what devices kept to unlock");
        }
        open_with(&rt, ctx, &request.password).await;
        Ok((entry, rt, recovery_code))
    }

    /// The vault's half of `/v1/recover` on a server holding one vault, for a
    /// caller whose pairing code the route holds. `may_open` is whether this
    /// caller may open a locked vault (`--no-remote-unlock`). Answers the new
    /// recovery code.
    pub(crate) async fn recover_sole(
        &self,
        request: &RecoverRequest,
        source: Option<IpAddr>,
        may_open: bool,
    ) -> CommandResult<String> {
        let started = Instant::now();
        // The route pairs the device once the code is used up.
        let outcome = self.reset_sole(request, source, may_open, || self.registry.can_pair()).await;
        wait_until(login_deadline(started, jitter_ms())).await;
        outcome
    }

    /// [`Host::recover_sole`] for `/web/recover`, which pairs nothing.
    pub(crate) async fn recover_sole_in_browser(
        &self,
        request: &RecoverRequest,
        source: Option<IpAddr>,
        may_open: bool,
    ) -> CommandResult<String> {
        let started = Instant::now();
        let outcome = self.reset_sole(request, source, may_open, || Ok(())).await;
        wait_until(login_deadline(started, jitter_ms())).await;
        outcome
    }

    async fn reset_sole(
        &self,
        request: &RecoverRequest,
        source: Option<IpAddr>,
        may_open: bool,
        ready: impl FnOnce() -> CommandResult<()>,
    ) -> CommandResult<String> {
        jatayu_vault::validate_password(&request.password)?;
        let rt = self.sole().ok_or_else(|| {
            CommandError::new(codes::UNSUPPORTED, "this server has no vault to recover")
        })?;
        if !may_open && rt.service.get().is_none_or(|v| !v.is_unlocked()) {
            return Err(CommandError::new(
                codes::FORBIDDEN,
                "this vault must be unlocked on the machine holding it",
            ));
        }
        let not_right = || CommandError::new(codes::BAD_PASSWORD, NOT_THE_CODE);
        if request.password.len() > MAX_PASSWORD_BYTES || request.code.len() > MAX_PASSWORD_BYTES {
            return Err(not_right());
        }
        let caller = Caller::Device(format!("recover:{}", source_label(source)));
        let gate = self.registry.unlock_gate(&caller).await?;
        ready()?;
        let ctx = Ctx {
            caller,
            scopes: vec![Scope::All],
            proved_at: None,
            request_id: None,
            window: None,
            device_name: Some(said_name(&request.device_name, "Another device")),
            user: None,
        };
        let outcome = reset(&rt, ctx.clone(), request).await;
        match &outcome {
            Ok(_) => gate.record(true),
            Err(e) if is_wrong_code(&e.code) => gate.record(false),
            Err(_) => {}
        }
        drop(gate);
        let code = outcome.map_err(|e| if is_wrong_code(&e.code) { not_right() } else { e })?;
        // As above: the new code is answered whatever happens to the tidying.
        if let Err(e) = self.registry.clear_other_unlocks(None, None) {
            tracing::warn!(error = %e.message, "could not clear what devices kept to unlock");
        }
        if may_open {
            open_with(&rt, ctx, &request.password).await;
        }
        Ok(code)
    }
}

/// Change `rt`'s password with the code, and answer the new recovery code.
async fn reset(rt: &UserRuntime, ctx: Ctx, request: &RecoverRequest) -> CommandResult<String> {
    let args = json!({ "code": request.code, "next": request.password });
    let answer = rt.service.call(ctx, "reset_password_with_recovery", args).await?;
    answer
        .get("code")
        .and_then(serde_json::Value::as_str)
        .map(str::to_string)
        .ok_or_else(|| CommandError::new(codes::INTERNAL, "no recovery code came back"))
}

/// Say that `by` signed `count` other devices and browsers out, if any.
pub(crate) fn note_signed_out(rt: &UserRuntime, by: &str, count: usize) {
    let detail = match count {
        0 => return,
        1 => "1 other device".to_string(),
        n => format!("{n} other devices"),
    };
    jatayu_service::activity::note_security_on(
        &rt.service,
        by,
        SecurityEvent::DeviceRemoved,
        &detail,
        true,
    );
}

/// Does a failure to reset say the code, or the vault's having one, was not
/// right? The new password was looked at before, so an `invalid` here is
/// about the code.
fn is_wrong_code(code: &str) -> bool {
    matches!(code, codes::BAD_PASSWORD | codes::INVALID | codes::UNSUPPORTED)
}

/// Open `rt`'s vault with the password just set, as signing in would. The
/// password is changed either way, and the new code must reach the person, so
/// a vault that will not open is left for them to open.
async fn open_with(rt: &UserRuntime, ctx: Ctx, password: &str) {
    if rt.service.get().is_some_and(|v| v.is_unlocked()) {
        return;
    }
    if let Err(e) = rt.service.call(ctx, "unlock", json!({ "password": password })).await {
        tracing::warn!(error = %e.message, "could not open a vault after its password was reset");
    }
}
