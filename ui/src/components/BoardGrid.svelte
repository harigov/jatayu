<script lang="ts">
  // A page of cards in a six-column grid: the Overview's, and the pages the
  // apps have of their own. Draws each card in its `WidgetCard` frame with
  // `PanelBody` inside, and owns dragging, the catalogue dialog and choosing
  // where a picked card goes.
  //
  // CONTRACT STUB: filled in by the board agent (extracted from
  // `OverviewView`).

  import type { Snippet } from 'svelte'
  import type { Board } from '../lib/board.svelte'
  import type { Widget } from '../lib/dashboard'
  import PanelBody from './PanelBody.svelte'

  interface Props {
    board: Board
    /** Whether the catalogue dialog is open. Bindable, so a button in the
     *  page's own bar can open it. */
    adding?: boolean
    /**
     * Return false to leave a card out while the page is not being arranged
     * -- a panel with nothing to show today. Arranging draws every card.
     */
    visible?: (w: Widget) => boolean
    /** Drawn instead of the grid when the page has no cards. */
    empty?: Snippet
  }

  let { board, adding = $bindable(false), visible, empty }: Props = $props()

  const cards = $derived(
    board.editing || !visible ? board.shownWidgets : board.shownWidgets.filter(visible),
  )
</script>

{#if board.shownWidgets.length === 0 && empty}
  {@render empty()}
{:else}
  <div class="grid" data-board={board.id} data-adding={adding}>
    {#each cards as w (w.id)}
      <PanelBody widget={w} {board} />
    {/each}
  </div>
{/if}
