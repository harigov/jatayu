<script lang="ts">
  // What the day recorded, under the day's heading.
  //
  // One chip per tracker, in a row you can read without reading: colour and
  // silhouette say which tracker, and a chip that has been recorded has a
  // fuller fill and a tick. That is the whole state
  // model -- there is deliberately no third appearance for "partly done",
  // because a habit either happened or has not happened *yet*, and a day in
  // progress should not look like a day failed.
  //
  // A check is one click. Everything else opens a small panel, because a
  // dose, a severity and a quantity all need a number, and guessing one on
  // the user's behalf is how a tracker fills up with readings nobody meant.

  import { app } from '../../lib/state.svelte'
  import { dayValue, formatDay, formatValue, shownTrackers } from '../../lib/trackers/tracker'
  import { tracking } from '../../lib/trackers/tracking.svelte'
  import { purpose } from '../../lib/goals/purpose.svelte'
  import { boundsFor } from '../../lib/trackers/habits'
  import { menu } from '../../lib/ui/menu.svelte'
  import { SEP, tidyMenu, type MenuItem } from '../../lib/ui/menu'
  import type { Reading, Tracker } from '../../lib/types'
  import { focusOnMount } from '../../lib/ui/focus'
  import { closesOnBack, phone } from '../../lib/phone/phone.svelte'
  import { todayIso } from '../../lib/time'
  import { timeOfDay, toLocalTimeValue } from '../../lib/format'
  import Icon from '../ui/Icon.svelte'
  import IconButton from '../ui/IconButton.svelte'
  import TimeField from '../ui/TimeField.svelte'
  import TrackerIcon from './TrackerIcon.svelte'
  import LogReading from './LogReading.svelte'
  import Popover from '../ui/Popover.svelte'

  let { journalId, date }: { journalId: string; date: string } = $props()

  const trackers = $derived(
    shownTrackers(app.journals.find((j) => j.id === journalId) ?? null, tracking.trackers),
  )

  /** The tracker whose panel is open, and which side it opens towards. */
  let open = $state<string | null>(null)
  let flip = $state(false)
  /** The number in the panel's field, as typed. */
  let draft = $state('')
  let strip = $state<HTMLDivElement>()
  /** Whether the "record something else" popover is open. */
  let logging = $state(false)
  /** Whether the open panel sits above its chip rather than below it. */
  let up = $state(false)

  $effect(() => {
    void tracking.open(journalId, date)
  })

  // A day's amount is held against what the goals ask of it.
  $effect(() => {
    void purpose.load()
  })

  // On a phone a panel is a sheet over the screen, and back puts it away.
  closesOnBack(
    () => phone.on && (open !== null || logging),
    () => {
      open = null
      logging = false
    },
  )

  function readingsOf(tracker: Tracker): Reading[] {
    return tracking.of(tracker.id)
  }

  function shortTime(at: string | null | undefined): string {
    return at ? timeOfDay(new Date(at)) : ''
  }

  /** `HH:MM` for a time field, from an instant or from the clock. */
  function clockValue(at: string | null | undefined): string {
    return toLocalTimeValue(at ? new Date(at) : new Date())
  }

  /** An instant on *this* page's day at `HH:MM`, for the time field. */
  function instantAt(hhmm: string): string | null {
    if (!/^\d{2}:\d{2}$/.test(hhmm)) return null
    const d = new Date(`${date}T${hhmm}:00`)
    return Number.isNaN(d.getTime()) ? null : d.toISOString()
  }

  function toggle(tracker: Tracker, event: MouseEvent) {
    if (tracker.kind === 'check') {
      if (tracking.has(tracker.id)) void tracking.clear(tracker.id)
      else void tracking.log(tracker, 1)
      return
    }
    if (open === tracker.id) {
      open = null
      return
    }
    openPanel(tracker, (event.currentTarget as HTMLElement).getBoundingClientRect())
  }

  /** Open the recording panel beside a chip. */
  function openPanel(tracker: Tracker, chip: DOMRect) {
    // Open towards whichever side has room. A panel that runs off the right
    // of a narrow editor is a panel with its buttons outside the window.
    const bounds = strip?.getBoundingClientRect()
    // A scale in one line is wider than the other panels.
    const wide =
      tracker.kind === 'scale' ? Math.max(280, Math.min(tracker.scaleMax + 1, 11) * 32 + 40) : 280
    flip =
      !!bounds && chip.left - bounds.left > bounds.width - wide && chip.right - bounds.left >= wide
    draft = String(tracker.defaultValue)
    open = tracker.id
  }

  /**
   * Open upwards when the panel would run past the foot of the page and
   * there is more room above. The strip sits at the bottom of a short entry,
   * where a panel that drops down puts its field and buttons under the
   * status bar. Measured from the chip, not from where the panel landed, so
   * the answer does not depend on which way the last one opened.
   */
  function fitVertically(node: HTMLElement) {
    const anchor = (node.offsetParent ?? node.parentElement)?.getBoundingClientRect()
    if (!anchor) return
    const view = node.closest('.scroll')?.getBoundingClientRect() ?? {
      top: 0,
      bottom: window.innerHeight,
    }
    const below = view.bottom - anchor.bottom
    up = below < node.offsetHeight + 6 && anchor.top - view.top > below
  }

  /**
   * What a right-click on a chip offers.
   *
   * The chip itself is one gesture and can only mean one thing -- record, or
   * open the panel that records -- so this is where the other two live: undo
   * the day, and the switch that decides whether these readings are drawn on
   * the calendar as well as counted here.
   *
   * The chip's rectangle is taken now rather than when an item is chosen,
   * because by then the menu has closed and there is no event to read it
   * from.
   */
  function chipMenu(tracker: Tracker, chip: DOMRect): MenuItem[] {
    const readings = readingsOf(tracker)
    const on = readings.length > 0
    return tidyMenu([
      tracker.kind === 'check'
        ? {
            label: on ? 'Clear it' : 'Mark done',
            icon: on ? 'close' : 'tick',
            run: () => (on ? tracking.clear(tracker.id) : tracking.log(tracker, 1)),
          }
        : { label: 'Log…', icon: 'plus', run: () => openPanel(tracker, chip) },
      on &&
        tracker.kind !== 'check' && {
          label: readings.length === 1 ? 'Clear it' : `Clear all ${readings.length}`,
          icon: 'close',
          hint: formatDay(tracker, readings),
          run: () => tracking.clear(tracker.id),
        },
      SEP,
      {
        label: 'Show on the calendar',
        checked: tracker.onCalendar,
        run: () => tracking.setOnCalendar(tracker.id, !tracker.onCalendar),
      },
    ])
  }

  function commit(tracker: Tracker, hhmm: string | null) {
    const value = Number(draft)
    if (!Number.isFinite(value)) return
    // Zero is a real answer on a severity scale -- "no headache today" is
    // worth recording, and is what makes a run of good days visible rather
    // than indistinguishable from a run of days you forgot to answer. It is
    // not a real answer anywhere else: nought minutes is not an amount.
    if (tracker.kind === 'scale' ? value < 0 : value <= 0) return
    void tracking.log(tracker, value, hhmm ? instantAt(hhmm) : null)
    open = null
  }

  /**
   * Fraction of the day's amount reached, or null when nothing is asked of
   * a day. Read from the first daily target, on any goal, that adds values
   * up -- "30 minutes a day", or "at most 60" filling towards its limit --
   * since that is the only kind a single day's readings can be measured
   * against.
   */
  function progress(tracker: Tracker): number | null {
    if (tracker.kind === 'scale' || tracker.kind === 'check') return null
    const daily = boundsFor(
      purpose.goals.flatMap((g) => g.targets ?? []),
      tracker.id,
    ).find((t) => t.per === 'day' && t.tally === 'value')
    const bound = daily?.min ?? daily?.max
    if (!bound) return null
    const done = dayValue(tracker, readingsOf(tracker))
    return Math.max(0, Math.min(1, done / bound))
  }

  function step(tracker: Tracker, by: number) {
    const next = Number(draft) + by * (tracker.defaultValue || 1)
    draft = String(Math.max(0, Math.round(next * 100) / 100))
  }
</script>

<!-- The strip appears whenever this vault can hold readings, not only when
     this journal already draws a chip. The plus is exactly what somebody
     with no trackers yet needs, and hiding the whole row until one exists is
     how a feature stays undiscovered. -->
{#if tracking.enabled}
  <div class="strip" bind:this={strip}>
    {#each trackers as tracker (tracker.id)}
      {@const readings = readingsOf(tracker)}
      {@const on = readings.length > 0}
      {@const fill = progress(tracker)}
      <div class="slot">
        <button
          class="chip"
          class:on
          class:busy={tracking.busy === tracker.id}
          style="--c: {tracker.color}; --fill: {fill === null ? 0 : fill * 100}%"
          aria-pressed={on}
          aria-haspopup={tracker.kind === 'check' ? undefined : 'dialog'}
          aria-expanded={tracker.kind === 'check' ? undefined : open === tracker.id}
          title={on ? formatDay(tracker, readings) : `Log ${tracker.name}`}
          onclick={(e) => toggle(tracker, e)}
          oncontextmenu={(e) =>
            menu.show(e, chipMenu(tracker, e.currentTarget.getBoundingClientRect()))}
        >
          {#if fill !== null && on}<span class="meter" aria-hidden="true"></span>{/if}
          <TrackerIcon name={tracker.icon} color={tracker.color} size={22} />
          <span class="name">{tracker.name}</span>
          {#if on}
            <Icon name="tick" size={13} />
            <span class="value">{formatDay(tracker, readings)}</span>
            {#if readings.length === 1 && readings[0]!.at}
              <span class="at">{shortTime(readings[0]!.at)}</span>
            {/if}
          {/if}
        </button>

        <!-- Dismissed by a listener rather than by a sheet of glass over
             the window: the glass caught the click that dismissed it, so
             with a chip open the next press on anything -- the app bar
             most of all -- did nothing. See `lib/ui/dismiss.ts`. -->
        <Popover
          open={open === tracker.id}
          onclose={() => (open = null)}
          within=".chip"
          scrim="quiet"
          back={false}
          role="dialog"
          class={['panel', flip && 'flip', up && 'up', tracker.kind === 'scale' && 'rating']}
          aria-label={tracker.name}
          style="--c: {tracker.color}; {tracker.kind === 'scale'
            ? `--notches: ${Math.min(tracker.scaleMax + 1, 11)}; --fives: ${Math.min(
                tracker.scaleMax,
                5,
              )}`
            : ''}"
          onmount={fitVertically}
        >
          <!-- Today in the *local* calendar, not in UTC. `toISOString()`
               here would put someone at UTC+5:30 on tomorrow's date from
               18:30, so a reading made on yesterday's page would be stamped
               with the current clock -- the pin at an hour nothing happened
               that this whole design exists to avoid. -->
          {@const timed = date === todayIso()}
          {#if tracker.kind === 'scale'}
            <p class="lead">Rate it from 0 to {tracker.scaleMax}</p>
            <div class="scale">
              {#each Array.from({ length: tracker.scaleMax + 1 }, (_, i) => i) as n (n)}
                <button
                  class="notch"
                  style="--w: {n / tracker.scaleMax}"
                  onclick={() => {
                    draft = String(n)
                    commit(tracker, timed ? clockValue(null) : null)
                  }}>{n}</button
                >
              {/each}
            </div>
          {:else}
            <p class="lead">
              {tracker.kind === 'dose' ? 'How much did you take?' : 'How much?'}
            </p>
            <div class="amount">
              <button class="step" aria-label="Less" onclick={() => step(tracker, -1)}>
                <Icon name="minus" size={15} />
              </button>
              <label class="field">
                <input
                  type="number"
                  inputmode="decimal"
                  min="0"
                  step="any"
                  bind:value={draft}
                  use:focusOnMount
                  onkeydown={(e) => {
                    if (e.key === 'Enter') commit(tracker, timed ? clockValue(null) : null)
                    if (e.key === 'Escape') open = null
                  }}
                />
                {#if tracker.unit}<span class="unit">{tracker.unit}</span>{/if}
              </label>
              <button class="step" aria-label="More" onclick={() => step(tracker, 1)}>
                <Icon name="plus" size={15} />
              </button>
              <button class="add" onclick={() => commit(tracker, timed ? clockValue(null) : null)}
                >Add</button
              >
            </div>
          {/if}

          {#if !timed}
            <p class="hint">
              Saved to {date} without a time, since that isn’t today.
            </p>
          {/if}

          {#if readings.length}
            <ul class="log">
              {#each readings as r (r.id)}
                <li>
                  {#if r.at}
                    <span class="time">
                      <TimeField
                        class="field-quiet"
                        label="Time logged"
                        step={15}
                        required
                        value={clockValue(r.at)}
                        onchange={(hhmm: string) => {
                          const at = instantAt(hhmm)
                          if (at) void tracking.save({ ...r, at })
                        }}
                      />
                    </span>
                  {:else}
                    <button
                      class="time untimed"
                      title="Give this a time"
                      onclick={() => void tracking.save({ ...r, at: instantAt(clockValue(null)) })}
                      >no time</button
                    >
                  {/if}
                  <span class="amt">{formatValue(tracker, r.value)}</span>
                  <IconButton
                    size="small"
                    icon="close"
                    label="Delete this log"
                    danger
                    onclick={() => void tracking.remove(r)}
                  />
                </li>
              {/each}
            </ul>
          {/if}
        </Popover>
      </div>
    {/each}

    <!-- The way to record something there is no chip for yet.
         A plus at the end of the strip rather than a trip to the journal's
         settings: a tracker somebody has to define before they can note an
         hour in the pool is a tracker that never gets defined, and the note
         never gets made. -->
    <div class="slot">
      <button
        class="add"
        class:alone={trackers.length === 0}
        aria-haspopup="dialog"
        aria-expanded={logging}
        aria-label={trackers.length === 0 ? undefined : 'Log something else'}
        onclick={() => (logging = !logging)}
      >
        <Icon name="plus" size={15} />{#if trackers.length === 0}Log{/if}
      </button>

      <Popover
        open={logging}
        onclose={() => (logging = false)}
        within=".add"
        scrim="quiet"
        back={false}
        role="dialog"
        aria-label="Log a habit"
        class={['panel wide', up && 'up']}
        onmount={fitVertically}
      >
        <LogReading
          {journalId}
          {date}
          entryId={app.storedEntryId}
          onclose={() => (logging = false)}
        />
      </Popover>
    </div>
  </div>
{/if}

<style>
  .add {
    display: grid;
    place-items: center;
    width: var(--ctl);
    height: var(--ctl);
    border-radius: var(--radius-pill);
    background: var(--bg-hover);
    color: var(--fg-muted);
  }

  /* With no chips beside it a bare plus says nothing about what it adds. */
  .add.alone {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    width: auto;
    padding: 0 var(--sp-3) 0 10px;
    font-size: var(--text-sm);
    font-weight: 500;
  }

  .add:hover {
    background: var(--bg-active);
    color: var(--fg);
  }

  .slot :global(.panel.wide) {
    padding: 0;
  }

  .strip {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--sp-2);
    margin-top: var(--sp-4);
  }

  .slot {
    position: relative;
  }

  /* ── The chip ──────────────────────────────────────────────────────── */

  .chip {
    position: relative;
    display: inline-flex;
    align-items: center;
    gap: var(--sp-2);
    height: var(--ctl);
    padding: 0 var(--sp-3) 0 5px;
    border-radius: var(--radius-pill);
    background: var(--bg-hover);
    color: var(--fg-muted);
    font-size: var(--text-base);
    font-weight: 500;
    overflow: hidden;
    transition:
      background var(--fast) var(--ease),
      color var(--fast) var(--ease);
  }

  .chip:hover {
    background: var(--bg-active);
    color: var(--fg);
  }

  .chip.on {
    background: var(--bg-active);
    color: var(--fg);
  }

  .chip.busy {
    opacity: 0.6;
  }

  /* Progress towards a daily goal, as a bar along the chip's foot: the same
     thing, further along, rather than a second thing to look at. */
  .meter {
    position: absolute;
    bottom: 0;
    left: 0;
    width: var(--fill);
    height: 3px;
    background: var(--c);
    transition: width var(--med) var(--ease);
  }

  .name,
  .value,
  .at {
    position: relative;
  }

  .value {
    font-variant-numeric: tabular-nums;
    color: var(--fg-muted);
  }

  .at {
    font-size: var(--text-xs);
    font-variant-numeric: tabular-nums;
    color: var(--fg-subtle);
  }

  /* ── The panel ─────────────────────────────────────────────────────── */

  .slot :global(.panel) {
    position: absolute;
    z-index: 21;
    top: calc(100% + 6px);
    left: 0;
    width: 264px;
    padding: var(--sp-3);
    border-radius: var(--radius-lg);
    border: 1px solid var(--border);
    background: var(--float);
    box-shadow: var(--shadow-lg);
  }

  .slot :global(.panel.flip) {
    left: auto;
    right: 0;
  }

  .slot :global(.panel.up) {
    top: auto;
    bottom: calc(100% + 6px);
  }

  .lead {
    font-size: var(--text-sm);
    color: var(--fg-muted);
    margin-bottom: var(--sp-2);
  }

  .hint {
    margin-top: var(--sp-2);
    font-size: var(--text-xs);
    color: var(--fg-subtle);
  }

  /* A severity picker, weighted: the notches darken as they climb, so "how
     bad" is answered by aiming at a shade rather than by reading a number. */
  .scale {
    display: grid;
    grid-template-columns: repeat(var(--notches), minmax(0, 1fr));
    gap: 4px;
  }
  /* Wide enough that the whole scale reads along one line. */
  .slot :global(.panel.rating) {
    width: max(264px, calc(var(--notches) * 32px + 2 * var(--sp-3)));
  }

  .notch {
    height: 30px;
    border-radius: var(--radius-sm);
    font-size: var(--text-sm);
    font-variant-numeric: tabular-nums;
    color: var(--fg-muted);
    background: color-mix(in oklab, var(--c) calc(var(--w) * 26%), var(--bg-hover));
  }

  .notch:hover {
    outline: 2px solid var(--c);
    outline-offset: -2px;
    color: var(--fg);
  }

  .amount {
    display: flex;
    align-items: center;
    gap: var(--sp-1);
  }

  .step {
    display: grid;
    place-items: center;
    width: 28px;
    height: 32px;
    flex: none;
    border-radius: var(--radius-sm);
    color: var(--fg-muted);
    background: var(--bg-hover);
  }
  .step:hover {
    color: var(--fg);
    background: var(--bg-active);
  }

  .field {
    display: flex;
    align-items: baseline;
    gap: 3px;
    flex: 1;
    min-width: 0;
    height: 32px;
    padding: 0 var(--sp-2);
    border-radius: var(--radius-sm);
    border: 1px solid var(--border-strong);
    background: var(--bg);
  }
  .field:focus-within {
    border-color: var(--c);
  }

  .field input {
    width: 100%;
    min-width: 0;
    border: none;
    background: none;
    font: inherit;
    font-variant-numeric: tabular-nums;
    font-weight: 500;
    color: var(--fg);
    user-select: text;
  }
  .field input:focus {
    outline: none;
  }

  .unit {
    font-size: var(--text-sm);
    color: var(--fg-subtle);
  }

  .amount .add {
    width: auto;
    height: var(--ctl);
    padding: 0 var(--sp-3);
    background: var(--accent);
    color: var(--fg-on-accent);
    font-size: var(--text-sm);
    font-weight: 500;
  }
  .amount .add:hover {
    background: var(--accent-hover);
  }

  /* ── What has already been recorded ────────────────────────────────── */

  .log {
    list-style: none;
    margin-top: var(--sp-3);
    border-top: 1px solid var(--border);
    /* All four sides: a `<ul>` otherwise keeps the browser's 40px indent. */
    padding: var(--sp-2) 0 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .log li {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    font-size: var(--text-sm);
  }

  .time {
    width: 7em;
    text-align: left;
  }
  .time.untimed {
    padding: 2px var(--sp-2);
    border-radius: var(--radius-sm);
    color: var(--fg-subtle);
    font-style: italic;
  }
  .time.untimed:hover {
    background: var(--bg-hover);
  }

  .amt {
    flex: 1;
    font-variant-numeric: tabular-nums;
    color: var(--fg);
  }

  /* ── A phone ────────────────────────────────────────────────────────
     The chips and the plus are a finger tall. A panel is a sheet over the
     screen, over a scrim, along the foot of it above the bar of apps (and
     above the keyboard when that is up) rather than a popover hung from a
     chip that may be anywhere in the row; what is in it -- the scale's
     notches, the amount's buttons and field, the log's times and buttons --
     is a finger's size. */
  :global([data-phone]) .chip {
    height: 40px;
  }
  :global([data-phone]) .strip > .slot > .add {
    height: 40px;
  }
  /* The one with a word on it keeps the word's width. */
  :global([data-phone]) .strip > .slot > .add:not(.alone) {
    width: 40px;
  }
  :global([data-phone]) .slot :global(.panel),
  :global([data-phone]) .slot :global(.panel.flip),
  :global([data-phone]) .slot :global(.panel.up) {
    position: fixed;
    z-index: 68;
    top: auto;
    right: calc(var(--sp-3) + var(--safe-right));
    bottom: calc(var(--bottombar-h) + var(--safe-bottom) + var(--sp-3));
    left: calc(var(--sp-3) + var(--safe-left));
    width: auto;
    max-height: calc(
      100dvh - var(--safe-top) - var(--bottombar-h) - var(--safe-bottom) - var(--sp-8)
    );
    overflow-y: auto;
  }
  :global(:root[data-phone][data-keyboard]) .slot :global(.panel) {
    bottom: var(--sp-3);
    max-height: calc(100dvh - var(--safe-top) - var(--sp-8));
  }
  :global([data-phone]) .slot :global(.panel.wide .log) {
    min-width: 0;
    max-width: none;
  }
  /* Nought on a line of its own, then fives. */
  :global([data-phone]) .scale {
    grid-template-columns: repeat(var(--fives), minmax(0, 1fr));
  }
  :global([data-phone]) .notch:first-child {
    grid-column: 1 / -1;
  }
  :global([data-phone]) .notch {
    height: 44px;
  }
  :global([data-phone]) .step {
    width: 44px;
    height: 44px;
  }
  :global([data-phone]) .field {
    height: 44px;
    align-items: center;
  }
  :global([data-phone]) .amount .add {
    width: auto;
    min-width: 64px;
    height: 44px;
  }
  :global([data-phone]) .hint,
  :global([data-phone]) .at {
    font-size: var(--text-sm);
  }
  :global([data-phone]) .time {
    min-width: 9em;
  }
  :global([data-phone]) .time.untimed {
    min-height: 44px;
  }
  :global([data-phone]) .log li {
    min-height: 44px;
  }
</style>
