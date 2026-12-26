<script lang="ts">
  // A food of one's own, from what its label says for 100 g.

  import { health } from '../../lib/health/health.svelte'
  import { fromDisplay } from '../../lib/health/health'
  import type { Food } from '../../lib/types'
  import { focusOnMount } from '../../lib/ui/focus'
  import { phone } from '../../lib/phone/phone.svelte'

  interface Props {
    onpick: (food: Food) => void
    onclose: () => void
  }

  const { onpick, onclose }: Props = $props()

  let name = $state('')
  let brand = $state('')
  let kcal = $state('')
  let carbs = $state('')
  let protein = $state('')
  let fat = $state('')
  let fibre = $state('')
  let servingName = $state('')
  let servingGrams = $state('')
  let problem = $state('')
  let saving = $state(false)

  const energyUnit = $derived(health.displayUnit('dietary_energy'))

  /** A typed number, or null when empty or unreadable. */
  function num(raw: string): number | null {
    const t = raw.trim().replace(',', '.')
    if (t === '') return null
    const n = Number(t)
    return Number.isFinite(n) && n >= 0 ? n : null
  }

  async function make() {
    if (saving) return
    problem = ''
    const title = name.trim()
    if (!title) {
      problem = 'Give the food a name.'
      return
    }
    const energy = num(kcal)
    const c = num(carbs)
    const p = num(protein)
    const f = num(fat)
    if (energy === null || c === null || p === null || f === null) {
      problem = 'Enter calories, carbs, protein and fat per 100 g. Use 0 for none.'
      return
    }
    const fiber = num(fibre)
    const grams = num(servingGrams)
    const units = health.settings?.units
    const now = new Date().toISOString()
    const food: Food = {
      id: crypto.randomUUID(),
      name: title,
      brand: brand.trim(),
      barcode: '',
      source: { type: 'own' },
      per100g: {
        kcal: units ? fromDisplay('dietary_energy', energy, units) : energy,
        carbsG: c,
        proteinG: p,
        fatG: f,
        ...(fiber !== null ? { fiberG: fiber } : {}),
        extra: {},
      },
      servings:
        servingName.trim() && grams && grams > 0 ? [{ name: servingName.trim(), grams }] : [],
      favorite: false,
      lastUsed: null,
      useCount: 0,
      createdAt: now,
      updatedAt: now,
    }
    saving = true
    try {
      const saved = await health.saveFood(food)
      if (saved) onpick(saved)
      else problem = 'Couldn’t save that food. Try again.'
    } finally {
      saving = false
    }
  }
</script>

<!-- Escape puts the form away, and not the dialog round it. -->
<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<form
  class="make"
  data-escape
  onsubmit={(e) => {
    e.preventDefault()
    void make()
  }}
  onkeydown={(e) => {
    if (e.key !== 'Escape' || e.defaultPrevented) return
    e.preventDefault()
    onclose()
  }}
>
  <h3 class="eyebrow">Make a food</h3>
  <div class="two">
    <label>
      <span>Name</span>
      <input class="field" bind:value={name} autocomplete="off" use:focusOnMount={!phone.on} />
    </label>
    <label>
      <span>Brand (optional)</span>
      <input class="field" bind:value={brand} autocomplete="off" />
    </label>
  </div>
  <p class="quiet">What the label says for 100 g (or 100 ml).</p>
  <div class="five">
    <label>
      <span>{energyUnit === 'kJ' ? 'Energy (kJ)' : 'Calories'}</span>
      <input class="field" bind:value={kcal} inputmode="decimal" />
    </label>
    <label>
      <span>Carbs (g)</span>
      <input class="field" bind:value={carbs} inputmode="decimal" />
    </label>
    <label>
      <span>Protein (g)</span>
      <input class="field" bind:value={protein} inputmode="decimal" />
    </label>
    <label>
      <span>Fat (g)</span>
      <input class="field" bind:value={fat} inputmode="decimal" />
    </label>
    <label>
      <span>Fiber (g)</span>
      <input class="field" bind:value={fibre} inputmode="decimal" />
    </label>
  </div>
  <div class="two">
    <label>
      <span>A serving is called (optional)</span>
      <input
        class="field"
        bind:value={servingName}
        placeholder="1 slice, 1 cup…"
        autocomplete="off"
      />
    </label>
    <label>
      <span>…and weighs (g)</span>
      <input class="field" bind:value={servingGrams} inputmode="decimal" />
    </label>
  </div>
  {#if problem}<p class="error" role="alert">{problem}</p>{/if}
  <div class="end">
    <button type="button" class="btn" onclick={onclose}>Cancel</button>
    <button type="submit" class="btn btn-outline" disabled={saving}>Save and use it</button>
  </div>
</form>

<style>
  .make {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
  }
  h3 {
    margin: 0;
  }
  label {
    display: flex;
    flex-direction: column;
    justify-content: flex-end;
    gap: var(--sp-1);
    min-width: 0;
    font-size: var(--text-sm);
    font-weight: 600;
    color: var(--fg-muted);
  }
  .two {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: var(--sp-3);
  }
  .five {
    display: grid;
    grid-template-columns: repeat(5, minmax(0, 1fr));
    gap: var(--sp-2);
  }
  .quiet {
    margin: 0;
    font-size: var(--text-xs);
    color: var(--fg-subtle);
  }
  .end {
    display: flex;
    justify-content: flex-end;
    gap: var(--sp-2);
  }
  :global([data-phone]) .two {
    grid-template-columns: minmax(0, 1fr);
  }
  :global([data-phone]) .five {
    grid-template-columns: repeat(3, minmax(0, 1fr));
  }
  :global([data-phone]) .make .btn {
    min-height: 44px;
  }
</style>
