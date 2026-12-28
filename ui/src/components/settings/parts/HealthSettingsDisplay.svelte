<script lang="ts">
  // Settings → Health → Units & food: how a number is shown, and the one key
  // the app needs.
  //
  //   Units        Storage is always in one unit (kg, metres, kcal, mg/dL);
  //                this only changes what is drawn and what a typed number is
  //                taken to mean. One question, US or metric; the separate
  //                rows show only for a mix of one's own, and glucose always
  //                has its own because it follows neither.
  //   Food lookup  a key for the USDA's FoodData Central, held here as Money
  //                holds Plaid's: typed into a `SecretRow`, sent once, the
  //                field emptied whatever the answer, and only the last
  //                characters ever shown.

  import { unitSystem, withSystem, type UnitSystem } from '../../../lib/health/health'
  import { health } from '../../../lib/health/health.svelte'
  import { sessions } from '../../../lib/sessions/sessions.svelte'
  import { openExternal } from '../../../lib/shell/open-external'
  import { app } from '../../../lib/state.svelte'
  import type { HealthUnits } from '../../../lib/types'
  import ConfirmDialog from '../../ui/ConfirmDialog.svelte'
  import Loading from '../../ui/Loading.svelte'
  import ChoiceRow from '../ChoiceRow.svelte'
  import SecretRow from '../SecretRow.svelte'
  import SettingsSection from '../SettingsSection.svelte'

  /** Where api.data.gov hands out keys. A constant: nothing here opens an
   *  address that came from data. */
  const KEY_SIGNUP = 'https://api.data.gov/signup/'

  const settings = $derived(health.settings)
  const keys = $derived(health.keys)

  // ── units ─────────────────────────────────────────────────────────────

  interface UnitRow {
    key: Exclude<keyof HealthUnits, 'lifting'>
    label: string
    options: { value: string; label: string }[]
  }

  const GLUCOSE: UnitRow = {
    key: 'glucose',
    label: 'Blood glucose',
    options: [
      { value: 'mg/dL', label: 'mg/dL' },
      { value: 'mmol/L', label: 'mmol/L' },
    ],
  }

  /** What "My own mix" chooses one at a time. */
  const UNITS: UnitRow[] = [
    {
      key: 'weight',
      label: 'Weight',
      options: [
        { value: 'kg', label: 'Kilograms (kg)' },
        { value: 'lb', label: 'Pounds (lb)' },
      ],
    },
    {
      key: 'distance',
      label: 'Distance',
      options: [
        { value: 'km', label: 'Kilometers (km)' },
        { value: 'mi', label: 'Miles (mi)' },
      ],
    },
    {
      key: 'temperature',
      label: 'Temperature',
      options: [
        { value: 'C', label: 'Celsius (°C)' },
        { value: 'F', label: 'Fahrenheit (°F)' },
      ],
    },
    {
      key: 'length',
      label: 'Height and length',
      options: [
        { value: 'cm', label: 'Centimeters (cm)' },
        { value: 'in', label: 'Feet and inches' },
      ],
    },
    {
      key: 'energy',
      label: 'Energy',
      options: [
        { value: 'kcal', label: 'Calories' },
        { value: 'kJ', label: 'Kilojoules' },
      ],
    },
  ]

  /** "My own mix" was picked, which changes nothing stored until a row does. */
  let mixing = $state(false)
  const system = $derived<UnitSystem>(!settings || mixing ? 'own' : unitSystem(settings.units))

  /** A session under way warms up on the plates of the unit lifted in, however
   *  that came to change. */
  function saveUnits(units: HealthUnits) {
    const before = health.liftingUnit
    health.patchSettings({ units })
    if (health.liftingUnit !== before) sessions.platesChanged(health.liftingUnit === 'lb')
  }

  function setSystem(next: UnitSystem) {
    mixing = next === 'own'
    const current = health.settings
    if (!current || next === 'own') return
    saveUnits(withSystem(current.units, next))
  }

  function setUnit(key: keyof HealthUnits, value: string) {
    const current = health.settings
    if (!current) return
    // A change to one row keeps the rows open, though it may now match US or metric.
    if (key !== 'glucose') mixing = true
    saveUnits({ ...current.units, [key]: value })
  }

  /** Its own answer, and no part of the mix: empty is as body weight. */
  function setLifting(value: string) {
    const current = health.settings
    if (!current) return
    saveUnits({ ...current.units, lifting: value || null })
  }

  // ── food lookup key ───────────────────────────────────────────────────

  let removingKey = $state(false)

  async function saveKey(key: string): Promise<boolean> {
    await health.saveKeys(key)
    // Whatever happened, the key does not stay in the field.
    return true
  }

  async function removeKey() {
    removingKey = false
    await health.clearKeys()
  }
</script>

{#if !settings}
  <Loading />
{:else}
  <SettingsSection
    title="Units"
    note="Only how numbers are shown. What was recorded never changes."
  >
    <ChoiceRow
      label="Units"
      hint={system === 'us'
        ? 'Pounds, miles, °F, feet and inches.'
        : system === 'metric'
          ? 'Kilograms, kilometers, °C, centimeters.'
          : null}
      value={system}
      options={[
        { value: 'us', label: 'US' },
        { value: 'metric', label: 'Metric' },
        { value: 'own', label: 'My own mix' },
      ]}
      onchange={setSystem}
    />
    {#each system === 'own' ? [...UNITS, GLUCOSE] : [GLUCOSE] as u (u.key)}
      <ChoiceRow
        label={u.label}
        value={settings.units[u.key]}
        options={u.options}
        onchange={(v: string) => setUnit(u.key, v)}
      />
    {/each}
    <ChoiceRow
      label="Weights you lift"
      value={settings.units.lifting ?? ''}
      options={[
        { value: '', label: 'Same as body weight' },
        { value: 'kg', label: 'Kilograms (kg)' },
        { value: 'lb', label: 'Pounds (lb)' },
      ]}
      onchange={setLifting}
    />
  </SettingsSection>
{/if}

<SettingsSection
  title="Food lookup"
  note="Only the words you search for, or the barcode, leave {app.vaultPlace}."
  info="Food search uses USDA FoodData Central; barcodes use Open Food Facts. Without your own free key, you get only a few searches an hour."
>
  <SecretRow
    label="USDA food search key"
    stored={keys?.fdcKeySet ?? false}
    storedNote={keys?.fdcKeyHint ? `Ends …${keys.fdcKeyHint}` : null}
    link={{
      label: 'Get a free key',
      onclick: () => openExternal(KEY_SIGNUP),
    }}
    placeholder="Paste the key from api.data.gov"
    onsave={saveKey}
    onremove={() => (removingKey = true)}
  />
</SettingsSection>

{#if removingKey}
  <ConfirmDialog
    title="Remove the food lookup key?"
    detail="Searches go back to the shared key, which allows only a few an hour. Foods already in your log are not affected."
    confirmLabel="Remove key"
    onconfirm={() => void removeKey()}
    oncancel={() => (removingKey = false)}
  />
{/if}
