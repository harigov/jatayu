<script lang="ts">
  // A time of day: typed as people type one ("9", "930", "4:15pm"), or picked
  // from a list of half hours that opens under it. The one field for a time in
  // every app, in place of the browser's own; on a phone the platform's wheel
  // lies under it.
  //
  // `value` is `HH:MM`, or empty for none; seconds on the end are let be.
  // `onchange` runs once for a time that was settled on. A bare hour from 1 to
  // 6 is the afternoon (`timeFromWords`).

  import { formatClock } from '../../lib/format'
  import { pad2 } from '../../lib/time'
  import { timeFromWords } from '../../lib/ui/date-words'
  import { floating } from '../../lib/ui/floating'
  import { phone } from '../../lib/phone/phone.svelte'

  let {
    value = $bindable(''),
    onchange,
    id,
    label,
    placeholder = 'Time',
    step = 30,
    required = false,
    disabled = false,
    class: kind = 'field',
  }: {
    value?: string | null
    onchange?: (hhmm: string) => unknown
    id?: string
    label?: string
    placeholder?: string
    /** Minutes between the times in the list. */
    step?: number
    /** A time that is always one: emptied, it goes back to what it was. */
    required?: boolean
    disabled?: boolean
    class?: string
  } = $props()

  const now = $derived((value ?? '').slice(0, 5))
  const shown = $derived(now ? formatClock(now) : '')

  let field = $state<HTMLInputElement | null>(null)
  let open = $state(false)
  /** What is being typed, or null while it says its value. */
  let typed = $state<string | null>(null)
  /** The row the arrows are on. */
  let at = $state(-1)
  const listId = $props.id()

  const times = $derived(
    Array.from({ length: Math.floor(1440 / step) }, (_, i) => {
      const m = i * step
      return `${pad2(Math.floor(m / 60))}:${pad2(m % 60)}`
    }),
  )
  /** The row nearest a time, so the list opens on it. */
  function nearest(hhmm: string): number {
    const [h, m] = (hhmm || '09:00').split(':').map(Number)
    return Math.min(times.length - 1, Math.round(((h ?? 0) * 60 + (m ?? 0)) / step))
  }

  function show() {
    if (disabled || open) return
    at = -1
    open = true
  }
  function set(next: string) {
    open = false
    typed = null
    if (next === now) return
    value = next
    onchange?.(next)
  }
  /** Leaving the field, or Enter: what was typed, if it is a time. */
  function settle() {
    open = false
    if (typed === null) return
    const said = typed.trim()
    const next = said ? timeFromWords(said) : required ? null : ''
    if (next === null) typed = null
    else set(next)
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      e.preventDefault()
      show()
      const from = at < 0 ? nearest((typed && timeFromWords(typed)) || now) : at
      const by = at < 0 && !now ? 0 : e.key === 'ArrowDown' ? 1 : -1
      at = (from + by + times.length) % times.length
    } else if (e.key === 'Enter') {
      if (open && at >= 0) {
        e.preventDefault()
        set(times[at]!)
      } else settle()
    } else if (e.key === 'Escape' && open) {
      e.preventDefault()
      e.stopPropagation()
      open = false
      typed = null
    }
  }

  /** The list opens with its time in the middle. */
  function centre(node: HTMLElement) {
    const row = node.children[nearest(now)]
    if (row instanceof HTMLElement)
      node.scrollTop = row.offsetTop - node.clientHeight / 2 + row.offsetHeight / 2
  }
  $effect(() => {
    if (open && at >= 0)
      document.getElementById(`${listId}-${at}`)?.scrollIntoView({ block: 'nearest' })
  })
</script>

{#if phone.on}
  <span class="{kind} timefield" class:blank={!now} class:off={disabled}>
    <span class="said">{shown || placeholder}</span>
    <input
      {id}
      type="time"
      aria-label={label}
      {required}
      {disabled}
      value={now}
      onchange={(e) => {
        const next = e.currentTarget.value.slice(0, 5)
        // The picker has a Reset whatever the field says.
        if (!next && required) e.currentTarget.value = now
        else set(next)
      }}
    />
  </span>
{:else}
  <input
    bind:this={field}
    {id}
    class="{kind} time"
    type="text"
    role="combobox"
    aria-label={label}
    aria-expanded={open}
    aria-controls="{listId}-list"
    aria-activedescendant={open && at >= 0 ? `${listId}-${at}` : undefined}
    autocomplete="off"
    spellcheck="false"
    {placeholder}
    {disabled}
    value={typed ?? shown}
    oninput={(e) => {
      typed = e.currentTarget.value
      at = -1
    }}
    onfocus={(e) => e.currentTarget.select()}
    onclick={show}
    onblur={settle}
    {onkeydown}
  />
  {#if open && field}
    <div
      class="times frost"
      use:floating={{ trigger: field, onaway: () => (open = false) }}
      style:min-width="{Math.max(112, field.offsetWidth)}px"
    >
      <div class="rows" id="{listId}-list" role="listbox" aria-label={label ?? 'Times'} use:centre>
        {#each times as t, i (t)}
          <!-- Pressed before the field loses the keyboard, or `settle` would
               close the list from under the press. -->
          <button
            id="{listId}-{i}"
            type="button"
            role="option"
            tabindex="-1"
            aria-selected={t === now}
            class:on={t === now}
            class:at={i === at}
            onpointerdown={(e) => e.preventDefault()}
            onclick={() => set(t)}>{formatClock(t)}</button
          >
        {/each}
      </div>
    </div>
  {/if}
{/if}

<style>
  .time,
  .said {
    font-variant-numeric: tabular-nums;
  }
  .timefield {
    position: relative;
    display: flex;
    align-items: center;
  }
  .blank .said {
    color: var(--fg-faint);
  }
  .off {
    opacity: 0.45;
  }
  .timefield > input {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    margin: 0;
    padding: 0;
    border: 0;
    opacity: 0;
    -webkit-appearance: none;
    appearance: none;
  }
  .timefield:has(> input:focus-visible) {
    border-color: var(--accent);
  }
  .times {
    position: fixed;
    z-index: 71;
    overflow: hidden;
    border: 1px solid var(--border);
    border-radius: var(--radius-lg);
    box-shadow: var(--shadow-lg);
  }
  .rows {
    position: relative;
    max-height: 232px;
    overflow-y: auto;
    padding: var(--sp-1);
  }
  .rows button {
    display: block;
    width: 100%;
    height: var(--ctl-sm);
    padding: 0 var(--sp-3);
    border-radius: var(--radius-sm);
    font-size: var(--text-sm);
    font-variant-numeric: tabular-nums;
    text-align: left;
    color: var(--fg-muted);
  }
  .rows button:is(:hover, .at) {
    background: var(--bg-hover);
    color: var(--fg);
  }
  .rows button.on {
    background: var(--bg-active);
    color: var(--fg);
    font-weight: 500;
  }
</style>
