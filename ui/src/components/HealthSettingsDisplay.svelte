<script lang="ts">
  // Settings → Health → Units & food: how a number is shown, and the one key
  // the app needs.
  //
  //   Units        Storage is always in one unit (kg, metres, kcal, mg/dL);
  //                this only changes what is drawn and what a typed number is
  //                taken to mean.
  //   Food lookup  a key for the USDA's FoodData Central, held here as Money
  //                holds Plaid's: typed into this component's own field, sent
  //                once, the field emptied whatever the answer, and only the
  //                last characters ever shown.

  import { health } from '../lib/health.svelte'
  import { openExternal } from '../lib/open-external'
  import type { HealthSettings, HealthUnits } from '../lib/types'
  import ConfirmDialog from './ConfirmDialog.svelte'
  import Icon from './Icon.svelte'
  import Loading from './Loading.svelte'

  /** Where api.data.gov hands out keys. A constant: nothing here opens an
   *  address that came from data. */
  const KEY_SIGNUP = 'https://api.data.gov/signup/'

  const settings = $derived(health.settings)
  const keys = $derived(health.keys)

  function save(patch: Partial<HealthSettings>) {
    const current = health.settings
    if (!current) return
    void health.saveSettings({ ...$state.snapshot(current), ...patch })
  }

  // ── units ─────────────────────────────────────────────────────────────

  const UNITS: { key: keyof HealthUnits; label: string; options: [string, string][] }[] = [
    {
      key: 'glucose',
      label: 'Blood glucose',
      options: [
        ['mg/dL', 'mg/dL'],
        ['mmol/L', 'mmol/L'],
      ],
    },
    {
      key: 'weight',
      label: 'Weight',
      options: [
        ['kg', 'Kilograms (kg)'],
        ['lb', 'Pounds (lb)'],
      ],
    },
    {
      key: 'distance',
      label: 'Distance',
      options: [
        ['km', 'Kilometres (km)'],
        ['mi', 'Miles (mi)'],
      ],
    },
    {
      key: 'energy',
      label: 'Energy',
      options: [
        ['kcal', 'Calories (kcal)'],
        ['kJ', 'Kilojoules (kJ)'],
      ],
    },
    {
      key: 'temperature',
      label: 'Temperature',
      options: [
        ['C', 'Celsius (°C)'],
        ['F', 'Fahrenheit (°F)'],
      ],
    },
    {
      key: 'length',
      label: 'Height and length',
      options: [
        ['cm', 'Centimetres (cm)'],
        ['in', 'Inches (in)'],
      ],
    },
  ]

  function setUnit(key: keyof HealthUnits, value: string) {
    const current = health.settings
    if (!current) return
    save({ units: { ...current.units, [key]: value } })
  }

  // ── food lookup key ───────────────────────────────────────────────────

  let fdcKey = $state('')
  let savingKey = $state(false)
  let removingKey = $state(false)

  const canSaveKey = $derived(!savingKey && fdcKey.trim() !== '')

  async function saveKey() {
    if (!canSaveKey) return
    savingKey = true
    try {
      await health.saveKeys(fdcKey)
    } finally {
      // Whatever happened, the key does not stay in the field.
      fdcKey = ''
      savingKey = false
    }
  }

  async function removeKey() {
    removingKey = false
    await health.clearKeys()
  }
</script>

<div class="stack hs-tab">
  {#if !settings}
    <Loading />
  {:else}
    <section aria-labelledby="hs-units">
      <span class="eyebrow" id="hs-units">Units</span>
      <p class="hint">
        How numbers are shown. They are kept in one unit underneath, so changing this never changes
        what was recorded.
      </p>
      <div class="units">
        {#each UNITS as u (u.key)}
          <label class="setting">
            <span>{u.label}</span>
            <select
              value={settings.units[u.key]}
              onchange={(e) => setUnit(u.key, e.currentTarget.value)}
            >
              {#each u.options as [value, label] (value)}
                <option {value}>{label}</option>
              {/each}
            </select>
          </label>
        {/each}
      </div>
    </section>
  {/if}

  <section aria-labelledby="hs-food">
    <span class="eyebrow" id="hs-food">Food lookup</span>
    <p class="hint">
      Searching for a food uses the USDA’s FoodData Central, and scanning a barcode uses Open Food
      Facts. Only the words you search for, or the barcode, leave this computer. FoodData Central
      works without a key, but the shared one allows only a few searches an hour. A key of your own
      is free and removes that limit.
    </p>
    <div>
      <button class="link" onclick={() => void openExternal(KEY_SIGNUP)}>
        Get a free key at api.data.gov <Icon name="link" size={13} />
      </button>
    </div>

    {#if keys?.fdcKeySet}
      <div class="stored">
        <span>
          <Icon name="lock" size={14} />
          A key is set{keys.fdcKeyHint ? `, ending …${keys.fdcKeyHint}` : ''}.
        </span>
        <button class="link danger" onclick={() => (removingKey = true)}>Remove key</button>
      </div>
    {/if}

    <form
      class="form"
      onsubmit={(e: SubmitEvent) => {
        e.preventDefault()
        void saveKey()
      }}
    >
      <label class="setting">
        <span>{keys?.fdcKeySet ? 'Replace the key' : 'FoodData Central key'}</span>
        <input
          type="password"
          bind:value={fdcKey}
          placeholder="Paste the key from api.data.gov"
          spellcheck="false"
          autocomplete="new-password"
        />
      </label>
      <div class="save save-row">
        <button class="btn btn-primary" type="submit" disabled={!canSaveKey}>
          {savingKey ? 'Saving…' : 'Save key'}
        </button>
      </div>
    </form>
  </section>
</div>

{#if removingKey}
  <ConfirmDialog
    title="Remove the food lookup key?"
    detail="Searches go back to the shared key, which allows only a few an hour. Foods already in your log are not affected."
    confirmLabel="Remove key"
    onconfirm={() => void removeKey()}
    oncancel={() => (removingKey = false)}
  />
{/if}

<style>
  .units {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(14rem, 1fr));
    gap: var(--sp-3);
  }
  .form {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    min-width: 0;
  }
  .stored {
    display: flex;
    align-items: flex-start;
    gap: var(--sp-3);
    padding: var(--sp-3);
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--bg-sunken);
    font-size: var(--text-sm);
    min-width: 0;
  }
  .stored span {
    display: flex;
    flex: 1;
    flex-wrap: wrap;
    align-items: baseline;
    gap: var(--sp-1) var(--sp-2);
    min-width: 0;
    line-height: var(--leading-normal);
    color: var(--fg-muted);
  }
</style>
