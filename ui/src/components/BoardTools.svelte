<script lang="ts">
  // "Add a card" and "Arrange" for a page of cards with no bar of its own to
  // put them in -- the mail home, the Feed's home.
  //
  // CONTRACT STUB: filled in by the board agent.

  import type { Board } from '../lib/board.svelte'

  interface Props {
    board: Board
    /** Bound to `BoardGrid`'s `adding`. */
    adding?: boolean
  }

  let { board, adding = $bindable(false) }: Props = $props()
</script>

<div class="board-tools">
  <button class="btn btn-sm" onclick={() => (adding = true)}>Add a card</button>
  <button class="btn btn-sm" onclick={() => (board.editing = !board.editing)}>
    {board.editing ? 'Done' : 'Arrange'}
  </button>
</div>
