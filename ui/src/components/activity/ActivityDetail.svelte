<script lang="ts">
  // One row of the record, opened in the column beside the list, or over it on
  // a phone: what happened, what is for the person to do, each thing done with
  // Open and Undo, and where they were told.

  import { onMount } from 'svelte'
  import { APPS, APP_ORDER } from '../../lib/apps'
  import {
    partName,
    quietText,
    recordPlace,
    rowTime,
    timeline,
    undoState,
    who,
  } from '../../lib/activity/activity'
  import { assistant } from '../../lib/assistant/assistant.svelte'
  import { friendlyDate, timeOfDay } from '../../lib/format'
  import {
    deliveryLine,
    destinationOf,
    mayEscalate,
    needsYou,
    sourceName,
  } from '../../lib/notices/notices'
  import { notices } from '../../lib/notices/notices.svelte'
  import { calls } from '../../lib/phone/calls.svelte'
  import { closesOnBack, phone } from '../../lib/phone/phone.svelte'
  import { openedBy } from '../../lib/shell/open-address'
  import { openRecord } from '../../lib/shell/open-record'
  import { app } from '../../lib/state.svelte'
  import { isoDate } from '../../lib/time'
  import type { ActionPaneSpec } from '../../lib/ui/action-pane'
  import { inTopBar } from '../../lib/ui/topbar.svelte'
  import type { ActivityRow, ActivityPart, Notice } from '../../lib/types'
  import NoticesRow from '../settings/parts/NoticesRow.svelte'
  import DetailShell from '../ui/DetailShell.svelte'
  import Loading from '../ui/Loading.svelte'

  let {
    row,
    notice,
    missing,
    onclose,
    onchanged,
  }: {
    /** `null` while it is being read, or when it is not kept. */
    row: ActivityRow | null
    /** The notice the row is, while the log still has it. */
    notice: Notice | undefined
    /** It was asked for and is not kept. */
    missing: boolean
    onclose: () => void
    /** Something here was undone, so the list is behind. */
    onchanged: () => void
  } = $props()

  const appNames = Object.fromEntries(APP_ORDER.map((s) => [s, APPS[s].label]))

  const when = $derived(row ? `${friendlyDate(isoDate(new Date(row.at)))}, ${rowTime(row)}` : '')
  const by = $derived(row ? who(row, sourceName(row.source ?? '', notices.sources)) : '')
  const failed = $derived(row?.outcome === 'failed')
  /** Still waiting for an answer, which is given right here -- or unseen and
   *  still being carried to them, which the row's "Got it" stops. */
  const asking = $derived(
    !!notice && (needsYou(notice) || (!notice.seen && mayEscalate(notice, notices.settings))),
  )

  const parts = $derived(row && row.kind !== 'use' ? (row.parts ?? []) : [])
  const stretch = $derived(row?.kind === 'use' ? timeline(row.parts ?? []) : [])
  const told = $derived([...(row?.told ?? [])].sort((a, b) => a.at.localeCompare(b.at)))

  /** Where Open goes: not to an app that is turned off. */
  const destination = $derived.by(() => {
    if (!row?.opens) return null
    const address = destinationOf({ opens: row.opens })
    const named = address ? openedBy(address, location.origin)?.app : undefined
    const section = APP_ORDER.find((s) => s === named)
    return section && !app.canShow(section) ? null : address
  })

  const spec = $derived<ActionPaneSpec | null>(
    row && {
      back: phone.on ? undefined : { label: 'Close', run: onclose },
      main: destination
        ? {
            id: 'open',
            label: 'Open',
            icon: 'share',
            word: 'Open',
            run: () => calls.openAddress(destination),
          }
        : null,
      actions: [
        row.conversation
          ? {
              id: 'chat',
              label: 'Open chat',
              icon: 'chat',
              run: () => calls.openAddress(`/?conversation=${row.conversation}`),
            }
          : null,
      ],
    },
  )

  function placeOf(part: ActivityPart) {
    const place = recordPlace(part.record)
    return place && app.canShow(place.section) ? place : null
  }

  let errors = $state<Record<string, string>>({})
  let busy = $state<string | null>(null)

  async function undo(change: string) {
    busy = change
    delete errors[change]
    const refused = await assistant.undoChange(change)
    busy = null
    if (refused) errors[change] = refused
    else onchanged()
  }

  inTopBar(() => ({ title: when, back: { label: 'Activity', run: onclose } }))

  // Opened at a row, the page and this would lay their ways back down in the
  // one frame, this one first, so it waits a turn: back closes the row, and
  // the next back the page.
  let armed = $state(false)
  onMount(() => {
    const t = setTimeout(() => (armed = true))
    return () => clearTimeout(t)
  })
  closesOnBack(
    () => phone.on && armed,
    () => onclose(),
  )
</script>

<aside class="detail" aria-label="What happened">
  <DetailShell {spec} label="Actions for this">
    <div class="body scroll">
      {#if !row}
        {#if notice}
          <ul class="notice"><NoticesRow {notice} recent focused /></ul>
        {:else if missing}
          <p class="quiet" role="status">That isn’t kept any more.</p>
        {:else}
          <Loading />
        {/if}
      {:else}
        <header>
          {#if !phone.on}<p class="quiet">{when}</p>{/if}
          <h2>{row.text}</h2>
          {#if by || row.why}
            <p class="quiet">{[by, row.why].filter(Boolean).join(' · ')}</p>
          {/if}
          {#if row.detail && !failed}<p class="said">{row.detail}</p>{/if}
          {#if failed}<p class="failed">Failed</p>{/if}
        </header>

        {#if asking || failed || row.asks}
          <section>
            <h3 class="eyebrow">For you to do</h3>
            {#if failed}
              <p class="said">{row.detail || 'Open it to see what went wrong.'}</p>
            {/if}
            {#if asking && notice}
              <ul class="notice"><NoticesRow {notice} /></ul>
            {:else if row.answer}
              <p class="said">You answered “{row.answer}”.</p>
            {:else if row.asks && !failed}
              <p class="said">Nothing to answer any more.</p>
            {/if}
          </section>
        {/if}

        {#if stretch.length > 0}
          <section>
            <h3 class="eyebrow">Minute by minute</h3>
            <ul class="list">
              {#each stretch as item (item.id)}
                {#if item.type === 'screens'}
                  {#each item.spans as span, i (i)}
                    <li class="minute">
                      <span class="time">
                        {timeOfDay(new Date(span.at))}{span.until
                          ? ` – ${timeOfDay(new Date(span.until))}`
                          : ''}
                      </span>
                      <span>{partName(span, appNames)}</span>
                    </li>
                  {/each}
                {:else if item.type === 'quiet'}
                  <li class="quiet gap">{quietText(item.minutes)}</li>
                {:else if item.type === 'done'}
                  {@const place = placeOf(item.part)}
                  <li class="minute">
                    <span class="time">{timeOfDay(new Date(item.part.at))}</span>
                    <span>{partName(item.part, appNames)}</span>
                    {#if place}
                      <button
                        class="btn btn-sm btn-outline"
                        aria-label={'Open: ' + partName(item.part, appNames)}
                        onclick={() => void openRecord(place.section, place.item)}
                      >
                        Open
                      </button>
                    {/if}
                  </li>
                {/if}
              {/each}
            </ul>
          </section>
        {/if}

        {#if parts.length > 0}
          <section>
            <h3 class="eyebrow">What was done</h3>
            <ul class="list">
              {#each parts as part, i (i)}
                {@const place = placeOf(part)}
                {@const state = undoState(part, assistant.changes)}
                <li class="part">
                  <span class="words" class:undone={state === 'undone'}>
                    {partName(part, appNames)}
                  </span>
                  {#if place}
                    <button
                      class="btn btn-sm btn-outline"
                      aria-label={'Open: ' + partName(part, appNames)}
                      onclick={() => void openRecord(place.section, place.item)}
                    >
                      Open
                    </button>
                  {/if}
                  {#if state === 'undo' && part.change}
                    <button
                      class="btn btn-sm btn-outline"
                      disabled={busy === part.change}
                      aria-label={'Undo: ' + partName(part, appNames)}
                      onclick={() => void undo(part.change!)}
                    >
                      Undo
                    </button>
                  {:else if state === 'undone'}
                    <span class="quiet">Undone</span>
                  {:else if state === 'gone'}
                    <span class="quiet">Can’t be undone after 30 days</span>
                  {/if}
                  {#if part.change && errors[part.change]}
                    <span class="failed" role="alert">{errors[part.change]}</span>
                  {/if}
                </li>
              {/each}
            </ul>
            {#if row.more}<p class="quiet">And {row.more} more.</p>{/if}
          </section>
        {/if}

        {#if told.length > 0}
          <section>
            <h3 class="eyebrow">Where you were told</h3>
            <ul class="list">
              {#each told as t, i (i)}
                <li>{deliveryLine({ deliveries: [t] } as Notice)}</li>
              {/each}
            </ul>
          </section>
        {/if}
      {/if}
    </div>
  </DetailShell>
</aside>

<style>
  .detail {
    width: var(--detail-w);
    height: 100%;
    flex: none;
    display: flex;
    flex-direction: column;
    min-height: 0;
    background: var(--bg-panel);
    border-left: 1px solid var(--border);
  }
  .body {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    gap: var(--sp-5);
    padding: var(--sp-2) var(--sp-4) var(--sp-8);
    overflow-wrap: anywhere;
  }
  header,
  section {
    display: grid;
    gap: var(--sp-2);
  }
  h2,
  h3,
  p {
    margin: 0;
  }
  h2 {
    font-size: var(--text-lg);
    line-height: var(--leading-snug);
  }
  .said {
    line-height: var(--leading-normal);
    white-space: pre-line;
    user-select: text;
  }
  .quiet {
    color: var(--fg-subtle);
    font-size: var(--text-sm);
  }
  .gap {
    font-style: italic;
  }
  .failed {
    color: var(--danger);
    font-size: var(--text-sm);
  }
  .notice,
  .list {
    display: grid;
    gap: var(--sp-2);
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .part {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--sp-2);
    min-height: var(--ctl);
  }
  .words {
    flex: 1 1 12rem;
    min-width: 0;
  }
  .words.undone {
    color: var(--fg-subtle);
    text-decoration: line-through;
  }
  .minute {
    display: grid;
    grid-template-columns: 9.5rem 1fr auto;
    align-items: baseline;
    gap: var(--sp-2);
  }
  .time {
    color: var(--fg-subtle);
    font-size: var(--text-sm);
    font-variant-numeric: tabular-nums;
  }
  :global([data-phone]) .detail {
    position: absolute;
    inset: 0;
    z-index: 3;
    width: auto;
    border-left: 0;
    background: var(--stage);
  }
  :global([data-phone]) .body {
    padding-bottom: var(--fab-clear);
  }
  :global([data-phone]) .btn {
    min-height: 44px;
  }
</style>
