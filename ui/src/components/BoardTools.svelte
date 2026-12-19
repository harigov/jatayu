<script lang="ts">
  // "Add a card" and "Arrange" for a page of cards with no bar of its own to
  // put them in -- the mail home, the Feed's home. Quiet and to the right, so
  // it reads as a property of the page rather than as something on it.

  import type { Board } from '../lib/board.svelte'
  import Icon from './Icon.svelte'

  interface Props {
    board: Board
    /** Bound to `BoardGrid`'s `adding`. */
    adding?: boolean
  }

  let { board, adding = $bindable(false) }: Props = $props()
</script>

<div class="board-tools">
  <button class="btn btn-sm" onclick={() => (adding = true)}>
    <Icon name="plus" size={13} /> Add a card
  </button>
  <button
    class="btn btn-sm"
    class:on={board.editing}
    aria-pressed={board.editing}
    onclick={() => (board.editing = !board.editing)}
  >
    <Icon name="grip" size={13} />
    {board.editing ? 'Done' : 'Arrange'}
  </button>
</div>

<style>
  .board-tools {
    display: flex;
    justify-content: flex-end;
    gap: var(--sp-1);
    margin-bottom: var(--sp-3);
    color: var(--fg-subtle);
  }
  .board-tools .btn {
    color: var(--fg-subtle);
  }
  .board-tools .btn:hover,
  .board-tools .btn.on {
    color: var(--fg);
  }
  .board-tools .btn.on {
    background: var(--bg-active);
  }
</style>
