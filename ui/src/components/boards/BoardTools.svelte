<script lang="ts">
  // "Add a card" and "Arrange" for a page of cards with no bar of its own to
  // put them in -- the mail home, the Feed's home. The same two buttons as the
  // bar over every other page of cards (`lib/boards/boardbar.ts`), quiet and to
  // the right; on a phone they are in the top bar, as on those pages.

  import type { Board } from '../../lib/boards/board.svelte'
  import { boardActions } from '../../lib/boards/boardbar'
  import { phone } from '../../lib/phone/phone.svelte'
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
    {#each actions as action (action.id)}
      <IconButton icon={action.icon} label={action.label} on={action.on} onclick={action.run} />
    {/each}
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
