<script lang="ts" generics="T extends string">
  // The tabs inside one settings page or dialog: Models' kinds of model, an
  // account's General / Mail / Servers, the vault's Security / Sharing.
  //
  // A page that stacked every section one under another grew taller than the
  // window, and the Save at the end of it ended up somewhere in the middle of
  // the scroll -- a section that saved on its own sat under it. Splitting a
  // page into a handful of tabs keeps each one short enough to read at once,
  // and leaves the page's Save at its foot.
  //
  // Drawn as the app's own chips -- app.css's `.filters` -- so it reads as the
  // same control the Todo and Mail lists filter with, rather than a third
  // kind of tab. Left and right arrows move between them, the way a tab list
  // is expected to.

  import { phone } from '../../lib/phone/phone.svelte'

  let {
    tabs,
    value = $bindable(),
    label,
  }: {
    tabs: { id: T; label: string; count?: number }[]
    value: T
    label: string
  } = $props()

  let list = $state<HTMLDivElement | null>(null)

  // A phone's strip is one row that scrolls, so the open tab is brought into
  // view -- opened at the fifth of five, the strip would otherwise sit at the
  // first and show none of them as chosen.
  $effect(() => {
    void value
    if (!phone.on || !list) return
    const on = list.querySelector<HTMLElement>('[aria-selected="true"]')
    if (!on) return
    const box = list.getBoundingClientRect()
    const at = on.getBoundingClientRect()
    // Clear of the fade at either edge too.
    if (at.left < box.left + 28 || at.right > box.right - 28) {
      list.scrollLeft += at.left - box.left - (box.width - at.width) / 2
    }
  })

  // Which edge has more past it, faded: tabs that happen to end just at the
  // edge would otherwise look like all of them.
  let before = $state(false)
  let after = $state(false)
  function measure() {
    if (!list) return
    const past = list.scrollWidth - list.clientWidth
    before = list.scrollLeft > 4
    after = past - list.scrollLeft > 4
  }
  $effect(() => {
    void tabs
    if (!phone.on || !list) return
    measure()
    const seen = new ResizeObserver(measure)
    seen.observe(list)
    return () => seen.disconnect()
  })

  function onkeydown(e: KeyboardEvent) {
    if (e.key !== 'ArrowLeft' && e.key !== 'ArrowRight') return
    const at = Math.max(
      0,
      tabs.findIndex((t) => t.id === value),
    )
    const step = e.key === 'ArrowRight' ? 1 : -1
    const next = tabs[(at + step + tabs.length) % tabs.length]
    if (!next) return
    e.preventDefault()
    value = next.id
    list?.querySelector<HTMLButtonElement>(`[data-tab="${next.id}"]`)?.focus()
  }
</script>

<div
  class="filters subtabs"
  class:before
  class:after
  onscroll={measure}
  role="tablist"
  aria-label={label}
  bind:this={list}
  tabindex="-1"
  {onkeydown}
>
  {#each tabs as t (t.id)}
    <button
      class="filter"
      class:on={value === t.id}
      role="tab"
      data-tab={t.id}
      aria-selected={value === t.id}
      tabindex={value === t.id ? 0 : -1}
      onclick={() => (value = t.id)}
    >
      {t.label}
      {#if t.count}<span class="n">{t.count}</span>{/if}
    </button>
  {/each}
</div>

<style>
  /* Left-aligned under the page's heading, not centred the way a list's
     filters are over the list: these are the page's own sections. */
  .subtabs {
    width: fit-content;
    max-width: 100%;
    justify-content: flex-start;
    margin-bottom: var(--sp-6);
  }

  /* A phone: one row the width of the page, shared out between the tabs while
     they fit, scrolling sideways once they do not -- the one place here that
     scrolls that way on purpose -- rather than wrapping into a block of two or
     three rows with an orphan on the last. The scrollbar is not drawn; the tab
     cut off at the edge says there is more. */
  :global([data-phone]) .subtabs {
    width: 100%;
    flex-wrap: nowrap;
    overflow-x: auto;
    overscroll-behavior-x: contain;
    scrollbar-width: none;
    margin-bottom: var(--sp-4);
  }
  :global([data-phone]) .subtabs:is(.before, .after) {
    --from: 0px;
    --to: 0px;
    -webkit-mask-image: linear-gradient(
      to right,
      transparent,
      #000 var(--from),
      #000 calc(100% - var(--to)),
      transparent
    );
    mask-image: linear-gradient(
      to right,
      transparent,
      #000 var(--from),
      #000 calc(100% - var(--to)),
      transparent
    );
  }
  :global([data-phone]) .subtabs.before {
    --from: 28px;
  }
  :global([data-phone]) .subtabs.after {
    --to: 28px;
  }
  :global([data-phone]) .subtabs::-webkit-scrollbar {
    display: none;
  }
  :global([data-phone]) .subtabs .filter {
    flex: 1 0 auto;
    justify-content: center;
    min-height: 40px;
  }
</style>
