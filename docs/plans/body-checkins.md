# Body check-ins: a body that looks like you, and grows with you

Plan written Dec 18 2026, after health v2 shipped (main 974e5d6b). Built in
four phases by an agent, each reviewed by the supervisor.

## What the person asked for, and what was decided

Hari asked whether people could upload a photo of their body, have AI work
out the size of each muscle group, and see the 3D body on the Health
dashboard change to match -- or set it themselves -- with body fat taken in
too. Then:

> "It's for tracking as well as a body that looks like us. I should be able
> to track how much growth I have seen over the weeks/months. It need not be
> accurate -- it's mostly for motivation."

> "The photo check-in with automated extraction is given precedence. We want
> to make it as easy as possible to input information without overwhelming
> the user."

So:

- **A body check-in is a few photos** (front; side and back optional). A
  vision model reads them, **compared with the previous check-in's photos**,
  and proposes body fat and the size of nine muscle groups. The person sees
  the proposal, may nudge it, and saves. That is the whole input. Consistency
  beats accuracy: the model is asked what *changed*, and to leave unchanged
  groups exactly where they were.
- **Everything else is optional and out of the way**: hand-set sizes (the
  same sliders, without photos), tape measurements (girths), and smart-scale
  readings. None is asked for up front.
- **The chat works too**: sending photos to the assistant with "body
  check-in" saves one.
- **The body is shaped by the check-ins** -- nine local muscle shapes on the
  mesh, body fat for overall fat -- and can be drawn **as it was on any
  date**.
- **A Growth lens** shows change over a period: the earlier body as a faint
  outline round the current one, the groups that grew glowing, a row per
  group, body fat and girth changes, and the first and latest photos side by
  side.
- **A reminder** every few weeks (default four) once someone has checked in.
- Photos are kept as progress photos, sealed in the vault, each deletable.
  They go to a model only when a check-in is read.
- Not accurate, and never said to be: the UI calls the numbers estimates.

## The nine size groups

| Group (`SizeGroup`) | Label | MakeHuman targets (CC0, pinned commit) | Body regions it colours |
|---|---|---|---|
| `chest` | Chest | `torso/torso-muscle-pectoral-{incr,decr}` | chest |
| `back` | Back | `torso/torso-muscle-dorsi-{incr,decr}` | lats, middleBack |
| `shoulders` | Shoulders | `armslegs/{l,r}-upperarm-shoulder-muscle-{incr,decr}` | shoulders |
| `arms` | Arms | `armslegs/{l,r}-upperarm-muscle-{incr,decr}` | biceps, triceps |
| `forearms` | Forearms | `armslegs/{l,r}-lowerarm-muscle-{incr,decr}` | forearms |
| `waist` | Waist | `measure/measure-waist-circ-{incr,decr}` | abdominals |
| `glutes` | Glutes | `buttocks/buttocks-volume-{incr,decr}` | glutes |
| `thighs` | Thighs | `armslegs/{l,r}-upperleg-muscle-{incr,decr}` | quadriceps, hamstrings, adductors, abductors |
| `calves` | Calves | `armslegs/{l,r}-lowerleg-muscle-{incr,decr}` | calves |

A size is a number in -1..1: each group's apparent size against an average
untrained adult of the same sex and height. For muscle groups: -1 very small,
0 average, +0.5 clearly trained, +1 very muscular. For the waist: -1 very
slim, 0 average, +1 very large. Fixed order as in the table, everywhere.

## How to work (read before every phase)

**"How to work (read before every phase)" in `docs/plans/health-v2.md`
applies here in full** -- read it before every phase: no git writes, cargo
and npm only through `~/.cache/ky-checks/nutri/cargo.sh` and `ui.sh`, the
checklists for every new command, record field and assistant tool, the UI
and chart rules. Additions:

- **Mirror `Meal`.** The check-in is a new record kind built the way `Meal`
  is (a dated record holding sealed Health photos). Wherever `Meal` appears
  -- record kinds, ids, store trait and SQL, file refs (`RefKind`), trash,
  transfer, change events, onscreen, kits, snapshots, fixtures -- the
  check-in appears the same way. `git show 577e0b63 --stat` lists the files
  the last new health records touched. Search for `Meal` and `RecordKind::Meal`
  and decide for each hit.
- **Postgres.** You cannot run Postgres tests. Write the Postgres schema
  golden (`crates/jatayu-store-postgres/tests/fixtures/schema-golden.json`)
  by hand, mirroring the SQLite one and how step 4 (`health_entries`) appears
  in both; the supervisor runs it.
- **Python.** `python3 -I scripts/body/build.py --cache ~/.cache/jatayu-body`
  (numpy only; download new MakeHuman files with the script's own
  `ensure_file`).
- **Do not start vite, Chrome or any server, and kill no process.** The
  supervisor checks the UI in a headless browser after each phase.
- **Report.** At the end of a phase write
  `~/.cache/ky-checks/nutri/body-phase-<n>-report.md`: what you built (files,
  names), where you departed from this plan and why, every check you ran and
  its result, and anything left undone.

---

## Phase 1 -- The check-in record, the estimate, the assistant, the reminder (Rust)

### 1.1 Types (`crates/jatayu-core/src/health/body.rs`, new module)

```rust
/// One of the nine groups the body's shape is sized by (see the plan's table).
pub enum SizeGroup { Chest, Back, Shoulders, Arms, Forearms, Waist, Glutes, Thighs, Calves }
// serde rename_all = "camelCase"; Copy, Ord (fixed order), JsonSchema;
// `SizeGroup::ALL: [SizeGroup; 9]`; `label()`; `regions() -> &'static [BodyRegion]`.

pub enum PhotoView { Front, Side, Back }

pub struct CheckinPhoto { pub file: FileId, pub view: PhotoView }

pub enum CheckinSource { Photos, Hand }

/// A dated look at the body: photos and what was read from them, or sizes set
/// by hand. The 3D body is shaped by the newest one on or before the day drawn.
pub struct BodyCheckin {
    pub id: BodyCheckinId,
    pub at: Timestamp,
    pub offset_min: i16,
    pub source: CheckinSource,
    #[serde(default)] pub photos: Vec<CheckinPhoto>,      // at most 6
    #[serde(default)] pub body_fat_pct: Option<f64>,      // 2..=70
    #[serde(default)] pub sizes: BTreeMap<SizeGroup, f64>, // each -1..=1; a group missing is unknown
    /// The model's one or two sentences on what changed, kept with the record.
    #[serde(default)] pub summary: String,
    #[serde(default)] pub note: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// What a model read from a check-in's photos; the person reviews it before saving.
pub struct BodyEstimate {
    pub body_fat_pct: Option<f64>,
    pub sizes: BTreeMap<SizeGroup, f64>,
    pub summary: String,
    /// Things that made the photos hard to read ("The back photo is too dark").
    pub problems: Vec<String>,
    /// The check-in compared against, if any.
    pub compared_with: Option<BodyCheckinId>,
}
```

`BodyCheckin::validate` (or the vault's save) clamps sizes to -1..1, drops
non-finite values, bounds body fat, caps photos at 6 and refuses duplicate
files. `BodyCheckinId` in `id.rs` like `MealId`. Mirror every touch point of
`Meal` (see How to work): `RecordKind::BodyCheckin` ("bodyCheckin"),
`RefKind::BodyCheckin`, the store trait (`body_checkins(from, to)`,
`get_body_checkin`, `put_body_checkin`, `delete_body_checkin`) and its AAD,
`impl Record` with table `body_checkins`, conformance tests, trash
(`TrashKind`/`Trashed`), transfer (export and import with photos), events
`Kind::BodyCheckin`, schema-golden files, record schema, frozen fixture (one
check-in with one photo, in `support/fixture.rs`).

**Schema step 5** (`crates/jatayu-store-sql/src/schema.rs`): `body_checkins`
(`id TEXT PRIMARY KEY, at_us, created_us, updated_us, data`) with an index on
`at_us`, built exactly like step 4's `mind_entries(d)`; added to `steps` and
to the baseline list; `SCHEMA_VERSION = 5`.

### 1.2 Vault (`crates/jatayu-core/src/vault/health/`)

`list_body_checkins(from: Option<Timestamp>, to: Option<Timestamp>) ->
Vec<BodyCheckin>` oldest first; `save_body_checkin(BodyCheckin)` validating
the photos with `health_files`, tracking refs with
`RefOwner::new(RefKind::BodyCheckin, id)` and releasing photos the save
dropped -- the same steps as `save_meal`; `delete_body_checkin(id)` dropping
refs and releasing its photos, writing the trash entry. Tests: save, list by
range, a photo dropped on re-save is released, delete releases photos, a
non-Health file is refused.

### 1.3 Girth metrics (`crates/jatayu-core/src/health/metric.rs`)

Add seven Body metrics, unit "m", `Discrete`, `Stat::Last`, no Apple/HAE
names (Apple has only waist): `NeckCircumference` (0.2..0.8),
`ChestCircumference` (0.5..2.0), `HipCircumference` (0.5..2.2),
`UpperArmCircumference` (0.15..0.7), `ForearmCircumference` (0.12..0.6),
`ThighCircumference` (0.3..1.2), `CalfCircumference` (0.2..0.8). Names
"Neck", "Chest", "Hips", "Upper arm", "Forearm", "Thigh", "Calf" followed by
" circumference" where the neighbours do. Every place the survey of
`WaistCircumference` touches: `Metric::ALL` (and its count tests), `info()`,
`key()`, the test `ordinal()`, `units.rs` `display_unit` (cm/in like waist)
and its test, the tool's `LOGGABLE` list, `types.ts`, `health.ts`
(`UNIT_KIND`, `DIGITS`, the metric order), `mock-health.ts` entries and
ranges, `HealthReadingDialog` choices (one "Body measurements" group if the
dialog has groups).

### 1.4 The estimate (`crates/jatayu-service/src/health/body.rs`, new)

`pub async fn estimate(svc, vault, photos: Vec<CheckinPhoto>) ->
CommandResult<BodyEstimate>`, built on `photo::model(&vault,
ModelTier::Medium)`, `pictures::prepare` and `photo::ask_with_pictures` (one
request, the forced `submit` tool, `TIMEOUT`).

- Refuse an empty list or more than 3 photos with a plain error.
- **Compare with the last check-in.** Find the newest check-in before now
  that has photos; add up to two of its photos (front first) after today's.
  The text says which pictures are today's and which are from that date, and
  gives that check-in's body fat and sizes.
- Also give: sex, age and height from the profile (when set), and girth,
  waist, weight and body-fat readings from the last 14 days
  (`health_latest`) when present.
- **System prompt** (keep the meaning; tune the wording):
  "You read progress photos for a personal fitness tracker. Estimate body
  fat and how large each muscle group looks. Judge only what the photos
  show. Never comment on attractiveness, never guess who the person is, and
  make no medical claims. Be kind and specific."
- **Instructions in the text:** the scale (as in the plan's table); "When
  earlier photos are given, start from the earlier sizes and move a group
  only as far as it visibly changed -- a month of training is usually 0.05
  to 0.15. A group that looks the same keeps its earlier number exactly.
  Body fat likewise." "Leave out a group you cannot see." "summary: one or two
  sentences to the person, what looks different since the earlier photos
  (or, the first time, what this check-in sets as their starting point);
  encouraging, never about weight loss unless the waist or body fat
  changed." "problems: anything that kept you from seeing well -- light,
  pose, loose clothing, a missing view."
- **Schema:** `{ bodyFatPct: number|null, sizes: { chest?: number, ... },
  summary: string, problems: string[] }`. Read with the same tolerant helpers
  photo.rs uses (`bounded`); clamp; an answer with nothing usable is
  `codes::UNREADABLE` "The photos could not be read. Try again, or set the
  sizes by hand."; a model that cannot see is the existing `CANNOT_SEE` path.
- Unit tests on reading an answer (good, partial, junk, out of range).

### 1.5 Commands (`crates/jatayu-service/src/domains/health.rs`, scope Health)

- `list_body_checkins` Read `{ from?: Timestamp, to?: Timestamp }` → `BodyCheckin[]`.
- `estimate_body_checkin` Read `{ photos: CheckinPhoto[] }` → `BodyEstimate`.
- `save_body_checkin` Write `{ checkin: BodyCheckin }`, change BodyCheckin / Updated.
- `delete_body_checkin` Destructive `{ id }`.

Every-new-command checklist (api.ts wrappers `listBodyCheckins`,
`estimateBodyCheckin`, `saveBodyCheckin`, `deleteBodyCheckin`; `gen-api`;
mock answers; surface/mcp/wire_names/change_events snapshots; `live.test.mjs`
KINDS).

### 1.6 The assistant

In `crates/jatayu-core/src/agent/tools/health.rs`:

- `body_checkins` (Read, `Hears::Strangers` like the other reads): the last 5
  check-ins, newest first, each projected field by field -- date, source,
  body fat, sizes, summary, number of photos. No file ids.
- `check_in_body` (Write, `keeps: Some(Keeps::No)`): params `body_fat_pct?`,
  `sizes` (object of the nine groups, each -1..1, all optional), `summary`,
  `note?`, `pictures` (bool: keep the photos they just sent). Description:
  the person sent photos of their body for a check-in; call `body_checkins`
  first and judge change against the last one, with the same scale and rules
  as 1.4; set `pictures` true. Keeping photos: a plural of `keep_picture` --
  every image attachment of the newest user message from the last 30
  minutes, at most 3, imported sealed as Health files, the first as Front,
  then Side, Back. A photo that fails is reported in the output, never fails
  the check-in; release kept photos if the save fails.
- Catalogue: the health tool tests' lists and counts, the module doc's count,
  `drafting.rs` (a dream may not check in), `turn.rs` (`"check_in_body" =>
  Kind::BodyCheckin`), kits trigger words ("check-in", "check in", "body
  fat", "physique", "progress photo", "gains") with a kits test, mcp
  snapshot.

### 1.7 The reminder

`HealthSettings.body_checkin_weeks: u8` (`#[serde(default = ...)]` 4; 0 is
off). In `crates/jatayu-service/src/health/reminders.rs` `look()`: when it
is on, the person has at least one check-in, the newest is at least that
many weeks old, and it is between 9:00 and 20:00 local, notify once per week
overdue: title "Time for a body check-in", body "It has been {n} weeks. A few
photos keep your progress going.", domain Health, a key from the newest
check-in's id and the weeks overdue (so the in-memory `Announced` sends it
once). Test the decision as a pure function.

### Phase 1 checks

`cargo.sh check` and `clippy -- -D warnings` on every crate you touched
(`--all-targets`); `cargo.sh test` for: `-p jatayu-core --lib health::`,
`--lib vault::health::`, `--lib agent::tools::`, `--features schema --test
schema`; `-p jatayu-store-sqlite --lib` and `--test schema_golden`;
`-p jatayu-vault --test frozen_vault --test health_data --test drafting`
and the tools tests; `-p jatayu-service --lib health::`, `--test surface
--test mcp --test wire_names --test change_events`; `-p jatayu-transfer`
health tests; trash tests that cover health. `ui.sh gen-api`, `ui.sh
types-drift`, `ui.sh svelte-check`, `ui.sh test mock-coverage.test.mjs`,
`ui.sh test live.test.mjs`, `ui.sh test health.test.mjs`.

---

## Phase 2 -- The body's nine shapes and the shape math (Python, TS)

### 2.1 The build (`scripts/body/build.py`)

Add the 18 targets of the plan's table, named `chest_up`, `chest_down`,
`back_up`, ... `calves_down` (incr → `_up`, decr → `_down`), after the 15
existing ones in that order. Download each file with `ensure_file`
(the same pinned commit; add the URLs to the header). For the per-side
targets, add the left and right deltas into one target (applying both is
what MakeHuman does). Each delta goes through the same `style(delta) / 10.0`
as the others, and into the contour lines' deltas too. Sparse writing will
take these local targets on its own; confirm in the build output which are
sparse. Add a debug render `~/.cache/jatayu-body/sizes.png`: the base body
and each group at +1 and -1, front and side.

`ui/scripts/body.test.mjs`: raise the size cap only as far as needed (say
what the glb weighs in the report); keep the checks that every target in
`body.json` names a morph target.

### 2.2 The shape (`ui/src/lib/body.ts`)

- `BodyShape` gains `sizes: Partial<Record<SizeGroup, number>>` (default
  `{}`) and `bodyFatPct: number | null`.
- `morphInfluences` adds `<group>_up = max(0, size)` and `<group>_down =
  max(0, -size)`, clamped; missing groups are 0.
- `bodyFatToWeight(bf, build)`: the weight slider from body fat, neutral 28 %
  feminine to 18 % masculine (`28 - 10 * build`), ±12 points spanning -1..1,
  clamped. When body fat is known it sets `weight` instead of BMI.
- Muscle: lean mass from a reading when present; otherwise, when weight and
  body fat are both known, `weight × (1 - bf/100)` → `muscleFromLean`.
- `shapeFromProfile(profile, readings, today, checkin?)`: a check-in shapes the
  body whether or not "shape from weight" is on (that setting governs only
  readings): its sizes; its body fat unless a body-fat reading is newer
  (readings carry their date). `BodyReadings` gains `bodyFatPct` and the
  dates needed; `readingsFromLatest` maps `body_fat`.
- `checkinOn(checkins, day)`: the newest check-in on or before a local day.
- `SIZE_GROUPS` (order, labels) and `SIZE_GROUP_REGIONS` in
  `ui/src/lib/health.ts` or `body.ts`, matching Rust.
- Tests in `ui/scripts/body.test.mjs` for all of the above.

### 2.3 The scene (`ui/src/lib/body-scene.ts`)

- The new targets bake like the others (check `applyShape` handles any
  target named in `body.json`).
- `setGhost(shape: BodyShape | null)`: draw the contour lines a second time,
  baked at `shape`, in a faint light colour (`rgb(220 235 255)` at about 0.35
  opacity), `depthTest: false`, under the main outline in render order; null
  removes it. Dispose it with the scene.

### Phase 2 checks

The build runs and self-checks; `ui.sh test body.test.mjs`; `ui.sh
svelte-check`; `ui.sh lint` and `ui.sh format` on touched files. Report the
PNG paths, the glb size, which targets were written sparse, and any group
whose shape looked wrong in `sizes.png`.

---

## Phase 3 -- Checking in (UI)

**This is the heart of the feature: make it quick and calm.**

### 3.1 The store (`ui/src/lib/health.svelte.ts`)

`bodyCheckins: BodyCheckin[]` (oldest first) with `loadBodyCheckins()`,
loaded with the rest of Health and refreshed on the BodyCheckin change kind;
`latestCheckin`; `estimateCheckin(photos: { file: File; view: PhotoView }[])`
uploading with `addFiles(..., { origin: 'health', encrypted: true })` then
`api.estimateBodyCheckin` (photos kept on failure so the person can set sizes
by hand; discarded if the dialog is cancelled); `saveCheckin`,
`deleteCheckin`; `checkinOpen` (like `readingOpen`) so any view can open the
dialog.

### 3.2 The dialog (`ui/src/components/HealthCheckinDialog.svelte`, new)

Mounted once where `HealthReadingDialog` is; same dialog shell and styles.

1. **Photos.** Three tiles: Front (the one that matters), Side, Back --
   each a drop target and a button opening the file picker (`accept="image/*"`,
   no `capture` attribute so phones offer camera or library); a thumbnail
   once chosen, with remove. One quiet line of tips: "Same spot, same light,
   fitted clothes. A front photo is enough." Primary button **"Read my
   photos"** (enabled with at least one photo). A small text button **"Set by
   hand instead"**. A collapsed **"Add measurements"** with optional fields:
   body fat %, waist and the seven girths, in the person's length unit;
   filled ones are saved as readings before the estimate (so the estimate
   sees them).
2. **Reading.** "Comparing with your check-in from {date}…" (or "Reading
   your photos…" the first time); cancellable.
3. **Review.** The summary in a sentence or two; problems as quiet notes;
   body fat as a number field ("Estimated"); the nine sizes as sliders
   (-1..1, step 0.05) labelled with the group and a word (Smaller, Average,
   Larger, Much larger), a tick where the last check-in had it. All
   collapsed under "Adjust" except the summary and body fat, so a person who
   trusts it just presses **Save**. Back returns to photos.
4. **Set by hand** goes straight to the sliders, starting at the last
   check-in's values (or 0).

Save makes a `BodyCheckin` (`source` Photos or Hand, the photos with their
views, the estimate's summary) and closes; the body card switches to the
Growth lens. Errors are said plainly ("The model could not read the photos.
Set the sizes by hand, or try other photos."), with "Set by hand" offered.

### 3.3 Where it opens

- A **"Check in"** button in the body card's head (`HealthBody.svelte`,
  beside the lenses), small and primary.
- `HealthBody.svelte` takes the newest check-in into the shape
  (`shapeFromProfile(..., checkinOn(health.bodyCheckins, today))`) and loads
  `body_fat` with the other readings.
- **Settings**: Health settings are in tabs (`HealthSettingsPanel.svelte`
  hosts `HealthSettingsYou`, `-Goals`, `-Notices`, `-Display`). In the
  Notices tab (`HealthSettingsNotices.svelte`), beside dose reminders:
  "Body check-in reminder": Off / Every 2 weeks / Every 4 weeks
  (`bodyCheckinWeeks`), in that tab's own style.

### 3.4 Mock

`mock-health.ts`: three check-ins over the last three months showing modest
growth (arms and shoulders up 0.05-0.1 each time, waist down a little, body
fat 21 → 19 %), each with a front photo if the mock can make an image file
(see how it seeds meal photos; a small generated PNG or SVG data file is
fine), otherwise Hand; `estimate_body_checkin` answers a plausible estimate
moving on from the latest; save/delete/list work in memory; girth readings
for arm, waist and thigh over the same months.

### Phase 3 checks

`ui.sh svelte-check`, `lint` and `format` on touched files, `ui.sh test
health-store.test.mjs`, `mock-coverage.test.mjs`, `body.test.mjs`, and a
store test for the check-in flow (estimate → save → list; a failed estimate
keeps the photos; cancel discards them).

---

## Phase 4 -- Growth (UI)

### 4.1 The Growth lens (`HealthBody.svelte`)

A fourth lens, **Growth**, in the console's panels as the other lenses are
(read the current component first: the console, `.panel`, the meters,
the leader lines, the narrow layout).

- **Period:** a small switch in the left panel: 4 weeks, 3 months, 1 year,
  All. *Then* is the newest check-in on or before the period's start, or
  else the first check-in inside it; *now* is the newest. With one check-in,
  say "Check in again in a few weeks to see what changed."
- **The body:** shaped by *now*; `setGhost(shape at then)` draws *then* as a
  faint outline. Tints: a group that grew (for the waist: shrank) glows
  `var(--success)` with strength by how much (0.05 → faint, 0.3 → full); a
  group that went the other way a faint `var(--warning)`.
- **Left panel, "Since {date}":** body fat change in points, weight change,
  number of check-ins, the newest summary in quotes.
- **Right panel, "By group":** a row per group: name, a bar diverging from a
  centre line (the change, -0.3..+0.3 full width), and a word (fuller,
  leaner, same). Below it, girth changes when there are readings at both ends
  ("Arm +1.2 cm"), in the person's unit.
- **Photos:** "Compare photos" opens a dialog with *then* and *now* front
  photos side by side, dates under each (the files' URLs via `fileUrl`);
  arrows step through other check-ins.
- **History:** a compact list of check-ins (date, source, a thumbnail when
  there is one); picking one makes it *now*; each can be deleted (confirm).
- **No check-ins yet:** the lens shows one panel: "See your progress. Take a
  front photo now and every few weeks; the body here will grow with you."
  and the Check in button.

### 4.2 Elsewhere

The dashboard's body card opens on Growth when the newest check-in is less
than a day old.

### Phase 4 checks

As Phase 3, plus `ui.sh test body.test.mjs` for the period and change
helpers (put them in `body.ts` as pure functions with tests).

---

## Out of scope

- Shaping from girths directly (girths feed the model and the Growth lens).
- Left/right differences.
- Video or 3D scans.
- Photo-to-body models of the SMPL family (non-commercial licence).

## Delivered

Built Dec 18 2026 in four phases, each by an agent (opencode, DeepSeek
V4.1 Flash) and reviewed and corrected by the supervisor. Where the code
departs from the plan above:

- **Record.** As planned, schema step 5. A deleted check-in keeps its
  photos while it can be restored from Recently deleted, as a meal does;
  they go to the Files trash when it is deleted for good. The girth metric
  is "Hip circumference".
- **Estimate.** Starts from the newest check-in of either kind (its sizes
  and body fat are given to the model) and compares photos with the newest
  check-in that has them. A group the model leaves out, and the body fat,
  carry on from that check-in (`health::carry_forward`), in the estimate and
  in the assistant's `check_in_body`, whose body fat must be 2 to 70. Only
  an `unreadable` answer is blamed on the photos in the dialog; any other
  failure (no model, a refused key) is said as it is.
- **Reminder.** Due any daytime (9:00 to 22:00, the person's zone) once
  `body_checkin_weeks` weeks have passed, keyed by the whole weeks since the
  check-in, so a machine off on the check-in's weekday still says it that
  week, and once a week until the next check-in. What was told is
  remembered for a day in memory and, past that or after a restart, by the
  notices the router keeps in the vault.
- **Model.** The 18 local targets took `body.glb` from 1.45 to 1.86 MB; the
  test's cap is 1.9 MB.
- **Dialog.** The sliders grow from Average in the middle and mark the last
  check-in with a ring; there is a "Much smaller" for symmetry. Photo
  previews are contained, not cropped, so the whole body shows.
- **Growth.** The periods read Month, 3 months, Year, All, and the switch
  hides with one check-in. The earlier body's outline is depth-tested like
  the main one: it shows where the earlier body stood outside today's (a
  waist that came in) and otherwise sits under today's outline -- drawn
  through the body it turned the figure into a wireframe. Changes under
  0.025 are "same"; the glow runs from 0.24 at a change of 0.05 to 0.6 at
  0.3. Weight and girth changes use only readings from the fortnight before
  each check-in, and none when both ends are the same reading; rows with
  nothing to compare are left out. On the dashboard, a body-fat reading
  more than two weeks older than the newest weighing no longer shapes the
  body (BMI does).
