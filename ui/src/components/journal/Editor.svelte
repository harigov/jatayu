<script lang="ts">
  // The journal's page: the day, the title, what the day recorded in numbers,
  // and a Delete button. The text itself is `RichText`, which the notes app
  // draws too -- so a photograph dropped into an entry and a photograph
  // dropped into a note go through one media path and one set of caret bugs.
  import { details, phone } from '../../lib/phone/phone.svelte'
  import { inTopBar } from '../../lib/ui/topbar.svelte'
  import { swipeBetween } from '../../lib/ui/swipe-between'
  import { Selection } from '@tiptap/pm/state'
  import DetailShell from '../ui/DetailShell.svelte'
  import { askByVoice } from '../../lib/ui/action-pane.svelte'
  import type { ActionPaneSpec } from '../../lib/ui/action-pane'
  import { onDestroy, untrack } from 'svelte'
  import { app, handle } from '../../lib/state.svelte'
  import { insertFilled, templates } from '../../lib/meetings/templates.svelte'
  import { longDate, plural, relativeTime } from '../../lib/format'
  import { documentToMarkdown, type PMNode } from '../../lib/editor/markdown-copy'
  import RichText from '../editor/RichText.svelte'
  import { fitTitle } from '../../lib/editor/fit-title'
  import Toolbar from '../editor/Toolbar.svelte'
  import type { Editor as TipTapEditor } from '@tiptap/core'
  import EntryMeta from './EntryMeta.svelte'
  import PlanBar from './PlanBar.svelte'
  import TrackerStrip from '../trackers/TrackerStrip.svelte'
  import EmptyState from '../ui/EmptyState.svelte'
  import Icon from '../ui/Icon.svelte'
  import ConfirmDialog from '../ui/ConfirmDialog.svelte'
  import type {
    Attachment,
    Entry,
    PracticeSource,
    QuickReading,
    RichDoc,
    Template,
  } from '../../lib/types'
  import { api } from '../../lib/api'
  import { ask, quick, slot } from '../../lib/assistant/quick.svelte'
  import { tracking } from '../../lib/trackers/tracking.svelte'
  import Suggestions from '../ui/Suggestions.svelte'

  let editor = $state<TipTapEditor | null>(null)
  let rich = $state<{ insertDroppedFiles: (files: File[]) => void } | null>(null)
  /** Whether the press under way began in the empty room, not in the writing. */
  let pressedBlank = false
  let words = $state(0)
  let dropping = $state(false)
  /** The file being written to the vault, if any. See `RichText`. */
  let storing = $state<string | null>(null)
  let confirmingDelete = $state(false)

  const entry = $derived(app.entry)
  const inPlans = $derived(app.journals.some((j) => j.id === entry?.journalId && j.plans))

  // On a phone the entry is a page over the list, and its way back is the top
  // bar's. The page names itself in large type. What can be done with the
  // entry is the action pane's; writing is the main thing, and puts the caret
  // at the end in the press itself so that a phone raises its keyboard.
  inTopBar(() =>
    phone.on && details.isOpen('journal')
      ? { back: { label: 'Entries', run: () => details.close('journal') } }
      : null,
  )

  // On a phone the page turns sideways to the entries beside it, as the list
  // has them: newest first, so the next one is the newer. A search's results
  // are another list, and not this one to turn through.
  let canvas = $state<HTMLDivElement | null>(null)
  const place = $derived(
    app.query.trim() ? -1 : app.entries.findIndex((e) => e.id === app.selectedEntry),
  )
  const newer = $derived(app.entries[place - 1]?.id)
  const older = $derived(place < 0 ? undefined : app.entries[place + 1]?.id)

  async function turnTo(id: string) {
    // A title offered for the page being left is not for the next one.
    title = ''
    await app.openEntry(id)
    canvas?.scrollTo({ top: 0 })
  }

  /** Not while it is being written in: a drag there is the caret's. */
  function notWriting(): boolean {
    const at = document.activeElement
    return !(at instanceof HTMLElement && (at.isContentEditable || at.tagName === 'TEXTAREA'))
  }

  /** The caret to the end of the text and the focus into it, both at once: the
   *  editor's own `focus('end')` waits a frame, which a phone no longer counts
   *  as the press that raises its keyboard. */
  function writeAtEnd() {
    if (!editor) return
    const { state, view } = editor
    view.dispatch(state.tr.setSelection(Selection.atEnd(state.doc)))
    view.focus()
  }

  /** Is this on the empty paper itself, not on anything written there? */
  function onBlank(e: Event): boolean {
    const at = e.target as HTMLElement
    return at === e.currentTarget || at.classList.contains('page')
  }

  const paneSpec = $derived<ActionPaneSpec>({
    // Beside a pointer the row over the page is its heading too: the day,
    // and which journal it is in.
    title: entry ? longDate(entry.localDate) : undefined,
    detail: app.journals.find((j) => j.id === entry?.journalId)?.name,
    main: {
      id: 'edit',
      label: 'Write',
      word: 'Write',
      icon: 'pencil',
      run: writeAtEnd,
    },
    voice: askByVoice(),
    actions: [
      {
        id: 'delete',
        label: 'Delete this entry',
        icon: 'trash',
        danger: true,
        run: () => (confirmingDelete = true),
      },
    ],
  })

  // ── what the day's writing said in numbers ───────────────────────────
  //
  // `tracker.rs` opens by naming this exact gap: "Slept badly again, took the
  // ibuprofen around eight" is the sentence you want to write and precisely
  // the sentence nobody can plot. This offers the two readings it contains as
  // chips; tapping one records it against the day.
  //
  // It runs on demand, from a button, and never as you type. This is the most
  // private text in the vault -- so the job defaults off, has its own switch,
  // and even switched on will not read an entry nobody asked it to.

  let readingChips = $state<{ key: string; label: string }[]>([])
  let found = $state<QuickReading[]>([])
  let reading = $state(false)
  let title = $state('')
  /** What one press of "Suggest tags and tracking" comes home with. */
  type DayRead = { entry: Entry; rows: QuickReading[]; tags: string[] }
  const readSlot = slot<DayRead>()

  async function readTheDay() {
    const target = app.entry
    if (!target) return
    reading = true
    // The body has to be on disk before it can be read back. Flushing first
    // is what makes "write a sentence, press the button" work rather than
    // asking about the entry as it was a moment ago.
    app.syncBody()
    await app.commit()

    // Through the slot, and `track` rather than `run` because this presses
    // two jobs at once and each has its own switch -- naming either one to
    // `run` would let the other being off suppress it.
    //
    // The guard is load-bearing here in a way it is not in a capture box.
    // Open Monday, press this, open Tuesday before it lands: without the
    // generation counter Monday's readings draw under Tuesday's date, and
    // `acceptReading` re-reads `app.entry` on the way out -- so a tap would
    // file Monday's number against Tuesday's entry. Not a flicker; a wrong
    // row in the tracker history with nothing to trace it back to.
    await readSlot.track(
      async () => {
        // Both jobs on the one press. They read the same entry, and making
        // somebody ask twice about the day they just wrote -- once for the
        // numbers, once for the tags -- would be two round trips and two
        // buttons for one question.
        const [rows, labels] = await Promise.all([
          ask('journal.readings', () => api.quickEntryReadings(target.id)),
          ask('journal.labels', () => api.quickEntryLabels(target.id)),
        ])
        return { entry: target, rows: rows ?? [], tags: labels?.tags ?? [] }
      },
      (answer) => {
        reading = false
        if (!answer) return
        // The entry these were read out of, so accepting one cannot use
        // whatever happens to be open by then.
        askedAbout = answer.entry
        found = answer.rows
        readingChips = found.map((r, i) => ({ key: String(i), label: r.label || r.name }))
        tagChips = answer.tags.map((t) => ({ key: t, label: `#${t}` }))
      },
    )
    reading = false
  }

  let tagChips = $state<{ key: string; label: string }[]>([])
  /**
   * The entry the suggestions on screen were read out of.
   *
   * Accepting one writes against *this*, never against `app.entry`. The slot
   * stops a stale answer being drawn at all; this is the second belt, for the
   * gap between a chip being drawn and somebody tapping it.
   */
  let askedAbout = $state<Entry | null>(null)

  function acceptTag(tag: string) {
    const target = askedAbout
    if (!target || target.tags.some((t) => t.toLowerCase() === tag.toLowerCase())) return
    target.tags = [...target.tags, tag]
    app.scheduleSave()
  }

  async function acceptReading(key: string) {
    const target = askedAbout
    const row = found[Number(key)]
    if (!row || !target) return
    await tracking.recordSuggested(row, {
      journalId: target.journalId,
      entryId: target.id,
      date: target.localDate,
    })
  }

  // A page nobody has written on yet is there to be written on: beside a
  // pointer the caret is already in it. A phone would raise its keyboard over
  // the page unasked. Untracked, because moving the caret redraws the toolbar.
  $effect(() => {
    if (editor && !phone.on && app.untouched) untrack(writeAtEnd)
  })

  // Opening another day drops what was suggested about the last one. The slot
  // refuses a late answer; this clears one that already landed.
  $effect(() => {
    const open = app.entry?.id
    if (askedAbout && askedAbout.id !== open) {
      readSlot.cancel()
      readingChips = []
      tagChips = []
      found = []
      askedAbout = null
    }
  })

  /** J2: a title for a day, offered only when there is not one already. */
  async function suggestTitle() {
    const target = app.entry
    if (!target) return
    app.syncBody()
    await app.commit()
    const suggested = await ask('journal.title', () => api.quickEntryTitle(target.id))
    title = suggested ?? ''
  }

  function attach(a: Attachment) {
    const target = app.entry
    if (!target) return
    target.attachments = [...target.attachments, a]
    app.scheduleSave()
  }

  /**
   * Put a template, filled in for this entry's day and journal, at the caret.
   * A title it carries is taken only into an empty title, and its tags are
   * added to the ones already there -- inserting is adding to what was
   * written, never replacing it.
   */
  async function insertTemplate(t: Template) {
    const target = app.entry
    if (!target || !editor) return
    try {
      const filled = await templates.render(t, target.localDate, target.journalId)
      if (app.entry !== target || !editor) return
      insertFilled(editor, target, filled)
      app.scheduleSave()
    } catch (e) {
      await handle(e)
    }
  }

  /**
   * The day as Markdown, for the toolbar's copy button.
   *
   * Read from the live editor, not from `entry.body`, which only catches up
   * when a save is due -- so what is copied is what is on the page. A day
   * with no title is headed with its date instead, because a page copied out
   * of the journal with nothing above it would not say which day it was.
   */
  function dayAsMarkdown(): string {
    const target = app.entry
    if (!target || !editor) return ''
    const heading = target.title.trim() || longDate(target.localDate)
    return documentToMarkdown(heading, (editor.getJSON().content ?? []) as PMNode[])
  }

  /** Where words kept from this page are from, as a card says it. */
  function daySource(): PracticeSource {
    return {
      label: entry!.title.trim() || longDate(entry!.localDate),
      link: { type: 'entry', id: entry!.id },
    }
  }

  onDestroy(() => {
    // `RichText` captures the document on the way out; this makes sure it
    // reaches disk.
    app.syncBody()
    void app.flush()
  })

  async function deleteEntry() {
    confirmingDelete = false
    const id = app.entry?.id
    if (id) await app.deleteEntry(id)
  }

  /** Enter in the title goes on to the writing, as it would in a field. */
  function titleKeys(e: KeyboardEvent) {
    if (e.key !== 'Enter') return
    e.preventDefault()
    editor?.commands.focus('start')
  }

  /** A file let go of in the empty room around the writing goes in at its
   *  end, as one dropped on the writing does. Left alone, the browser may
   *  open the file in place of the app. */
  function onDrop(e: DragEvent) {
    dropping = false
    const files = Array.from(e.dataTransfer?.files ?? [])
    // The editor took it already.
    if (e.defaultPrevented || !files.length) return
    e.preventDefault()
    writeAtEnd()
    rich?.insertDroppedFiles(files)
  }

  function onDragOver(e: DragEvent) {
    if (e.dataTransfer?.types.includes('Files')) {
      e.preventDefault()
      dropping = true
    }
  }
</script>

{#if !entry}
  <div class="empty">
    <EmptyState lead="Pick a day">
      {#snippet note()}Choose an entry, or write today’s.{/snippet}
      {#snippet action()}
        <button class="btn btn-outline" onclick={() => app.newEntry()}>Today’s entry</button>
      {/snippet}
    </EmptyState>
  </div>
{:else}
  <div
    class="editor writing-page"
    class:dropping
    ondragover={onDragOver}
    ondragleave={() => (dropping = false)}
    ondrop={onDrop}
    role="region"
    aria-label="Entry editor"
  >
    <DetailShell spec={paneSpec} label="Actions for this entry">
      <Toolbar
        {editor}
        templateFor="journal"
        oninsert={(t: Template) => void insertTemplate(t)}
        markdown={dayAsMarkdown}
        source={daySource}
        onfiles={(f: File[]) => rich?.insertDroppedFiles(f)}
      />

      <!-- A press in the empty room below the page lands at the end of the
           writing, as it would on paper. Only one that began there: a drag
           that selects text and ends out here keeps its selection. -->
      <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
      <div
        class="scroll canvas"
        bind:this={canvas}
        use:swipeBetween={{
          next: newer ? () => turnTo(newer) : null,
          prev: older ? () => turnTo(older) : null,
          from: notWriting,
        }}
        onpointerdown={(e) => {
          pressedBlank = e.button === 0 && onBlank(e)
          // The empty room takes no selection of its own, so an old one would
          // outlast the press and read as a new one below.
          if (pressedBlank) window.getSelection()?.removeAllRanges()
        }}
        onclick={(e) => {
          if (pressedBlank && onBlank(e) && window.getSelection()?.isCollapsed !== false)
            writeAtEnd()
        }}
      >
        <div class="page writing-column">
          {#if inPlans}
            {#key entry.id}<PlanBar {entry} />{/key}
          {/if}

          <header class="head">
            {#if phone.on}
              <div class="date">{longDate(entry.localDate)}</div>
            {/if}
            <textarea
              class="title"
              rows="1"
              placeholder="Title"
              aria-label="Title"
              enterkeyhint="next"
              value={entry.title}
              use:fitTitle={entry.title}
              oninput={(e) => {
                // A pasted line break is a space: a title is one line of words.
                entry.title = e.currentTarget.value.replace(/\s*\n\s*/g, ' ')
                app.scheduleSave()
                app.touch()
              }}
              onkeydown={titleKeys}
              spellcheck="false"
            ></textarea>
            <!-- Offered only into an empty title. A title you wrote is not a
               gap, and this is never allowed to argue with one. -->
            {#if title && !entry.title.trim()}
              <Suggestions
                scope={entry.id}
                items={[{ key: 'title', label: title }]}
                label="Title:"
                onaccept={() => {
                  entry.title = title
                  title = ''
                  app.scheduleSave()
                  app.touch()
                }}
                ondismiss={() => (title = '')}
              />
            {/if}
          </header>

          <div class="body">
            <RichText
              bind:this={rich}
              oneditor={(ed: TipTapEditor | null) => (editor = ed)}
              docId={entry.id}
              doc={() => app.entry?.body}
              placeholder={inPlans ? 'What is this plan about?' : 'What happened today?'}
              bindBody={(get: (() => RichDoc) | null) => app.bindBody(get)}
              syncBody={() => app.syncBody()}
              onedit={() => app.scheduleSave()}
              onattach={attach}
              origin="journal"
              onwords={(n: number) => (words = n)}
              onstoring={(f: string | null) => (storing = f)}
            />
          </div>

          <!-- Everything about the day that is not the writing, under it. The
             page opens on the title and then the prose, so the first thing a
             blank entry offers is somewhere to type, not a row of chips. -->
          <section class="day" aria-label="About this day">
            <EntryMeta {entry} />
            <!-- What the day recorded in numbers, under what it recorded in
               prose. Keyed on the journal and the date rather than on the
               entry, because a reading belongs to the day: it survives this
               entry being deleted, and it can be recorded on a day nothing
               was written at all. -->
            <TrackerStrip journalId={entry.journalId} date={entry.localDate} />

            <!-- Numbers the prose stated, offered as chips. On demand and never
               as you type: this reads the day's writing, which is the most
               private text this vault holds. -->
            {#if quick.enabled('journal.readings') || quick.enabled('journal.labels') || quick.enabled('journal.title')}
              <div class="quick-row">
                {#if quick.enabled('journal.readings') || quick.enabled('journal.labels')}
                  <button
                    class="quick-btn"
                    disabled={reading}
                    title="Jatayu suggests tracker entries and tags from this page. You choose what to keep."
                    onclick={() => void readTheDay()}
                  >
                    <Icon name="sparkle" size={12} />
                    Suggest tags and tracking
                  </button>
                {/if}
                {#if quick.enabled('journal.title') && !entry.title.trim()}
                  <button
                    class="quick-btn"
                    title="Jatayu suggests a title. Nothing changes until you accept."
                    onclick={() => void suggestTitle()}
                  >
                    <Icon name="sparkle" size={12} />
                    Suggest a title
                  </button>
                {/if}
              </div>
            {/if}
            <Suggestions
              scope={entry.id}
              items={readingChips}
              busy={reading}
              label="Track:"
              onaccept={(key: string) => void acceptReading(key)}
              ondismiss={() => readSlot.dismiss(() => (readingChips = []))}
            />
            <Suggestions
              scope={entry.id}
              items={tagChips}
              label="Tag it:"
              onaccept={acceptTag}
              ondismiss={() => (tagChips = [])}
            />
          </section>
        </div>
      </div>

      <footer class="status">
        <span>{plural(words, 'word')}</span>
        <span class="dot">·</span>
        <span>
          {#if storing}Storing {storing}…
          {:else if app.untouched}Saved once you write.
          {:else if app.saving}Saving…
          {:else if app.lastSaved}Saved {relativeTime(app.lastSaved)}
          {:else}Edited {relativeTime(entry.updatedAt)}{/if}
        </span>
      </footer>
    </DetailShell>

    {#if dropping}
      <div class="dropzone"><span>Drop to add to this entry</span></div>
    {/if}
  </div>

  {#if confirmingDelete}
    <ConfirmDialog
      title="Delete this entry?"
      detail={'“' +
        (entry.title || 'Untitled entry') +
        '” and its attachments go to Recently deleted, where you can restore them.'}
      confirmLabel="Delete entry"
      onconfirm={deleteEntry}
      oncancel={() => (confirmingDelete = false)}
    />
  {/if}
{/if}

<style>
  /* Under the tracker strip, because that is where the numbers live on this
     page. Words that can be pressed, no more: these are offers, and a page
     you write on should not be a page of buttons. Pulled left by their
     padding, to start where the writing does. */
  .quick-row {
    display: flex;
    gap: var(--sp-1);
    margin: var(--sp-2) 0 0 calc(var(--sp-2) * -1);
  }

  .quick-btn {
    display: inline-flex;
    align-items: center;
    gap: var(--sp-1);
    height: var(--ctl-sm);
    padding: 0 var(--sp-2);
    border-radius: var(--radius-pill);
    color: var(--fg-subtle);
    font: inherit;
    font-size: var(--text-sm);
    cursor: pointer;
  }
  .quick-btn :global(svg) {
    color: var(--wing-ink);
  }

  .quick-btn:hover:not(:disabled) {
    background: var(--bg-hover);
    color: var(--fg);
  }

  .quick-btn:disabled {
    color: var(--fg-faint);
    cursor: default;
  }

  /* No background of its own, here or on `.empty`: the page stands on the
     raised surface `App.svelte` lays under every app. */
  .editor {
    position: relative;
    display: flex;
    flex-direction: column;
    height: 100%;
  }
  .canvas {
    flex: 1;
  }

  /* --measure is the text column; the padding sits outside it. A phone's is
     the width of the screen; beside a pointer it stands in the middle of the
     pane, by `writing-column`. The writing is as tall as what is
     written, so what is known about the day follows it; a `min-height` in a
     plain block, since a page grown by a flex column moved everything under
     the text on every key. */
  .page {
    min-height: 100%;
    width: 100%;
    max-width: calc(var(--measure) + var(--sp-4) * 2);
    padding: var(--sp-6) var(--sp-4) var(--fab-clear);
  }

  .body :global(.ed-content) {
    min-height: 8em;
  }

  .head {
    margin-bottom: var(--sp-3);
  }

  .day {
    margin-top: var(--sp-8);
  }

  .date {
    font-size: var(--text-sm);
    font-weight: 500;
    color: var(--fg);
    margin-bottom: var(--sp-2);
  }

  .title {
    display: block;
    width: 100%;
    resize: none;
    overflow: hidden;
    border: none;
    background: none;
    padding: 0;
    font-family: var(--font-read);
    font-size: var(--text-page-title);
    font-weight: 600;
    line-height: var(--leading-tight);
    letter-spacing: -0.018em;
    color: var(--fg);
    user-select: text;
  }
  /* A page's title is written in, not a field: the caret is enough. */
  .title:focus-visible {
    outline: none;
  }
  .title::placeholder {
    color: var(--fg-faint);
    font-weight: 500;
  }

  .status {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    height: 30px;
    padding: 0 var(--sp-4);
    font-size: var(--text-xs);
    color: var(--fg-subtle);
    font-variant-numeric: tabular-nums;
  }
  .dot {
    color: var(--fg-faint);
  }

  .empty {
    display: flex;
    height: 100%;
  }

  /* ── On a phone ──────────────────────────────────────────────────────── */

  /* The page is the width of the screen, and the title is a title: the
     shared rule that keeps iOS from zooming into a field would otherwise
     set it at the size of the text under it. */
  :global([data-phone]) .page {
    padding: var(--sp-3) var(--sp-4) var(--fab-clear);
  }
  :global([data-phone]) .day {
    margin-top: var(--sp-6);
  }
  :global([data-phone]) .title {
    font-size: max(var(--text-md), var(--text-page-title));
  }
  :global([data-phone]) .status {
    height: auto;
    min-height: 32px;
    font-size: var(--text-sm);
    /* The bar floats over the foot of the page. */
    padding: 0 var(--sp-4) var(--bar-clear);
  }
  /* The room above the keyboard is for the writing. */
  :global(:root[data-keyboard]) .status {
    display: none;
  }
  :global([data-phone]) .quick-row {
    flex-wrap: wrap;
  }
  :global([data-phone]) .quick-btn {
    height: 40px;
  }
</style>
