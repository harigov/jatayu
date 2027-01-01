//! `jatayu serve --multi-user`: one process holding several people's vaults,
//! each sealed under its own key.
//!
//! What differs from `jatayu serve` on one vault, and why:
//!
//! - **Nothing is opened at start.** No vault is open until its person signs
//!   in, and every restart leaves every vault locked. The server holds no key
//!   that could open anybody's vault by itself: a person's own device sends
//!   its half back after a restart (see `jatayu_server::host`).
//! - **A person is a [`UserRuntime`]**, built the first time somebody asks for
//!   it: their vault opened at their own folder, a `Service` of their own with
//!   the server's shared models behind the slots they left unset, and the
//!   same scheduler, jobs and mail supervisor a personal server runs
//!   ([`crate::serve::bring_up`]).
//! - **The system vault** is the server's own: the administrator's model
//!   settings and keys, the backup destination. It opens at boot from a
//!   machine credential when systemd hands one over, otherwise when the
//!   administrator runs `jatayu admin unlock`. Until then people sign in and
//!   work; only what needs the shared things waits.
//! - **The administrator's commands** (`jatayu users ...`, `jatayu admin
//!   ...`) arrive on a local socket, owner-only and checked by the peer's
//!   credentials, because the server owns the directory of people and the
//!   device list while it runs. They carry names and states, never anything
//!   from a vault.
//! - **The shared models are metered.** What a person is handed from the
//!   system vault comes through [`MeteredModels`], which refuses a person
//!   whose month is used up and records counts -- never a prompt -- in the
//!   usage ledger the administrator sets limits on.
//! - **Everybody is backed up, locked or not,** by the coordinator in
//!   `jatayu_service::backup::server`, sealed under the server's backup key;
//!   the server's own state goes to its own folder of the destination
//!   (`admin_backups`).
//! - **The engines run in a process of their own** (`jatayu __infer`), so a
//!   native library aborting takes that child down and not this process,
//!   which holds every unlocked key. See `jatayu_service::infer`.
//! - **Somebody still locked after a restart is told so,** by a notice that
//!   carries no content: a fixed sentence and the server's name
//!   (`jatayu_server::wake`).

mod admin;
mod backup;
mod control;
mod notice;
mod people;

#[cfg(test)]
use admin::directory_refusal;
use admin::{MultiAdmin, invalid};
use backup::PeopleForBackup;
use control::serve_control;
use notice::SmtpRelay;
#[cfg(test)]
use notice::relay_message;

use crate::args::{Cli, Command};
use crate::mcp_pipe::{command_error, mcp_address};
use crate::serve::bring_up;
use crate::users::{
    apply, apply_ledger, control_socket, ensure_layout, server_layout, text, tls_fingerprint,
};
use jatayu_core::backup::{BackupSettings, S3Keys};
use jatayu_core::crypto::KdfParams;
use jatayu_core::host::{HostMode, set_host_mode};
use jatayu_core::id::UserId;
use jatayu_core::llm::SharedModels;
use jatayu_core::server_backup::ServerBackupKey;
use jatayu_core::usage::UsageSink;
use jatayu_core::{Error, Journal, Result, Vault, VaultConfig};
use jatayu_server::Registry;
use jatayu_server::admin::wire::{BackupChoice, BackupKeyInfo, ServerSettings, ServerSettingsView};
use jatayu_server::admin::wire::{UsageLine, UsageReport};
use jatayu_server::admin::{Invited, Person, PersonDetail, PersonState, UserAdmin};
use jatayu_server::host::{Host, UserBackend, UserEntry, UserRuntime};
use jatayu_server::wake::{EmailChannel, EmailConfig, Notifier, WakeConfig, WakeKind};
use jatayu_service::Service;
use jatayu_service::backup::keyless::person_prefix;
use jatayu_service::backup::restore::{RestoreUserOptions, restore_user};
use jatayu_service::backup::server::{BackupPeople, BackupPerson, Coordinator, CoordinatorHandle};
use jatayu_service::backup::{
    BackupSlot, LocationOptions, ServerBackup, server_destination, target::Target, under_prefix,
};
use jatayu_service::error::{CommandError, CommandResult, codes};
use jatayu_service::startup::Background;
use jatayu_vault::layout::ServerLayout;
use jatayu_vault::system::SystemVault;
use jatayu_vault::usage::{MeteredModels, UsageLedger};
use jatayu_vault::users::{Contact, UserDirectory, UserRecord, UserState};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock, RwLock, Weak};
use std::time::{Duration, Instant};

/// What the host's trait returns, spelled out: the same type as
/// `futures::future::BoxFuture<'static, T>` without a dependency for a name.
type BoxFuture<T> = std::pin::Pin<Box<dyn std::future::Future<Output = T> + Send + 'static>>;

/// What clients are told the server is called, in links and on their screens.
pub(crate) const SERVER_NAME: &str = "Jatayu server";

/// How long a person who is switched off may keep the scheduler finishing a
/// run before it is cut off.
const RETIRE_GRACE: Duration = Duration::from_secs(30);

/// How often the usage ledger is written down. A crash loses what was
/// counted since; the counts in memory are what enforces the limits.
const USAGE_FLUSH: Duration = Duration::from_secs(15);

/// How long a person kept out of the server for a restore stays out if the
/// command that began it never says it has finished.
const RESTORE_HOLD: Duration = Duration::from_secs(6 * 3600);

/// How long, at most, the backup coordinator and the server's own backup are
/// waited for when the server stops. A backup in flight is cancelled and
/// nothing is recorded for it.
const BACKUP_STOP_WAIT: Duration = Duration::from_secs(20);

/// Everything `serve --multi-user` takes from the command line.
struct Flags {
    config: jatayu_server::Config,
    mcp: bool,
    mcp_listen: Option<String>,
    web: Option<jatayu_server::web::Assets>,
    /// The page the administrator sets the server up from, and the folder it
    /// was found in. `None`: no page.
    site: Option<(jatayu_server::web::Assets, PathBuf)>,
    /// What the command line says people's devices reach the server by.
    public_address: Option<String>,
    /// The reverse proxies believed about who is calling.
    trusted_proxies: Vec<std::net::IpAddr>,
}

/// `--trusted-proxy`'s addresses. An empty one, as an environment variable set
/// to nothing gives, names nobody.
fn proxy_addresses(given: &[String]) -> Result<Vec<std::net::IpAddr>> {
    given
        .iter()
        .map(|address| address.trim())
        .filter(|address| !address.is_empty())
        .map(|address| {
            address.parse().map_err(|_| {
                Error::Invalid(format!("--trusted-proxy takes IP addresses, not {address}"))
            })
        })
        .collect()
}

/// `jatayu serve --multi-user`, from the parsed command line.
pub(crate) fn serve_from_cli(cli: &Cli) -> Result<()> {
    // First, before anything reads a path or a setting that depends on it:
    // see `jatayu_core::host`.
    set_host_mode(HostMode::MultiUser);
    enable_engines();

    let Command::Serve {
        listen,
        port,
        pair,
        no_remote_unlock,
        no_tls,
        mcp,
        mcp_listen,
        web,
        web_ui,
        keychain,
        site_ui,
        public_address,
        trusted_proxy,
        ..
    } = &cli.command
    else {
        return Err(Error::Invalid("not a serve command".into()));
    };
    if *pair {
        return Err(Error::Invalid(
            "--pair means nothing on a server holding several people: each person joins with \
             `jatayu users add <handle>` and has their own devices"
                .into(),
        ));
    }
    if *keychain {
        return Err(Error::Invalid(
            "--keychain means nothing on a server holding several people: the machine keeps no \
             key that could open anybody's vault"
                .into(),
        ));
    }
    if cli.password.is_some() {
        eprintln!("note: a password is not used here; each person unlocks their own vault.");
    }
    if cli.vault.is_some() {
        eprintln!("note: --vault is not used here; each person's vault is under --root.");
    }

    let layout = server_layout(cli.root.as_deref(), cli.runtime.as_deref())?;
    ensure_layout(&layout)?;
    warn_if_scratch_on_disk(&layout);
    let ip: std::net::IpAddr =
        listen.parse().map_err(|_| Error::Invalid(format!("{listen} is not an address")))?;
    let flags = Flags {
        config: jatayu_server::Config {
            listen: std::net::SocketAddr::new(ip, *port),
            enabled: true,
            allow_remote_unlock: !no_remote_unlock,
            no_tls: *no_tls,
        },
        mcp: *mcp,
        mcp_listen: mcp_listen.clone(),
        // Before anything binds, as `serve` does: a missing interface is a
        // mistake to report, not something to find out from a browser.
        web: if *web { Some(crate::serve::web_assets(web_ui.as_deref())?) } else { None },
        // Likewise: a folder named and missing a page is a mistake to report.
        // None named and none found is a note, not an error: a server with
        // no page is still a server, set up from the command line.
        site: crate::serve::site_assets(site_ui.as_deref())?,
        public_address: match public_address.as_deref().map(str::trim) {
            None | Some("") => None,
            Some(address) => {
                Some(crate::server_settings::check_address(address).map_err(Error::Invalid)?)
            }
        },
        trusted_proxies: proxy_addresses(trusted_proxy)?,
    };

    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(|e| Error::Invalid(format!("could not start a runtime: {e}")))?;
    runtime.block_on(run(layout, flags))
}

/// Say loudly when decrypted scratch would land on a persistent disk. Not
/// fatal: tests and existing setups run without a memory-backed directory,
/// and the administrator may have good reason. Unknown (not Linux, or the
/// mount table is unreadable) says nothing.
fn warn_if_scratch_on_disk(layout: &ServerLayout) {
    if layout.scratch_in_memory() == Some(false) {
        eprintln!(
            "WARNING: the scratch directory {} is on a persistent disk, not memory.\n\
             Decrypted copies of sealed files, staged uploads and browser profiles are \
             written there while people are signed in, and a crash can leave them behind.\n\
             Name a memory-backed directory with --runtime (systemd's RuntimeDirectory=jatayu \
             gives /run/jatayu), and pass the same --runtime to `jatayu users` and `jatayu admin`.",
            layout.runtime().display()
        );
    }
}

/// Have the local engines -- the decision models, the recognisers, the
/// voices -- run in a process of their own from here on. Only here: a
/// personal installation never asks, and its engines stay in its own process
/// as they always were. Not fatal: with no worker to start (an odd platform,
/// a binary that cannot find itself) they stay in this process, which is
/// where they were.
fn enable_engines() {
    use jatayu_service::infer;
    let models = jatayu_service::local::files::models_dir();
    let enabled = infer::Config::for_current_exe(models)
        .map_err(|e| e.to_string())
        .and_then(|config| infer::enable(config).map_err(|e| e.to_string()));
    if let Err(why) = enabled {
        eprintln!("warning: the local engines will run inside this process ({why})");
    }
}

async fn run(layout: ServerLayout, flags: Flags) -> Result<()> {
    jatayu_server::install_crypto_provider();
    crate::serve::use_model_server().await?;
    let Flags { config, mcp, mcp_listen, web, site, public_address, trusted_proxies } = flags;

    let directory = UserDirectory::open(&layout.users_file())?;
    // One device list for every listener, as `serve` does: two of these over
    // one file would erase each other's rows.
    let registry = Arc::new(
        Registry::open(layout.server_dir().join(jatayu_server::DEVICES_FILE))
            .map_err(command_error)?,
    );
    let system = open_system_vault(&layout);
    // The server's own settings, applied to the process from here on. The
    // address on the command line fills in one that was never saved.
    let mut settings = crate::server_settings::load(&layout);
    if settings.public_address.is_none()
        && let Some(address) = public_address
    {
        match crate::server_settings::save(
            &layout,
            ServerSettings { public_address: Some(address), ..settings.clone() },
        ) {
            Ok(saved) => settings = saved,
            Err(e) => eprintln!("warning: --public-address was not kept ({})", e.message),
        }
    }
    // A server with no system vault is claimed with a code only its log
    // shows. One whose system vault is there but would not open is not
    // claimable again: that is a fault to look at, not a new server.
    let setup_code =
        (system.is_none() && !jatayu_vault::exists(&layout.system_vault())).then(new_setup_code);
    let system_cell = OnceLock::new();
    if let Some(system) = system {
        let _ = system_cell.set(system);
    }
    // Before anything that runs beside the listeners starts, so a backup
    // begun later (when the page makes the system vault) hears the stop too.
    let (stop_tx, stop_rx) = tokio::sync::watch::channel(false);
    // What each person uses of the shared models, counted and capped. Not
    // fatal: without it nobody is capped, which is how a server with no
    // limits set behaves anyway, and the warning says why.
    let ledger = match UsageLedger::open(&layout) {
        Ok(ledger) => Some(ledger),
        Err(e) => {
            eprintln!("warning: use of the shared models is not being counted or capped ({e})");
            None
        }
    };
    let _flusher = ledger.as_ref().map(|l| l.start_flusher(USAGE_FLUSH));

    let inner = Arc::new(Inner {
        layout: layout.clone(),
        directory,
        registry: registry.clone(),
        system: system_cell,
        setup_code: Mutex::new(setup_code),
        settings: RwLock::new(settings),
        stop_rx: stop_rx.clone(),
        background: Mutex::new(Vec::new()),
        ledger: ledger.clone(),
        listen: config.listen,
        no_tls: config.no_tls,
        host: OnceLock::new(),
        oauth_redirect: Mutex::new(None),
        cells: Mutex::new(HashMap::new()),
        live: Mutex::new(Vec::new()),
        sink_sources: Mutex::new(Vec::new()),
        coordinator: OnceLock::new(),
        restoring: Mutex::new(HashMap::new()),
        enrolling: Mutex::new(HashSet::new()),
        epochs: Mutex::new(HashMap::new()),
        stopping: AtomicBool::new(false),
    });
    let backend: Arc<dyn UserBackend> = Arc::new(MultiBackend { inner: inner.clone() });
    let host = Host::multi(registry.clone(), backend.clone(), SERVER_NAME.to_string());
    let _ = inner.host.set(Arc::downgrade(&host));
    host.set_trusted_proxies(trusted_proxies);

    // The page the administrator sets the server up from, answered on the
    // same port as the API.
    let site_dir = match site {
        Some((assets, dir)) => {
            host.set_admin_site(assets, !config.no_tls);
            Some(dir)
        }
        None => {
            println!(
                "note: no interface found for the server's page (no admin.html beside this \
                 program, in /usr/share/jatayu/ui, or named with --site-ui), so there is no page."
            );
            None
        }
    };

    // The certificate is the server's, kept with its other state and never
    // regenerated under paired devices: `local_names` is a fixed set.
    let identity = if config.no_tls {
        None
    } else {
        Some(
            jatayu_server::tls::Identity::load_or_create_with(
                &layout.tls_dir(),
                &jatayu_server::tls::local_names(&config.listen),
                false,
            )
            .map_err(command_error)?,
        )
    };
    let running =
        jatayu_server::start_host(host.clone(), identity, &config).await.map_err(command_error)?;
    // Findable on the local network (the server's name only, never who
    // uses it) for as long as the process serves, unless it listens on
    // loopback only.
    let announcer = jatayu_server::discovery::Announcer::start_for(
        &host.name,
        running.address,
        running.fingerprint(),
    );

    // The administrator's commands, then the administrator's HTTP routes.
    let control = match serve_control(inner.clone(), control_socket(&layout)) {
        Ok(task) => Some(task),
        Err(e) => {
            eprintln!(
                "warning: no administrator socket, so `jatayu users` and `jatayu admin` cannot reach this server ({e})"
            );
            None
        }
    };
    let _admin_socket =
        match jatayu_server::serve_admin_socket(host.clone(), &layout.admin_socket()).await {
            Ok(stop) => Some(stop),
            Err(e) => {
                eprintln!("warning: no admin routes ({})", e.message);
                None
            }
        };

    // Everything that runs beside the listeners and ends with the server:
    // the backups now when there is a system vault, or once the page makes it.
    inner.start_backups();
    // The notice a person gets when the server restarted and their vault is
    // still shut: only when the administrator set one up.
    match WakeConfig::load(&layout) {
        Ok(Some(config)) => {
            let relay = config.email.clone();
            let notifier = Notifier::new(config, backend.clone(), layout.wake_ledger());
            if let Some(relay) = relay {
                notifier.set_email(Arc::new(SmtpRelay(relay)));
            }
            host.set_notifier(notifier.clone());
            inner.keep_running(tokio::spawn(notifier.watch_boot(host.clone(), stop_rx.clone())));
            println!("Restart notices are on.");
        }
        Ok(None) => {}
        Err(e) => eprintln!("warning: restart notices are off ({})", e.message),
    }

    let mcp_running = if mcp {
        let mut config = jatayu_server::mcp::Config::load(&layout.server_dir());
        if let Some(raw) = &mcp_listen {
            config.listen = mcp_address(raw, config.listen.port())?;
        }
        config.enabled = true;
        if !config.listen.ip().is_loopback() {
            eprintln!(
                "warning: MCP is answering on {}, which is not loopback, and that endpoint has \
                 no TLS.\n         Put it on a WireGuard or Tailscale address rather than a \
                 shared network.",
                config.listen
            );
        }
        let (started, server) = jatayu_server::mcp::start_host_with_server(host.clone(), &config)
            .await
            .map_err(command_error)?;
        println!("MCP endpoint: http://{}/mcp", started.address);
        inner.add_sink_source(Box::new(move |user| server.sink_for(user)));
        Some(started)
    } else {
        None
    };

    let web_running = match web {
        Some(assets) => {
            let mut config = jatayu_server::web::Config::load(&layout.server_dir());
            config.enabled = true;
            let web = Arc::new(jatayu_server::web::Web::start_host(
                host.clone(),
                assets,
                config,
                SERVER_NAME.to_string(),
            ));
            inner.add_sink_source({
                let web = web.clone();
                Box::new(move |user| web.sink_for(user))
            });
            web.first_look(Duration::from_secs(90)).await;
            let status = web.status();
            match (&status.problem, status.urls.first()) {
                (None, Some(url)) => {
                    println!("In a browser:  {url}");
                    // Sign-in with a mail provider returns here, to the
                    // server, not to whatever device began it.
                    inner.set_oauth_redirect(redirect_for(url));
                }
                (Some(problem), _) => {
                    eprintln!("warning: web access is not answering yet ({problem})");
                    eprintln!("         it will keep trying once a minute");
                }
                (None, None) => eprintln!("warning: web access is not answering yet"),
            }
            Some(web)
        }
        None => None,
    };

    let people = inner.directory.list().map(|l| l.len()).unwrap_or(0);
    println!("Serving {people} people on {}", running.address);
    println!("Every vault is locked until its person signs in.");
    println!("New people's vaults are kept in {}.", new_vault_backend_label());
    if site_dir.is_some() {
        println!("Server page: {}", inner.page_address());
    }
    match inner.system() {
        None => match (inner.setup_code(), site_dir.is_some()) {
            (Some(code), true) => print_setup_code(&code, &inner.page_address()),
            _ => println!(
                "No system vault yet: shared models and server backups wait for `jatayu admin init`."
            ),
        },
        Some(system) if !system.vault.is_unlocked() => {
            println!(
                "The system vault is locked: sign in to the server page, or run `jatayu admin unlock`, for shared models and backups."
            )
        }
        Some(_) => {}
    }
    println!("Press Ctrl-C to stop.");
    crate::signals::stop_requested().await;
    println!();
    println!("Stopping.");

    // Backups stop being started, and one under way is cancelled, before the
    // vaults are shut.
    let _ = stop_tx.send(true);
    let tasks = std::mem::take(&mut *inner.background.lock().unwrap_or_else(|e| e.into_inner()));
    for task in tasks {
        let _ = tokio::time::timeout(BACKUP_STOP_WAIT, task).await;
    }
    // Everybody's scheduler first, and genuinely waited on, for the reason
    // `serve` gives: a routine mid-run holds its vault's writer.
    inner.shut_down_all().await;
    if let Some(web) = &web_running {
        web.stop_and_wait().await;
    }
    if let Some(mcp) = &mcp_running {
        mcp.stop();
    }
    drop(announcer);
    running.stop();
    if let Some(task) = control {
        task.abort();
        let _ = std::fs::remove_file(control_socket(&layout));
    }
    if let Some(system) = inner.system() {
        let _ = system.vault.flush();
        system.vault.lock();
    }
    // What was counted since the last write, before the process ends.
    if let Some(ledger) = &ledger {
        let _ = ledger.flush();
    }
    Ok(())
}

/// Open the system vault if there is one, and unlock it from the machine
/// credential when systemd handed one over. Never fatal: people can work
/// without it.
fn open_system_vault(layout: &ServerLayout) -> Option<Arc<SystemVault>> {
    match SystemVault::open(layout) {
        Ok(system) => {
            match system.unlock_from_credential() {
                Ok(true) => println!("The system vault is open (from the machine credential)."),
                Ok(false) => {}
                Err(e) => {
                    eprintln!("warning: the machine credential did not open the system vault ({e})")
                }
            }
            Some(Arc::new(system))
        }
        Err(e) => {
            if jatayu_vault::exists(&layout.system_vault()) {
                eprintln!("warning: the system vault could not be opened ({e})");
            }
            None
        }
    }
}

/// Where a mail provider sends somebody back, given the address the web
/// interface answers on.
fn redirect_for(origin: &str) -> String {
    format!("{}{}", origin.trim_end_matches('/'), jatayu_server::wire::path::OAUTH_CALLBACK)
}

/// Which store a new person's vault is made on, and its settings. SQLite
/// unless the server's environment names a database: then Postgres, in a
/// schema of the person's own, and no address stored -- the store reads the
/// server's `JATAYU_DATABASE_URL`, so the administrator can change the
/// database's address or password without opening anybody's vault.
fn new_vault_backend(user: &UserId) -> (String, jatayu_core::store::BackendSettings) {
    if crate::server_settings::uses_postgres() {
        let mut settings = jatayu_core::store::BackendSettings::new();
        settings.set("schema", format!("jatayu_{}", user.as_uuid().simple()));
        ("postgres".to_string(), settings)
    } else {
        (jatayu_vault::DEFAULT_BACKEND.to_string(), Default::default())
    }
}

/// For the log: where new people's vaults go.
fn new_vault_backend_label() -> String {
    if crate::server_settings::uses_postgres() {
        match crate::server_settings::database_info().host {
            Some(host) => format!("Postgres on {host}, a schema each"),
            None => "Postgres, a schema each".to_string(),
        }
    } else {
        "SQLite files under the server's folder".to_string()
    }
}

/// What the setup code is made of: no 0, O, 1, I or L, which are misread when
/// somebody copies a code from a log.
const SETUP_ALPHABET: &[u8] = b"ABCDEFGHJKMNPQRSTUVWXYZ23456789";

/// A one-time code that claims a server with no system vault: sixteen
/// characters in four groups, from the operating system's random source.
fn new_setup_code() -> String {
    // `random_token` is 43 characters of base64url from the OS. Each is read
    // as a number below 64 and kept only below 62 (twice the alphabet's 31),
    // so every letter is equally likely.
    const URL_SAFE: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut picked: Vec<u8> = Vec::with_capacity(16);
    while picked.len() < 16 {
        for c in jatayu_server::auth::random_token().chars() {
            let n = URL_SAFE.find(c).unwrap_or(63);
            if n < 62 && picked.len() < 16 {
                picked.push(SETUP_ALPHABET[n % SETUP_ALPHABET.len()]);
            }
        }
    }
    picked.chunks(4).map(|g| String::from_utf8_lossy(g).into_owned()).collect::<Vec<_>>().join("-")
}

/// A typed setup code with case, dashes and spaces taken out.
fn normalise_code(code: &str) -> String {
    code.chars().filter(|c| c.is_ascii_alphanumeric()).map(|c| c.to_ascii_uppercase()).collect()
}

/// The code and where to type it, in a block that cannot be missed in a log.
fn print_setup_code(code: &str, page: &str) {
    let lines = [
        "SET UP THIS SERVER".to_string(),
        format!("Open {page}"),
        format!("and type this setup code:  {code}"),
        "(or run `jatayu admin init` on the server instead)".to_string(),
    ];
    let width = lines.iter().map(|l| l.chars().count()).max().unwrap_or(0);
    println!();
    println!("+{}+", "-".repeat(width + 2));
    for line in &lines {
        println!("| {line:<width$} |");
    }
    println!("+{}+", "-".repeat(width + 2));
    println!();
}

/// A time zone the joining device named, if it is one we know. Anything
/// else is dropped: a bad name here would make the whole settings record
/// unsaveable.
fn usable_zone(name: &str) -> bool {
    !name.is_empty() && name.len() <= 64 && jiff::tz::TimeZone::get(name).is_ok()
}

fn entry(record: UserRecord) -> UserEntry {
    UserEntry {
        id: record.id,
        handle: record.handle,
        active: matches!(record.state, UserState::Active),
        is_admin: record.is_admin,
    }
}

// ---- the people ------------------------------------------------------------

/// A person's runtime and the things that run behind it.
struct Live {
    rt: Arc<UserRuntime>,
    brought: Background,
}

/// What the host needs from outside its crate: the directory, making a
/// person's vault, bringing a person's service up. See `jatayu_server::host`.
struct Inner {
    layout: ServerLayout,
    directory: UserDirectory,
    registry: Arc<Registry>,
    /// The server's own vault. Set once: at start when there is one, or when
    /// the administrator makes it from the page.
    system: OnceLock<Arc<SystemVault>>,
    /// The one-time code that claims a server with no system vault, until it
    /// is used. Only ever in memory and in the log.
    setup_code: Mutex<Option<String>>,
    /// The server's own settings (`server_settings.rs`), as last saved.
    settings: RwLock<ServerSettings>,
    /// Tells everything that runs beside the listeners to stop.
    stop_rx: tokio::sync::watch::Receiver<bool>,
    /// Those things, waited on when the server stops.
    background: Mutex<Vec<tokio::task::JoinHandle<()>>>,
    /// What each person has used of the shared models, and their limits.
    ledger: Option<Arc<UsageLedger>>,
    /// Where the server listens, for the address in an invitation's link.
    listen: std::net::SocketAddr,
    no_tls: bool,
    /// The host these runtimes are inserted into. Weak: the host holds the
    /// backend, which holds this.
    host: OnceLock<Weak<Host>>,
    /// Where a mail provider returns to, once web access is answering.
    oauth_redirect: Mutex<Option<String>>,
    /// One cell per person, so two first requests for the same person open
    /// their vault once -- a second open would be read-only beside the first.
    cells: Mutex<HashMap<UserId, Arc<tokio::sync::OnceCell<Arc<UserRuntime>>>>>,
    live: Mutex<Vec<Live>>,
    /// What each listener that wants to hear about a person's lock and
    /// unlock gives for them: web access's and MCP's.
    sink_sources: Mutex<Vec<SinkSource>>,
    /// The one that backs everybody up, once it has started.
    coordinator: OnceLock<CoordinatorHandle>,
    /// People kept out while their vault is put back from a backup, and since
    /// when: nothing may open a vault's folder while it is being swapped.
    restoring: Mutex<HashMap<UserId, Instant>>,
    /// Invitations being redeemed right now, by person: a joining that is
    /// slow (Argon2, a database being made) and is retried must not run twice
    /// over the same vault folder.
    enrolling: Mutex<HashSet<UserId>>,
    /// How many times each person's runtime has been wound down. A first
    /// request that read it before opening their vault and finds it changed
    /// afterwards was overtaken by a disable, a removal or a restore, and
    /// drops what it opened.
    epochs: Mutex<HashMap<UserId, u64>>,
    /// The server is stopping: no runtime is opened from here on, so none is
    /// missed by the shutdown that is waiting on the ones already up.
    stopping: AtomicBool,
}

/// Keeps one person out of their vault for a restore; lets them back in when
/// dropped, so no exit path -- an error, a cancelled future -- leaves them
/// held for hours.
struct RestoreHold<'a> {
    held: &'a Mutex<HashMap<UserId, Instant>>,
    user: UserId,
    armed: bool,
}

impl<'a> RestoreHold<'a> {
    fn take(held: &'a Mutex<HashMap<UserId, Instant>>, user: UserId) -> Self {
        held.lock().unwrap_or_else(|e| e.into_inner()).insert(user, Instant::now());
        Self { held, user, armed: true }
    }

    /// Leave the hold in place past this guard: a later call ends it.
    fn keep(mut self) {
        self.armed = false;
    }
}

impl Drop for RestoreHold<'_> {
    fn drop(&mut self) {
        if self.armed {
            self.held.lock().unwrap_or_else(|e| e.into_inner()).remove(&self.user);
        }
    }
}

/// Holds one person's place among those joining; gives it up when dropped.
struct Enrolling<'a> {
    set: &'a Mutex<HashSet<UserId>>,
    user: UserId,
}

impl Drop for Enrolling<'_> {
    fn drop(&mut self) {
        self.set.lock().unwrap_or_else(|e| e.into_inner()).remove(&self.user);
    }
}

/// A listener's part of one person's event fan-out.
type SinkSource = Box<dyn Fn(&UserId) -> Arc<dyn jatayu_service::events::EventSink> + Send + Sync>;

struct MultiBackend {
    inner: Arc<Inner>,
}

/// Said when a verb needs the system vault and there is none.
const NO_SYSTEM_VAULT: &str = "this server has no system vault: make one from the server page, \
     or with `jatayu admin init` and then restart the server";

fn io_text(e: Error) -> String {
    e.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_oauth_redirect_is_the_web_origin_plus_the_callback() {
        assert_eq!(
            redirect_for("https://box.ts.net:7400/"),
            format!("https://box.ts.net:7400{}", jatayu_server::wire::path::OAUTH_CALLBACK)
        );
        assert_eq!(redirect_for("https://box.ts.net"), redirect_for("https://box.ts.net/"));
    }

    #[test]
    fn a_setup_code_is_four_groups_of_four_from_the_alphabet() {
        let code = new_setup_code();
        assert_eq!(code.len(), 19, "{code}");
        let groups: Vec<&str> = code.split('-').collect();
        assert_eq!(groups.len(), 4);
        assert!(groups.iter().all(|g| g.len() == 4));
        assert!(code.bytes().filter(|b| *b != b'-').all(|b| SETUP_ALPHABET.contains(&b)));
        assert_ne!(code, new_setup_code(), "two codes are not the same");
        assert_eq!(normalise_code(&code.to_lowercase().replace('-', " ")), normalise_code(&code));
    }

    #[test]
    fn trusted_proxies_are_addresses_and_an_empty_one_names_nobody() {
        let given = |list: &[&str]| list.iter().map(|a| a.to_string()).collect::<Vec<_>>();
        assert!(proxy_addresses(&given(&[""])).unwrap().is_empty());
        let two = proxy_addresses(&given(&["127.0.0.1", " fd00::2 "])).unwrap();
        assert_eq!(two.len(), 2);
        assert!(proxy_addresses(&given(&["proxy.lan"])).is_err());
    }

    #[test]
    fn only_a_known_zone_is_taken_from_the_joining_device() {
        assert!(usable_zone("America/Los_Angeles"));
        assert!(usable_zone("UTC"));
        assert!(!usable_zone(""));
        assert!(!usable_zone("Not/AZone"));
        assert!(!usable_zone(&"x".repeat(100)));
    }

    /// A server with nobody and no system vault, in `dir`.
    fn bare_inner(dir: &std::path::Path) -> Arc<Inner> {
        let layout = ServerLayout::new(dir, Some(dir.join("run")));
        layout.ensure().unwrap();
        let registry = Arc::new(Registry::open(layout.server_dir().join("devices.json")).unwrap());
        Arc::new(Inner {
            directory: UserDirectory::open(&layout.users_file()).unwrap(),
            layout,
            registry,
            system: OnceLock::new(),
            setup_code: Mutex::new(None),
            settings: RwLock::new(ServerSettings::default()),
            stop_rx: tokio::sync::watch::channel(false).1,
            background: Mutex::new(Vec::new()),
            ledger: None,
            listen: "127.0.0.1:7397".parse().unwrap(),
            no_tls: true,
            host: OnceLock::new(),
            oauth_redirect: Mutex::new(None),
            cells: Mutex::new(HashMap::new()),
            live: Mutex::new(Vec::new()),
            sink_sources: Mutex::new(Vec::new()),
            coordinator: OnceLock::new(),
            restoring: Mutex::new(HashMap::new()),
            enrolling: Mutex::new(HashSet::new()),
            epochs: Mutex::new(HashMap::new()),
            stopping: AtomicBool::new(false),
        })
    }

    #[test]
    fn behind_a_proxy_an_address_with_no_port_is_reached_over_https() {
        let tmp = tempfile::tempdir().unwrap();
        let inner = bare_inner(tmp.path());
        inner.settings.write().unwrap().public_address = Some("jatayu.example.com".into());
        assert_eq!(inner.link_address(), "jatayu.example.com:443");
        assert_eq!(inner.page_address(), "https://jatayu.example.com/");
        inner.settings.write().unwrap().public_address = Some("jatayu.example.com:8443".into());
        assert_eq!(inner.link_address(), "jatayu.example.com:8443");
        assert_eq!(inner.page_address(), "http://jatayu.example.com:8443/");
    }

    #[test]
    fn a_restore_hold_is_given_up_when_dropped_unless_kept() {
        let held = Mutex::new(HashMap::new());
        let id = UserId::new();
        drop(RestoreHold::take(&held, id));
        assert!(held.lock().unwrap().is_empty(), "dropped: released");
        RestoreHold::take(&held, id).keep();
        assert!(held.lock().unwrap().contains_key(&id), "kept: stays for restore_end");
    }

    #[tokio::test]
    async fn nobody_is_let_in_while_the_server_stops() {
        let tmp = tempfile::tempdir().unwrap();
        let inner = bare_inner(tmp.path());
        let alma = inner.directory.adopt("alma", "Alma", None, false).unwrap();
        inner.shut_down_all().await;
        match inner.clone().runtime_of(alma.id).await {
            Err(e) => assert_eq!(e.code, codes::BUSY),
            Ok(_) => panic!("a runtime was opened on a server that is stopping"),
        }
    }

    #[tokio::test]
    async fn winding_a_person_down_is_counted_for_whoever_was_opening() {
        let tmp = tempfile::tempdir().unwrap();
        let inner = bare_inner(tmp.path());
        let alma = inner.directory.adopt("alma", "Alma", None, false).unwrap();
        let before = inner.epoch_of(&alma.id);
        inner.retire(&alma.id).await;
        assert_ne!(inner.epoch_of(&alma.id), before);
        assert_eq!(inner.epoch_of(&UserId::new()), 0, "it is one person's");
    }

    #[test]
    fn one_joining_per_person_at_a_time() {
        let tmp = tempfile::tempdir().unwrap();
        let inner = bare_inner(tmp.path());
        let invited = inner.directory.invite("alma", "Alma", 7).unwrap();
        // Somebody is already joining on this invitation.
        inner.enrolling.lock().unwrap().insert(invited.user);
        let e = inner.enroll_blocking(&invited.code, "a long enough password", None).unwrap_err();
        assert_eq!(e.code, codes::BUSY);
        assert!(inner.enrolling.lock().unwrap().contains(&invited.user), "theirs is left alone");
    }

    #[tokio::test]
    async fn a_restore_keeps_the_person_out_until_it_ends() {
        let tmp = tempfile::tempdir().unwrap();
        let inner = bare_inner(tmp.path());
        let alma = inner.directory.adopt("alma", "Alma", None, false).unwrap();
        assert!(!inner.is_restoring(&alma.id));

        inner.restore_begin("alma").await.unwrap();
        assert!(inner.is_restoring(&alma.id));
        // Nothing opens their vault while it is being swapped.
        match inner.clone().runtime_of(alma.id).await {
            Err(e) => assert_eq!(e.code, codes::BUSY),
            Ok(_) => panic!("a person being restored got a runtime"),
        }
        // Somebody else is not kept out.
        let rafa = inner.directory.adopt("rafa", "Rafa", None, false).unwrap();
        assert!(!inner.is_restoring(&rafa.id));

        inner.restore_end("alma").unwrap();
        assert!(!inner.is_restoring(&alma.id));
        assert!(inner.restore_begin("nobody").await.is_err());
    }

    #[test]
    fn a_hold_nobody_ended_lapses_by_itself() {
        let tmp = tempfile::tempdir().unwrap();
        let inner = bare_inner(tmp.path());
        let id = UserId::new();
        let Some(long_ago) = Instant::now().checked_sub(RESTORE_HOLD + Duration::from_secs(1))
        else {
            return; // a machine up for less than the hold: nothing to age
        };
        inner.restoring.lock().unwrap().insert(id, long_ago);
        assert!(!inner.is_restoring(&id));
        assert!(inner.restoring.lock().unwrap().is_empty(), "and it is forgotten");
    }

    #[test]
    fn with_no_system_vault_the_backup_verbs_say_so_and_the_status_is_the_files() {
        let tmp = tempfile::tempdir().unwrap();
        let inner = bare_inner(tmp.path());
        inner.directory.adopt("alma", "Alma", None, false).unwrap();
        let status = inner.backups_status().unwrap();
        assert_eq!(status["people"][0]["handle"], "alma");
        assert!(status.get("destination").is_none() && status.get("systemVault").is_none());
        assert!(inner.backups_run(None).unwrap_err().contains("system vault"));
        assert!(inner.backup_key_set("JBK1-x", "XXXXXXXX").unwrap_err().contains("system vault"));
        let choice = BackupChoice { to: "/mnt/backups".into(), ..BackupChoice::default() };
        assert!(inner.backup_destination_set(choice).unwrap_err().contains("system vault"));
    }

    #[test]
    fn the_administrators_list_names_people_with_their_state_and_never_their_vault() {
        let tmp = tempfile::tempdir().unwrap();
        let admin = MultiAdmin { inner: bare_inner(tmp.path()) };
        admin.inner.directory.adopt("alma", "Alma", None, true).unwrap();
        let invited = admin.invite("maren", "Maren", 3).unwrap();
        assert!(
            invited.link.starts_with("jatayu://enroll?host=127.0.0.1:7397&code="),
            "{}",
            invited.link
        );
        assert!(!invited.link.contains("fp="), "no certificate to pin on a server without TLS");
        let people = admin.people().unwrap();
        let state = |h: &str| people.iter().find(|p| p.handle == h).map(|p| p.state);
        assert_eq!(state("alma"), Some(PersonState::Active));
        assert_eq!(state("maren"), Some(PersonState::Invited));
        assert!(people.iter().all(|p| p.vault_bytes.is_none() && p.backup.is_none()));
        // The invitation's lapse is a detail of it, not of the list.
        let details = admin.details().unwrap();
        let maren = people.iter().find(|p| p.handle == "maren").unwrap();
        assert!(details.iter().any(|d| d.id == maren.id && d.invite_expires_at.is_some()));
        // Somebody who joined cannot be invited again, and says so as a conflict.
        assert_eq!(admin.reinvite("alma", 3).unwrap_err().code, codes::CONFLICT);
        assert_eq!(admin.reinvite("nobody", 3).unwrap_err().code, codes::NOT_FOUND);
        // A new code for the one still invited.
        let again = admin.reinvite("maren", 3).unwrap();
        assert_ne!(again.code, invited.code);
        assert_eq!(again.user, invited.user);
    }

    #[test]
    fn nothing_is_measured_or_capped_without_a_ledger() {
        let tmp = tempfile::tempdir().unwrap();
        let admin = MultiAdmin { inner: bare_inner(tmp.path()) };
        assert!(admin.usage(None).unwrap().is_none());
        assert_eq!(admin.limits().unwrap_err().code, codes::UNSUPPORTED);
        assert_eq!(admin.set_limits(None, None).unwrap_err().code, codes::UNSUPPORTED);
    }

    #[test]
    fn a_notice_by_mail_is_one_plain_message_to_one_address() {
        let at: jiff::Timestamp = "2026-11-29T12:00:00Z".parse().unwrap();
        let built = relay_message(
            "Jatayu <jatayu@example.org>",
            "alma@example.com",
            "Jatayu restarted",
            "Home restarted. Unlock your journal.",
            at,
            "abc123",
        )
        .unwrap();
        assert_eq!(built.envelope_from, "jatayu@example.org");
        assert_eq!(built.envelope_to, ["alma@example.com"]);
        assert_eq!(built.message_id, "<abc123@example.org>");
        let raw = String::from_utf8(built.raw).unwrap();
        assert!(raw.starts_with("From: Jatayu <jatayu@example.org>\r\nTo: alma@example.com\r\n"));
        assert!(raw.contains("Subject: Jatayu restarted\r\n"));
        assert!(raw.contains("Date: Sun, 29 Nov 2026 12:00:00 +0000\r\n"), "{raw}");
        assert!(raw.ends_with("\r\n\r\nHome restarted. Unlock your journal.\r\n"), "{raw}");
        // A bare sender is its own envelope address.
        let bare = relay_message("j@example.org", "a@b.c", "s", "b", at, "u").unwrap();
        assert_eq!(bare.envelope_from, "j@example.org");
    }

    #[test]
    fn nothing_that_breaks_a_header_or_names_two_people_is_sent() {
        let at = jiff::Timestamp::now();
        let ok = ("j@example.org", "a@b.c", "s");
        for (from, to, subject) in [
            ("j@example.org\r\nBcc: x@y.z", ok.1, ok.2),
            (ok.0, "a@b.c\r\nBcc: x@y.z", ok.2),
            (ok.0, ok.1, "s\nX: y"),
            (ok.0, "a@b.c, d@e.f", ok.2),
            (ok.0, "a@b.c;d@e.f", ok.2),
            (ok.0, "<a@b.c>", ok.2),
            (ok.0, "nobody", ok.2),
            ("not an address", ok.1, ok.2),
        ] {
            assert!(relay_message(from, to, subject, "b", at, "u").is_err(), "{from:?} {to:?}");
        }
    }

    #[test]
    fn a_directory_refusal_is_said_with_the_code_that_fits() {
        assert_eq!(directory_refusal("alma is already somebody here".into()).code, codes::CONFLICT);
        assert_eq!(directory_refusal("there is nobody called x".into()).code, codes::NOT_FOUND);
        assert_eq!(directory_refusal("not a handle".into()).code, codes::INVALID);
    }

    #[test]
    fn a_person_is_active_only_when_their_state_says_so() {
        let now = jiff::Timestamp::now();
        let record = |state| UserRecord {
            id: UserId::new(),
            handle: "alice".into(),
            display_name: "Alice".into(),
            state,
            vault_id: None,
            joined: false,
            is_admin: true,
            created_at: now,
            last_login: None,
            contact: Default::default(),
        };
        assert!(entry(record(UserState::Active)).active);
        assert!(!entry(record(UserState::Disabled { since: now })).active);
        let invited = UserState::Invited { code_hash: "h".into(), expires_at: now };
        let e = entry(record(invited));
        assert!(!e.active && e.is_admin && e.handle == "alice");
    }
}
