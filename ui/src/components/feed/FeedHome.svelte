<script lang="ts">
  // The Feed's home: what the reading pane shows while no story is open -- a
  // page of cards (how much is unread, what was read this fortnight, where
  // the pile is) arranged the way the Overview's is. The cards are
  // `FeedPanel`'s; this is the page they sit on. On a phone it is a page over
  // the list instead, and `onback` is the way back to it.

  import { onMount } from 'svelte'
  import { feedBoard } from '../../lib/boards/board.svelte'
  import { scopeTitle } from '../../lib/feed/feed'
  import { feed } from '../../lib/feed/feed.svelte'
  import { feedHome } from '../../lib/feed/feedhome.svelte'
  import { inProgress } from '../../lib/feed/inprogress.svelte'
  import { inTopBar } from '../../lib/ui/topbar.svelte'
  import { upnext } from '../../lib/feed/upnext.svelte'
  import BoardGrid from '../boards/BoardGrid.svelte'
  import BoardTools from '../boards/BoardTools.svelte'

  const { onback }: { onback?: () => void } = $props()

  // A phone's way back to the list, in its top bar.
  inTopBar(() =>
    onback
      ? { back: { label: scopeTitle(feed.scope, feed.sources, feed.kind), run: onback } }
      : null,
  )

  let adding = $state(false)

  let ready = $state(false)
  onMount(() => {
    ready = true
  })

  // Load once on arrival, then reload quietly as the Feed underneath moves --
  // a story read, a source refreshed, something queued or finished -- a
  // moment after it settles, without a spinner over a page that has figures.
  let primed = false
  $effect(() => {
    if (!ready) return
    void feed.unreadTotal
    void upnext.items.length
    void inProgress.items.length
    void upnext.history.length
    if (!primed) {
      primed = true
      void feedHome.refresh({ quiet: true })
      return
    }
    feedHome.refreshSoon()
  })
</script>

<div class="feed-home scroll">
  <div class="page">
    <BoardTools board={feedBoard} bind:adding />
    <BoardGrid board={feedBoard} bind:adding />
  </div>
</div>

<style>
  .feed-home {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    background: var(--bg);
  }
  .page {
    max-width: var(--page-w);
    margin: 0 auto;
    padding: var(--sp-3) var(--sp-6) var(--fab-clear);
    display: flex;
    flex-direction: column;
    gap: var(--sp-4);
  }
  :global([data-phone]) .page {
    padding: var(--sp-3) var(--sp-3) var(--fab-clear);
  }
</style>
