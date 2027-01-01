<script module lang="ts">
  // Where the phone's list was scrolled to when a note was opened over it
  // and put away -- the list is unmounted meanwhile -- so that back finds it
  // there rather than at the top.
  const memory = { top: 0 }
</script>

<script lang="ts">
  // The notes app's half of the sidebar: the list, and what narrows it.
  //
  // A list rather than a tree. Notes are not filed in folders here, because a
  // folder is a tag with an opinion about hierarchy and a note is often about
  // two things at once. Pinned ones float to the top, which is the one kind
  // of emphasis this app has.
  //
  // Three things keep a long list readable, each a rule in `note-list.ts`:
  // the list is cut into sections by date, as the journal's and the mail
  // list are; a note the assistant wrote or a call produced carries a mark on
  // its row, and a filter over the list picks one kind; and a row says two
  // things under its title, never three.

  import { untrack } from 'svelte'
  import { agent } from '../../lib/assistant/agent.svelte'
  import { focusOnMount } from '../../lib/ui/focus'
  import { details, phone } from '../../lib/phone/phone.svelte'
  import { menu } from '../../lib/ui/menu.svelte'
  import { canSendByMail } from '../../lib/mail/send-by-mail'
  import { pullToRefresh } from '../../lib/ui/pull-refresh'
  import { inTopBar } from '../../lib/ui/topbar.svelte'
  import { toTopBar, type ListBarActive, type ListBarSpec } from '../../lib/ui/list-bar'
  import { SEP, tidyMenu, type MenuItem } from '../../lib/ui/menu'
  import type { SwipeAction } from '../../lib/ui/swipe'
  import { KINDS_BY_APP } from '../../lib/shell/trash.svelte'
  import { purposeItems } from '../../lib/shell/menus'
  import { pieces } from '../../lib/journal/entry-rows'
  import { fileUrl, mediaUrl } from '../../lib/api'
  import { purpose as purposeStore } from '../../lib/goals/purpose.svelte'
  import { meetings } from '../../lib/meetings/meetings.svelte'
  import {
    countOrigins,
    ORIGIN_ICONS,
    ORIGINS,
    originLabel,
    originLine,
    rowExcerpt,
    rowWhen,
    sameTag,
    toNoteRows,
    type NoteRow,
  } from '../../lib/notes/note-list'
  import { notes, SORTS } from '../../lib/notes/notes.svelte'
  import { templates } from '../../lib/meetings/templates.svelte'
  import { plural } from '../../lib/format'
  import { proposals, recordAs } from '../../lib/assistant/proposals.svelte'
  import type { NoteHit, NoteId, NoteOrigin, NoteSummary, TemplateId } from '../../lib/types'
  import ConfirmDialog from '../ui/ConfirmDialog.svelte'
  import RecentlyDeleted from '../shell/RecentlyDeleted.svelte'
  import EmptyState from '../ui/EmptyState.svelte'
  import Loading from '../ui/Loading.svelte'
  import Icon from '../ui/Icon.svelte'
  import ListBar from '../ui/ListBar.svelte'
  import ProposalGhost from '../assistant/ProposalGhost.svelte'
  import RecordingRows from './RecordingRows.svelte'
  import SealOffer from '../files/SealOffer.svelte'
  import Sheet from '../ui/Sheet.svelte'
  import SideRow from '../ui/sidebar/SideRow.svelte'
  import SwipeRow from '../ui/SwipeRow.svelte'

  // On a phone this is drawn twice, and each draws half of it. The list of
  // notes is the app's home, in the stage (`home`, from `NotesView`), with
  // its filter and order in its top bar; the sidebar's drawer has the kinds,
  // where every other app keeps its places. On a desktop it is one component
  // in the sidebar, as it always was.
  let { home = false }: { home?: boolean } = $props()
  const phoneHome = $derived(phone.on && home)
  const phoneDrawer = $derived(phone.on && !home)

  /** The width a row's picture is asked for at: the server's smallest tier
   *  that still fills the 36px square, cropped, on this screen. */
  const thumbW = window.devicePixelRatio > 1 ? 200 : 96

  // Loaded when the sidebar appears rather than when the store is imported,
  // so a vault whose owner never opens this app never pays for the query.
  // Idempotent, so coming back refreshes instead of blanking. On a phone by
  // the home, which is on screen whenever a note is not.
  if (untrack(() => !phone.on || home)) void notes.start()

  let scroller = $state<HTMLElement | null>(null)

  // Back where it was, once, when the page is drawn.
  let restored = false
  $effect(() => {
    if (!phoneHome || !scroller || restored) return
    restored = true
    scroller.scrollTop = memory.top
  })

  /** Open a note -- over the list, on a phone. */
  async function open(id: NoteId) {
    await notes.openNote(id)
    details.open('notes')
  }

  /** Start a note, blank or from a template, and open it the same way. */
  async function start(templateId: TemplateId | null = null) {
    await notes.create('', templateId)
    details.open('notes')
  }

  /** A proposed note or change, open in place of a note. */
  function openProposal(p: Parameters<typeof notes.openProposal>[0]) {
    notes.openProposal(p)
    details.open('notes')
  }

  let pendingDelete = $state<{ id: NoteId; title: string } | null>(null)

  /** How "new" is pressed here, for the hints: never a hard-coded Ctrl. */

  // ── Record a call ────────────────────────────────────────────────────

  let recordSheet = $state(false)
  let recordTitle = $state('')
  let recordError = $state<string | null>(null)
  // `meetings.starting` (not a local flag) gates the Start button below --
  // see that field's own doc: this keeps a press here from racing a press
  // of "Take notes" on `EventDetail`'s panel or `MeetingOfferBanner`'s
  // offer, all three of which call the same `startCapture`.
  async function startRecordCall() {
    if (meetings.starting) return
    recordError = null
    try {
      await meetings.startCapture({ title: recordTitle.trim() || null })
      recordSheet = false
      recordTitle = ''
    } catch (e) {
      recordError = e instanceof Error ? e.message : String(e)
    }
  }

  const searching = $derived(notes.query.trim() !== '')

  /** The list cut into sections, a heading row before each. */
  const rows = $derived(searching ? [] : toNoteRows(notes.visible, notes.sort))

  /** How many of each kind the tag filter leaves, for the kind filter's chips. */
  const counts = $derived(countOrigins(notes.list))

  /** Which kind each note is, for the search results -- a hit carries none. */
  const originOf = $derived(new Map(notes.list.map((n) => [n.id, n.origin])))

  /**
   * The areas the loaded notes are filed under, with how many each holds --
   * a chip for an area nothing is under would only be a way to an empty list.
   * Counted off the rows already in memory, in the order the areas are kept.
   */
  const areaChips = $derived.by(() => {
    const counts = new Map<string, number>()
    for (const n of notes.list) {
      const id = purposeStore.areaOf(n.purpose)
      if (id) counts.set(id, (counts.get(id) ?? 0) + 1)
    }
    return purposeStore.activeAreas
      .filter((a) => counts.has(a.id) || a.id === notes.area)
      .map((a) => ({ ...a, count: counts.get(a.id) ?? 0 }))
  })

  /** "27 notes", or "8 notes · Sakha" under the kind filter, which the
   *  sidebar keeps in a menu. */
  const heading = $derived(
    [
      plural(notes.visible.length, 'note'),
      notes.origin ? originLabel(notes.origin, agent.displayName) : null,
    ]
      .filter(Boolean)
      .join(' · '),
  )

  /** The kind filter's chips: every note, then each kind -- all four always,
   *  a kind with none at 0, so no chip moves as the counts change. */
  const kinds = $derived<{ key: NoteOrigin | null; label: string; count: number }[]>([
    { key: null, label: 'All', count: notes.list.length },
    ...ORIGINS.map((o) => ({ key: o, label: originLabel(o, agent.displayName), count: counts[o] })),
  ])

  /** What an empty list says, under a kind filter that left nothing. */
  function emptyLine(origin: NoteOrigin): string {
    if (origin === 'assistant') return `Nothing ${agent.displayName} has written here.`
    if (origin === 'web') return 'Nothing saved from the web here.'
    return origin === 'meeting' ? 'No notes from calls here.' : 'None of your own notes here.'
  }

  // Ghosts are only worth drawing over the plain list -- a search is asking
  // "where did I write about X", and a proposal that has not been saved
  // anywhere yet cannot be an answer to that. A proposal is the assistant's,
  // so it stays under that kind and goes under the other two.
  const ghosts = $derived(
    searching || (notes.origin && notes.origin !== 'assistant') ? [] : notes.ghostNotes,
  )
  $effect(() => {
    if (ghosts.length > 0) void proposals.markSeen(ghosts)
  })

  /** By id: pinning from a row must not open the note as a side effect. */
  function togglePin(note: NoteSummary) {
    void notes.setPinnedById(note.id, !note.pinned)
  }

  function askDelete(note: { id: NoteId; title: string }) {
    pendingDelete = { id: note.id, title: note.title || 'Untitled note' }
  }

  // A phone's swipes: two of the rows of the menus below.
  function pinSwipe(note: NoteSummary | undefined): SwipeAction[] {
    if (!note) return []
    return [
      {
        label: note.pinned ? 'Unpin' : 'Pin to the top',
        icon: 'pin',
        color: 'var(--success)',
        run: () => togglePin(note),
      },
    ]
  }

  function deleteSwipe(note: { id: NoteId; title: string }): SwipeAction[] {
    return [
      { label: 'Delete note…', icon: 'trash', color: 'var(--danger)', run: () => askDelete(note) },
    ]
  }

  function noteMenu(note: NoteSummary): MenuItem[] {
    return tidyMenu([
      { label: 'Open', icon: 'quote', run: () => void open(note.id) },
      {
        label: note.pinned ? 'Unpin' : 'Pin to the top',
        icon: 'pin',
        run: () => togglePin(note),
      },
      {
        label: 'Goal or area…',
        icon: 'compass',
        items: purposeItems(note.purpose, (next) => notes.setPurposeById(note.id, next)),
      },
      canSendByMail() && {
        label: 'Send by mail…',
        icon: 'mail',
        run: () => void notes.sendByMail(note.id),
      },
      SEP,
      {
        label: 'Delete note…',
        icon: 'trash',
        danger: true,
        run: () => askDelete(note),
      },
    ])
  }

  /** The same for a search result, which carries a snippet rather than the
   *  row's flags: the list row it matches gives those, when it is loaded. */
  function hitMenu(hit: NoteHit): MenuItem[] {
    const row = notes.list.find((n) => n.id === hit.id)
    if (row) return noteMenu(row)
    return tidyMenu([
      { label: 'Open', icon: 'quote', run: () => void open(hit.id) },
      canSendByMail() && {
        label: 'Send by mail…',
        icon: 'mail',
        run: () => void notes.sendByMail(hit.id),
      },
      SEP,
      {
        label: 'Delete note…',
        icon: 'trash',
        danger: true,
        run: () => askDelete(hit),
      },
    ])
  }

  void templates.ensure()
  const noteTemplates = $derived(templates.for('notes'))

  /** One row per template offered for notes, each starting a note from it. */
  function templateItems(): MenuItem[] {
    return noteTemplates.map((t) => ({ label: t.name, run: () => void start(t.id) }))
  }

  /** Recently deleted notes, templates and writing help, over the list. */
  let showDeleted = $state(false)

  function navMenu(): MenuItem[] {
    return tidyMenu([
      { label: 'New note', icon: 'plus', shortcut: 'app:new', run: () => void start() },
      ...(noteTemplates.length
        ? [{ label: 'New note from template', icon: 'layers' as const, items: templateItems() }]
        : []),
      ...(meetings.canRecord
        ? [{ label: 'Record a call', icon: 'mic' as const, run: () => (recordSheet = true) }]
        : []),
      SEP,
      ...sortItems(),
      SEP,
      { label: 'Recently deleted', icon: 'trash', run: () => (showDeleted = true) },
    ])
  }

  // ── The list's bar ────────────────────────────────────────────────────
  //
  // Beside a pointer it is drawn at the top of the sidebar; on a phone it is
  // the top bar of the home list.

  /** The tag and the goal or area narrowing the list, as the person would
   *  name them. The kind is a view. */
  const narrowing = $derived({
    tag: notes.tag ? `#${notes.tag}` : null,
    area: notes.area ? (purposeStore.area(notes.area)?.name ?? 'Goal or area') : null,
  })

  function sortItems(): MenuItem[] {
    return SORTS.map((s) => ({
      label: s.label,
      checked: notes.sort === s.value,
      run: () => void notes.setSort(s.value),
    }))
  }

  function filterMenu(): MenuItem[] {
    const sortedTags = [...notes.tags].sort((a, b) =>
      a.tag.localeCompare(b.tag, undefined, { sensitivity: 'base' }),
    )
    return tidyMenu([
      // The kinds, in words. A phone has them in its title’s menu.
      ...(!phone.on && (notes.mixed || notes.origin)
        ? [
            ...kinds.map((k) => ({
              label: k.key ? k.label : 'All notes',
              hint: k.count.toLocaleString(),
              checked: notes.origin === k.key,
              run: () => notes.setOrigin(k.key),
            })),
            SEP,
          ]
        : []),
      ...(notes.tags.length > 0 || notes.tag
        ? [
            {
              label: 'Tag',
              icon: 'tag' as const,
              checked: !!notes.tag,
              items: sortedTags.map((t) => ({
                label: t.tag,
                hint: t.count.toLocaleString(),
                checked: sameTag(t.tag, notes.tag),
                run: () => void notes.setTag(sameTag(t.tag, notes.tag) ? null : t.tag),
              })),
            },
          ]
        : []),
      ...(areaChips.length > 0
        ? [
            {
              label: 'Goal or area',
              icon: 'compass' as const,
              checked: !!notes.area,
              items: areaChips.map((a) => ({
                label: a.name,
                hint: a.count.toLocaleString(),
                checked: notes.area === a.id,
                run: () => notes.setArea(notes.area === a.id ? null : a.id),
              })),
            },
          ]
        : []),
    ])
  }

  const listSpec = $derived.by((): ListBarSpec => {
    const active: ListBarActive[] = []
    if (!phone.on && notes.origin)
      active.push({
        id: 'origin',
        label: originLabel(notes.origin, agent.displayName),
        clear: () => notes.setOrigin(null),
      })
    if (notes.tag)
      active.push({ id: 'tag', label: `#${notes.tag}`, clear: () => void notes.setTag(null) })
    if (notes.area)
      active.push({
        id: 'area',
        label: narrowing.area ?? 'Goal or area',
        clear: () => notes.setArea(null),
      })
    return {
      title: 'Notes',
      detail: searching ? plural(notes.results.length, 'result') : heading,
      views:
        phone.on && !searching && (notes.mixed || notes.origin)
          ? kinds.map((k) => ({
              id: k.key ?? 'all',
              label: k.label,
              icon: k.key ? ORIGIN_ICONS[k.key] : 'list',
              count: k.count.toLocaleString(),
              on: notes.origin === k.key,
              run: () => notes.setOrigin(k.key),
            }))
          : undefined,
      viewsLabel: 'Show notes by',
      compact: true,
      filter:
        (!phone.on && (notes.mixed || notes.origin)) ||
        notes.tags.length > 0 ||
        notes.tag ||
        areaChips.length > 0
          ? filterMenu
          : undefined,
      active,
      clear: () => {
        if (!phone.on) notes.setOrigin(null)
        notes.setArea(null)
        void notes.setTag(null)
      },
      // A button on a phone; a row of the ⋯ in the sidebar, which has no
      // width for it.
      sort: phone.on
        ? { label: SORTS.find((s) => s.value === notes.sort)?.label ?? 'Sort', menu: sortItems }
        : undefined,
      main: { id: 'new', label: 'New note', icon: 'plus', run: () => void start() },
      // In the ⋯ rather than as buttons: the sidebar is too narrow for more
      // than Filter, the main one and the ⋯ beside the title.
      more: () =>
        tidyMenu([
          !phone.on && { label: 'Sort by', icon: 'sort' as const, items: sortItems() },
          noteTemplates.length > 0 && {
            label: 'New note from template',
            icon: 'layers' as const,
            items: templateItems(),
          },
          meetings.canRecord && {
            label: 'Record a call',
            icon: 'mic' as const,
            run: () => (recordSheet = true),
          },
          SEP,
          { label: 'Recently deleted', icon: 'trash' as const, run: () => (showDeleted = true) },
        ]),
    }
  })

  inTopBar(() => (phoneHome ? toTopBar(listSpec) : null))

  async function remove() {
    const note = pendingDelete
    pendingDelete = null
    if (note) await notes.remove(note.id)
  }
</script>

<nav
  class="scroll side-nav"
  data-key-list
  class:home={phoneHome}
  bind:this={scroller}
  onscroll={phoneHome ? () => scroller && (memory.top = scroller.scrollTop) : undefined}
  oncontextmenu={(e) => menu.show(e, navMenu())}
  use:pullToRefresh={{ refresh: () => notes.refresh(), disabled: searching }}
>
  {#if !phoneDrawer && !phoneHome}
    <ListBar spec={listSpec} />
  {/if}

  {#if !phoneDrawer && !searching}
    <SealOffer origin="notes" />
  {/if}

  {#if !phoneDrawer && !searching}
    {#if meetings.recordingsError}
      <p class="error recordings-error">
        Couldn’t refresh call recordings: {meetings.recordingsError}
      </p>
    {/if}
    {#if meetings.recordings.length > 0}
      <RecordingRows />
    {/if}
  {/if}

  {#if phoneDrawer}
    <!-- The places, as every app's drawer has them: the kinds the title's
         menu offers. The order is in the list's ⋯. A row, so choosing one puts
         the drawer away. -->
    {#each notes.mixed || notes.origin ? kinds : kinds.slice(0, 1) as kind (kind.key ?? 'all')}
      <SideRow
        label={kind.key ? kind.label : 'All notes'}
        selected={notes.origin === kind.key}
        current={notes.origin === kind.key}
        count={kind.count.toLocaleString()}
        onclick={() => notes.setOrigin(kind.key)}
      >
        {#snippet leading()}
          <span class="side-icon">
            <Icon name={kind.key ? ORIGIN_ICONS[kind.key] : 'list'} size={17} />
          </span>
        {/snippet}
      </SideRow>
    {/each}
    <SideRow label="Recently deleted" onclick={() => (showDeleted = true)}>
      {#snippet leading()}
        <span class="side-icon"><Icon name="trash" size={17} /></span>
      {/snippet}
    </SideRow>
  {:else if searching}
    {#if notes.searching && notes.results.length === 0}
      <Loading label="Searching…" />
    {:else if notes.results.length === 0}
      <EmptyState lead={`No notes match “${notes.query.trim()}”`} centred={false}>
        {#snippet note()}Try fewer words.{/snippet}
        {#snippet action()}
          <button class="btn btn-outline btn-sm" onclick={() => notes.clearSearch()}>
            Clear search
          </button>
        {/snippet}
      </EmptyState>
    {:else}
      {#each notes.results as hit (hit.id)}
        {@const origin = originOf.get(hit.id) ?? 'own'}
        <SwipeRow
          toRight={() => pinSwipe(notes.list.find((n) => n.id === hit.id))}
          toLeft={() => deleteSwipe(hit)}
        >
          <button
            class="side-row hit"
            class:sel={!phoneHome && notes.selected === hit.id}
            data-row={hit.id}
            onclick={() => void open(hit.id)}
            oncontextmenu={(e) => menu.show(e, hitMenu(hit))}
          >
            <span class="text">
              <span class="title">{hit.title || 'Untitled note'}</span>
              <span class="sub snippet">
                {#if origin !== 'own'}
                  <span class="mark {origin}"><Icon name={ORIGIN_ICONS[origin]} size={12} /></span>
                {/if}
                {#each pieces(hit.snippet, hit.highlights) as p, i (i)}
                  {#if p.hit}<mark>{p.text}</mark>{:else}{p.text}{/if}
                {/each}
              </span>
            </span>
          </button>
        </SwipeRow>
      {/each}
    {/if}
  {:else if rows.length === 0 && ghosts.length === 0}
    {#if (notes.origin || notes.area) && notes.list.length > 0}
      <EmptyState
        lead={notes.origin ? emptyLine(notes.origin) : 'No notes for this goal or area'}
        centred={false}
      >
        {#snippet note()}Clear the filter to see every note.{/snippet}
      </EmptyState>
    {:else if notes.tag}
      <EmptyState lead={`No notes tagged ${notes.tag}`} centred={false}>
        {#snippet note()}Clear the filter to see every note.{/snippet}
      </EmptyState>
    {:else}
      <EmptyState lead="No notes yet" centred={false}>
        {#snippet note()}
          Keep anything you want to find again. Bring notes in from Settings → Import & export, as a
          zip with a notes folder of Markdown.
        {/snippet}
        {#snippet action()}
          <button class="btn btn-outline btn-sm" onclick={() => void start()}>New note</button>
        {/snippet}
      </EmptyState>
    {/if}
  {:else}
    <!-- Ghosts at the top: a note is written forward, so there is no due
         date or column for a proposed one to join the foot of the way a
         task or a block does. See `notes.ghostNotes`. -->
    {#each ghosts as p (p.id)}
      {@const note = recordAs(p, 'note')}
      {#if note}
        <ProposalGhost proposal={p} color="var(--accent)" onopen={() => openProposal(p)}>
          <span class="text">
            <span class="title">{note.title || 'Untitled note'}</span>
          </span>
        </ProposalGhost>
      {/if}
    {/each}
    {#each rows as row (row.key)}
      {#if row.kind === 'header'}
        <h3 class="section eyebrow">{row.label}</h3>
      {:else}
        {@const note: NoteSummary = (row as Extract<NoteRow, { kind: 'note' }>).note}
        {@const replaceProposal = notes.replaceProposalFor(note.id)}
        {@const deleteProposal = notes.deleteProposalFor(note.id)}
        <!-- A `div`, not a button: with a proposed deletion on it this row
             carries two controls (open, and the chip's own accept/decline),
             and a button cannot contain a button. -->
        <SwipeRow toRight={() => pinSwipe(note)} toLeft={() => deleteSwipe(note)}>
          <!-- svelte-ignore a11y_no_static_element_interactions -->
          <div
            class="side-row noterow"
            class:sel={!phoneHome && notes.selected === note.id}
            oncontextmenu={(e) => menu.show(e, noteMenu(note))}
          >
            <button class="rowbody" data-row={note.id} onclick={() => void open(note.id)}>
              <!-- The second line opens with where the note came from and its
                   date, then its first tag, or else a line of its text: more
                   than that was cut off in a sidebar this narrow. -->
              <span class="text">
                <span class="title">{note.title || 'Untitled note'}</span>
                <span class="sub">
                  {#if note.origin !== 'own'}
                    <span
                      class="mark {note.origin}"
                      title={originLine(note.origin, agent.displayName) ?? undefined}
                    >
                      <Icon name={ORIGIN_ICONS[note.origin]} size={12} />
                    </span>
                  {/if}
                  <span class="when">{rowWhen(note, notes.sort)}</span>
                  {#if note.tags[0]}
                    <span class="rtag">#{note.tags[0]}</span>
                  {:else if rowExcerpt(note.title, note.excerpt)}
                    <span class="excerpt">{rowExcerpt(note.title, note.excerpt)}</span>
                  {/if}
                </span>
              </span>
              {#if note.cover}
                <!-- The picture scaled for a slot this size, not the original. -->
                <img
                  class="thumb"
                  src={mediaUrl(note.cover, thumbW)}
                  alt=""
                  loading="lazy"
                  decoding="async"
                />
              {:else if note.coverFile}
                <img class="thumb" src={fileUrl(note.coverFile)} alt="" loading="lazy" />
              {/if}
            </button>
            {#if deleteProposal}
              <span class="delete-chip">
                <ProposalGhost proposal={deleteProposal} compact color="var(--danger)">
                  Suggested: delete
                </ProposalGhost>
              </span>
            {/if}
          </div>
        </SwipeRow>
        {#if replaceProposal}
          <ProposalGhost
            proposal={replaceProposal}
            color="var(--accent)"
            onopen={() => openProposal(replaceProposal)}
          />
        {/if}
      {/if}
    {/each}
  {/if}
</nav>

{#if pendingDelete}
  <ConfirmDialog
    title="Delete this note?"
    detail={'“' +
      pendingDelete.title +
      '” and its attachments go to Recently deleted, where you can restore them.'}
    confirmLabel="Delete note"
    onconfirm={remove}
    oncancel={() => (pendingDelete = null)}
  />
{/if}

{#if showDeleted}
  <RecentlyDeleted sheet kinds={KINDS_BY_APP.notes} onclose={() => (showDeleted = false)} />
{/if}

{#snippet recordButtons()}
  <span class="spacer"></span>
  <button class="btn" onclick={() => (recordSheet = false)}>Cancel</button>
  <button class="btn btn-primary" type="submit" form="record-call" disabled={meetings.starting}>
    {meetings.starting ? 'Starting…' : 'Start'}
  </button>
{/snippet}

{#if recordSheet}
  <Sheet
    title="Record a call"
    onclose={() => (recordSheet = false)}
    onsubmit={startRecordCall}
    footer={recordButtons}
  >
    <p class="hint">
      Recording starts now on this {phone.on ? 'phone' : 'computer'}. Jatayu writes a note with this
      title.
    </p>
    <form
      id="record-call"
      class="record-form"
      onsubmit={(e) => {
        e.preventDefault()
        void startRecordCall()
      }}
    >
      <input
        use:focusOnMount
        class="field"
        bind:value={recordTitle}
        placeholder="Title (optional)"
        aria-label="Title"
        spellcheck="false"
      />
    </form>
    {#if recordError}<p class="error">{recordError}</p>{/if}
  </Sheet>
{/if}

<style>
  /* The heading, its buttons and the rows' hover and selection are the
     shared sidebar's -- see app.css's "Sidebars" -- and the kind filter is
     the shared filter bar. What is the notes app's own: the section headings,
     rows of two lines, the proposed-deletion chip on a row, and the
     record-a-call sheet. */

  /* Narrower sides than the shared sidebar's, so that the rows' words start
     under the bar's title while a row's fill reaches a little further left. */
  .side-nav:not(.home) {
    padding-inline: var(--sp-2);
  }
  /* The list's bar has sides of its own: it takes the sidebar's back. */
  .side-nav :global(.listbar) {
    margin-top: calc(var(--sp-1) * -1);
    margin-inline: calc(var(--sp-2) * -1);
    padding-inline: var(--sp-4);
  }
  .side-nav :global(.listbar .filter) {
    gap: 6px;
    padding-inline: 7px;
  }
  .record-form {
    margin-top: var(--sp-3);
  }

  /* A suggestion is a row of the list: its words where every row's are, and
     its spark at the head of the second line, where a row says what it came
     from. */
  .side-nav :global(.ghost:not(.compact)) {
    padding-left: var(--sp-2);
  }
  /* A grid, so the spark stands beside the reason however many lines the
     title takes, and the title takes two, as every other row's does. */
  .side-nav :global(.ghost:not(.compact)) {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
    align-items: start;
  }
  .side-nav :global(.ghost:not(.compact) .body) {
    display: contents;
  }
  .side-nav :global(.ghost:not(.compact) .open) {
    grid-area: 1 / 1;
  }
  .side-nav :global(.ghost:not(.compact) .why) {
    grid-area: 2 / 1 / auto / -1;
  }
  .side-nav :global(.ghost:not(.compact) .spark) {
    grid-area: 2 / 1;
    justify-self: start;
  }
  .side-nav :global(.ghost:not(.compact) .answers) {
    grid-area: 1 / 2;
  }
  .side-nav :global(.ghost:not(.compact) .why) {
    text-indent: 20px;
  }

  /* A heading over a run of rows -- Pinned, Today, a month. Never a button
     and never focusable, as the mail list's date headings are not. */
  .section {
    margin: 0;
    padding: var(--sp-4) var(--sp-2) var(--sp-1);
  }

  /* Two lines -- the title, and a line of the note under it -- so these rows
     are as tall as what is in them rather than the sidebar's one line. */
  .side-row.hit .sub {
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    white-space: normal;
  }
  .side-row.hit {
    height: auto;
    align-items: flex-start;
    gap: var(--sp-2);
    padding: var(--sp-2);
  }

  /* The note row proper is a `div`, not a button -- see the template's own
     comment -- so its padding moves to the button inside it and the row
     itself keeps only the shared row's hover and selected backgrounds. */
  .side-row.noterow {
    height: auto;
    padding: 0;
  }
  .rowbody {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: flex-start;
    gap: var(--sp-2);
    padding: var(--sp-2);
    background: none;
    border: none;
    color: inherit;
    font: inherit;
    text-align: left;
    cursor: pointer;
  }
  .delete-chip {
    display: flex;
    align-items: center;
    flex: none;
    padding-right: var(--sp-3);
  }

  /* Where a note came from, at the start of its second line, in the colour of
     that app's icon in the app bar: the assistant's own, the calendar's for a
     call. */
  .mark {
    display: inline-block;
    margin-right: 4px;
    vertical-align: -2px;
  }
  .mark.assistant {
    color: color-mix(in oklab, var(--app-assistant) 70%, var(--fg));
  }
  .mark.meeting {
    color: color-mix(in oklab, var(--app-calendar) 70%, var(--fg));
  }
  .mark.web {
    color: color-mix(in oklab, var(--app-feed, var(--app-assistant)) 70%, var(--fg));
  }
  .text {
    display: grid;
    flex: 1;
    min-width: 0;
    gap: 1px;
  }

  .title {
    overflow: hidden;
    color: var(--fg);
    font-size: var(--text-base);
    font-weight: 500;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  /* Follows the shared row's ink. */
  .side-row.sel .title {
    color: inherit;
  }
  /* In the sidebar a title has room for only a few words on one line. */
  .side-nav:not(.home) .rowbody .title,
  .side-nav:not(.home) :global(.ghost .title) {
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    white-space: normal;
  }

  .rtag::before,
  .excerpt::before {
    content: '·';
    margin-right: 5px;
  }
  /* The picture a note leads with, small, at the row's end. No shadow: a
     blurred one per row is what made long lists scroll badly. */
  .thumb {
    width: 36px;
    height: 36px;
    flex: none;
    border-radius: var(--radius-sm);
    object-fit: cover;
    background: var(--bg-sunken);
  }
  .snippet :global(mark) {
    background: color-mix(in oklab, var(--highlight) 42%, transparent);
    color: var(--fg);
    border-radius: 2px;
  }

  .when {
    margin-right: 2px;
    font-variant-numeric: tabular-nums;
  }

  /* Its own weight, so the open row's heavier one -- meant for a row's one
     name -- does not embolden a line of the note's text. */
  .sub {
    overflow: hidden;
    color: var(--fg-subtle);
    font-size: var(--text-sm);
    font-weight: 400;
    white-space: nowrap;
    text-overflow: ellipsis;
  }

  .error {
    margin-top: var(--sp-2);
    background: none;
    padding-inline: var(--sp-2);
  }

  /* ── On a phone ──────────────────────────────────────────────────────── */

  /* The list is the app's page. Its tail clears the floating assistant
     button, and a row is the width of the screen. */
  .home {
    padding: var(--sp-2) var(--sp-2) var(--fab-clear);
  }
  .home .side-row:active {
    background: var(--bg-hover);
  }
  :global([data-phone]) .rowbody {
    padding-block: var(--sp-2);
  }

  /* The drawer reaches the foot of the screen, over the bar of apps: what is
     last in it has to clear the gesture bar and be reachable. */
  :global([data-phone]) .side-nav:not(.home) {
    padding-inline: var(--sp-3);
    padding-bottom: calc(var(--safe-bottom) + var(--sp-4));
  }
</style>
