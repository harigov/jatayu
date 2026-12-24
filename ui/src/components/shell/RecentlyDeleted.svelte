<script lang="ts">
  // Recently deleted: what was deleted lately and can still be put back, each
  // with what went with it, when it went and when it goes for good.
  //
  // One component for every place that shows it. An app's own entry (Notes,
  // Tasks, Journal, Library) opens it as a sheet filtered to the kinds that
  // app makes; Settings shows everything as a page, and is the one place
  // that can empty the lot. All of them read the one list in `trash`, so a
  // thing put back from a sheet is gone from the page without a reload.
  //
  // Putting a thing back writes it under its old id, so anything that was
  // pointing at it finds it again; the app that owns it is told to read
  // itself again, since the backend's own announcement of the restore is a
  // `trash` change and a window never reloads for its own writes.

  import { onMount } from 'svelte'
  import { api } from '../../lib/api'
  import { plural } from '../../lib/format'
  import { RELOAD, RELOADS } from '../../lib/live.svelte'
  import { notify } from '../../lib/ui/notify.svelte'
  import {
    KIND_LABELS,
    deletedAgo,
    goesForGood,
    trash as store,
  } from '../../lib/shell/trash.svelte'
  import type { ChangeKind, TrashKind, TrashSummary } from '../../lib/types'
  import ConfirmDialog from '../ui/ConfirmDialog.svelte'
  import EmptyState from '../ui/EmptyState.svelte'
  import Loading from '../ui/Loading.svelte'
  import Sheet from '../ui/Sheet.svelte'

  interface Props {
    /** Only these kinds; everything when absent. */
    kinds?: readonly TrashKind[]
    /** The heading over the list. */
    title?: string
    /** Drawn as a dialog over the app rather than filling a page. */
    sheet?: boolean
    onclose?: () => void
  }

  const { kinds, title = 'Recently deleted', sheet = false, onclose }: Props = $props()

  /** How long the vault keeps a deleted thing; 0 is until it is deleted by hand. */
  let keptDays = $state<number | null>(null)

  onMount(() => {
    void store.load()
    api
      .filesStatus()
      .then((s) => (keptDays = s.settings.trashDays))
      .catch(() => {})
  })

  const kept = $derived(
    keptDays === null
      ? ''
      : keptDays === 0
        ? ' Items stay here until you delete them.'
        : ` Anything left here is deleted after ${plural(keptDays, 'day')}.`,
  )

  /** Emptying is the whole list's, so only the Settings page, which shows it all, offers it. */
  const canEmpty = $derived(!kinds && !sheet)

  const shown = $derived(kinds ? store.items.filter((t) => kinds.includes(t.kind)) : store.items)

  /** The change kind that reloads what a kind of record belongs to. */
  function changeKindOf(kind: TrashKind): ChangeKind | null {
    const name: string = kind === 'lab' ? 'labResult' : kind === 'writingAssist' ? 'note' : kind
    return Object.hasOwn(RELOADS, name) ? (name as ChangeKind) : null
  }

  /** Read again the app a restored record belongs to. */
  function reloadFor(kind: TrashKind) {
    const changed = changeKindOf(kind)
    const target = changed ? RELOADS[changed] : null
    if (target) void Promise.resolve(RELOAD[target]()).catch(() => {})
  }

  let pendingDelete = $state<TrashSummary | null>(null)
  let pendingEmpty = $state(false)
  /** Rows whose restore or delete is under way, so a double press does nothing. */
  let busy = $state(new Set<string>())

  async function restore(t: TrashSummary) {
    if (busy.has(t.id)) return
    busy = new Set(busy).add(t.id)
    const restored = await store.restore(t.id)
    busy.delete(t.id)
    busy = new Set(busy)
    if (!restored) return
    reloadFor(t.kind)
    notify.success(`Restored ${t.title || KIND_LABELS[t.kind].toLowerCase()}`)
  }

  async function removeForGood() {
    const t = pendingDelete
    pendingDelete = null
    if (!t) return
    await store.remove(t.id)
  }

  async function emptyAll() {
    pendingEmpty = false
    const n = await store.empty()
    if (n !== null) notify.success(`Deleted ${plural(n, 'item')} forever`)
  }
</script>

{#snippet body()}
  <div class="panel" class:in-sheet={sheet}>
    <header class="head">
      <div class="pane-titles">
        <!-- Settings draws the page's own title above this. -->
        {#if kinds && !sheet}<h2 class="pane-title">{title}</h2>{/if}
        <span class="pane-sub">
          {#if store.loaded}
            {shown.length === 0 ? 'Nothing deleted' : plural(shown.length, 'item')}
          {:else}
            &nbsp;
          {/if}
        </span>
      </div>
      {#if canEmpty && shown.length > 0}
        <button class="btn btn-ghost-danger btn-outline" onclick={() => (pendingEmpty = true)}>
          Empty
        </button>
      {/if}
    </header>
    <p class="hint">Restore puts an item back as it was.{kept}</p>

    {#if !store.loaded}
      <Loading />
    {:else if shown.length === 0}
      <EmptyState
        lead="Anything you delete waits here, in case you want it back."
        centred={false}
      />
    {:else}
      <ul class="set-card set-list rows">
        {#each shown as t (t.id)}
          {@const gone = goesForGood(t.purgeAt)}
          <li class="row">
            <div class="what">
              <span class="name">{t.title || KIND_LABELS[t.kind]}</span>
              <span class="kind">{KIND_LABELS[t.kind]}</span>
              {#if t.detail}<span class="detail">{t.detail}</span>{/if}
              <span class="when">
                {deletedAgo(t.deletedAt)}{#if gone}&ensp;·&ensp;{gone}{/if}
              </span>
            </div>
            <div class="acts">
              <button
                class="btn btn-outline btn-sm"
                disabled={busy.has(t.id)}
                onclick={() => void restore(t)}
              >
                Restore
              </button>
              <button
                class="btn btn-sm"
                disabled={busy.has(t.id)}
                onclick={() => (pendingDelete = t)}
              >
                Delete forever
              </button>
            </div>
          </li>
        {/each}
      </ul>
    {/if}
  </div>
{/snippet}

{#if sheet}
  <Sheet {title} size="medium" onclose={() => onclose?.()}>
    {@render body()}
  </Sheet>
{:else}
  {@render body()}
{/if}

{#if pendingDelete}
  <ConfirmDialog
    title={'Delete “' + (pendingDelete.title || KIND_LABELS[pendingDelete.kind]) + '” forever?'}
    detail="You can’t get it back."
    confirmLabel="Delete forever"
    onconfirm={() => void removeForGood()}
    oncancel={() => (pendingDelete = null)}
  />
{/if}

{#if pendingEmpty}
  <ConfirmDialog
    title={`Delete ${plural(store.items.length, 'item')} forever?`}
    detail="This empties Recently deleted. You can’t undo it."
    confirmLabel="Delete all"
    onconfirm={() => void emptyAll()}
    oncancel={() => (pendingEmpty = false)}
  />
{/if}

<style>
  .panel {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    min-width: 0;
  }

  /* In a dialog: a row's buttons go under what it names, where both do not
     fit beside. */
  .in-sheet .rows > .row {
    flex-wrap: wrap;
  }
  .in-sheet .acts {
    margin-left: auto;
  }

  .head {
    display: flex;
    flex-wrap: wrap;
    justify-content: space-between;
    align-items: flex-start;
    gap: var(--sp-4);
  }

  .row {
    gap: var(--sp-4);
  }

  .what {
    display: grid;
    flex: 1;
    gap: 2px;
    min-width: 0;
  }

  .name {
    font-weight: 500;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .kind,
  .detail,
  .when {
    color: var(--fg-subtle);
    font-size: var(--text-xs);
  }

  .when {
    color: var(--fg-subtle);
    font-variant-numeric: tabular-nums;
  }

  .acts {
    display: flex;
    gap: var(--sp-2);
    flex-shrink: 0;
  }

  :global([data-phone]) .rows > .row {
    flex-direction: column;
    align-items: stretch;
  }
</style>
