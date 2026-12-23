<script lang="ts">
  // Bringing things in: a chapter of a document in Files, to be read into
  // cards or cases, or a JSON file of them that something else wrote.

  import { api } from '../../lib/api'
  import { notify } from '../../lib/notify.svelte'
  import { practice } from '../../lib/practice.svelte'
  import { errorMessage, quietly } from '../../lib/state.svelte'
  import type {
    DocOutline,
    FileEntry,
    FileId,
    PracticeImportMakes,
    PracticeTopicId,
  } from '../../lib/types'
  import FilePicker from '../FilePicker.svelte'
  import Sheet from '../Sheet.svelte'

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

  const SHAPE = '{"cards": [{"statement": "…", "ask": "…", "answer": "…"}]}'

  let from = $state<'document' | 'json'>('document')
  // The sheet is made again each time it is opened, so this is read once.
  // svelte-ignore state_referenced_locally
  let topic = $state<string>(topicId ?? '')
  let busy = $state(false)

  // ── A document ───────────────────────────────────────────────────────

  let picking = $state(false)
  let file = $state.raw<{ id: FileId; name: string } | null>(null)
  let outline = $state.raw<DocOutline | null>(null)
  /** The document is being opened. */
  let opening = $state(false)
  let unread = $state<string | null>(null)
  /** A section by its place in the outline, or all of it. */
  let section = $state<number | null>(null)
  let make = $state<PracticeImportMakes>('cards')

  async function open(id: FileId, name?: string) {
    file = { id, name: name ?? '' }
    outline = null
    section = null
    unread = null
    opening = true
    try {
      const [entry, read] = await Promise.all([
        name ? null : api.getFile(id),
        api.documentOutline(id),
      ])
      if (file?.id !== id) return
      if (entry) file = { id, name: entry.file.name }
      outline = read
    } catch (e) {
      if (file?.id !== id) return
      unread = errorMessage(e)
      await quietly(e)
    } finally {
      if (file?.id === id) opening = false
    }
  }

  // svelte-ignore state_referenced_locally
  if (fileId) void open(fileId)

  function chose(files: FileEntry[]) {
    picking = false
    const [chosen] = files
    if (chosen) void open(chosen.id, chosen.name)
  }

  /** What the chapter is called wherever a card from it says where it is from. */
  const label = $derived.by(() => {
    const document = outline?.meta.title || file?.name || ''
    const part = section === null ? '' : (outline?.sections[section]?.title ?? '')
    return [document, part].filter(Boolean).join(', ')
  })

  async function read() {
    if (busy || !file || !outline) return
    busy = true
    const done = await practice.importChapter({
      fileId: file.id,
      section,
      label,
      make,
      topicId: topic || null,
    })
    busy = false
    if (!done) return
    notify.info('It is being read', { body: 'What it makes will be listed in Practice.' })
    onclose()
  }

  // ── A file of cards ──────────────────────────────────────────────────

  let text = $state('')
  let over = $state(false)

  async function load(dropped: File | undefined) {
    if (!dropped) return
    practice.problem = null
    try {
      text = await dropped.text()
    } catch {
      practice.problem = 'That file could not be read.'
    }
  }

  async function bring() {
    if (busy || !text.trim()) return
    busy = true
    const done = await practice.importText(text, topic || null)
    busy = false
    if (done) onclose()
  }

  function submit(e: SubmitEvent) {
    e.preventDefault()
    void (from === 'document' ? read() : bring())
  }
</script>

{#if picking}
  <!-- On its own, and not inside the sheet, whose transform would hold it. -->
  <FilePicker
    title="Choose a document"
    note="A chapter of it is read into cards or cases."
    onchoose={chose}
    onclose={() => (picking = false)}
  />
{:else}
  <Sheet label="Import" {onclose} sheetClass="wide practice-sheet" fit>
    <div class="sheet-scroll">
      <form class="practice-form" onsubmit={submit}>
        <h2>Import</h2>
        <div class="seg-group" role="radiogroup" aria-label="Import from">
          <button
            type="button"
            class="seg-opt"
            class:on={from === 'document'}
            role="radio"
            aria-checked={from === 'document'}
            onclick={() => (from = 'document')}
          >
            A document
          </button>
          <button
            type="button"
            class="seg-opt"
            class:on={from === 'json'}
            role="radio"
            aria-checked={from === 'json'}
            onclick={() => (from = 'json')}
          >
            A file of cards
          </button>
        </div>

        {#if from === 'document'}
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
                  <option value={null}>The whole of it</option>
                  {#each outline.sections as part, i (i)}
                    <option value={i}>{'\u2003'.repeat(part.level - 1)}{part.title}</option>
                  {/each}
                </select>
              </label>
            {/if}
            <div>
              <span class="field-label" id="practice-make">Make</span>
              <div class="seg-group" role="radiogroup" aria-labelledby="practice-make">
                <button
                  type="button"
                  class="seg-opt"
                  class:on={make === 'cards'}
                  role="radio"
                  aria-checked={make === 'cards'}
                  onclick={() => (make = 'cards')}
                >
                  Cards
                </button>
                <button
                  type="button"
                  class="seg-opt"
                  class:on={make === 'cases'}
                  role="radio"
                  aria-checked={make === 'cases'}
                  onclick={() => (make = 'cases')}
                >
                  Cases
                </button>
              </div>
            </div>
          {/if}
        {:else}
          <p class="hint">
            JSON in this shape, with <code>cases</code> beside <code>cards</code> if there are any. Another
            assistant or a flashcard exporter can write it when asked for this shape:
          </p>
          <pre>{SHAPE}</pre>
          <!-- svelte-ignore a11y_no_static_element_interactions -->
          <div
            class="drop"
            class:over
            ondragover={(e) => {
              e.preventDefault()
              over = true
            }}
            ondragleave={() => (over = false)}
            ondrop={(e) => {
              e.preventDefault()
              over = false
              void load(e.dataTransfer?.files[0])
            }}
          >
            <textarea
              class="field"
              rows="7"
              aria-label="The JSON"
              placeholder="Paste it here, or drop the file"
              spellcheck="false"
              bind:value={text}
            ></textarea>
          </div>
          <label>
            <span class="field-label">Or choose the file</span>
            <input
              type="file"
              accept=".json,application/json"
              onchange={(e) => void load(e.currentTarget.files?.[0])}
            />
          </label>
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

        {#if practice.problem}<p class="error" role="alert">{practice.problem}</p>{/if}
        <div class="sheet-row">
          <button type="button" class="btn" onclick={onclose}>Cancel</button>
          {#if from === 'document'}
            <button class="btn btn-primary" disabled={busy || !outline}>Read it</button>
          {:else}
            <button class="btn btn-primary" disabled={busy || !text.trim()}>Bring in</button>
          {/if}
        </div>
      </form>
    </div>
  </Sheet>
{/if}

<style>
  .hint {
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
    overflow-wrap: anywhere;
    font-weight: 600;
  }
  pre {
    margin: 0;
    padding: var(--sp-2) var(--sp-3);
    border-radius: var(--radius);
    background: var(--bg-sunken);
    font-family: var(--font-mono);
    font-size: var(--text-xs);
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
  .drop {
    border-radius: var(--radius);
  }
  .drop.over {
    outline: 2px dashed var(--accent);
    outline-offset: 2px;
  }
</style>
