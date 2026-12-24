<script lang="ts">
  // The categories time is sorted into: their names, colours and order.
  //
  // The order is the order everything else draws them in -- the stack of
  // every column on the summary, bottom first, and the lists of the
  // category picker -- so it is set here with plain up and down buttons
  // rather than by dragging, which a keyboard can do too.
  //
  // Colours come from the palette (`CATEGORY_COLORS`) and nowhere else: a
  // category's colour is its identity on every chart, and a free colour
  // picker is how two categories end up the same orange. Deleting one asks
  // first; what was in it goes back to uncategorised, or to a suggestion.

  import { CATEGORY_COLORS } from '../../lib/screentime/screentime'
  import { screentime } from '../../lib/screentime/screentime.svelte'
  import { plural } from '../../lib/format'
  import { closesOnBack, phone } from '../../lib/phone/phone.svelte'
  import type { ScreenCategory, ScreenCategoryId } from '../../lib/types'
  import EmptyState from '../ui/EmptyState.svelte'
  import Icon from '../ui/Icon.svelte'
  import IconButton from '../ui/IconButton.svelte'
  import Popover from '../ui/Popover.svelte'

  const categories = $derived([...screentime.categories].sort((a, b) => a.sortOrder - b.sortOrder))

  /** How many apps and sites count under each category, as the Apps pane
   *  files them: the person's label, else the collector's suggestion. */
  const usage = $derived.by(() => {
    const n = new Map<string, number>()
    for (const r of screentime.apps) {
      const l = r.label
      if (l?.uncategorized) continue
      const id = l?.category ?? r.suggested
      if (id) n.set(id, (n.get(id) ?? 0) + 1)
    }
    return n
  })

  /** A prefix unique to this instance, so `dismissable` knows a palette's own swatch. */
  const uidBase = `stc-${Math.random().toString(36).slice(2, 9)}`

  /** Whose palette is open. */
  let choosing = $state<ScreenCategoryId | null>(null)
  // On a phone the colours are a sheet over the screen, and back puts it away.
  closesOnBack(
    () => phone.on && choosing !== null,
    () => (choosing = null),
  )
  let newName = $state('')
  let adding = $state(false)

  function save(c: ScreenCategory, patch: Partial<ScreenCategory>) {
    void screentime.saveCategory({ ...$state.snapshot(c), ...patch })
  }

  function rename(c: ScreenCategory, input: HTMLInputElement) {
    const next = input.value.trim()
    if (next === '' || next === c.name) {
      input.value = c.name
      return
    }
    save(c, { name: next })
  }

  function nameKeys(c: ScreenCategory, e: KeyboardEvent) {
    const input = e.currentTarget as HTMLInputElement
    if (e.key === 'Enter') {
      e.preventDefault()
      input.blur()
    } else if (e.key === 'Escape') {
      e.preventDefault()
      e.stopPropagation()
      input.value = c.name
      input.blur()
    }
  }

  function pickColor(c: ScreenCategory, color: string) {
    choosing = null
    if (color !== c.color) save(c, { color })
  }

  /** The first colour nobody uses yet, else the next round the palette. */
  function nextColor(): string {
    const used = new Set(screentime.categories.map((c) => c.color.toLowerCase()))
    return (
      CATEGORY_COLORS.find((c) => !used.has(c.toLowerCase())) ??
      CATEGORY_COLORS[screentime.categories.length % Math.max(1, CATEGORY_COLORS.length)] ??
      ''
    )
  }

  async function add() {
    const name = newName.trim()
    if (!name || adding) return
    adding = true
    const made = await screentime.createCategory(name, nextColor())
    adding = false
    if (made) newName = ''
  }
</script>

<div class="cats scroll">
  <div class="page">
    <p class="lead">
      Each app and site counts under one category. The order here is the order the charts stack them
      in, first at the bottom.
    </p>

    {#if categories.length === 0}
      <EmptyState lead="No categories yet." centred={false}>
        {#snippet note()}Make one below.{/snippet}
      </EmptyState>
    {:else}
      <ol class="rows">
        {#each categories as c, i (c.id)}
          {@const uid = `${uidBase}-${i}`}
          <li class="row">
            <div class="swatch-host">
              <button
                class="swatch {uid}"
                style:background-color={screentime.colorOf(c.id)}
                aria-haspopup="true"
                aria-expanded={choosing === c.id}
                aria-label="Colour of {c.name}"
                title="Change the colour"
                onclick={() => (choosing = choosing === c.id ? null : c.id)}
              ></button>
              <Popover
                open={choosing === c.id}
                onclose={() => (choosing = null)}
                within=".{uid}"
                scrim="quiet"
                back={false}
                class="palette"
                role="group"
                aria-label="Colours"
              >
                {#each CATEGORY_COLORS as color, n (color)}
                  <button
                    class="chip"
                    class:on={color.toLowerCase() === c.color.toLowerCase()}
                    style:background={color}
                    aria-label="Colour {n + 1}"
                    aria-pressed={color.toLowerCase() === c.color.toLowerCase()}
                    onclick={() => pickColor(c, color)}
                  ></button>
                {/each}
              </Popover>
            </div>

            <input
              class="name"
              value={c.name}
              aria-label="Name of the category {c.name}"
              spellcheck="false"
              autocomplete="off"
              onblur={(e) => rename(c, e.currentTarget)}
              onkeydown={(e) => nameKeys(c, e)}
            />

            <span class="uses">{plural(usage.get(c.id) ?? 0, 'app or site', 'apps and sites')}</span
            >

            <div class="tools">
              <IconButton
                icon="arrow-up"
                label="Move {c.name} up"
                size="small"
                disabled={i === 0}
                onclick={() => void screentime.moveCategory(c, -1)}
              />
              <IconButton
                icon="arrow-up"
                label="Move {c.name} down"
                size="small"
                class="down"
                disabled={i === categories.length - 1}
                onclick={() => void screentime.moveCategory(c, 1)}
              />
              <IconButton
                icon="trash"
                label="Delete {c.name}"
                size="small"
                danger
                onclick={() => screentime.deleteCategory(c)}
              />
            </div>
          </li>
        {/each}
      </ol>
    {/if}

    <form
      class="new"
      onsubmit={(e) => {
        e.preventDefault()
        void add()
      }}
    >
      <span class="swatch idle" style:background={nextColor() || 'var(--fg-faint)'}></span>
      <input
        class="name field-new"
        bind:value={newName}
        placeholder="New category"
        aria-label="New category"
        spellcheck="false"
        autocomplete="off"
      />
      <button class="btn btn-outline" type="submit" disabled={!newName.trim() || adding}>
        <Icon name="plus" size={14} /> Add
      </button>
    </form>
  </div>
</div>

<style>
  .cats {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
  }
  .page {
    max-width: 640px;
    margin: 0 auto;
    padding: var(--sp-2) var(--sp-6) var(--fab-clear);
    display: flex;
    flex-direction: column;
    gap: var(--sp-4);
  }

  .lead {
    margin: 0;
    font-size: var(--text-sm);
    line-height: var(--leading-normal);
    color: var(--fg-subtle);
  }

  .rows {
    margin: 0;
    padding: 0;
    list-style: none;
    border: 1px solid var(--border);
    border-radius: var(--radius-lg);
    background: var(--bg-raised);
  }
  .row {
    display: flex;
    align-items: center;
    gap: var(--sp-3);
    padding: var(--sp-2) var(--sp-3);
  }
  .row + .row {
    border-top: 1px solid var(--border);
  }

  .swatch-host {
    position: relative;
    flex: none;
  }
  .swatch {
    display: block;
    width: 16px;
    height: 16px;
    border-radius: 50%;
  }
  button.swatch:hover,
  button.swatch[aria-expanded='true'] {
    box-shadow:
      0 0 0 2px var(--bg),
      0 0 0 3px var(--border-strong);
  }
  .swatch.idle {
    flex: none;
    opacity: 0.5;
  }

  .swatch-host :global(.palette) {
    position: absolute;
    z-index: 40;
    top: calc(100% + 6px);
    left: -6px;
    display: grid;
    grid-template-columns: repeat(6, 22px);
    gap: 6px;
    padding: var(--sp-2);
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--float);
    box-shadow: var(--shadow-lg);
  }
  .chip {
    width: 22px;
    height: 22px;
    border-radius: 50%;
  }
  .chip.on,
  .chip:hover,
  .chip:focus-visible {
    box-shadow:
      0 0 0 2px var(--bg-raised),
      0 0 0 4px var(--fg-muted);
    outline: none;
  }

  .uses {
    flex: none;
    font-size: var(--text-xs);
    color: var(--fg-subtle);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }

  /* A field that reads as the name until it is clicked. */
  .name {
    flex: 1;
    min-width: 0;
    padding: 3px 6px;
    border: 1px solid transparent;
    border-radius: var(--radius-sm);
    background: none;
    color: var(--fg);
    font: inherit;
    font-size: var(--text-base);
    user-select: text;
  }
  .name:hover {
    border-color: var(--border);
  }
  .name:focus {
    outline: none;
    border-color: var(--accent);
    background: var(--bg-raised);
  }

  .tools {
    flex: none;
    display: flex;
    gap: 2px;
  }
  .tools :global(.down svg) {
    rotate: 180deg;
  }

  .new {
    display: flex;
    align-items: center;
    gap: var(--sp-3);
    padding: 0 var(--sp-3);
  }
  .field-new {
    border-color: var(--border);
    background: var(--bg-raised);
  }

  /* ── A phone ────────────────────────────────────────────────────────
     A row is the swatch, the name with how much it holds under it, and the
     three buttons: beside each other the count left no room for the name.
     The swatch is the dot it is on a desktop inside a finger's room, and the
     buttons are a finger's size; the colours
     are a sheet under the status bar over a scrim, six to a row at a size
     one can choose between, rather than a popover of 22 px squares. */
  :global([data-phone]) .row {
    display: grid;
    grid-template-columns: auto minmax(0, 1fr) auto;
    grid-template-areas:
      'swatch name tools'
      'swatch uses tools';
    column-gap: var(--sp-2);
    padding: var(--sp-1) var(--sp-2);
  }
  :global([data-phone]) .swatch-host {
    grid-area: swatch;
  }
  :global([data-phone]) .row .name {
    grid-area: name;
    width: 100%;
  }
  :global([data-phone]) .uses {
    grid-area: uses;
    padding-left: 7px;
    font-size: var(--text-sm);
  }
  :global([data-phone]) button.swatch {
    width: 40px;
    height: 40px;
    background-clip: content-box;
    border: 12px solid transparent;
  }
  :global([data-phone]) .tools {
    grid-area: tools;
    gap: 0;
  }
  :global([data-phone]) .tools :global(.icon-button) {
    width: 40px;
    height: 40px;
  }
  :global([data-phone]) .new {
    padding: 0;
    flex-wrap: wrap;
  }
  :global([data-phone]) .new .name {
    flex: 1 1 8em;
    min-height: 44px;
  }
  :global([data-phone]) .swatch-host :global(.palette) {
    position: fixed;
    z-index: 68;
    top: calc(var(--safe-top) + var(--sp-4));
    right: auto;
    left: 50%;
    translate: -50% 0;
    grid-template-columns: repeat(6, 40px);
    gap: var(--sp-2);
    padding: var(--sp-3);
  }
  :global([data-phone]) .chip {
    width: 40px;
    height: 40px;
  }
</style>
