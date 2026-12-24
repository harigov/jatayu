<script lang="ts">
  // Everything a page could show, as a dialog opened from its Add
  // button, filed under what each card is about.
  //
  // It used to be the Overview's half of the sidebar: a permanent column
  // listing the whole catalogue, spent on every visit on a list somebody
  // reads when rearranging and otherwise never. A dialog costs nothing when
  // it is closed, and when it is open it has the room to lay the catalogue
  // out as tiles rather than a column of rows, each one saying what it
  // answers and how wide it arrives.
  //
  // Picking a tile does not add it. It hands the choice back to the page,
  // which then asks where on the page it goes -- see `placing` in
  // `OverviewView`.

  import { APPS, type Section } from '../../lib/apps'
  import {
    GROUPS,
    SIZE_LABELS,
    WIDGET_TYPES,
    offeredOn,
    specOf,
    type Widget,
    type WidgetType,
  } from '../../lib/boards/dashboard'
  import { widgetShown } from '../../lib/overview/overview.svelte'
  import Icon from '../ui/Icon.svelte'
  import Sheet from '../ui/Sheet.svelte'

  const {
    section,
    widgets,
    onpick,
    onclose,
  }: {
    /** Whose cards to offer: an app's page offers that app's, the Overview
     *  (`null`) every app's. */
    section: Section | null
    /** What is on the page now, for the counts. */
    widgets: Widget[]
    onpick: (type: WidgetType) => void
    onclose: () => void
  } = $props()

  const title = $derived(section === null ? 'Add to the Overview' : `Add to ${APPS[section].label}`)

  /** How many of each type are already on the page, so a tile can say so. */
  const counts = $derived.by(() => {
    const out = new Map<WidgetType, number>()
    for (const w of widgets) out.set(w.type, (out.get(w.type) ?? 0) + 1)
    return out
  })

  /**
   * Whether this device can draw the card at all. A card for an app the
   * backend does not keep would only ever say it is not available, so it is
   * left out of the catalogue rather than offered and then apologised for.
   * The brief is the one card whose app (the assistant) is not what it needs:
   * it needs routines.
   */
  function offered(type: WidgetType): boolean {
    return offeredOn(type, section) && widgetShown(type)
  }

  const byGroup = $derived(
    GROUPS.map((group) => ({
      group,
      types: WIDGET_TYPES.filter((t) => specOf(t).group === group && offered(t)),
    })).filter((g) => g.types.length > 0),
  )
</script>

<Sheet {title} size="large" {onclose}>
  <p class="lead">
    Pick a card, then choose where on the page it goes. The page is the same on all your devices.
  </p>
  <div class="groups">
    {#each byGroup as section (section.group)}
      <section>
        <h3 class="eyebrow">{section.group}</h3>
        <div class="tiles">
          {#each section.types as type (type)}
            {@const spec = specOf(type)}
            {@const on = counts.get(type) ?? 0}
            <button class="tile" onclick={() => onpick(type)}>
              <span class="top">
                <span class="icon"><Icon name={spec.icon} size={15} /></span>
                <span class="name">{spec.label}</span>
              </span>
              <span class="note">{spec.note}</span>
              <span class="meta">
                <span class="size">{SIZE_LABELS[spec.size]}</span>
                {#if on > 0}
                  <!-- A count rather than a tick that disables the tile: two
                       heatmaps of two habits is the ordinary case. -->
                  <span class="count">{on} on the page</span>
                {/if}
              </span>
            </button>
          {/each}
        </div>
      </section>
    {/each}
  </div>
</Sheet>

<style>
  .lead {
    margin: 0;
    color: var(--fg-subtle);
    font-size: var(--text-sm);
  }
  h3 {
    margin: var(--sp-4) 0 var(--sp-2);
  }

  .tiles {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(220px, 1fr));
    gap: var(--sp-2);
  }

  .tile {
    display: flex;
    flex-direction: column;
    gap: var(--sp-1);
    padding: var(--sp-3);
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--bg);
    text-align: left;
    transition:
      border-color var(--fast) var(--ease),
      background var(--fast) var(--ease);
  }
  .tile:hover,
  .tile:focus-visible {
    border-color: var(--accent);
    background: var(--bg-hover);
  }

  .top {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
  }
  .icon {
    display: grid;
    flex: none;
    place-items: center;
    color: var(--fg-faint);
  }
  .name {
    font-size: var(--text-base);
    font-weight: 600;
    color: var(--fg);
  }
  .note {
    flex: 1;
    color: var(--fg-subtle);
    font-size: var(--text-sm);
    line-height: var(--leading-snug);
  }
  .meta {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    margin-top: var(--sp-1);
    color: var(--fg-faint);
    font-size: var(--text-xs);
  }
  .count {
    padding: 0 6px;
    border-radius: var(--radius-pill);
    background: var(--bg-active);
    color: var(--fg-muted);
    font-weight: 600;
  }

  /* A phone: one tile to a row. */
  :global([data-phone]) .tiles {
    grid-template-columns: minmax(0, 1fr);
  }
  /* Every card is the width of the page there, so the width it arrives at
     says nothing. */
  :global([data-phone]) .meta .size {
    display: none;
  }
</style>
