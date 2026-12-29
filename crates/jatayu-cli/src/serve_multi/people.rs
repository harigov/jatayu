//! A person's lifecycle: joining, their runtime opened and wound down, the
//! system vault and what is shared from it.

use super::*;

impl UserBackend for MultiBackend {
    fn by_handle(&self, handle: &str) -> Option<UserEntry> {
        self.inner.directory.by_handle(handle).ok().flatten().map(entry)
    }

    fn by_id(&self, id: &UserId) -> Option<UserEntry> {
        self.inner.directory.by_id(id).ok().flatten().map(entry)
    }

    fn list(&self) -> Vec<UserEntry> {
        self.inner.directory.list().map(|l| l.into_iter().map(entry).collect()).unwrap_or_default()
    }

    fn enroll(
        &self,
        code: &str,
        password: &str,
        timezone: Option<&str>,
    ) -> BoxFuture<CommandResult<(UserId, String)>> {
        let inner = self.inner.clone();
        let (code, password, timezone) =
            (code.to_string(), password.to_string(), timezone.map(str::to_string));
        Box::pin(async move {
            // Argon2 and a database being made: off the async threads.
            tokio::task::spawn_blocking(move || {
                inner.enroll_blocking(&code, &password, timezone.as_deref())
            })
            .await
            .map_err(|e| CommandError::new(codes::INTERNAL, e.to_string()))?
        })
    }

    fn runtime(&self, user: &UserId) -> BoxFuture<CommandResult<Arc<UserRuntime>>> {
        let inner = self.inner.clone();
        let user = *user;
        Box::pin(async move { inner.runtime_of(user).await })
    }

    fn admin(&self) -> Option<Arc<dyn UserAdmin>> {
        Some(Arc::new(MultiAdmin { inner: self.inner.clone() }))
    }

    fn contact(&self, id: &UserId) -> Option<Contact> {
        self.inner.directory.contact_of(id).ok()
    }

    fn set_contact(&self, id: &UserId, contact: Contact) -> CommandResult<()> {
        Ok(self.inner.directory.set_contact(id, contact)?)
    }
}

impl Inner {
    /// Somebody joining: spend their invitation, make their vault under the
    /// password they chose, give them a recovery code, and record who they
    /// are. The vault's key exists from this moment and only under their
    /// password -- the server sees the password for as long as this call
    /// lasts and keeps nothing of it.
    pub(super) fn enroll_blocking(
        &self,
        code: &str,
        password: &str,
        timezone: Option<&str>,
    ) -> CommandResult<(UserId, String)> {
        jatayu_vault::validate_password(password)?;
        let Some(record) = self.directory.redeem(code)? else {
            return Err(CommandError::new(
                codes::FORBIDDEN,
                "that invitation is not valid, or has run out",
            ));
        };
        // One joining per person at a time: `redeem` does not spend the code,
        // so a retry while the first call is still working would otherwise
        // delete the vault the first is making.
        if !self.enrolling.lock().unwrap_or_else(|e| e.into_inner()).insert(record.id) {
            return Err(CommandError::new(
                codes::BUSY,
                "that invitation is being used right now; try again in a minute",
            ));
        }
        let _turn = Enrolling { set: &self.enrolling, user: record.id };
        // Looked at again now that the place is ours: a joining that finished
        // between `redeem` and here has spent the code.
        if !matches!(
            self.directory.by_id(&record.id)?.map(|r| r.state),
            Some(UserState::Invited { .. })
        ) {
            return Err(CommandError::new(
                codes::FORBIDDEN,
                "that invitation is not valid, or has run out",
            ));
        }
        let layout = self.layout.user(&record.id);
        // Never through a link: an adopted vault is a link to somebody's data
        // kept elsewhere, and is not this joining's to clear away.
        if std::fs::symlink_metadata(&layout.vault).is_ok_and(|m| m.file_type().is_symlink()) {
            return Err(CommandError::new(
                codes::CONFLICT,
                "that person's vault is a link to a vault kept elsewhere; it cannot be joined over",
            ));
        }
        // Whatever a joining that failed before it finished left -- a whole
        // vault, or only its empty folder if the server stopped part way:
        // the person was never activated, so it holds nothing of theirs.
        if std::fs::symlink_metadata(&layout.vault).is_ok_and(|m| m.is_dir()) {
            std::fs::remove_dir_all(&layout.vault).map_err(|e| {
                CommandError::new(codes::IO, format!("{}: {e}", layout.vault.display()))
            })?;
        }
        // Nothing is there now, so whatever is there after this call made it
        // -- the only thing the error path below removes.
        if std::fs::symlink_metadata(&layout.vault).is_ok() {
            return Err(CommandError::new(
                codes::CONFLICT,
                "something other than a vault is where this person's vault goes",
            ));
        }
        let layout = match self.layout.user_dirs(&record.id) {
            Ok(layout) => layout,
            Err(e) => {
                // Its folders are made one after another; one that failed
                // leaves the vault's behind, for the next try to clear.
                let _ = std::fs::remove_dir_all(&layout.vault);
                return Err(e.into());
            }
        };

        let (backend, settings) = new_vault_backend(&record.id);
        let made = (|| -> Result<String> {
            let vault = jatayu_vault::create(
                &layout.vault,
                VaultConfig {
                    name: record.display_name.clone(),
                    backend,
                    settings,
                    password: Some(password.to_string()),
                    // The default sits inside the ceiling a server enforces.
                    kdf: KdfParams::default(),
                    auto_lock_seconds: 15 * 60,
                    forget_key_seconds: 0,
                },
            )?;
            // A vault with no journal is a dead end; give it one.
            vault.save_journal(&Journal::new("Journal"))?;
            vault.save_first_settings()?;
            // Their days are theirs, not the server's: the zone of the device
            // they joined from. Best effort -- the setting can be changed.
            if let Some(zone) = timezone.filter(|z| usable_zone(z)) {
                let zone = zone.to_string();
                let _ = vault.update_agent_settings(move |settings| {
                    settings.timezone = Some(zone);
                    Ok(())
                });
            }
            let recovery = vault.set_recovery(password)?;
            let shown = recovery.display();
            let vault_id = vault
                .vault_id()
                .ok_or_else(|| Error::Invalid("the new vault has no identity".into()))?;
            let _ = vault.flush();
            vault.lock();
            drop(vault);
            self.directory.activate(&record.id, vault_id)?;
            Ok(shown)
        })();
        match made {
            Ok(shown) => Ok((record.id, shown)),
            Err(e) => {
                // Not left behind: the invitation is still good, and the
                // next try starts from nothing. Only what this call made --
                // the place was empty and this call held it.
                let _ = std::fs::remove_dir_all(&layout.vault);
                Err(e.into())
            }
        }
    }

    /// `user`'s runtime, built the first time it is asked for.
    pub(super) async fn runtime_of(
        self: Arc<Self>,
        user: UserId,
    ) -> CommandResult<Arc<UserRuntime>> {
        if self.stopping.load(Ordering::SeqCst) {
            return Err(CommandError::new(codes::BUSY, "The server is stopping."));
        }
        // Before the checks below, so a change made after them shows.
        let epoch = self.epoch_of(&user);
        if self.is_restoring(&user) {
            return Err(CommandError::new(
                codes::BUSY,
                "Your data is being put back from a backup. Try again in a few minutes.",
            ));
        }
        let record = self
            .directory
            .by_id(&user)?
            .filter(|r| matches!(r.state, UserState::Active))
            .ok_or_else(|| CommandError::new(codes::FORBIDDEN, "that person cannot sign in"))?;
        let cell = {
            let mut cells = self.cells.lock().unwrap_or_else(|e| e.into_inner());
            // A cached runtime whose stop signal is set was wound down (a
            // request cancelled part way through `retire` can leave it so):
            // serving it would lock the person out until a restart. Drop it
            // and open afresh.
            if cells.get(&user).and_then(|c| c.get()).is_some_and(|rt| *rt.stop.borrow()) {
                cells.remove(&user);
            }
            cells.entry(user).or_default().clone()
        };
        let me = self.clone();
        let runtime = cell
            .get_or_try_init(|| async move { me.open_runtime(user, record.handle, epoch).await })
            .await?;
        Ok(runtime.clone())
    }

    /// Open `user`'s vault where it lives -- locked -- and bring their
    /// service up.
    async fn open_runtime(
        self: Arc<Self>,
        user: UserId,
        handle: String,
        epoch: u64,
    ) -> CommandResult<Arc<UserRuntime>> {
        let layout = self.layout.user(&user);
        let vault = {
            let layout = layout.clone();
            let this = self.clone();
            tokio::task::spawn_blocking(move || -> Result<Vault> {
                // Their folders, and their scratch: memory-backed,
                // owner-only, emptied at lock by the service that uses it.
                this.layout.user_dirs(&user)?;
                if !jatayu_vault::exists(&layout.vault) {
                    return Err(Error::NoVault(layout.vault));
                }
                jatayu_vault::open(&layout.vault)
            })
            .await
            .map_err(|e| CommandError::new(codes::INTERNAL, e.to_string()))??
        };

        let service = Arc::new(Service::new());
        // Before the vault is handed over: `Service::set` tells the vault
        // where its files go and whose models fill the slots it left.
        service.set_user(user);
        service.set_layout(layout);
        if let Some(system) = self.system() {
            service.set_shared_models(Some(self.shared_models_for(system, user)));
        }
        // The household's Google and Microsoft registrations, for a sign-in
        // that did not bring its own. Read when asked, so a registration the
        // administrator adds later is used at once; nothing while the system
        // vault is shut.
        let weak = Arc::downgrade(&self);
        service.set_household_sign_in(Arc::new(move |provider| {
            let inner = weak.upgrade()?;
            let system = inner.system()?;
            if !system.vault.is_unlocked() {
                return None;
            }
            system.vault.sign_in_registrations().ok()?.get(provider).cloned()
        }));
        service.set_oauth_redirect(
            self.oauth_redirect.lock().unwrap_or_else(|e| e.into_inner()).clone(),
        );
        service.set_server_backup(self.server_backup_for(&user));
        let _ = service.set(vault);

        let rt = UserRuntime::new(user, handle, service.clone());
        // Web access and MCP each tell their part of this person's event
        // fan-out what happened to them -- a lock ends their browser
        // sessions, an unlock tells their open streams.
        for source in self.sink_sources.lock().unwrap_or_else(|e| e.into_inner()).iter() {
            rt.add_sink(source(&user));
        }
        // Taking its place among the live ones is one step with the check that
        // nothing wound this person down, or the server up for stopping, while
        // their vault was opening: `retire` and `shut_down_all` look at this
        // list after changing what they change, so they find what is pushed
        // here or this finds that they came.
        let mut live = self.live.lock().unwrap_or_else(|e| e.into_inner());
        if self.stopping.load(Ordering::SeqCst) || self.epoch_of(&user) != epoch {
            drop(live);
            rt.stop_now();
            if let Some(vault) = rt.service.get() {
                jatayu_service::activity::keep_before_lock(&rt.service, &vault).await;
                let _ = vault.flush();
                vault.lock();
                rt.service.locked().await;
            }
            return Err(CommandError::new(
                codes::BUSY,
                "That person was switched off, or the server began stopping, while their data opened.",
            ));
        }
        let brought = bring_up(service, rt.event_sink());
        live.push(Live { rt: rt.clone(), brought });
        if let Some(host) = self.host.get().and_then(Weak::upgrade) {
            host.insert(rt.clone());
        }
        drop(live);
        Ok(rt)
    }

    /// The server's own vault, once it exists.
    pub(super) fn system(&self) -> Option<&Arc<SystemVault>> {
        self.system.get()
    }

    /// Keep a task that runs beside the listeners, to be waited for when the
    /// server stops.
    pub(super) fn keep_running(&self, task: tokio::task::JoinHandle<()>) {
        self.background.lock().unwrap_or_else(|e| e.into_inner()).push(task);
    }

    /// Start the backups: the coordinator that backs up everybody, and the
    /// server's own. When there is a system vault at start, or once the page
    /// makes one; a second call finds them running and does nothing.
    pub(super) fn start_backups(self: &Arc<Self>) {
        let Some(system) = self.system().cloned() else { return };
        if self.coordinator.get().is_some() {
            return;
        }
        let people = Arc::new(PeopleForBackup { inner: self.clone(), slots: Mutex::default() });
        let (handle, task) = Coordinator::spawn(
            people,
            system.vault.clone(),
            jatayu_vault::registry(),
            self.stop_rx.clone(),
        );
        if self.coordinator.set(handle).is_err() {
            task.abort();
            return;
        }
        self.keep_running(task);
        self.keep_running(crate::admin_backups::spawn_system_backup(
            self.layout.clone(),
            system,
            self.stop_rx.clone(),
        ));
    }

    /// The setup code, while one is waiting to be used.
    pub(super) fn setup_code(&self) -> Option<String> {
        self.setup_code.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// The address devices dial, with the port: the saved public address, or
    /// the one this server listens on.
    pub(super) fn link_address(&self) -> String {
        if let Some(address) = self.proxied_address() {
            return crate::server_settings::with_port(&address, 443);
        }
        let saved = self.settings.read().unwrap_or_else(|e| e.into_inner()).public_address.clone();
        match saved {
            Some(address) => crate::server_settings::with_port(&address, self.listen.port()),
            None => jatayu_server::addresses::link_host(self.listen),
        }
    }

    /// The saved public address when a reverse proxy answers at it: the
    /// server has no certificate of its own and the address names no port,
    /// so it is https, on https's own port.
    fn proxied_address(&self) -> Option<String> {
        if !self.no_tls {
            return None;
        }
        let saved = self.settings.read().unwrap_or_else(|e| e.into_inner()).public_address.clone();
        saved.filter(|a| crate::server_settings::with_port(a, 443) != *a)
    }

    /// Where the administrator's page is, for the log.
    pub(super) fn page_address(&self) -> String {
        if let Some(address) = self.proxied_address() {
            return format!("https://{address}/");
        }
        format!("{}://{}/", if self.no_tls { "http" } else { "https" }, self.link_address())
    }

    /// Make the system vault, from the page: the code is checked in constant
    /// time, ignoring case, dashes and spaces; it is used up on success.
    pub(super) fn create_system_vault_blocking(
        self: &Arc<Self>,
        code: &str,
        passphrase: &str,
    ) -> CommandResult<()> {
        if self.system().is_some() {
            return Err(CommandError::new(
                codes::CONFLICT,
                "this server already has an administrator",
            ));
        }
        // The code is taken while it is checked, so a second setup asked at
        // the same moment finds none rather than making a second vault; it
        // is put back if this one fails.
        let taken = {
            let mut pending = self.setup_code.lock().unwrap_or_else(|e| e.into_inner());
            let Some(expected) = pending.as_deref() else {
                return Err(CommandError::new(
                    codes::INVALID,
                    "this server is not waiting for a setup code; restart it to get a new one",
                ));
            };
            if !jatayu_server::auth::constant_time_eq(
                &normalise_code(code),
                &normalise_code(expected),
            ) {
                return Err(CommandError::new(codes::FORBIDDEN, "that is not the setup code"));
            }
            pending.take()
        };
        let put_back =
            || *self.setup_code.lock().unwrap_or_else(|e| e.into_inner()) = taken.clone();
        let system = match SystemVault::create(&self.layout, passphrase) {
            Ok(system) => Arc::new(system),
            Err(e) => {
                put_back();
                return Err(e.into());
            }
        };
        if self.system.set(system.clone()).is_err() {
            return Err(CommandError::new(
                codes::CONFLICT,
                "this server already has an administrator",
            ));
        }
        // People already running (invited from the command line first) get
        // the shared models now, not at their next sign-in.
        for one in self.live.lock().unwrap_or_else(|e| e.into_inner()).iter() {
            one.rt.service.set_shared_models(Some(self.shared_models_for(&system, one.rt.id)));
        }
        self.start_backups();
        Ok(())
    }

    /// Whether `passphrase` opens the system vault. A shut vault is opened by
    /// it (and the coordinator told); an open one is left as it is.
    pub(super) fn prove_passphrase_blocking(&self, passphrase: &str) -> CommandResult<bool> {
        let system = self.system().ok_or_else(|| invalid(NO_SYSTEM_VAULT))?;
        let was_locked = !system.vault.is_unlocked();
        let proved = if was_locked {
            system.unlock(passphrase)
        } else {
            system.export_key(passphrase).map(|_| ())
        };
        match proved {
            Ok(()) => Ok(was_locked),
            Err(Error::BadPassword) => {
                Err(CommandError::new("unauthorized", "that is not the administrator's passphrase"))
            }
            Err(e) => Err(e.into()),
        }
    }

    /// Where `user`'s backups go, from the server's own settings: the one
    /// destination, under a prefix of their own, their contents sealed under
    /// their own key as ever. `None` while the system vault is locked or
    /// names no destination.
    fn server_backup_for(&self, user: &UserId) -> Option<ServerBackup> {
        let system = self.system()?;
        if !system.vault.is_unlocked() {
            return None;
        }
        let settings = system.vault.backup_settings().ok()?;
        settings.destination.as_ref()?;
        // Their copies are sealed under a key made from the server's and
        // their id, so a person who is away -- their vault shut -- is still
        // backed up. With the server's key not made yet there is none, and
        // the person's pane says so.
        let keys =
            system.vault.server_backup_key().ok().flatten().map(|key| Arc::new(key.for_user(user)));
        Some(ServerBackup {
            settings,
            prefix: person_prefix(&user.to_string()),
            keys,
            // Names their copies in a bucket reached with a stored key.
            s3_keys: system.vault.backup_s3_keys().ok().flatten(),
            observer: None,
        })
    }

    /// The server's models as `user` may use them: the system vault's door,
    /// with their month counted and capped when the ledger is there.
    fn shared_models_for(&self, system: &SystemVault, user: UserId) -> Arc<dyn SharedModels> {
        let server: Arc<dyn SharedModels> = system.vault.clone();
        match &self.ledger {
            Some(ledger) => {
                let sink: Arc<dyn UsageSink> = ledger.clone();
                Arc::new(MeteredModels::new(server, sink, user))
            }
            None => server,
        }
    }

    /// How many times `user`'s runtime has been wound down.
    pub(super) fn epoch_of(&self, user: &UserId) -> u64 {
        self.epochs.lock().unwrap_or_else(|e| e.into_inner()).get(user).copied().unwrap_or(0)
    }

    /// Whether `user` is being kept out for a restore. A hold the command
    /// never ended lapses on its own.
    pub(super) fn is_restoring(&self, user: &UserId) -> bool {
        let mut held = self.restoring.lock().unwrap_or_else(|e| e.into_inner());
        match held.get(user) {
            Some(since) if since.elapsed() < RESTORE_HOLD => true,
            Some(_) => {
                held.remove(user);
                false
            }
            None => false,
        }
    }

    /// Hand every running person the server's backup settings again -- the
    /// system vault was just unlocked.
    pub(super) fn refresh_server_backup(&self) {
        let live = self.live.lock().unwrap_or_else(|e| e.into_inner());
        for one in live.iter() {
            one.rt.service.set_server_backup(self.server_backup_for(&one.rt.id));
        }
    }

    /// A listener started: give it a say in everybody's events, those up
    /// already and those to come.
    pub(super) fn add_sink_source(&self, source: SinkSource) {
        for one in self.live.lock().unwrap_or_else(|e| e.into_inner()).iter() {
            one.rt.add_sink(source(&one.rt.id));
        }
        self.sink_sources.lock().unwrap_or_else(|e| e.into_inner()).push(source);
    }

    pub(super) fn set_oauth_redirect(&self, redirect: String) {
        *self.oauth_redirect.lock().unwrap_or_else(|e| e.into_inner()) = Some(redirect.clone());
        let live = self.live.lock().unwrap_or_else(|e| e.into_inner());
        for one in live.iter() {
            one.rt.service.set_oauth_redirect(Some(redirect.clone()));
        }
    }

    /// Switch one person's runtime off: out of the host, their scheduler
    /// stopped, their vault flushed and locked. Used when they are disabled,
    /// removed or restored. Their devices are not touched: a disable or a
    /// removal revokes them first (the route, the registry, `apply`), and a
    /// restore leaves a person who stays who they are signed in.
    pub(super) async fn retire(&self, user: &UserId) {
        // First, so a vault opening right now sees it and drops itself.
        *self.epochs.lock().unwrap_or_else(|e| e.into_inner()).entry(*user).or_insert(0) += 1;
        self.cells.lock().unwrap_or_else(|e| e.into_inner()).remove(user);
        let one = {
            let mut live = self.live.lock().unwrap_or_else(|e| e.into_inner());
            let at = live.iter().position(|l| l.rt.id == *user);
            at.map(|i| live.swap_remove(i))
        };
        // After the list, which an opening runtime joins together with the
        // host: what was pushed is out of the host here too.
        if let Some(host) = self.host.get().and_then(Weak::upgrade) {
            let _ = host.retire(user);
        }
        let Some(Live { rt, brought }) = one else { return };
        let _ = brought.stop.send(true);
        let mut scheduling = brought.scheduling;
        if tokio::time::timeout(RETIRE_GRACE, &mut scheduling).await.is_err() {
            scheduling.abort();
        }
        brought.working.abort();
        brought.supervisor.stop_all().await;
        rt.stop_now();
        if let Some(vault) = rt.service.get() {
            jatayu_service::activity::keep_before_lock(&rt.service, &vault).await;
            let _ = vault.flush();
            vault.lock();
            // What a lock must also do: close their web sessions, and drop
            // the in-memory credentials and plaintext the service holds.
            rt.service.locked().await;
        }
    }

    /// The server is stopping: every person's scheduler waited on (a second
    /// Ctrl-C says they meant it), jobs left for the next unlock to requeue,
    /// supervised tasks stopped, vaults flushed and locked.
    pub(super) async fn shut_down_all(&self) {
        // Before the list is taken: a runtime opened after this is refused,
        // and one opened before is in the list.
        self.stopping.store(true, Ordering::SeqCst);
        let mut lives: Vec<Live> =
            std::mem::take(&mut *self.live.lock().unwrap_or_else(|e| e.into_inner()));
        for one in &lives {
            let _ = one.brought.stop.send(true);
        }
        if lives.iter().any(|l| !l.brought.scheduling.is_finished()) {
            println!("Waiting for Jatayu to finish what it was doing…");
        }
        let waiting = async {
            for one in lives.iter_mut() {
                let _ = (&mut one.brought.scheduling).await;
            }
        };
        tokio::select! {
            _ = waiting => {}
            _ = tokio::signal::ctrl_c() => {
                println!("Stopping anyway. A run in flight will not be written down.");
            }
        }
        for one in &lives {
            // A background job is not waited for: the worker's sweep puts one
            // left `Running` back in the queue the next time its vault opens.
            one.brought.working.abort();
            one.brought.supervisor.stop_all().await;
            one.rt.stop_now();
        }
        for one in &lives {
            if let Some(vault) = one.rt.service.get() {
                jatayu_service::activity::keep_before_lock(&one.rt.service, &vault).await;
                let _ = vault.flush();
                vault.lock();
                one.rt.service.locked().await;
            }
        }
    }

    /// Unlock the system vault with the administrator's passphrase.
    pub(super) async fn unlock_system(
        self: &Arc<Self>,
        passphrase: String,
    ) -> std::result::Result<Value, String> {
        let Some(system) = self.system().cloned() else {
            return Err(NO_SYSTEM_VAULT.into());
        };
        tokio::task::spawn_blocking(move || system.unlock(&passphrase))
            .await
            .map_err(|e| e.to_string())?
            .map_err(|e| e.to_string())?;
        self.refresh_server_backup();
        if let Some(coordinator) = self.coordinator.get() {
            coordinator.wake();
        }
        Ok(json!({}))
    }
}
