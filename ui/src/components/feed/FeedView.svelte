<script lang="ts">
  // The Feed app's panes: the list of stories and the one being read, beside
  // the sidebar -- the shape Mail has, and for the same reason. What it
  // follows is in `FeedNav`; this is what is read.
  //
  // Until there is something followed there is nothing to list, so the whole
  // pane says how to start instead of showing an empty column beside an empty
  // page.
  //
  // Which list is in the column follows the sidebar. A source, a folder and
  // All -- narrowed to one kind of feed when a chip is on -- are stories,
  // newest first: `StoryList`. Recommended is stories too, but chosen and
  // ordered by the Feed: the same two panes, with its own column. Up Next is
  // not a list of stories at all -- it is episodes, files and articles in the
  // order they will be taken in -- so it is a page of its own, whole width,
  // with nothing to read beside it. So is History, what was read, heard and
  // watched, by day: a record, not a list to read down, and its rows open a
  // story in its own source's list. In progress is the same kind of page: what
  // was started and not finished, wherever it lives, each with Resume.

  import { feed } from '../../lib/feed/feed.svelte'
  import { inProgress } from '../../lib/feed/inprogress.svelte'
  import { closesOnBack, phone } from '../../lib/phone/phone.svelte'
  import { upnext } from '../../lib/feed/upnext.svelte'
  import AddSource from './AddSource.svelte'
  import EmptyState from '../ui/EmptyState.svelte'
  import FeedHome from './FeedHome.svelte'
  import HistoryView from './HistoryView.svelte'
  import InProgressView from './InProgressView.svelte'
  import PodcastDirectory from './PodcastDirectory.svelte'
  import RecommendedView from './RecommendedView.svelte'
  import StoryList from './StoryList.svelte'
  import StoryView from './StoryView.svelte'
  import UpNextView from './UpNextView.svelte'

  // Loaded when the view appears rather than when the store is imported, so a
  // vault whose owner never opens this app never reads a source. `start` is
  // idempotent, so coming back refreshes instead of blanking the list.
  //
  // `ready` is the view's own: the store's lists are empty before they are
  // loaded as well as after, and "you follow nothing" for the length of one
  // read is a flash of the wrong sentence.
  let ready = $state(false)
  void feed.start().finally(() => (ready = true))
  // Up Next's count is in the sidebar, which is there before any page is.
  void upnext.load()
  // The sidebar's In progress count, which is there before any page is.
  void inProgress.load()
  // Background work -- transcripts, articles, audio -- is looked at once, so
  // a row that is being transcribed says so the first time it is drawn.
  void upnext.ensureWork()

  const empty = $derived(ready && feed.sources.length === 0)
  const story = $derived(feed.story)
  const scope = $derived(feed.scope.kind)

  // ── On a phone ───────────────────────────────────────────────────────
  //
  // The list is home, and a story opened from it is a page over it, with a
  // way back (in the top bar, from `StoryView`) and Android's back
  // button to the same end. Judged by the story rather than by a flag set
  // where a row is pressed, since a story is also opened from History, from
  // Recommended and by the assistant. The list stays where it is underneath,
  // scrolled to the same row.
  //
  // The Feed's home -- its page of cards -- is a page over the list too,
  // opened from the title's menu, as Mail's is. Choosing a list, in the
  // sidebar or from one of its cards, puts that list in front.
  let phoneHome = $state(false)
  // Beside a pointer it is what the pane shows with no story open, unless the
  // window is too narrow to hold both: then the list has it until asked.
  const WIDE = 960
  let windowWidth = $state(window.innerWidth)
  let homeAsked = $state(false)
  $effect(() => {
    void feed.scope
    phoneHome = false
    homeAsked = false
  })
  const wide = $derived(windowWidth >= WIDE)
  const beside = $derived(!phone.on && (story !== null || wide || homeAsked))
  function showHome() {
    if (phone.on) phoneHome = true
    else homeAsked = true
  }
  const homeOver = $derived(phone.on && phoneHome && story === null)
  const layered = $derived(phone.on && (story !== null || phoneHome))
  // The home stays open under a story opened from one of its cards, so back
  // goes to it and then to the list.
  closesOnBack(
    () => phone.on && phoneHome,
    () => (phoneHome = false),
  )
  closesOnBack(
    () => phone.on && story !== null,
    () => feed.close(),
  )

  let followingHackerNews = $state(false)

  /** The front page in one press: the commonest first thing to follow, and it needs no address. */
  async function followHackerNews() {
    if (followingHackerNews) return
    followingHackerNews = true
    await feed.addSource({ type: 'hackerNews', list: 'front', minPoints: 0 })
    followingHackerNews = false
  }
</script>

<svelte:window bind:innerWidth={windowWidth} />

{#if scope === 'upnext'}
  <!-- Whether or not anything is followed: files and library items queue too. -->
  <UpNextView />
{:else if scope === 'history'}
  <!-- Whether or not anything is followed: files and library items are taken in too. -->
  <HistoryView />
{:else if scope === 'inprogress'}
  <!-- Whether or not anything is followed: documents and shelves are partway through too. -->
  <InProgressView />
{:else if empty}
  <main class="main">
    <EmptyState lead="Nothing followed yet.">
      {#snippet note()}
        News, blogs, podcasts and newsletters in one place, readable offline. Follow your first one.
      {/snippet}
      {#snippet action()}
        <div class="actions">
          <button class="btn btn-primary" onclick={() => feed.openAdd()}>Follow something</button>
          <button class="btn" onclick={() => feed.openDirectory('podcasts')}>
            Browse podcasts
          </button>
          <button
            class="btn"
            disabled={followingHackerNews}
            onclick={() => void followHackerNews()}
          >
            Follow Hacker News
          </button>
        </div>
      {/snippet}
    </EmptyState>
  </main>
{:else}
  {#if scope === 'recommended'}
    <RecommendedView under={layered} alone={!phone.on && !beside} onhome={showHome} />
  {:else}
    <StoryList under={layered} alone={!phone.on && !beside} onhome={showHome} />
  {/if}
  <!-- A phone has no room beside the list: a pane only for what is open over it. -->
  {#if beside || (phone.on && (story || homeOver))}
    <main class="main" class:layered>
      {#if story}
        <StoryView {story} />
      {:else}
        <FeedHome
          onback={phone.on ? () => (phoneHome = false) : undefined}
          onclose={!phone.on && !wide ? () => (homeAsked = false) : undefined}
        />
      {/if}
    </main>
  {/if}
{/if}

{#if feed.adding}
  <AddSource />
{/if}

{#if feed.directoryOpen}
  <PodcastDirectory />
{/if}

<style>
  .main {
    /* As tall as the stage by a stated height, not stretched: see
       `.shell-stage` in app.css. */
    height: 100%;
    flex: 1;
    /* Never crushed to nothing by the list column beside it growing:
       `PaneResizer`'s own `max` stops short of most window widths, but a
       narrow window plus a list dragged wide should still leave a reading
       pane rather than squeeze it to a sliver. */
    min-width: 300px;
    display: flex;
    flex-direction: column;
  }

  .actions {
    display: flex;
    flex-wrap: wrap;
    justify-content: center;
    gap: var(--sp-2);
  }

  /* ── On a phone ──────────────────────────────────────────────────────── */

  /* A story or the home is a page over the list, filling the open app
     (`.panes`, which holds nothing else on a phone), not a column beside it. */
  :global([data-phone]) .main {
    min-width: 0;
  }
  :global([data-phone]) .main.layered {
    position: absolute;
    inset: 0;
    z-index: 3;
    height: auto;
    background: var(--stage);
  }
</style>
