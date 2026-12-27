<script lang="ts" module>
  /** The page a PDF was at when the reader was last taken down, and the jump
   *  it had obeyed: Settings is drawn in the reader's place, and closing it
   *  builds the reader again, which should open where the person was and not
   *  at the last place they were sent. */
  let resume: { file: string; seq: number; page: number } | null = null

  /** The files whose warnings have been shown: said once, not on every visit. */
  const told = new Set<string>()
</script>

<script lang="ts">
  // The reader, on the stage: a document in the files folder open in front of
  // the person, its contents or a search beside it, and the assistant's rail
  // (drawn by the window, not here) on the right. It stands in the place of
  // whatever app is open; the sidebar stays.
  //
  // This is the frame, its one row and the page controls. What is drawn is one of two things: a PDF,
  // by `PdfView` (pdf.js, the pages as the file made them), or anything else
  // -- an EPUB, Markdown, text, a web page -- by `ReaderFlow`, block by block
  // from what the service parsed. Either way what they report (the page and
  // block in view, the selection) goes to the store, which is what the
  // assistant is told, and what the store asks for (`reader.target`) they
  // obey. Nothing here knows where in the document anything is.
  //
  // Escape closes it, unless the caret is in a field (then it leaves the
  // field first) or something is over it. The window's own handler also has
  // Ctrl+F and a few bare keys, for the app behind this; the keys that are the
  // reader's are taken before it hears them, in the capture phase.

  import { tick, untrack } from 'svelte'
  import { appleKeyboard } from '../../lib/platform'
  import { agent } from '../../lib/assistant/agent.svelte'
  import { pinned } from '../../lib/shell/appwindow'
  import { fetchWhole, fileUrl, fileVersion } from '../../lib/api'
  import { previewOf } from '../../lib/files/files'
  import { giveWord } from '../../lib/files/handoff'
  import { isTyping, keysLabel } from '../../lib/ui/keys'
  import { menu } from '../../lib/ui/menu.svelte'
  import { tidyMenu, type MenuItem } from '../../lib/ui/menu'
  import { focusOnMount } from '../../lib/ui/focus'
  import { closesOnBack, phone } from '../../lib/phone/phone.svelte'
  import { formatSpan } from '../../lib/player/podcast'
  import { reader } from '../../lib/reader/reader.svelte'
  import { practice } from '../../lib/practice/practice.svelte'
  import { app } from '../../lib/state.svelte'
  import type { PracticeSource } from '../../lib/types'
  import { inTopBar } from '../../lib/ui/topbar.svelte'
  import { askByVoice } from '../../lib/ui/action-pane.svelte'
  import type { ActionPaneSpec } from '../../lib/ui/action-pane'
  import DetailShell from '../ui/DetailShell.svelte'
  import EmptyState from '../ui/EmptyState.svelte'
  import Icon from '../ui/Icon.svelte'
  import IconButton from '../ui/IconButton.svelte'
  import Loading from '../ui/Loading.svelte'
  import Sheet from '../ui/Sheet.svelte'
  import { PDF_ZOOMS as ZOOMS, sectionOfBlock } from '../../lib/files/documents'
  import PdfView from './PdfView.svelte'
  import ReaderFlow from './ReaderFlow.svelte'
  import ReaderOutline from './ReaderOutline.svelte'
  import ReaderSearch from './ReaderSearch.svelte'

  const mac = appleKeyboard
  const findKeys = keysLabel('mod+f', mac)

  const file = $derived(reader.file)
  /** What the service read of the open file; not what it read of the one
   *  before, while this one is still being read. */
  const outline = $derived(
    reader.outline && (!file || reader.outline.file === file.id) ? reader.outline : null,
  )
  /** Known from the file's own kind before the service has read it, so a PDF
   *  is already on its way while the outline is. */
  const isPdf = $derived(
    outline ? outline.format === 'pdf' : file ? previewOf(file) === 'pdf' : false,
  )
  const title = $derived(outline?.meta.title.trim() || file?.name || 'Document')
  const authors = $derived(outline?.meta.authors.join(', ') ?? '')
  /** What a recording, a film or a picture says about itself, in a line under
   *  the title: its length, how its words were got and whether they are all
   *  there. The tags and the model's name are somebody else's words, shown as
   *  text. */
  const mediaLine = $derived.by(() => {
    const m = outline?.media
    if (!m) return ''
    return [
      m.kind === 'picture' ? m.picture : '',
      m.durationMs ? formatSpan(m.durationMs) : '',
      m.source,
      m.kind !== 'picture' && !m.complete ? 'partway' : '',
    ]
      .filter(Boolean)
      .join(' · ')
  })
  const subline = $derived([authors, mediaLine].filter(Boolean).join(' · '))
  const pages = $derived(outline?.pages ?? 0)

  let root = $state<HTMLElement | null>(null)
  // What each view exports, written out: a component's own type does not
  // reach the typed lint through a `.svelte` import.
  interface Focusable {
    focus(): void
  }
  interface PdfControls extends Focusable {
    step(by: 1 | -1): void
    fit(): void
  }
  let pdfView = $state<PdfControls | null>(null)
  let flow = $state<Focusable | null>(null)
  let searchPane = $state<Focusable | null>(null)

  // ── The PDF's bytes ─────────────────────────────────────────────────

  let pdfData = $state.raw<Uint8Array | null>(null)
  let pdfError = $state<string | null>(null)
  let zoom = $state(1)

  /** What fetching the bytes depends on: the file and its version, so that
   *  a rename or a tag does not read it all again. */
  const pdfKey = $derived(isPdf && file && !reader.error ? `${file.id}:${fileVersion(file)}` : null)

  // pdf.js wants all of a file's bytes, which a long one's address answers a
  // piece at a time (see `fetchWhole`), as the file viewer's does.
  $effect(() => {
    const key = pdfKey
    pdfData = null
    pdfError = null
    zoom = 1
    if (!key) return
    const f = untrack(() => file)
    if (!f) return
    let gone = false
    void (async () => {
      try {
        const bytes = await fetchWhole(fileUrl(f.id, fileVersion(f)))
        if (!gone) pdfData = bytes
      } catch {
        if (!gone) pdfError = 'Couldn’t read this PDF.'
      }
    })()
    return () => {
      gone = true
    }
  })

  // ── Telling the store, and obeying it ───────────────────────────────

  /** The page to bring to the top, as `PdfView` takes it. */
  let pdfTarget = $state.raw<{ page: number; seq: number } | null>(null)
  let firstTarget = true

  $effect(() => {
    const target = reader.target
    const id = reader.file?.id
    untrack(() => {
      if (firstTarget && id) {
        firstTarget = false
        if (resume && resume.file === id && resume.seq === (target?.seq ?? -1)) {
          pdfTarget = { page: resume.page, seq: resume.seq }
          return
        }
      }
      if (target) pdfTarget = { page: target.page, seq: target.seq }
    })
  })

  function viewed(at: { page: number; lastPage: number }) {
    reader.reportView({ page: at.page, lastPage: at.lastPage > at.page ? at.lastPage : null })
    if (reader.file) {
      resume = { file: reader.file.id, seq: reader.target?.seq ?? -1, page: at.page }
    }
  }

  function selected(at: { page: number; quote: string } | null) {
    reader.setSelection(at ? { page: at.page, quote: at.quote } : null)
  }

  // ── Keeping words in Practice ───────────────────────────────────────

  /** The box the document is drawn in: only words selected in it are its. */
  let docBox = $state<HTMLElement | null>(null)
  /**
   * What is selected, and where from. Taken after the views have told the
   * store, and held in the action itself (`actionSpec`), so that the press
   * that puts a selection away -- a tap, or opening the menu the action is
   * in -- still keeps what was there.
   */
  let picked = $state.raw<{ words: string; source: PracticeSource } | null>(null)

  function pick() {
    const selection = document.getSelection()
    const at = reader.selection
    const open = reader.file
    if (!selection || selection.isCollapsed || selection.rangeCount === 0 || !at || !open) {
      picked = null
      return
    }
    if (!docBox?.contains(selection.getRangeAt(0).commonAncestorContainer)) {
      picked = null
      return
    }
    // A line break in a PDF is only where a line ran out.
    const raw = selection.toString()
    const words = (isPdf ? raw.replace(/\s+/g, ' ') : raw).trim()
    if (!words) {
      picked = null
      return
    }
    // The section the words are under: by block where there are blocks, and
    // by page in a PDF, which has none.
    const sections = outline?.sections ?? []
    let section = sections.filter((s) => s.page <= at.page).at(-1)
    if (outline && at.from != null) {
      const index = sectionOfBlock(outline, at.from)
      section = index === null ? undefined : sections[index]
    }
    const name = section?.title.trim()
    picked = {
      words,
      source: {
        label: name && name !== title ? `${title}, ${name}` : title,
        link: { type: 'file', id: open.id, page: at.page, block: at.from ?? null },
      },
    }
  }

  // Longer than either view waits before telling the store (`PdfView`'s is
  // the longer), so the place is the new selection's.
  $effect(() => {
    void reader.file?.id
    let timer: ReturnType<typeof setTimeout> | null = null
    const soon = () => {
      if (timer) clearTimeout(timer)
      timer = setTimeout(pick, 250)
    }
    document.addEventListener('selectionchange', soon)
    return () => {
      document.removeEventListener('selectionchange', soon)
      if (timer) clearTimeout(timer)
      picked = null
    }
  })

  // ── Page ────────────────────────────────────────────────────────────

  let pageText = $state('1')
  let editing = $state(false)
  /** A page was asked for from the field, and the view has not caught up. */
  let jumped = false

  $effect(() => {
    const now = reader.page
    untrack(() => {
      jumped = false
      if (!editing) pageText = String(now)
    })
  })

  function commitPage() {
    const n = Math.round(Number(pageText.trim()))
    if (!Number.isFinite(n) || pages < 1) {
      pageText = String(reader.page)
      return
    }
    const to = Math.min(pages, Math.max(1, n))
    pageText = String(to)
    jumped = true
    reader.goTo({ page: to })
    focusDocument()
  }

  /** Where a step by page begins from while the view is still catching up
   *  with the last: pressing `]` twice quickly is two pages. */
  let stepped: { page: number; at: number } | null = null

  function step(by: 1 | -1) {
    if (pages < 1) return
    const base = stepped && performance.now() - stepped.at < 700 ? stepped.page : reader.page
    const to = Math.min(pages, Math.max(1, base + by))
    if (to === base) return
    stepped = { page: to, at: performance.now() }
    reader.goTo({ page: to })
  }

  function focusDocument() {
    if (isPdf) pdfView?.focus()
    else flow?.focus()
  }

  // ── Panes ───────────────────────────────────────────────────────────

  // A phone starts at the document, not at its contents: the pane is a page
  // over it there, and what was asked for is to read.
  if (phone.on) reader.panel = null

  // On a phone the document is a layer over the app it was opened from, and
  // the contents or the search a page over the document: back puts away the
  // top one.
  closesOnBack(
    () => phone.on,
    () => reader.close(),
  )
  closesOnBack(
    () => phone.on && outline !== null && reader.panel !== null,
    () => (reader.panel = null),
  )

  /** A section chosen, or a hit: the pane is for choosing, and on a phone
   *  there is no room for it beside what was chosen. */
  function chosen(e: MouseEvent) {
    if (!phone.on || !(e.target instanceof Element)) return
    if (e.target.closest('.side-row, .hit')) reader.panel = null
  }

  function toggle(which: 'outline' | 'search') {
    reader.panel = reader.panel === which ? null : which
  }

  async function find() {
    reader.panel = 'search'
    // Drawn on the next turn if it was not there; focused when it is.
    await tick()
    searchPane?.focus()
  }

  // A phone's header is its top bar: the way out, the document's name and
  // under it where one is. What to do with it -- the two panes and the
  // assistant -- is the action pane's, and so are going to a page and zooming,
  // in its ⋯: a bar of their own under the document was a second one over the
  // foot of the screen.
  const place = $derived(
    pages > 0 ? `${isPdf ? 'Page' : 'Section'} ${reader.page} of ${pages}` : '',
  )

  inTopBar(() => ({
    title,
    detail: [place, subline].filter(Boolean).join(' · '),
    back: { label: '', run: () => reader.close() },
  }))

  /** The sheet a phone types a page into. */
  let going = $state(false)

  function openGo() {
    pageText = String(reader.page)
    editing = true
    going = true
  }

  function closeGo() {
    going = false
    editing = false
    if (!jumped) pageText = String(reader.page)
  }

  function goThere() {
    commitPage()
    closeGo()
  }

  const phoneRows = $derived<MenuItem[]>(
    tidyMenu([
      pages > 0 && {
        label: isPdf ? 'Go to page…' : 'Go to section…',
        icon: 'chevron',
        run: openGo,
      },
    ]),
  )

  /** The action keeps what was selected when it was drawn: see `picked`. */
  function keepAction(at: typeof picked) {
    return {
      id: 'keep',
      label: 'Keep in Practice',
      icon: 'flashcards' as const,
      disabled: !at,
      run: () => at && void practice.keep(at.words, at.source),
    }
  }

  const actionSpec = $derived<ActionPaneSpec>({
    title,
    detail: subline || undefined,
    back: phone.on ? undefined : { label: 'Close the document', run: () => reader.close() },
    voice: askByVoice(),
    actions: [
      outline && {
        id: 'contents',
        label: 'Contents',
        icon: 'list',
        on: reader.panel === 'outline',
        run: () => toggle('outline'),
      },
      outline && {
        id: 'search',
        label: phone.on ? 'Search in the document' : `Search in the document (${findKeys})`,
        icon: 'search',
        on: reader.panel === 'search',
        run: () => toggle('search'),
      },
      agent.supported &&
        !pinned && {
          id: 'ask',
          label: 'Ask about this document',
          icon: 'sparkle',
          run: () => reader.ask(),
        },
      outline && app.canShow('practice') && keepAction(picked),
    ],
    more: phone.on && phoneRows.length > 0 ? () => phoneRows : undefined,
  })

  // ── Warnings ────────────────────────────────────────────────────────

  /** What the service said about the document, said once: a scan with no
   *  text on some pages, say. */
  let warning = $state<string | null>(null)
  let warningFor = ''

  $effect(() => {
    const o = outline
    untrack(() => {
      if (!o) {
        warning = null
        return
      }
      if (o.file === warningFor) return
      warningFor = o.file
      if (o.warnings.length > 0 && !told.has(o.file)) {
        told.add(o.file)
        warning = o.warnings.join(' ')
      } else warning = null
    })
  })

  // ── Keys ────────────────────────────────────────────────────────────

  function modalOpen(): boolean {
    return document.querySelector('[aria-modal="true"]') !== null
  }

  function onkeydown(e: KeyboardEvent) {
    const here = root
    if (!here || e.defaultPrevented) return
    const target = e.target
    const typing = isTyping(target)
    const inside =
      target === document.body ||
      target === document.documentElement ||
      (target instanceof Node && here.contains(target))

    // Find in the document, not in the app behind it.
    if ((e.ctrlKey || e.metaKey) && !e.altKey && !e.shiftKey && e.key.toLowerCase() === 'f') {
      if (modalOpen()) return
      e.preventDefault()
      void find()
      return
    }

    if (e.key === 'Escape') {
      if (modalOpen() || menu.at !== null || !inside) return
      e.preventDefault()
      if (typing) {
        // A field gives up the caret first, to the document.
        if (target instanceof HTMLElement) target.blur()
        focusDocument()
      } else reader.close()
      return
    }

    if (typing || !inside || e.ctrlKey || e.metaKey || e.altKey || modalOpen()) return
    if (e.key === '[' || e.key === 'PageUp') {
      e.preventDefault()
      step(-1)
    } else if (e.key === ']' || e.key === 'PageDown') {
      e.preventDefault()
      step(1)
    }
  }
</script>

<svelte:window onkeydowncapture={onkeydown} />

<div class="reader" bind:this={root}>
  <!-- The pane is the one row over the document: its way out, its name and
       what can be done. A phone has the name in its top bar (`inTopBar`,
       above), and its pane floats at the foot of the page. -->
  <DetailShell spec={actionSpec} label="Actions for this document">
    <div class="body">
      {#if outline && reader.panel}
        <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions -->
        <aside
          class="pane"
          aria-label={reader.panel === 'outline' ? 'Contents' : 'Search'}
          onclick={chosen}
        >
          <div class="side-head">
            <span class="eyebrow">{reader.panel === 'outline' ? 'Contents' : 'Search'}</span>
            <IconButton
              icon="close"
              label="Hide this pane"
              size="small"
              onclick={() => (reader.panel = null)}
            />
          </div>
          {#if reader.panel === 'outline'}
            <ReaderOutline />
          {:else}
            <ReaderSearch bind:this={searchPane} />
          {/if}
        </aside>
      {/if}

      <div class="doc" class:paper={isPdf && !reader.error} bind:this={docBox}>
        {#if warning}
          <div class="note" role="status">
            <Icon name="info" size={15} />
            <span>{warning}</span>
            <IconButton
              icon="close"
              label="Dismiss"
              size="small"
              onclick={() => (warning = null)}
            />
          </div>
        {/if}

        {#if reader.error}
          <EmptyState lead="Couldn’t open this document.">
            {#snippet note()}{reader.error}{/snippet}
            {#snippet action()}
              <button class="btn btn-outline" onclick={() => reader.close()}>Close</button>
            {/snippet}
          </EmptyState>
        {:else if pdfError}
          <EmptyState lead={pdfError}>
            {#snippet note()}
              Close it and try again, or {giveWord.toLowerCase()} it from Files.
            {/snippet}
          </EmptyState>
        {:else if !outline || (isPdf && !pdfData)}
          <Loading label="Opening…" centred />
        {:else}
          {#key file?.id}
            {#if isPdf && pdfData}
              <PdfView
                bind:this={pdfView}
                bind:zoom
                data={pdfData}
                controls={phone.on}
                target={pdfTarget}
                onfail={(message: string) => (pdfError = message)}
                onview={viewed}
                onselect={selected}
                onready={() => pdfView?.focus()}
              />
            {:else}
              <ReaderFlow bind:this={flow} />
            {/if}
          {/key}
        {/if}
      </div>
    </div>

    {#if !phone.on && outline && (pages > 0 || (isPdf && pdfData))}
      <div class="controls">
        {@render jumper()}
        {@render zoomer()}
      </div>
    {/if}
  </DetailShell>
</div>

{#if going}
  <Sheet title={isPdf ? 'Go to page' : 'Go to section'} onclose={closeGo} onsubmit={goThere}>
    <form
      id="reader-go"
      onsubmit={(e) => {
        e.preventDefault()
        goThere()
      }}
    >
      <label class="field-label" for="reader-page">
        {isPdf ? 'Page' : 'Section'}, of {pages}
      </label>
      <input
        id="reader-page"
        class="field"
        inputmode="numeric"
        autocomplete="off"
        bind:value={pageText}
        onfocus={(e) => e.currentTarget.select()}
        use:focusOnMount
      />
    </form>
    {#snippet footer()}
      <span class="spacer"></span>
      <button type="button" class="btn" onclick={closeGo}>Cancel</button>
      <button type="submit" form="reader-go" class="btn btn-primary">Go</button>
    {/snippet}
  </Sheet>
{/if}

<!-- The page to go to and the zoom, under the document: beside a pointer. -->
{#snippet jumper()}
  {#if pages > 0}
    <form
      class="jump"
      onsubmit={(e) => {
        e.preventDefault()
        commitPage()
      }}
    >
      <label for="reader-page">{isPdf ? 'Page' : 'Section'}</label>
      <input
        id="reader-page"
        class="field"
        inputmode="numeric"
        autocomplete="off"
        aria-label={isPdf ? 'Go to page' : 'Go to section'}
        bind:value={pageText}
        onfocus={(e) => {
          editing = true
          e.currentTarget.select()
        }}
        onblur={() => {
          editing = false
          if (!jumped) pageText = String(reader.page)
        }}
      />
      <span>of {pages}</span>
    </form>
  {/if}
{/snippet}

{#snippet zoomer()}
  {#if isPdf && pdfData}
    <div class="zoom" role="group" aria-label="Zoom">
      <IconButton
        icon="minus"
        label="Zoom out"
        disabled={zoom <= (ZOOMS[0] ?? 0.5)}
        onclick={() => pdfView?.step(-1)}
      />
      <button class="percent" title="Fit to the window" onclick={() => pdfView?.fit()}>
        {Math.round(zoom * 100)}%
      </button>
      <IconButton
        icon="plus"
        label="Zoom in"
        disabled={zoom >= (ZOOMS[ZOOMS.length - 1] ?? 3)}
        onclick={() => pdfView?.step(1)}
      />
    </div>
  {/if}
{/snippet}

<style>
  /* As tall as the stage by a stated height, not stretched: see
     `.shell-stage` in app.css. */
  .reader {
    height: 100%;
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
  }

  .jump {
    display: flex;
    flex: none;
    align-items: center;
    gap: 6px;
    font-size: var(--text-sm);
    color: var(--fg-subtle);
    font-variant-numeric: tabular-nums;
  }
  .jump .field {
    width: 4.2em;
    height: var(--ctl-sm);
    padding: 0 var(--sp-2);
    text-align: center;
  }
  .zoom {
    display: flex;
    flex: none;
    align-items: center;
    gap: 2px;
  }
  .percent {
    min-width: 48px;
    height: var(--ctl);
    border-radius: var(--radius-pill);
    font-size: var(--text-sm);
    font-variant-numeric: tabular-nums;
    color: var(--fg-muted);
  }
  .percent:hover {
    background: var(--bg-hover);
    color: var(--fg);
  }

  .body {
    display: flex;
    flex: 1;
    min-height: 0;
  }
  .pane {
    flex: none;
    width: var(--reader-pane-w, 290px);
    height: 100%;
    display: flex;
    flex-direction: column;
    border-right: 1px solid var(--border);
  }
  .pane .side-head {
    padding-top: var(--sp-3);
  }

  .doc {
    flex: 1;
    min-width: 0;
    height: 100%;
    display: flex;
    flex-direction: column;
  }
  /* Pages are white paper: they stand on the muted surface of the theme. */
  .doc.paper {
    background: var(--bg-sunken);
  }
  /* The document fills what is left under the note, if there is one. */
  .doc > :global(.pdf),
  .doc > :global(.flow) {
    flex: 1;
    min-height: 0;
  }
  .note {
    display: flex;
    flex: none;
    align-items: center;
    gap: var(--sp-2);
    padding: 6px var(--sp-4);
    border-bottom: 1px solid var(--border);
    font-size: var(--text-sm);
    color: var(--fg-subtle);
  }
  .note span {
    flex: 1;
    min-width: 0;
  }

  /* The page and the zoom, under the document. */
  .controls {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: center;
    gap: var(--sp-6);
    padding: var(--sp-1) var(--sp-3);
    border-top: 1px solid var(--border);
  }

  /* ── On a phone ──────────────────────────────────────────────────────── */

  /* The document runs under the pane that floats at the foot, and ends clear
     of it. */
  :global([data-phone]) .doc :global(.pdf .pages) {
    padding-bottom: calc(72px + var(--bar-clear));
  }
  /* The zoom is a finger's pill over the pages, clear of the bar. The page is
     in the title's second line, so the pill does not count. */
  :global([data-phone]) .doc :global(.pdf .controls) {
    bottom: calc(var(--sp-3) + var(--bar-clear));
  }
  :global([data-phone]) .doc :global(.pdf .controls .count) {
    display: none;
  }

  /* The contents and the search are a page over the document, not a column
     beside it. */
  :global([data-phone]) .body {
    position: relative;
  }
  :global([data-phone]) .pane {
    position: absolute;
    inset: 0;
    z-index: 4;
    width: auto;
    border-right: 0;
    background: var(--stage);
    padding-bottom: var(--bar-clear);
  }
  :global([data-phone]) .pane .side-head {
    padding-top: var(--sp-2);
    /* Room for the close button's own reach, which is wider than it looks. */
    padding-right: var(--sp-2);
  }
</style>
