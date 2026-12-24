<script lang="ts">
  // Choose a category: a button that reads as the value, and a popover that
  // searches every category, grouped under its heading.
  //
  // Searched rather than drawn whole, unlike `PurposePicker`: the starter
  // set alone is a few dozen categories, and the commonest way in is typing
  // the first three letters of "Groceries". The typed line also makes one --
  // the commonest reason not to find a category is that it does not exist
  // yet, and sending somebody off to the Budget to add it is how a field
  // stops being used.
  //
  // "No category" is a first-class row, not a hidden gesture: taking a
  // category off is as ordinary as putting one on.
  //
  // One component for both of its callers. A transaction's detail shows the
  // value on the button; the bar over many ticked rows has no single value
  // to show, so it passes `buttonLabel` and the button says "Categorise".

  import { money } from '../../lib/money/money.svelte'
  import type { MoneyCategory, MoneyCategoryId } from '../../lib/types'
  import Icon from '../ui/Icon.svelte'
  import Popover from '../ui/Popover.svelte'
  import SearchList, { type SearchOption } from '../ui/SearchList.svelte'

  interface Props {
    value: MoneyCategoryId | null | undefined
    /** Called with the choice; `null` is "no category". */
    onchange: (id: MoneyCategoryId | null) => unknown
    /** Said on the button in place of the value. */
    buttonLabel?: string
    /** What the button says when nothing is set. */
    placeholder?: string
    /** Offer "No category". */
    allowNone?: boolean
    disabled?: boolean
    /** Which edge of the button the popover lines up with. */
    align?: 'left' | 'right'
    /** The button's accessible name, when its text is not enough. */
    label?: string
    /** Drawn as a pill `.btn` (a toolbar) rather than a field (a form). */
    pill?: boolean
  }

  const {
    value,
    onchange,
    buttonLabel,
    placeholder = 'No category',
    allowNone = true,
    disabled = false,
    align = 'left',
    label,
    pill = false,
  }: Props = $props()

  let open = $state(false)
  let busy = $state(false)
  /** The button it was opened from, which the list may open above. */
  let trigger = $state<HTMLElement | null>(null)

  /** A class unique to this instance, so `dismissable` knows its own button. */
  const uid = `mcp-${Math.random().toString(36).slice(2, 9)}`

  const current = $derived(money.categoryById(value))

  function headingOf(c: MoneyCategory): string {
    const group = c.group.trim()
    if (group) return group
    if (c.kind === 'income') return 'Income'
    if (c.kind === 'transfer') return 'Transfers'
    return 'Other'
  }

  /** What is offered, in the order drawn: "No category", each match, then "New…". */
  type Option =
    { kind: 'none' } | { kind: 'category'; category: MoneyCategory } | { kind: 'new'; name: string }

  function options(text: string): SearchOption<Option>[] {
    const typed = text.trim()
    const needle = typed.toLowerCase()
    const out: SearchOption<Option>[] = []
    if (allowNone && needle === '') {
      out.push({ key: 'none', value: { kind: 'none' }, selected: !buttonLabel && !value })
    }
    const matches = money.activeCategories.filter(
      (c) =>
        needle === '' ||
        c.name.toLowerCase().includes(needle) ||
        c.group.toLowerCase().includes(needle),
    )
    // Grouped by heading in the order the headings first appear, so the
    // list keeps the shape the Budget gives it.
    const order: string[] = []
    const byHeading = new Map<string, MoneyCategory[]>()
    for (const c of matches) {
      const h = headingOf(c)
      if (!byHeading.has(h)) {
        byHeading.set(h, [])
        order.push(h)
      }
      byHeading.get(h)!.push(c)
    }
    for (const h of order) {
      for (const c of byHeading.get(h)!) {
        out.push({
          key: c.id,
          value: { kind: 'category', category: c },
          heading: h,
          selected: value === c.id,
        })
      }
    }
    const exact = money.activeCategories.some((c) => c.name.trim().toLowerCase() === needle)
    if (typed !== '' && !exact) {
      out.push({
        key: 'new',
        value: { kind: 'new', name: typed },
        class: 'row new',
        attrs: { 'aria-selected': 'false' },
        disabled: busy,
      })
    }
    return out
  }

  function toggle(e: MouseEvent) {
    if (disabled) return
    if (open) {
      close()
      return
    }
    trigger = e.currentTarget as HTMLElement
    open = true
  }

  function close() {
    open = false
  }

  function choose(id: MoneyCategoryId | null) {
    close()
    void onchange(id)
  }

  async function create(name: string) {
    if (busy) return
    busy = true
    const made = await money.newCategory(name)
    busy = false
    if (made) choose(made.id)
  }

  function pick(option: Option) {
    if (option.kind === 'none') choose(null)
    else if (option.kind === 'category') choose(option.category.id)
    else void create(option.name)
  }
</script>

<div class="picker-host" class:right={align === 'right'}>
  <button
    type="button"
    class="{uid} trigger"
    class:btn={pill}
    class:field-like={!pill}
    class:set={!!current && !buttonLabel}
    {disabled}
    aria-haspopup="listbox"
    aria-expanded={open}
    aria-label={label}
    onclick={toggle}
  >
    {#if buttonLabel}
      <Icon name="tag" size={14} />
      <span class="name">{buttonLabel}</span>
    {:else if current}
      <span class="dot" style:background={current.color || 'var(--fg-faint)'}></span>
      <span class="name">{current.name}</span>
    {:else}
      <span class="dot empty"></span>
      <span class="name muted">{placeholder}</span>
    {/if}
    <span class="chev" aria-hidden="true"><Icon name="chevron" size={11} /></span>
  </button>

  <!-- A phone's is a sheet over a scrim, not a popover under the button. -->
  <Popover {open} onclose={close} within=".{uid}" scrim="closes" flip={trigger}>
    <SearchList
      id={uid}
      {options}
      onpick={pick}
      onclose={close}
      placeholder="Find or make a category"
      label="Find or make a category"
      listLabel="Categories"
      type="button"
    >
      {#snippet row(option: Option)}
        {#if option.kind === 'none'}
          <span class="dot empty"></span>
          <span class="name">No category</span>
          {#if !buttonLabel && !value}<Icon name="tick" size={13} />{/if}
        {:else if option.kind === 'category'}
          {@const c = option.category}
          <span class="dot" style:background={c.color || 'var(--fg-faint)'}></span>
          <span class="name">{c.name}</span>
          {#if value === c.id}<Icon name="tick" size={13} />{/if}
        {:else}
          <Icon name="plus" size={13} />
          <span class="name">New category “{option.name}”</span>
        {/if}
      {/snippet}
      {#snippet none()}
        <p class="none">No categories yet. Type a name to make one.</p>
      {/snippet}
    </SearchList>
  </Popover>
</div>

<style>
  .picker-host {
    position: relative;
    min-width: 0;
  }

  .trigger {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    min-width: 0;
    max-width: 100%;
  }

  /* The form shape: reads as the value until the pointer is on it, the way
     `PurposeField` does. */
  .field-like {
    width: 100%;
    min-height: 30px;
    padding: 0 var(--sp-2);
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
    background: var(--bg-raised);
    color: var(--fg-muted);
    font-size: var(--text-sm);
    text-align: left;
  }
  .field-like:hover:not(:disabled),
  .field-like:focus-visible {
    border-color: var(--border-strong);
  }
  .field-like.set {
    color: var(--fg);
  }
  .trigger:disabled {
    opacity: 0.45;
  }

  .name {
    flex: 1 1 auto;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .btn .name {
    flex: none;
  }
  .name.muted {
    color: var(--fg-faint);
  }
  .chev {
    display: grid;
    place-items: center;
    flex: none;
    color: var(--fg-faint);
    rotate: 90deg;
  }

  .dot {
    flex: none;
    width: 8px;
    height: 8px;
    border-radius: 50%;
  }
  .dot.empty {
    border: 1px solid var(--border-strong);
    background: none;
  }

  /* The panel is `Popover`'s and the field and rows `SearchList`'s; what is
     here is this picker's size and edge. */
  .picker-host :global(.pop) {
    width: 280px;
  }
  .picker-host.right :global(.pop) {
    left: auto;
    right: 0;
  }

  .none {
    margin: 0;
    padding: var(--sp-3) var(--sp-2);
    font-size: var(--text-sm);
    color: var(--fg-faint);
  }

  /* ── A phone ──────────────────────────────────────────────────────────
     Hung from the top of the screen like every sheet, as wide as it allows,
     over its scrim; everything in it at a finger's size. */
  :global([data-phone]) .picker-host :global(.pop) {
    position: fixed;
    z-index: 68;
    top: calc(var(--safe-top) + max(8dvh, var(--sp-4)));
    left: calc(var(--safe-left) + var(--sp-3));
    right: calc(var(--safe-right) + var(--sp-3));
    width: auto;
  }
  :global([data-phone]) .picker-host :global(.rows) {
    max-height: min(40dvh, 320px);
  }
  :global([data-phone]) .picker-host :global(.row) {
    min-height: 44px;
  }
  :global([data-phone]) .field-like {
    min-height: 44px;
  }
</style>
