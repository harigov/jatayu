<script lang="ts">
  // One of Mail's own cards, drawn from Mail's store wherever it is placed:
  // on Mail's own page (`mailBoard`) or on the Overview. Which card is
  // `widget.type` -- one of the `WIDGETS` entries whose `panelHost` is
  // 'mail'. `board.section` is null on the Overview.
  //
  // CONTRACT STUB: filled in by the Mail agent.

  import type { Board } from '../lib/board.svelte'
  import { specOf, type Widget } from '../lib/dashboard'

  const { widget, board }: { widget: Widget; board: Board } = $props()
</script>

<p class="quiet" data-board={board.id}>{specOf(widget.type).label}</p>
