<script lang="ts" generics="T">
  // One of a few. The control follows from the choices, so two pages cannot
  // draw the same kind of choice two ways: a segmented control when they are
  // few and short enough to read at a glance, a menu when they are not
  // (`drawsAsSegments`).
  //
  // Not for choices that each carry facts or buttons of their own -- a search
  // engine, a local model, a theme: those are cards to pick from.

  import { tick } from 'svelte'
  import { drawsAsSegments } from '../../lib/settings/settings-choice'

  let {
    id,
    label,
    value,
    options,
    disabled = false,
    describedby,
    onchange,
  }: {
    id?: string
    /** Its name, for a screen reader. */
    label: string
    value: T
    options: readonly { value: T; label: string; disabled?: boolean }[]
    disabled?: boolean
    describedby?: string
    onchange: (value: T) => unknown
  } = $props()

  const segments = $derived(drawsAsSegments(options.map((o) => o.label)))
  const at = $derived(options.findIndex((o) => o.value === value))
  let group = $state<HTMLDivElement | null>(null)

  /** A menu shows what was picked by itself: once the change has been answered
   *  it is put back to what is so, in case it was refused. */
  async function picked(e: Event & { currentTarget: HTMLSelectElement }) {
    const menu = e.currentTarget
    const option = options[Number(menu.value)]
    if (option) await onchange(option.value)
    await tick()
    menu.value = String(at)
  }

  /** The arrows move the choice, as they do in any group of radio buttons. */
  function onkeydown(e: KeyboardEvent) {
    const step =
      e.key === 'ArrowRight' || e.key === 'ArrowDown'
        ? 1
        : e.key === 'ArrowLeft' || e.key === 'ArrowUp'
          ? -1
          : 0
    if (step === 0 || disabled) return
    e.preventDefault()
    const n = options.length
    for (let i = 1; i <= n; i++) {
      const next = (((at + step * i) % n) + n) % n
      const option = options[next]
      if (!option || option.disabled) continue
      onchange(option.value)
      group?.querySelectorAll<HTMLButtonElement>('button')[next]?.focus()
      return
    }
  }
</script>

{#if segments}
  <div
    bind:this={group}
    {id}
    class="seg-group"
    class:disabled
    role="radiogroup"
    aria-label={label}
    aria-describedby={describedby}
    tabindex="-1"
    {onkeydown}
  >
    {#each options as o, i (i)}
      <button
        type="button"
        class="seg-opt"
        class:on={i === at}
        role="radio"
        aria-checked={i === at}
        tabindex={i === at || (at < 0 && i === 0) ? 0 : -1}
        disabled={disabled || o.disabled}
        onclick={() => onchange(o.value)}
      >
        {o.label}
      </button>
    {/each}
  </div>
{:else}
  <select
    {id}
    class="field set-select"
    aria-label={label}
    aria-describedby={describedby}
    {disabled}
    value={at}
    onchange={picked}
  >
    {#each options as o, i (i)}<option value={i} disabled={o.disabled}>{o.label}</option>{/each}
  </select>
{/if}
