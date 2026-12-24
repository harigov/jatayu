<script lang="ts">
  // A number, and what it is a number of.
  //
  // The form a dashboard reaches for far more often than it reaches for a
  // chart: one current value has no shape to plot, and a one-bar bar chart is
  // the classic way of pretending otherwise. Everything here is text.
  //
  // Proportional figures on the value rather than `tabular-nums`. Tabular
  // gives every digit the width of a zero, which is what you want in a column
  // of numbers that must line up and exactly what you do not want on a
  // standalone 28px figure -- "121" comes out visibly loose.

  import { figureRuns, type FigureRun } from '../../lib/ui/figure'
  import Figure from './Figure.svelte'

  interface Props {
    /** Sentence case, no trailing colon. */
    label?: string
    /** The figure itself, already formatted. */
    value?: string
    /**
     * What the value is a number of, drawn small after it on the same line:
     * "bpm", "mL/kg/min". Never broken in the middle of a word.
     */
    unit?: string
    /**
     * A figure with several units in it ("6 h 06 min"), as `figureRuns` takes
     * it apart. Used in place of `value` and `unit` when given.
     */
    runs?: FigureRun[]
    /**
     * The value is a formatted figure ("62 bpm", "6 h 06 min"): take it
     * apart and draw its units small. Leave off for anything else, such as
     * money or a word.
     */
    units?: boolean
    /** One line under it: the comparison, the context, the caveat. */
    note?: string
    /**
     * Whether the note is a warning rather than a fact.
     *
     * A status colour, and reserved for that -- never a fourth series colour.
     * It never travels alone: the words say what is wrong as well.
     */
    warn?: boolean
    /**
     * Take part in a row of tiles: the tile spans three rows of the grid
     * round it (label, value, note) and shares them with its neighbours, so
     * a label that wraps in one tile moves every value in the row down with
     * it. Needs a parent that is a grid; empty lines are kept for that.
     */
    aligned?: boolean
    /** The one figure its card is about: set large. One to a card. */
    hero?: boolean
    /** Drawn under the note. Where a widget wants a button, or a bar. */
    children?: import('svelte').Snippet
    /** Called when the tile is chosen. Makes the whole tile a button. */
    onpick?: () => void
  }

  const {
    label,
    value = '',
    unit,
    runs,
    units = false,
    note,
    warn = false,
    aligned = false,
    hero = false,
    children,
    onpick,
  }: Props = $props()

  const parts = $derived(
    runs ?? (units && !unit ? figureRuns(value) : [{ num: value, unit: unit ?? '' }]),
  )
</script>

<!-- `data-figure` says what this is to the card around it: a card that holds
     only a figure stands it halfway down (`WidgetCard`). -->
<svelte:element
  this={onpick ? 'button' : 'div'}
  class="tile"
  class:aligned
  class:pressable={!!onpick}
  data-figure
  role={onpick ? 'button' : undefined}
  onclick={onpick}
>
  {#if label || aligned}<span class="label">{label ?? ''}</span>{/if}
  <span class="value" class:viz-hero={hero}><Figure runs={parts} /></span>
  {#if note || aligned}<span class="note" class:warn>{note ?? ''}</span>{/if}
  {#if children}<div class="extra">{@render children()}</div>{/if}
</svelte:element>

<style>
  .tile {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .pressable {
    width: 100%;
    padding: 0;
    border: 0;
    border-radius: var(--radius-sm);
    background: none;
    color: inherit;
    font: inherit;
    text-align: left;
    cursor: pointer;
    transition: background var(--fast) var(--ease);
  }
  .pressable:hover {
    background: var(--bg-hover);
  }

  .tile.aligned {
    display: grid;
    grid-row: span 3;
    grid-template-rows: subgrid;
    /* The parent's gap goes between tiles; inside one the lines sit close. */
    row-gap: 2px;
    align-content: start;
  }

  .label {
    color: var(--fg-subtle);
    font-size: var(--text-sm);
    font-weight: 400;
  }

  .value {
    color: var(--fg);
    overflow-wrap: anywhere;
  }
  .value:not(.viz-hero) {
    /* A card that is only this figure sets it larger (`WidgetCard`). */
    font-size: var(--figure-size, var(--text-xl));
    font-weight: 600;
    line-height: var(--leading-tight);
    letter-spacing: -0.015em;
  }
  .note {
    color: var(--fg-subtle);
    font-size: var(--text-sm);
    line-height: var(--leading-snug);
  }

  .note.warn {
    color: var(--danger);
  }

  .extra {
    margin-top: var(--sp-2);
  }
</style>
