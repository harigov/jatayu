<!--
  The transcript: a collapsible panel below a meeting note's body.
  `getTranscript` returns nothing for an ordinary note, so a note without one
  never grows this panel at all -- see the parent's own `{#if}`.

  One colour per speaker, the house rule (`meetings-format.ts`'s
  `speakerColor`) applied to a person instead of an area. Naming an "Unknown"
  speaker offers the event's attendees first, because in a two- or three-
  person call that is almost always the right guess, and free text for
  whoever it is not.
-->
<script lang="ts">
  import { api } from '../../lib/api'
  import { growth } from '../../lib/assistant/growth.svelte'
  import { dbLabel, shareLabel, talkLine, voiceDetail } from '../../lib/assistant/growth-format'
  import { plural } from '../../lib/format'
  import { PACE_TITLE, paceLabel } from '../../lib/meetings/speaking-format'
  import {
    formatOffset,
    quietSpeakers,
    speakerColor,
    speakerNameStyle,
  } from '../../lib/meetings/meetings-format'
  import { phone } from '../../lib/phone/phone.svelte'
  import { menu } from '../../lib/ui/menu.svelte'
  import { measures } from '../../lib/trackers/measures.svelte'
  import { meetings } from '../../lib/meetings/meetings.svelte'
  import { notes } from '../../lib/notes/notes.svelte'
  import { templates as templateStore } from '../../lib/meetings/templates.svelte'
  import type {
    EventRef,
    NoteId,
    RecordingId,
    Segment,
    Speaker,
    Transcript,
    Voice,
  } from '../../lib/types'
  import ConfirmDialog from '../ui/ConfirmDialog.svelte'
  import GrowthHint from './GrowthHint.svelte'
  import Icon from '../ui/Icon.svelte'
  import Loading from '../ui/Loading.svelte'
  import SpeakingSummary from './SpeakingSummary.svelte'

  let {
    noteId,
    onreplacebody,
  }: {
    noteId: NoteId
    /** Applies a proposed markdown body to the note, after confirmation. */
    /** `null` while the note is not to be written in: there is then no
     *  rewriting its summary. */
    onreplacebody: ((markdown: string) => void) | null
  } = $props()

  let transcript = $state<Transcript | null>(null)
  let loading = $state(true)
  let expanded = $state(false)
  let query = $state('')
  let event = $state<EventRef | null | undefined>(undefined)
  let copiedAt = $state<number | null>(null)

  let namingKey = $state<number | null>(null)
  let nameDraft = $state('')

  let offerRewrite = $state(false)
  let rewriting = $state(false)
  let rewriteTemplateId = $state<string | null>(null)
  let rewriteError = $state<string | null>(null)
  let rewritePreview = $state<string | null>(null)
  /** The body's shape when Preview was last requested -- see `applyRewrite`. */
  let previewBodySnapshot = $state<string | null>(null)
  /** Showing because Replace would clobber edits made since that snapshot. */
  let confirmReplaceLossy = $state(false)

  $effect(() => {
    void load(noteId)
  })

  // The person's own part in this call, and any feedback about it: private to
  // them, so it is drawn small and says so. Read once per note, and only when
  // there is a transcript to read it from (the panel does not exist without
  // one), which also means the vault is open.
  let talk = $state<string | null>(null)
  let talkFor: NoteId | null = null
  $effect(() => {
    const id = noteId
    if (!transcript || talkFor === id) return
    talkFor = id
    talk = null
    if (growth.supported) void growth.load()
    api
      .talkStats(id)
      .then((stats) => {
        if (id === noteId) talk = stats ? talkLine(stats) : null
      })
      .catch(() => {})
  })
  const feedback = $derived(growth.forMeeting(noteId))

  // Each speaker's share of the words, and level, shown on their chip. Asked
  // for again whenever the transcript is, since naming a speaker changes it;
  // only the newest answer for the open note counts. Without one the chips
  // are just names, so a failure is let go.
  let voices = $state<Voice[]>([])
  let voicesAsked = 0
  const voiceByKey = $derived(new Map(voices.map((v) => [v.key, v])))
  const ownUsualDb = $derived(voices.find((v) => v.you)?.level?.usualDb)
  // This window's own naming of a voice raises no change for it to see, and
  // changes whose lines are whose.
  let namings = $state(0)

  async function loadVoices(id: NoteId) {
    const asked = ++voicesAsked
    try {
      const v = await api.meetingVoices(id)
      if (id === noteId && asked === voicesAsked) voices = v
    } catch {
      // Keep what is on screen.
    }
  }

  // The transcript is written, rewritten and renamed by the pipeline while
  // this panel may be open on its note: a draft note has none at first. A
  // change refetches it quietly -- not `load`, which also clears a half-typed
  // name, a rewrite preview and the search box.
  let seenRevision = meetings.transcriptRevision
  $effect(() => {
    const revision = meetings.transcriptRevision
    if (revision === seenRevision) return
    seenRevision = revision
    void refetch(noteId)
  })

  async function refetch(id: NoteId) {
    try {
      const t = await api.getTranscript(id)
      if (id !== noteId) return
      const first = transcript === null
      transcript = t
      if (first && t) loading = false
      if (t) void loadVoices(id)
      if (t?.recordingId && event === undefined) {
        const r = await api.getRecording(t.recordingId)
        if (id === noteId) event = r.event ?? null
      }
    } catch {
      // Keep what is on screen; the next change tries again.
    }
  }

  async function load(id: NoteId) {
    loading = true
    // Every bit of state below belongs to whichever note was open when it
    // was set -- a rewrite preview drafted against note A, a speaker still
    // mid-naming, a search still typed into the box. None of it means
    // anything once `noteId` points somewhere else, and left alone it used
    // to survive the switch: "Replace body" from a preview written for the
    // call just closed could land in the diary entry opened after it. See
    // this panel's own review notes on why every one of these needs a line
    // here, not just `transcript`/`event`.
    transcript = null
    voices = []
    event = undefined
    query = ''
    copiedAt = null
    namingKey = null
    nameDraft = ''
    offerRewrite = false
    rewriting = false
    rewriteTemplateId = null
    rewriteError = null
    rewritePreview = null
    previewBodySnapshot = null
    confirmReplaceLossy = false
    try {
      const t = await api.getTranscript(id)
      // The note changed again while this was in flight -- a result for the
      // note this panel no longer shows. Applying it now would be exactly
      // the stale-response bug this whole reset exists to close.
      if (id !== noteId) return
      transcript = t
      if (t) void loadVoices(id)
    } catch {
      if (id !== noteId) return
      transcript = null
    }
    loading = false
    const recordingId: RecordingId | null | undefined = transcript?.recordingId
    if (recordingId) {
      try {
        const r = await api.getRecording(recordingId)
        if (id !== noteId) return
        event = r.event ?? null
      } catch {
        if (id !== noteId) return
        event = null
      }
    }
  }

  /** Unnamed voices with next to nothing to say, behind one toggle. */
  const quiet = $derived(quietSpeakers(transcript?.speakers ?? [], transcript?.segments ?? []))
  let showQuiet = $state(false)
  const quietLabel = $derived(
    showQuiet ? 'Hide quieter speakers' : `Show ${plural(quiet.size, 'quieter speaker')}`,
  )
  const chipSpeakers = $derived(
    (transcript?.speakers ?? []).filter(
      (s) => showQuiet || !quiet.has(s.key) || namingKey === s.key,
    ),
  )

  const speakerById = $derived(new Map((transcript?.speakers ?? []).map((s) => [s.key, s])))

  const shownSegments = $derived.by(() => {
    const segs = transcript?.segments ?? []
    const q = query.trim().toLowerCase()
    if (!q) return segs
    return segs.filter((s) => s.text.toLowerCase().includes(q))
  })

  function labelOf(speaker: Speaker | undefined): string {
    if (!speaker) return 'Unknown'
    return speaker.label
  }

  async function copyLine(seg: Segment) {
    const speaker = speakerById.get(seg.speaker)
    const line = `${formatOffset(seg.startMs)} ${labelOf(speaker)}: ${seg.text}`
    try {
      await navigator.clipboard.writeText(line)
      copiedAt = seg.startMs
      setTimeout(() => {
        if (copiedAt === seg.startMs) copiedAt = null
      }, 1200)
    } catch {
      // No clipboard permission -- nothing this panel can do about it, and
      // not worth a banner over a note.
    }
  }

  // On a phone a tap is how a page is scrolled and read, so there copying is in
  // the line's long-press menu rather than on the tap.
  function lineMenu(e: MouseEvent, seg: Segment) {
    if (!phone.on) return
    menu.show(e, [{ label: 'Copy line', icon: 'copy', run: () => void copyLine(seg) }])
  }

  function startNaming(key: number) {
    namingKey = key
    nameDraft = ''
  }

  async function confirmName(name: string) {
    if (namingKey === null || !transcript || !name.trim()) return
    const key = namingKey
    const requestedFor = noteId
    namingKey = null
    try {
      const t = await api.nameSpeaker({ noteId, speakerKey: key, name: name.trim() })
      // The note changed while this was in flight -- a rename for a
      // transcript this panel no longer shows.
      if (requestedFor !== noteId) return
      transcript = t
      namings += 1
      offerRewrite = true
      void loadVoices(requestedFor)
    } catch (e) {
      // The chip did the asking; a failed rename is quiet enough to retry.
      console.error(e)
    }
  }

  void meetings.load()
  void templateStore.load()
  // Offered for meetings first; anything else after, since a template meant
  // for the journal can still shape a call's notes if somebody wants it to.
  const templates = $derived([
    ...templateStore.for('meetings'),
    ...templateStore.all.filter((t) => !t.uses.includes('meetings')),
  ])

  function openRewrite() {
    offerRewrite = false
    rewriteError = null
    rewritePreview = null
    previewBodySnapshot = null
    rewriteTemplateId =
      rewriteTemplateId ?? meetings.view?.settings.defaultTemplate ?? templates[0]?.id ?? null
  }

  /** The note's body right now, as a plain value cheap to compare later --
   *  see `applyRewrite`. `notes.syncBody()` first, because `notes.open.body`
   *  otherwise lags the editor until the next save (see `DocBinding`'s own
   *  doc); comparing a stale copy would never see an edit that happened to
   *  land inside the same tick as a save already had. */
  function bodySnapshot(): string {
    notes.syncBody()
    return JSON.stringify(notes.open?.body ?? null)
  }

  async function runRewrite() {
    if (!rewriteTemplateId) return
    const requestedFor = noteId
    const templateId = rewriteTemplateId
    previewBodySnapshot = bodySnapshot()
    rewriting = true
    rewriteError = null
    try {
      const preview = await api.rewriteMeetingNote(requestedFor, templateId)
      // The note changed while this was in flight -- a preview written
      // against a body this panel no longer shows. `NotesView`'s
      // `replaceBodyFromMarkdown` would apply it to whatever is open *now*,
      // which is exactly the cross-note mixup this guard exists to stop.
      if (requestedFor !== noteId) return
      rewritePreview = preview
    } catch (e) {
      if (requestedFor !== noteId) return
      rewriteError = e instanceof Error ? e.message : String(e)
    } finally {
      if (requestedFor === noteId) rewriting = false
    }
  }

  /**
   * "Replace body": if the note has not been touched since Preview was
   * requested, apply it straight away, exactly as before. If it has --
   * typing continued, a tag or the title changed the body some other way --
   * ask first, the same `ConfirmDialog` pattern `NotesView`'s own delete
   * uses, because replacing now would silently throw those edits away.
   */
  function applyRewrite() {
    if (!rewritePreview) return
    if (previewBodySnapshot !== null && bodySnapshot() !== previewBodySnapshot) {
      confirmReplaceLossy = true
      return
    }
    commitRewrite()
  }

  function commitRewrite() {
    if (rewritePreview) onreplacebody?.(rewritePreview)
    rewritePreview = null
    rewriteTemplateId = null
    previewBodySnapshot = null
    confirmReplaceLossy = false
  }
</script>

{#snippet part(voice: Voice | undefined)}
  {#if voice}
    {@const pace = paceLabel(voice.pace)}
    <span class="share">{shareLabel(voice)}</span>
    {#if pace}<span class="share" title={PACE_TITLE}>{pace}</span>{/if}
    {#if voice.level}<span class="share">{dbLabel(voice.level.medianDb)}</span>{/if}
  {/if}
{/snippet}

{#if loading}
  <Loading label="Loading the transcript…" />
{:else if transcript}
  <section class="panel">
    {#if talk || feedback}
      <div class="for-you" title="Only you see this">
        <span class="eyebrow">For you</span>
        {#if talk}<span class="talk">{talk}</span>{/if}
        {#if feedback}<GrowthHint note={feedback} labelled={false} />{/if}
      </div>
    {/if}
    <SpeakingSummary
      {noteId}
      revision={meetings.transcriptRevision + measures.revision + namings}
      usualDb={ownUsualDb}
    />
    <button class="head" onclick={() => (expanded = !expanded)} aria-expanded={expanded}>
      <Icon name="chevron" size={14} weight={1.6} />
      <span class="title">Transcript</span>
      <span class="count">{plural(transcript.segments.length, 'line')}</span>
    </button>

    {#if expanded}
      <div class="body">
        <div class="chips">
          {#each chipSpeakers as s (s.key)}
            {@const style = speakerNameStyle(s.how)}
            {@const voice = voiceByKey.get(s.key)}
            <span
              class="chip"
              style="--c: {speakerColor(s.key, s.how.type === 'owner')}"
              title={voice?.level || paceLabel(voice?.pace) ? voiceDetail(voice!) : undefined}
            >
              <span class="swatch" aria-hidden="true"></span>
              {#if style === 'unknown'}
                <span class="name">{s.label}</span>
                {@render part(voice)}
                {#if namingKey === s.key}
                  <span class="who">
                    {#each event?.attendees ?? [] as a (a)}
                      <button class="option" onclick={() => void confirmName(a)}>{a}</button>
                    {/each}
                    <input
                      class="who-input"
                      bind:value={nameDraft}
                      placeholder="Name"
                      enterkeyhint="done"
                      onkeydown={(e) => e.key === 'Enter' && void confirmName(nameDraft)}
                    />
                    <button class="option" onclick={() => void confirmName(nameDraft)}>Set</button>
                  </span>
                {:else}
                  <button class="whois" onclick={() => startNaming(s.key)}>Who is this?</button>
                {/if}
              {:else if style === 'guessed'}
                <span class="name guessed">{s.label} <em>(guessed)</em></span>
                {@render part(voice)}
              {:else}
                <span class="name">{s.label}</span>
                {@render part(voice)}
              {/if}
            </span>
          {/each}
          {#if quiet.size > 0}
            <button class="link" aria-expanded={showQuiet} onclick={() => (showQuiet = !showQuiet)}>
              {quietLabel}
            </button>
          {/if}
        </div>

        {#if offerRewrite && onreplacebody}
          <div class="offer">
            <span>Rewrite the summary now that this speaker has a name?</span>
            <button class="link" onclick={() => (offerRewrite = false)}>Not now</button>
            <button class="btn btn-outline btn-sm" onclick={openRewrite}>Rewrite summary</button>
          </div>
        {/if}

        <div class="toolbar">
          <div class="search">
            <Icon name="search" size={13} />
            <input placeholder="Search the transcript" bind:value={query} spellcheck="false" />
          </div>
          {#if !offerRewrite && onreplacebody}
            <button class="btn" onclick={openRewrite}>Rewrite summary…</button>
          {/if}
        </div>

        {#if rewriteTemplateId !== null || rewritePreview !== null}
          <div class="rewrite">
            {#if !rewritePreview}
              <label class="setting">
                <span>Template</span>
                <select bind:value={rewriteTemplateId}>
                  {#each templates as t (t.id)}
                    <option value={t.id}>{t.name}</option>
                  {/each}
                </select>
              </label>
              <div class="row">
                <button class="btn" onclick={() => (rewriteTemplateId = null)}>Cancel</button>
                <button
                  class="btn btn-primary"
                  disabled={rewriting}
                  onclick={() => void runRewrite()}
                >
                  {rewriting ? 'Writing…' : 'Preview'}
                </button>
              </div>
              {#if rewriteError}<p class="error">{rewriteError}</p>{/if}
            {:else}
              <p class="hint">This will replace the note’s text:</p>
              <pre class="preview">{rewritePreview}</pre>
              <div class="row">
                <button
                  class="btn"
                  onclick={() => {
                    rewritePreview = null
                    previewBodySnapshot = null
                  }}
                >
                  Cancel
                </button>
                <button class="btn btn-primary" onclick={applyRewrite}>Replace text</button>
              </div>
            {/if}
          </div>
        {/if}

        <ol class="lines">
          {#each shownSegments as seg (seg.startMs + '-' + seg.speaker)}
            {@const speaker = speakerById.get(seg.speaker)}
            <li>
              <button
                class="line"
                style="--c: {speakerColor(seg.speaker, speaker?.how.type === 'owner')}"
                onclick={() => {
                  if (!phone.on) void copyLine(seg)
                }}
                oncontextmenu={(e) => lineMenu(e, seg)}
              >
                <span class="swatch" aria-hidden="true"></span>
                <span class="time">{formatOffset(seg.startMs)}</span>
                <span class="who-name">{labelOf(speaker)}</span>
                <span class="text">{seg.text}</span>
                {#if copiedAt === seg.startMs}<span class="copied">Copied</span>{/if}
              </button>
            </li>
          {/each}
        </ol>
        {#if shownSegments.length === 0}
          <p class="hint">No lines match.</p>
        {/if}
      </div>
    {/if}
  </section>
{/if}

{#if confirmReplaceLossy}
  <ConfirmDialog
    title="Replace the note’s text?"
    detail="You edited the note after this preview. Replacing it loses those edits."
    confirmLabel="Replace anyway"
    onconfirm={commitRewrite}
    oncancel={() => (confirmReplaceLossy = false)}
  />
{/if}

<style>
  .for-you {
    display: flex;
    flex-direction: column;
    gap: var(--sp-1);
    padding: var(--sp-2) 0;
    font-size: var(--text-sm);
    color: var(--fg-muted);
  }
  .panel {
    margin-top: var(--sp-6);
    border-top: 1px solid var(--border);
    padding-top: var(--sp-4);
  }
  .head {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    color: var(--fg-muted);
  }
  .head :global(svg) {
    transition: rotate var(--fast) var(--ease);
  }
  .head[aria-expanded='true'] :global(svg) {
    rotate: 90deg;
  }
  :global([data-phone]) .head {
    min-height: 44px;
  }
  .title {
    font-weight: 600;
    color: var(--fg);
  }
  .count {
    color: var(--fg-subtle);
    font-size: var(--text-sm);
  }

  .body {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    margin-top: var(--sp-3);
  }

  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-2) var(--sp-4);
  }
  /* A share, a level and a pace are more than a phone's width holds beside a
     long name: they wrap inside the speaker's own line rather than push it off
     the page. */
  .chip {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 2px 6px;
    min-width: 0;
    max-width: 100%;
    font-size: var(--text-sm);
  }
  /* A name too long for the chip wraps beside its swatch, not under it. */
  .chip > .name {
    min-width: 0;
    max-width: calc(100% - 14px);
    overflow-wrap: anywhere;
  }
  .swatch {
    width: 8px;
    height: 8px;
    flex: none;
    border-radius: 50%;
    background: var(--c);
  }
  .share {
    white-space: nowrap;
    color: var(--fg-muted);
    font-size: var(--text-xs);
    font-variant-numeric: tabular-nums;
  }
  .name.guessed em {
    font-style: italic;
    color: var(--fg-subtle);
  }
  .whois {
    color: var(--accent);
    font-weight: 500;
  }
  .who {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px;
  }
  .option {
    padding: 2px 6px;
    border-radius: var(--radius-sm);
    background: var(--bg-hover);
    font-size: var(--text-xs);
  }
  .who-input {
    width: 8rem;
    height: 22px;
    padding: 0 6px;
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
    background: var(--bg-raised);
  }

  .offer {
    display: flex;
    align-items: center;
    gap: var(--sp-3);
    padding: var(--sp-2) var(--sp-3);
    border-radius: var(--radius);
    background: var(--bg-hover);
    font-size: var(--text-sm);
  }
  .offer span:first-child {
    flex: 1;
    min-width: 0;
  }
  .link {
    color: var(--accent);
    font-size: var(--text-sm);
  }

  .toolbar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--sp-3);
  }
  .search {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    flex: 1 1 12rem;
    min-width: 0;
    max-width: 320px;
    height: 30px;
    padding: 0 var(--sp-2);
    border-radius: var(--radius-sm);
    background: var(--bg-hover);
    color: var(--fg-faint);
  }
  .search input {
    flex: 1;
    min-width: 0;
    border: 0;
    background: none;
    color: var(--fg);
    font-size: var(--text-sm);
  }
  .search input:focus {
    outline: none;
  }

  .rewrite {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
  }
  .setting {
    display: flex;
    flex-direction: column;
    gap: var(--sp-1);
  }
  .setting select {
    padding: var(--sp-2);
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--bg-raised);
    color: var(--fg);
  }
  .row {
    display: flex;
    justify-content: flex-end;
    gap: var(--sp-2);
  }
  .error {
    color: var(--danger);
    font-size: var(--text-sm);
  }
  pre.preview {
    max-height: 240px;
    overflow: auto;
    padding: var(--sp-3);
    border: 1px solid var(--border);
    border-radius: var(--radius);
    font-family: var(--font-mono);
    font-size: var(--text-xs);
    white-space: pre-wrap;
  }

  .lines {
    display: flex;
    flex-direction: column;
    gap: 2px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .line {
    display: flex;
    align-items: baseline;
    gap: var(--sp-2);
    width: 100%;
    padding: var(--sp-1) var(--sp-2);
    border-radius: var(--radius-sm);
    text-align: left;
  }
  .line:hover {
    background: var(--bg-hover);
  }
  .line .swatch {
    align-self: center;
  }
  .time {
    flex: none;
    color: var(--fg-subtle);
    font-size: var(--text-xs);
    font-variant-numeric: tabular-nums;
  }
  .who-name {
    flex: 0 1 auto;
    min-width: 0;
    max-width: 40%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--fg);
    font-size: var(--text-sm);
    font-weight: 600;
  }
  .text {
    flex: 1;
    min-width: 0;
    color: var(--fg);
    font-size: var(--text-base);
    line-height: var(--leading-normal);
  }
  .copied {
    flex: none;
    color: var(--fg-subtle);
    font-size: var(--text-xs);
  }

  .hint {
    color: var(--fg-subtle);
    font-size: var(--text-sm);
  }

  /* Naming a speaker, and what is beside it, for a finger: a near miss here
     names the voice as the wrong person. */
  :global([data-phone]) .who {
    gap: var(--sp-2);
  }
  :global([data-phone]) .option,
  :global([data-phone]) .whois,
  :global([data-phone]) .link {
    min-width: 40px;
    min-height: 40px;
  }
  :global([data-phone]) .option {
    padding: 0 var(--sp-3);
    font-size: var(--text-sm);
  }
  :global([data-phone]) .who-input,
  :global([data-phone]) .search {
    height: 40px;
  }
  :global([data-phone]) .line {
    min-height: 40px;
  }
</style>
