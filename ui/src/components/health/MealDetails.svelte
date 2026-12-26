<script lang="ts">
  // What few people change about a meal: its name and note, the supplements
  // taken with it, and each food's own numbers and vitamins.

  import { health } from '../../lib/health/health.svelte'
  import {
    applyFoodReference,
    clearFoodReference,
    fromDisplay,
    hasContents,
  } from '../../lib/health/health'
  import type { MealDraft, MealLine } from '../../lib/health/meal-draft.svelte'
  import { closesOnBack, phone } from '../../lib/phone/phone.svelte'
  import type { Dose, FoodMatch, Medication, Nutrients } from '../../lib/types'
  import { focusOnMount } from '../../lib/ui/focus'
  import Icon from '../ui/Icon.svelte'
  import Loading from '../ui/Loading.svelte'

  interface Props {
    draft: MealDraft
  }

  const { draft }: Props = $props()

  const uid = $props.id()
  let shown = $state(false)

  // ── vitamins and minerals from the table ─────────────────────────────

  /** Which food's picker is open. It sits under its food, so only one is. */
  let pickerFor = $state<number | null>(null)
  let query = $state('')
  let results = $state.raw<FoodMatch[]>([])
  let busy = $state(false)
  let ticket = 0
  let timer: ReturnType<typeof setTimeout> | null = null

  function stopTimer() {
    if (timer) clearTimeout(timer)
    timer = null
  }

  async function search(wanted: string) {
    const mine = ++ticket
    busy = true
    const rows = await health.searchFoodReferences(wanted, 8)
    if (mine !== ticket) return
    results = rows
    busy = false
  }

  function openPicker(line: MealLine) {
    stopTimer()
    pickerFor = line.key
    query = line.item.name
    results = []
    void search(query)
  }

  function closePicker() {
    stopTimer()
    ticket++
    pickerFor = null
    results = []
    busy = false
  }

  function change(value: string) {
    query = value
    stopTimer()
    timer = setTimeout(() => void search(value), 180)
  }

  $effect(() => stopTimer)

  const keys = () => health.micros.map((m) => m.key)

  function pick(line: MealLine, match: FoodMatch) {
    draft.patch(line.key, applyFoodReference($state.snapshot(line.item), match, keys()))
    closePicker()
  }

  closesOnBack(
    () => phone.on && pickerFor !== null,
    () => closePicker(),
  )

  // ── a food's own numbers ─────────────────────────────────────────────

  type Macro = 'carbsG' | 'proteinG' | 'fatG'
  const MACROS: { key: Macro; label: string }[] = [
    { key: 'carbsG', label: 'Carbs (g)' },
    { key: 'proteinG', label: 'Protein (g)' },
    { key: 'fatG', label: 'Fat (g)' },
  ]

  /** Whole numbers where they are large, a decimal only where one matters. */
  const plain = (n: number) =>
    n >= 10 || Number.isInteger(n) ? String(Math.round(n)) : n.toFixed(1)

  function setNutrient(line: MealLine, key: 'kcal' | Macro, raw: string) {
    let value = Number(raw.replace(',', '.'))
    if (raw.trim() === '' || !Number.isFinite(value) || value < 0) return
    const units = health.settings?.units
    if (key === 'kcal' && units) value = fromDisplay('dietary_energy', value, units)
    const nutrients: Nutrients = { ...$state.snapshot(line.item.nutrients), [key]: value }
    draft.patch(line.key, { nutrients })
  }

  // ── supplements taken with this meal ─────────────────────────────────

  /** The active supplements that say what one dose contains. */
  const supplements = $derived(
    health.medications.filter(
      (m) => m.kind === 'supplement' && m.status === 'active' && hasContents(m.contents),
    ),
  )
  const whenIso = $derived(draft.when?.toISOString() ?? null)

  function takenDose(med: Medication): Dose | undefined {
    if (!whenIso) return undefined
    // By instant, not by string: the vault writes `…:00Z` where the browser
    // wrote `…:00.000Z`.
    const at = Date.parse(whenIso)
    return health.doses.find(
      (d) =>
        d.medicationId === med.id && !d.hidden && d.status === 'taken' && Date.parse(d.at) === at,
    )
  }

  let supplementBusy = $state<string | null>(null)

  async function toggle(med: Medication) {
    if (!whenIso) return
    const dose = takenDose(med)
    supplementBusy = med.id
    try {
      if (dose) await health.deleteDose(dose)
      else await health.logDose(med.id, { at: whenIso })
    } finally {
      supplementBusy = null
    }
  }
</script>

<div class="details">
  <button
    type="button"
    class="btn btn-sm start"
    aria-expanded={shown}
    onclick={() => (shown = !shown)}
  >
    Details
    <Icon name="chevron" size={12} />
  </button>

  {#if shown}
    <label class="stack">
      <span>Name</span>
      <input
        class="field"
        value={draft.name}
        placeholder={draft.autoName}
        autocomplete="off"
        oninput={(e) => draft.setName(e.currentTarget.value)}
      />
    </label>
    <label class="stack">
      <span>Note</span>
      <textarea class="field" rows="2" bind:value={draft.note}></textarea>
    </label>

    {#if supplements.length > 0}
      <h3 class="eyebrow">Supplements taken</h3>
      <div class="chips" role="group" aria-label="Supplements taken">
        {#each supplements as med (med.id)}
          {@const dose = takenDose(med)}
          <button
            type="button"
            class="btn btn-outline btn-sm"
            aria-pressed={!!dose}
            disabled={!whenIso || supplementBusy === med.id}
            onclick={() => void toggle(med)}
          >
            {#if dose}<Icon name="check" size={13} />{/if}
            {med.name}
          </button>
        {/each}
      </div>
      <p class="quiet">Logs a dose at this meal’s time. It’s counted separately from food.</p>
    {/if}

    <ul>
      {#each draft.lines as line (line.key)}
        {@const item = line.item}
        {@const food = draft.foodOf(item)}
        <li>
          {#if food || item.foodId}
            <span class="name">{item.name}</span>
          {:else}
            <input
              class="field"
              value={item.name}
              aria-label="Name of {item.name || 'the food'}"
              autocomplete="off"
              oninput={(e) => draft.patch(line.key, { name: e.currentTarget.value })}
            />
          {/if}

          {#if food}
            <span class="quiet">
              {health.display('dietary_energy', item.nutrients.kcal)} ·
              {health.display('dietary_carbs', item.nutrients.carbsG)} carbs ·
              {health.display('dietary_protein', item.nutrients.proteinG)} protein ·
              {health.display('dietary_fat', item.nutrients.fatG)} fat
            </span>
          {:else}
            <div class="nums">
              <label class="stack">
                <span>{health.displayUnit('dietary_energy')}</span>
                <input
                  class="field"
                  inputmode="decimal"
                  value={Math.round(health.toDisplay('dietary_energy', item.nutrients.kcal))}
                  onchange={(e) => setNutrient(line, 'kcal', e.currentTarget.value)}
                />
              </label>
              {#each MACROS as macro (macro.key)}
                <label class="stack">
                  <span>{macro.label}</span>
                  <input
                    class="field"
                    inputmode="decimal"
                    value={plain(item.nutrients[macro.key])}
                    onchange={(e) => setNutrient(line, macro.key, e.currentTarget.value)}
                  />
                </label>
              {/each}
            </div>
          {/if}

          {#if item.estimated}
            <button type="button" class="btn btn-sm start" onclick={() => draft.settle(line.key)}>
              Mark as checked
            </button>
          {/if}

          <!-- A saved food carries its own label's vitamins; the core never
               matches one to the table, and a new amount rebuilds the item. -->
          {#if item.reference || (item.grams != null && !item.foodId)}
            <button
              type="button"
              class="btn btn-sm start reference"
              aria-expanded={pickerFor === line.key}
              onclick={() => (pickerFor === line.key ? closePicker() : openPicker(line))}
            >
              {item.reference
                ? `Vitamins and minerals from “${item.reference.name}” (USDA)`
                : 'Find vitamins and minerals'}
              <Icon name="chevron" size={12} />
            </button>
          {/if}
          {#if pickerFor === line.key}
            <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
            <div
              class="picker"
              data-escape
              role="group"
              aria-label="Closest food for {item.name}"
              onkeydown={(e) => {
                if (e.key !== 'Escape') return
                e.preventDefault()
                closePicker()
              }}
            >
              <label class="stack" for="{uid}-reference">
                <span>Closest food for {item.name}</span>
              </label>
              <input
                id="{uid}-reference"
                class="field"
                value={query}
                placeholder="Search foods"
                autocomplete="off"
                use:focusOnMount={!phone.on}
                oninput={(e) => change(e.currentTarget.value)}
              />
              {#if busy}
                <Loading label="Searching…" />
              {:else if results.length === 0}
                <p class="quiet">No matches. Try a plainer name.</p>
              {:else}
                <ul class="results">
                  {#each results as match (match.food.fdcId)}
                    <li>
                      <button type="button" class="match" onclick={() => pick(line, match)}>
                        <span>{match.food.name}</span>
                        <span class="quiet">
                          {health.display('dietary_energy', match.food.per100g.kcal)} / 100 g
                        </span>
                      </button>
                    </li>
                  {/each}
                </ul>
              {/if}
              <div class="end">
                {#if item.reference}
                  <button
                    type="button"
                    class="btn btn-sm btn-outline"
                    onclick={() => {
                      draft.patch(line.key, clearFoodReference($state.snapshot(item), keys()))
                      closePicker()
                    }}
                  >
                    No match
                  </button>
                {/if}
                <button type="button" class="btn btn-sm" onclick={closePicker}>Cancel</button>
              </div>
            </div>
          {/if}
        </li>
      {/each}
    </ul>
  {/if}
</div>

<style>
  .details {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    min-width: 0;
  }
  /* Its words stand on the sheet's edge, not its button's. */
  .start {
    align-self: flex-start;
    margin-left: calc(-1 * var(--sp-3));
  }
  .stack {
    display: flex;
    flex-direction: column;
    gap: var(--sp-1);
    min-width: 0;
    font-size: var(--text-sm);
    font-weight: 600;
    color: var(--fg-muted);
  }
  h3 {
    margin: 0;
  }
  .chips,
  .end {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-2);
  }
  .chips [aria-pressed='true'] {
    background: var(--bg-active);
    color: var(--fg);
  }
  .end {
    justify-content: flex-end;
  }
  ul {
    margin: 0;
    padding: 0;
    list-style: none;
  }
  li {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
  }
  .details > ul > li {
    padding: var(--sp-3) 0;
    border-top: 1px solid var(--border);
  }
  .name {
    font-weight: 500;
    color: var(--fg);
  }
  .nums {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: var(--sp-2);
  }
  .reference {
    height: auto;
    text-align: left;
    white-space: normal;
  }
  .picker {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    min-width: 0;
  }
  .results {
    max-height: 240px;
    overflow-y: auto;
  }
  .match {
    display: flex;
    justify-content: space-between;
    gap: var(--sp-3);
    width: 100%;
    padding: var(--sp-2);
    border-radius: var(--radius-sm);
    text-align: left;
    color: var(--fg);
    font-size: var(--text-sm);
  }
  .match:hover,
  .match:focus-visible {
    background: var(--bg-hover);
  }
  .quiet {
    margin: 0;
    font-size: var(--text-xs);
    color: var(--fg-subtle);
    font-variant-numeric: tabular-nums;
  }
  :global([data-phone]) .nums {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }
  :global([data-phone]) .details .btn,
  :global([data-phone]) .match {
    min-height: 44px;
  }
</style>
