<script lang="ts">
  // Choosing documents from the files catalog: to attach to a library item
  // (several at once), or to make an item from (one). Only what the reader
  // can open is listed -- a PDF, an EPUB, Markdown, text or a web page -- or,
  // with `pictures`, only what a webview can draw, for a custom card. And
  // nothing outside the catalog is ever offered: a file has to be in the
  // files folder first (see `docs/plans/reading.md`).
  //
  // The list is the newest documents, and a name typed into the field
  // narrows it by asking the catalog rather than by filtering what is held,
  // so a document from long ago is one word away however much is in the
  // folder. It is keyboard-first like a palette: the field keeps focus, the
  // arrows move through the rows, Enter chooses, Escape leaves (`Sheet`).

  import { tick } from 'svelte'
  import { api } from '../../lib/api'
  import { formatName, isReadable, placeOf } from '../../lib/files/documents'
  import { formatSize } from '../../lib/files/files'
  import { focusOnMount } from '../../lib/ui/focus'
  import { quietly } from '../../lib/state.svelte'
  import { debounce } from '../../lib/store/debounce'
  import { latest } from '../../lib/store/latest'
  import type { FileEntry, FileId } from '../../lib/types'
  import Icon from '../ui/Icon.svelte'
  import FileThumb from './FileThumb.svelte'
  import Loading from '../ui/Loading.svelte'
  import Sheet from '../ui/Sheet.svelte'

  interface Props {
    title: string
    /** One line under the title, saying what choosing does. */
    note?: string
    /** Tick several and choose them together, or choose one by clicking it. */
    multiple?: boolean
    /** Pictures rather than documents. */
    pictures?: boolean
    /** What the confirming button says when several are ticked. */
    confirm?: string
    /** Files already on the item: left out, so nothing is offered twice. */
    taken?: FileId[]
    onchoose: (files: FileEntry[]) => void
    onclose: () => void
  }
  let {
    title,
    note = '',
    multiple = false,
    pictures = false,
    confirm = 'Choose',
    taken = [],
    onchoose,
    onclose,
  }: Props = $props()

  const uid = $props.id()
  /** What one is called, in what the list says of itself. */
  const thing = $derived(pictures ? 'picture' : 'document')
  /** Not a HEIC or a camera's raw file, which no webview draws: the types
   *  `jatayu_core::board::custom::DRAWN_TYPES` lets on a card. */
  const DRAWN = /^image\/(png|jpe?g|gif|webp|avif|bmp|svg\+xml)$/i

  /** The most the catalog is asked for at once: more than a screenful, and
   *  fewer than would make typing a name slower than scrolling. */
  const LIMIT = 200
  /** How far back it looks for one that can be chosen, before saying so. */
  const MOST = 2000

  let query = $state('')
  let rows = $state.raw<FileEntry[]>([])
  /** How many more the catalog has than were asked for. */
  let more = $state(0)
  let loading = $state(true)
  let failed = $state(false)
  let cursor = $state(0)
  let ticked = $state<FileId[]>([])
  let list = $state<HTMLElement | null>(null)

  const shown = $derived(rows.filter((f) => !taken.includes(f.id)))
  const chosen = $derived(shown.filter((f) => ticked.includes(f.id)))

  const generation = latest()
  async function load(text: string) {
    const token = generation.next()
    loading = true
    try {
      // Documents and the unclassified, not pictures or films: an EPUB or a
      // Markdown file is as likely to be catalogued as "other" as "document",
      // and `isReadable` has the last word.
      let found: FileEntry[] = []
      let read = 0
      let total = 0
      // Pages of it until there is something to choose: a phone's photos are a
      // long run of pictures that cannot be drawn.
      do {
        const page = await api.listFiles({
          kinds: pictures ? ['image'] : ['document', 'other'],
          status: 'present',
          text: text.trim() || null,
          sort: 'when',
          descending: true,
          limit: LIMIT,
          offset: read,
        })
        if (!generation.isCurrent(token)) return
        found = page.files.filter((f) => (pictures ? DRAWN.test(f.mime) : isReadable(f)))
        read += page.files.length
        total = page.files.length > 0 ? page.total : read
      } while (found.length === 0 && read < total && read < MOST)
      rows = found
      more = Math.max(0, total - read)
      failed = false
      cursor = 0
    } catch (e) {
      if (!generation.isCurrent(token)) return
      rows = []
      failed = true
      await quietly(e)
    } finally {
      if (generation.isCurrent(token)) loading = false
    }
  }

  const later = debounce((text: string) => void load(text), 160)
  void load('')

  function typed(text: string) {
    query = text
    later.call(text)
  }

  function toggle(file: FileEntry) {
    const id = file.id
    ticked = ticked.includes(id) ? ticked.filter((t) => t !== id) : [...ticked, id]
  }

  function pick(file: FileEntry) {
    if (multiple) toggle(file)
    else onchoose([file])
  }

  /** Enter: the ticked files, or -- when none are -- the one under the
   *  cursor, so a single file is two keys from the field. */
  function submit() {
    if (multiple && chosen.length > 0) onchoose(chosen)
    else {
      const file = shown[cursor]
      if (file) onchoose([file])
    }
  }

  async function move(by: number) {
    if (shown.length === 0) return
    cursor = Math.min(shown.length - 1, Math.max(0, cursor + by))
    await tick()
    list?.querySelector(`[data-at="${cursor}"]`)?.scrollIntoView({ block: 'nearest' })
  }

  /** The arrows, wherever in the dialog the keyboard is. */
  function onarrows(e: KeyboardEvent) {
    if (e.key !== 'ArrowDown' && e.key !== 'ArrowUp') return
    e.preventDefault()
    void move(e.key === 'ArrowDown' ? 1 : -1)
  }

  /** Enter, only from the field: Enter on Cancel is a press of Cancel. Taken
   *  here, so that the sheet's Ctrl Enter does not choose a second time. */
  function onenter(e: KeyboardEvent) {
    if (e.key !== 'Enter') return
    e.preventDefault()
    submit()
  }
</script>

<svelte:window onkeydown={onarrows} />

<!-- Ctrl Enter chooses what is ticked, and nothing while nothing is. -->
<Sheet
  {title}
  size="medium"
  {onclose}
  onsubmit={() => {
    if (multiple && chosen.length > 0) onchoose(chosen)
  }}
>
  {#if note}<p class="hint">{note}</p>{/if}

  <input
    class="field"
    type="search"
    role="combobox"
    aria-expanded="true"
    aria-controls="{uid}-list"
    aria-activedescendant={shown[cursor] ? `${uid}-row-${cursor}` : undefined}
    aria-label="Find a {thing}"
    placeholder="Find a {thing} by name"
    autocomplete="off"
    spellcheck="false"
    value={query}
    use:focusOnMount
    oninput={(e) => typed(e.currentTarget.value)}
    onkeydown={onenter}
  />

  <div
    class="list scroll"
    id="{uid}-list"
    role="listbox"
    aria-multiselectable={multiple}
    bind:this={list}
  >
    {#each shown as file, i (file.id)}
      {@const on = ticked.includes(file.id)}
      <button
        id="{uid}-row-{i}"
        class="list-row row"
        class:sel={cursor === i}
        role="option"
        aria-selected={multiple ? on : cursor === i}
        data-at={i}
        tabindex="-1"
        onmousemove={() => (cursor = i)}
        onclick={() => pick(file)}
      >
        {#if multiple}
          <span class="tick" class:on aria-hidden="true">
            {#if on}<Icon name="tick" size={12} weight={2.2} />{/if}
          </span>
        {:else}
          <span class="kind" class:pictures aria-hidden="true">
            {#if pictures}<FileThumb {file} size={36} />{:else}<Icon name="file" size={16} />{/if}
          </span>
        {/if}
        <span class="text">
          <span class="name">{file.name}</span>
          <span class="where">{placeOf(file) || 'Files folder'}</span>
        </span>
        <span class="facts">
          {[formatName(file), formatSize(file.size)].filter(Boolean).join(' · ')}
        </span>
      </button>
    {/each}
    {#if loading && shown.length === 0}
      <Loading label="Looking…" />
    {:else if failed}
      <p class="status err">Couldn’t list your {thing}s. Try again.</p>
    {:else if shown.length === 0}
      <p class="status">
        {#if more > 0}
          None of the newest can be used here. Type a name to find an older one.
        {:else if query.trim()}
          No {thing} is named like “{query.trim()}”.
        {:else if pictures}
          No pictures a card can show yet. Add a JPEG, PNG, GIF, WebP or SVG to Files first.
        {:else}
          No documents yet. Add a PDF, EPUB or text file to Files first.
        {/if}
      </p>
    {:else if more > 0}
      <p class="status">Showing the newest. Type a name to find an older one.</p>
    {/if}
  </div>

  {#snippet footer()}
    {#if multiple && chosen.length > 0}
      <span class="count">{chosen.length} selected</span>
    {/if}
    <span class="spacer"></span>
    <button class="btn" onclick={onclose}>Cancel</button>
    {#if multiple}
      <button class="btn btn-primary" disabled={chosen.length === 0} onclick={submit}>
        {confirm}
      </button>
    {/if}
  {/snippet}
</Sheet>

<style>
  .hint + .field {
    margin-top: var(--sp-3);
  }

  .list {
    display: flex;
    flex-direction: column;
    gap: 1px;
    max-height: min(46vh, 380px);
    margin: var(--sp-2) calc(var(--sp-2) * -1) 0;
    padding: 2px 0;
  }
  .row {
    display: flex;
    align-items: center;
    gap: var(--sp-3);
    padding: var(--sp-2) var(--sp-3);
    flex: none;
  }
  .kind {
    flex: none;
    display: grid;
    place-items: center;
    width: 18px;
    color: var(--fg-faint);
  }
  .kind.pictures {
    width: 36px;
  }
  .tick {
    flex: none;
    display: grid;
    place-items: center;
    width: 18px;
    height: 18px;
    border: 1.5px solid var(--border-strong);
    border-radius: 5px;
    color: var(--fg-on-accent);
  }
  .tick.on {
    border-color: var(--accent);
    background: var(--accent);
  }
  .text {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 1px;
  }
  .name,
  .where {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .name {
    font-size: var(--text-base);
    font-weight: 500;
    color: var(--fg);
  }
  .where {
    font-size: var(--text-xs);
    color: var(--fg-subtle);
  }
  .facts {
    flex: none;
    font-size: var(--text-xs);
    color: var(--fg-subtle);
    font-variant-numeric: tabular-nums;
  }
  .status {
    margin: 0;
    padding: var(--sp-3);
    font-size: var(--text-sm);
    line-height: var(--leading-normal);
    color: var(--fg-subtle);
  }
  .status.err {
    color: var(--danger);
  }
  .count {
    font-size: var(--text-sm);
    color: var(--fg-subtle);
  }

  /* ── A phone ──────────────────────────────────────────────────────────
     Rows a finger can aim at, with what sizes them left for the inspector to
     say. */
  :global([data-phone]) .list {
    max-height: min(46dvh, 380px);
  }
  :global([data-phone]) .row {
    min-height: 52px;
  }
  :global([data-phone]) .facts {
    display: none;
  }
  :global([data-phone]) .tick {
    width: 22px;
    height: 22px;
  }
</style>
