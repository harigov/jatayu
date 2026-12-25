<script lang="ts">
  // A figure with its units drawn small beside the digits: "6 h 06 min",
  // "138 kcal". Inline, so it takes the size of the text round it; how small
  // the units go is `--unit-size`, about half by default, and never so small
  // that they cannot be read.
  //
  // A unit is kept whole. A figure of several runs may break between them in
  // a very narrow place, and never inside a word.

  import { figureRuns, type FigureRun } from '../../lib/ui/figure'

  interface Props {
    /** The figure already taken apart, or ... */
    runs?: FigureRun[]
    /** ... text as formatted, which is taken apart here. */
    text?: string
  }

  const { runs, text = '' }: Props = $props()

  /** Between runs. Named, because a bare one in the markup is trimmed away. */
  const SPACE = ' '

  const parts = $derived(runs ?? figureRuns(text))
</script>

{#each parts as p, i (i)}
  {#if i > 0}{SPACE}{/if}<span class="run"
    >{p.num}{#if p.unit}<span class="unit">{p.unit}</span>{/if}</span
  >
{/each}

<style>
  /* The space between runs is where a very narrow place may break. */
  .run {
    white-space: nowrap;
  }
  .unit {
    margin-left: 0.2em;
    color: var(--fg-muted);
    font-size: max(var(--unit-size, 0.5em), var(--text-2xs));
    font-weight: 500;
  }
</style>
