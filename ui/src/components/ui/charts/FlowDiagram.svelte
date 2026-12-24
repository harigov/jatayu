<script lang="ts">
  // Money in on the left, where it went on the right, and a band for each
  // share between them, running from the one end's colour into the other's.
  // The money is one pool, so every source feeds every target in proportion.
  // Each end is named and figured beside its bar, so no band has to be told
  // apart by its colour.

  interface Node {
    id: string
    name: string
    color: string
    value: number
    /** Whether pressing it opens something. */
    open?: boolean
  }

  interface Props {
    sources: Node[]
    targets: Node[]
    format: (v: number) => string
    label: string
    onpick?: (id: string) => void
  }

  const { sources, targets, format, label, onpick }: Props = $props()

  const uid = $props.id()
  const BAR = 6
  const GAP = 8
  /** What a name and its figure need, however thin the bar beside them. */
  const SLOT = 32

  let width = $state(0)
  let active = $state<string | null>(null)

  const W = $derived(Math.max(260, width || 320))
  const left = $derived(Math.round(Math.min(130, W * 0.24)))
  const right = $derived(Math.round(Math.min(180, W * 0.36)))
  const H = $derived(Math.max(180, Math.max(sources.length, targets.length) * 40))
  const total = $derived(targets.reduce((n, t) => n + t.value, 0) || 1)

  /** Pixels for one unit of money: the same on both sides, so bands keep width. */
  const unit = $derived(
    Math.max(0, H - GAP * (Math.max(sources.length, targets.length) - 1)) / total,
  )

  function stack(nodes: Node[]) {
    let y = 0
    const placed = nodes.map((node) => {
      const h = Math.max(1, node.value * unit)
      const slot = Math.max(h, SLOT)
      const at = { ...node, y: y + (slot - h) / 2, h, mid: y + slot / 2 }
      y += slot + GAP
      return at
    })
    return { placed, tall: Math.max(0, y - GAP) }
  }

  const from = $derived(stack(sources))
  const to = $derived(stack(targets))
  const tall = $derived(Math.max(from.tall, to.tall))

  /** Where the bands start and end. */
  const x0 = $derived(left + BAR)
  const x1 = $derived(W - right - BAR)

  const bands = $derived.by(() => {
    const bend = (x0 + x1) / 2
    const taken = new Map<string, number>()
    const out: {
      id: string
      from: string
      to: string
      colors: [string, string]
      d: string
      title: string
    }[] = []
    // The sides are centred against each other.
    const dy0 = (tall - from.tall) / 2
    const dy1 = (tall - to.tall) / 2
    for (const s of from.placed) {
      let y0 = s.y + dy0
      for (const t of to.placed) {
        const share = (s.value * t.value) / total
        const h0 = share * unit
        const y1 = t.y + dy1 + (taken.get(t.id) ?? 0)
        taken.set(t.id, (taken.get(t.id) ?? 0) + h0)
        out.push({
          id: `${s.id}>${t.id}`,
          from: s.id,
          to: t.id,
          colors: [s.color, t.color],
          title: `${s.name} to ${t.name}: ${format(Math.round(share))}`,
          d: `M${x0},${y0}C${bend},${y0} ${bend},${y1} ${x1},${y1}L${x1},${y1 + h0}C${bend},${y1 + h0} ${bend},${y0 + h0} ${x0},${y0 + h0}Z`,
        })
        y0 += h0
      }
    }
    return out
  })

  /** As many letters as the column takes, roughly. */
  function fit(text: string, room: number): string {
    const n = Math.max(6, Math.floor(room / 7))
    return text.length > n ? `${text.slice(0, n - 1)}…` : text
  }

  function press(e: KeyboardEvent, node: Node) {
    if (e.key !== 'Enter' && e.key !== ' ') return
    e.preventDefault()
    if (node.open) onpick?.(node.id)
  }
</script>

<div class="flow" bind:clientWidth={width}>
  <svg viewBox="0 0 {W} {tall}" width="100%" height={tall} role="group" aria-label={label}>
    {#snippet side(
      nodes: ReturnType<typeof stack>,
      x: number,
      textX: number,
      end: boolean,
      room: number,
    )}
      {@const dy = (tall - nodes.tall) / 2}
      {#each nodes.placed as n (n.id)}
        <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
        <g
          class="node"
          class:press={n.open && !!onpick}
          role={n.open && onpick ? 'button' : 'img'}
          tabindex="0"
          aria-label="{n.name}: {format(n.value)}"
          onpointerenter={() => (active = n.id)}
          onpointerleave={() => (active = null)}
          onfocus={() => (active = n.id)}
          onblur={() => (active = null)}
          onclick={() => n.open && onpick?.(n.id)}
          onkeydown={(e) => press(e, n)}
        >
          <title>{n.name}: {format(n.value)}</title>
          <rect {x} y={n.y + dy} width={BAR} height={n.h} rx="3" style="fill: {n.color}" />
          <rect
            x={end ? 0 : x}
            y={n.mid + dy - SLOT / 2}
            width={end ? left + BAR : right + BAR}
            height={SLOT}
            class="hit"
          />
          <text x={textX} y={n.mid + dy - 3} text-anchor={end ? 'end' : 'start'} class="name"
            >{fit(n.name, room)}</text
          >
          <text x={textX} y={n.mid + dy + 12} text-anchor={end ? 'end' : 'start'}
            >{format(n.value)}</text
          >
        </g>
      {/each}
    {/snippet}
    <defs>
      {#each bands as b, i (b.id)}
        <linearGradient id="{uid}-{i}" gradientUnits="userSpaceOnUse" x1={x0} x2={x1} y1="0" y2="0">
          <stop offset="0" style="stop-color: {b.colors[0]}; stop-opacity: 0.55" />
          <stop offset="1" style="stop-color: {b.colors[1]}; stop-opacity: 0.72" />
        </linearGradient>
      {/each}
    </defs>
    <g class="bands">
      {#each bands as b, i (b.id)}
        {@const lit = active === b.id || active === b.from || active === b.to}
        <!-- svelte-ignore a11y_no_static_element_interactions -->
        <path
          d={b.d}
          fill="url(#{uid}-{i})"
          class:lit
          class:dim={active !== null && !lit}
          onpointerenter={() => (active = b.id)}
          onpointerleave={() => (active = null)}
        >
          <title>{b.title}</title>
        </path>
      {/each}
    </g>
    {@render side(from, left, left - 6, true, left - 6)}
    {@render side(to, W - right - BAR, W - right + 6, false, right - 6)}
  </svg>
</div>

<style>
  .flow {
    min-width: 0;
  }
  svg {
    display: block;
    overflow: visible;
  }
  .bands {
    animation: appear 0.7s var(--ease);
  }
  /* The stops are what a band is at its brightest; at rest it stands back. */
  path {
    opacity: 0.7;
    transition: opacity var(--fast) var(--ease);
  }
  path.lit {
    opacity: 1;
  }
  path.dim {
    opacity: 0.25;
  }
  .node.press {
    cursor: pointer;
  }
  .node.press:hover .name {
    text-decoration: underline;
  }
  .node:focus-visible {
    outline: 2px solid var(--accent);
  }
  .hit {
    fill: transparent;
  }
  text {
    fill: var(--fg-subtle);
    font-size: var(--text-xs);
    font-variant-numeric: tabular-nums;
  }
  text.name {
    fill: var(--fg);
    font-weight: 500;
  }
  @keyframes appear {
    from {
      opacity: 0;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .bands {
      animation: none;
    }
    path {
      transition: none;
    }
  }
</style>
