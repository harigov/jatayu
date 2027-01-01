<script lang="ts">
  // One open document: the page itself on one side, what is known about it
  // on the other.
  //
  // The page is drawn from the document's own sealed file -- a PDF by the
  // same reader the mail attachments use, a picture as a picture -- and
  // never leaves the vault to be shown. Beside it: its details (title, kind,
  // date, provider, notes, which conditions it is about), saved together
  // with Save changes; the records a clinical export brought, when it has
  // them; and "Read results", which asks the model for the lab results on
  // the page. What the model proposes comes up as `HealthLabReview`, right
  // beside the page it came from, and waits there until it has been checked.
  //
  // The details are held as a draft. The draft follows the document while
  // it is untouched -- a re-read, a sync -- and is left alone once it has
  // been edited, so a background change never eats what was being typed.

  import { tick, untrack } from 'svelte'
  import { fetchWhole } from '../../lib/api'
  import { giveBlob, saveWord } from '../../lib/files/handoff'
  import { notify } from '../../lib/ui/notify.svelte'
  import { health } from '../../lib/health/health.svelte'
  import { docKindName } from '../../lib/health/health'
  import { dateFormat, humanBytes } from '../../lib/format'
  import { startOfDay, todayIso } from '../../lib/time'
  import { phone } from '../../lib/phone/phone.svelte'
  import { inTopBar } from '../../lib/ui/topbar.svelte'
  import { menu } from '../../lib/ui/menu.svelte'
  import { pictures } from '../../lib/ui/pictures.svelte'
  import { askByVoice } from '../../lib/ui/action-pane.svelte'
  import type { ActionPaneSpec } from '../../lib/ui/action-pane'
  import type { ConditionId, DocFile, DocKind } from '../../lib/types'
  import DateField from '../ui/DateField.svelte'
  import DetailShell from '../ui/DetailShell.svelte'
  import HealthLabReview from './HealthLabReview.svelte'
  import Icon from '../ui/Icon.svelte'
  import Loading from '../ui/Loading.svelte'
  import PdfView from '../reader/PdfView.svelte'
  import Prop from '../ui/Prop.svelte'

  const KINDS: DocKind[] = [
    'labReport',
    'visitNote',
    'imaging',
    'discharge',
    'prescription',
    'immunization',
    'insurance',
    'fhir',
    'ecg',
    'other',
  ]

  const dayFormat = dateFormat({ day: 'numeric', month: 'short', year: 'numeric' })

  function dateText(iso: string | null | undefined): string {
    if (!iso) return 'No date'
    const at = startOfDay(iso.slice(0, 10))
    return Number.isNaN(at.getTime()) ? iso : dayFormat.format(at)
  }

  const doc = $derived(health.document)
  const pending = $derived(doc?.pendingLabs.length ?? 0)

  // ── the details, as a draft ──────────────────────────────────────────

  let title = $state('')
  let kind = $state<DocKind>('other')
  let date = $state('')
  let provider = $state('')
  let notes = $state('')
  let conditionIds = $state<ConditionId[]>([])
  let saving = $state(false)
  let seededFor = ''

  /** Empty facts that have been asked for, so their rows are drawn. */
  let asked = $state<('date' | 'provider')[]>([])
  let dateOpen = $state(false)
  const hasDate = $derived(date !== '' || !!doc?.date || asked.includes('date'))
  const hasProvider = $derived(provider !== '' || !!doc?.provider || asked.includes('provider'))

  async function add(what: 'date' | 'provider') {
    asked = [...asked, what]
    await tick()
    if (what === 'date') dateOpen = true
    else document.getElementById('doc-provider')?.focus()
  }

  function sameIds(a: string[], b: string[]): boolean {
    return a.length === b.length && a.every((id) => b.includes(id))
  }

  const dirty = $derived(
    doc !== null &&
      (title !== doc.title ||
        kind !== doc.kind ||
        date !== (doc.date ?? '') ||
        provider !== doc.provider ||
        notes !== doc.notes ||
        !sameIds(conditionIds, doc.conditionIds)),
  )

  function load() {
    const d = doc
    if (!d) return
    title = d.title
    kind = d.kind
    date = d.date ?? ''
    provider = d.provider
    notes = d.notes
    conditionIds = [...d.conditionIds]
  }

  // A different document starts from its own details; the same one is read
  // again only while nothing has been typed over it.
  $effect(() => {
    const d = doc
    if (!d) return
    untrack(() => {
      if (d.id !== seededFor) asked = []
      if (d.id !== seededFor || !dirty) {
        seededFor = d.id
        load()
      }
    })
  })

  function toggle(id: ConditionId) {
    conditionIds = conditionIds.includes(id)
      ? conditionIds.filter((c) => c !== id)
      : [...conditionIds, id]
  }

  async function save() {
    const d = doc
    if (!d || saving || !dirty) return
    saving = true
    try {
      await health.saveDocument({
        ...$state.snapshot(d),
        title: title.trim() || d.title,
        kind,
        date: date === '' ? null : date,
        provider: provider.trim(),
        notes,
        conditionIds: [...conditionIds],
      })
    } finally {
      saving = false
    }
  }

  // ── reading results ──────────────────────────────────────────────────

  let reading = $state(false)
  const busyReading = $derived(reading || doc?.extraction === 'running')
  /** Results proposed and not yet checked: `HealthLabReview` has the floor. */
  const waiting = $derived(doc?.extraction === 'proposed' && pending > 0)
  const readLabel = $derived(
    busyReading
      ? 'Reading…'
      : doc?.extraction === 'none'
        ? 'Read results'
        : doc?.extraction === 'failed'
          ? 'Try again'
          : 'Read again',
  )

  async function saveOriginal(blob: string, name: string) {
    try {
      await giveBlob(blob, name)
    } catch {
      notify.warn('Couldn’t save the file', { body: 'Try again.', key: 'health-source' })
    }
  }

  async function read() {
    const d = doc
    if (!d || busyReading) return
    reading = true
    try {
      await health.extractDocument(d.id)
    } finally {
      reading = false
    }
  }

  // ── the page ─────────────────────────────────────────────────────────

  type Shown =
    | { state: 'loading' }
    | { state: 'failed'; reason: string }
    | { state: 'image'; url: string }
    | { state: 'pdf'; data: Uint8Array }
    | { state: 'other' }

  const COULD_NOT = 'Can’t show this file here.'

  let fileIndex = $state(0)
  let shown = $state.raw<Shown>({ state: 'loading' })
  let zoomed = $state(false)
  /** On a phone the page gives way to results waiting to be checked, until it
   *  is asked to be large. */
  let large = $state(false)
  let openedId = ''

  const file = $derived(
    doc && doc.files.length > 0
      ? (doc.files[Math.min(fileIndex, doc.files.length - 1)] ?? null)
      : null,
  )
  /** Which file is on the page. A string, so it only changes when the file
   *  does, and a re-read of the document does not load it all again. */
  const fileKey = $derived(doc && file ? `${doc.id}/${file.file}` : '')

  $effect(() => {
    const id = doc?.id ?? ''
    if (id === openedId) return
    openedId = id
    fileIndex = 0
    zoomed = false
    large = false
  })

  function viewKind(f: DocFile): 'pdf' | 'image' | 'other' {
    const mime = f.mime.toLowerCase()
    if (mime === 'application/pdf' || /\.pdf$/i.test(f.name)) return 'pdf'
    if (mime.startsWith('image/') || /\.(png|jpe?g|gif|webp|bmp|avif)$/i.test(f.name)) {
      return 'image'
    }
    return 'other'
  }

  $effect(() => {
    const key = fileKey
    if (key === '') return
    const target = untrack(() => (doc && file ? { d: doc, f: file } : null))
    if (!target) return
    let gone = false
    shown = { state: 'loading' }
    void (async () => {
      try {
        const url = untrack(() => health.documentFileUrl(target.d, target.f.file))
        if (url === '') throw new Error('no address')
        const how = viewKind(target.f)
        let next: Shown
        if (how === 'image') {
          next = { state: 'image', url }
        } else if (how === 'pdf') {
          next = { state: 'pdf', data: await fetchWhole(url) }
        } else {
          next = { state: 'other' }
        }
        if (!gone) shown = next
      } catch {
        if (!gone) shown = { state: 'failed', reason: COULD_NOT }
      }
    })()
    return () => {
      gone = true
    }
  })

  function failed(reason: string) {
    shown = { state: 'failed', reason }
  }

  /** On a phone a press on a picture opens it over the whole screen, to look
   *  closer, with the document's other pictures a swipe apart. */
  function lookAt() {
    const d = doc
    if (!d || !file) return
    const images = d.files.filter((f) => viewKind(f) === 'image')
    pictures.show(
      images.map((f) => ({ src: health.documentFileUrl(d, f.file), alt: f.name })),
      images.findIndex((f) => f.file === file.file),
    )
  }

  // ── what a clinical record lists ─────────────────────────────────────

  const FEW = 25
  let allEntries = $state(false)
  const entries = $derived(doc ? (allEntries ? doc.fhir : doc.fhir.slice(0, FEW)) : [])

  const conditions = $derived(health.conditions)

  // What can be done with the document is in the action pane: straight above
  // it beside a pointer, floating at a phone's foot. Reading its results is
  // the one thing to do first while it has never been read; after that it is
  // one more thing that can be done. The details keep their own Revert and
  // Save.
  const readAction = $derived(
    doc && !waiting && doc.files.length > 0
      ? {
          id: 'read',
          label: readLabel,
          word: busyReading ? 'Reading…' : readLabel,
          icon: 'sparkle' as const,
          busy: busyReading,
          disabled: busyReading,
          run: () => void read(),
        }
      : null,
  )
  const unread = $derived(busyReading || doc?.extraction === 'none' || doc?.extraction === 'failed')
  const about = $derived(
    doc
      ? [docKindName(doc.kind), dateText(doc.date), doc.provider].filter(Boolean).join(' · ')
      : '',
  )
  const spec = $derived<ActionPaneSpec>({
    back: phone.on ? undefined : { label: 'Records', run: () => health.openDocument(null) },
    title: doc?.title || 'Untitled document',
    detail: about,
    main: unread ? readAction : null,
    voice: askByVoice(),
    actions: [
      !unread && readAction,
      doc && {
        id: 'delete',
        label: 'Delete this document',
        icon: 'trash',
        danger: true,
        run: () => health.deleteDocument(doc),
      },
    ],
  })

  // A phone says the title in the page's own large type; the bar has the way
  // back.
  inTopBar(() =>
    doc ? { back: { label: 'Records', run: () => health.openDocument(null) } } : null,
  )
</script>

{#if doc}
  <div class="doc" class:single={!file}>
    <DetailShell {spec} label="Actions for this document">
      {#if phone.on}
        <header class="top">
          <div class="pane-titles">
            <h2 class="pane-title">{doc.title || 'Untitled document'}</h2>
            <span class="pane-sub">{about}</span>
          </div>
        </header>
      {/if}

      <div class="cols" class:review={pending > 0} class:single={!file}>
        {#if file}
          <section class="page" class:large aria-label="The document">
            {#if doc.files.length > 1}
              <div class="filters files" role="tablist" aria-label="Files in this document">
                {#each doc.files as f, i (f.file)}
                  <button
                    class="filter"
                    class:on={file.file === f.file}
                    role="tab"
                    aria-selected={file.file === f.file}
                    title="{f.name} · {humanBytes(f.size)}"
                    onclick={() => (fileIndex = i)}
                  >
                    <span class="file-name">{f.name}</span>
                  </button>
                {/each}
              </div>
            {/if}

            <div class="stage">
              {#if shown.state === 'loading'}
                <Loading label="Opening…" />
              {:else if shown.state === 'failed'}
                <p class="quiet">{shown.reason}</p>
              {:else if shown.state === 'other'}
                <p class="quiet">This kind of file can’t be shown here.</p>
              {:else if shown.state === 'image'}
                <div class="picture-wrap">
                  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions -->
                  <img
                    class="picture"
                    class:zoomed
                    src={shown.url}
                    alt={file.name}
                    onerror={() => failed('Can’t show this picture here.')}
                    onclick={() => phone.on && lookAt()}
                  />
                </div>
              {:else}
                <div class="reader">
                  <PdfView data={shown.data} onfail={failed} />
                </div>
              {/if}
              {#if shown.state === 'image' || (phone.on && pending > 0)}
                <div class="pills">
                  {#if phone.on && pending > 0}
                    <button class="pill" aria-pressed={large} onclick={() => (large = !large)}>
                      {large ? 'Smaller page' : 'Larger page'}
                    </button>
                  {/if}
                  {#if shown.state === 'image'}
                    <button class="pill" onclick={() => (zoomed = !zoomed)}>
                      {zoomed ? 'Fit to the window' : 'Actual size'}
                    </button>
                  {/if}
                </div>
              {/if}
            </div>
          </section>
        {/if}

        <div class="side">
          {#if pending > 0}
            <HealthLabReview {doc} />
          {/if}

          {#if !waiting && doc.files.length > 0}
            <section class="block" aria-labelledby="read-head">
              <span class="eyebrow" id="read-head">Lab results</span>
              {#if doc.extraction === 'failed' && !busyReading}
                <p class="error" role="alert">
                  {doc.extractionError || 'Couldn’t read the document. Try again.'}
                </p>
              {:else if busyReading}
                <p class="state" role="status">
                  <Icon name="refresh" size={14} />
                  Reading the document. This can take a minute.
                </p>
              {:else if doc.extraction === 'proposed'}
                <p class="state">
                  <Icon name="info" size={14} />
                  No lab results found in this document.
                </p>
              {:else if doc.extraction === 'done'}
                <p class="state">
                  <Icon name="tick" size={14} />
                  Results from this document are saved under Lab results.
                </p>
              {:else}
                <p class="hint">
                  Jatayu can read the results off the page. You check them before they’re saved.
                </p>
              {/if}
              <p class="hint small">
                Reading sends this document’s text or page images to your AI provider.
              </p>
            </section>
          {/if}

          <form
            class="block"
            aria-labelledby="details-head"
            onsubmit={(e) => {
              e.preventDefault()
              void save()
            }}
          >
            <span class="eyebrow" id="details-head">Details</span>
            <div class="props">
              <Prop label="Title" for="doc-title">
                <input id="doc-title" class="field-quiet" bind:value={title} autocomplete="off" />
              </Prop>
              <Prop label="Kind" for="doc-kind">
                <select id="doc-kind" class="field-quiet" bind:value={kind}>
                  {#each KINDS as k (k)}
                    <option value={k}>{docKindName(k)}</option>
                  {/each}
                </select>
              </Prop>
              {#if hasDate}
                <Prop label="Date on it" for="doc-date">
                  <DateField
                    id="doc-date"
                    class="field-quiet"
                    bind:value={date}
                    max={todayIso()}
                    bind:open={dateOpen}
                  />
                </Prop>
              {/if}
              {#if hasProvider}
                <Prop label="Provider" for="doc-provider">
                  <input
                    id="doc-provider"
                    class="field-quiet"
                    bind:value={provider}
                    placeholder="Clinic, hospital or lab"
                    autocomplete="off"
                  />
                </Prop>
              {/if}
              {#if conditions.length > 0}
                <Prop label="About" tall>
                  <div class="conds" role="group" aria-label="About these conditions">
                    {#each conditions as c (c.id)}
                      <label class="check">
                        <input
                          type="checkbox"
                          checked={conditionIds.includes(c.id)}
                          onchange={() => toggle(c.id)}
                        />
                        <span>{c.name}</span>
                      </label>
                    {/each}
                  </div>
                </Prop>
              {/if}
            </div>

            {#if !hasDate || !hasProvider}
              <button
                type="button"
                class="btn btn-sm add-fact"
                aria-haspopup="menu"
                onclick={(e) =>
                  menu.show(e, [
                    ...(hasDate ? [] : [{ label: 'Date on it', run: () => void add('date') }]),
                    ...(hasProvider
                      ? []
                      : [{ label: 'Provider', run: () => void add('provider') }]),
                  ])}
              >
                Add…
              </button>
            {/if}

            <label>
              <span class="field-label">Notes</span>
              <textarea class="field" rows="3" bind:value={notes}></textarea>
            </label>

            <div class="save">
              <button type="button" class="btn" disabled={!dirty || saving} onclick={load}>
                Revert
              </button>
              <button class="btn btn-primary" type="submit" disabled={!dirty || saving}>
                {saving ? 'Saving…' : 'Save changes'}
              </button>
            </div>
          </form>

          {#if doc.fhir.length > 0}
            <section class="block" aria-labelledby="fhir-head">
              <span class="eyebrow" id="fhir-head">From your provider</span>
              <p class="hint">Shown as it was sent.</p>
              <ul class="fhir">
                {#each entries as e, i (i)}
                  <li>
                    <span class="fhir-type">{e.resourceType}</span>
                    <span class="fhir-name">{e.display}</span>
                    {#if e.value}<span class="fhir-value">{e.value}</span>{/if}
                    {#if e.date}<span class="fhir-date">{dateText(e.date)}</span>{/if}
                  </li>
                {/each}
              </ul>
              {#if doc.fhir.length > FEW}
                <div>
                  <button class="btn btn-sm" onclick={() => (allEntries = !allEntries)}>
                    {allEntries ? 'Show fewer' : `Show all ${doc.fhir.length.toLocaleString()}`}
                  </button>
                </div>
              {/if}
            </section>
          {/if}

          <!-- What a connector sent (a FHIR resource's JSON, an ECG's CSV) is
             the record's own data, not a page: nothing here draws it, but it
             can be saved and opened elsewhere, as it arrived. -->
          {#if doc.source}
            <section class="block" aria-labelledby="source-head">
              <span class="eyebrow" id="source-head">Original file</span>
              <p class="hint">
                <button
                  class="source-file"
                  title={saveWord}
                  onclick={() => doc.source && void saveOriginal(doc.source.blob, doc.source.name)}
                >
                  {doc.source.name}
                </button>
                · {humanBytes(doc.source.size)}
              </p>
            </section>
          {/if}
        </div>
      </div>
    </DetailShell>
  </div>
{/if}

<style>
  .source-file {
    color: var(--accent);
    text-decoration: underline;
    overflow-wrap: anywhere;
  }
  :global([data-phone]) .source-file {
    min-height: 44px;
  }
  .doc {
    height: 100%;
    flex: 1;
    min-width: 0;
    min-height: 0;
    display: flex;
    flex-direction: column;
    container-type: inline-size;
    /* This page fills its pane: its row starts where the columns do. */
    --page-pad: var(--sp-4);
  }
  /* A document with no file to show is one column, in the middle, and the row
     over it stands on the same edges. */
  :global(:root:not([data-phone])) .doc.single {
    --page-pad: max(var(--sp-4), calc((100% - var(--page-narrow)) / 2));
  }

  .top {
    flex: none;
    display: flex;
    align-items: center;
    gap: var(--sp-3);
    padding: var(--sp-2) var(--sp-4) var(--sp-3) var(--sp-4);
  }
  .cols {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
    grid-template-rows: minmax(0, 1fr);
    gap: var(--sp-5);
    padding: 0 var(--sp-4) var(--sp-4);
  }
  .cols.review {
    grid-template-columns: minmax(0, 1fr) minmax(0, 1.2fr);
  }
  .cols.single {
    grid-template-columns: minmax(0, var(--page-narrow));
  }
  :global(:root:not([data-phone])) .cols.single {
    justify-content: center;
  }
  :global(:root:not([data-phone])) .cols.single .side {
    padding-right: 0;
  }

  .page {
    min-width: 0;
    min-height: 0;
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
  }
  .files {
    align-self: flex-start;
    max-width: 100%;
    justify-content: flex-start;
  }
  .file-name {
    max-width: 14em;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .stage {
    position: relative;
    flex: 1;
    min-height: 0;
    display: flex;
    border-radius: var(--radius);
    background: var(--bg-sunken);
    overflow: hidden;
  }
  .stage :global(.wait) {
    color: var(--fg-subtle);
  }
  .quiet {
    margin: auto;
    padding: var(--sp-6);
    text-align: center;
    color: var(--fg-subtle);
  }
  .reader {
    flex: 1;
    min-width: 0;
    padding-top: var(--sp-2);
  }
  .picture-wrap {
    flex: 1;
    min-width: 0;
    overflow: auto;
    padding: var(--sp-3) var(--sp-3) 64px;
  }
  .picture {
    display: block;
    max-width: 100%;
    margin: 0 auto;
    background: #ffffff;
    border-radius: 2px;
    box-shadow: var(--shadow);
  }
  .picture.zoomed {
    max-width: none;
  }
  .pills {
    position: absolute;
    left: 50%;
    bottom: var(--sp-3);
    translate: -50% 0;
    display: flex;
    gap: var(--sp-2);
    white-space: nowrap;
  }
  .pill {
    height: 32px;
    padding: 0 var(--sp-4);
    border-radius: var(--radius-pill);
    background: var(--float);
    color: var(--fg);
    font-size: var(--text-sm);
    font-weight: 500;
    box-shadow: var(--shadow);
  }
  .pill:hover {
    color: var(--accent);
  }

  .side {
    min-width: 0;
    min-height: 0;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: var(--sp-6);
    padding-right: var(--sp-2);
    padding-bottom: var(--fab-clear);
    container-type: inline-size;
  }
  .block {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    min-width: 0;
  }
  .hint {
    margin: 0;
  }
  .hint.small {
    font-size: var(--text-xs);
  }
  .state {
    display: flex;
    align-items: baseline;
    gap: var(--sp-2);
    margin: 0;
    font-size: var(--text-sm);
    line-height: var(--leading-normal);
    color: var(--fg-muted);
  }
  .state :global(svg) {
    translate: 0 2px;
  }
  .error {
    margin: 0;
  }

  label {
    min-width: 0;
  }
  .conds {
    display: flex;
    flex-direction: column;
    padding-inline: calc(var(--sp-2) + 1px);
  }
  .check {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    min-height: var(--ctl);
    font-size: var(--text-base);
    cursor: pointer;
  }
  .add-fact {
    align-self: flex-start;
    margin-top: calc(-1 * var(--sp-2));
  }
  .save {
    display: flex;
    justify-content: flex-end;
    gap: var(--sp-2);
  }

  .fhir {
    margin: 0;
    padding: 0;
    list-style: none;
    display: flex;
    flex-direction: column;
  }
  .fhir li {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: var(--sp-1) var(--sp-3);
    padding: var(--sp-2) 0;
    border-top: 1px solid var(--border);
    font-size: var(--text-sm);
  }
  .fhir-type {
    flex: none;
    min-width: 7em;
    font-size: var(--text-xs);
    color: var(--fg-subtle);
  }
  .fhir-name {
    flex: 1 1 12em;
    min-width: 0;
    color: var(--fg);
    overflow-wrap: anywhere;
  }
  .fhir-value {
    color: var(--fg-muted);
    font-variant-numeric: tabular-nums;
  }
  .fhir-date {
    color: var(--fg-subtle);
    font-size: var(--text-xs);
  }

  /* Narrow: the page above, the details under it, the whole column
     scrolling rather than each half. */
  @container (max-width: 760px) {
    .cols,
    .cols.review {
      grid-template-columns: minmax(0, 1fr);
      grid-template-rows: none;
      grid-auto-rows: auto;
      align-content: start;
      overflow-y: auto;
    }
    .page {
      height: min(70vh, 640px);
    }
    .side {
      overflow: visible;
    }
  }

  /* ── A phone ────────────────────────────────────────────────────────
     A page of its own: the title across the top, the document as tall as
     a phone's screen allows, and the details a finger can fill in. */
  :global([data-phone]) .top {
    padding: var(--sp-4) var(--sp-3) var(--sp-2);
  }
  :global([data-phone]) .top .pane-titles {
    padding-inline: var(--sp-2);
  }
  :global([data-phone]) .top .pane-title {
    white-space: normal;
  }
  :global([data-phone]) .cols {
    padding-inline: var(--sp-3);
    gap: var(--sp-4);
  }
  /* The last of the column, Save, scrolls clear of the floating bar. */
  /* The details as tall as they are: a row of `auto` in a grid of fixed
     height is cut to what is left of it, and what ran over was not the
     scroll's to reach (Save ended under the floating bar). */
  :global([data-phone]) .cols {
    grid-auto-rows: max-content;
  }
  :global([data-phone]) .side {
    padding-bottom: var(--fab-clear);
  }
  :global([data-phone]) .page {
    height: min(62dvh, 640px);
  }
  :global([data-phone]) .cols.review .page:not(.large) {
    height: 30dvh;
  }
  :global([data-phone]) .conds {
    align-items: flex-end;
    padding-inline: 0;
  }
  :global([data-phone]) .check {
    min-height: 44px;
  }
  /* A PDF has its zoom bar at the foot, so ours go to the head of the page. */
  :global([data-phone]) .pills {
    top: var(--sp-3);
    bottom: auto;
  }
  :global([data-phone]) .picture-wrap {
    padding: 64px var(--sp-3) var(--sp-3);
  }
  :global([data-phone]) .pill {
    height: 40px;
  }
  :global([data-phone]) .save {
    flex-wrap: wrap;
  }
</style>
