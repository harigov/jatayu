# Health connectors: one contract, any number of them

Status: Dec 15 2026, branch `add-libre-cgm-connector-health`. Replaces the
Libre-specific wiring in [libre.md](libre.md) (whose rules about LibreLinkUp
still hold) with a contract every source meets, kept in a crate of its own,
so that adding Dexcom or Oura means writing a source crate and nothing else,
and a plugin later means loading the same contract from somewhere else.

## What was wrong

FreeStyle Libre was a `Connector` enum variant with a pure reader, and around
it everything was its own: `connect_libre`/`sync_libre`/`import_libreview`,
`create_libre_source`/`set_libre_sign_in`/`libre_sign_in`, a `health-libre`
secret, `LibreRuntime`, a `health-libre` task, `HealthLibreConnect.svelte`,
`HealthLibreViewImport.svelte`, and `connector === 'libre'` in the cards, the
reminders and the vault. A second connector would have copied all of it, and
a plugin could not exist at all: the set of connectors was a Rust enum.

## The shape

```text
 jatayu-sources (contract)        jatayu-source-libre           core (data only)
 ─────────────────────────        ───────────────────           ───────────────
 SourceInfo, Writes, forms        linkup::Libre   (Fetch)       Connector = an id string
 Fetch / Import traits      ◀──── libreview::LibreView (Import) ConnectorInfo::from_source
 Net trait, NetRequest/Response   read.rs: pure readers         HealthSource.fetched
 Batch / Reading                  depends on the contract +     sealed state per source
 ConnectorError                   serde, serde_json, jiff, sha2
 testing: FakeNet, conformance

 service (the host)                                             interface
 ──────────────────                                             ─────────
 connectors::Registry: natives + every source-* feature         health_connectors → ConnectorInfo[]
 HostNet: the one Net, to info.hosts only                       one sign-in form from info.signIn
 intake: Batch → HealthBatch, only what info.writes declares    one import section per imported
 guarded / read_guarded: a panic or hang = that source's error  cards: Sync now / Sign in again
 fetcher: one loop for every Fetch
```

A source is a crate of its own, `jatayu-source-<name>`, written against
`jatayu-sources` and nothing of the application's. Core holds only the
data the vault stores; the service holds only the host. Neither names
Libre: the service carries it behind the Cargo feature `source-libre` (on by
default) and lists it in one place, `connectors::sources()`.

### Core: `jatayu_core::health::connector`

- **`Connector`** is an id string (`"appleExport"`, `"libre"`, ...). The wire
  and the stored records are unchanged: the enum already serialised as these
  strings. Ids are 1-40 of `[A-Za-z0-9-]`. Consts name the ones the host
  itself implements (`APPLE_EXPORT`, `HEALTH_AUTO_EXPORT` retired for old
  stored sources, `MANUAL`, `APPLE_HEALTH`, `HEALTH_CONNECT`); `is_phone()`
  answers the phone ones and `is_pushed()` follows it. Core knows no
  connector beyond them.
- **`HealthSource.fetched`** (default false): this source is fetched by a
  connector on a timer and has a sealed state beside it. Only
  `create_fetched_source` sets it; `save_health_source` never takes it.
  `HealthSource::arrives_unasked()` = `connector.is_pushed() || fetched`.
- **Sealed state.** One secret per fetched source, owner kind
  `health-connector`, owner id the source id: an opaque JSON value the
  connector owns (Libre's holds the email, password, region, followed
  person and session). At most 64 KB. Vault methods:
  `create_fetched_source(connector, name, state)`,
  `set_connector_state(id, state, signed_in_again)` (refused unless
  `fetched`), `connector_state(id)` (the one door), and
  `delete_health_source` forgets it first.
- **`ConnectorInfo`**, what the interface is told of each connector, native
  ones included: `id`, `name` ("FreeStyle Libre"), `describe` (the card's
  subtitle), `icon` (a name from the app's icon set), `way` (`native` |
  `fetched` | `imported`), `everyMinutes`, `hosts` (where a fetched one may
  connect), `writes`, `quietWords` ("glucose": "No glucose from Sam
  since..."), `signIn` (`SignInForm`: lead, setup steps, fields, the choice
  legend, a note) and `import` (`ImportForm`: title, lead, steps, accepted
  extensions, button, size cap). Setup steps are text with `**bold**` and
  nothing else: a source's words are never HTML. The form types are the
  contract's, re-exported. `ConnectorInfo::from_source(&SourceInfo)` builds
  one from what a source says of itself, refusing an id that is not one or
  is one of the application's own.
- **`HealthConnect`** answers a connect: `{ source }`, or `{ choices }` with
  nothing stored when the account has several things to pick from (the
  people a LibreLinkUp account follows).

### Contract: `jatayu-sources`

- **`SourceInfo`**: everything of `ConnectorInfo` but the native way, plus
  **`writes`** (`Writes { readings: ["blood_glucose"] }`, Health metric
  names in snake_case). A source declares what it brings in; the host keeps
  nothing else.
- **`Fetch`** (a trait, `BoxFuture` methods as `CalendarProtocol` has):
  - `sign_in(net, form, choice, previous) -> SignedIn` where `SignedIn` is
    `Done { state, name }` or `Choose(choices)`. `form` is the fields the
    person typed, keyed as `info.signIn.fields` declares, and never prints a
    value; `previous` is the stored state when signing in again (to keep the
    followed person).
  - `fetch(net, &mut state, now) -> Batch`. The host seals `state` again when
    the source changed it (a renewed session), whatever the fetch's outcome,
    unless the source panicked or hung (then the half-changed state is
    dropped).
- **`Import`**: `read(content, zone) -> Batch`. No network.
- **`Batch { readings, skipped, rejected }`**, each `Reading` a metric name,
  start, end, value, unit, device and UTC offset: plain data, not core's
  `HealthBatch`, so a source never sees the vault's types.
- **`ConnectorError { kind, words }`**, `kind` one of `NeedsPerson` (a
  refused password, terms to accept: never asked again until the person
  signs in again), `Refused` (bad input), `Limited { at_least }`,
  `Unavailable { at_least }`, `Unreachable`, `Failed`. The host turns these
  into the source's status, the backoff and the command's error code.
- **`Net`** (a trait), the only way a source reaches anything: `send(NetRequest)
  -> NetResponse`. The host's (`HostNet`, reqwest): https only, the host
  exactly one of `info.hosts`, no port, no user info, no `Host`/`Cookie`/
  proxy headers, no redirects followed (a 3xx comes back with no body),
  answers capped at 4 MB, the shared timeouts and Jatayu's user agent.
- **`testing`** (feature `testing`): `FakeNet`, an in-memory `Net` that keeps
  the same rules and records what was asked, so a source's tests never open
  a socket; `catch_panic`; and **`conformance`**, the checks every source
  passes (below).
- **`contract.json`** is the schema of everything that crosses, snapshot-
  tested. `CONTRACT_VERSION` is 0: unstable, in-tree only, changed in any
  commit that needs to, but never by accident.

### Service: `jatayu_service::health::connectors`

- **`Registry`**: every connector the app knows, native ones included (they
  only describe themselves; their data still comes in their own way), and
  every source this build carries (`sources()`, one line per `source-*`
  feature). A source whose `SourceInfo` does not make a `ConnectorInfo` is
  logged and left out. `registry()` is the process's; tests build their own
  with a `FakeNet`. A fetched source whose connector is not in the registry
  is noted on its card ("Jatayu has no connector called x") and left alone.
- **`intake(info, batch)`**: the one place a `Batch` becomes a `HealthBatch`.
  A reading of a metric the source did not declare in `writes`, or one
  Health does not know, refuses the whole batch ("... sent readings it did
  not say it would; nothing was kept.").
- **`guarded(info, limit, || call)`** and **`read_guarded`**: every call into
  a source runs inside `catch_unwind` (around both the call and its future;
  a source can panic before it returns one) and a time limit: 2 minutes to
  sign in, 5 to fetch, 5 to read a file (on a blocking thread). A panic or
  a hang is that source's `Failed` error, said with its name; the release
  build unwinds rather than aborts so that this works.
- **The fetcher** (`fetcher.rs`): one loop for every `Fetch`.
  One supervised task (`health-connectors`), one turn lock per source
  shared with Sync now, due `everyMinutes` after a success, backoff 1, 2, 5,
  10, 20, 30 minutes raised to what the error says, an outage said once as a
  notification titled with `info.name`, a source that needs the person left
  alone. The loop announces only a problem starting or ending, never new
  readings: a reload counts as somebody at the vault, so announcing every
  few minutes would keep the vault from locking itself.
- **Commands** (replacing the three Libre ones):
  - `health_connectors` → `ConnectorInfo[]` (Health, read)
  - `connect_health_source { connector, fields, choice?, sourceId?, name? }`
    → `HealthConnect` (needs `all`: it seals a password for an account
    elsewhere). Fields are checked against the form: only declared keys,
    required ones present, none longer than its `maxLen`.
  - `sync_health_source { id }` → `HealthIngestReport`
  - `import_health_file { connector, content, tz?, sourceId? }` →
    `HealthIngestReport`, capped by `info.import.maxBytes`, filed in batches
    under the source named, else the connector's one, else a new one called
    `info.name`.
  - `save_health_source` refuses a new source whose connector is not in the
    registry or is fetched.

### Interface

Reads `health_connectors` with the sources and draws from it:

- **Sources**: a "Connect <name>" button for each fetched connector, opening
  `HealthConnectorSignIn.svelte` drawn from `info.signIn` (fields, steps,
  then the choices when the answer has them). A card's icon and subtitle are
  its connector's `icon` and `describe`; a fetched source's card has Sync now
  and, when it needs the person, Sign in again.
- **Import**: one `HealthConnectorImport.svelte` per imported connector,
  drawn from `info.import`, under the Apple export's.
- No `'libre'` anywhere in the interface.

## Five guarantees, and what checks each

A source crate is not a sandbox: it is Rust compiled into the app. What the
checks below catch is a mistake (a source that reaches for a file, keeps a
reading it should not, or panics), not a source written to do harm. That
needs a real boundary, which is the plugin question below.

| Guarantee | Checked by |
|---|---|
| **1. It reaches nothing but `Net`.** | `jatayu-service/tests/sources.rs` reads `cargo metadata` and, for every `jatayu-source-*` crate: direct dependencies only from `jatayu-sources`, `serde`, `serde_json`, `jiff`, `sha2`; no build dependencies, no `build.rs`; no `std::fs`/`net`/`process`/`env`/`os`, `core::arch`, `extern crate`, `#[path]`, `include!`, `#[link]`, `#[no_mangle]` or `unsafe` in its code; `#![forbid(unsafe_code)]` in `lib.rs`; a `clippy.toml` banning the std file, socket, process and environment calls and `jiff`'s `TimeZone::get`/`system` (which read the disk). |
| **2. It writes only what it declared.** | `intake` refuses a batch with any undeclared metric; `conformance::writes_only_declared`; the registry calls a source that declares nothing a problem. |
| **3. A panic or hang is an error on that source alone.** | `guarded` and `read_guarded`, with tests for a panic before the future exists, one inside it, and a hang; the fetcher test that a panicking fetch keeps neither its readings nor its half-renewed state. |
| **4. It holds only its own secrets.** | The host hands a source its own sealed state and its own form, nothing else; `Form` and `SignedIn` never print a value; conformance signs in with a sentinel password and checks it never comes back in an error, a path or a query. |
| **5. The contract changes only on purpose, and every source keeps it.** | `contract.json` snapshot (`UPDATE_CONTRACT=1` to accept a change); `every_source_this_build_carries_passes_conformance` in the service runs `conformance` on each source the registry holds: its description is sound, an unreadable state is a `NeedsPerson` that leaves the state alone and sends nothing, a refused sign-in is an error that does not repeat the password, garbage files are refused or empty, never a panic, the same each time and never echoed. |

A new source is: a `crates/jatayu-source-<name>` crate (copy Libre's
`Cargo.toml`, `clippy.toml` and `forbid`), a `source-<name>` feature in the
service, and one line in `connectors::sources()`. Its tests use `FakeNet`
and call `conformance` themselves; the service runs it again.

## Plugins, later

A plugin would be one more `Registry` entry whose `SourceInfo` comes from a
manifest and whose `Fetch`/`Import` forwards the same plain data (form,
choice, state, batch) to wherever it runs, handing it the same `Net`. The
contract is already shaped for that: everything that crosses serialises.
Where plugins run is still open; **WebAssembly components** (wasmtime, a WIT
world mirroring `Fetch`/`Import`, `Net` as a host import) are the
recommendation, since only a sandbox turns the five guarantees from checked
habits into rules. An MCP server through Connections was weighed and set
aside: it does its own networking, so `hosts` would be a promise, and
Connections are the app reaching out, not data coming in.

The contract is not frozen at 1 yet because one source is not enough to
know it. Open before it is:

- **Records with identity.** Health readings are append-only and keyed by
  time. A source of tasks, books or places needs an external id, edits,
  deletions and knowing which fields it owns.
- **OAuth.** Libre signs in with a password; most services want a browser
  sign-in, which the host would run and hand the source a token.
- **Large and binary imports.** `read` takes a `String` capped at 64 MB; an
  Apple-sized export or a zip needs a stream.
- **Pushed sources.** Webhooks or a phone sending in, rather than a timer.
- **Packaging.** Signing, updates, what a person is told when installing
  one, and the runtime itself.

## Ownership

| Part | Files |
|---|---|
| Contract | `crates/jatayu-sources/**` |
| FreeStyle Libre and LibreView | `crates/jatayu-source-libre/**`, and the specifics in [libre.md](libre.md) |
| Core data | `jatayu-core/src/health/connector.rs`, `vault/health/data.rs` |
| Host: registry, `HostNet`, intake, guard, fetcher, commands | `jatayu-service/src/health/connectors/**`, `domains/health.rs` |
| The checks on every source | `jatayu-service/tests/sources.rs` |
| Interface | `HealthSources.svelte`, `HealthConnectorSignIn.svelte`, `HealthConnectorImport.svelte`, `HealthSettingsPanel.svelte`, `lib/health.svelte.ts`, `lib/health.ts`, `lib/mock-health.ts`, `lib/types.ts` |
