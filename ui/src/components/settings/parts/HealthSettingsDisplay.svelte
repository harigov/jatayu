<script lang="ts">
  // Settings → Health → Units & food: how a number is shown, and the one key
  // the app needs.
  //
  //   Units        Storage is always in one unit (kg, metres, kcal, mg/dL);
  //                this only changes what is drawn and what a typed number is
  //                taken to mean.
  //   Food lookup  a key for the USDA's FoodData Central, held here as Money
  //                holds Plaid's: typed into a `SecretRow`, sent once, the
  //                field emptied whatever the answer, and only the last
  //                characters ever shown.

  import { health } from '../../../lib/health/health.svelte'
  import { openExternal } from '../../../lib/shell/open-external'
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

  const UNITS: {
    key: keyof HealthUnits
    label: string
    options: { value: string; label: string }[]
  }[] = [
    {
      key: 'glucose',
      label: 'Blood glucose',
      options: [
        { value: 'mg/dL', label: 'mg/dL' },
        { value: 'mmol/L', label: 'mmol/L' },
      ],
    },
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
        { value: 'km', label: 'Kilometres (km)' },
        { value: 'mi', label: 'Miles (mi)' },
      ],
    },
    {
      key: 'energy',
      label: 'Energy',
      options: [
        { value: 'kcal', label: 'Calories (kcal)' },
        { value: 'kJ', label: 'Kilojoules (kJ)' },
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
        { value: 'cm', label: 'Centimetres (cm)' },
        { value: 'in', label: 'Inches (in)' },
      ],
    },
  ]

  function setUnit(key: keyof HealthUnits, value: string) {
    const current = health.settings
    if (!current) return
    health.patchSettings({ units: { ...current.units, [key]: value } })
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
    {#each UNITS as u (u.key)}
      <ChoiceRow
        label={u.label}
        value={settings.units[u.key]}
        options={u.options}
        onchange={(v: string) => setUnit(u.key, v)}
      />
    {/each}
  </SettingsSection>
{/if}

<SettingsSection
  title="Food lookup"
  note="Only the words you search for, or the barcode, leave this computer."
  info="Food searches use the USDA’s FoodData Central, barcodes use Open Food Facts. The shared key allows only a few searches an hour. A key of your own is free and removes that limit."
>
  <SecretRow
    label="FoodData Central key"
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
