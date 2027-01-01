<script lang="ts">
  // A note's page: a title, its tags, what it is for, and the text.
  //
  // Deliberately less than the journal's page. There is no date, because a
  // note is not a day; there is no tracker strip, because a reading belongs
  // to a day and this is not one. The text itself is `RichText`, the same
  // component the journal draws, so the editor, the media pipeline and the
  // caret behave identically in both.

  import { onDestroy, untrack } from 'svelte'
  import { app, handle } from '../../lib/state.svelte'
  import { notes } from '../../lib/notes/notes.svelte'
  import { meetings } from '../../lib/meetings/meetings.svelte'
  import { draftStageLabel, recordingWritingNote } from '../../lib/meetings/meetings-format'
  import { insertFilled, templates } from '../../lib/meetings/templates.svelte'
  import { details, phone } from '../../lib/phone/phone.svelte'
  import { longDate, plural, relativeTime, toLocalInputValue } from '../../lib/format'
  import { renderMarkdown } from '../../lib/editor/markdown'
  import { mergeTags } from '../../lib/ui/tags'
  import { documentToMarkdown, type PMNode } from '../../lib/editor/markdown-copy'
  import RichText from '../editor/RichText.svelte'
  import { fitTitle } from '../../lib/editor/fit-title'
  import Toolbar from '../editor/Toolbar.svelte'
  import NotesNav from './NotesNav.svelte'
  import { inTopBar } from '../../lib/ui/topbar.svelte'
  import { Selection } from '@tiptap/pm/state'
  import DetailShell from '../ui/DetailShell.svelte'
  import { askByVoice } from '../../lib/ui/action-pane.svelte'
  import type { ActionPaneSpec } from '../../lib/ui/action-pane'
  import { canSendByMail } from '../../lib/mail/send-by-mail'
  import type { Editor as TipTapEditor } from '@tiptap/core'
  import PurposeField from '../goals/PurposeField.svelte'
  import TagEditor from '../ui/TagEditor.svelte'
  import EmptyState from '../ui/EmptyState.svelte'
  import Icon from '../ui/Icon.svelte'
  import ConfirmDialog from '../ui/ConfirmDialog.svelte'
  import LeftInNotes from '../meetings/LeftInNotes.svelte'
  import TranscriptPanel from '../meetings/TranscriptPanel.svelte'
  import NoteProposalPreview from './NoteProposalPreview.svelte'
  import type {
    Attachment,
    PracticeSource,
    Purpose,
    QuickTaskDraft,
    RichDoc,
    Template,
  } from '../../lib/types'
  import { api } from '../../lib/api'
  import { purpose as purposeStore } from '../../lib/goals/purpose.svelte'
  import { ask, quick, slot } from '../../lib/assistant/quick.svelte'
  import { todo } from '../../lib/todo/todo.svelte'
  import { agent } from '../../lib/assistant/agent.svelte'
  import { noteOrigin, ORIGIN_ICONS, originLine } from '../../lib/notes/note-list'
  import Suggestions from '../ui/Suggestions.svelte'

  let editor = $state<TipTapEditor | null>(null)
  let rich = $state<{ insertDroppedFiles: (files: File[]) => void } | null>(null)
  let words = $state(0)
  let dropping = $state(false)
  let storing = $state<string | null>(null)
  let confirmingDelete = $state(false)

  const note = $derived(notes.open)

  // A call's note exists as a draft from the moment the call ends. While its
  // recording is still being worked on -- or has failed -- say so above it.
  const writing = $derived(recordingWritingNote(meetings.recordings, note?.id))
  const drafting = $derived(writing !== null)
  const draftFailed = $derived(writing?.stage.type === 'failed')
  const draftReason = $derived(writing?.stage.type === 'failed' ? writing.stage.reason : null)
  const draftStage = $derived(writing ? (draftStageLabel(writing.stage) ?? 'Working on it') : '')
  let retrying = $state(false)

  async function retryDraft() {
    if (!writing) return
    retrying = true
    try {
      await meetings.retryRecording(writing.id)
    } finally {
      retrying = false
    }
  }

  // ── On a phone ───────────────────────────────────────────────────────
  //
  // The list of notes is the app's page there -- `NotesNav`, drawn in the
  // stage -- and a note is opened over it, with a way back (`details`, and
  // the top bar's). The list opens what the person
  // taps itself; these keep the flag true to what is on screen when
  // something else did.

  // A note, a proposed one or the moment before either arrives is a page
  // over the list: the top bar has the way back, and what can be done with
  // the note is the action pane's. The page says its own name in large type.
  inTopBar(() =>
    phone.on && details.isOpen('notes')
      ? { back: { label: 'Notes', run: () => details.close('notes') } }
      : null,
  )

  /** The caret to the end of the text and the focus into it, both at once: the
   *  editor's own `focus('end')` waits a frame, which a phone no longer counts
   *  as the press that raises its keyboard. */
  function writeAtEnd() {
    if (!editor) return
    const { state, view } = editor
    view.dispatch(state.tr.setSelection(Selection.atEnd(state.doc)))
    view.focus()
  }

  /** On a phone, a tap in the empty room under the text writes at its end, as
   *  in the phone's own notes. Not past a transcript or what else follows it. */
  function tapBelow(e: MouseEvent & { currentTarget: HTMLElement }) {
    if (!phone.on) return
    const page = e.currentTarget.firstElementChild
    if (e.target !== e.currentTarget && e.target !== page) return
    const last = page?.lastElementChild
    if (last?.matches('.prose') && e.clientY > last.getBoundingClientRect().bottom) writeAtEnd()
  }

  /** What the action pane offers for the open note. Writing is the main
   *  thing: it puts the caret at the end, in the press itself so that a phone
   *  raises its keyboard. */
  const paneSpec = $derived<ActionPaneSpec>({
    // The page says its name in large type, so the row over it says when it
    // was begun, as the Journal's does.
    title: note ? longDate(toLocalInputValue(new Date(note.createdAt)).slice(0, 10)) : undefined,
    main: {
      id: 'edit',
      label: 'Write',
      word: 'Write',
      icon: 'pencil',
      run: writeAtEnd,
    },
    voice: askByVoice(),
    actions: [
      note &&
        canSendByMail() && {
          id: 'mail',
          label: 'Send by mail…',
          icon: 'mail',
          run: () => void notes.sendByMail(note.id),
        },
      {
        id: 'delete',
        label: 'Delete this note',
        icon: 'trash',
        danger: true,
        run: () => (confirmingDelete = true),
      },
    ],
  })

  // A note opened from elsewhere -- a job's card, a file's "used in" -- is
  // opened over the list too.
  let lastSelected = notes.selected
  $effect(() => {
    const now = notes.selected
    if (now === lastSelected) return
    lastSelected = now
    if (now) details.open('notes')
  })

  // Beside a pointer the app opens on its newest note rather than on an empty
  // pane. Once the list is there, and only once: a note deleted later is not
  // replaced under the person's hand.
  let offered = false
  $effect(() => {
    if (offered || phone.on || notes.list.length === 0) return
    offered = true
    untrack(() => void notes.openNewest())
  })

  // Back to the list: what was typed has to be on disk before the editor
  // goes, and nothing here makes sure of that but this.
  let wasOpen = false
  $effect(() => {
    const open = details.isOpen('notes')
    if (wasOpen && !open) {
      notes.syncBody()
      void notes.flush()
    }
    wasOpen = open
  })

  // The note went -- deleted here, or somewhere else -- or the proposal was
  // answered: there is nothing left to show over the list.
  let had = false
  $effect(() => {
    if (notes.open || notes.selectedProposal) had = true
    else if (had) {
      had = false
      details.close('notes')
    }
  })

  function attach(a: Attachment) {
    const target = notes.open
    if (!target) return
    target.attachments = [...target.attachments, a]
    notes.edited()
  }

  /** A template filled in for today, at the caret -- the journal editor's
   *  `insertTemplate`, for a note: a title only into an empty one, tags added. */
  async function insertTemplate(t: Template) {
    const target = notes.open
    if (!target || !editor) return
    try {
      const filled = await templates.render(t)
      if (notes.open !== target || !editor) return
      insertFilled(editor, target, filled)
      notes.edited()
    } catch (e) {
      await handle(e)
    }
  }

  /** Who started the open note -- read from its tags if it is older than
   *  the field -- and the line saying so over it, none for the person's own. */
  const kind = $derived(note ? noteOrigin(note) : 'own')
  const origin = $derived(originLine(kind, agent.displayName))

  // The tags already in use are offered as you type (`TagEditor`), most used
  // first with their counts. Without them every note grew its own spelling of
  // the same idea -- a real vault had forty tags on thirty-seven notes,
  // thirty-one of them used once -- and a filter over forty one-note tags
  // narrows nothing.

  function setPurpose(next: Purpose | null) {
    notes.setPurpose(next)
  }

  // ── what the quick model read out of the note ────────────────────────
  //
  // Three jobs, and all of them on demand. A note has less privacy weight
  // than a journal entry -- it is a recipe, a reading list, the notes from a
  // call -- so these default on, but they still do not fire as you type: a
  // note being written is a note being changed, and a suggestion about a
  // half-finished sentence is noise.
  //
  // `notes.tasks` is the one that earns its keep. The page of notes from a
  // call becomes five tasks with dates, which is the thing people currently
  // do by retyping.

  let titleIdea = $state('')
  let taskChips = $state<{ key: string; label: string }[]>([])
  let taskDrafts = $state<QuickTaskDraft[]>([])
  let tagChips = $state<{ key: string; label: string }[]>([])
  let scanning = $state(false)
  const taskSlot = slot<QuickTaskDraft[]>()

  /** Get the body onto disk before asking anything to read it back. */
  async function settle() {
    app.syncBody()
    await notes.flush()
  }

  async function readTheNote() {
    const target = notes.open
    if (!target) return
    scanning = true
    await settle()

    // All three at once. They read the same note and there is no reason for
    // somebody to wait through three round trips to find out that a note has
    // no tasks in it.
    const [title, tasks, labels] = await Promise.all([
      target.title.trim()
        ? Promise.resolve(null)
        : ask('notes.title', () => api.quickNoteTitle(target.id)),
      ask('notes.tasks', () => api.quickNoteTasks(target.id)),
      ask('notes.labels', () => api.quickNoteLabels(target.id)),
    ])

    scanning = false
    titleIdea = title ?? ''
    taskDrafts = tasks ?? []
    taskChips = taskDrafts.map((t, i) => ({ key: String(i), label: t.title }))
    tagChips = (labels?.tags ?? []).map((t) => ({ key: t, label: `#${t}` }))
    if (labels?.purpose && !target.purpose) pendingPurpose = labels.purpose
  }

  let pendingPurpose = $state<Purpose | null>(null)

  /** Make one of the proposed tasks. The ordinary create, nothing special. */
  async function acceptTask(key: string) {
    const draft = taskDrafts[Number(key)]
    if (!draft) return
    // Back through the quick-add grammar rather than a second creation path:
    // one place decides what a typed task becomes, and a task made from a
    // note should be indistinguishable from one somebody typed.
    const line = [
      draft.title,
      ...draft.tags.map((t) => `#${t}`),
      draft.priority && draft.priority !== 'none' ? `!${draft.priority}` : '',
      draft.estimateMinutes ? `~${draft.estimateMinutes}m` : '',
      draft.dueDate ? `@${draft.dueDate}` : '',
    ]
      .filter(Boolean)
      .join(' ')
    await todo.add(line)
  }

  function acceptTag(tag: string) {
    const target = notes.open
    if (!target) return
    const next = mergeTags(target.tags, [tag])
    if (next.length !== target.tags.length) void notes.setTags(next)
  }

  onDestroy(() => {
    // `RichText` captures the document on the way out; this makes sure it
    // reaches disk. The journal's page ends the same way.
    notes.syncBody()
    void notes.flush()
  })

  async function remove() {
    confirmingDelete = false
    const id = notes.open?.id
    if (id) await notes.remove(id)
  }

  /**
   * The note as Markdown, for the toolbar's copy button.
   *
   * Read from the live editor, not from `note.body`, which only catches up
   * when a save is due -- so what is copied is what is on the page. An
   * untitled note is copied with no heading rather than a made-up one.
   */
  function noteAsMarkdown(): string {
    const target = notes.open
    if (!target || !editor) return ''
    return documentToMarkdown(target.title, (editor.getJSON().content ?? []) as PMNode[])
  }

  /** Where words kept from this page are from, as a card says it. */
  function noteSource(): PracticeSource {
    return {
      label: note!.title.trim() || 'an untitled note',
      link: { type: 'note', id: note!.id },
    }
  }

  /**
   * "Rewrite summary" replaces the whole body with the model's markdown.
   *
   * The note's body is TipTap JSON, not markdown, and there is no
   * markdown → RichDoc step in this codebase -- so this reuses the one
   * markdown renderer that exists (`renderMarkdown`, built for the
   * assistant's replies) to get HTML, and hands that to the editor exactly
   * the way a paste would arrive. `emitUpdate: true` is what makes this
   * indistinguishable from typing it: `RichText`'s own `onedit` fires and
   * marks the note dirty, same as every other edit on this page.
   */
  function replaceBodyFromMarkdown(markdown: string) {
    if (!editor) return
    editor.commands.setContent(renderMarkdown(markdown), { emitUpdate: true })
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

{#if phone.on && !details.isOpen('notes')}
  <!-- A phone's page for the app: the notes themselves. -->
  <div class="phonehome"><NotesNav home /></div>
{:else if notes.selectedProposal}
  <NoteProposalPreview proposal={notes.selectedProposal} />
{:else if !note}
  {#if !phone.on}
    <!-- On a phone this is only the moment between a note being asked for
         and arriving: the top bar has the way back. -->
    <div class="empty">
      <EmptyState lead="Pick a note">
        {#snippet note()}
          For anything that isn’t about one day: a recipe, a list, notes from a call.
        {/snippet}
        {#snippet action()}
          <button class="btn btn-outline" onclick={() => void notes.create()}>New note</button>
        {/snippet}
      </EmptyState>
    </div>
  {/if}
{:else}
  <div
    class="editor writing-page"
    class:dropping
    ondragover={onDragOver}
    ondragleave={() => (dropping = false)}
    ondrop={onDrop}
    role="region"
    aria-label="Note editor"
  >
    <DetailShell spec={paneSpec} label="Actions for this note">
      {#if notes.conflict}
        <div class="conflict">
          <span>
            This note changed somewhere else while you were editing. Which version do you want?
          </span>
          <button class="btn btn-sm" onclick={() => void notes.takeTheirs()}
            >Use the other one</button
          >
          <button class="btn btn-outline btn-sm" onclick={() => void notes.keepMine()}>
            Keep mine
          </button>
        </div>
      {/if}

      <Toolbar
        {editor}
        templateFor="notes"
        oninsert={(t: Template) => void insertTemplate(t)}
        markdown={noteAsMarkdown}
        source={noteSource}
        onfiles={(f: File[]) => rich?.insertDroppedFiles(f)}
      />

      <!-- Write, in the action pane, is the same for a keyboard. -->
      <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
      <div class="scroll canvas" onclick={tapBelow}>
        <div class="page writing-column">
          <header class="head">
            <textarea
              class="title"
              rows="1"
              placeholder="Title"
              aria-label="Title"
              value={note.title}
              use:fitTitle={note.title}
              oninput={(e) =>
                // A pasted line break is a space: a title is one line of words.
                notes.setTitle(e.currentTarget.value.replace(/\s*\n\s*/g, ' '))}
              onkeydown={titleKeys}
              spellcheck="false"
            ></textarea>

            <!-- Into an empty title only. A title you wrote is not a gap. -->
            {#if titleIdea && !note.title.trim()}
              <Suggestions
                scope={note.id}
                items={[{ key: 'title', label: titleIdea }]}
                label="Title:"
                onaccept={() => {
                  notes.setTitle(titleIdea)
                  titleIdea = ''
                }}
                ondismiss={() => (titleIdea = '')}
              />
            {/if}

            <div class="meta">
              {#if origin}
                <span class="origin {kind}">
                  <Icon name={ORIGIN_ICONS[kind]} size={12} />
                  {origin}
                </span>
              {/if}
              <button
                class="pin"
                class:on={note.pinned}
                title={note.pinned ? 'Unpin' : 'Pin to the top'}
                onclick={() => void notes.togglePinned()}
              >
                <Icon name="pin" size={13} weight={1.6} />
                {note.pinned ? 'Pinned' : 'Pin'}
              </button>

              <TagEditor
                tags={note.tags}
                known={notes.tags}
                onchange={(next: string[]) => void notes.setTags(next)}
                id="note-tag-options"
              />

              {#if app.supportsOverview}
                <PurposeField value={note.purpose} onchange={setPurpose} />
              {/if}

              {#if quick.enabled('notes.tasks') || quick.enabled('notes.labels')}
                <button
                  class="quick-btn"
                  disabled={scanning}
                  title="Jatayu suggests a title, tasks and tags. You choose what to keep."
                  onclick={() => void readTheNote()}
                >
                  <Icon name="sparkle" size={12} />
                  Suggest tasks and tags
                </button>
              {/if}
            </div>

            <!-- The tasks a page of notes actually commits somebody to. Each
               one goes through the same quick-add grammar a typed task does,
               so a task made from a note is indistinguishable from one
               somebody wrote by hand. -->
            <Suggestions
              scope={note.id}
              items={app.canShow('todo') ? taskChips : []}
              busy={scanning}
              label="Make a task:"
              onaccept={(key: string) => void acceptTask(key)}
              ondismiss={() => taskSlot.dismiss(() => (taskChips = []))}
            />
            <Suggestions
              scope={note.id}
              items={tagChips}
              label="Tag it:"
              onaccept={acceptTag}
              ondismiss={() => (tagChips = [])}
            />
            {#if pendingPurpose && !note.purpose}
              <Suggestions
                scope={note.id}
                items={[{ key: 'p', label: purposeStore.describe(pendingPurpose).name }]}
                label="Goal or area:"
                onaccept={() => {
                  setPurpose(pendingPurpose)
                  pendingPurpose = null
                }}
                ondismiss={() => (pendingPurpose = null)}
              />
            {/if}
          </header>

          {#if drafting}
            <div class="draft" class:failed={draftFailed} role="status">
              {#if draftFailed}
                <Icon name="alert" size={14} />
                <span class="draft-text">
                  Couldn’t write the summary{draftReason ? `: ${draftReason}` : '.'}
                </span>
                <button
                  class="btn btn-outline btn-sm"
                  disabled={retrying}
                  onclick={() => void retryDraft()}
                >
                  Try again
                </button>
              {:else}
                <span class="spinner" aria-hidden="true"></span>
                <span class="draft-text">{draftStage}…</span>
              {/if}
            </div>
          {/if}

          <RichText
            bind:this={rich}
            oneditor={(ed: TipTapEditor | null) => (editor = ed)}
            docId={note.id}
            doc={() => notes.open?.body}
            placeholder="Write…"
            bindBody={(get: (() => RichDoc) | null) => notes.bindBody(get)}
            syncBody={() => notes.syncBody()}
            onedit={() => notes.edited()}
            onattach={attach}
            origin="notes"
            onwords={(n: number) => (words = n)}
            onstoring={(f: string | null) => (storing = f)}
          />

          {#if note.origin === 'meeting'}
            <LeftInNotes noteId={note.id} />
          {/if}

          <TranscriptPanel
            noteId={note.id}
            onreplacebody={editor ? replaceBodyFromMarkdown : null}
          />
        </div>
      </div>

      <footer class="status">
        <span>{plural(words, 'word')}</span>
        <span class="dot">·</span>
        <span>
          {#if storing}Storing {storing}…
          {:else if notes.saving}Saving…
          {:else if notes.lastSaved}Saved {relativeTime(notes.lastSaved)}
          {:else}Edited {relativeTime(note.updatedAt)}{/if}
        </span>
      </footer>
    </DetailShell>

    {#if dropping}
      <div class="dropzone"><span>Drop to add to this note</span></div>
    {/if}
  </div>

  {#if confirmingDelete}
    <ConfirmDialog
      title="Delete this note?"
      detail={'“' +
        (note.title || 'Untitled note') +
        '” and its attachments go to Recently deleted, where you can restore them.'}
      confirmLabel="Delete note"
      onconfirm={remove}
      oncancel={() => (confirmingDelete = false)}
    />
  {/if}
{/if}

<style>
  /* `flex: 1` and `min-width: 0`, because this component *is* the pane.
     The journal wraps its editor in a `<main class="main">` that carries
     both; this one is dropped straight into the window's flex row, so
     without them it took its width from its own content -- about half a
     wide window, with the rest of the row left empty to the right of it.
     No background of its own: the raised surface every app sits on is
     App.svelte's. */
  .editor {
    position: relative;
    display: flex;
    flex: 1;
    min-width: 0;
    flex-direction: column;
    height: 100%;
  }
  .canvas {
    flex: 1;
  }

  /* --measure is the text column; the padding sits outside it. Setting it as
     the box width instead cost two thirds of an inch of line on every side.
     A phone's is the width of the screen; beside a pointer it stands in the
     middle of the pane, by `writing-column`. */
  .page {
    max-width: calc(var(--measure) + var(--sp-4) * 2);
    padding: var(--sp-6) var(--sp-4) 30vh;
  }

  .head {
    margin-bottom: var(--sp-5);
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

  /* The same, for the pane with no note open: an empty state centred in
     half the window reads as a layout that has gone wrong. */
  .empty {
    display: flex;
    flex: 1;
    min-width: 0;
    height: 100%;
  }

  .conflict {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--sp-3);
    padding: var(--sp-3) var(--sp-5);
    border-bottom: 1px solid var(--border);
    background: var(--bg-raised);
    color: var(--fg);
    font-size: var(--text-sm);
  }

  /* The line above a call's note while the pipeline is still filling it in
     -- the same spinner and failed colouring `RecordingRows` has. */
  .draft {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--sp-2);
    margin-bottom: var(--sp-3);
    color: var(--fg-subtle);
    font-size: var(--text-sm);
  }
  .draft.failed {
    color: var(--danger);
  }
  .draft-text {
    flex: 1;
    min-width: 12rem;
  }
  .spinner {
    flex: none;
    width: 9px;
    height: 9px;
    border-radius: 50%;
    border: 1.5px solid var(--fg-faint);
    border-top-color: var(--accent);
    animation: ky-spin 0.8s linear infinite;
  }
  @media (prefers-reduced-motion: reduce) {
    .spinner {
      animation: none;
    }
  }

  .conflict span {
    flex: 1;
    min-width: 14rem;
  }

  /* What is known about the note, on one line under its title: words that
     can be pressed, with no fills. Pulled left by their padding, so that the
     first word starts where the title does. */
  .meta {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--sp-1);
    margin: var(--sp-2) 0 0 calc(var(--sp-2) * -1);
  }

  .pin,
  .quick-btn,
  .meta :global(.chip),
  .meta :global(.add) {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    height: var(--ctl-sm);
    padding: 0 var(--sp-2);
    border-radius: var(--radius-pill);
    background: none;
    color: var(--fg-subtle);
    font-size: var(--text-sm);
  }
  .pin:hover,
  .quick-btn:hover:not(:disabled),
  .meta :global(.chip:hover),
  .meta :global(.add:hover) {
    background: var(--bg-hover);
    color: var(--fg);
  }
  .pin.on {
    color: var(--fg);
    font-weight: 500;
  }
  .meta :global(.purposefield .value) {
    color: var(--fg-subtle);
  }
  .meta :global(.purposefield .value.set) {
    color: var(--fg);
  }

  .quick-btn:disabled {
    color: var(--fg-faint);
    cursor: default;
  }
  .quick-btn :global(svg) {
    color: var(--wing-ink);
  }

  /* Where the note came from: a word, not a control, in the colour of the
     app it came from -- the sidebar's mark beside it says the same. */
  .origin {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    height: var(--ctl-sm);
    padding: 0 var(--sp-2);
    color: var(--fg-subtle);
    font-size: var(--text-sm);
  }
  .origin.assistant :global(svg) {
    color: color-mix(in oklab, var(--app-assistant) 70%, var(--fg));
  }
  .origin.meeting :global(svg) {
    color: color-mix(in oklab, var(--app-calendar) 70%, var(--fg));
  }

  /* ── On a phone ──────────────────────────────────────────────────────── */

  /* The list: the whole of the page. */
  .phonehome {
    display: flex;
    flex: 1;
    min-width: 0;
    flex-direction: column;
    height: 100%;
  }

  /* The page is the width of the screen, and the title is a title: the
     shared rule that keeps iOS from zooming into a field would otherwise
     set it at the size of the text under it. */
  :global([data-phone]) .page {
    padding: var(--sp-3) var(--sp-4) max(40vh, var(--fab-clear));
  }
  :global([data-phone]) .head {
    margin-bottom: var(--sp-4);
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

  /* Tags, pin and the offers under the title, for a finger -- and a tag's
     cross always there, since there is no hover to show it and a touch on a
     chip takes the tag off. */
  :global([data-phone]) .pin,
  :global([data-phone]) .origin,
  :global([data-phone]) .quick-btn,
  :global([data-phone]) .meta :global(.chip),
  :global([data-phone]) .meta :global(.add) {
    height: 40px;
    font-size: var(--text-sm);
  }
  :global([data-phone]) .conflict {
    padding: var(--sp-3) var(--sp-4);
  }
</style>
