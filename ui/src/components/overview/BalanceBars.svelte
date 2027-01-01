<script lang="ts">
  // Where the week went, one row per area.
  //
  // Rows rather than a stacked column per day, and the reason is not taste.
  // The question is "how much of my week went to each of these", which is a
  // magnitude comparison across categories — bars from a common baseline are
  // the form that answers it, and a stack answers "what is this day made of"
  // instead, which is a different and lesser question.
  //
  // It also settles an accessibility problem the app's palette has. Area
  // colours come from the journal palette, which somebody can also change
  // per area: two of its eight hues (the indigo and the magenta) separate
  // well for normal vision and badly for protanopia. In a stack, colour is
  // the *only* identity channel and that would matter. Here every row is
  // directly labelled with its own name and icon, so the colour is a
  // reinforcement rather than the message.
  //
  // Three things are drawn per row and only one of them is the bar:
  //
  //   actual      solid fill in a track of one length for every row
  //   planned     a small upright mark on the track -- the comparison the
  //               whole planned/actual split exists to make
  //   meetings    a paler step of the same colour after a 2px gap, never
  //               summed into the actual: an event is somebody's claim on an
  //               hour and a block is your record of one

  import { formatMinutes } from '../../lib/format'
  import { phone } from '../../lib/phone/phone.svelte'
  import type { AreaTotals } from '../../lib/overview/balance'
  import { shownColor } from '../../lib/ui/shown-color'

  interface Props {
    rows: AreaTotals[]
  }

  const { rows }: Props = $props()

  // One scale for every row, including the planned mark and the meetings, or
  // the bars would not be comparable with each other — which is the only
  // thing they are for.
  const ceiling = $derived(
    Math.max(60, ...rows.map((r) => Math.max(r.actualMinutes + r.eventMinutes, r.plannedMinutes))),
  )

  /** The row a finger tapped, which says underneath what its title does. */
  let tapped = $state<string | null>(null)

  function said(row: AreaTotals): string {
    return [
      row.name,
      `${formatMinutes(row.actualMinutes)} logged`,
      row.plannedMinutes > 0 ? `${formatMinutes(row.plannedMinutes)} planned` : null,
      row.eventMinutes > 0 ? `${formatMinutes(row.eventMinutes)} in meetings` : null,
    ]
      .filter(Boolean)
      .join(' · ')
  }

  function tap(key: string) {
    if (phone.on) tapped = tapped === key ? null : key
  }

  const pct = (minutes: number) => `${Math.min(100, (minutes / ceiling) * 100)}%`
</script>

<div class="bars">
  {#each rows as row (row.areaId ?? 'none')}
    {@const total = row.actualMinutes + row.eventMinutes}
    {@const quiet = total === 0 && row.plannedMinutes === 0}
    <!-- A row rather than a button. It used to be one, with a `picked` prop
         behind it that opened a per-goal breakdown underneath -- and the
         breakdown now lives in the todo app, beside the goals themselves. It
         also carried a bug worth recording: the selected row was decided by
         `picked === row.areaId`, and the unattributed row's id *is* `null`,
         which is also what "nothing is picked" was spelt as. So the one row
         nobody had chosen was always drawn as chosen. Two meanings, one
         value; the fix was to stop having the state at all. -->
    {@const key = row.areaId ?? 'none'}
    <!-- The tap only shows what the title says. -->
    <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
    <div
      class="row"
      class:quiet
      style="--c: {shownColor(row.color)}"
      title={said(row)}
      onclick={() => tap(key)}
    >
      <span class="label">
        <!-- The emoji where there is one; the dot stands in where there is not. -->
        {#if row.icon}
          <span class="glyph">{row.icon}</span>
        {:else}
          <span class="swatch"></span>
        {/if}
        <span class="name">{row.name}</span>
      </span>

      <span class="track viz-track">
        <span class="fills">
          {#if row.actualMinutes > 0}
            <span class="actual viz-bar" style="width: {pct(row.actualMinutes)}"></span>
          {/if}
          {#if row.eventMinutes > 0}
            <span class="events" style="width: {pct(row.eventMinutes)}"></span>
          {/if}
        </span>
        <!-- A mark rather than a second bar, because the plan is the reference
             and not a rival series. -->
        {#if row.plannedMinutes > 0}
          <span class="planned" style="left: min(calc(100% - 2px), {pct(row.plannedMinutes)})"
          ></span>
        {/if}
      </span>

      <!-- The value on every row: there are six of them, not sixty, and the
           axis this chart does not have would otherwise be the only place to
           read a number. -->
      <span class="value">{formatMinutes(total)}</span>
    </div>
    {#if phone.on && tapped === key}<p class="said">{said(row)}</p>{/if}
  {/each}
</div>

<style>
  .bars {
    display: flex;
    flex-direction: column;
    gap: var(--sp-1);
    container-type: inline-size;
  }

  /* Fixed columns at both ends: each row is a grid of its own, and tracks
     that started or ended in different places could not be compared. */
  .row {
    display: grid;
    grid-template-columns: 9rem minmax(0, 1fr) 4.5rem;
    align-items: center;
    gap: var(--sp-3);
    min-height: var(--ctl);
  }

  /* An area with nothing recorded is still drawn -- its absence is the
     finding -- but it should not compete with the rows that have something
     to say. */
  .row.quiet .label,
  .row.quiet .value {
    color: var(--fg-subtle);
    font-weight: 400;
  }

  .label {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    min-width: 0;
    /* Text tokens, never the series colour: a light hue is illegible as
       text, and the bar beside it carries the identity. */
    color: var(--fg);
    font-size: var(--text-base);
  }

  .swatch,
  .glyph {
    display: flex;
    flex: none;
    justify-content: center;
    width: 1.25em;
  }

  .swatch::before {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--c);
    content: '';
  }

  .glyph {
    line-height: 1;
  }

  .name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .track {
    position: relative;
    display: block;
    min-width: 0;
    height: 14px;
    border-radius: var(--radius-pill);
  }

  /* Stretched to the track, so the fills' percentages have a width to be a
     percentage of. Shrink-to-fit, they would all come to nothing. */
  .fills {
    position: absolute;
    inset: 0;
    display: flex;
    gap: 2px;
    overflow: hidden;
    border-radius: var(--radius-pill);
  }

  .actual,
  .events {
    display: block;
    min-width: 6px;
    height: 100%;
    border-radius: var(--radius-pill);
  }

  /* Somebody else's meetings, in a paler step of the same hue: the same part
     of a life, not the same kind of record. */
  .events {
    background: color-mix(in oklab, var(--c) 40%, var(--card));
  }

  .planned {
    position: absolute;
    top: -3px;
    bottom: -3px;
    width: 2px;
    border-radius: 1px;
    background: var(--fg-muted);
  }

  .value {
    color: var(--fg);
    font-size: var(--text-sm);
    font-weight: 500;
    font-variant-numeric: tabular-nums;
    text-align: right;
    white-space: nowrap;
  }

  .said {
    margin: 0;
    color: var(--fg);
    font-size: var(--text-sm);
  }

  :global([data-phone]) .row {
    min-height: 44px;
  }

  /* A narrow card or a phone: the label gives room to the bar. */
  @container (max-width: 440px) {
    .row {
      grid-template-columns: 6.5rem minmax(0, 1fr) 4rem;
      gap: var(--sp-2);
    }
  }
</style>
