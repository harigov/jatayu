# Body composition: scans, worked-out figures and healthy ranges

Plan written Dec 20 2026, on main 16fdc4f4. Built by agents (opencode
DeepSeek for Rust, Sonnet for the interface) against contracts the
supervisor laid and compiled first; reviewed, integrated and shipped by the
supervisor.

## What was asked, and what was decided

Hari showed a Whoop body-scan report (a DEXA scan: body fat %, visceral fat,
lean mass index, bone density, resting metabolic rate, limb lean mass,
regional and left/right breakdowns, "X% of people" bars) and asked what of
it Jatayu could work out or read. The answer, and Hari's go-ahead on these
five:

1. **DEXA reports become Health readings, not only lab rows.** A scan report
   added as a Health document is read by the existing extraction; when the
   person accepts the results, the whole-body figures are also filed as
   readings under the source **"Body scan"**: body fat %, lean mass, and two
   new metrics, **visceral fat** (kg) and **bone density** (g/cm²). A scan is
   a measurement: it beats an estimate taken within a day of it.
2. **Photo check-ins are anchored to the last scan.** When a scan is newer
   than the last check-in, the photo estimate starts from the scan's body
   fat and is asked only what changed since.
3. **Lean mass index and resting energy are worked out**, and give
   **suggested calorie and protein targets** the person may take with one
   click. Nothing changes their targets unless they take them.
4. **Waist-to-height** is the everyday sign of visceral fat between scans.
5. **Healthy-range bands**, not percentiles. A meter against a band says
   where to head; "bottom 1%" reads as a verdict, which cuts against the
   motivation-first aim of the body work (see `body-checkins.md`).

Left out on purpose: regional (arms/trunk/legs) and left/right figures (the
kind of precision Hari asked to be consulted on first), limb lean mass and
bone density estimated without a scan (the error is larger than the change
being tracked), body fat from the tape-measure formula (a third estimate
that disagrees with the photo one), percentiles, and a scan-image viewer
(the document already keeps the pages).

## Where it shows

A fifth lens on the body console, **Composition**, beside Muscles, Recovery,
Pain and Growth:

- **Left: "Composition".** Body fat, lean mass index and waist-to-height, each
  a row with its value, a standing word and a thin meter whose healthy band
  is drawn and whose marker is the value; under the rows, who the ranges are
  for ("Ranges for men 40–59"). A figure without a range (visceral fat, bone
  density) is a plain row with its trend.
- **Right: "Last scan"** (date; lean mass, visceral fat and bone density with
  trends; an **Add a scan report** button that adds a Health document, reads
  it, and opens it for review) and **"Energy"** (resting energy and how it
  was worked out, average active energy, and the suggested daily calories
  and protein beside the person's current targets, with **Use these**;
  captioned "For keeping your weight steady").
- **The body:** the abdominals are tinted by the waist-to-height standing.
- Where figures are missing, one plain line says what would fill them
  ("Add your height and birth date in Settings to see ranges.").

Wording: "estimate" for anything not from a scan; a source line under each
figure ("From your scan on Dec 6", "Estimated from photos on Dec 18",
"From Withings", "Worked out from your weight and body fat"). Never
"diagnosis", never alarming words; "Raised" and "High" for body fat and
waist-to-height above range, "Typical" for lean mass in range.

## The rules (`crates/jatayu-core/src/health/composition.rs`)

All values canonical: percent 0–100, kg, metres, g/cm², kcal. Every input
value that is not finite or not positive is ignored. `same(a, b)` below is
"the same source name, without regard to case or surrounding space"
(`chunk.rs`'s `same_source`; copy it if it is private).

### Body fat

Candidates: the latest `BodyFat` reading from any source (a **scan** when
its source is `SCAN_SOURCE`, else a **reading** whose `device` is the
source), the latest scan `BodyFat` (from `inputs.scans`), and the newest
check-in body fat (**checkin**). The newest by time wins; but when a scan
exists and the winner is not a scan and is within `SAME_DAY_SECS` of the
scan, the scan wins. `previous` is the reading's own `previous`; a check-in
has none. Bands: `body_fat_bands(sex, age)`.

`body_fat_bands` (Gallagher et al., Am J Clin Nutr 2000; the healthy range is
the band matching BMI 18.5–25, "well above" the one matching BMI 30). Needs
both sex and age; under 18 is `None`; 18–39 uses the 20–39 row, 80 and over
the 60–79 row. `basis` is "Men 20–39" (en dash) and so on.

| Sex | Age | low | high | very_high | min | max |
|---|---|---|---|---|---|---|
| Male | 20–39 | 8 | 19 | 25 | 3 | 40 |
| Male | 40–59 | 11 | 21 | 28 | 3 | 40 |
| Male | 60–79 | 13 | 24 | 30 | 3 | 40 |
| Female | 20–39 | 21 | 32 | 39 | 10 | 50 |
| Female | 40–59 | 23 | 33 | 40 | 10 | 50 |
| Female | 60–79 | 24 | 35 | 42 | 10 | 50 |

### Lean mass

1. When body fat came from a scan and a scan `LeanBodyMass` lies within
   `SAME_DAY_SECS` of it: that (source scan).
2. Else the latest `LeanBodyMass` reading, when it is no older than the body
   fat figure (or there is no body fat): that (scan or reading by source).
3. Else, with a weight and a body fat: weight x (1 - body fat / 100), source
   **worked**, `at` the later of the two.
4. Else the latest `LeanBodyMass` reading, however old.
5. Else `None`.

(A scan's "lean mass" leaves out bone; weight x (1 - fat) keeps it. The
difference, two or three kilograms, is smaller than an estimate's error and
is accepted.)

### Lean mass index

Lean mass / height², source worked, `at` the lean mass's. Bands
`lean_mass_index_bands(sex)`: men min 13, max 27, low 17, high 22, no
very_high, basis "Men"; women min 11, max 23, low 15, high 19, basis
"Women". (Low is the ESPEN low fat-free-mass index; the high end is a
trained build, not a risk.)

### Waist-to-height

Latest `WaistCircumference` / height, source worked, `at` the waist's.
Bands: min 0.35, max 0.75, low 0.4, high 0.5, very_high 0.6, basis "Adults".

### Visceral fat, bone density

The latest reading of each, scan or reading by source, with `previous`. No
bands.

### Standing

`value < low` Below; `value <= high` Within; `very_high` set and
`value >= very_high` WellAbove; else Above.

### Resting energy and the targets

- `resting_energy`: with lean mass, Katch-McArdle `370 + 21.6 x lean` (method
  LeanMass); else with weight, height, age and sex, Mifflin-St Jeor
  `10 x kg + 6.25 x cm - 5 x age + 5` (men) or `- 161` (women) (method
  Profile); else `None`. Not rounded. A result that is not positive is
  `None`. As a figure: source worked, `at` the lean mass's or the weight's.
- `active_energy`: passed through from the inputs.
- `suggested.kcal`: with resting energy, `(resting + active) x 1.1` when there
  is active energy (the 10% is digestion), else `resting x 1.375`; rounded
  to the nearest 50.
- `suggested.protein_g`: `2.0 x lean mass`, else `1.6 x weight`; rounded to
  the nearest 5.

### Last scan, gaps

`last_scan` is the newest `at` among `inputs.scans`. `gaps`, in enum order,
each once: Sex (no sex), BirthDate (no age), Height (no height), Weight (no
weight reading), BodyFat (no body fat figure), Waist (no waist reading).

### `scan_reading(lab)`: which reviewed results are scan figures

Only a result with a finite `value`. On the lower-cased name (and unit):

- Refuse any name with a regional or non-total word: arm, leg, trunk,
  android, gynoid, left, right, head, rib, pelvis, spine, hip, femur, femoral,
  neck, l1, l2, l3, l4, appendicular, limb, index, ratio, z-score, t-score,
  percentile, rank, area, volume, change, bmc (so "Lean + BMC" is refused),
  "+".
- **BodyFat**: the name has "fat" and not "visceral" or "vat", and the unit
  is `%` (or the name has "%" or "percent"). Value through
  `units::to_canonical(BodyFat, v, "%")`.
- **VisceralFat**: the name has "visceral" or the word "vat"; the unit must
  convert as a mass (`to_canonical(VisceralFat, v, unit)`); an empty unit is
  refused (pounds and kilograms cannot be told apart).
- **LeanBodyMass**: the name has "lean" or "fat-free"/"fat free" or the word
  "ffm"; the unit must convert as a mass; empty refused.
- **BoneDensity**: the name has "bmd", "bone mineral density" or "bone
  density"; the unit must convert (`g/cm²` and its spellings); empty
  refused.
- The converted value must lie inside the metric's `info()` min..max.

## The vault (`crates/jatayu-core/src/vault/health/`)

- `health_latest_from(metrics, on, source)`: as `health_latest`, filtered to
  one source, looking back at most `SCAN_LOOKBACK_DAYS = 1100` days before
  the end of `on` (a scan older than about three years is not a current
  figure, and the walk back must stay bounded on a series with years of a
  scale's readings).
- `body_composition(on)`: gathers `CompositionInputs` -- sex and age (on
  `on`) from the profile; height from `profile.height_cm` / 100 else the
  latest `Height`; `latest` = `health_latest` of Weight, BodyFat,
  LeanBodyMass, WaistCircumference, VisceralFat, BoneDensity; `scans` =
  `health_latest_from` of BodyFat, LeanBodyMass, VisceralFat, BoneDensity
  under `SCAN_SOURCE`; `checkin` = the newest check-in at or before the end
  of `on` with a body fat; `active_energy` = the mean of the non-zero days of
  `health_daily(ActiveEnergy, Sum, on - 13 days, on, "")` -- and calls
  `compose`.
- **Scan readings follow the results they came from.** They are a
  projection of the results read out of reports (a `document_id`, or
  `origin: Extracted` for one kept after its report was deleted): each day
  a metric has such results gets one reading, the first result's in the
  order they were read (ids are UUIDv7), and a day with none gets none.
  Every change to results calls `refile_scan_readings` with the (metric,
  `collected`) pairs it touched, inside the same `write_in`: it removes
  every `SCAN_SOURCE` reading of those pairs, found by the local day each
  was filed under (its start moved by its own `offset_min`, so a zone
  change since does not lose it), then files the first standing result of
  each pair through `Intake::new(SCAN_SOURCE)` + `file_samples`. The
  instant is `collected_at` when it falls on `collected` in the person's
  zone, else noon that day. Called by accepting results (in one go or
  several), editing, deleting and restoring a result, and deleting a
  document with its results. So a report that lists a figure twice, or is
  read twice, gives one reading a day and deleting either copy leaves the
  other's, and a report's history table files each earlier scan on its own
  day. (First built as incremental file/unfile on exact metric, instant
  and value; the review found that lost or doubled readings with
  duplicate figures, second acceptances, restores, detached results and
  zone changes.)
- **No tombstones for scan readings.** Tombstones stop a device's re-push
  bringing a deleted sample back; scan readings are filed here from a
  document and are never re-pushed, so deleting one leaves none -- exactly
  as for samples typed here (`typed_here`). Without this a value corrected
  and then corrected back could never be filed again.

## The service and the assistant

- Command `health_composition { date } -> BodyComposition` (scope Health,
  Read) -- already wired; it calls `Vault::body_composition`.
- **Extraction** (`jatayu-service/src/health/extract.rs`): the system prompt
  also covers body-composition and bone-density scans (DEXA, bioimpedance):
  list the whole-body totals the report prints -- total body fat %, total fat
  mass, total lean mass, visceral fat (VAT) mass, total bone mineral
  density, T-score and Z-score, resting metabolic rate -- with names and
  units as printed and panel "Body composition"; leave out per-region rows
  (arms, legs, trunk, android, gynoid, left, right). The empty-list rule
  stays for documents with neither lab results nor scan figures.
- **Check-in estimate** (`jatayu-service/src/health/body.rs`): when the newest
  `SCAN_SOURCE` body fat (`health_latest_from`) is newer than the last
  check-in (or there is none), the text says "A body scan (DEXA) on {date}
  measured body fat {x.x} %. That is a measurement: start from it rather than
  the last check-in, and move it only as far as the photos show a change
  since that date." When the model then gives no body fat, the estimate's
  body fat is the scan's. The anchor decision is a pure helper with tests.
- **Assistant** (`jatayu-core/src/agent/tools/health.rs`):
  - `log_health_reading` accepts `visceral_fat` and `bone_density`
    (`LOGGABLE`).
  - New read tool **`body_composition`** (optional `date`, default today),
    built exactly like the nearest Health read tool: the figures in the
    person's display units (`units::display_unit`), each with its standing
    word, range and source; resting energy and how it was worked out;
    suggested targets beside the current ones; the last scan's date; the
    gaps; and the line "Ranges are adult population ranges, not a
    diagnosis; bone density and visceral fat are judged by a doctor against
    the scanner's own references."

## The interface

- Types, the API wrapper `api.healthComposition(date)`, the metric tables
  (`health.ts`) and the mock (`mock-health.ts`, `health_composition`) are
  already written.
- `HealthBody.svelte`: the Composition lens and its panels (markup there,
  like the other lenses, so the console's scoped styles apply); the
  abdominal tint; reload the composition when the lens opens and after
  results are accepted.
- `ui/src/lib/composition.ts`: pure helpers -- standing words per figure,
  source lines, meter geometry from `Bands`, formatting in display units,
  the gaps line, the "Use these" patch -- with `ui/scripts/composition.test.mjs`.
- `HealthReadingDialog.svelte`: visceral fat and bone density can be typed.
- `HealthLabReview.svelte`: when results in review are scan figures, one line
  says "Body fat, lean mass, visceral fat and bone density from this report
  also go to your body readings."

## Ownership

| Agent | Files | Model |
|---|---|---|
| A1 | `crates/jatayu-core/src/health/composition.rs` | opencode DeepSeek |
| A2 | `crates/jatayu-core/src/vault/health/composition.rs`, `vault/health/data.rs`, `vault/health/care.rs`, new `crates/jatayu-vault/tests/health_composition.rs` | opencode DeepSeek |
| B | `crates/jatayu-service/src/health/extract.rs`, `crates/jatayu-service/src/health/body.rs`, `crates/jatayu-core/src/agent/tools/health.rs` | opencode DeepSeek |
| C | `ui/src/components/HealthBody.svelte`, `HealthReadingDialog.svelte`, `HealthLabReview.svelte`, new `ui/src/lib/composition.ts`, new `ui/scripts/composition.test.mjs` | Sonnet |
| Supervisor | everything else: contracts, snapshots, `gen:api`, docs, integration, review, ship | |

## Delivered

All four agents finished. Their Rust compiled at first build with no errors
or warnings (one clippy lint, a type alias). Review and fixes after them:

- `scan_reading` read "Fat-Free Mass" as a fat figure and dropped it; lean
  mass is now asked first.
- Restoring a deleted scan result did not bring its reading back.
- The external code review found six ways the readings lost track of their
  results when filed and removed one by one. Those six cases are listed
  under the vault section above. That moved the readings to a projection
  of the standing results, with a test for each case in
  `crates/jatayu-vault/tests/health_composition.rs`.
- Interface: the Last scan panel no longer repeats "from your scan" on
  each row, and "Use these" sits beside "Suggested each day" so it stays
  on screen in the console.

Still open, left on purpose: the assistant's `body_composition` tool always
gives resting energy in kcal, while its suggested target follows the kJ
setting.
