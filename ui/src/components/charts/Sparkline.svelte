<script lang="ts">
  // A line the size of a word: which way something has gone, beside the
  // figure that says where it is. No axes and no reading; the figure next to
  // it is the value.

  interface Props {
    values: number[]
    color?: string
    width?: number
    height?: number
    /** What it shows, for a screen reader. Without one it is decoration. */
    label?: string
  }

  const { values, color = 'var(--app-money)', width = 72, height = 22, label }: Props = $props()

  /** Room for the line's own width and the dot at the end. */
  const PAD = 3

  const points = $derived.by(() => {
    const lo = values.reduce((a, b) => Math.min(a, b), Infinity)
    const hi = values.reduce((a, b) => Math.max(a, b), -Infinity)
    return values.map((v, i) => ({
      x: values.length > 1 ? PAD + (i / (values.length - 1)) * (width - PAD * 2) : width / 2,
      y: hi > lo ? PAD + (1 - (v - lo) / (hi - lo)) * (height - PAD * 2) : height / 2,
    }))
  })
  const line = $derived(points.map((p) => `${p.x.toFixed(1)},${p.y.toFixed(1)}`).join(' '))
  const last = $derived(points[points.length - 1])
</script>

<svg
  {width}
  {height}
  viewBox="0 0 {width} {height}"
  style="--c: {color}"
  role={label ? 'img' : undefined}
  aria-label={label}
  aria-hidden={label ? undefined : 'true'}
>
  {#if points.length > 1}<polyline points={line} />{/if}
  {#if last}<circle cx={last.x} cy={last.y} r="2" />{/if}
</svg>

<style>
  svg {
    display: block;
    flex: none;
    max-width: 100%;
  }
  polyline {
    fill: none;
    stroke: var(--c);
    stroke-width: 1.5;
    stroke-linejoin: round;
    stroke-linecap: round;
  }
  circle {
    fill: var(--c);
  }
</style>
