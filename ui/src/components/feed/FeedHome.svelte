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
  import { phone } from '../../lib/phone/phone.svelte'
  import IconButton from '../ui/IconButton.svelte'
  import PaneHeader from '../ui/PaneHeader.svelte'

  const {
    onback,
    onclose,
  }: {
    onback?: () => void
    /** Where the overview was asked for beside the list, the way to put it away. */
    onclose?: () => void
  } = $props()

  // A phone's way back to the list, in its top bar.
  inTopBar(() =>
    onback
      ? {
          title: 'Overview',
          back: { label: scopeTitle(feed.scope, feed.sources, feed.kind), run: onback },
        }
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

<div class="feed-home column-page">
  {#if !phone.on}
    <PaneHeader title="Overview">
      <div class="tools">
        <BoardTools board={feedBoard} bind:adding />
        {#if onclose}<IconButton icon="close" label="Close the overview" onclick={onclose} />{/if}
      </div>
    </PaneHeader>
  {/if}
  <div class="scroll">
    <div class="page-column">
      <!-- A phone's are rows of its top bar's ⋯. -->
      {#if phone.on}<BoardTools board={feedBoard} bind:adding />{/if}
      <BoardGrid board={feedBoard} bind:adding />
    </div>
  </div>
</div>

<style>
  .feed-home {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    background: var(--bg);
  }
  .tools {
    display: flex;
    align-items: center;
    gap: var(--sp-1);
    margin-left: auto;
  }
  .tools :global(.board-tools) {
    margin: 0;
  }
  .scroll {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
  }
</style>
