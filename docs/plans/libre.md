# FreeStyle Libre in Health

A plan, written 15 December 2026 against `a7af8f82`. Health's first **fetched**
connector: glucose from a FreeStyle Libre sensor, fetched from Abbott's
LibreLinkUp every few minutes while the vault is unlocked, plus LibreView's
CSV export for the history LibreLinkUp does not reach.

Both live in their own crate, `jatayu-source-libre`, written against the
contract in [health-connectors.md](health-connectors.md): Libre is a `Fetch`
(`src/linkup/`), LibreView an `Import` (`src/libreview.rs`), and the pure
readers for both are `src/read.rs`. The application carries the crate
behind the service's `source-libre` feature and names it in one line of
`connectors::sources()`; nothing else in it says Libre. This page is what is
particular to Abbott's services.

## Why LibreLinkUp

Abbott has no API for the person wearing the sensor. LibreView's partner API
is for clinics and approved partners. What a person can use is
**LibreLinkUp**: the Libre app (FreeStyle LibreLink, Libre 3, the newer
"Libre" app) shares readings with *followers*, and the LibreLinkUp app reads
them from Abbott's servers. Jatayu signs in as such a follower. Every
maintained open-source client (Nightscout's `nightscout-librelink-up` and
`nightscout-connect`, GlucoDataHandler, `pylibrelinkup`, Sukrara) does the
same.

**It is unofficial.** Abbott changed it twice in a year (October 2025: minimum
app version and the `Account-Id` header; April 2026: LibreLinkUp 5 with an
encrypted transport that the 4.x protocol still sidesteps). It can stop
working on any day with no way round it. The connector says so plainly when
it does, and the rest of Health is unaffected.

### What the person sets up

1. In the Libre app on their phone: **Connected Apps → LibreLinkUp → Add
   connection** (menu names vary by app), and invite an email. Their own
   email works.
2. Install **LibreLinkUp** once, sign in with that email, accept the
   invitation and Abbott's terms.
3. In Jatayu: Settings → Health → Sources → **Connect FreeStyle Libre**, the
   same email and password.

## What arrives

- **Every five minutes**, `GET /llu/connections/{patientId}/graph`: the last
  ~12 hours at 5-minute spacing (`graphData`) plus the live reading
  (`connection.glucoseMeasurement`, updated each minute). All of it is
  `BloodGlucose`, mg/dL (`ValueInMgPerDl`), filed through
  `Vault::ingest_health`; a reading already here is a duplicate, so the
  overlapping twelve hours cost nothing.
- **Time**: `FactoryTimestamp` is UTC (`M/D/YYYY h:mm:ss AM|PM`, always US
  order); `Timestamp` is the phone's local clock in the same format. The
  sample starts at `FactoryTimestamp` **with the seconds dropped**, so a
  LibreView export's minute-resolution reading of the same moment is the
  same sample. The UTC offset is `Timestamp − FactoryTimestamp`, rounded to
  15 minutes and kept only within ±14 h.
- **Device**: the reading's `device` is `"FreeStyle Libre"`. LibreLinkUp's
  product-type numbers (`sensor.pt`) are not documented well enough to name
  a model from, and only cumulative metrics rank devices.
- A source whose sensor ended, or whose phone stopped sharing, goes quiet;
  Today and the daily quiet-source notice say so ("No glucose from …").

### LibreView CSV (history)

libreview.com → Glucose History → **Download glucose data** (behind a
captcha, so a person downloads it). Read by `read::libreview_csv` in
`jatayu-source-libre`:

- UTF-8, maybe with a BOM, CRLF or LF. Line 1 is metadata
  (`Glucose Data,Generated on,…` or its translation); the header row is the
  first row whose fourth cell is a record-type heading or whose cells
  include `Device Timestamp` / `Record Type`; read **by position** after
  that, since headings are translated:
  `0 Device, 1 Serial Number, 2 Device Timestamp, 3 Record Type, 4 Historic
  Glucose, 5 Scan Glucose, …, 14 Strip Glucose, 15 Ketone`.
- Units from the header text of column 4 (`mmol/L` anywhere in it → mmol/L,
  else mg/dL).
- Record types: **0** historic, **1** scan, **2** strip (finger-stick) →
  `BloodGlucose`; **3** ketone, **4** insulin, **5** food, **6** notes →
  counted in `skipped` (`"ketone"`, `"insulin"`, `"food"`, `"notes"`); any
  other type → `skipped["record type N"]`. A row whose value is empty or not
  a number (`LO`, `HI`) → `rejected`.
- `Device Timestamp` is local wall time **without a zone**, in the account's
  locale: `DD-MM-YYYY HH:MM`, `MM-DD-YYYY h:mm AM`, `YYYY-MM-DD …`, with `-`,
  `/` or `.`. The order is decided once per file: the one under which every
  row parses, and of those, the one whose newest reading is not in the
  future; `DD-MM` wins a tie (Abbott's default outside the US). Placed in
  the zone the command was given (the window's own); a time the clock skips
  is moved forward, a repeated one takes the earlier.
- Device column → the reading's `device`, cut to 100 characters.

## Security

As Money's Plaid client, with LibreLinkUp's specifics:

- **Fixed hosts.** `https://api.libreview.io`, and per region
  `api-<r>.libreview.io` for `ae ap au ca de eu eu2 fr jp la us`;
  `api.libreview.ru` for `ru`; `api-cn.myfreestyle.cn` for `cn`. A region
  LibreLinkUp names that is not in the table is refused ("LibreLinkUp sent
  this account to a region Jatayu does not know: …"). The region is stored
  in the sealed sign-in only after the table accepted it, so a stored value
  cannot point the password anywhere else. The same hosts are Libre's
  declared `hosts`, so the `Net` it is handed refuses any other even if the
  table were wrong. Requests always go to the table's real URLs; tests hand
  the source a `FakeNet` that answers for those hosts in memory, so nothing
  in the crate can be pointed at another address.
- **No redirects, https only**: `Net`'s rules; a 3xx is an error here.
- **The password only in the sign-in's JSON body**, never a URL, never
  logged, never in an error. The token in `Authorization: Bearer`, the
  account hash in `Account-Id`. Nothing logs a request, an answer or a
  header; errors are LibreLinkUp's own few words or ours.
- **Answers size-capped** (4 MB) before parsing, by `Net`.
- **The sign-in is sealed** as the source's connector state
  (`record_secrets`, owner kind `health-connector`, owner = the source id):
  email, password, region, patient id, the session token and its end, the
  account hash. Opaque to everything but Libre's connector;
  `Vault::connector_state` is the one door; deleting the source deletes it
  first.
- **Scope**: `connect_health_source` wants `all` (it plants a password, as
  the food-lookup key does); `sync_health_source` and `import_health_file`
  want `health`. No command answers the email or password.

## Talking to LibreLinkUp

Headers on every request: `product: llu.android`, `version: <v>`,
`Accept: application/json`, `Content-Type: application/json`,
`cache-control: no-cache`; after sign-in `Authorization: Bearer <token>` and
`Account-Id: <sha256 hex of data.user.id>`. `<v>` starts at **4.17.0**; a
`403` (or any status) with body `{"status":920,"data":{"minimumVersion":"x.y.z"}}`
is retried once with that version, if it is three dot-separated numbers of
at most 4 digits each, and the version kept for the rest of the process.

| Call | Path | Notes |
|---|---|---|
| sign in | `POST /llu/auth/login` `{"email","password"}` | `status:0` → `data.user.id`, `data.authTicket.{token, expires (epoch s)}`. `data.redirect:true` + `data.region` → same POST at that region's host, at most 2 hops. `status:2` or HTTP 401 → **bad sign-in**. `status:4` (`data.step.type` = `tou`/`pp`/`verifyEmail`) → **terms to accept**: never accepted on the person's behalf. HTTP 429 or `status:429` → **locked/limited** (`data.data.lockout` seconds, or `Retry-After`). HTTP 911 or `status:911` → **maintenance**. |
| who | `GET /llu/connections` | `data[]` of connections: `patientId`, `firstName`, `lastName`, `sensor`, `glucoseMeasurement`. Empty → "this account follows nobody yet". |
| readings | `GET /llu/connections/{patientId}/graph` | `data.connection`, `data.activeSensors`, `data.graphData[]`. `401` → the session ended: sign in again once, then retry once. |

The session is reused until 5 minutes before `expires`. A fetch that signed
in again leaves the new session in its state, and the fetcher seals it
whatever came after.

| LibreLinkUp says | `ConnectorError` | So |
|---|---|---|
| bad sign-in, terms to accept | `NeedsPerson` | never asked again until the person signs in again |
| follows nobody, not that person | `Refused` | said under the form |
| locked / limited | `Limited { at_least: 10 min or what it said }` | backoff |
| maintenance | `Unavailable { at_least: 15 min }` | backoff |
| not reached, timed out | `Unreachable` | backoff |
| anything else | `Failed` | backoff |

Signing in: from the default host, `GET /llu/connections`; a `choice` must be
one of the people followed; signing in again keeps the person the source
followed when still followed; one person is taken; several and no choice
answer `Choose` with their names. A new source is named after the person.

## The rest is the contract's

The schedule (every 5 minutes, backoff, the turn lock), the notices, what is
announced and why the loop never announces new readings, the commands, the
sign-in form and the import section are all the shared connector machinery:
see [health-connectors.md](health-connectors.md). What Libre gives it is its
`SourceInfo` (`linkup::info()`, `libreview::info()`): names, the setup
steps, the two fields, `writes: ["blood_glucose"]`, `quietWords: "glucose"`
and a hint for the quiet notice.

Checked in a headless browser on the mock (Dec 15) before the move to the
contract: wrong password, an account following two people (`family` in the
email), Sync now, the needs-sign-in card and Sign in again, a CSV import.

## Not here

- Accepting Abbott's terms on the person's behalf.
- LibreLinkUp 5's encrypted protocol.
- The logbook (alarm events), insulin and carbohydrate rows of the export.
- Alarms of any kind: the Libre app's own stay the safety alarm.
- Dexcom (Share has the same shape; a `jatayu-source-dexcom` crate when
  wanted).
