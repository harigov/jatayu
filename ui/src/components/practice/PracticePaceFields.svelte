<script lang="ts">
  // How much of a topic there is in a day: Jatayu's five a session, or a pace
  // of so many new cards and so many at most. The numbers are kept within what
  // the core takes, and under them is how long the cards would take.

  import { paceLine } from '../../lib/practice/practice'
  import type { PracticePace } from '../../lib/types'
  import Segmented from '../ui/Segmented.svelte'

  let {
    pace = $bindable(),
    cards,
    suggested,
  }: {
    pace: PracticePace | null
    /** How many are still to be begun. */
    cards: number
    /** What a daily pace starts at. */
    suggested: PracticePace
  } = $props()

  /** The numbers last shown, so that looking at the other choice loses none. */
  let last = pace

  function choose(daily: boolean) {
    if (daily) pace = pace ?? last ?? { ...suggested }
    else {
      last = pace
      pace = null
    }
  }

  /** Taken as it is typed, once it is a number that can be. */
  function typed(key: keyof PracticePace, input: HTMLInputElement, least: number, most: number) {
    const n = Math.round(input.valueAsNumber)
    if (pace && n >= least) pace = { ...pace, [key]: Math.min(most, n) }
  }

  const FIELDS = [
    { key: 'newADay', label: 'New cards a day', least: 0, most: 200 },
    { key: 'mostADay', label: 'At most in a day', least: 1, most: 2000 },
  ] as const
</script>

<div class="pace">
  <Segmented
    label="How much in a day"
    type="button"
    value={pace !== null}
    options={[
      { value: false, label: 'Five a session' },
      { value: true, label: 'A daily pace' },
    ]}
    onchange={choose}
  />
  {#if pace}
    <div class="numbers">
      {#each FIELDS as f (f.key)}
        <label>
          <span class="field-label">{f.label}</span>
          <input
            class="field"
            type="number"
            inputmode="numeric"
            min={f.least}
            max={f.most}
            value={pace[f.key]}
            oninput={(e) => typed(f.key, e.currentTarget, f.least, f.most)}
            onchange={(e) => (e.currentTarget.value = String(pace![f.key]))}
          />
        </label>
      {/each}
    </div>
    <p class="hint" aria-live="polite">{paceLine(cards, pace.newADay)}</p>
    <p class="hint">What is due comes first, and new cards wait while a day is full.</p>
  {:else}
    <p class="hint">Five cards a session, two of them new.</p>
  {/if}
</div>

<style>
  .pace {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: var(--sp-3);
  }
  /* Its choices are as wide as each other, which breaks the longer one. */
  .pace > :global(.seg-group) {
    white-space: nowrap;
  }
  :global([data-phone]) .pace > :global(.seg-group) {
    width: 100%;
  }
  .numbers {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: var(--sp-3);
    width: 100%;
  }
  label {
    display: flex;
    flex-direction: column;
    gap: var(--sp-1);
    min-width: 0;
  }
  .field {
    width: 100%;
  }
  .hint {
    margin: 0;
  }
  .hint:empty {
    display: none;
  }
</style>
