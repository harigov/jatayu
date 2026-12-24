<script lang="ts">
  // History: what was read, heard and watched, newest first, by day.
  //
  // A page of its own, whole width, as Up Next is -- it is a record to look
  // back over and not a list to read down, so there is no pane beside it. A
  // record carries its own title, source and address and outlives the story,
  // the file or the library item it was about, so each row is drawn from the
  // record alone and only asks the vault for the thing when it is opened.
  //
  // What a row can do: open the thing where it lives (a story in its own
  // source's list, a document in the reader, a recording or a film in Files, a
  // book in the Library); read the words the Feed kept from it, when it kept
  // any; and forget it. Forgetting is the one thing here that cannot be taken
  // back -- how far somebody got is gone with it, and the assistant no longer
  // knows they took it in -- so it asks first, as every destructive act does.
  //
  // The bar's search narrows what is loaded, by title, source and address. The
  // page is read in pages of a hundred; the next is a button at the foot.

  import { onMount } from 'svelte'
  import { feed } from '../../lib/feed/feed.svelte'
  import {
    filterHistory,
    groupHistory,
    historyMark,
    historyModeWord,
    historyProgress,
  } from '../../lib/feed/feed'
  import { files } from '../../lib/files/files.svelte'
  import { plural, timeOfDay } from '../../lib/format'
  import { library } from '../../lib/library/library.svelte'
  import { openExternal } from '../../lib/shell/open-external'
  import { app } from '../../lib/state.svelte'
  import type { Consumption } from '../../lib/types'
  import { pullToRefresh } from '../../lib/ui/pull-refresh'
  import { upnext } from '../../lib/feed/upnext.svelte'
  import { phone } from '../../lib/phone/phone.svelte'
  import { inTopBar } from '../../lib/ui/topbar.svelte'
  import ConfirmDialog from '../ui/ConfirmDialog.svelte'
  import EmptyState from '../ui/EmptyState.svelte'
  import Icon from '../ui/Icon.svelte'
  import IconButton from '../ui/IconButton.svelte'
  import Loading from '../ui/Loading.svelte'
  import PaneHeader from '../ui/PaneHeader.svelte'
  import MediaRow from './MediaRow.svelte'

  // While this page is on screen a `consumption` change reads it again; the
  // first read is the Feed's own, made when the sidebar selected it.
  onMount(() => {
    upnext.watchHistory(true)
    return () => upnext.watchHistory(false)
  })

  const query = $derived(feed.query.trim())
  const records = $derived(filterHistory(upnext.history, query))
  const days = $derived(groupHistory(records))
  const sub = $derived.by(() => {
    if (records.length === 0) return ''
    const count = plural(records.length, 'item')
    return query ? `${count} match` : count
  })

  // ── What each row says ────────────────────────────────────────────────

  function titleOf(record: Consumption): string {
    return record.title.trim() || 'Untitled'
  }

  /** The time of day it was last touched; empty for a record with no usable time. */
  function when(record: Consumption): string {
    const at = new Date(record.lastAt)
    return Number.isNaN(at.getTime()) ? '' : timeOfDay(at)
  }

  /** What was done, for a label and a tooltip: "Listened to", "Read", "Watched". */
  function word(record: Consumption): string {
    return historyModeWord(record.mode)
  }

  // ── Doing things ──────────────────────────────────────────────────────

  /**
   * Said under the page when a story could not be opened: its source was
   * unfollowed or it aged out, and the record is all that is left of it. The
   * address, when the record has one, is offered and not followed -- the page
   * it names is somebody's website, and opening it is a choice.
   */
  let gone = $state<{ text: string; url: string } | null>(null)

  /** Open the thing a record is about, where it lives. */
  async function open(record: Consumption) {
    gone = null
    const what = record.what
    if (what.type === 'story') {
      if (await feed.openInSource(what.id)) return
      gone = { text: `“${titleOf(record)}” is no longer in the Feed.`, url: record.url }
    } else if (what.type === 'item') {
      if (await app.goTo('library')) await library.open(what.id)
    } else if (record.mode === 'read') {
      // A document is read where the assistant is, not in a viewer of its own.
      void files.read(what.id)
    } else if (await app.goTo('files')) {
      files.open(what.id)
    }
  }

  let pending = $state<Consumption | null>(null)

  function confirmForget() {
    const doomed = pending
    pending = null
    if (doomed) void upnext.forget(doomed.id)
  }

  // A phone's header is its top bar.
  inTopBar(() => ({ title: 'History', detail: sub }))
</script>

<main class="page" style:--tint={feed.accent}>
  <!-- A phone has these in its top bar: `inTopBar`, above. -->
  {#if !phone.on}
    <PaneHeader title="History" {sub} />
  {/if}

  {#if upnext.historyError}
    <p class="hint wait" role="alert">{upnext.historyError}</p>
  {:else if upnext.historyLoading && upnext.history.length === 0}
    <Loading label="Loading what you have read and heard" centred />
  {:else if upnext.history.length === 0}
    <EmptyState lead="Nothing has been read or heard yet.">
      {#snippet icon()}<Icon name="clock" size={30} weight={1.3} />{/snippet}
      {#snippet note()}
        The articles you read, the episodes you play and the films you watch are remembered here, by
        day, so you can find them again.
      {/snippet}
    </EmptyState>
  {:else if records.length === 0}
    <EmptyState lead={`Nothing matches “${query}”.`}>
      {#snippet note()}Try fewer words, or the name of the show or the site.{/snippet}
    </EmptyState>
  {:else}
    <div class="scroll body" use:pullToRefresh={{ refresh: () => upnext.loadHistory(true) }}>
      <div class="days">
        {#each days as day (day.day || day.label)}
          <section class="day" aria-label={day.label}>
            <h2 class="eyebrow day-head">{day.label}</h2>
            <ul class="records">
              {#each day.items as record (record.id)}
                {@const progress = historyProgress(record)}
                {@const at = when(record)}
                {@const kept = record.textFile}
                <MediaRow
                  icon={historyMark(record)}
                  kind={word(record)}
                  title={titleOf(record)}
                  tip="Open it"
                  onopen={() => void open(record)}
                >
                  {#snippet under()}
                    <div class="meta">
                      {#if record.source.trim()}
                        <span>{record.source.trim()}</span>
                        <span class="dotsep" aria-hidden="true">·</span>
                      {/if}
                      <span class:finished={progress.finished}>{progress.label}</span>
                      {#if at}
                        <span class="dotsep" aria-hidden="true">·</span>
                        <span>{at}</span>
                      {/if}
                    </div>
                    {#if !progress.finished && progress.fraction > 0}
                      <div
                        class="bar"
                        role="progressbar"
                        aria-label="How far {word(record).toLowerCase()} it"
                        aria-valuemin="0"
                        aria-valuemax="100"
                        aria-valuenow={Math.round(progress.fraction * 100)}
                      >
                        <span style:width="{progress.fraction * 100}%"></span>
                      </div>
                    {/if}
                  {/snippet}
                  {#snippet controls()}
                    {#if kept}
                      <IconButton
                        icon="file"
                        label="Read the words kept from “{titleOf(record)}”"
                        size={phone.on ? 'medium' : 'small'}
                        onclick={() => void files.read(kept)}
                      />
                    {/if}
                    <IconButton
                      icon="trash"
                      label="Forget “{titleOf(record)}”"
                      size={phone.on ? 'medium' : 'small'}
                      danger
                      onclick={() => (pending = record)}
                    />
                  {/snippet}
                </MediaRow>
              {/each}
            </ul>
          </section>
        {/each}

        {#if upnext.historyMore}
          <!-- Not an end-of-list cue: a page is a hundred records, and a button
               says there is more as a scroll that never reaches it cannot. -->
          <button
            class="load-more"
            disabled={upnext.historyLoading}
            onclick={() => void upnext.loadMoreHistory()}
          >
            {upnext.historyLoading ? 'Loading…' : 'Load more'}
          </button>
        {/if}
      </div>
    </div>
  {/if}

  {#if gone}
    <p class="note" role="status">
      {gone.text}
      {#if gone.url}
        <button class="link" onclick={() => void openExternal(gone?.url ?? '')}>
          Open the original
        </button>
      {/if}
    </p>
  {/if}
</main>

{#if pending}
  <ConfirmDialog
    title={'Forget “' + titleOf(pending) + '”?'}
    detail="It is taken out of your history, with how far you got, and the assistant will not know you took it in. The story, the file and any words kept from it stay where they are."
    confirmLabel="Forget"
    onconfirm={confirmForget}
    oncancel={() => (pending = null)}
  />
{/if}

<style>
  .page {
    /* As tall as the stage by a stated height, not stretched: see
       `.shell-stage` in app.css. */
    height: 100%;
    flex: 1;
    min-width: 360px;
    display: flex;
    flex-direction: column;
  }
  .wait {
    padding: var(--sp-4) var(--sp-5);
    color: var(--fg-subtle);
    font-size: var(--text-sm);
  }

  /* The title stands over the rows, not at the far edge of a wide window. */
  .page > :global(.top) {
    box-sizing: border-box;
    width: 100%;
    max-width: 780px;
    margin: 0 auto;
  }

  .body {
    flex: 1;
    min-height: 0;
    padding: var(--sp-2) 0 var(--sp-6);
  }
  :global([data-phone]) .body {
    padding-bottom: var(--fab-clear);
  }
  /* A measure to read the record at: a title across a wide window is a long
     way from the buttons that belong to it. */
  .days {
    max-width: 780px;
    margin: 0 auto;
  }
  .day-head {
    margin: var(--sp-4) 0 var(--sp-1);
    padding: 0 var(--sp-4);
  }
  .records {
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .meta {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0 6px;
    font-size: var(--text-xs);
    color: var(--fg-subtle);
    font-variant-numeric: tabular-nums;
  }
  .dotsep {
    color: var(--fg-faint);
  }
  .meta .finished {
    color: var(--fg-subtle);
  }
  .bar {
    height: 4px;
    margin-top: 3px;
    max-width: 240px;
    border-radius: 2px;
    background: var(--border);
    overflow: hidden;
  }
  .bar > span {
    display: block;
    height: 100%;
    background: var(--app-feed);
  }

  .load-more {
    width: 100%;
    padding: var(--sp-3);
    text-align: center;
    color: var(--fg-muted);
    font-size: var(--text-sm);
  }
  .load-more:hover:not(:disabled) {
    background: var(--bg-hover);
  }

  .note {
    flex: none;
    margin: 0;
    padding: var(--sp-2) var(--sp-5);
    border-top: 1px solid var(--border);
    font-size: var(--text-xs);
    color: var(--fg-subtle);
  }
  .link {
    color: var(--accent);
    text-decoration: underline;
  }

  :global([data-phone]) .page {
    min-width: 0;
  }
  :global([data-phone]) .load-more {
    min-height: 48px;
  }
</style>
