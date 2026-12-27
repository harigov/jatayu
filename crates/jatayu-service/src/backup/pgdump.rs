//! A Postgres person's database, in a server's backup: `pg_dump` going in,
//! `pg_restore` coming out.
//!
//! A person on Postgres has their header, attachments and files on the
//! server's disk like anybody else; only the rows are in the database. The
//! backup stages those files and adds [`DUMP_FILENAME`] at the root of the
//! staged copy, made by Postgres's own `pg_dump --format=custom` of the
//! person's schema. `pg_dump` runs in one transaction, so it is a consistent
//! snapshot of the schema on its own whether or not the person's vault is
//! open and writing -- nothing here needs to stop them.
//!
//! The address is the server's, never the person's: it is read from
//! `JATAYU_DATABASE_URL` (the same variable the store reads), because a
//! person's vault settings are sealed under their key and a locked person
//! must still be backed up. The password reaches the tool through the
//! environment only; it is never on a command line, where `ps` would show it.
//! The schema is the one household enrolment made for the person
//! ([`household_schema`]).
//!
//! Where the database has backups of its own (Supabase, RDS), the server
//! setting `database_backed_up_elsewhere` leaves the dump out and the rest is
//! still backed up.

use std::ffi::OsString;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use jatayu_core::backup::StagedFile;

use super::BackupError;

/// Where the dump sits in a staged copy, and in a restored vault folder
/// until it is loaded.
pub const DUMP_FILENAME: &str = "database.pgdump";

/// The environment variable that names the database, as the store reads it.
pub const URL_ENV: &str = "JATAYU_DATABASE_URL";

/// The backend id whose people have a dump.
pub const POSTGRES_BACKEND: &str = "postgres";

/// Longest a dump or a restore may run.
const TIMEOUT: Duration = Duration::from_secs(60 * 60);

/// How much of a tool's complaint is kept to show on the Server page.
const STDERR_KEPT: usize = 2048;

const MISSING_CLIENT: &str = "the Postgres client tools are not installed on this server (install \
     postgresql-client, a version at least as new as the database)";

/// Whether a person on `backend` gets a dump in their backup: Postgres
/// people do, unless the administrator said the database is backed up
/// elsewhere ([`jatayu_core::host::database_backed_up_elsewhere`]).
pub fn wants_dump(backend: &str) -> bool {
    backend == POSTGRES_BACKEND && !jatayu_core::host::database_backed_up_elsewhere()
}

/// The schema household enrolment gives a person: `jatayu_` and their id as
/// 32 lowercase hex digits. The id is the directory's, in whichever of its
/// spellings (hyphens, a `user_` prefix) it arrives.
pub fn household_schema(user_id: &str) -> Result<String, BackupError> {
    let bare = user_id.strip_prefix("user_").unwrap_or(user_id);
    let hex: String = bare.chars().filter(|c| *c != '-').collect::<String>().to_ascii_lowercase();
    if hex.len() == 32 && hex.chars().all(|c| c.is_ascii_hexdigit()) {
        Ok(format!("jatayu_{hex}"))
    } else {
        Err(BackupError::Refused(format!(
            "{user_id:?} is not a person’s id, so it names no schema"
        )))
    }
}

/// Where the database is, as the Postgres tools take it.
#[derive(Clone, PartialEq, Eq)]
pub struct Connection {
    host: String,
    port: Option<String>,
    user: Option<String>,
    password: Option<String>,
    dbname: String,
    sslmode: Option<String>,
    /// `sslrootcert`, `sslcert` and `sslkey`, passed on as they were given.
    tls_files: Vec<(&'static str, String)>,
}

// By hand: the derived one would print the password into a log.
impl std::fmt::Debug for Connection {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Connection")
            .field("host", &self.host)
            .field("port", &self.port)
            .field("user", &self.user)
            .field("password", &self.password.as_ref().map(|_| "***"))
            .field("dbname", &self.dbname)
            .finish()
    }
}

impl Connection {
    /// Read `postgres://user:password@host:port/database?sslmode=...`.
    pub fn parse(url: &str) -> Result<Self, String> {
        let rest = url
            .strip_prefix("postgresql://")
            .or_else(|| url.strip_prefix("postgres://"))
            .ok_or("the database address is not a postgres:// URL")?;
        let rest = rest.split('#').next().unwrap_or(rest);
        let (rest, query) = rest.split_once('?').unwrap_or((rest, ""));
        let (authority, path) = rest.split_once('/').unwrap_or((rest, ""));
        let (userinfo, hosts) = match authority.rsplit_once('@') {
            Some((userinfo, hosts)) => (userinfo, hosts),
            None => ("", authority),
        };
        let (user, password) = match userinfo.split_once(':') {
            Some((u, p)) => (u, Some(p)),
            None => (userinfo, None),
        };
        // More than one host is a list to try in turn; the first is enough.
        let first = hosts.split(',').next().unwrap_or("");
        let (host, port) = split_host_port(first);

        let mut found = Self {
            host: percent_decode(host),
            port: port.map(str::to_string),
            user: Some(percent_decode(user)).filter(|u| !u.is_empty()),
            password: password.map(percent_decode),
            dbname: percent_decode(path),
            sslmode: None,
            tls_files: Vec::new(),
        };
        for pair in query.split('&').filter(|p| !p.is_empty()) {
            let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
            let value = percent_decode(value);
            match key {
                "host" => found.host = value,
                "port" => found.port = Some(value),
                "user" => found.user = Some(value),
                "password" => found.password = Some(value),
                "dbname" => found.dbname = value,
                "sslmode" => found.sslmode = Some(value),
                "sslrootcert" => found.tls_files.push(("PGSSLROOTCERT", value)),
                "sslcert" => found.tls_files.push(("PGSSLCERT", value)),
                "sslkey" => found.tls_files.push(("PGSSLKEY", value)),
                _ => {}
            }
        }
        if found.dbname.is_empty() {
            found.dbname = found.user.clone().unwrap_or_else(|| "postgres".into());
        }
        Ok(found)
    }

    /// The server's own database, from [`URL_ENV`].
    pub fn from_environment() -> Result<Self, BackupError> {
        let url =
            std::env::var(URL_ENV).ok().filter(|u| !u.trim().is_empty()).ok_or_else(|| {
                BackupError::Refused(format!(
                    "this server has no database address ({URL_ENV} is not set)"
                ))
            })?;
        Self::parse(url.trim()).map_err(BackupError::Refused)
    }

    pub fn dbname(&self) -> &str {
        &self.dbname
    }

    /// The environment the Postgres tools read the connection from.
    ///
    /// TLS follows the store's rule: a database on another machine is reached
    /// with at least `require` unless the address says `sslmode=disable`.
    pub fn env(&self) -> Vec<(&'static str, String)> {
        let mut env = vec![("PGHOST", self.host.clone()), ("PGDATABASE", self.dbname.clone())];
        if let Some(port) = &self.port {
            env.push(("PGPORT", port.clone()));
        }
        if let Some(user) = &self.user {
            env.push(("PGUSER", user.clone()));
        }
        if let Some(password) = &self.password {
            env.push(("PGPASSWORD", password.clone()));
        }
        let local = is_local(&self.host);
        let mode = match self.sslmode.as_deref() {
            Some("disable") => Some("disable".to_string()),
            Some("allow" | "prefer") | None if !local => Some("require".to_string()),
            Some(other) => Some(other.to_string()),
            None => None,
        };
        if let Some(mode) = mode {
            env.push(("PGSSLMODE", mode));
        }
        env.extend(self.tls_files.iter().cloned());
        env
    }
}

/// `host`, `host:port`, `[v6]` or `[v6]:port`.
fn split_host_port(s: &str) -> (&str, Option<&str>) {
    if let Some(rest) = s.strip_prefix('[') {
        return match rest.split_once(']') {
            Some((host, tail)) => (host, tail.strip_prefix(':').filter(|p| !p.is_empty())),
            None => (rest, None),
        };
    }
    match s.rsplit_once(':') {
        Some((host, port)) if !port.is_empty() && port.bytes().all(|b| b.is_ascii_digit()) => {
            (host, Some(port))
        }
        _ => (s, None),
    }
}

fn percent_decode(s: &str) -> String {
    fn hex(b: u8) -> Option<u8> {
        (b as char).to_digit(16).map(|d| d as u8)
    }
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let (Some(high), Some(low)) = (hex(bytes[i + 1]), hex(bytes[i + 2]))
        {
            out.push(high * 16 + low);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// A database on this machine: a socket directory, loopback, or no host.
fn is_local(host: &str) -> bool {
    let host = host.to_ascii_lowercase();
    host.is_empty()
        || host.starts_with('/')
        || host == "localhost"
        || host == "::1"
        || host.strip_prefix("127.").is_some()
}

/// The arguments of `pg_dump` for `schema`, written to `file`. The address
/// is in the environment ([`Connection::env`]), never here.
pub fn dump_args(schema: &str, file: &Path) -> Vec<OsString> {
    let mut file_arg = OsString::from("--file=");
    file_arg.push(file);
    vec![
        "--format=custom".into(),
        "--no-owner".into(),
        "--no-privileges".into(),
        "--no-password".into(),
        format!("--schema={schema}").into(),
        file_arg,
    ]
}

/// The arguments of `pg_restore` loading `file` into `schema`. Without
/// `--dbname` it would print SQL instead of running it, so the database's
/// name (not a secret) is the one part of the address given here.
pub fn restore_args(schema: &str, dbname: &str, file: &Path) -> Vec<OsString> {
    let mut dbname_arg = OsString::from("--dbname=");
    dbname_arg.push(dbname);
    vec![
        "--clean".into(),
        "--if-exists".into(),
        "--no-owner".into(),
        "--no-privileges".into(),
        "--no-password".into(),
        // All or nothing: a half-loaded schema is worse than the one it
        // replaced.
        "--single-transaction".into(),
        format!("--schema={schema}").into(),
        dbname_arg,
        file.into(),
    ]
}

/// The arguments of `psql` creating `schema` if it is not there: `pg_restore
/// --schema` restores only what is inside a schema, so on a database that
/// has never had it the load would fail. The schema must be a household one
/// (`jatayu_` and 32 lowercase hex digits), so nothing else reaches the SQL.
/// The password is in the environment, never here.
pub fn create_schema_args(schema: &str, dbname: &str) -> Result<Vec<OsString>, BackupError> {
    check_schema(schema)?;
    let mut dbname_arg = OsString::from("--dbname=");
    dbname_arg.push(dbname);
    Ok(vec![
        "--no-psqlrc".into(),
        "--no-password".into(),
        "-v".into(),
        "ON_ERROR_STOP=1".into(),
        dbname_arg,
        "-c".into(),
        format!("CREATE SCHEMA IF NOT EXISTS \"{schema}\"").into(),
    ])
}

/// Only `jatayu_` and 32 lowercase hex digits go into SQL.
fn check_schema(schema: &str) -> Result<(), BackupError> {
    let ok = schema.strip_prefix("jatayu_").is_some_and(|hex| {
        hex.len() == 32 && hex.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    });
    if ok {
        Ok(())
    } else {
        Err(BackupError::Refused(format!("{schema:?} is not a person’s schema name")))
    }
}

/// Dump `schema` into `staging/database.pgdump` and describe it for the
/// backup. For the staging closure, which already runs on a blocking thread.
pub fn stage_dump(schema: &str, staging: &Path) -> Result<StagedFile, BackupError> {
    let connection = Connection::from_environment()?;
    let file = staging.join(DUMP_FILENAME);
    run_tool("pg_dump", &dump_args(schema, &file), &connection.env(), TIMEOUT)?;
    let size = std::fs::metadata(&file)
        .map_err(|e| BackupError::Refused(format!("pg_dump left no file: {e}")))?
        .len();
    Ok(StagedFile {
        path: DUMP_FILENAME.into(),
        source: file,
        size,
        modified_ns: None,
        // Already compressed and rewritten whole each time: nothing for
        // page-sized chunks to share.
        database: false,
    })
}

/// Dump `schema` as it is now into `file`, to keep what a restore is about
/// to replace. `None` when the schema does not exist (a fresh database):
/// there is nothing to keep, and no file is left.
pub fn keep_current(schema: &str, file: &Path) -> Result<Option<PathBuf>, BackupError> {
    let connection = Connection::from_environment()?;
    match run_tool("pg_dump", &dump_args(schema, file), &connection.env(), TIMEOUT) {
        Ok(()) => Ok(Some(file.to_path_buf())),
        Err(e) => {
            let _ = std::fs::remove_file(file);
            if e.to_string().contains("no matching schemas") { Ok(None) } else { Err(e) }
        }
    }
}

/// Whether `schema` has tables now: what a restore into it would replace.
pub fn holds_tables(schema: &str) -> Result<bool, BackupError> {
    let connection = Connection::from_environment()?;
    let mut command = Command::new("psql");
    command
        .args(count_tables_args(schema, connection.dbname())?)
        .envs(connection.env())
        // A database that does not answer is said rather than waited for.
        .env("PGCONNECT_TIMEOUT", "30")
        .stdin(Stdio::null());
    let out = command.output().map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            BackupError::Refused(MISSING_CLIENT.into())
        } else {
            BackupError::Refused(format!("psql could not start: {e}"))
        }
    })?;
    if !out.status.success() {
        let said = String::from_utf8_lossy(&out.stderr);
        return Err(BackupError::Refused(format!("psql failed ({}): {}", out.status, said.trim())));
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim() != "0")
}

/// The arguments of `psql` counting the tables in `schema`, a household one.
fn count_tables_args(schema: &str, dbname: &str) -> Result<Vec<OsString>, BackupError> {
    check_schema(schema)?;
    let mut dbname_arg = OsString::from("--dbname=");
    dbname_arg.push(dbname);
    Ok(vec![
        "--no-psqlrc".into(),
        "--no-password".into(),
        "-A".into(),
        "-t".into(),
        "-v".into(),
        "ON_ERROR_STOP=1".into(),
        dbname_arg,
        "-c".into(),
        format!("SELECT count(*) FROM pg_catalog.pg_tables WHERE schemaname = '{schema}'").into(),
    ])
}

/// Whether a dump is whole, as far as `pg_restore --list` can tell without a
/// database: it reads the dump's table of contents. For a restore drill.
pub fn check_dump(file: &Path) -> Result<(), BackupError> {
    let args = [OsString::from("--list"), file.into()];
    run_tool("pg_restore", &args, &[], TIMEOUT)
}

/// What [`restore_into`] did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Restored {
    /// The dump was loaded into the schema and the file removed.
    Loaded,
    /// The copy has no dump: nothing was loaded.
    NoDump,
}

/// Load `vault_dir/database.pgdump`, if there is one, into `schema` with
/// `pg_restore --clean`, then delete the file so the dump does not stay in
/// the vault folder. The person's vault must not be open.
pub fn restore_into(vault_dir: &Path, schema: &str) -> Result<Restored, BackupError> {
    let file = vault_dir.join(DUMP_FILENAME);
    if !file.is_file() {
        return Ok(Restored::NoDump);
    }
    load_file(&file, schema)?;
    std::fs::remove_file(&file).map_err(|e| jatayu_core::Error::io(&file, e))?;
    Ok(Restored::Loaded)
}

/// Load the dump `file` into `schema` (made first if the database has none),
/// in one transaction, and leave the file where it is.
pub fn load_file(file: &Path, schema: &str) -> Result<(), BackupError> {
    let connection = Connection::from_environment()?;
    let env = connection.env();
    run_tool("psql", &create_schema_args(schema, connection.dbname())?, &env, TIMEOUT)?;
    run_tool("pg_restore", &restore_args(schema, connection.dbname(), file), &env, TIMEOUT)
}

/// What a restore tells the administrator about the database.
pub fn note_for(restored: &Restored) -> String {
    match restored {
        Restored::Loaded => "The database was restored from the backup.".into(),
        Restored::NoDump => "This backup has no copy of the database (the server’s setting says \
             it is backed up elsewhere): restore the database from its own backups."
            .into(),
    }
}

/// Run `program`, keeping the first part of what it says on stderr.
fn run_tool(
    program: &str,
    args: &[OsString],
    env: &[(&'static str, String)],
    timeout: Duration,
) -> Result<(), BackupError> {
    let mut command = Command::new(program);
    command.args(args).envs(env.iter().map(|(k, v)| (*k, v))).stdin(Stdio::null());
    command.stdout(Stdio::null()).stderr(Stdio::piped());
    let mut child = command.spawn().map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            BackupError::Refused(MISSING_CLIENT.into())
        } else {
            BackupError::Refused(format!("{program} could not start: {e}"))
        }
    })?;
    // Drained on its own thread so a chatty tool never blocks on a full pipe.
    let reader = child.stderr.take().map(|mut pipe| {
        std::thread::spawn(move || {
            let mut kept = Vec::new();
            let mut chunk = [0u8; 4096];
            while let Ok(n) = pipe.read(&mut chunk) {
                if n == 0 {
                    break;
                }
                let room = STDERR_KEPT.saturating_sub(kept.len());
                kept.extend_from_slice(&chunk[..n.min(room)]);
            }
            String::from_utf8_lossy(&kept).trim().to_string()
        })
    });
    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if started.elapsed() > timeout => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(BackupError::Refused(format!(
                    "{program} took longer than {} minutes and was stopped",
                    timeout.as_secs() / 60
                )));
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(100)),
            Err(e) => {
                return Err(BackupError::Refused(format!(
                    "{program} could not be waited for: {e}"
                )));
            }
        }
    };
    let said = reader.and_then(|r| r.join().ok()).unwrap_or_default();
    if status.success() {
        Ok(())
    } else {
        let said = if said.is_empty() { "it said nothing".to_string() } else { said };
        Err(BackupError::Refused(format!("{program} failed ({status}): {said}")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const URL: &str =
        "postgres://jat%40yu:s3cr%3At%2Fpw@db.internal:5433/household?sslmode=require";

    #[test]
    fn the_password_is_never_on_the_command_line() {
        let dump = dump_args("jatayu_x", Path::new("/stage/database.pgdump"));
        let restore = restore_args("jatayu_x", "household", Path::new("/v/database.pgdump"));
        for args in [dump, restore] {
            for arg in args {
                let arg = arg.to_string_lossy().into_owned();
                assert!(!arg.contains("s3cr"), "{arg}");
                assert!(!arg.contains("db.internal"), "{arg}");
            }
        }
    }

    #[test]
    fn the_schema_is_made_by_psql_with_no_password_and_a_quoted_name() {
        let schema = format!("jatayu_{:032x}", 0xabcdu32);
        let args: Vec<String> = create_schema_args(&schema, "household")
            .unwrap()
            .iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert!(args.contains(&"--dbname=household".to_string()));
        assert!(args.contains(&"ON_ERROR_STOP=1".to_string()));
        assert_eq!(
            args.last().map(String::as_str),
            Some(format!("CREATE SCHEMA IF NOT EXISTS \"{schema}\"").as_str())
        );
        assert!(args.iter().all(|a| !a.contains("s3cr")));
        for bad in ["jatayu_x", "public", "jatayu_0\"; DROP SCHEMA x; --", ""] {
            assert!(create_schema_args(bad, "household").is_err(), "{bad}");
        }
    }

    #[test]
    fn only_a_persons_schema_is_counted_and_with_no_password_given() {
        let schema = format!("jatayu_{:032x}", 0xabcdu32);
        let args = count_tables_args(&schema, "household").unwrap();
        assert!(args.iter().all(|a| !a.to_string_lossy().contains("s3cr")));
        assert!(args.last().unwrap().to_string_lossy().contains(&format!("'{schema}'")));
        assert!(count_tables_args("x' OR '1'='1", "household").is_err());
    }

    #[test]
    fn the_dump_is_custom_format_of_one_schema_to_the_staged_file() {
        let args: Vec<String> = dump_args("jatayu_x", Path::new("/stage/database.pgdump"))
            .iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert!(args.contains(&"--format=custom".to_string()));
        assert!(args.contains(&"--no-owner".to_string()));
        assert!(args.contains(&"--no-privileges".to_string()));
        assert!(args.contains(&"--schema=jatayu_x".to_string()));
        assert!(args.contains(&"--file=/stage/database.pgdump".to_string()));
    }

    #[test]
    fn the_restore_names_its_database_or_it_would_only_print_sql() {
        let args: Vec<String> = restore_args("jatayu_x", "household", Path::new("/v/d.pgdump"))
            .iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        for wanted in ["--clean", "--if-exists", "--schema=jatayu_x", "--dbname=household"] {
            assert!(args.contains(&wanted.to_string()), "{wanted} in {args:?}");
        }
        assert_eq!(args.last().map(String::as_str), Some("/v/d.pgdump"));
    }

    #[test]
    fn the_environment_is_filled_from_the_url() {
        let env: std::collections::HashMap<_, _> =
            Connection::parse(URL).unwrap().env().into_iter().collect();
        assert_eq!(env["PGHOST"], "db.internal");
        assert_eq!(env["PGPORT"], "5433");
        assert_eq!(env["PGUSER"], "jat@yu");
        assert_eq!(env["PGPASSWORD"], "s3cr:t/pw");
        assert_eq!(env["PGDATABASE"], "household");
        assert_eq!(env["PGSSLMODE"], "require");
    }

    #[test]
    fn tls_follows_the_stores_rule() {
        let mode = |url: &str| {
            Connection::parse(url).unwrap().env().into_iter().find(|(k, _)| *k == "PGSSLMODE")
        };
        // Another machine: never left to `prefer`.
        assert_eq!(mode("postgres://u:p@db.example.com/d").unwrap().1, "require");
        assert_eq!(mode("postgres://u:p@db.example.com/d?sslmode=prefer").unwrap().1, "require");
        assert_eq!(
            mode("postgres://u:p@db.example.com/d?sslmode=verify-full").unwrap().1,
            "verify-full"
        );
        // Said out loud, it is honoured; on this machine nothing is added.
        assert_eq!(mode("postgres://u:p@db.example.com/d?sslmode=disable").unwrap().1, "disable");
        assert!(mode("postgres://u:p@localhost:5432/d").is_none());
        assert!(mode("postgres://u:p@db.internal/d?sslmode=disable").is_some());
    }

    #[test]
    fn an_ipv6_host_and_a_missing_database_name_parse() {
        let c = Connection::parse("postgresql://bob@[::1]:5432").unwrap();
        let env: std::collections::HashMap<_, _> = c.env().into_iter().collect();
        assert_eq!(env["PGHOST"], "::1");
        assert_eq!(env["PGPORT"], "5432");
        assert_eq!(env["PGDATABASE"], "bob");
        assert!(!env.contains_key("PGPASSWORD"));
        assert!(Connection::parse("mysql://x/y").is_err());
    }

    #[test]
    fn the_debug_form_hides_the_password() {
        let shown = format!("{:?}", Connection::parse(URL).unwrap());
        assert!(!shown.contains("s3cr"), "{shown}");
    }

    #[test]
    fn a_household_schema_is_the_id_in_hex() {
        let id = "0123abcd-4567-89ef-0123-456789ABCDEF";
        assert_eq!(household_schema(id).unwrap(), "jatayu_0123abcd456789ef0123456789abcdef");
        assert_eq!(
            household_schema("user_0123abcd456789ef0123456789abcdef").unwrap(),
            "jatayu_0123abcd456789ef0123456789abcdef"
        );
        assert!(household_schema("alma").is_err());
    }

    #[test]
    fn a_missing_client_is_said_plainly() {
        let err = run_tool("jatayu-no-such-pg-tool", &[], &[], Duration::from_secs(5)).unwrap_err();
        assert!(err.to_string().contains("install"), "{err}");
    }

    #[cfg(unix)]
    #[test]
    fn a_failing_tool_shows_the_start_of_what_it_said() {
        let args = [
            OsString::from("-c"),
            OsString::from("echo 'pg_dump: server version mismatch' >&2; exit 1"),
        ];
        let err = run_tool("sh", &args, &[], Duration::from_secs(5)).unwrap_err().to_string();
        assert!(err.contains("server version mismatch"), "{err}");
    }

    #[cfg(unix)]
    #[test]
    fn a_tool_that_runs_too_long_is_stopped() {
        let args = [OsString::from("-c"), OsString::from("sleep 30")];
        let err = run_tool("sh", &args, &[], Duration::from_millis(300)).unwrap_err().to_string();
        assert!(err.contains("took longer"), "{err}");
    }

    #[test]
    fn a_copy_without_a_dump_loads_nothing() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(restore_into(dir.path(), "jatayu_x").unwrap(), Restored::NoDump);
        assert!(note_for(&Restored::NoDump).contains("its own backups"));
    }

    #[test]
    fn a_database_backed_up_elsewhere_gets_no_dump() {
        use jatayu_core::host::set_database_backed_up_elsewhere;
        set_database_backed_up_elsewhere(false);
        assert!(wants_dump("postgres"));
        assert!(!wants_dump("sqlite"));
        set_database_backed_up_elsewhere(true);
        assert!(!wants_dump("postgres"));
        set_database_backed_up_elsewhere(false);
    }

    /// Run SQL through `psql` against the server's database.
    fn psql(connection: &Connection, sql: &str) -> String {
        let out = Command::new("psql")
            .args(["-X", "-A", "-t", "-v", "ON_ERROR_STOP=1", "-c", sql])
            .envs(connection.env())
            .output()
            .expect("psql runs");
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    }

    #[test]
    fn a_schema_goes_through_pg_dump_and_back_through_pg_restore() {
        let Ok(connection) = Connection::from_environment() else {
            eprintln!("skipping: set JATAYU_DATABASE_URL to run the pg_dump round trip");
            return;
        };
        let have = |tool: &str| Command::new(tool).arg("--version").output().is_ok();
        if !(have("pg_dump") && have("pg_restore") && have("psql")) {
            eprintln!("skipping: the Postgres client tools are not installed");
            return;
        }
        let schema = format!("jatayu_{:032x}", 0xd0d0_0001u32);
        let schema = schema.as_str();
        psql(
            &connection,
            &format!(
                "DROP SCHEMA IF EXISTS {schema} CASCADE; CREATE SCHEMA {schema}; \
                 CREATE TABLE {schema}.t (n int); INSERT INTO {schema}.t VALUES (1), (2), (3)"
            ),
        );

        let staging = tempfile::tempdir().unwrap();
        let staged = stage_dump(schema, staging.path()).expect("pg_dump");
        assert_eq!(staged.path, DUMP_FILENAME);
        assert!(staged.size > 0);

        // The copy as a restore lays it down, and the schema gone.
        let vault = tempfile::tempdir().unwrap();
        std::fs::copy(&staged.source, vault.path().join(DUMP_FILENAME)).unwrap();
        check_dump(&vault.path().join(DUMP_FILENAME)).expect("a readable dump");
        psql(&connection, &format!("DROP SCHEMA {schema} CASCADE"));

        assert_eq!(restore_into(vault.path(), schema).expect("pg_restore"), Restored::Loaded);
        assert!(!vault.path().join(DUMP_FILENAME).exists(), "the dump is not left behind");
        assert_eq!(psql(&connection, &format!("SELECT count(*) FROM {schema}.t")), "3");

        psql(&connection, &format!("DROP SCHEMA {schema} CASCADE"));
    }
}
