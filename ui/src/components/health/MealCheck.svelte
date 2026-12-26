<script lang="ts">
  // The foods of a meal, to be put right: how much of each, what else it could
  // be where Jatayu wasn't sure, a sentence to fix the rest with, and when it
  // was. What few people change is under Details.

  import { SvelteMap } from 'svelte/reactivity'
  import { friendlyDate, formatClock } from '../../lib/format'
  import { health } from '../../lib/health/health.svelte'
  import { slotName } from '../../lib/health/health'
  import type { MealDraft, MealLine } from '../../lib/health/meal-draft.svelte'
  import { amountText, unitsFor } from '../../lib/health/meals'
  import type { MealItem, MealSlot } from '../../lib/types'
  import { focusOnMount } from '../../lib/ui/focus'
  import DateField from '../ui/DateField.svelte'
  import Icon from '../ui/Icon.svelte'
  import IconButton from '../ui/IconButton.svelte'
  import Loading from '../ui/Loading.svelte'
  import Meter from '../ui/Meter.svelte'
  import TimeField from '../ui/TimeField.svelte'
  import MealDetails from './MealDetails.svelte'
  import MealPicture from './MealPicture.svelte'

  interface Props {
    draft: MealDraft
  }

  const { draft }: Props = $props()

  const uid = $props.id()
  const SLOTS: MealSlot[] = ['breakfast', 'lunch', 'dinner', 'snack']

  const totals = $derived(draft.totals)
  const perMeal = $derived(health.settings?.nutrition.carbsPerMealG ?? null)

  // ── amounts ──────────────────────────────────────────────────────────

  /** The line whose amount is being typed, and what is in the field. */
  let editing = $state<number | null>(null)
  let typed = $state('')

  const shortAmount = (n: number) => String(Math.round(n * 100) / 100)

  function open(line: MealLine) {
    editing = line.key
    typed = shortAmount(line.item.amount)
  }

  function type(key: number, value: string) {
    typed = value
    draft.setAmount(key, Number(value.replace(',', '.')))
  }

  function unit(key: number, to: string) {
    draft.setUnit(key, to)
    const line = draft.lines.find((l) => l.key === key)
    if (line) typed = shortAmount(line.item.amount)
  }

  // ── doubts ───────────────────────────────────────────────────────────

  /** What was doubted of a line, still said after another is chosen, so that
   *  the rows below don't move under the next press. */
  const doubts = new SvelteMap<number, string>()

  function swap(line: MealLine, choice: MealItem) {
    if (line.item.doubt) doubts.set(line.key, line.item.doubt)
    draft.swap(line.key, choice)
  }

  // ── when ─────────────────────────────────────────────────────────────

  let whenOpen = $state(false)

  const whenText = $derived(
    [
      slotName(draft.slot),
      draft.when
        ? `${friendlyDate(draft.date)}, ${formatClock(draft.time)}`
        : 'Choose a day and a time',
    ].join(' · '),
  )
</script>

<!-- A press elsewhere puts the amount field away. Not its losing focus alone:
     a phone takes it away while its list of units opens. -->
<svelte:window
  onpointerdown={(e: PointerEvent) => {
    if (editing === null || !(e.target instanceof Element)) return
    if (!e.target.closest(`[data-amount="${editing}"]`)) editing = null
  }}
/>

<div class="check">
  <div class="totals" aria-label="Totals for this meal">
    <span class="big">{health.display('dietary_energy', totals.kcal)}</span>
    <span>{health.display('dietary_carbs', totals.carbsG)} carbs</span>
    <span>{health.display('dietary_protein', totals.proteinG)} protein</span>
    <span>{health.display('dietary_fat', totals.fatG)} fat</span>
  </div>
  {#if perMeal}
    <Meter
      label="Carbs against your per-meal target"
      value={totals.carbsG / perMeal}
      color="var(--app-health, var(--accent))"
      note="{health.display('dietary_carbs', totals.carbsG)} of {health.display(
        'dietary_carbs',
        perMeal,
      )}"
    />
  {/if}

  {#if draft.unseen}
    <p class="quiet">No model you chose can look at photos, so this is from your words.</p>
  {/if}

  <ul class={['lines', { waiting: draft.revising }]} inert={draft.revising}>
    {#each draft.lines as line (line.key)}
      {@const item = line.item}
      {@const doubt = item.doubt || doubts.get(line.key)}
      <li>
        <div class="line">
          <span class="name">{item.name}</span>
          <div
            class="amount"
            data-amount={line.key}
            onfocusout={(e) => {
              const to = e.relatedTarget
              if (to instanceof Node && !e.currentTarget.contains(to)) editing = null
            }}
          >
            <IconButton
              icon="minus"
              size="small"
              label="Less {item.name}"
              onclick={() => {
                editing = null
                draft.step(line.key, -1)
              }}
            />
            {#if editing === line.key}
              <input
                class="field number"
                value={typed}
                inputmode="decimal"
                aria-label="Amount of {item.name}"
                autocomplete="off"
                use:focusOnMount
                oninput={(e) => type(line.key, e.currentTarget.value)}
                onkeydown={(e) => {
                  if ((e.key !== 'Enter' && e.key !== 'Escape') || e.ctrlKey || e.metaKey) return
                  e.preventDefault()
                  editing = null
                }}
              />
              <select
                class="field unit"
                value={item.unit}
                aria-label="Unit for {item.name}"
                onchange={(e) => unit(line.key, e.currentTarget.value)}
                onkeydown={(e) => {
                  if (e.key !== 'Escape') return
                  e.preventDefault()
                  editing = null
                }}
              >
                {#each unitsFor(item, draft.foodOf(item)) as u (u)}
                  <option value={u}>{u}</option>
                {/each}
              </select>
            {:else}
              <button
                type="button"
                class="btn btn-sm said"
                aria-label="Change the amount of {item.name}, {amountText(item.amount, item.unit)}"
                onclick={() => open(line)}
              >
                {amountText(item.amount, item.unit)}
              </button>
            {/if}
            <IconButton
              icon="plus"
              size="small"
              label="More {item.name}"
              onclick={() => {
                editing = null
                draft.step(line.key, 1)
              }}
            />
          </div>
          <span class="energy">{health.display('dietary_energy', item.nutrients.kcal)}</span>
          <span class="remove">
            <IconButton
              icon="close"
              size="small"
              label="Remove {item.name}"
              onclick={() => draft.remove(line.key)}
            />
          </span>
        </div>
        {#if item.doubt || line.choices.length > 0}
          {#if doubt}
            <p class="doubt">
              <Icon name="info" size={13} />
              <span>{doubt}</span>
            </p>
          {/if}
          <div class="choices">
            {#each line.choices as choice, i (`${i}:${choice.name}`)}
              <button
                type="button"
                class="btn btn-outline btn-sm"
                onclick={() => swap(line, choice)}
              >
                {choice.name}
              </button>
            {/each}
            <button type="button" class="btn btn-sm" onclick={() => draft.settle(line.key)}>
              It’s right
            </button>
          </div>
        {/if}
      </li>
    {/each}
  </ul>

  <button type="button" class="btn btn-outline btn-sm add" onclick={() => (draft.adding = true)}>
    <Icon name="plus" size={14} /> Add a food
  </button>

  {#if draft.canEstimate}
    <div class="fix">
      <div class="fix-row">
        <input
          class="field"
          value={draft.fix}
          placeholder="Fix or add anything…"
          aria-label="Fix or add anything"
          aria-describedby="{uid}-example"
          autocomplete="off"
          readonly={draft.revising}
          oninput={(e) => (draft.fix = e.currentTarget.value)}
          onkeydown={(e) => {
            if (e.key !== 'Enter' || e.ctrlKey || e.metaKey || e.isComposing) return
            e.preventDefault()
            void draft.revise()
          }}
        />
        <IconButton
          icon="arrow-up"
          size="large"
          label="Send"
          disabled={!draft.fix.trim() || draft.revising}
          onclick={() => void draft.revise()}
        />
      </div>
      {#if draft.revising}
        <div class="going">
          <Loading label="Estimating…" />
          <button type="button" class="btn btn-sm" onclick={() => draft.cancel()}>Cancel</button>
        </div>
      {:else}
        <p class="quiet" id="{uid}-example">For example: “It was paneer, and only one slice”</p>
      {/if}
    </div>
  {/if}

  {#if draft.problem}<p class="error" role="alert">{draft.problem}</p>{/if}

  <button
    type="button"
    class="btn btn-sm start"
    aria-expanded={whenOpen}
    onclick={() => (whenOpen = !whenOpen)}
  >
    {whenText}
    <Icon name="chevron" size={12} />
  </button>
  {#if whenOpen}
    <div class="when">
      <div>
        <label class="field-label" for="{uid}-slot">Meal</label>
        <select
          id="{uid}-slot"
          class="field"
          value={draft.slot}
          onchange={(e) => draft.setWhen({ slot: e.currentTarget.value as MealSlot })}
        >
          {#each SLOTS as s (s)}<option value={s}>{slotName(s)}</option>{/each}
        </select>
      </div>
      <div>
        <label class="field-label" for="{uid}-date">Day</label>
        <DateField
          id="{uid}-date"
          label="Day"
          required
          value={draft.date}
          onchange={(date: string) => draft.setWhen({ date })}
        />
      </div>
      <div>
        <label class="field-label" for="{uid}-time">Time</label>
        <TimeField
          id="{uid}-time"
          label="Time"
          step={15}
          required
          value={draft.time}
          onchange={(time: string) => draft.setWhen({ time })}
        />
      </div>
    </div>
  {/if}

  <MealPicture {draft} offer />

  <MealDetails {draft} />

  {#if draft.by}
    <p class="quiet">Estimated by {draft.by.split('/').pop()}</p>
  {/if}
</div>

<style>
  .check {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    min-width: 0;
  }
  .totals {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: var(--sp-1) var(--sp-4);
    font-size: var(--text-sm);
    color: var(--fg-muted);
    font-variant-numeric: tabular-nums;
  }
  .big {
    font-size: var(--text-xl);
    font-weight: 600;
    color: var(--fg);
  }
  .lines {
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .lines.waiting {
    opacity: 0.6;
  }
  li {
    display: flex;
    flex-direction: column;
    gap: var(--sp-1);
    padding: var(--sp-2) 0;
  }
  li + li {
    border-top: 1px solid var(--border);
  }
  .line {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto auto auto;
    grid-template-areas: 'name amount energy remove';
    align-items: center;
    gap: var(--sp-1) var(--sp-3);
  }
  .name {
    grid-area: name;
    overflow-wrap: anywhere;
    font-weight: 500;
    color: var(--fg);
  }
  .amount {
    grid-area: amount;
    display: flex;
    align-items: center;
    gap: var(--sp-1);
  }
  .said {
    min-width: 76px;
    justify-content: center;
    font-variant-numeric: tabular-nums;
  }
  .number {
    width: 68px;
  }
  .unit {
    width: 96px;
  }
  .energy {
    grid-area: energy;
    text-align: right;
    font-size: var(--text-sm);
    color: var(--fg-muted);
    font-variant-numeric: tabular-nums;
  }
  .remove {
    grid-area: remove;
    display: flex;
    justify-content: flex-end;
  }
  .doubt {
    display: flex;
    align-items: flex-start;
    gap: var(--sp-1);
    margin: 0;
    font-size: var(--text-sm);
    line-height: var(--leading-normal);
    color: var(--fg-muted);
  }
  .doubt :global(svg) {
    flex: none;
    margin-top: 2px;
  }
  .choices,
  .going {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--sp-2);
  }
  .add {
    align-self: flex-start;
  }
  /* A plain button's words, not its unseen edge, stand on the column's. */
  .start {
    align-self: flex-start;
    margin-left: calc(-1 * var(--sp-3));
  }
  .fix {
    display: flex;
    flex-direction: column;
    gap: var(--sp-1);
  }
  .fix-row {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
  }
  .fix-row .field {
    flex: 1;
    min-width: 0;
  }
  .when {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: var(--sp-3);
  }
  .field-label {
    margin-bottom: var(--sp-1);
  }
  .quiet {
    margin: 0;
    font-size: var(--text-xs);
    color: var(--fg-subtle);
  }
  .error {
    margin: 0;
  }

  :global([data-phone]) .line {
    grid-template-columns: minmax(0, 1fr) auto;
    grid-template-areas:
      'name energy'
      'amount remove';
  }
  :global([data-phone]) .check .btn,
  :global([data-phone]) .amount .field {
    min-height: 44px;
  }
  :global([data-phone]) .amount :global(.icon-button),
  :global([data-phone]) .remove :global(.icon-button),
  :global([data-phone]) .fix-row :global(.icon-button) {
    width: 44px;
    height: 44px;
  }
  :global([data-phone]) .when {
    grid-template-columns: minmax(0, 1fr);
  }
</style>
