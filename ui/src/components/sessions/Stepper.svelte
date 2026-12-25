<script lang="ts">
  // A figure with a button each side: the weight on the bar, the reps made.
  // Held down, a button goes on pressing, so thirty kilograms is not twelve
  // presses.

  import { onDestroy } from 'svelte'
  import IconButton from '../ui/IconButton.svelte'

  let {
    value,
    unit,
    name,
    step = 1,
    min = 0,
    max = 10_000,
    onchange,
  }: {
    value: number | undefined
    unit: string
    /** What the figure is, for the buttons: "weight", "reps". */
    name: string
    step?: number
    min?: number
    max?: number
    onchange: (value: number) => void
  } = $props()

  let timer: ReturnType<typeof setTimeout> | undefined
  /** The press now ending repeated, so its click is not one more. */
  let held = false

  function bump(by: number) {
    const next = Math.min(max, Math.max(min, Math.round(((value ?? 0) + by) * 100) / 100))
    if (next !== value) onchange(next)
  }

  function stop() {
    clearTimeout(timer)
  }

  function hold(e: PointerEvent, by: number) {
    held = false
    stop()
    if (e.button !== 0) return
    const again = (wait: number) => {
      timer = setTimeout(() => {
        held = true
        bump(by)
        again(90)
      }, wait)
    }
    again(450)
  }

  onDestroy(stop)
</script>

{#snippet round(by: number, label: string)}
  <IconButton
    icon={by < 0 ? 'minus' : 'plus'}
    {label}
    size="large"
    class="round"
    onpointerdown={(e: PointerEvent) => hold(e, by)}
    onpointerup={stop}
    onpointerleave={stop}
    onpointercancel={stop}
    oncontextmenu={(e: Event) => e.preventDefault()}
    onclick={(e: MouseEvent) => {
      // A click from the keyboard has no `detail`, and repeats by itself.
      if (!held || e.detail === 0) bump(by)
    }}
  />
{/snippet}

<div class="stepper">
  {@render round(-step, `Less ${name}`)}
  <span class="figure"><b>{value ?? '–'}</b> <i>{unit}</i></span>
  {@render round(step, `More ${name}`)}
</div>

<style>
  .stepper {
    flex: 1;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--sp-2);
    user-select: none;
  }
  .stepper :global(.round) {
    flex: none;
    background: var(--bg-active);
    color: var(--fg);
    touch-action: manipulation;
  }
  .figure {
    white-space: nowrap;
    font-variant-numeric: tabular-nums;
  }
  b {
    font-size: var(--stepper-figure, var(--text-xl));
    font-weight: 600;
    letter-spacing: -0.02em;
    line-height: var(--leading-tight);
  }
  i {
    color: var(--fg-subtle);
    font-size: var(--text-sm);
    font-style: normal;
  }
</style>
