//! The backup and restore verbs, and what the backup coordinator sees of the
//! people.

use super::*;

impl Inner {
    /// Forget a removed person's use of the shared models and their own
    /// limits. Best effort: a ledger that cannot be written is said once at
    /// the next flush.
    pub(super) fn forget_use(&self, user: &UserId) {
        if let Some(ledger) = &self.ledger {
            let _ = ledger.forget(user);
        }
    }

    /// The person who signs in as `handle`, or a plain sentence.
    pub(super) fn person(&self, handle: &str) -> std::result::Result<UserRecord, String> {
        self.directory
            .by_handle(handle.trim())
            .map_err(io_text)?
            .ok_or_else(|| format!("there is nobody called {}", handle.trim()))
    }

    /// Keep the server's backup key in the system vault, once the
    /// administrator has typed back the end of its code.
    pub(super) fn backup_key_set(
        &self,
        code: &str,
        tail: &str,
    ) -> std::result::Result<Value, String> {
        let system = self.system().ok_or(NO_SYSTEM_VAULT)?;
        if !system.vault.is_unlocked() {
            return Err("the system vault is locked: run `jatayu admin unlock` first".into());
        }
        if system.vault.server_backup_key().map_err(io_text)?.is_some() {
            return Err(crate::admin_backups::already_has_a_key().into());
        }
        let key = ServerBackupKey::from_code(code).map_err(io_text)?;
        system.vault.set_server_backup_key(&key, tail).map_err(io_text)?;
        // Everybody running learns they now have a key to be backed up under,
        // and the coordinator looks at once.
        self.refresh_server_backup();
        if let Some(coordinator) = self.coordinator.get() {
            coordinator.wake();
        }
        Ok(json!({}))
    }

    /// The server's backup code again, for somebody who proves they know the
    /// system vault's passphrase.
    pub(super) async fn backup_key_show(
        self: &Arc<Self>,
        passphrase: String,
    ) -> std::result::Result<Value, String> {
        let system = self.system().cloned().ok_or(NO_SYSTEM_VAULT)?;
        tokio::task::spawn_blocking(move || -> std::result::Result<Value, String> {
            // The passphrase is checked, whatever else is true: a code is not
            // shown to somebody who only reached the socket.
            system.export_key(&passphrase).map_err(io_text)?;
            if !system.vault.is_unlocked() {
                return Err("the system vault is locked: run `jatayu admin unlock` first".into());
            }
            let key = system
                .vault
                .server_backup_key()
                .map_err(io_text)?
                .ok_or("this server has no backup key yet: `jatayu admin backup-key init`")?;
            Ok(json!({ "code": key.to_code().display() }))
        })
        .await
        .map_err(|e| e.to_string())?
    }

    /// Say where everybody's backups go, how often and how many are kept, in
    /// the system vault, switch them on, and have the coordinator look at
    /// once. What is left out stays as it was.
    pub(super) fn backup_destination_set(
        &self,
        choice: BackupChoice,
    ) -> std::result::Result<Value, String> {
        let system = self.system().ok_or(NO_SYSTEM_VAULT)?;
        if !system.vault.is_unlocked() {
            return Err("the system vault is locked: run `jatayu admin unlock` first".into());
        }
        let given =
            |value: Option<String>| value.map(|v| v.trim().to_string()).filter(|v| !v.is_empty());
        let keys = match (given(choice.access_key_id), given(choice.secret_access_key)) {
            (Some(access_key_id), Some(secret_access_key)) => {
                Some(S3Keys { access_key_id, secret_access_key })
            }
            (None, None) => None,
            _ => return Err("both the access key id and the secret are needed".into()),
        };
        let options = LocationOptions {
            region: given(choice.region),
            endpoint: given(choice.endpoint),
            profile: given(choice.profile),
            credentials_file: given(choice.credentials_file),
        };
        let current = system.vault.backup_settings().map_err(io_text)?;
        let destination =
            server_destination(&choice.to, &options, keys.is_some(), current.destination.as_ref())?;
        destination
            .check_apart(&[(
                "the server’s own folder, which is the disk being backed up",
                self.layout.root(),
            )])
            .map_err(io_text)?;
        let label = destination.label();
        let settings = BackupSettings {
            enabled: true,
            destination: Some(destination),
            every_hours: choice.every_hours.unwrap_or(current.every_hours),
            keep: choice.keep.unwrap_or(current.keep),
            include_config: current.include_config,
        };
        system.vault.save_backup_settings(&settings).map_err(io_text)?;
        if let Some(keys) = &keys {
            system.vault.set_backup_s3_keys(Some(keys)).map_err(io_text)?;
        }
        system.vault.flush().map_err(io_text)?;
        // Everybody running is told where their copies go now, and the
        // coordinator looks at once.
        self.refresh_server_backup();
        if let Some(coordinator) = self.coordinator.get() {
            coordinator.wake();
        }
        Ok(json!({ "destination": label }))
    }

    /// Where backups go, whether they can be made, and how each person's last
    /// one went.
    pub(super) fn backups_status(&self) -> std::result::Result<Value, String> {
        let mut answer =
            crate::admin_backups::status_json(&self.layout, &self.directory).map_err(io_text)?;
        if let Some(system) = self.system() {
            let open = system.vault.is_unlocked();
            answer["systemVault"] = json!(if open { "unlocked" } else { "locked" });
            if open {
                if let Ok(settings) = system.vault.backup_settings()
                    && let Some(destination) = &settings.destination
                {
                    answer["destination"] = json!(destination.label());
                    answer["enabled"] = json!(settings.enabled);
                    answer["everyHours"] = json!(settings.every_hours);
                    answer["keep"] = json!(settings.keep);
                }
                answer["keySet"] = json!(matches!(system.vault.server_backup_key(), Ok(Some(_))));
            }
        }
        if let Some(why) = self.coordinator.get().and_then(CoordinatorHandle::blocked) {
            answer["blocked"] = json!(why);
        }
        Ok(answer)
    }

    /// Ask the coordinator to back up `handle` -- or everybody who has joined
    /// -- as soon as it is their turn.
    pub(super) fn backups_run(&self, handle: Option<&str>) -> std::result::Result<Value, String> {
        let coordinator = self.coordinator.get().ok_or(NO_SYSTEM_VAULT)?;
        let targets: Vec<UserId> = match handle {
            Some(handle) => {
                let id = self.person(handle)?.id;
                // A copy taken while the folder is being swapped would be half
                // old, half new: say why it is refused rather than "no such
                // person".
                if self.is_restoring(&id) {
                    return Err(format!(
                        "{handle} is being restored from a backup right now; \
                         back them up once that has finished"
                    ));
                }
                vec![id]
            }
            // Everybody who has joined, switched off or not (their data is
            // still the server's to keep), except those mid-restore.
            None => self
                .directory
                .list()
                .map_err(io_text)?
                .into_iter()
                .filter(|r| !matches!(r.state, UserState::Invited { .. }))
                .filter(|r| !self.is_restoring(&r.id))
                .map(|r| r.id)
                .collect(),
        };
        let mut started = 0u64;
        for id in &targets {
            coordinator.run_now(id).map_err(|e| e.to_string())?;
            started += 1;
        }
        Ok(json!({ "started": started }))
    }

    /// Take `handle` off the server for a restore: their runtime wound down
    /// and their vault let go, and nobody let back in until it is over.
    pub(super) async fn restore_begin(
        self: &Arc<Self>,
        handle: &str,
    ) -> std::result::Result<Value, String> {
        let record = self.person(handle)?;
        // Released if this future is dropped while winding them down: the
        // caller that never learns it began would never end it either.
        let hold = RestoreHold::take(&self.restoring, record.id);
        self.retire(&record.id).await;
        // Begun: `restore_end` lets them back in, or the hold lapses.
        hold.keep();
        Ok(json!({ "id": record.id.to_string() }))
    }

    /// The restore is over, or was given up: let them back in.
    pub(super) fn restore_end(&self, handle: &str) -> std::result::Result<Value, String> {
        let record = self.person(handle)?;
        self.restoring.lock().unwrap_or_else(|e| e.into_inner()).remove(&record.id);
        Ok(json!({}))
    }

    /// A test restart notice to `handle`, over whatever they and the
    /// administrator have set up.
    pub(super) async fn wake_test(&self, handle: &str) -> std::result::Result<Value, String> {
        let record = self.person(handle)?;
        let notifier = self.host.get().and_then(Weak::upgrade).and_then(|h| h.notifier()).ok_or(
            "restart notices are not set up: the administrator's settings are notify.json in \
             the server's directory",
        )?;
        let outcomes = notifier.wake(&record.id, WakeKind::Test).await;
        Ok(json!({ "outcomes": outcomes }))
    }

    /// Put `handle`'s newest copy back in place of their vault, in this
    /// process: for the administrator's page. The route has taken their
    /// runtime out of the host already; this lets go of what still holds the
    /// folder, keeps them out, and swaps the folders.
    pub(super) async fn restore_in_process(
        self: Arc<Self>,
        handle: String,
        snapshot: Option<String>,
        use_backup_header: bool,
    ) -> CommandResult<Value> {
        let invalid = |m: String| CommandError::new(codes::INVALID, m);
        let record = self.person(&handle).map_err(|m| CommandError::new(codes::NOT_FOUND, m))?;
        let system = self.system().cloned().ok_or_else(|| invalid(NO_SYSTEM_VAULT.into()))?;
        let (destination, s3_keys, key) = {
            let system = system.clone();
            tokio::task::spawn_blocking(move || -> CommandResult<_> {
                if !system.vault.is_unlocked() {
                    return Err(CommandError::new(
                        codes::LOCKED,
                        "The server's own vault is locked. Run `jatayu admin unlock` on the server.",
                    ));
                }
                let destination = system.vault.backup_settings()?.destination.ok_or_else(|| {
                    CommandError::new(codes::INVALID, "no destination for backups is set")
                })?;
                let key = system.vault.server_backup_key()?.ok_or_else(|| {
                    CommandError::new(codes::INVALID, "this server has no backup key yet")
                })?;
                Ok((destination, system.vault.backup_s3_keys()?, key))
            })
            .await
            .map_err(|e| CommandError::new(codes::INTERNAL, e.to_string()))??
        };
        let target = Target::open(
            &under_prefix(&destination, &person_prefix(&record.id.to_string())).map_err(invalid)?,
            s3_keys,
        )
        .map_err(|e| CommandError::new(codes::INVALID, e.message))?;
        let user_key = key.for_user(&record.id);
        let layout = self.layout.user(&record.id);

        // Dropped on every way out, a cancelled request included.
        let hold = RestoreHold::take(&self.restoring, record.id);
        self.retire(&record.id).await;
        let options = RestoreUserOptions { snapshot, use_backup_header };
        let mut result = None;
        for attempt in 0..8 {
            let done = restore_user(&target, &user_key, &layout, options.clone(), None).await;
            // The vault lets go a moment after the runtime does.
            let held = matches!(&done, Err(jatayu_service::backup::BackupError::Refused(why))
                if why.contains("is open"));
            result = Some(done);
            if !held || attempt == 7 {
                break;
            }
            tokio::time::sleep(Duration::from_secs(2)).await;
        }
        drop(hold);
        match result {
            Some(Ok(report)) => Ok(json!({
                "snapshot": report.restore.snapshot,
                "files": report.restore.files,
                "bytes": report.restore.bytes,
                "keptOld": report.kept_old.map(|p| p.display().to_string()),
                "usedBackupHeader": report.used_backup_header,
            })),
            Some(Err(e)) => Err(CommandError::new(codes::INVALID, e.to_string())),
            None => Err(CommandError::new(codes::INTERNAL, "the restore did not run")),
        }
    }
}

// ---- the backup coordinator's view of the people -----------------------------

/// Who the backup coordinator backs up: everybody in the directory who has
/// joined, with where their folders are, and a backup slot for each -- the
/// running person's own when there is one, so a "Back up now" in their app
/// and the coordinator claim the same one.
pub(super) struct PeopleForBackup {
    pub(super) inner: Arc<Inner>,
    /// Slots for people with no runtime yet, the same one every time.
    pub(super) slots: Mutex<HashMap<UserId, Arc<BackupSlot>>>,
}

impl BackupPeople for PeopleForBackup {
    fn people(&self) -> Vec<BackupPerson> {
        self.inner
            .directory
            .list()
            .unwrap_or_default()
            .into_iter()
            // Somebody invited and never joined has no vault to copy.
            .filter(|r| !matches!(r.state, UserState::Invited { .. }))
            // Not while their vault folder is being swapped for a restore: a
            // copy taken now would be half old, half new. A forced run for
            // them finds no such person and says so, as for anybody unknown.
            .filter(|r| !self.inner.is_restoring(&r.id))
            .map(|r| BackupPerson {
                layout: self.inner.layout.user(&r.id),
                // Somebody switched off is backed up too: their data is still
                // the server's to keep. Everybody who passed the filter above
                // has joined.
                active: r.has_joined(),
                id: r.id,
                handle: r.handle,
                display_name: r.display_name,
                is_admin: r.is_admin,
            })
            .collect()
    }

    fn slot(&self, id: &UserId) -> Arc<BackupSlot> {
        if let Some(host) = self.inner.host.get().and_then(Weak::upgrade)
            && let Some(rt) = host.resolve(id)
        {
            return rt.backup_slot();
        }
        self.slots.lock().unwrap_or_else(|e| e.into_inner()).entry(*id).or_default().clone()
    }

    fn status_file(&self) -> PathBuf {
        self.inner.layout.backup_status_file()
    }
}
