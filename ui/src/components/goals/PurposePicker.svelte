<script lang="ts">
  // Choose what something is for: a goal, or an area directly.
  //
  // One control, used from a task's detail panel, a project's settings, a
  // block, an entry, a shelf item and the calendar's subscription sheet. The
  // list is short — a handful of areas with a few goals under each — so it
  // is drawn whole rather than searched, and the typed line is there to
  // *create* rather than to filter: the commonest reason to open this and
  // not find what you want is that the goal does not exist yet, and making
  // somebody leave for the Overview to add it is how a field stops being
  // used.
  //
  // Clearing is a first-class row and not a hidden gesture. Purpose is
  // optional everywhere, so "actually, nothing" has to be as easy to say as
  // anything else.

  import Icon from '../ui/Icon.svelte'
  import IconButton from '../ui/IconButton.svelte'
  import { phone } from '../../lib/phone/phone.svelte'
  import { purpose as store, samePurpose } from '../../lib/goals/purpose.svelte'
  import type { Purpose, AreaId } from '../../lib/types'

  interface Props {
    value: Purpose | null | undefined
    onchange: (next: Purpose | null) => void
    /** Close the popover. The host owns whether it is open. */
    onclose?: () => void
    /**
     * Offer areas only, no goals. What a subscribed calendar takes: a feed
     * serves an area, and its forty meetings are not each yours to file.
     */
    areasOnly?: boolean
  }

  const { value, onchange, onclose, areasOnly = false }: Props = $props()

  let draft = $state('')
  /** Which area a newly typed goal would go under. */
  let under = $state<AreaId | null>(null)
  let busy = $state(false)

  // Loaded on open rather than at startup: a vault whose owner never files
  // anything under a goal never pays for the two queries.
  $effect(() => {
    void store.load()
  })

  const areas = $derived(store.activeAreas)
  const typed = $derived(draft.trim())

  // The area a new goal lands under: the one explicitly chosen, else the one
  // the current value already belongs to, else the first. Never nothing —
  // a goal must have an area, and a picker that could not say which would
  // have to refuse the Enter key.
  const target = $derived(under ?? store.areaOf(value) ?? areas[0]?.id ?? null)

  function choose(next: Purpose | null) {
    onchange(next)
    onclose?.()
  }

  async function createGoal() {
    if (!typed || !target || busy) return
    busy = true
    const goal = await store.addGoal(target, typed)
    busy = false
    if (!goal) return
    draft = ''
    choose({ type: 'goal', id: goal.id })
  }

  async function createArea() {
    if (!typed || busy) return
    busy = true
    const area = await store.addArea(typed)
    busy = false
    if (!area) return
    draft = ''
    choose({ type: 'area', id: area.id })
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.key === 'Enter') {
      e.preventDefault()
      void (areasOnly ? createArea() : createGoal())
    } else if (e.key === 'Escape') {
      e.preventDefault()
      onclose?.()
    }
  }
</script>

<div class="picker">
  <div class="rows" role="listbox" aria-label="Goal or area">
    <!-- Always first, always available. Purpose is optional everywhere. -->
    <button
      class="row none"
      class:on={!value}
      role="option"
      aria-selected={!value}
      onclick={() => choose(null)}
    >
      <span class="mark"></span>
      <span class="name">No goal or area</span>
      {#if !value}<Icon name="check" size={13} />{/if}
    </button>

    {#each areas as area (area.id)}
      {@const chosen = samePurpose(value, { type: 'area', id: area.id })}
      <div class="group">
        <button
          class="row area"
          class:on={chosen}
          role="option"
          aria-selected={chosen}
          onclick={() => choose({ type: 'area', id: area.id })}
        >
          <!-- One mark an area: its symbol, or its colour where it has none. -->
          <span class="mark">
            {#if area.icon}{area.icon}{:else}<span class="swatch" style="background: {area.color}"
              ></span>{/if}
          </span>
          <span class="name">{area.name}</span>
          {#if chosen}<Icon name="check" size={13} />{/if}
        </button>

        {#if !areasOnly}
          {#each store
            .goalsOf(area.id)
            .filter((g) => g.status === 'active' || g.status === 'paused') as goal (goal.id)}
            {@const picked = samePurpose(value, { type: 'goal', id: goal.id })}
            <button
              class="row goal"
              class:on={picked}
              role="option"
              aria-selected={picked}
              onclick={() => choose({ type: 'goal', id: goal.id })}
            >
              <span class="mark"><Icon name="target" size={13} /></span>
              <span class="name" class:paused={goal.status === 'paused'}>{goal.title}</span>
              {#if picked}<Icon name="check" size={13} />{/if}
            </button>
          {/each}
        {/if}
      </div>
    {/each}

    {#if areas.length === 0 && !store.loading}
      <p class="blank-note">
        No areas yet. Type one below. An area is a part of your life, like
        <em>Family</em> or <em>Work</em>.
      </p>
    {/if}
  </div>

  <div class="new">
    <!-- Focused on open: this popover exists to be typed into, and the rows
         above it are reachable with Tab and the arrow keys. -->
    <!-- Not on a phone, where focus is the keyboard coming up over the rows
         the sheet is for. -->
    <!-- svelte-ignore a11y_autofocus -->
    <input
      class="field"
      autofocus={!phone.on}
      bind:value={draft}
      {onkeydown}
      placeholder={areasOnly || areas.length === 0 ? 'New area…' : 'New goal…'}
      aria-label={areasOnly || areas.length === 0 ? 'New area' : 'New goal'}
    />
    {#if !areasOnly && areas.length > 0}
      <!-- Which area the typed goal lands under. Shown only when there is a
           choice to make: with one area the answer is not interesting. -->
      {#if areas.length > 1}
        <span class="under">
          <span
            class="swatch"
            style="background: {areas.find((a) => a.id === target)?.color}"
            aria-hidden="true"
          ></span>
          <select
            class="field"
            value={target}
            onchange={(e) => (under = e.currentTarget.value)}
            aria-label="Under which area"
          >
            {#each areas as area (area.id)}
              <option value={area.id}>{area.name}</option>
            {/each}
          </select>
        </span>
      {/if}
      <IconButton
        icon="plus"
        label="Add this goal"
        disabled={!typed || busy || !target}
        onclick={() => void createGoal()}
      />
    {:else}
      <IconButton
        icon="plus"
        label="Add this area"
        disabled={!typed || busy}
        onclick={() => void createArea()}
      />
    {/if}
  </div>
</div>

<style>
  .picker {
    display: flex;
    flex-direction: column;
    min-width: 300px;
    max-width: 340px;
  }

  .rows {
    max-height: 320px;
    overflow-y: auto;
    padding: var(--sp-1);
  }

  .group + .group {
    margin-top: 2px;
  }

  .row {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    width: 100%;
    min-height: var(--row-h);
    padding: 0 var(--sp-2);
    border: 0;
    border-radius: var(--radius-sm);
    background: none;
    color: var(--fg);
    font: inherit;
    font-size: var(--text-sm);
    text-align: left;
    cursor: pointer;
  }

  .row:hover,
  .row:focus-visible {
    background: var(--bg-hover);
  }

  .row.on {
    font-weight: 500;
  }

  .row.goal {
    padding-left: var(--sp-5);
    color: var(--fg-muted);
  }

  .row.goal.on {
    color: var(--fg);
  }

  .name {
    flex: 1 1 auto;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  /* A paused goal is still offered — it is on the books — but it should not
     read as the same thing as one you are working on this month. */
  .name.paused {
    color: var(--fg-subtle);
  }

  /* The column of marks, so that every name starts on one line. */
  .mark {
    display: grid;
    flex: none;
    place-items: center;
    width: 16px;
    font-size: var(--text-sm);
    line-height: 1;
  }

  .swatch {
    flex: none;
    width: 8px;
    height: 8px;
    border-radius: 50%;
  }

  .new {
    display: flex;
    align-items: center;
    gap: var(--sp-1);
    padding: var(--sp-2);
    border-top: 1px solid var(--border);
  }

  .new input {
    flex: 1 1 auto;
    min-width: 0;
  }

  /* The area a typed goal goes under, its colour beside its name. */
  .under {
    display: flex;
    flex: none;
    align-items: center;
    gap: var(--sp-1);
  }
  .under select {
    width: 112px;
  }

  .blank-note {
    margin: 0;
    padding: var(--sp-3) var(--sp-2);
  }

  /* ── On a phone ──────────────────────────────────────────────────────── */

  /* The sheet's own width and height, rows and fields for a finger. */
  :global([data-phone]) .picker {
    min-width: 0;
    max-width: none;
    min-height: 0;
  }
  :global([data-phone]) .rows {
    flex: 1 1 auto;
    min-height: 0;
    max-height: none;
  }
  :global([data-phone]) .row {
    min-height: 44px;
    font-size: var(--text-base);
  }
  :global([data-phone]) .new .field {
    height: 40px;
  }
</style>
