# Health v2: food you can photograph, training you can log, the mind, and a body that looks like you

Planned Dec 17 2026. Extends `docs/plans/health.md` (the Health app as first
built) and `docs/plans/health-connectors.md`. Read `health.md` first: this
plan assumes its records, its privacy rules and its sealed storage.

## What the person asked for, and what was decided

- **Meals from a photo sent to the assistant** -- in the composer, from the
  phone app, by voice -- logged like the meal editor's photo estimate, the photo kept
  with the meal.
- **Vitamins and minerals**, not only energy and macronutrients. Decided: a
  model looking at a plate can name foods and guess grams but cannot see
  vitamin C, so nutrients beyond the macros come from USDA's FNDDS table
  (built in, public domain), matched by name and scaled to the grams.
- **Supplements**, logged as part of food and medications. Decided: a
  supplement stays a `Medication` of `MedKind::Supplement` (it already exists,
  with schedules, reminders, supply and timing rules) and gains what one dose
  contains; each dose taken counts in that day's nutrition, shown apart from
  food. Upper limits become judgeable because supplements are separate.
- **Strength and rep-based training**, logged by text, voice and in the app.
  Decided: sets live on the existing `Workout` record and merge with a watch's
  workout; the exercise list is free-exercise-db (public domain, 887
  exercises), about 150 common ones shown first.
- **Mind**: meditation (mindful minutes already arrive; add logging), mood on
  Apple's 7-point scale, PHQ-9 and GAD-7 check-ins every two weeks, opt-in.
- **Recovery and load**: readiness from HRV, resting heart rate, sleep, wrist
  temperature and breathing rate against the person's own 30 days; training
  load (last 7 days against the last 28); heart-rate zones.
- **A full dashboard** replacing Today, with **a 3D body** whose shape follows
  the person's sex, age, height and skin tone. Decided: MakeHuman (CC0) --
  one body with shape targets blended at runtime; muscle regions painted on
  the mesh; lenses for muscles, recovery and pain.
- Health data may go to cloud models (the person's choice), mood included.

## How to work (read before every phase)

This plan is built in phases, one at a time. Do only the phase you were asked
to do. Each phase ends with its checks passing.

**Never** commit, push, stash, reset, check out, rebase or merge with git, and
never delete a file this plan did not tell you to. The supervisor commits.
`git diff`, `git status` and `git log` are fine.

**Building and testing.** Do not call `cargo` or `npm` directly. Use:

- `~/.cache/ky-checks/nutri/cargo.sh check -p <crate> --all-targets`
- `~/.cache/ky-checks/nutri/cargo.sh test -p <crate> --lib <module::path>` or
  `--test <name>` (a test run must name `--lib <filter>` or `--test <name>`)
- `~/.cache/ky-checks/nutri/cargo.sh clippy -p <crate> --all-targets -- -D warnings`
- `~/.cache/ky-checks/nutri/cargo.sh fmt --all`
- `~/.cache/ky-checks/nutri/ui.sh svelte-check`, `ui.sh lint [files]`,
  `ui.sh format <files>`, `ui.sh test <name>.test.mjs`, `ui.sh gen-api`,
  `ui.sh types-drift`

The wrappers add `--profile checked`, cap memory and take a lock; a call may
wait for another to finish. Never `--workspace`. Snapshot tests accept an
intended change with `UPDATE_SURFACE=1` (surface, mcp, change_events,
frozen_vault, wire_names) or `UPDATE_SCHEMA=1` (record schema), set in the
environment of the wrapper call; read the snapshot's diff after.

**Adapting.** Names in this plan come from reading the code on Dec 17. If one
does not exist or the code works differently, follow the code, keep the
intent, and say so in your report.

**Style.** Match the code around you. Doc comments say *why*, in plain prose,
as the neighbouring code does (British spelling: fibre, colour). UI words are
plain: "Vitamins and minerals", never "micronutrients". No `unwrap()` on
anything a person or a model can supply. No new dependencies unless this plan
names them.

**Every new command** (service `domains/*.rs`, `command!` macro):
- a wrapper line in `ui/src/lib/api.ts` (hand-written; `gen:api` only types
  `Commands`), then `ui.sh gen-api`;
- an answer in `ui/src/lib/mock-health.ts` so the mock app works;
- `UPDATE_SURFACE=1 cargo.sh test -p jatayu-service --test surface --test mcp --test wire_names`;
- a Write command must be exercised in
  `crates/jatayu-service/tests/change_events.rs` (then `UPDATE_SURFACE=1` on
  `--test change_events`); a new change kind goes in `KINDS` in
  `ui/scripts/live.test.mjs`; a Write with no `change:` goes in `INVISIBLE`
  in `crates/jatayu-service/src/command.rs`.

**Every record field added** in `jatayu-core`:
- `#[serde(default)]` (and `skip_serializing_if` where the neighbours use it),
  so vaults written before still read;
- mirror it in `ui/src/lib/types.ts`; `ui.sh types-drift` (add to
  `ui/scripts/types-drift-allowlist.json` only for `serde(default)`
  optionality, as existing entries do);
- `UPDATE_SCHEMA=1 cargo.sh test -p jatayu-core --features schema --test schema`
  and `UPDATE_SURFACE=1 cargo.sh test -p jatayu-vault --test frozen_vault`.
- Every struct literal of that type in every crate (tests included) needs the
  field; let the compiler find them: `cargo.sh check -p <each crate> --all-targets`.

**Every new assistant tool** (`crates/jatayu-core/src/agent/tools/health.rs`):
- in a kit (`kits.rs` maps tools to `Kit::Health`); add trigger words there;
- the catalogue tests: `crates/jatayu-vault/tests/tools/*.rs` (an `update_*`
  tool goes in `partial_patch.rs` COVERED), the destructive list in
  `agent/tools/mod.rs` for anything that deletes;
- `UPDATE_SURFACE=1` on the mcp snapshot.

**UI.** Svelte 5 runes, the Health store `ui/src/lib/health.svelte.ts`, API in
`ui/src/lib/api.ts`, types in `ui/src/lib/types.ts`, the mock in
`ui/src/lib/mock-health.ts`, views in `ui/src/components/Health*.svelte`.
Use the shared classes and components the Health views already use (`card
page-card`, `card-head`, `eyebrow`, `Meter`, `ShareBar`, `ColumnChart`,
`StatTile`, `Symbol`, `Icon`) and theme tokens only -- no hard-coded colours.
Charts follow the house style:
- no pie or donut; part-to-whole is a stacked horizontal bar;
- colour reinforces, never carries: every bar and row has a text label;
- text uses text tokens, never the series colour;
- bars at most 24 px thick, 4 px rounded at the data end, square at the
  baseline, 2 px gap between stacked fills;
- hairline axes; label only the peak and the last point;
- a percentage-width child needs a parent with a real width (a
  shrink-to-fit parent draws nothing).
Every view works at 390 px wide (the phone) and with the keyboard.

**Report.** End each phase by writing
`~/.cache/ky-checks/nutri/phase-<N>-report.md`:
- what you built, as a file list;
- what you could not do, and why;
- the exact check commands you ran, with pass/fail;
- every place you departed from this plan.

## Phase 1 -- Nutrition, profile and supplements (Rust)

### Already laid (uncommitted, do not redo)

- `scripts/fndds.py` builds `crates/jatayu-core/data/fndds.tsv` (5,280 FNDDS
  foods, 31 nutrient columns per 100 g).
- `crates/jatayu-core/src/health/reference.rs`: the table (`include_str!`),
  `search`, `best`, `get`, `ReferenceFood`, `FoodMatch`, `COLUMNS`, and tests.
- `crates/jatayu-core/src/health/micros.rs`: `MICROS` (key, label, unit,
  group, kind, daily figures per `DailyValues`), `find`, `catalog`,
  `MicroInfo`, tests.
- `health/mod.rs`:
  - `MealItem.reference: Option<FoodRef>` and `FoodRef { fdc_id, name }`;
  - `NutritionDay.items` and `items_with_micros`;
  - `NutritionTargets.daily_values`;
  - `pub mod micros; pub mod reference;`.
- `health/nutrition.rs`: `has_micros`, `apply_reference`,
  `clear_reference`, `enrich`, `tidy`; `days` fills the two counts.

The tree does not compile yet: about 16 `MealItem { .. }` literals across
crates need `reference: None`. Start there.

### 1.1 Compile what is laid

Add `reference: None` to every `MealItem` literal (`cargo.sh check -p
jatayu-core --all-targets`, then `-p jatayu-service`, `-p jatayu-vault`,
`-p jatayu-store-sqlite`, `-p jatayu-transfer`). Run
`cargo.sh test -p jatayu-core --lib health::` and fix what fails; the tests in
`reference.rs` describe the matcher's intent -- if one fails because the
expectation is wrong for the real table, fix the expectation and say so.

### 1.2 Profile

In `health/mod.rs`:

```rust
/// Who the person is, for reference values and for the body drawn on the
/// dashboard. Every field is optional; nothing is guessed.
pub struct HealthProfile {
    /// For reference values: daily nutrient figures, heart-rate zones.
    pub sex: Option<Sex>,
    pub birth_date: Option<Date>,
    /// `None` means the latest Height reading.
    pub height_cm: Option<f64>,
    /// Fitzpatrick type 1..=6, as Apple Health stores it.
    pub skin_tone: Option<u8>,
    pub look: BodyLook,
}
pub enum Sex { Female, Male }          // serde camelCase
pub struct BodyLook {
    /// 0.0 feminine .. 1.0 masculine. `None` follows `sex` (0.0 / 1.0), or
    /// 0.5 when sex is not set. Separate from `sex` so a body can look the
    /// way the person does without changing their reference values.
    pub build: Option<f64>,
    /// Shape the body from measured weight and body fat. Off by default.
    pub shape_from_weight: bool,
    pub style: BodyStyle,              // Skin (default) | Glass
}
```

- `HealthSettings.profile: HealthProfile` (`#[serde(default)]`).
- Change `NutritionTargets.daily_values` to `Option<micros::DailyValues>`:
  `None` is automatic.
- Add `micros::DailyValues::for_person(sex: Option<Sex>, age: Option<u32>)`:
  - no sex is `Label`;
  - female/male with age under 51, or no age, is `WomanUnder51`/`ManUnder51`;
  - 51 and over is the `51Plus` variant.
- Add `HealthSettings::daily_values(&self, today: Date) -> DailyValues`: the
  override if set, else `for_person`. Test both.

Apple import: `export.xml` opens with `<Me HKCharacteristicTypeIdentifierDateOfBirth="1980-01-01"
HKCharacteristicTypeIdentifierBiologicalSex="HKBiologicalSexMale"
HKCharacteristicTypeIdentifierFitzpatrickSkinType="HKFitzpatrickSkinTypeIII" .../>`
(see the fixture in `health/connect/apple.rs`).
- Parse those three attributes (`NotSet` is none).
- After an import, fill only the profile fields that are still empty, and say
  so in the import report.
- Test it with a fixture.

### 1.3 Supplements

`Medication.contents: Option<Nutrients>` (`#[serde(default,
skip_serializing_if = "Option::is_none")]`): what one dose holds (one dose =
the medication's `dose` of `dose_unit`). Meant for supplements; allowed on any
kind.

`NutritionDay` gains:
- `supplements: Nutrients`: what the day's taken doses held. A dose with
  `status == Taken`, not hidden, of a medication with `contents`, counted on
  the local day of `dose.at`. Scale by `dose.amount / medication.dose` when
  both are set and positive, else 1.
- `supplement_doses: u32`.

`nutrition::days` takes the doses and medications (change its signature and
every caller). `logged` stays food only.

Upper limits, in `micros.rs`:
- add `upper: Option<Upper>` to `Micro`, with
  `Upper { under_51: f64, from_51: f64, scope: UpperScope }` and
  `UpperScope { Total, SupplementsOnly }`;
- add `upper: Option<UpperInfo>` to `MicroInfo` with the same three;
- `Label` uses `under_51`.

Adult values (National Academies):

| key | under 51 | 51+ | scope |
|---|---|---|---|
| vitamin_c_mg | 2000 | 2000 | Total |
| vitamin_d_ug | 100 | 100 | Total |
| vitamin_e_mg | 1000 | 1000 | SupplementsOnly |
| niacin_mg | 35 | 35 | SupplementsOnly |
| vitamin_b6_mg | 100 | 100 | Total |
| folate_ug | 1000 | 1000 | SupplementsOnly |
| choline_mg | 3500 | 3500 | Total |
| calcium_mg | 2500 | 2000 | Total |
| iron_mg | 45 | 45 | Total |
| magnesium_mg | 350 | 350 | SupplementsOnly |
| phosphorus_mg | 4000 | 4000 | Total |
| zinc_mg | 40 | 40 | Total |
| copper_mg | 10 | 10 | Total |
| selenium_ug | 400 | 400 | Total |

Vitamin A has no upper limit here on purpose: its limit is for preformed
retinol only, which a total in RAE does not separate (say so in the doc
comment). Add `micros::over_upper(key, food: f64, supplements: f64, values:
DailyValues) -> Option<f64>`: the amount over the limit, using food plus
supplements for `Total` and supplements alone for `SupplementsOnly`. Test both
scopes.

Timing rules: in `health/rules.rs`, a medication whose `contents` hold more
than nothing of `calcium_mg` or `iron_mg` also carries the tag `calcium` /
`iron` when rules are checked (do not write the tag into the record). Test: a
multivitamin with iron and no tags is caught by levothyroxine's `ApartFrom
{ tags: ["calcium","iron"] }` rule.

Supplement label from a photo -- service, `crates/jatayu-service/src/health/label.rs`:
- Command `read_supplement_label { photo: FileId } -> SupplementLabel` (scope
  Health, effect Read), with
  `SupplementLabel { name, brand, serving, contents: Nutrients, other: Vec<LabelLine { name, amount, unit }> }`.
- Use `photo::model` and `photo::ask_with_pictures` (as `extract.rs` does)
  with the medium tier.
- The model's schema answers each label line as `{ name, amount, unit }`. Map
  them in Rust, not in the model, to `MICROS` keys and the macronutrient
  fields, by name, converting units:
  - g ↔ mg ↔ µg (mcg);
  - vitamin D IU ÷ 40 = µg;
  - folate "mcg DFE" as µg.
- Vitamin A or E in IU with no metric amount goes to `other` (the conversion
  depends on the form).
- Anything not recognised goes to `other`.
- Unit-test the mapping with a fixture answer, as `photo.rs`'s tests do.

### 1.4 Shared estimate checks

Move `energy_of`, `energy_agrees`, `ALCOHOL`, `is_alcoholic`,
`energy_agrees_for`, `doubt_for`, `AGREE_KCAL`, `AGREE_SHARE` and `DISAGREE`
from `crates/jatayu-service/src/health/photo.rs` into a new
`crates/jatayu-core/src/health/estimate.rs` (public), with their tests, and use
them from `photo.rs`. Behaviour unchanged.

### 1.5 The photo estimate names the table's food

In `photo.rs`:
- Add `lookup` to each item in the schema: "The food as USDA's FNDDS table
  would name it: the food first, then its form and how it was cooked --
  'Rice, white, cooked, no added fat', 'Chicken curry', 'Coffee,
  Cappuccino', 'Egg, whole, fried'".
- Add a short paragraph to `SYSTEM` saying the same, with those examples.
- After `items_from`, call `nutrition::enrich(&mut item, lookup)` on each
  item. Keep `lookup` beside the item while parsing; it is not stored.
- Test with a fixture answer that an item gets a `reference` and vitamin keys
  in `extra`.

### 1.6 Food lookup brings vitamins and minerals

In `crates/jatayu-service/src/health/food.rs`, map FoodData Central's
nutrients into `per_100g.extra` under the `MICROS` keys. Map both the
`nutrientId` and the legacy number, extending `legacy_to_id`:

| key | id | number |
|---|---|---|
| calcium_mg | 1087 | 301 |
| iron_mg | 1089 | 303 |
| magnesium_mg | 1090 | 304 |
| phosphorus_mg | 1091 | 305 |
| potassium_mg | 1092 | 306 |
| zinc_mg | 1095 | 309 |
| copper_mg | 1098 | 312 |
| selenium_ug | 1103 | 317 |
| vitamin_a_ug | 1106 | 320 |
| vitamin_e_mg | 1109 | 323 |
| vitamin_d_ug | 1114 | 328 |
| vitamin_c_mg | 1162 | 401 |
| thiamin_mg | 1165 | 404 |
| riboflavin_mg | 1166 | 405 |
| niacin_mg | 1167 | 406 |
| vitamin_b6_mg | 1175 | 415 |
| vitamin_b12_ug | 1178 | 418 |
| choline_mg | 1180 | 421 |
| vitamin_k_ug | 1185 | 430 |
| folate_ug | 1190 | 435 |
| cholesterol_mg | 1253 | 601 |
| caffeine_mg | 1057 | 262 |
| alcohol_g | 1018 | 221 |

Open Food Facts: `nutriments` gives `<name>_100g` in grams. Map:
- `calcium`, `iron`, `magnesium`, `phosphorus`, `potassium`, `zinc`, `copper`
  (×1000 → mg);
- `selenium`, `vitamin-a`, `vitamin-d`, `vitamin-k`, `vitamin-b12`, `folates`
  (×1,000,000 → µg);
- `vitamin-c`, `vitamin-e`, `vitamin-b1` (thiamin), `vitamin-b2`,
  `vitamin-pp` (niacin), `vitamin-b6`, `cholesterol`, `caffeine` (×1000 → mg);
- `alcohol`, a % by volume: skip it.

Extend the existing fixtures' assertions.

### 1.7 `log_meal` takes the picture, a lookup and a doubt

In `agent/tools/health.rs`:

- **Item fields.** Add to `meal_items_schema()`:
  - `lookup` (the FNDDS-style name, described as in 1.5);
  - `doubt` ("what else it might be, or the range its portion could be in;
    only when unsure").
  - In `meal_items`, every item without a `food_id` goes through
    `nutrition::enrich(&mut item, lookup)`.
  - An `estimated` item gets `estimate::doubt_for(doubt, name, nutrients)`.
- **New top-level argument `picture: boolean`**, described as: "true to keep
  the picture they just sent with this meal".
  - When true, take the newest message in `ctx.conversation` from the person
    (role User) that has an attachment of `MediaKind::Image`, sent within the
    last 30 minutes. Read through the vault's agent store; find how
    `list_messages` is reached from a `Vault`.
  - Read its blob's bytes and import them as a sealed Health file:
    `vault.import_bytes(bytes, &filename, &ImportOptions { encrypted: Some(true), ..ImportOptions::new(FileOrigin::Health) })`.
  - Set `meal.photo`.
  - When there is no such picture, the conversation is `None`, or the import
    fails (the files folder may be unavailable), still log the meal: answer
    `photo_kept: false` with the reason, never fail the tool.
  - If saving the meal fails after the import, release the file (see
    `release_health_files` in `vault/health/attached.rs`).
- **Tool description.** Tell the model:
  - when they send a photo of a meal, estimate each item from the picture
    (grams, kcal, protein, carbs, fat, fibre), counting oil, butter and
    sugar a dish was evidently made with;
  - write `lookup` in the table's style, set `estimated: true` and `picture:
    true`;
  - a label it can read is the best source for that item.
- **Answer.** Each item's `reference` name (or "no match"), and
  `photo_kept`.

`Frame::nutrients` (the formatter) adds `vitamins_minerals`: one entry per
`MICROS` key present, giving label, amount rounded to 2 significant figures,
unit, and `% daily` for the person's `DailyValues` when the nutrient has a
figure.

Nutrition days tool (find it near `run_meal_response`):
- add the range's vitamins and minerals: average per day over days with
  meals, food and supplements separately;
- add `% daily` per nutrient;
- add `over_upper` where `micros::over_upper` says so;
- add coverage: `items_with_micros` of `items`, with a sentence when below
  80%: "only N of M foods logged had vitamins and minerals; the rest are not
  counted".

`list_meals`: each item's `reference` name.

### 1.8 Medication tools take contents

The tool that saves a medication (find it in `agent/tools/health.rs`) gains
`contents`: an object keyed by `MICROS` keys and `kcal`, `protein_g`,
`carbs_g`, `fat_g`, `fiber_g`, `sugar_g`, `sat_fat_g`, `sodium_mg`, numbers
per one dose. The description says:
- "For a supplement, what one dose holds, from its label";
- vitamin D in IU ÷ 40 = µg;
- vitamin A or E in IU: ask rather than convert.

Reject unknown keys with a message naming the known ones.

### 1.9 Commands

Service `domains/health.rs`, scope Health, effect Read:

- `nutrient_catalog -> MicroInfo[]` (`micros::catalog()`, with `upper`).
- `search_food_references { query: string, limit?: number (default 8, max 20) } -> FoodMatch[]`.
- `read_supplement_label` (1.3).
- `health_nutrition` (exists): its days now carry `supplements`,
  `supplement_doses`, `items`, `items_with_micros`.

### 1.10 Kit words

Add to `Kit::Health`'s words in `kits.rs`: breakfast, lunch, dinner, snack,
food, vitamin, vitamins, mineral, minerals, multivitamin, protein shake. Add a
test that "lunch" with no other words selects Health.

### Phase 1 checks

- `cargo.sh check` on `-p jatayu-core`, `jatayu-service`, `jatayu-vault`,
  `jatayu-store-sqlite`, `jatayu-transfer`, `jatayu-server`, `jatayu-cli`,
  `jatayu-mcp` with `--all-targets`.
- Tests:
  - `cargo.sh test -p jatayu-core --lib health::`
  - `cargo.sh test -p jatayu-core --lib agent::tools::kits`
  - `-p jatayu-service --lib health::`
  - `-p jatayu-service --test health_commands`
  - `-p jatayu-vault --test health_care --test health_data --test tools`
  - the snapshot tests named in "How to work".
- `ui.sh gen-api`, `ui.sh types-drift` (mirror the new fields in `types.ts`).
- `cargo.sh clippy -p jatayu-core --all-targets -- -D warnings` and the same
  for `jatayu-service`.
- `cargo.sh fmt --all`.

## Phase 2 -- Nutrition, supplements and profile (UI)

**Types and API.** Mirror Phase 1 in `types.ts`, add `api.ts` wrappers and
mock answers:
- the mock catalog is the real one copied as a constant;
- the mock search returns a few fixed rows;
- mock meals get a `reference` and `extra` values.

**Vitamins and minerals card** on the Nutrition view (`HealthNutrition.svelte`),
below the day's meals:
- A toggle: "This day" / "7-day average".
- Rows grouped under Vitamins, Minerals and Other.
- Each row shows the label, the amount with its unit, and "N% of daily" (or
  just the amount for `Info` kinds).
- Each row has a meter showing two fills:
  - food, then supplements, as a stacked bar with a 2 px gap;
  - a tick at 100%; the meter runs to 150% and clamps with a "+" when over.
- `Limit` kinds (cholesterol) read "N% of the most", and their fill uses the
  warning token past 100%.
- An over-upper-limit row gets a warning chip: "Above the upper limit
  (N unit)". A `SupplementsOnly` limit says "from supplements".
- Under the title: "From N of M foods" plus, when below all, "Foods without a
  match are not counted".
- The source line: "Estimated from USDA food data and your supplements'
  labels".
- Daily figures follow `settings.nutrition.dailyValues ?? automatic`.
- Empty state: no meals → "Log a meal to see vitamins and minerals."

**Meal editor** (`HealthMealEditor.svelte`; replaced by the sheet in
[within-reach.md](within-reach.md), which keeps these under each food):
- Under each item with a `reference`: a quiet line "Vitamins and minerals:
  like USDA's “Dal”", with **Change** and **Remove**.
- **Change** opens a small picker (an input prefilled with the item's name,
  results from `searchFoodReferences`, 8 rows). Picking one:
  - sets `reference`;
  - writes `extra` = the row's `per100g.extra` × grams / 100 (use the existing
    scale helper in `ui/src/lib/health.ts`);
  - fills missing fibre/sugar/sat fat/sodium the same way.
- **Remove** clears the table's keys from `extra` and `reference`.
- An item with no reference and with grams offers **Find vitamins and
  minerals**, which opens the same picker.

**Supplements in a meal.** The meal editor gets a "Supplements taken"
row:
- chips of the person's active supplements with contents;
- a chip logs a dose (taken) at the meal's time through the existing
  `logDose`, and shows as taken;
- tapping again removes that dose (`deleteDose`);
- doses are not meal items.

**Medication editor** (`HealthMedicationEditor.svelte`), for kind Supplement
(and available under "More" for others), a section "What one dose contains":
- rows of nutrient (a select over the catalog, grouped) + amount + its unit
  as text;
- add and remove rows;
- a **Read from label photo** button: pick or take a picture, upload it as a
  sealed Health file (as `estimatePhoto` does), call `readSupplementLabel`,
  prefill the rows, list `other` lines as "Not read: …";
- vitamin D accepts "IU" with a unit toggle that converts on entry (÷ 40).

**Profile settings** in `HealthSettingsPanel.svelte`, a "You" section:
- **Sex for reference values:** not set / female / male, with a help line:
  "Used for daily nutrient figures and heart-rate zones".
- **Birth date.**
- **Height:** "From your readings: 178 cm" when a reading exists, with an
  override field.
- **Skin tone:** six swatches, Fitzpatrick I–VI. Use six fixed skin colours
  defined once in `ui/src/lib/health.ts` as `SKIN_TONES` (these are data, not
  theme colours).
- **Body look:**
  - a build slider labelled "Feminine" … "Masculine", with "Follow sex" as
    the reset;
  - "Shape the body from my weight" (off by default);
  - style: Skin / Glass.
- **Daily nutrient figures:** "Automatic (from sex and age)" / "Food label
  Daily Values".

Each control saves through the existing settings save.

**Tests.** Extend `ui/scripts/health-store.test.mjs` for the new store
methods; make sure `ui.sh svelte-check`, `ui.sh lint`, `ui.sh test
health-store.test.mjs` and `ui.sh types-drift` pass; format touched files with
`ui.sh format`.

## Phase 3 -- Training, recovery and load (Rust)

### 3.1 Exercise library

`scripts/exercises.py` reads free-exercise-db's `dist/exercises.json`
(downloaded to `~/.cache/jatayu-nutrients/dl/exercises/exercises.json`; the
URL is
`https://raw.githubusercontent.com/yuhonas/free-exercise-db/main/dist/exercises.json`,
Unlicense) and writes `crates/jatayu-core/data/exercises.json`.

Each entry keeps: `id`, `name`, `category`, `equipment` (null → "other"),
`level`, `mechanic`, `force`, `primaryMuscles`, `secondaryMuscles`,
`instructions`, and `common: bool`. No images.

`common` is a list in the script of about 150 ids. Choose them by hand, by
reading names: the staples of a gym and of home training. They should cover
every muscle group:
- barbell and dumbbell presses, squats, deadlifts, rows, curls, extensions,
  lunges;
- pull-ups, chin-ups, push-ups, dips, planks, crunches;
- the common machine and cable moves;
- kettlebell swings, hip thrusts, calf raises, face pulls, lateral raises;
- common stretches and yoga-like holds;
- running, cycling, rowing machine.

Print the chosen names in the report.

`crates/jatayu-core/src/health/training.rs`:

```rust
pub enum Muscle {        // serde snake_case; the dataset's strings map in
    Abdominals, Abductors, Adductors, Biceps, Calves, Chest, Forearms,
    Glutes, Hamstrings, Lats, LowerBack, MiddleBack, Neck, Quadriceps,
    Shoulders, Traps, Triceps,
}
pub enum Measure { WeightReps, Reps, Time, DistanceTime }
pub struct ExerciseInfo {
    pub id: String, pub name: String, pub category: String,
    pub equipment: String, pub level: String, pub mechanic: String,
    pub primary: Vec<Muscle>, pub secondary: Vec<Muscle>,
    pub measure: Measure, pub common: bool, pub own: bool,
    pub instructions: Vec<String>,
}
```

How each exercise is measured, by default:
- category stretching → `Time`;
- cardio → `DistanceTime`;
- equipment "body only" (strength or plyometrics) → `Reps`;
- everything else → `WeightReps`;
- exceptions by name: "plank" and "hold" → `Time`.

Functions:
- `library()` (`OnceLock`, parsed from `include_str!`);
- `exercise(id)`;
- `search_exercises(query, muscle: Option<Muscle>, common_only: bool,
  limit)`: words, as `reference.rs` matches but simpler; common first; exact
  name first;
- `best_exercise(name) -> Option<ExerciseInfo>`: the best match covering
  most of the name.

Test the measures and that "bench press", "squat", "deadlift", "pull up",
"push-up" and "plank" find sensible rows.

### 3.2 Sets on the workout

In `health/mod.rs`:

```rust
pub struct ExerciseLog {
    /// A library id, or an own exercise's id ("own:<uuid>").
    pub exercise: String,
    /// As it was called when logged.
    pub name: String,
    pub sets: Vec<WorkSet>,
    pub note: String,
}
pub struct WorkSet {
    pub reps: Option<u32>, pub weight_kg: Option<f64>,
    pub seconds: Option<f64>, pub metres: Option<f64>,
    /// Rate of perceived exertion, 1..=10.
    pub rpe: Option<f64>,
    pub kind: SetKind,                 // Working (default) | Warmup | Drop | Failure
    pub done_at: Option<Timestamp>,
}
```

- `Workout.exercises: Vec<ExerciseLog>` (`#[serde(default,
  skip_serializing_if = "Vec::is_empty")]`).
- `HealthSettings.exercises: Vec<OwnExercise>`, with `OwnExercise { id, name,
  primary, secondary, measure, equipment }`.
- `HealthSettings.routines: Vec<Routine>`, with `Routine { id, name, items:
  Vec<RoutineItem> }` and `RoutineItem { exercise, name, sets: u32, reps:
  Option<u32>, weight_kg: Option<f64>, seconds: Option<f64> }`.
- `HealthSettings.training: TrainingSettings { weekly_sets_low: u32 (10),
  weekly_sets_high: u32 (20), rest_seconds: u32 (90) }`.

Own exercises and routines are changed only through their own commands
(below), which read the settings, change one entry and save. That way a
window holding stale settings cannot undo the assistant's change. The
whole-settings save must keep the stored `exercises` and `routines` rather
than overwrite them from its argument: find `save_health_settings` and make it
so, with a test.

A logged session is a `Workout`:
- `activity` is the strength activity (`Activity::StrengthTraining`, or the
  closest that exists);
- `source` is what a hand-entered workout uses today (find it in the UI's
  workout save; use the same);
- `start` is the first set's `done_at` (or now), `end` the last.

Merging with a watch workout -- in the vault, on save of a logged session and
on ingest of a source workout:
- When a logged session (own source, with exercises) and a source workout of
  a strength-like activity (strength, functional strength, core, HIIT, cross
  training) overlap in time, move the exercises onto the source workout and
  delete the logged one.
- Re-ingesting the same source workout must keep its `exercises` and `note`.
  Find where ingest updates an existing workout by key and keep those fields.
- Test both orders: logged first, then pushed; and pushed first, then logged.

### 3.3 What training works out

In `training.rs`:

- `muscle_volume(workouts, from, to) -> Vec<MuscleVolume { muscle, sets: f64, last_trained: Option<Timestamp> }>`:
  - working, drop and failure sets count; warm-ups do not;
  - a primary muscle counts 1 per set, a secondary 0.5;
  - every muscle is listed, zero included.
- `muscle_freshness(workouts, now) -> Vec<MuscleState { muscle, fatigue: f64, state: Freshness, recovered_at: Option<Timestamp> }>`:
  - each counted set adds `share × effort` (share 1 or 0.5; `effort =
    clamp(rpe / 8, 0.6, 1.25)`, or 1 with no rpe), decaying by
    `0.5^(hours_since / half_life)`;
  - `fatigue = sum / 10` (ten hard sets is fully fatigued), clamped to 0..1;
  - half-life is 30 h for quadriceps, hamstrings, glutes, lower back, chest,
    lats and middle back, and 20 h for the rest;
  - `Fresh` < 0.3 ≤ `Recovering` < 0.7 ≤ `Fatigued`;
  - `recovered_at`: when fatigue falls below 0.3 at this rate.
  - Doc comment: a rough model to read as such.
- `one_rep_max(weight_kg, reps) -> Option<f64>`: Epley, `w × (1 + reps/30)`,
  for 1..=12 reps.
- `exercise_history(workouts, exercise, limit) -> Vec<ExerciseSession { workout_id, at, sets, best_e1rm, volume_kg }>`.
- `records(workouts) -> Vec<PersonalRecord { exercise, name, kind (HeaviestWeight | BestE1rm | MostReps), value, at, workout_id }>`.
- `session_load(workout, profile_age, resting_hr) -> f64`: "load points" =
  effort (1..10) × minutes. Effort is the first of:
  - `workout.effort`;
  - from heart rate: `1 + 9 × clamp((avg_hr − rest) / (max − rest), 0, 1)`,
    with max = `208 − 0.7 × age`, or 190 with no age, and rest = resting HR or
    60;
  - the mean RPE of its sets;
  - 5.
- `training_load(workouts, today, ...) -> TrainingLoad { acute: f64, chronic: f64, ratio: Option<f64>, band: LoadBand, by_day: Vec<(Date, f64)> }`:
  - acute = the last 7 days' sum;
  - chronic = the last 28 days' sum ÷ 4;
  - band: `Building` > 1.3, `Steady` 0.8–1.3, `Easing` < 0.8, `Unknown` with
    no chronic load.
- Heart-rate zones:
  - `hr_zones(samples, start, end, max_hr) -> [f64; 5]`: minutes in Z1 50–60%,
    Z2 60–70, Z3 70–80, Z4 80–90 and Z5 90%+ of max HR;
  - each sample lasts until the next, capped at 60 s;
  - max HR is `208 − 0.7 × age`, else the highest `max_hr` of the last year's
    workouts if at least 150, else 190.

### 3.4 Readiness

`crates/jatayu-core/src/health/readiness.rs`:
`readiness(date, inputs) -> Readiness { date, score: Option<u8>, parts: Vec<ReadinessPart> }`,
with `ReadinessPart { key, label, value, baseline, unit, score: u8 }`.

Inputs for the night ending on `date`:
- HRV: the mean of samples in the sleep window, or 00:00–08:00 local with no
  sleep;
- resting HR: that day's value;
- the sleep score from `health::sleep`;
- wrist temperature and breathing rate: the mean in the sleep window.

Baseline: the 30 days before, with at least 7 days of data, else that part is
left out. `z = (value − mean) / max(sd, floor)`, with floors HRV 5 ms, resting
HR 1.5 bpm, temperature 0.15 °C, breathing 0.5 /min.

| part | score | weight |
|---|---|---|
| HRV | `50 + 15z` | 0.35 |
| resting HR | `50 − 15z` | 0.2 |
| sleep | the sleep score | 0.3 |
| wrist temperature | `100 − 25·abs(z)` | 0.075 |
| breathing | `100 − 25·abs(z)` | 0.075 |

- Each part score is clamped to 0..100.
- The weights are renormalised over the parts present.
- No score unless HRV or resting HR is present plus one more part.

Test with built samples.

### 3.5 Commands (service, scope Health)

Read:
- `exercise_library { query?, muscle?, commonOnly?, limit? } -> ExerciseInfo[]` (own exercises included, `own: true`).
- `training_summary { from: Date, to: Date } -> TrainingSummary { volume, freshness, records (latest 10), load, sessions }`; `sessions` are the range's workouts with exercises.
- `exercise_history { exercise, limit? }`.
- `health_readiness { date } -> Readiness`.
- `workout_zones { id } -> { maxHr, minutes: [5] }`.

Write:
- `save_own_exercise`, `delete_own_exercise`, `save_routine`,
  `delete_routine`. Their change kind is the settings' existing one.
- `save_workout` (exists) carries `exercises`.

### 3.6 Assistant tools

Write:
- **`log_sets`** -- arguments:
  - `exercises: [{ exercise: string, sets: [{ reps?, weight?, unit? ("kg"|"lb"), seconds?, metres?, rpe?, warmup? }] }]`;
  - `at?`, `muscles?` (for an exercise the library lacks).
  - Behaviour:
    - adds to the open session -- the newest own-source workout with
      exercises whose last set was under 90 minutes ago -- or starts one;
    - matches each name with `best_exercise`, then own exercises; one that
      matches nothing becomes an own exercise when `muscles` are given, and is
      refused otherwise, asking for its muscles;
    - stamps `done_at` = `at` or now;
    - pounds × 0.45359237 = kg.
  - Answer: the session id; per exercise, the sets now logged today and the
    last set; any record broken; and a one-line summary for voice.
  - Description:
    - "same again" means repeat the last set the previous answer showed;
    - log what they say happened, never a plan;
    - for voice, answer in a few words.

Read:
- **`training`** -- `{ days? (default 7), exercise? }`: this week's sets per
  muscle against the person's range, freshness, the last session of
  `exercise` with its sets, records, and the load band.
- **`readiness`** -- `{ date? }`: score and parts, read out plainly, "not
  medical advice".

Kit words: gym, sets, reps, rep, lift, lifted, lifting, bench, squat,
deadlift, curls, push-ups, pull-ups, plank, training, muscle, muscles, sore,
recovery, readiness, recovered.

### Phase 3 checks

As Phase 1, plus `cargo.sh test -p jatayu-core --lib health::training
health::readiness` and `-p jatayu-vault --test health_data` with the merge
tests.

## Phase 4 -- Training (UI)

A new Health view, `training`, after `activity` in `HEALTH_VIEWS`, with a
`health-training` symbol (an existing dumbbell-like glyph, or add one beside
the other `health-*` symbols).

**Training view:**
- a "Start workout" button, or "Resume workout" with the open session's time;
- **This week**, one row per muscle:
  - sets this week against the person's range: a meter with the range shaded;
  - a freshness chip (Fresh / Recovering / Fatigued) with text;
  - sorted by least-trained first;
- **Recent sessions:** date, exercises, set count, volume, and records as
  "PR" chips; each opens the workout;
- **Records**;
- **Load**: daily load columns for 8 weeks with the acute and chronic lines,
  and the band in words ("Building fast — the last week was 1.4× your
  usual").

**Workout logger** (`HealthWorkoutLogger.svelte`), full screen on the phone,
a wide dialog on the desktop:
- Exercise picker:
  - search, "Recent", "Common" and muscle filter chips;
  - every result shows its primary muscles;
  - "Create exercise" with name, muscles and measure.
- One block per exercise; the sets grid's columns follow `measure`:
  - weight × reps, reps, time, or distance + time;
  - the previous session's numbers as placeholders ("last time 80 × 8");
  - a ✓ per set stamps `done_at` and starts the rest timer;
  - "+ Set" copies the last set; swipe or long-press a set to delete;
  - a warm-up toggle per set; RPE is optional, tucked behind a "…".
- Rest timer:
  - the default comes from settings;
  - ±15 s buttons;
  - at zero, `navigator.vibrate?.(200)` and a short sound (use the app's
    existing cue sound if there is one, else none).
- Saving: the session saves through `saveWorkout` after every change, so
  closing the app loses nothing. "Finish" closes the logger and shows a
  summary: duration, sets, volume, records, and the muscles worked as a list.
- Routines: "Save as routine" from the summary; "Start from routine" in the
  picker, which pre-fills exercises and sets as placeholders.
- Units: kg or lb from the Health settings' units, stored as kg.

**Workout detail** (`HealthWorkout.svelte`):
- shows exercises and sets, the muscles worked, and heart-rate zones as a
  five-segment stacked bar with labels;
- sets are editable here.

Mock data: two weeks of sessions, records and a load series.

Tests: a store test for logging a set, resuming a session and routines.
svelte-check, lint, format, types-drift.

## Phase 5 -- Mind (Rust and UI)

### 5.1 The record

A new record kind `HealthEntry`. Mirror `Meal`'s plumbing file by file: every
file that names `Meal`, `MealId` or the meals table names `HealthEntry` the
same way. That is:
- the id (`id.rs`, prefix `hentry`);
- `RecordKind`;
- the store trait and conformance tests;
- `store-sql/health.rs`, with a schema step 4 adding a `health_entries` table
  shaped like the meals table, plus `SCHEMA_VERSION` 4;
- the vault methods;
- trash and transfer parts;
- `events.rs` change kind;
- commands `list_health_entries { from?, to?, kinds? }`,
  `save_health_entry`, `delete_health_entry`;
- the SQLite tests;
- `types.ts`, `api.ts`, the mock.

```rust
pub struct HealthEntry {
    pub id: HealthEntryId,
    pub at: Timestamp,
    pub offset_min: i16,
    pub kind: EntryKind,
    pub note: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum EntryKind {
    /// Apple's scale: -3 very unpleasant .. 3 very pleasant.
    Mood { valence: i8, feelings: Vec<String>, about: Vec<String>, momentary: bool },
    Checkin { instrument: Instrument, answers: Vec<u8>, score: u8 },
    Pain { region: BodyRegion, side: Side, intensity: u8, quality: String },
    Injury { region: BodyRegion, side: Side, name: String, since: Date,
             healed: Option<Date>, avoid_loading: bool },
}
pub enum Instrument { Phq9, Gad7 }
pub enum Side { Left, Right, Both, Centre }
pub enum BodyRegion {   // the 17 muscles, then the rest of the body
    Abdominals, Abductors, Adductors, Biceps, Calves, Chest, Forearms, Glutes,
    Hamstrings, Lats, LowerBack, MiddleBack, Neck, Quadriceps, Shoulders,
    Traps, Triceps, Head, Hand, Foot, Elbow, Wrist, Knee, Ankle, Hip,
}
```

Validation in the vault:
- valence -3..=3;
- intensity 0..=10;
- a check-in's answers are 0..=3 and number 9 (PHQ-9) or 7 (GAD-7), and
  `score` is recomputed from them, never trusted.

### 5.2 Check-ins

`crates/jatayu-core/src/health/mind.rs` holds the questions, the bands and
the due rule.

**PHQ-9** -- "Over the last 2 weeks, how often have you been bothered by any
of the following problems?"
1. Little interest or pleasure in doing things
2. Feeling down, depressed, or hopeless
3. Trouble falling or staying asleep, or sleeping too much
4. Feeling tired or having little energy
5. Poor appetite or overeating
6. Feeling bad about yourself — or that you are a failure or have let
   yourself or your family down
7. Trouble concentrating on things, such as reading the newspaper or
   watching television
8. Moving or speaking so slowly that other people could have noticed? Or the
   opposite — being so fidgety or restless that you have been moving around
   a lot more than usual
9. Thoughts that you would be better off dead or of hurting yourself in some
   way

Bands: 0–4 minimal, 5–9 mild, 10–14 moderate, 15–19 moderately severe, 20–27
severe.

**GAD-7** -- "Over the last 2 weeks, how often have you been bothered by the
following problems?"
1. Feeling nervous, anxious, or on edge
2. Not being able to stop or control worrying
3. Worrying too much about different things
4. Trouble relaxing
5. Being so restless that it is hard to sit still
6. Becoming easily annoyed or irritable
7. Feeling afraid as if something awful might happen

Bands: 0–4 minimal, 5–9 mild, 10–14 moderate, 15–21 severe.

Answers for both: Not at all (0), Several days (1), More than half the days
(2), Nearly every day (3).

**Due rule.** `HealthSettings.mind: MindSettings { checkins: bool (false) }`.
When `checkins` is on, a check-in is due 14 days after the last of its kind,
or now if there was none.

**Safety -- this is not optional.** A PHQ-9 with question 9 answered above 0
is flagged `needs_support: true` everywhere it is returned (command, tool,
dashboard).
- The UI shows a support panel at once, before the score:
  - "If you're thinking about hurting yourself, you deserve support now.";
  - "In the US, call or text 988.";
  - "Elsewhere, findahelpline.com lists free, confidential lines.";
  - "If you're in danger, call your local emergency number.".
- No notification ever carries a check-in's content.
- Every score shows "A screening, not a diagnosis."

### 5.3 Meditation

Manual sessions are `mindful_minutes` interval samples, written through the
code behind the existing `add_health_reading` with source "Jatayu".

`mind_summary { from, to } -> MindSummary`:
- `mindful_by_day`;
- `streak` (days in a row with any mindful minutes, ending today or
  yesterday);
- `sessions`;
- `mood_by_day` (mean valence and count);
- `latest_checkins` (the latest of each instrument, with band and
  `needs_support`);
- `due: Vec<Instrument>`.

### 5.4 Assistant tools

Write:
- `log_mood { valence, feelings?, about?, note?, at? }`.
- `log_meditation { minutes, at? }`.
- `log_pain { region, side?, intensity, quality?, at? }`.
- `set_injury { region, side?, name, since?, healed?, avoid_loading? }`, which
  creates or updates by region and side.

Read:
- `mind { days? }`: the summary, in words.

Tool descriptions say:
- check-ins are filled in on the Mind page, not in chat: offer to open it;
- when a returned check-in has `needs_support`, answer with care and the
  support lines above, and never diagnose.

Kit words: mood, feel, feeling, felt, anxious, anxiety, stressed, stress,
depressed, sad, happy, meditate, meditated, meditation, mindful, breathing
exercise, pain, hurts, ache, injury, injured.

### 5.5 UI -- the Mind view

A new Health view, `mind`, after `sleep`. It holds:

- **How are you?**
  - Seven buttons from "Very unpleasant" to "Very pleasant" (text, with a
    shape cue, not colour alone).
  - Then feelings chips:

    amazed, amused, brave, calm, confident, content, excited, grateful, happy,
    hopeful, joyful, passionate, peaceful, proud, relieved, satisfied, angry,
    annoyed, anxious, ashamed, disappointed, discouraged, drained,
    embarrassed, frustrated, guilty, hopeless, irritated, lonely,
    overwhelmed, sad, scared, stressed, worried, indifferent

  - Then "What's affecting you?" chips:

    health, fitness, self-care, hobbies, identity, spirituality, community,
    family, friends, partner, dating, tasks, work, education, travel,
    weather, current events, money

  - An optional note, then Save.
- **Mood over 30 days:** one dot per entry and a 7-day average line (house
  style).
- **Meditation:**
  - minutes per day for 30 days, as columns;
  - the streak;
  - "Log a session" (minutes, and when).
- **Check-ins:**
  - off → an explanation and a switch;
  - on → due or next-due date for each, a "Start" button, and history (score
    and band per date);
  - the form shows one question per screen on the phone, all on one page on
    the desktop, with the 4 answers as large buttons;
  - the safety panel as in 5.2.

The Pain and injury UI comes with the body in Phase 6. Until then, an "Aches
and injuries" list on the Mind view, with an add form (region select, side,
intensity).

Checks as in Phases 1 and 2. Also the SQLite store tests (`cargo.sh test -p
jatayu-store-sqlite --lib`) and the schema goldens. Postgres can't run here;
say so.

## Phase 6 -- The 3D body

### 6.1 The asset pipeline

`scripts/body/build.py` (Python 3, numpy; no other packages). It downloads a
pinned commit of `makehumancommunity/makehuman`'s assets to a cache folder
given as an argument (`--cache ~/.cache/jatayu-body`). Use raw.githubusercontent
URLs at the commit `a8bc2d54ff0ac92e78ff71431b1023eda42bf482` (master on Dec
17 2026), recorded in the script. In `base.obj` the `body` group is 13,378
quads over 13,380 vertices; every other group (`helper-*`, `joint-*`) is left
out, which also leaves out the separate genital helper -- the body is a
mannequin. Files:
- `makehuman/data/3dobjs/base.obj`;
- `makehuman/data/targets/macrodetails/*.target`, plus `height/` and
  `proportions/`;
- `makehuman/data/rigs/default.mhskel` and `default_weights.mhw`.

The assets are CC0 (`LICENSE.md` there, section C). The MakeHuman *program*
is AGPL: read `makehuman/apps/humanmodifier.py` to learn how the macro
modifiers blend targets, then write the arithmetic afresh in the script. Do
not copy its code.

The script writes three files.

**`ui/public/body/body.glb`** -- glTF 2.0 binary, one mesh:
- **Geometry:** only the `body` group's faces from `base.obj` (no eyes,
  teeth, tongue, helpers, joints), re-indexed and triangulated.
- **Base shape:** female, age 25, average muscle, average weight, average
  height, proportions ideal, ethnic mix ⅓ each.
- **Morph targets** (`POSITION` deltas only, quantised to normalised SHORT
  with `KHR_mesh_quantization`, named in `mesh.extras.targetNames`):
  - `male`: male at the base's other settings;
  - for each of `f` (female) and `m` (male):
    - `<g>_old`: age 90 rather than 25;
    - `<g>_heavy` and `<g>_light`: max and min weight;
    - `<g>_muscular` and `<g>_slight`: max and min muscle;
    - `<g>_tall` and `<g>_short`: max and min height;
  - each `<g>_*` delta is measured from that sex's own base.
- **Region attribute:** a custom vertex attribute `_REGION` (UNSIGNED_BYTE),
  one id per vertex from the `BodyRegion` order in 5.1 (0..24), plus 255 for
  "none".

**`ui/public/body/body.json`**:
- the target names;
- each sex's standing height in cm at min, base and max height (measure the
  mesh: top of the head to the soles, with MakeHuman units in decimetres);
- the region names;
- for each region, a centre point and the outward normal, for callouts and
  markers;
- anchor points `heart` and `lungs` (inside the chest, for the recovery
  lens).

**`ui/public/body/LICENSE.txt`**: "Body mesh and shape targets from
MakeHuman (makehumancommunity.org), CC0 1.0. Derived by scripts/body/build.py."

**Regions.** Assign each vertex from the rig weights (its bone of greatest
weight) and its rest-pose normal and position:

| bone family | region |
|---|---|
| head and neck bones | `Head` above the jaw line, `Neck` below |
| clavicle / shoulder | `Shoulders` (deltoid cap); the top of the back between neck and shoulders → `Traps` |
| upper arm | front-facing → `Biceps`; back-facing → `Triceps`; the top fifth → `Shoulders` |
| lower arm | `Forearms`; the band nearest the elbow joint → `Elbow`; nearest the wrist → `Wrist` |
| hand and finger bones | `Hand` |
| upper spine / chest, front | `Chest` above the lowest rib, else `Abdominals` |
| upper spine, back | `Traps` (upper centre), `MiddleBack` (centre), `Lats` (the outer thirds) |
| lower spine, back | `LowerBack` |
| pelvis, front | `Abdominals` above the hip crease; `Hip` at the sides |
| pelvis, back | `Glutes` |
| upper leg | front → `Quadriceps`; back → `Hamstrings`; inner → `Adductors`; outer upper third → `Abductors`; the band nearest the knee → `Knee` |
| lower leg | back → `Calves`; front → `Calves` too (no tibialis region); nearest the ankle → `Ankle` |
| foot and toe bones | `Foot` |

These are heuristics. In the report, include a top and a side render:
- write a small debug PNG with numpy, projecting vertices coloured by region
  for the front and back views, to `~/.cache/jatayu-body/regions-front.png`
  and `-back.png`;
- check them by eye;
- adjust the thresholds until each region looks like the muscle it names.

Size budget: under 1.5 MB for `body.glb`. If it is over, drop the
`_light`/`_slight` targets first.

### 6.2 The scene

`ui/src/lib/body-scene.ts` is a three.js module, lazily imported like
`companion-scene.ts`. Load the glb with `GLTFLoader` from
`three/examples/jsm/loaders/GLTFLoader.js`; check in its source how it names
custom attributes (`_REGION` becomes `_region`).

```ts
createBodyScene(canvas: HTMLCanvasElement, opts: { style: 'skin' | 'glass' }): Promise<BodyScene>
interface BodyScene {
  setShape(shape: BodyShape): void          // bakes morphs on the CPU, recomputes normals
  setRegionTints(tints: Partial<Record<BodyRegion, { color: string; strength: number }>>): void
  setMarkers(markers: { region: BodyRegion; side: Side; size: number; label: string }[]): void
  anchors(): Record<string, { x: number; y: number; visible: boolean }> // screen positions for HTML callouts
  snap(view: 'front' | 'back' | 'left' | 'right'): void
  onPick(cb: (hit: { region: BodyRegion; side: Side } | null) => void): void
  resize(): void
  dispose(): void
}
interface BodyShape { build: number; age: number; heightCm: number | null; weight: number; muscle: number; skin: string }
```

- **Shape is baked once per change, not animated:**
  - positions = base + Σ influence × delta;
  - `male` influence = `build`;
  - each `f_*` target scaled by `(1 − build)`, each `m_*` by `build`;
  - `old` influence = `clamp((age − 25) / 65, 0, 1)`;
  - height picks the `tall`/`short` influence that makes the measured height
    match `heightCm` from `body.json`, then scales uniformly for the rest;
  - `weight` and `muscle` in −1..1 map to the light/heavy and slight/muscular
    pairs;
  - then `computeVertexNormals()`.
- **Material** is `MeshStandardMaterial` with `onBeforeCompile`:
  - the region id is read per vertex and looked up in a 32×1 `DataTexture`
    of tints;
  - the tint mixes over the skin colour by strength;
  - the glass style is a fresnel rim with low opacity, depth-write on.
  - Theme: read colours from CSS variables at creation, and again on a theme
    change.
- **Rendering on demand:** render only after a change, a drag, a hover or a
  resize; never a constant loop.
  - Drag rotates about the vertical axis; vertical drag tilts within ±20°.
  - Wheel and pinch zoom within limits.
  - `snap` tweens over 250 ms, or jumps with `prefers-reduced-motion`.
- **Picking:** raycast to the face, take its first vertex's region; the side
  comes from the sign of the hit's x in model space (decide which sign is the
  person's left and document it).
- **No WebGL:** `createBodyScene` rejects, and the component shows the list
  instead.

`ui/src/components/HealthBody.svelte`:
- the canvas, plus front/back/left/right buttons;
- an HTML overlay for callouts at `anchors()`;
- a lens switcher (Muscles · Recovery · Pain);
- a details panel for the picked region;
- an always-present, collapsible list of every region with its value and
  state, which is the accessible view and the no-WebGL view.

Lenses:
- **Muscles:**
  - tint by freshness: fatigued = the theme's danger token, recovering =
    warning, fresh = success, untrained in 14 days = none;
  - a toggle "Weekly sets" tints by sets against the range;
  - picking shows last trained, sets this week, top exercises, and
    "Log a workout".
- **Recovery:**
  - a whole-body tint by readiness score;
  - callouts at `heart` (resting HR, HRV vs baseline) and `lungs` (breathing
    rate, oxygen) from `health_readiness`.
- **Pain:**
  - markers for pain entries in the last 30 days, sized by intensity, and an
    outline tint for active injuries;
  - picking opens "Log pain here" with the region and side filled in;
  - an injury with `avoid_loading` makes the workout logger flag exercises
    whose muscles meet it.

  Joints map to muscles: Knee → quadriceps, hamstrings, calves; Elbow →
  biceps, triceps, forearms; Wrist → forearms; Shoulders → shoulders, chest,
  traps; LowerBack → lower back; Hip → glutes, adductors, abductors,
  hamstrings; Ankle → calves.

**The body's shape** comes from the profile. Without a profile it is neutral:
build 0.5, age 35, average height and weight, skin tone III. With
`shape_from_weight`:
- weight comes from BMI: 17 → −1, 22 → 0, 35 → +1;
- muscle comes from lean mass if known, else 0.

Check in a headless browser with software WebGL (`--use-angle=swiftshader
--enable-unsafe-swiftshader`). Screenshot all three lenses and front/back
views, at two body shapes, in light and dark, and put the PNG paths in the
report.

## Phase 7 -- The dashboard and insights

### 7.1 `health_dashboard`

`health_dashboard { date, days (7 | 30 | 90) } -> HealthDashboard` (Read,
Health) gathers in one call:
- readiness;
- training summary (volume, freshness, load);
- mind summary;
- nutrition today and the range's vitamin and mineral coverage;
- medicines due;
- trends over `days`, one series per:
  - weight (with a 7-day smoothed line);
  - resting HR and HRV, each with its 30-day baseline;
  - sleep score;
  - training load;
  - VO2 max (always the last year);
  - glucose time in range (when a CGM exists);
  - mood (daily mean);
  - mindful minutes.

Reuse the functions the separate commands use; no second implementation.

### 7.2 Insights

`crates/jatayu-core/src/health/insights.rs` compares, over the last 90 days:
- days with alcohol ≥ 28 g (two US drinks, from meals' `alcohol_g`) against
  the next night's HRV and sleep score, compared with other nights;
- days with caffeine after 14:00 (meals with `caffeine_mg` ≥ 50) against
  that night's sleep score;
- workout days against rest days, for that night's sleep score;
- the previous night's sleep score against mood.

Rules:
- Report only comparisons with at least 7 days in each group and a
  difference of at least 5%.
- Word them as "tended to", with the counts: "Your HRV was 8% lower after
  the 11 nights you had 2+ drinks than after the other 54."
- Never claim a cause.

Expose them as:
- a tool `health_insights` (Read);
- part of `health_dashboard`.

### 7.3 The Dashboard view

`today` stays the view's id (saved preferences use it); its label becomes
"Dashboard". `HealthToday.svelte` becomes the dashboard:

1. **Top strip** of `StatTile`s: Readiness · Last night · Activity · Eaten
   today (energy and protein) · Mood · Medicines due. Each opens its view.
2. **The body** (`HealthBody`), Muscles lens by default.
3. **Trends**, as small multiples with a 7 / 30 / 90 day switch, in the house
   style, one chart per series in 7.1. A series with no data is left out,
   not drawn empty.
4. **Insights**, two or three sentences, with the counts.
5. **The cards Today already has** (medications, medicine timing, tests
   coming due, workouts), kept below.

On the phone the strip scrolls horizontally, the body is 60% of the viewport
height, and the trends are one column.

### Phase 7 checks

All earlier checks, the full UI check (`ui.sh check` -- the supervisor runs
it), and headless screenshots of the dashboard at 1440 px and 390 px in light
and dark, listed in the report.

## Out of scope for this plan

- Reading sex, birth date and skin type from HealthKit on the phone: the
  Swift side cannot be built on Linux; the Apple export covers it for now.
- Importing Apple's State of Mind: Health Auto Export lists it, but its JSON
  shape needs a real push to verify.
- Hevy / Strong imports.
- Per-muscle anatomy (a skinned muscle layer).
- Upper-limit judgement for vitamin A.

## Delivered

Built Dec 17-18 2026 in seven phases, each by an agent (opencode, DeepSeek
V4.1 Flash) and reviewed and corrected by the supervisor. Where the code
departs from the plan above:

- **Nutrition.** As planned. Supplement-label lines naming a compound
  ("ferrous sulfate 325 mg", "calcium carbonate") are not counted as the
  element -- a salt weighs two to five times its mineral -- and come back as
  "Not read" for the person to enter. The 7-day vitamin average divides by
  the days something was logged, not by seven.
- **Supplements.** `Medication.contents` is what one dose holds. The
  assistant still has no tool that creates or changes a medication or a
  supplement (the boundary in `agent/tools/health.rs` is kept); it logs a
  supplement's dose with `log_dose`, and supplements are made in Health.
- **Training.** Health's routines are `save_training_routine` /
  `delete_training_routine` (`TrainingRoutine` in TS), since the assistant's
  routines own the plain names. A session merged onto a watch's strength
  workout takes only the sets it does not already hold, counted rather than
  matched (three equal sets arriving where one is held add two), so a stale
  window saving it again adds nothing twice; the assistant's `log_sets`
  keeps adding to such a merged session while it is open, and prefers the
  person's own exercise over a near name in the library.
- **Mind.** `HealthEntry` is schema step 4. A PHQ-9's score and
  `needs_support` are recomputed by the vault on every save; the support
  lines show in the form the moment question 9 is answered above zero, not
  only after a save. Meditation is also a command (`log_meditation`), so the
  Mind page writes interval samples. The Postgres schema golden was written
  by hand and checked against a live Postgres. `set_injury` updates the
  open injury in that place, keeping what it is not told; a new one where
  an old one healed is its own record. An imported check-in is
  range-checked and scored from its answers.
- **Body.** `scripts/body/build.py` builds `ui/public/body/body.glb`
  (1.45 MB, 15 morph targets, quantised, sparse where a target leaves the
  head, hands and feet alone) from MakeHuman's CC0 assets; the person's
  left is +x. Chest and abdominals split at 3.1 dm. "Fresh" muscles take
  only a faint tint; recovering and fatigued carry the colour. No wheel
  zoom: a wheel listener slows every pane's scrolling on WebKitGTK
  (`lib/wheel.ts`) and would hijack the dashboard's scroll, so zoom is pinch
  and − / + buttons.
- **One look (Dec 18).** The first look, a skin-toned figure, read as
  dated; of five looks drawn side by side Hari picked frosted glass on a
  deep navy stage, in both themes. Skin and Glass are gone as a setting,
  and skin tone no longer colours the body (it stays a profile fact). The
  build styles the mesh (the face smoothed, the arms lowered, both linear
  so every target follows), relaxes the region painting into smooth
  borders (each region's field diffused, edges placed where two fields
  cross), and ships the borders as a second mesh of lines with the same
  targets, plus each vertex's distance to its border, from which a muscle's
  glow fades in. The glass draws its depth first, so only the nearest
  surface shows.
- **The body's console (Dec 18).** The body no longer takes the card's
  width. It sits in the middle of one dark console with the lens's numbers
  in panels either side: the week's sets, a split bar of muscle states and
  each muscle's sets against the target band (Muscles); a readiness ring
  with its parts, and heart and lungs cards drawn to the chest by
  hairlines (Recovery); recent aches and active injuries (Pain). A picked
  region's card opens at the top of the right column. The console is dark
  in every theme and carries the dark theme's status colours, which the
  tints read too. Under 800px the panels stack under the body, a picked
  region's card first.
- **Dashboard and insights.** As planned; the mood comparison is said in
  points on its -3..3 scale (a percentage of a mean near zero means
  nothing), at least 0.3 points apart. Baselines read the days before a
  short window, and the load chart covers the whole window.
