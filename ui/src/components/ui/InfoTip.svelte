<script lang="ts">
  // The (i) beside a setting's name: the longer explanation, for whoever wants
  // it. A pointer resting on it shows it, a press keeps it open, and Escape, a
  // press elsewhere or scrolling puts it away.
  //
  // What a setting sends away, costs, or makes less safe is said on the row
  // and not only here: a phone has no pointer to rest, and nobody presses an
  // (i) to find out there was something to worry about.
  //
  // Drawn on `<body>`: a glass theme's panes blur what is behind them, and a
  // blurred ancestor is what `position: fixed` is measured from.

  import { onMount, tick, type Snippet } from 'svelte'
  import Icon from './Icon.svelte'

  let {
    text,
    label,
    children,
  }: {
    text: string
    /** What it is about, for a screen reader: "About Wake word". */
    label: string
    /** Words to press in place of the (i); they are then the button's name. */
    children?: Snippet
  } = $props()

  const id = $props.id()
  let button = $state<HTMLButtonElement | null>(null)
  let tip = $state<HTMLDivElement | null>(null)
  let open = $state(false)
  /** Pressed open, rather than only pointed at. */
  let kept = $state(false)
  let at = $state<{ left: number; top: number } | null>(null)
  let timer: ReturnType<typeof setTimeout> | undefined

  const EDGE = 12
  const GAP = 8

  async function show() {
    if (open) return
    open = true
    at = null
    await tick()
    if (!button || !tip) return
    const b = button.getBoundingClientRect()
    const t = tip.getBoundingClientRect()
    const left = Math.min(
      Math.max(EDGE, b.left + b.width / 2 - t.width / 2),
      window.innerWidth - t.width - EDGE,
    )
    const below = b.bottom + GAP
    at = {
      left,
      top: below + t.height > window.innerHeight - EDGE ? b.top - GAP - t.height : below,
    }
  }
  function hide() {
    clearTimeout(timer)
    open = false
    kept = false
  }

  function onclick(e: MouseEvent) {
    e.preventDefault()
    e.stopPropagation()
    clearTimeout(timer)
    if (kept) return hide()
    kept = true
    void show()
  }
  // A finger's press is a click; only a pointer that can rest shows it early.
  function onpointerenter(e: PointerEvent) {
    if (e.pointerType !== 'mouse') return
    clearTimeout(timer)
    timer = setTimeout(() => void show(), 180)
  }
  function onpointerleave() {
    clearTimeout(timer)
    if (!kept) open = false
  }

  onMount(() => () => clearTimeout(timer))

  $effect(() => {
    if (!open) return
    const away = (e: PointerEvent) => {
      if (e.target instanceof Node && (button?.contains(e.target) || tip?.contains(e.target)))
        return
      hide()
    }
    // Ahead of the window's own Escape, which would close Settings.
    const key = (e: KeyboardEvent) => {
      if (e.key !== 'Escape') return
      e.preventDefault()
      e.stopPropagation()
      hide()
    }
    window.addEventListener('pointerdown', away, true)
    window.addEventListener('keydown', key, true)
    window.addEventListener('scroll', hide, { capture: true, passive: true })
    window.addEventListener('resize', hide)
    return () => {
      window.removeEventListener('pointerdown', away, true)
      window.removeEventListener('keydown', key, true)
      window.removeEventListener('scroll', hide, { capture: true })
      window.removeEventListener('resize', hide)
    }
  })

  function onBody(node: HTMLElement) {
    document.body.append(node)
    return { destroy: () => node.remove() }
  }
</script>

<button
  bind:this={button}
  type="button"
  class={children ? 'worded' : 'info'}
  aria-label={children ? undefined : `About ${label}`}
  aria-expanded={open}
  aria-describedby={open ? id : undefined}
  {onclick}
  {onpointerenter}
  {onpointerleave}
  onblur={hide}
>
  {#if children}
    {@render children()}
  {:else}
    <Icon name="info" size={15} />
  {/if}
</button>

{#if open}
  <div
    {id}
    class="tip"
    role="tooltip"
    bind:this={tip}
    use:onBody
    style:left="{at?.left ?? 0}px"
    style:top="{at?.top ?? 0}px"
    style:visibility={at ? 'visible' : 'hidden'}
  >
    {text}
  </div>
{/if}

<style>
  .info {
    position: relative;
    display: inline-grid;
    place-items: center;
    flex: none;
    width: 20px;
    height: 20px;
    border-radius: 50%;
    color: var(--fg-subtle);
    vertical-align: -4px;
  }
  .info:hover,
  .info[aria-expanded='true'] {
    color: var(--accent);
  }
  /* A finger's worth of target round a small mark. */
  :global([data-phone]) .info {
    width: 24px;
    height: 24px;
  }
  :global([data-phone]) .info::after {
    content: '';
    position: absolute;
    inset: -10px;
  }
  .worded {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    color: var(--fg);
  }
  :global([data-phone]) .worded {
    min-height: 44px;
  }
  .tip {
    position: fixed;
    z-index: 60;
    width: max-content;
    max-width: min(300px, calc(100vw - 24px));
    padding: var(--sp-3) var(--sp-4);
    border: 1px solid var(--border);
    border-radius: var(--radius-lg);
    background: var(--bg-raised);
    box-shadow: var(--shadow);
    color: var(--fg-muted);
    font-size: var(--text-sm);
    font-weight: 400;
    line-height: var(--leading-snug);
    white-space: pre-line;
    user-select: text;
  }
</style>
