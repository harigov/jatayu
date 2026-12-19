<script lang="ts">
  // One of Health's own cards, drawn from Health's store wherever it is placed:
  // on Health's own page (`healthBoard`) or on the Overview. Which card is
  // `widget.type` -- one of the `WIDGETS` entries whose `panelHost` is
  // 'health'. `board.section` is null on the Overview.
  //
  // CONTRACT STUB: filled in by the Health agent.

  import type { Board } from '../lib/board.svelte'
  import { specOf, type Widget } from '../lib/dashboard'

  const { widget, board }: { widget: Widget; board: Board } = $props()
</script>

<p class="quiet" data-board={board.id}>{specOf(widget.type).label}</p>
