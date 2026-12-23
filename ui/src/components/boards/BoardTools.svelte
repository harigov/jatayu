<script lang="ts">
  // "Add a card" and "Arrange" for a page of cards with no bar of its own to
  // put them in -- the mail home, the Feed's home. The same two icons, with
  // the same names, as the bar over every other page of cards
  // (`lib/boards/boardbar.ts`), quiet and to the right.

  import type { Board } from '../../lib/boards/board.svelte'
  import IconButton from '../ui/IconButton.svelte'

  interface Props {
    board: Board
    /** Bound to `BoardGrid`'s `adding`. */
    adding?: boolean
  }

  let { board, adding = $bindable(false) }: Props = $props()
</script>

<div class="board-tools">
  <IconButton icon="plus" label="Add a card" onclick={() => (adding = true)} />
  <IconButton
    icon="grip"
    label={board.editing ? 'Done arranging' : 'Arrange this page'}
    on={board.editing}
    onclick={() => (board.editing = !board.editing)}
  />
</div>

<style>
  .board-tools {
    display: flex;
    justify-content: flex-end;
    gap: var(--sp-1);
    margin-bottom: var(--sp-3);
  }
</style>
