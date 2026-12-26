//! The administrator's routes, as the server answers them.

use super::*;

// ---- the administrator's routes -----------------------------------------------

/// What the administrator's HTTP routes ask of the directory and the disk.
/// Names, states, sizes and counts; no vault is opened to answer any of it.
pub(super) struct MultiAdmin {
    pub(super) inner: Arc<Inner>,
}

pub(super) fn invalid(message: impl Into<String>) -> CommandError {
    CommandError::new(codes::INVALID, message)
}

/// A refusal from the directory, with the code a route should say it with:
/// a name already taken is a conflict, a name nobody has is not found.
pub(super) fn directory_refusal(message: String) -> CommandError {
    let code = if message.contains("already") {
        codes::CONFLICT
    } else if message.contains("nobody called") {
        codes::NOT_FOUND
    } else {
        codes::INVALID
    };
    CommandError::new(code, message)
}

impl Inner {
    /// The address clients reach this server at, for the link in an
    /// invitation: the one it listens on, or when that is every address, this
    /// machine's first.
    fn invitation_link(&self, code: &str, handle: &str) -> String {
        let fingerprint = if self.no_tls { String::new() } else { tls_fingerprint(&self.layout) };
        crate::users::enroll_link(&self.link_address(), &fingerprint, code, handle, SERVER_NAME)
    }

    /// `jatayu pair --user`: a pairing link that adds a device for `handle`,
    /// good once for five minutes. Spending it asks for their vault's
    /// password, as a sign-in does; the code only says which person.
    pub(super) fn pairing_link(
        &self,
        handle: &str,
        desktop: bool,
        host: Option<&str>,
    ) -> std::result::Result<Value, String> {
        let handle = handle.trim().to_lowercase();
        let record = self
            .directory
            .by_handle(&handle)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| format!("there is nobody called {handle}"))?;
        match record.state {
            UserState::Active => {}
            UserState::Invited { .. } => {
                return Err(format!(
                    "{handle} has not joined yet, so there is no vault to add a device to. \
                     They join with the invitation `jatayu users add` printed."
                ));
            }
            UserState::Disabled { .. } => {
                return Err(format!("{handle} is switched off: `jatayu users enable` first"));
            }
        }
        let code = self.registry.new_pairing_code_for(&record.id, desktop);
        let fingerprint = if self.no_tls { String::new() } else { tls_fingerprint(&self.layout) };
        let host = host
            .map(str::trim)
            .filter(|h| !h.is_empty())
            // With no certificate of its own, a proxy answers, on https's port.
            .map(|h| {
                let port = if self.no_tls { 443 } else { self.listen.port() };
                crate::users::host_with_port(h, port)
            })
            .unwrap_or_else(|| self.link_address());
        let invitation =
            jatayu_server::pairing::invitation(&host, &fingerprint, &code, SERVER_NAME);
        let mut answer = serde_json::to_value(&invitation).map_err(|e| e.to_string())?;
        answer["user"] = json!(handle);
        Ok(answer)
    }
}

/// How a person's last backup is said in the list, from the status file.
fn person_backup_line(
    statuses: &std::collections::BTreeMap<String, jatayu_core::backup::BackupStatus>,
    id: &UserId,
    now: jiff::Timestamp,
) -> Option<String> {
    statuses.get(&id.to_string()).and_then(|s| crate::admin_backups::backup_line(s, now))
}

impl UserAdmin for MultiAdmin {
    fn people(&self) -> CommandResult<Vec<Person>> {
        let statuses = crate::admin_backups::read_status(&self.inner.layout);
        let now = jiff::Timestamp::now();
        Ok(self
            .inner
            .directory
            .list()?
            .into_iter()
            .map(|r| Person {
                backup: person_backup_line(&statuses, &r.id, now),
                id: r.id,
                handle: r.handle,
                display_name: r.display_name,
                state: match r.state {
                    UserState::Invited { .. } => PersonState::Invited,
                    UserState::Active => PersonState::Active,
                    UserState::Disabled { .. } => PersonState::Disabled,
                },
                is_admin: r.is_admin,
                created_at: r.created_at,
                last_login: r.last_login,
                // Measured by the route itself, off its thread and cached.
                vault_bytes: None,
            })
            .collect())
    }

    fn details(&self) -> CommandResult<Vec<PersonDetail>> {
        Ok(self
            .inner
            .directory
            .list()?
            .into_iter()
            .map(|r| {
                let (invite_expires_at, disabled_since) = match r.state {
                    UserState::Invited { expires_at, .. } => (Some(expires_at), None),
                    UserState::Disabled { since } => (None, Some(since)),
                    UserState::Active => (None, None),
                };
                PersonDetail { id: r.id, invite_expires_at, disabled_since }
            })
            .collect())
    }

    fn invite(&self, handle: &str, display_name: &str, days: u32) -> CommandResult<Invited> {
        let answer = apply(
            &self.inner.directory,
            &self.inner.registry,
            &self.inner.layout,
            &json!({ "op": "invite", "handle": handle, "displayName": display_name, "days": days }),
        )
        .map_err(directory_refusal)?;
        let code = answer.get("code").and_then(Value::as_str).unwrap_or_default().to_string();
        let user = answer
            .get("user")
            .and_then(Value::as_str)
            .and_then(|u| UserId::parse(u).ok())
            .ok_or_else(|| {
            CommandError::new(codes::INTERNAL, "the invitation has no person")
        })?;
        let link = self.inner.invitation_link(&code, handle);
        Ok(Invited { user, code, link })
    }

    fn reinvite(&self, handle: &str, days: u32) -> CommandResult<Invited> {
        let record =
            self.inner.person(handle).map_err(|m| CommandError::new(codes::NOT_FOUND, m))?;
        // Somebody who joined is refused by the directory itself, as a name
        // already taken.
        let made = self
            .inner
            .directory
            .invite(&record.handle, &record.display_name, days)
            .map_err(|e| directory_refusal(e.to_string()))?;
        let link = self.inner.invitation_link(&made.code, &record.handle);
        Ok(Invited { user: made.user, code: made.code, link })
    }

    fn set_active(&self, handle: &str, active: bool) -> BoxFuture<CommandResult<UserId>> {
        let inner = self.inner.clone();
        let handle = handle.to_string();
        Box::pin(async move {
            let record =
                inner.person(&handle).map_err(|m| CommandError::new(codes::NOT_FOUND, m))?;
            if active {
                inner.directory.enable(&record.id)?;
            } else {
                inner.directory.disable(&record.id)?;
                // Their devices were revoked by the route; their scheduler,
                // jobs and mail tasks are wound down here.
                inner.retire(&record.id).await;
            }
            Ok(record.id)
        })
    }

    fn remove(&self, handle: &str) -> BoxFuture<CommandResult<UserId>> {
        let inner = self.inner.clone();
        let handle = handle.to_string();
        Box::pin(async move {
            let record =
                inner.person(&handle).map_err(|m| CommandError::new(codes::NOT_FOUND, m))?;
            let _ = inner.registry.revoke_user(&record.id);
            inner.directory.remove(&record.id)?;
            inner.retire(&record.id).await;
            inner.forget_use(&record.id);
            Ok(record.id)
        })
    }

    fn system_vault(&self) -> Option<Arc<Vault>> {
        self.inner.system().map(|s| s.vault.clone())
    }

    fn needs_setup(&self) -> bool {
        // Not when a system vault is there and would not open: no code was
        // made for that, so the page offers sign-in and says what is wrong.
        self.inner.system().is_none() && self.inner.setup_code().is_some()
    }

    fn create_system_vault(
        &self,
        setup_code: &str,
        passphrase: &str,
    ) -> BoxFuture<CommandResult<()>> {
        let inner = self.inner.clone();
        let (code, passphrase) = (setup_code.to_string(), passphrase.to_string());
        Box::pin(async move {
            // Argon2 at the system vault's strong cost: off the async threads.
            tokio::task::spawn_blocking(move || {
                inner.create_system_vault_blocking(&code, &passphrase)
            })
            .await
            .map_err(|e| CommandError::new(codes::INTERNAL, e.to_string()))?
        })
    }

    fn prove_passphrase(&self, passphrase: &str) -> BoxFuture<CommandResult<()>> {
        let inner = self.inner.clone();
        let passphrase = passphrase.to_string();
        Box::pin(async move {
            let worker = inner.clone();
            let opened =
                tokio::task::spawn_blocking(move || worker.prove_passphrase_blocking(&passphrase))
                    .await
                    .map_err(|e| CommandError::new(codes::INTERNAL, e.to_string()))??;
            if opened {
                // The system vault was shut and this opened it: what waited
                // on it can go on.
                inner.refresh_server_backup();
                if let Some(coordinator) = inner.coordinator.get() {
                    coordinator.wake();
                }
            }
            Ok(())
        })
    }

    fn server_settings(&self) -> CommandResult<ServerSettingsView> {
        Ok(ServerSettingsView {
            settings: self.inner.settings.read().unwrap_or_else(|e| e.into_inner()).clone(),
            database: crate::server_settings::database_info(),
        })
    }

    fn save_server_settings(&self, settings: ServerSettings) -> CommandResult<ServerSettingsView> {
        let saved = crate::server_settings::save(&self.inner.layout, settings)?;
        *self.inner.settings.write().unwrap_or_else(|e| e.into_inner()) = saved;
        self.server_settings()
    }

    fn set_backup_key(&self, code: &str, tail: &str) -> CommandResult<BackupKeyInfo> {
        self.inner.backup_key_set(code, tail).map_err(|m| {
            let code = if m.contains("is locked") {
                codes::LOCKED
            } else if m == crate::admin_backups::already_has_a_key() {
                codes::CONFLICT
            } else {
                // No system vault, or a code or its end typed wrong.
                codes::INVALID
            };
            CommandError::new(code, m)
        })?;
        Ok(BackupKeyInfo { set: true })
    }

    fn save_backups(&self, choice: BackupChoice) -> CommandResult<()> {
        self.inner.backup_destination_set(choice).map(drop).map_err(|m| {
            let code = if m.contains("is locked") { codes::LOCKED } else { codes::INVALID };
            CommandError::new(code, m)
        })
    }

    fn data_root(&self) -> Option<PathBuf> {
        Some(self.inner.layout.root().to_path_buf())
    }

    fn storage_dirs(&self, user: &UserId) -> Option<(PathBuf, PathBuf)> {
        let layout = self.inner.layout.user(user);
        Some((layout.vault, layout.files))
    }

    fn backup_status_file(&self) -> Option<PathBuf> {
        Some(self.inner.layout.backup_status_file())
    }

    fn usage(&self, month: Option<&str>) -> CommandResult<Option<UsageReport>> {
        let Some(ledger) = &self.inner.ledger else { return Ok(None) };
        let names: HashMap<UserId, String> =
            self.inner.directory.list()?.into_iter().map(|r| (r.id, r.handle)).collect();
        let rows = ledger.report(month)?;
        let month = rows
            .first()
            .map(|p| p.month.clone())
            .or_else(|| month.map(str::to_string))
            .unwrap_or_else(|| jiff::Timestamp::now().strftime("%Y-%m").to_string());
        let mut people: Vec<UsageLine> = rows
            .iter()
            .filter_map(|p| {
                // Somebody since removed has nothing to be shown against.
                let handle = names.get(&p.who)?.clone();
                // One number to put against the bar: the cap on the first of
                // the language models the person has one for.
                let limit_tokens =
                    p.caps.large_units.or(p.caps.medium_units).or(p.caps.small_units);
                Some(UsageLine {
                    handle,
                    calls: p.total.requests,
                    input_tokens: p.total.input_tokens.saturating_add(p.total.cached_tokens),
                    output_tokens: p.total.output_tokens,
                    limit_tokens,
                })
            })
            .collect();
        people.sort_by(|a, b| a.handle.cmp(&b.handle));
        Ok(Some(UsageReport { month, people }))
    }

    fn limits(&self) -> CommandResult<Value> {
        let ledger = self.inner.ledger.as_ref().ok_or_else(no_ledger)?;
        apply_ledger(ledger, &self.inner.directory, &json!({ "op": "limits" })).map_err(invalid)
    }

    fn set_limits(&self, handle: Option<&str>, caps: Option<Value>) -> CommandResult<Value> {
        let ledger = self.inner.ledger.as_ref().ok_or_else(no_ledger)?;
        // No caps for a person takes their own away; none for everybody means
        // no limit at all.
        let op = match &caps {
            Some(caps) => json!({ "op": "limits", "handle": handle, "caps": caps }),
            None => json!({ "op": "limits", "handle": handle, "clear": true }),
        };
        apply_ledger(ledger, &self.inner.directory, &op).map_err(directory_refusal)
    }

    fn run_backup(&self, handle: Option<&str>) -> BoxFuture<CommandResult<()>> {
        let inner = self.inner.clone();
        let handle = handle.map(str::to_string);
        Box::pin(async move {
            inner
                .backups_run(handle.as_deref())
                .map(|_| ())
                .map_err(|m| CommandError::new(codes::UNSUPPORTED, m))
        })
    }

    fn restore_user(
        &self,
        handle: &str,
        snapshot: Option<String>,
        use_backup_header: bool,
    ) -> BoxFuture<CommandResult<Value>> {
        let inner = self.inner.clone();
        let handle = handle.to_string();
        Box::pin(async move { inner.restore_in_process(handle, snapshot, use_backup_header).await })
    }
}

fn no_ledger() -> CommandError {
    CommandError::new(
        codes::UNSUPPORTED,
        "use of the shared models is not being counted: the usage ledger could not be opened \
         when the server started",
    )
}
