<script lang="ts">
  // Choose the category an app or a site counts under: a small chip that
  // reads as the current one, and a popover listing every category.
  //
  // Answers with a label patch rather than an id, because there are three
  // things somebody can mean and an id spells only two of them: a category
  // of their own choosing, "no category" (which has to be said, or the
  // suggestion comes back), and "back to the suggestion" (which is neither).
  //
  // A suggested category is drawn quieter than a chosen one, with a title
  // saying so, so the list of apps shows at a glance which were sorted by
  // hand. A name typed that matches nothing makes a category, in the next
  // colour the palette offers -- the commonest reason not to find one is
  // that it does not exist yet.

  import { screentime, type LabelPatch } from '../../lib/screentime/screentime.svelte'
  import { CATEGORY_COLORS } from '../../lib/screentime/screentime'
  import type { ScreenCategory, ScreenCategoryId } from '../../lib/types'
  import Icon from '../ui/Icon.svelte'
  import Popover from '../ui/Popover.svelte'
  import SearchList, { type SearchOption } from '../ui/SearchList.svelte'

  interface Props {
    /** The category the item counts under now; `null` is none. */
    value: ScreenCategoryId | null
    /** `value` is the suggestion, not the person's choice. */
    suggested?: boolean
    /** The suggestion, when there is one -- offered as a way back. */
    suggestion?: ScreenCategoryId | null
    /** Called with what to save on the item's label. */
    onchange: (patch: LabelPatch) => unknown
    /** What the item is called, for the button's accessible name. */
    itemName: string
    disabled?: boolean
    /** Which edge of the chip the popover lines up with. */
    align?: 'left' | 'right'
  }

  const {
    value,
    suggested = false,
    suggestion = null,
    onchange,
    itemName,
    disabled = false,
    align = 'left',
  }: Props = $props()

  let open = $state(false)
  let busy = $state(false)

  /** A class unique to this instance, so `dismissable` knows its own chip. */
  const uid = `stcp-${Math.random().toString(36).slice(2, 9)}`

  const current = $derived(screentime.categoryOf(value))

  type Option =
    | { kind: 'category'; category: ScreenCategory }
    | { kind: 'none' }
    | { kind: 'suggested'; category: ScreenCategory }
    | { kind: 'new'; name: string }

  function options(text: string): SearchOption<Option>[] {
    const needle = text.trim().toLowerCase()
    const out: SearchOption<Option>[] = []
    for (const c of screentime.categories) {
      if (needle === '' || c.name.toLowerCase().includes(needle)) {
        out.push({
          key: c.id,
          value: { kind: 'category', category: c },
          selected: !suggested && value === c.id,
        })
      }
    }
    if (needle === '') {
      out.push({ key: 'none', value: { kind: 'none' }, selected: value === null })
      const back = screentime.categoryOf(suggestion)
      if (back && !suggested) {
        out.push({
          key: 'suggested',
          value: { kind: 'suggested', category: back },
          selected: false,
        })
      }
    }
    const exact = screentime.categories.some((c) => c.name.trim().toLowerCase() === needle)
    if (needle !== '' && !exact) {
      out.push({
        key: 'new',
        value: { kind: 'new', name: text.trim() },
        after: 'new',
        selected: false,
        disabled: busy,
      })
    }
    return out
  }

  function toggle() {
    if (disabled) return
    open = !open
  }

  function close() {
    open = false
  }

  function send(patch: LabelPatch) {
    close()
    void onchange(patch)
  }

  /** The next colour the palette offers: the first nobody uses yet. */
  function nextColor(): string {
    const used = new Set(screentime.categories.map((c) => c.color.toLowerCase()))
    return (
      CATEGORY_COLORS.find((c) => !used.has(c.toLowerCase())) ??
      CATEGORY_COLORS[screentime.categories.length % Math.max(1, CATEGORY_COLORS.length)] ??
      ''
    )
  }

  async function create(name: string) {
    if (busy) return
    busy = true
    const made = await screentime.createCategory(name, nextColor())
    busy = false
    if (made) send({ category: made.id, uncategorized: false })
  }

  function pick(option: Option) {
    if (option.kind === 'category') send({ category: option.category.id, uncategorized: false })
    else if (option.kind === 'none') send({ category: null, uncategorized: true })
    else if (option.kind === 'suggested') send({ category: null, uncategorized: false })
    else void create(option.name)
  }
</script>

<div class="host" class:right={align === 'right'}>
  <button
    class="{uid} chip"
    class:suggested={suggested && !!current}
    {disabled}
    aria-haspopup="listbox"
    aria-expanded={open}
    aria-label="Category of {itemName}: {current?.name ?? 'uncategorised'}{suggested && current
      ? ' (suggested)'
      : ''}"
    title={suggested && current ? `Suggested: ${current.name}` : undefined}
    onclick={toggle}
  >
    {#if current}
      <span class="dot" style:background={screentime.colorOf(current.id)}></span>
      <span class="name">{current.name}</span>
    {:else}
      <span class="dot empty"></span>
      <span class="name none">Uncategorised</span>
    {/if}
  </button>

  <!-- On a phone the list is a sheet over the screen, and back puts it away. -->
  <Popover {open} onclose={close} within=".{uid}" scrim="quiet">
    <SearchList
      id={uid}
      {options}
      onpick={pick}
      onclose={close}
      placeholder="Find or make a category"
      label="Find or make a category"
      listLabel="Categories"
    >
      {#snippet row(option: Option)}
        {#if option.kind === 'category'}
          <span class="dot" style:background={screentime.colorOf(option.category.id)}></span>
          <span class="name">{option.category.name}</span>
          {#if value === option.category.id}<Icon name="tick" size={13} />{/if}
        {:else if option.kind === 'none'}
          <span class="dot empty"></span>
          <span class="name">Uncategorised</span>
          {#if value === null}<Icon name="tick" size={13} />{/if}
        {:else if option.kind === 'suggested'}
          <Icon name="refresh" size={13} />
          <span class="name">Back to the suggestion, {option.category.name}</span>
        {:else}
          <Icon name="plus" size={13} />
          <span class="name">New category “{option.name}”</span>
        {/if}
      {/snippet}
      {#snippet none()}
        <p class="empty">No categories yet. Type a name to make one.</p>
      {/snippet}
    </SearchList>
  </Popover>
</div>

<style>
  .host {
    position: relative;
    min-width: 0;
  }

  /* A quiet pill: the category reads as a word with its swatch until the
     pointer is on it. */
  .chip {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    max-width: 100%;
    height: 24px;
    padding: 0 var(--sp-2);
    border-radius: var(--radius-pill);
    background: var(--bg-sunken);
    color: var(--fg-muted);
    font-size: var(--text-xs);
    font-weight: 550;
    transition: background var(--fast) var(--ease);
  }
  .chip:hover:not(:disabled),
  .chip[aria-expanded='true'] {
    background: var(--bg-active);
    color: var(--fg);
  }
  .chip:disabled {
    opacity: 0.45;
  }
  /* A suggestion, not a choice: the same chip, in a lighter voice. */
  .chip.suggested {
    background: none;
    border: 1px dashed var(--border-strong);
    color: var(--fg-subtle);
  }

  .name {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .name.none {
    color: var(--fg-faint);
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
  .host :global(.pop) {
    width: 250px;
  }
  .host.right :global(.pop) {
    left: auto;
    right: 0;
  }

  .host :global(.rows) {
    max-height: 280px;
  }

  .host :global(.row .name) {
    flex: 1;
  }

  .empty {
    margin: 0;
    padding: var(--sp-3) var(--sp-2);
    font-size: var(--text-sm);
    color: var(--fg-faint);
  }

  /* ── A phone ────────────────────────────────────────────────────────
     The chip is a finger tall, and the list is a sheet under the status
     bar over a scrim -- a popover hung from a chip in the middle of a
     scrolling list was cut off by it and too small to choose from. */
  :global([data-phone]) .chip {
    height: 34px;
    padding: 0 var(--sp-3);
    font-size: var(--text-sm);
  }
  :global([data-phone]) .host :global(.pop),
  :global([data-phone]) .host.right :global(.pop) {
    position: fixed;
    z-index: 68;
    top: calc(var(--safe-top) + var(--sp-3));
    right: calc(var(--sp-3) + var(--safe-right));
    left: calc(var(--sp-3) + var(--safe-left));
    width: auto;
    max-height: calc(
      100dvh - var(--safe-top) - var(--sp-3) - var(--bottombar-h) - var(--safe-bottom) - var(--sp-3)
    );
  }
  :global(:root[data-phone][data-keyboard]) .host :global(.pop) {
    max-height: calc(100dvh - var(--safe-top) - var(--sp-6));
  }
  :global([data-phone]) .host :global(.search) {
    padding: 0 var(--sp-3);
  }
  :global([data-phone]) .host :global(.rows) {
    flex: 1 1 auto;
    min-height: 0;
    max-height: none;
  }
  :global([data-phone]) .host :global(.row) {
    min-height: 48px;
    gap: var(--sp-3);
    padding: 0 var(--sp-3);
    font-size: var(--text-base);
  }
</style>
