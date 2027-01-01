<script lang="ts">
  // The summary: how much screen time the range held, when, of what, and on
  // which apps, sites and devices -- as a page of cards somebody arranges
  // themselves, as the Overview is. The cards are `ScreenTimePanel`'s; the
  // page of them is `screentimeBoard`'s, kept in the vault.
  //
  // What the cards are about is the page's to say, not theirs: the range and
  // the devices are in the bar over it, and the category it is narrowed to is
  // the chip above them, which is also the way out of it wherever -- or
  // whether -- the category card is on the page.

  import { screentimeBoard } from '../../lib/boards/board.svelte'
  import { boards } from '../../lib/boards/boards.svelte'
  import type { Widget } from '../../lib/boards/dashboard'
  import { screenPanelHasContent } from '../../lib/screentime/screentime'
  import { screentime } from '../../lib/screentime/screentime.svelte'
  import { swipeBetween } from '../../lib/ui/swipe-between'
  import BoardGrid from '../boards/BoardGrid.svelte'
  import Icon from '../ui/Icon.svelte'
  import Loading from '../ui/Loading.svelte'

  // `ScreenTimeView` owns the "Add a card" button in its bar and opens the
  // catalogue through this.
  let { adding = $bindable(false) }: { adding?: boolean } = $props()

  const report = $derived(screentime.report)
  const filter = $derived(screentime.categoryOf(screentime.category))
</script>

<div class="summary scroll">
  <div
    class="page page-column"
    use:swipeBetween={{
      prev: () => screentime.step(-1),
      next: screentime.atPresent ? null : () => screentime.step(1),
      disabled: screentimeBoard.editing,
    }}
  >
    {#if !report}
      <Loading label="Loading the summary" centred />
    {:else}
      {#if filter && boards.ready}
        <div class="filtered">
          <span class="dot" style:background={screentime.colorOf(filter.id)}></span>
          <span>Only {filter.name}</span>
          <button
            class="clear"
            aria-label="Show every category"
            onclick={() => screentime.setCategory(null)}
          >
            <Icon name="close" size={12} />
          </button>
        </div>
      {/if}
      <BoardGrid
        board={screentimeBoard}
        bind:adding
        visible={(w: Widget) => screenPanelHasContent(w.type, report)}
      />
    {/if}
  </div>
</div>

<style>
  .summary {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
  }
  .page {
    gap: var(--sp-4);
  }

  /* The category the summary is narrowed to, and the way out of it. */
  .filtered {
    display: inline-flex;
    align-self: flex-start;
    align-items: center;
    gap: var(--sp-2);
    height: var(--ctl-sm);
    padding: 0 4px 0 var(--sp-3);
    border-radius: var(--radius-pill);
    background: var(--bg-hover);
    color: var(--fg);
    font-size: var(--text-sm);
    font-weight: 500;
  }
  .dot {
    flex: none;
    width: 8px;
    height: 8px;
    border-radius: 50%;
  }
  .clear {
    display: grid;
    place-items: center;
    width: 22px;
    height: 22px;
    border-radius: 50%;
    color: var(--fg-subtle);
  }
  .clear:hover {
    background: var(--bg-hover);
    color: var(--fg);
  }

  :global([data-phone]) .page {
    gap: var(--sp-3);
  }
  :global([data-phone]) .clear {
    width: 36px;
    height: 36px;
  }
  :global([data-phone]) .filtered {
    height: 40px;
  }
</style>
