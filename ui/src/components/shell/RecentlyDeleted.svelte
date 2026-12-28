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
  import type { MenuItem } from '../../lib/ui/menu'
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
  import SettingsSection from '../settings/SettingsSection.svelte'
  import ThingRow from '../settings/ThingRow.svelte'

  interface Props {
    /** Only these kinds; everything when absent. */
    kinds?: readonly TrashKind[]
    /** The heading of the sheet. */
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

  const hint = $derived(
    keptDays === null
      ? undefined
      : keptDays === 0
        ? 'Items stay here until you delete them.'
        : `Anything left here is deleted after ${plural(keptDays, 'day')}.`,
  )

  /** Emptying is the whole list's, so only the Settings page, which shows it all, offers it. */
  const canEmpty = $derived(!kinds && !sheet)

  const shown = $derived(kinds ? store.items.filter((t) => kinds.includes(t.kind)) : store.items)

  /** How many are waiting, then how long they wait. Nothing to count is said
   *  by the empty list. */
  const note = $derived(
    [store.loaded && shown.length > 0 ? `${plural(shown.length, 'item')}.` : '', hint]
      .filter(Boolean)
      .join(' ') || undefined,
  )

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

  /** A row's second line: what it was, what went with it, when, and how long is left. */
  function facts(t: TrashSummary): string {
    const gone = goesForGood(t.purgeAt)
    return [
      KIND_LABELS[t.kind],
      // "with 5 tasks" reads as a fact without its joining words.
      t.detail?.replace(/^(with its|and its|with) /, ''),
      deletedAgo(t.deletedAt).replace(/^D/, 'd'),
      gone?.replace(/^deleted forever/, 'gone'),
    ]
      .filter(Boolean)
      .join(' · ')
  }

  const rowMenu = (t: TrashSummary): MenuItem[] => [
    {
      label: 'Delete forever…',
      icon: 'trash',
      danger: true,
      disabled: busy.has(t.id),
      run: () => (pendingDelete = t),
    },
  ]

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

{#snippet list()}
  {#if !store.loaded}
    <Loading />
  {:else if shown.length === 0}
    <EmptyState lead="Anything you delete waits here, in case you want it back." centred={false} />
  {:else}
    <ul class="set-card set-list">
      {#each shown as t (t.id)}
        <ThingRow name={t.title || KIND_LABELS[t.kind]} hint={facts(t)} items={() => rowMenu(t)}>
          {#snippet control()}
            <button
              class="btn btn-outline btn-sm"
              disabled={busy.has(t.id)}
              onclick={() => void restore(t)}
            >
              Restore
            </button>
          {/snippet}
        </ThingRow>
      {/each}
    </ul>
  {/if}
{/snippet}

{#snippet emptyButton()}
  <button class="btn btn-outline btn-ghost-danger btn-sm" onclick={() => (pendingEmpty = true)}>
    Empty…
  </button>
{/snippet}

{#if sheet}
  <Sheet {title} size="medium" onclose={() => onclose?.()}>
    <div class="in-sheet">
      {#if note}<p class="set-note">{note}</p>{/if}
      {@render list()}
    </div>
  </Sheet>
{:else}
  <!-- Settings draws the page's own title and what it is for above this. -->
  <SettingsSection
    title="Deleted items"
    {note}
    aside={canEmpty && shown.length > 0 ? emptyButton : undefined}
    plain
  >
    {@render list()}
  </SettingsSection>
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
    detail="This empties Recently deleted. You can’t undo it. Their names stay in Activity."
    confirmLabel="Delete all"
    onconfirm={() => void emptyAll()}
    oncancel={() => (pendingEmpty = false)}
  />
{/if}

<style>
  /* The note sits above the card here, with no heading to pull up to. */
  .in-sheet > .set-note {
    margin-top: 0;
  }
</style>
