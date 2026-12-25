<script lang="ts">
  // "Add a card" and "Arrange" for a page of cards with no bar of its own to
  // put them in -- the mail home, the Feed's home: the same ⋯ as the bar over
  // every other page of cards has (`lib/boards/boardbar.ts`), quiet and to the
  // right. On a phone they are in the top bar's, as on those pages.

  import type { Board } from '../../lib/boards/board.svelte'
  import { boardActions } from '../../lib/boards/boardbar'
  import { phone } from '../../lib/phone/phone.svelte'
  import { menu } from '../../lib/ui/menu.svelte'
  import { asMenuItem } from '../../lib/ui/topbar'
  import { alsoInTopBar } from '../../lib/ui/topbar.svelte'
  import IconButton from '../ui/IconButton.svelte'

  interface Props {
    board: Board
    /** Bound to `BoardGrid`'s `adding`. */
    adding?: boolean
  }

  let { board, adding = $bindable(false) }: Props = $props()

  const actions = $derived(boardActions(board, () => (adding = true)))

  alsoInTopBar(() => (phone.on ? actions : []))
</script>

{#if !phone.on}
  <div class="board-tools">
    {#if board.editing}
      <!-- The ⋯ is away while arranging, and these pages have no other way
           to add a card that can be seen. -->
      <button class="btn btn-sm btn-outline" onclick={() => (adding = true)}>Add a card</button>
      <button class="btn btn-sm btn-outline" onclick={() => (board.editing = false)}>Done</button>
    {:else}
      <IconButton
        icon="more"
        label="More"
        menu
        data-menu-trigger
        onclick={(e: MouseEvent) =>
          menu.at
            ? menu.close()
            : menu.show(
                e,
                actions.map((a) => asMenuItem(a)),
              )}
      />
    {/if}
  </div>
{/if}

<style>
  .board-tools {
    display: flex;
    justify-content: flex-end;
    gap: var(--sp-1);
    margin-bottom: var(--sp-3);
  }
</style>
