<!--
  Bringing cards in: a deck from Anki, a table, a pasted list, or a chapter of
  a book or file in Files that Jatayu reads into cards or cases. A deck is
  sent, looked at, and only then added.
-->
<script lang="ts">
  import { onDestroy, untrack } from 'svelte'
  import { api } from '../../lib/api'
  import { files } from '../../lib/files/files.svelte'
  import { humanBytes, plural } from '../../lib/format'
  import { phone } from '../../lib/phone/phone.svelte'
  import { practice } from '../../lib/practice/practice.svelte'
  import { DECK_PACE } from '../../lib/practice/practice'
  import { app, errorMessage, quietly } from '../../lib/state.svelte'
  import { debounce } from '../../lib/store/debounce'
  import { latest } from '../../lib/store/latest'
  import { notify } from '../../lib/ui/notify.svelte'
  import type {
    DocOutline,
    FileEntry,
    FileId,
    PracticeDeckChoice,
    PracticeDeckColumns,
    PracticeDeckPreview as Preview,
    PracticeDeckSource,
    PracticeImportMakes,
    PracticePace,
    PracticeTopicId,
  } from '../../lib/types'
  import FilePicker from '../files/FilePicker.svelte'
  import Loading from '../ui/Loading.svelte'
  import Meter from '../ui/Meter.svelte'
  import Segmented from '../ui/Segmented.svelte'
  import Sheet from '../ui/Sheet.svelte'
  import PracticeDeckPreview from './PracticeDeckPreview.svelte'
  import PracticePaceFields from './PracticePaceFields.svelte'

  let {
    topicId,
    fileId,
    onclose,
  }: {
    topicId: PracticeTopicId | null
    /** A document already chosen, from wherever this was asked for. */
    fileId: FileId | null
    onclose: () => void
  } = $props()

  practice.problem = null

  // The sheet is made again each time it is opened, so these are read once.
  // svelte-ignore state_referenced_locally
  let mode = $state<'deck' | 'document'>(fileId ? 'document' : 'deck')

  const id = $props.id()

  // ── A deck ───────────────────────────────────────────────────────────

  /** What is read with the chapter reader rather than as a deck. */
  const DOCUMENT = /\.(pdf|epub|docx|odt|rtf|html?|pptx|md|markdown)$/i

  let text = $state('')
  let over = $state(false)
  let picker = $state<HTMLInputElement | null>(null)
  /** How far a file has got on its way to the vault. */
  let sending = $state.raw<{ done: number; total: number } | null>(null)
  let source = $state.raw<PracticeDeckSource | null>(null)
  let preview = $state.raw<Preview | null>(null)
  /** A preview is on its way, or about to be asked for. */
  let asking = $state(false)
  /** The last one asked for did not come, so what is shown is not what was chosen. */
  let failed = $state(false)
  let name = $state('')
  let excluded = $state.raw<string[]>([])
  let columns = $state.raw<PracticeDeckColumns | null>(null)
  // svelte-ignore state_referenced_locally
  let where = $state<string>(topicId ?? '')
  let flip = $state(true)
  let pace = $state<PracticePace | null>(untrack(() => paceFor(topicId ?? '')))

  const existing = $derived(practice.topics.find((t) => t.id === where) ?? null)
  const noneTicked = $derived(excluded.length > 0 && excluded.length === preview?.decks.length)
  /** Still being added, here or from a sheet that was closed. */
  const adding = $derived(practice.adding)

  function paceFor(topic: string): PracticePace {
    return { ...(practice.topics.find((t) => t.id === topic)?.pace ?? DECK_PACE) }
  }

  function choice(): PracticeDeckChoice {
    const decks =
      preview && excluded.length
        ? preview.decks.map((d) => d.name).filter((d) => !excluded.includes(d))
        : []
    return { decks, columns: columns && { ...columns } }
  }

  /** Only the newest file and the newest preview may land. */
  const sent = latest()
  const asked = latest()
  let gone = false
  /** The deck is the store's to drop once it has been asked to add it. */
  let handedOn = false

  const later = debounce(() => void ask(), 300)

  function changed() {
    asked.next()
    asking = true
    later.call()
  }

  async function ask() {
    later.cancel()
    const token = asked.next()
    if (!source || noneTicked) {
      asking = false
      return
    }
    asking = true
    failed = false
    const found = await practice.previewDeck(source, choice(), where || null)
    if (!asked.isCurrent(token)) return
    asking = false
    if (found) {
      if (!preview) name = found.name
      preview = found
    } else if (preview) {
      failed = true
    } else {
      // Nothing to look at: the sentence is under the drop area.
      practice.dropDeck(source)
      source = null
    }
  }

  function reset() {
    sent.next()
    asked.next()
    later.cancel()
    practice.dropDeck(source)
    source = null
    preview = null
    sending = null
    asking = false
    failed = false
    excluded = []
    columns = null
    practice.problem = null
  }

  onDestroy(() => {
    gone = true
    later.cancel()
    if (!handedOn) practice.dropDeck(source)
  })

  const isJson = (start: string) => /^[{[]/.test(start.trimStart())

  /** The cards another program wrote, which are kept as they are. */
  async function bringJson(json: string) {
    asking = true
    const done = await practice.importText(json, topicId)
    asking = false
    if (done) onclose()
  }

  async function take(file: File | undefined) {
    if (!file || sending || asking) return
    practice.problem = null
    if (DOCUMENT.test(file.name)) return addDocument(file)
    let start: string
    try {
      start = await file.slice(0, 256).text()
      if (isJson(start)) return await bringJson(await file.text())
    } catch {
      practice.problem = 'Couldn’t read that file. Choose another.'
      return
    }
    const token = sent.next()
    sending = { done: 0, total: file.size }
    const handle = await practice.sendDeck(file, (done, total) => {
      if (sent.isCurrent(token)) sending = { done, total }
    })
    if (gone || !sent.isCurrent(token)) {
      if (handle) practice.dropDeck({ handle })
      return
    }
    sending = null
    if (!handle) return
    source = { handle }
    await ask()
  }

  function usePasted() {
    if (asking || !text.trim()) return
    if (isJson(text)) return void bringJson(text)
    source = { text }
    void ask()
  }

  async function add() {
    if (!ready || !source) return
    const deck = source
    handedOn = true
    const done = await practice.addDeck({
      source: deck,
      choice: choice(),
      name: name.trim(),
      topicId: where || null,
      pace: $state.snapshot(pace),
      flip: existing ? !!existing.flip : flip,
    })
    if (done) return
    handedOn = false
    if (gone) practice.dropDeck(deck)
  }

  const ready = $derived(
    !!preview &&
      !!source &&
      !asking &&
      !failed &&
      !noneTicked &&
      !preview.tooMany &&
      preview.cards > 0 &&
      !!name.trim(),
  )

  // ── A book or a file in Files ────────────────────────────────────────

  let picking = $state(false)
  let file = $state.raw<{ id: FileId | null; name: string } | null>(null)
  let outline = $state.raw<DocOutline | null>(null)
  /** The document is being opened. */
  let opening = $state(false)
  let unread = $state<string | null>(null)
  /** A section by its place in the outline, or all of it. */
  let section = $state<number | null>(null)
  let make = $state<PracticeImportMakes>('cards')
  // svelte-ignore state_referenced_locally
  let topic = $state<string>(topicId ?? '')
  let reading = $state(false)

  function clearDocument() {
    outline = null
    section = null
    unread = null
  }

  async function openDocument(chosen: FileId, called?: string) {
    file = { id: chosen, name: called ?? '' }
    clearDocument()
    opening = true
    try {
      const [entry, read] = await Promise.all([
        called ? null : api.getFile(chosen),
        api.documentOutline(chosen),
      ])
      if (file?.id !== chosen) return
      if (entry) file = { id: chosen, name: entry.file.name }
      outline = read
    } catch (e) {
      if (file?.id !== chosen) return
      unread = errorMessage(e)
      await quietly(e)
    } finally {
      if (file?.id === chosen) opening = false
    }
  }

  /** A document dropped here is read from Files, so it goes there first. */
  async function addDocument(dropped: File) {
    mode = 'document'
    const mine = { id: null, name: dropped.name }
    file = mine
    clearDocument()
    opening = true
    const [entry] = await files.uploadFiles([dropped])
    if (gone || file !== mine) return
    if (entry) return openDocument(entry.id, entry.name)
    opening = false
    unread = 'Couldn’t add it to Files. Add it there, then choose it here.'
  }

  // svelte-ignore state_referenced_locally
  if (fileId) void openDocument(fileId)

  function chose(chosen: FileEntry[]) {
    picking = false
    const [first] = chosen
    if (first) void openDocument(first.id, first.name)
  }

  /** What the chapter is called wherever a card from it says where it is from. */
  const label = $derived.by(() => {
    const document = outline?.meta.title || file?.name || ''
    const part = section === null ? '' : (outline?.sections[section]?.title ?? '')
    return [document, part].filter(Boolean).join(', ')
  })

  async function read() {
    if (reading || !file?.id || !outline) return
    reading = true
    const done = await practice.importChapter({
      fileId: file.id,
      section,
      label,
      make,
      topicId: topic || null,
    })
    reading = false
    if (!done) return
    notify.info('Reading your document', { body: 'New cards and cases appear in Practice.' })
    onclose()
  }

  function submit() {
    if (adding) return
    if (mode === 'document') void read()
    else if (preview) void add()
    else usePasted()
  }
</script>

{#if picking}
  <!-- On its own, and not inside the sheet, whose transform would hold it. -->
  <FilePicker
    title="Choose a document"
    note="Jatayu reads a chapter and writes cards or cases from it."
    onchoose={chose}
    onclose={() => (picking = false)}
  />
{:else}
  <Sheet
    title="Import"
    size="medium"
    sheetClass="practice-sheet"
    scrimCloses={!sending && !preview && !text}
    {onclose}
    onsubmit={submit}
  >
    <div class="practice-form">
      {#if adding}
        <p class="name">{adding.name}</p>
        {#if adding.progress.stage === 'media' && adding.progress.of > 0}
          <Meter
            label="Keeping pictures and sound"
            value={adding.progress.done / adding.progress.of}
            figure="{adding.progress.done.toLocaleString()} of {adding.progress.of.toLocaleString()}"
          />
        {:else}
          <Loading label="Adding cards" />
        {/if}
        <p class="hint">You can close this. Adding goes on, and Jatayu tells you when it’s done.</p>
      {:else if mode === 'document'}
        <div class="chosen">
          {#if file}<span class="name">{file.name || 'A document'}</span>{/if}
          <button type="button" class="btn btn-sm btn-outline" onclick={() => (picking = true)}>
            {file ? 'Choose another' : 'Choose from Files…'}
          </button>
        </div>
        {#if opening}
          <p class="hint" role="status">Opening it…</p>
        {:else if unread}
          <p class="error" role="alert">{unread}</p>
        {:else if outline}
          {#if outline.sections.length > 0}
            <label>
              <span class="field-label">Which part</span>
              <select class="field" bind:value={section}>
                <option value={null}>All of it</option>
                {#each outline.sections as part, i (i)}
                  <option value={i}>{'\u2003'.repeat(part.level - 1)}{part.title}</option>
                {/each}
              </select>
            </label>
          {/if}
          <div>
            <span class="field-label" id="{id}-make">Make</span>
            <Segmented
              value={make}
              options={[
                { value: 'cards', label: 'Cards' },
                { value: 'cases', label: 'Cases' },
              ]}
              onchange={(value: PracticeImportMakes) => (make = value)}
              labelledby="{id}-make"
              type="button"
            />
          </div>
        {/if}
        <label>
          <span class="field-label">Topic</span>
          <select class="field" bind:value={topic}>
            <option value="">No topic</option>
            {#each practice.topics as t (t.id)}
              <option value={t.id}>{t.name}</option>
            {/each}
          </select>
        </label>
        <p class="hint">The part you choose is sent to your AI provider to be read.</p>
      {:else if sending}
        <Meter
          label="Sending"
          value={sending.total ? sending.done / sending.total : 0}
          figure="{humanBytes(sending.done)} of {humanBytes(sending.total)}"
        />
      {:else if preview}
        <PracticeDeckPreview
          {preview}
          bind:name
          {excluded}
          onexclude={(next: string[]) => {
            excluded = next
            changed()
          }}
          {columns}
          oncolumns={(next: PracticeDeckColumns) => {
            columns = next
            changed()
          }}
        />
        {#if noneTicked}<p class="hint" role="status">Choose at least one deck.</p>{/if}
        {#if asking}<Loading label="Looking again…" />{/if}

        <label>
          <span class="field-label">Topic</span>
          <select
            class="field"
            bind:value={where}
            onchange={() => {
              pace = paceFor(where)
              changed()
            }}
          >
            <option value="">A new topic</option>
            {#each practice.topics as t (t.id)}
              <option value={t.id}>{t.name}</option>
            {/each}
          </select>
        </label>
        {#if !existing}
          <div>
            <span class="field-label" id="{id}-answer">How you answer</span>
            <Segmented
              value={flip}
              options={[
                { value: true, label: 'Think, then turn it over' },
                { value: false, label: 'Say or type it' },
              ]}
              onchange={(value: boolean) => (flip = value)}
              labelledby="{id}-answer"
              type="button"
            />
          </div>
        {/if}
        <PracticePaceFields
          bind:pace
          cards={preview.again?.fresh ?? Math.max(0, preview.cards - preview.begun - preview.away)}
          suggested={DECK_PACE}
        />
      {:else}
        <!-- svelte-ignore a11y_no_static_element_interactions -->
        <div
          class="drop"
          class:over
          ondragover={(e) => {
            e.preventDefault()
            over = true
          }}
          ondragleave={(e) => {
            if (!e.currentTarget.contains(e.relatedTarget as Node | null)) over = false
          }}
          ondrop={(e) => {
            e.preventDefault()
            e.stopPropagation()
            over = false
            void take(e.dataTransfer?.files[0])
          }}
        >
          <button type="button" class="btn btn-outline" onclick={() => picker?.click()}>
            Choose a file…
          </button>
          <span class="hint">
            {phone.on ? 'An' : 'or drop an'} Anki deck (.apkg, .colpkg), a spreadsheet saved as CSV or
            TSV, or a text file.
          </span>
        </div>
        <!-- No `accept`: a phone would grey out an Anki deck, whose ending it
             does not know. -->
        <input
          hidden
          type="file"
          bind:this={picker}
          onchange={(e) => {
            const chosen = e.currentTarget.files?.[0]
            // Cleared, so that the same file can be chosen again.
            e.currentTarget.value = ''
            void take(chosen)
          }}
        />
        <p class="hint">
          In Anki: File → Export, choose the deck, and leave “Include scheduling information”
          checked to keep what you know. Shared decks are at AnkiWeb; download one there first.
        </p>
        <label>
          <span class="field-label">Or paste a list</span>
          <textarea
            class="field"
            rows="6"
            placeholder="A word and its meaning on each line"
            spellcheck="false"
            bind:value={text}
          ></textarea>
        </label>
        {#if asking}<Loading label="Reading it…" />{/if}
        <button
          type="button"
          class="btn btn-sm btn-outline other"
          onclick={() => {
            practice.problem = null
            mode = 'document'
          }}
        >
          From a book or file in Files…
        </button>
        <p class="hint">
          {app.vaultHere
            ? 'Nothing of the deck leaves this device.'
            : 'The deck goes to your vault and nowhere else.'}
        </p>
      {/if}

      {#if practice.problem && !adding}
        <p class="error" role="alert">{practice.problem}</p>
      {/if}
    </div>

    {#snippet footer()}
      {#if adding}
        <span class="spacer"></span>
        <button type="button" class="btn" onclick={onclose}>Close</button>
      {:else}
        {#if mode === 'document' || preview || sending}
          <button
            type="button"
            class="btn"
            onclick={() => {
              reset()
              mode = 'deck'
            }}
          >
            Back
          </button>
        {/if}
        <span class="spacer"></span>
        <button type="button" class="btn" onclick={onclose}>Cancel</button>
        {#if mode === 'document'}
          <button
            type="button"
            class="btn btn-primary"
            disabled={reading || !outline}
            onclick={() => void read()}
          >
            Read it
          </button>
        {:else if preview}
          <button
            type="button"
            class="btn btn-primary"
            disabled={!ready}
            onclick={() => void add()}
          >
            {preview.cards > 0 ? `Add ${plural(preview.cards, 'card')}` : 'Nothing new to add'}
          </button>
        {:else if !sending}
          <button
            type="button"
            class="btn btn-primary"
            disabled={asking || !text.trim()}
            onclick={usePasted}
          >
            Preview
          </button>
        {/if}
      {/if}
    {/snippet}
  </Sheet>
{/if}

<style>
  .hint,
  .error {
    margin: 0;
  }
  .chosen {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--sp-3);
  }
  .name {
    min-width: 0;
    margin: 0;
    overflow-wrap: anywhere;
    font-weight: 500;
  }
  .drop {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--sp-3);
    padding: var(--sp-4);
    border: 2px dashed var(--border);
    border-radius: var(--radius-lg);
  }
  .drop .hint {
    flex: 1;
    min-width: 200px;
  }
  .drop.over {
    border-color: var(--accent);
  }
  .other {
    align-self: flex-start;
  }
  :global([data-phone]) .drop .btn,
  :global([data-phone]) .chosen .btn,
  :global([data-phone]) .other {
    min-height: 44px;
  }
</style>
