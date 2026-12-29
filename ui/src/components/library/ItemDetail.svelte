<script lang="ts">
  // The detail panel of one library item: what it is, where you are in it,
  // your notes and history, and what it was looked up as.
  //
  // An item can hold files -- a book's EPUB, an article's PDF -- and then it
  // is read from here: **Read** opens the first of them in the reader, **Ask**
  // opens it with the assistant's rail beside it, and progress the reader
  // keeps (the page you are at) is shown under them. The first file is the
  // reading copy; any other can be made it. Files are never copied in: they
  // are chosen from the files folder (see `docs/plans/reading.md`).
  //
  // Any item can be put in **Up Next**, the Feed's queue of what to read and
  // hear next -- an article saved with nothing but its link included, which
  // Up Next opens where it lives; the action says when it is already there.
  //
  // What can be done with the item -- play, read, ask, line up, favour, delete,
  // and move it along (started, finished) -- is the action pane's, above it on
  // a desktop and floating at the foot on a phone.

  import { tick } from 'svelte'
  import { api } from '../../lib/api'
  import { formatName, hasContents, isReadable } from '../../lib/files/documents'
  import { lookupFiles } from '../../lib/files/file-lookup'
  import { formatSize } from '../../lib/files/files'
  import { files } from '../../lib/files/files.svelte'
  import { friendlyDate, plural, pluralWord } from '../../lib/format'
  import { ask, quick, slot } from '../../lib/assistant/quick.svelte'
  import { focusOnMount } from '../../lib/ui/focus'
  import { coverRatio, library } from '../../lib/library/library.svelte'
  import { phone } from '../../lib/phone/phone.svelte'
  import { canDial } from '../../lib/platform'
  import { contactWays, dialAddress } from '../../lib/library/contact'
  import { openExternal } from '../../lib/shell/open-external'
  import { openLink } from '../../lib/shell/open-link'
  import { inTopBar } from '../../lib/ui/topbar.svelte'
  import { asMenuItem, type TopBarAction } from '../../lib/ui/topbar'
  import { offer } from '../../lib/ui/offers'
  import { fitTitle } from '../../lib/editor/fit-title'
  import type { ActionPaneSpec } from '../../lib/ui/action-pane'
  import { askByVoice } from '../../lib/ui/action-pane.svelte'
  import { SEP, tidyMenu, type MenuItem } from '../../lib/ui/menu'
  import { menu } from '../../lib/ui/menu.svelte'
  import DetailShell from '../ui/DetailShell.svelte'
  import { player } from '../../lib/player/player.svelte'
  import { playRequestForFile } from '../../lib/player/podcast'
  import { proposals, recordAs } from '../../lib/assistant/proposals.svelte'
  import { mergeTags } from '../../lib/ui/tags'
  import { ratingLabel } from '../../lib/ui/rating'
  import { reader } from '../../lib/reader/reader.svelte'
  import { app } from '../../lib/state.svelte'
  import { upnext } from '../../lib/feed/upnext.svelte'
  import { looksThingsUp, sourceLabel } from '../../lib/library/websearch'
  import { ITEM_STATUSES, VIAS } from '../../lib/types'
  import type {
    ItemStatus,
    FieldDef,
    FileEntry,
    FileId,
    Item,
    ItemId,
    KindInfo,
    LogEvent,
    Purpose,
    QuickFields,
    CatchUpVia,
    SearchResult,
  } from '../../lib/types'
  import {
    VIA_LABELS,
    every,
    isContactShelf,
    lastLine,
    catchUpSource,
    lateness,
  } from '../../lib/library/keepintouch'
  import ConfirmDialog from '../ui/ConfirmDialog.svelte'
  import Avatar from '../ui/Avatar.svelte'
  import Cover from './Cover.svelte'
  import CoverSearch from './CoverSearch.svelte'
  import FilePicker from '../files/FilePicker.svelte'
  import Icon from '../ui/Icon.svelte'
  import VideoLinks from '../video/VideoLinks.svelte'
  import IconButton from '../ui/IconButton.svelte'
  import DateField from '../ui/DateField.svelte'
  import Prop from '../ui/Prop.svelte'
  import Loading from '../ui/Loading.svelte'
  import ProposalGhost from '../assistant/ProposalGhost.svelte'
  import PurposeField from '../goals/PurposeField.svelte'
  import Rating from '../ui/Rating.svelte'
  import Suggestions from '../ui/Suggestions.svelte'
  import { handedOver } from '../../lib/shell/handed-over'

  let {
    item,
    kind,
  }: {
    item: Item
    kind: KindInfo | null
  } = $props()

  const color = $derived(kind?.color ?? 'var(--accent)')
  /** What the shelf calls one of these, for a sentence. */
  const noun = $derived(kind?.singular.toLowerCase() ?? 'item')
  const unit = $derived(item.progress?.unit || kind?.progressUnit || '')
  /** A person, whose log is catch-ups and who may be due one. */
  const person = $derived(isContactShelf(kind))
  const due = $derived(person ? library.dueOf(item.id) : null)
  /** What on a person's card can be pressed to reach them. */
  const ways = $derived(person ? contactWays(item.facts) : null)
  const dials = canDial()
  /**
   * Catch-ups the assistant read out of the journal for this person and has
   * not been answered on: shown at the top of their history, where the
   * accepted row would land.
   */
  const proposedCatchUps = $derived(
    person
      ? proposals.forKind('log').filter((p) => recordAs(p, 'log')?.log.itemId === item.id)
      : [],
  )

  // A card for a person is not a book with the nouns changed: nobody "made"
  // them, rates them in stars, or queues them to read next. Wording and the
  // controls that do not apply come from here, in one place.
  const subtitleLabel = $derived(person ? 'Role or company' : 'Subtitle')
  const creatorLabel = $derived(person ? '' : 'Who made it')
  const summaryPlaceholder = $derived(person ? 'Who they are' : 'What it is')

  let confirming = $state(false)
  let tagDraft = $state('')

  /** Where the way back on a phone goes: the shelf the item was opened from. */
  const shelfName = $derived(
    library.favouritesOnly ? 'Favorites' : (library.kind?.name ?? 'Library'),
  )

  // A phone shows the item over its shelf, with the way back in the top bar.
  // The item says its own name, so the bar has no title.
  inTopBar(() => ({
    back: { label: shelfName, run: () => library.close() },
  }))

  // ── choosing a cover by hand ─────────────────────────────────────────
  //
  // For when no lookup finds the right edition, or finds nothing at all: a
  // file off the disk, the address of a picture somebody has open in a
  // browser, or a search for pictures of the thing. All three are stored in
  // the vault; none is ever hot-linked.

  let coverInput = $state<HTMLInputElement | null>(null)
  let coverUrlDraft = $state<string | null>(null)
  /**
   * Which item the picture search is open for. An id rather than a flag so
   * that moving on to another item closes it: a picture searched for one
   * book must not be one click from landing on the next.
   */
  let coverSearchFor = $state<ItemId | null>(null)

  /** The address form and the search share a place; one at a time. */
  function toggleCoverUrl() {
    coverSearchFor = null
    coverUrlDraft = coverUrlDraft === null ? '' : null
  }

  /** The four ways to change the picture. */
  const coverMenu = (): MenuItem[] =>
    tidyMenu([
      { label: 'Choose a picture…', icon: 'image', run: () => coverInput?.click() },
      { label: 'Search for a picture', icon: 'search', run: toggleCoverSearch },
      { label: 'Use the address of a picture', icon: 'link', run: toggleCoverUrl },
      SEP,
      !!item.cover && {
        label: 'Remove the cover',
        icon: 'trash',
        danger: true,
        run: () => library.removeCover(item.id),
      },
    ])

  function toggleCoverSearch() {
    coverUrlDraft = null
    coverSearchFor = coverSearchFor === item.id ? null : item.id
  }

  function pickedCover(e: Event & { currentTarget: HTMLInputElement }) {
    const file = e.currentTarget.files?.[0]
    e.currentTarget.value = ''
    if (file) void library.chooseCover(item.id, file)
  }

  async function useCoverUrl() {
    const url = coverUrlDraft?.trim()
    if (!url) return
    coverUrlDraft = null
    await library.chooseCover(item.id, url)
  }

  // ── its files, and reading it ────────────────────────────────────────
  //
  // `item.files` is ids; what a row says -- a name, a size, whether it is
  // still there -- is the catalog's, asked for again whenever the list
  // changes. A file that is no longer in the catalog is said to be gone
  // rather than left out, so it can still be taken off.

  /** The catalog's record of each file the item holds, by id. */
  let held = $state.raw<Record<FileId, FileEntry>>({})
  /** The record above is for the files the item holds now. */
  let heldReady = $state(false)
  let picking = $state(false)

  $effect(() => {
    const ids = [...item.files]
    heldReady = false
    if (ids.length === 0) {
      held = {}
      return
    }
    let stale = false
    lookupFiles(ids, { fresh: true })
      .then((found) => {
        if (stale) return
        held = Object.fromEntries(found.map((f) => [f.id, f]))
        heldReady = true
      })
      .catch(() => {
        // The catalog could not be asked: the rows say what they can.
        if (!stale) heldReady = true
      })
    return () => {
      stale = true
    }
  })

  const readableFile = (id: FileId): boolean => {
    const file = held[id]
    return file !== undefined && (isReadable(file) || hasContents(file))
  }
  /** The file Read opens: the reading copy, or -- if that is not something
   *  the reader can open -- the first that is. A file with only contents
   *  (a picture, a recording) is the last resort, so a cover listed before
   *  the book is not what Read opens. Until the catalog has said, the
   *  reading copy, which is what it will be nearly always. */
  const readingFile = $derived(
    heldReady
      ? (item.files.find((id) => held[id] !== undefined && isReadable(held[id])) ??
          item.files.find(readableFile))
      : item.files[0],
  )

  /** The recording Play plays: an audiobook's, or a film's -- the first held
   *  file the player can take. Absent for an item that is a book. */
  const playingFile = $derived.by(() => {
    for (const id of item.files) {
      const file = held[id]
      if (file && playRequestForFile(file) !== null) return file
    }
    return undefined
  })

  /** Play it from where the listener left off: the player asks the server. */
  function playIt() {
    if (playingFile) playFile(playingFile)
  }

  /** Play or pause one held file: a show's episode, an album's track. */
  function playFile(file: FileEntry) {
    const request = playRequestForFile(file)
    if (!request) return
    if (player.isCurrent(request.what)) player.toggle()
    else void player.play(request)
  }

  /** The first file is something to play, not to read: an album, a show, an
   *  audiobook, a film. */
  const playsFirst = $derived.by(() => {
    const first = item.files[0] ? held[item.files[0]] : undefined
    return first !== undefined && playRequestForFile(first) !== null
  })

  /** Where the reader left off, in the shelf's own unit: "Page 47 of 312". */
  const readerProgress = $derived.by(() => {
    const p = item.progress
    if (!p || p.position <= 0 || item.files.length === 0) return ''
    const word = p.unit ? p.unit.charAt(0).toUpperCase() + p.unit.slice(1) : ''
    return `${word ? word + ' ' : ''}${p.position}${p.total ? ` of ${p.total}` : ''}`
  })

  /** The item is in Up Next. Up Next is loaded with the window (`PlayerHost`),
   *  so this is right on the first draw. */
  const queued = $derived(upnext.isQueued({ type: 'item', id: item.id }))

  function toggleQueued() {
    const what = { type: 'item' as const, id: item.id }
    if (queued) void upnext.removeFor(what)
    else void upnext.add(what)
  }

  function read(id: FileId | undefined = readingFile) {
    if (id) void reader.openFile(id, { item: item.id })
  }

  /** Open it with the assistant's rail beside it, ready for a question. */
  function askAbout() {
    const id = readingFile
    if (id) void reader.openFile(id, { item: item.id }).then(() => reader.ask())
  }

  // ── what can be done with it ─────────────────────────────────────────
  //
  // With a book or a document to open, the main one is Read. Otherwise it is
  // moving the item along: a thing not yet started is started, one that is
  // under way is finished, and the chevron has the five statuses, in this
  // shelf’s words, as the Status row below does.

  /** Not a person, who is caught up with, nor what is there to be played. */
  const reads = $derived(!!readingFile && !person && !playsFirst)
  const nextStatus = $derived<ItemStatus>(item.status === 'active' ? 'done' : 'active')
  // A person is neither started nor finished: what one opens a contact to
  // do is to say they have been in touch.
  const statusAction = $derived<TopBarAction>(
    person
      ? {
          id: 'status',
          label: 'Mark as caught up',
          word: 'Caught up',
          icon: 'tick',
          run: () => void library.addLog(item.id, 'contact'),
        }
      : {
          id: 'status',
          label: `Mark as ${library.label(kind, nextStatus)}`,
          word: nextStatus === 'done' ? 'Finish' : 'Start',
          icon: nextStatus === 'done' ? 'tick' : 'flag',
          run: () => void library.setStatus(item.id, nextStatus),
        },
  )
  // Behind Read it is a row of the ⋯, which the pane does not offer to the
  // keys, so it is offered from here.
  $effect(() => offer(() => [reads && statusAction]))
  const playingNow = $derived(
    playingFile ? player.isPlaying({ type: 'file', id: playingFile.id }) : false,
  )

  const actionSpec = $derived<ActionPaneSpec>({
    back: phone.on ? undefined : { label: 'Close', run: () => library.close() },
    title: kind?.singular ?? 'Item',
    listen: playingFile
      ? {
          id: 'listen',
          label: playingNow ? 'Pause' : 'Listen',
          icon: playingNow ? 'pause' : 'play',
          on: playingNow || undefined,
          run: playIt,
        }
      : null,
    main: reads
      ? { id: 'read', label: 'Read', word: 'Read', icon: 'book', run: () => read() }
      : statusAction,
    variants: reads
      ? undefined
      : (): MenuItem[] =>
          ITEM_STATUSES.map((status) => ({
            label: library.label(kind, status),
            checked: item.status === status,
            run: () => void library.setStatus(item.id, status),
          })),
    more: reads ? () => [asMenuItem(statusAction, 'library')] : undefined,
    voice: askByVoice(),
    actions: [
      !!readingFile &&
        !reads && {
          id: 'read',
          label: 'Read',
          icon: 'book',
          run: () => read(),
        },
      {
        id: 'favourite',
        label: item.favourite ? 'Remove from favorites' : 'Add to favorites',
        icon: 'star',
        on: item.favourite,
        run: () => void library.toggleFavourite(item.id),
      },
      !person &&
        app.canShow('feed') && {
          id: 'upnext',
          label: queued ? 'Remove from Up Next' : 'Add to Up Next',
          icon: 'queue-add',
          on: queued,
          run: toggleQueued,
        },
      !!readingFile && {
        id: 'ask',
        label: 'Read and ask about it',
        icon: 'sparkle',
        run: askAbout,
      },
      {
        id: 'delete',
        label: 'Delete',
        icon: 'trash',
        danger: true,
        run: () => (confirming = true),
      },
    ],
  })

  function factsOf(file: FileEntry): string {
    return [
      formatName(file),
      formatSize(file.size),
      file.status.state === 'trashed' ? 'In Recently deleted' : '',
      file.status.state === 'missing' ? 'Not found in your folder' : '',
    ]
      .filter(Boolean)
      .join(' · ')
  }

  function attach(picked: FileEntry[]) {
    picking = false
    if (picked.length > 0) {
      void library.attachFiles(
        item.id,
        picked.map((f) => f.id),
      )
    }
  }

  /** Move a file to the front: it is the one Read opens and the assistant
   *  reads. Saved as any other edit to the item is. */
  function makeReadingCopy(id: FileId) {
    edit(() => (item.files = [id, ...item.files.filter((f) => f !== id)]))
  }

  /** Show it in Files, where a missing or trashed file can be put back. */
  async function showInFiles(id: FileId) {
    if (handedOver('files', `show:${id}`)) return
    if (!(await app.goTo('files'))) return
    await files.start()
    files.focus(id)
  }

  // ── re-looking something up ──────────────────────────────────────────
  //
  // Offered rather than automatic. The metadata on an item is only ever
  // refreshed because somebody asked, so a shelf never changes under you
  // while you are reading it.

  let matches = $state<SearchResult[]>([])
  let matching = $state(false)
  let matchError = $state<string | null>(null)
  let showMatches = $state(false)

  // ── what the quick model found ───────────────────────────────────────
  //
  // Two jobs, and they sit at opposite ends of the same lookup. `library.pick`
  // decides which of six results is the thing; `library.fields` reads the top
  // few and fills in the shelf's own declared fields, which is the only way
  // an article, a recipe or a shelf somebody invented ever gets anything but
  // a blurb -- `SearchResult::facts` is empty for a plain web search.
  //
  // Neither writes. The fields arrive as chips, one per field, because
  // accepting "the author is Frank Herbert" and rejecting "the year is 2021"
  // has to be two decisions.

  let fieldChips = $state<{ key: string; label: string }[]>([])
  let fieldValues = $state<Record<string, string>>({})
  let fieldsBusy = $state(false)
  const fieldSlot = slot<QuickFields>()

  async function suggestFields() {
    fieldsBusy = true
    await fieldSlot.run(
      'library.fields',
      () => api.quickItemFields(item.id),
      (found) => {
        fieldsBusy = false
        if (!found) return
        const chips: { key: string; label: string }[] = []
        const values: Record<string, string> = {}
        // Gaps only. What is already on the record survives a lookup that
        // disagrees with it -- the same rule `websearch::apply` enforces in
        // Rust, applied here so the chip is never even offered.
        if (found.creator && !item.creator.trim()) {
          chips.push({ key: 'creator', label: found.creator })
          values.creator = found.creator
        }
        if (found.year != null && item.year == null) {
          chips.push({ key: 'year', label: String(found.year) })
          values.year = String(found.year)
        }
        for (const [key, value] of Object.entries(found.facts)) {
          if ((item.facts[key] ?? '').trim()) continue
          const label = kind?.fields.find((f) => f.key === key)?.label ?? key
          chips.push({ key: `fact:${key}`, label: `${label}: ${value}` })
          values[`fact:${key}`] = value
        }
        fieldChips = chips
        fieldValues = values
      },
    )
    fieldsBusy = false
  }

  function acceptField(key: string) {
    const value = fieldValues[key]
    if (value == null) return
    edit(() => {
      if (key === 'creator') item.creator = value
      else if (key === 'year') item.year = Number(value)
      else item.facts[key.slice('fact:'.length)] = value
    })
  }

  async function findMatches() {
    if (!kind) return
    showMatches = true
    matching = true
    matchError = null
    try {
      // Through the store, not `web` directly: it is what routes a vault
      // that locked mid-lookup to the lock screen rather than leaving an
      // unhandled rejection and "Nothing found" on screen.
      const outcome = await library.lookup(kind.id, item.title, 6)
      matches = outcome.results
      matchError = outcome.error
      // Which of them is the thing. A hint drawn on one row rather than a
      // choice made for anybody: the list is on screen and somebody is
      // looking at it, so the most this is allowed to do is point.
      suggested = null
      if (matches.length > 1) {
        void ask('library.pick', () =>
          api.quickPickResult({ kindId: kind.id, query: item.title, results: matches }),
        ).then((index) => {
          suggested = index
        })
      }
    } finally {
      matching = false
    }
  }

  /** Which result the quick model thinks is the thing. Null is a real answer. */
  let suggested = $state<number | null>(null)

  async function choose(hit: SearchResult) {
    showMatches = false
    // `true`: this is the explicit re-fetch, so it may replace the byline and
    // the facts a previous lookup filled in. It still cannot touch the notes,
    // the rating or the status -- that rule lives in the Rust core.
    await library.applyMetadata(item.id, hit, true)
  }

  // ── editing ──────────────────────────────────────────────────────────

  function edit(patch: () => void) {
    patch()
    library.touch(item.id)
  }

  function addTag() {
    const tag = tagDraft.trim().replace(/^#/, '')
    tagDraft = ''
    if (!tag) return
    const merged = mergeTags(item.tags, [tag])
    if (merged.length === item.tags.length) return
    edit(() => (item.tags = merged))
  }

  function setFact(key: string, value: string) {
    edit(() => {
      if (value.trim()) item.facts[key] = value
      // A field cleared to nothing is a fact removed, not a fact that is the
      // empty string -- otherwise the detail panel keeps drawing a blank row.
      else delete item.facts[key]
    })
  }

  function setYear(raw: string) {
    const year = Number.parseInt(raw, 10)
    edit(() => (item.year = Number.isFinite(year) ? year : null))
  }

  async function commitProgress(raw: string) {
    const position = Number.parseInt(raw, 10)
    if (!Number.isFinite(position) || position < 0) return
    await library.setProgress(item.id, position, item.progress?.total ?? null, true)
  }

  function setTotal(raw: string) {
    const total = Number.parseInt(raw, 10)
    edit(() => {
      const position = item.progress?.position ?? 0
      item.progress = {
        position,
        total: Number.isFinite(total) && total > 0 ? total : null,
        unit: unit || 'step',
      }
    })
  }

  /**
   * What a log row says, in this shelf's language.
   *
   * `verbs.log` is the past participle -- "read", "watched", "ate at" -- so
   * it lands mid-sentence and the row reads as a sentence rather than as a
   * database event name.
   */
  function logLabel(event: LogEvent): string {
    const verb = kind?.verbs.log ?? ''
    switch (event) {
      case 'started':
        return 'Started'
      // The verb alone: "Read", "Watched", "Ate at". Saying "Finished — read
      // it" puts the same fact twice on a line that is already narrow.
      case 'finished':
        return verb ? verb[0]!.toUpperCase() + verb.slice(1) : 'Finished'
      // "Again" rather than the verb again, because "Ate at again" is a
      // sentence no shelf's wording makes read well.
      case 'revisited':
        return 'Again'
      case 'contact':
        return 'Caught up'
      case 'progress':
        return 'Progress'
      case 'stopped':
        return 'Set aside'
      default:
        return 'Note'
    }
  }

  const shownFields = $derived(kind?.fields ?? [])
  /** The one-line fields, drawn as rows of the details. */
  const rowFields = $derived(shownFields.filter((f) => f.fieldType !== 'list'))

  // ── lists: ingredients, a method ─────────────────────────────────────
  //
  // A list wants the panel's width and as many lines as it has, so it is a
  // section of its own rather than a row squeezed beside a label. One with
  // nothing in it is only a button, because the Drinks shelf has a method
  // for a cocktail and none for a beer, and two empty boxes on every beer
  // would be the panel asking a question that does not apply.

  /** `item:key` for each empty list somebody has opened, or is typing in. */
  let opened = $state<string[]>([])
  const listFields = $derived(shownFields.filter((f) => f.fieldType === 'list'))
  const isOpen = (field: FieldDef) =>
    (item.facts[field.key] ?? '').trim() !== '' || opened.includes(`${item.id}:${field.key}`)
  const openLists = $derived(listFields.filter(isOpen))
  const closedLists = $derived(listFields.filter((f) => !isOpen(f)))

  // ── what is empty is folded away ─────────────────────────────────────
  //
  // Only what has a value is a row. The rest are named by one "Add…" menu, so
  // an item is not a form of blanks. A row once opened or typed in stays while
  // the item is up, even emptied.

  const revealed = (key: string) => opened.includes(`${item.id}:${key}`)
  function reveal(key: string) {
    if (!revealed(key)) opened = [...opened, `${item.id}:${key}`]
  }
  async function add(key: string, control: string) {
    reveal(key)
    await tick()
    document.getElementById(control)?.focus()
  }

  const showSubtitle = $derived(item.subtitle !== '' || revealed('+subtitle'))
  const showProgress = $derived(
    !!kind?.progressUnit && (!!item.progress || item.status === 'active' || revealed('+progress')),
  )
  const showPurpose = $derived(!!item.purpose || revealed('+purpose'))
  const showYear = $derived(item.year != null || revealed('+year'))
  const showTags = $derived(item.tags.length > 0 || revealed('+tags'))
  /** A person's circle is what says when they are due, so it is always there
   *  to be picked, and the number of days with it until something says. */
  const always = (field: FieldDef) =>
    person && (field.key === 'circle' || (field.key === 'every_days' && !due))
  const hasRow = (field: FieldDef) =>
    always(field) || (item.facts[field.key] ?? '').trim() !== '' || revealed(field.key)

  const missing = $derived(
    [
      !showSubtitle && { key: '+subtitle', label: subtitleLabel, id: 'item-subtitle' },
      !!kind?.progressUnit &&
        !showProgress && { key: '+progress', label: 'Progress', id: 'item-position' },
      !showPurpose && { key: '+purpose', label: 'Goal or area', id: '' },
      !showYear && { key: '+year', label: 'Year', id: 'item-year' },
      ...rowFields
        .filter((f) => !hasRow(f))
        .map((f) => ({ key: f.key, label: f.label, id: `fact-${f.key}` })),
      ...closedLists.map((f) => ({ key: f.key, label: f.label, id: `list-${f.key}` })),
      !showTags && { key: '+tags', label: 'Tags', id: 'item-tags' },
    ].filter((m) => !!m),
  )
  const addMenu = (): MenuItem[] =>
    missing.map((m) => ({ label: m.label, run: () => void add(m.key, m.id) }))

  /** Keep a list on screen while it is being written in, even emptied. */
  function holdOpen(field: FieldDef) {
    const key = `${item.id}:${field.key}`
    if (!opened.includes(key)) opened = [...opened, key]
  }

  /**
   * What a text field offers as you type: the shelf's suggestions, then
   * whatever has already been written in that field on this shelf -- so the
   * "Waterfall" you typed on one place is offered on the next.
   */
  function choicesFor(field: FieldDef): string[] {
    if (field.fieldType !== 'text') return []
    const seen = new Set<string>()
    const out: string[] = []
    const used = library.items
      .filter((i) => i.kindId === item.kindId)
      .map((i) => i.facts[field.key]?.trim() ?? '')
    for (const value of [...(field.suggestions ?? []), ...used.sort()]) {
      const folded = value.toLowerCase()
      if (!value || seen.has(folded)) continue
      seen.add(folded)
      out.push(value)
    }
    return out
  }
  /**
   * Facts with no field definition behind them.
   *
   * They arise when a field is removed from a shelf: the value is kept
   * deliberately (see `Kind::field_label`), so putting the field back brings
   * four hundred books' worth of it with it. Shown greyed, with a way to
   * delete, rather than hidden — a value you cannot see or remove is worse
   * than one you can do both to.
   */
  const orphanFacts = $derived(
    Object.keys(item.facts)
      .filter((key) => !shownFields.some((f) => f.key === key))
      .sort(),
  )
</script>

<aside class="detail" style="--tint: {color}">
  <DetailShell spec={actionSpec} label="Actions for this {noun}">
    <div class="scroll body">
      <div class="hero">
        <div class="art">
          <button
            class="cover-pick"
            class:round={person}
            aria-label={item.cover ? 'Change the cover' : 'Add a cover'}
            data-menu-trigger
            aria-haspopup="menu"
            disabled={library.enriching}
            onclick={(e) => menu.show(e, coverMenu())}
          >
            {#if person && !item.cover}
              <Avatar name={item.title} size={phone.on ? 96 : 116} />
            {:else}
              <Cover
                blob={item.cover}
                title={item.title}
                symbol={kind?.icon}
                {color}
                ratio={coverRatio(kind)}
              />
            {/if}
          </button>
          <input
            bind:this={coverInput}
            class="hidden"
            type="file"
            accept="image/*"
            aria-label="Cover picture"
            onchange={pickedCover}
          />
          <button
            class="cover-change"
            data-menu-trigger
            aria-haspopup="menu"
            disabled={library.enriching}
            onclick={(e) => menu.show(e, coverMenu())}
            >{item.cover ? 'Change' : 'Add'}
            {person ? 'photo' : 'cover'}</button
          >
          {#if !item.cover && item.coverUrl}
            <!-- The address is known and the picture is not here: a lookup that
               found the details while the network was flaky. One button
               rather than a second search. -->
            <button
              class="btn btn-outline btn-sm cover-fetch"
              disabled={library.enriching}
              onclick={() => void library.fetchCover(item.id)}
            >
              <Icon name="image" size={13} /> Get the cover
            </button>
          {/if}
        </div>

        <div class="head">
          <input
            class="field-quiet title"
            value={item.title}
            placeholder="Title"
            aria-label="Title"
            oninput={(e) => edit(() => (item.title = e.currentTarget.value))}
          />
          {#if showSubtitle}
            <input
              id="item-subtitle"
              class="field-quiet creator subtitle"
              value={item.subtitle}
              placeholder={subtitleLabel}
              aria-label={subtitleLabel}
              onfocus={() => reveal('+subtitle')}
              oninput={(e) => edit(() => (item.subtitle = e.currentTarget.value))}
            />
          {/if}
          {#if !person}
            <input
              class="field-quiet creator"
              value={item.creator}
              placeholder={creatorLabel}
              aria-label="Creator"
              oninput={(e) => edit(() => (item.creator = e.currentTarget.value))}
            />

            <!-- Stars are for things you consume. The rating stays stored on a
               card that already has one; it is only not offered here. -->
            <div class="mine">
              <Rating
                value={item.rating}
                size={phone.on ? 28 : 19}
                showNumber
                label="Your rating"
                onchange={(v: number | null) => void library.rate(item.id, v)}
              />
            </div>
          {/if}

          {#each item.external as rating (rating.source)}
            <!-- Plain text on one line, not stars: a row of small stars under
               your own rating read as a second copy of it. -->
            <div class="theirs" title="Rating from {rating.source}">
              <!-- The separator is interpolated rather than written as text
                 between the tags: Svelte collapses the newline the formatter
                 puts there, so a literal "·" loses the space before it. -->
              <span>
                {rating.source}
                {ratingLabel(rating.score)}{rating.count
                  ? ` \u00b7 ${plural(rating.count, 'rating')}`
                  : ''}
              </span>
            </div>
          {/each}

          <!-- Where the reader left off, for a file the reader can open. -->
          {#if readingFile && readerProgress}<span class="read-at">{readerProgress}</span>{/if}
        </div>
      </div>

      {#if coverUrlDraft !== null}
        <form
          class="cover-url"
          onsubmit={(e) => {
            e.preventDefault()
            void useCoverUrl()
          }}
        >
          <input
            class="field"
            type="url"
            placeholder="https://… address of a picture"
            aria-label="Picture address"
            bind:value={coverUrlDraft}
            use:focusOnMount
            onkeydown={(e) => {
              if (e.key === 'Escape') coverUrlDraft = null
            }}
          />
          <button class="btn btn-outline btn-sm" type="submit" disabled={!coverUrlDraft.trim()}
            >Use</button
          >
        </form>
      {:else if coverSearchFor === item.id}
        <CoverSearch {item} ratio={coverRatio(kind)} onclose={() => (coverSearchFor = null)} />
      {/if}

      {#if person}
        <!-- Keeping in touch, in one line: how often, how it stands, and when
           last. Somebody with no circle and no frequency is never suggested,
           and says so rather than leaving the line out. -->
        {#if due}
          <p class="touch" class:late={due.daysOver > 0}>
            <span class="lead">{lateness(due)}</span>
            · {every(due.everyDays)} · {lastLine(due, friendlyDate)}
          </p>
        {:else}
          <p class="touch">
            Pick a circle (Inner circle, Close, Occasional) or a number of days to see when they’re
            due.
          </p>
        {/if}
      {/if}

      <div class="props">
        <Prop label="Status" for="item-status">
          <select
            id="item-status"
            class="field-quiet"
            value={item.status}
            onchange={(e) => void library.setStatus(item.id, e.currentTarget.value as ItemStatus)}
          >
            {#each ITEM_STATUSES as status (status)}
              <option value={status}>{library.label(kind, status)}</option>
            {/each}
          </select>
        </Prop>

        {#if showProgress}
          <Prop label="Progress" for="item-position" tall={!!item.progress?.total}>
            <div class="progress">
              <input
                id="item-position"
                class="field-quiet num"
                type="number"
                min="0"
                placeholder="0"
                value={item.progress?.position ?? ''}
                aria-label="Position"
                onfocus={() => reveal('+progress')}
                onchange={(e) => void commitProgress(e.currentTarget.value)}
              />
              <span class="of">of</span>
              <input
                class="field-quiet num"
                type="number"
                min="0"
                placeholder="?"
                value={item.progress?.total ?? ''}
                aria-label="Total"
                onfocus={() => reveal('+progress')}
                onchange={(e) => setTotal(e.currentTarget.value)}
              />
              <span class="of">{pluralWord(item.progress?.total ?? 2, unit || 'step')}</span>
            </div>
            {#if item.progress?.total}
              <div class="track" aria-hidden="true">
                <span
                  style="width: {Math.min(
                    100,
                    (item.progress.position / item.progress.total) * 100,
                  )}%"
                ></span>
              </div>
            {/if}
          </Prop>
        {/if}

        <!-- Which goal or area of life this is for, like the same row on a
           task; the list's own menu files things here too. -->
        {#if showPurpose}
          <Prop label="Goal or area">
            <PurposeField
              value={item.purpose}
              placeholder="No goal or area"
              onchange={(next: Purpose | null) => {
                reveal('+purpose')
                edit(() => (item.purpose = next))
              }}
            />
          </Prop>
        {/if}

        <!-- `friendlyDate`, not the long form: a panel is narrow, and the same
           shortening is what the history below uses. -->
        {#if item.startedOn}
          <Prop label="Started"><span>{friendlyDate(item.startedOn)}</span></Prop>
        {/if}
        {#if item.finishedOn}
          <Prop label="Finished"><span>{friendlyDate(item.finishedOn)}</span></Prop>
        {/if}

        {#if showYear}
          <Prop label="Year" for="item-year">
            <input
              id="item-year"
              class="field-quiet"
              type="number"
              value={item.year ?? ''}
              onfocus={() => reveal('+year')}
              oninput={(e) => setYear(e.currentTarget.value)}
            />
          </Prop>
        {/if}
        {#each rowFields.filter(hasRow) as field (field.key)}
          <Prop label={field.label} for="fact-{field.key}" tall={field.fieldType === 'multiline'}>
            {#if field.fieldType === 'multiline'}
              <textarea
                id="fact-{field.key}"
                class="field-quiet"
                rows="2"
                placeholder={field.placeholder}
                value={item.facts[field.key] ?? ''}
                onfocus={() => reveal(field.key)}
                oninput={(e) => setFact(field.key, e.currentTarget.value)}
              ></textarea>
            {:else if field.fieldType === 'date'}
              <DateField
                id="fact-{field.key}"
                class="field-quiet"
                label={field.label}
                value={item.facts[field.key] ?? ''}
                onchange={(iso: string) => {
                  reveal(field.key)
                  setFact(field.key, iso)
                }}
              />
            {:else}
              {@const choices = choicesFor(field)}
              <div class="reach">
                <input
                  id="fact-{field.key}"
                  class="field-quiet"
                  type={field.fieldType === 'number' ? 'number' : 'text'}
                  placeholder={field.placeholder}
                  value={item.facts[field.key] ?? ''}
                  list={choices.length > 0 ? `fact-choices-${field.key}` : undefined}
                  onfocus={() => reveal(field.key)}
                  oninput={(e) => setFact(field.key, e.currentTarget.value)}
                />
                {#if field.key === 'email' && ways?.email}
                  {@const email = ways.email}
                  <IconButton
                    icon="mail"
                    label="Email"
                    size={phone.on ? 'medium' : 'small'}
                    onclick={() => void openLink(`mailto:${encodeURI(email)}`)}
                  />
                {:else if field.key === 'phone' && ways?.phone && dials}
                  {@const number = ways.phone}
                  <span class="calls">
                    <IconButton
                      icon="smartphone"
                      label="Call"
                      size={phone.on ? 'medium' : 'small'}
                      onclick={() => void openExternal(dialAddress('tel', number))}
                    />
                    <IconButton
                      icon="chat"
                      label="Message"
                      size={phone.on ? 'medium' : 'small'}
                      onclick={() => void openExternal(dialAddress('sms', number))}
                    />
                  </span>
                {/if}
              </div>
              {#if choices.length > 0}
                <datalist id="fact-choices-{field.key}">
                  {#each choices as choice (choice)}
                    <option value={choice}></option>
                  {/each}
                </datalist>
              {/if}
            {/if}
          </Prop>
        {/each}
        <!-- Kept from a field the shelf no longer has: shown, so it can be
           seen and cleared. -->
        {#each orphanFacts as key (key)}
          <Prop label={key} for="fact-{key}" tip="This shelf has no “{key}” field anymore.">
            <input
              id="fact-{key}"
              class="field-quiet"
              value={item.facts[key] ?? ''}
              oninput={(e) => setFact(key, e.currentTarget.value)}
            />
          </Prop>
        {/each}

        {#if showTags}
          <Prop label="Tags" for="item-tags" tall>
            <div class="tags">
              {#each item.tags as tag (tag)}
                <button
                  class="tag"
                  title="Remove"
                  onclick={() => edit(() => (item.tags = item.tags.filter((t) => t !== tag)))}
                >
                  {tag}<Icon name="close" size={11} />
                </button>
              {/each}
              <input
                id="item-tags"
                class="tag-add"
                placeholder="Add a tag"
                bind:value={tagDraft}
                onfocus={() => reveal('+tags')}
                onblur={addTag}
                onkeydown={(e) => {
                  if (e.key === 'Enter') {
                    e.preventDefault()
                    addTag()
                  }
                }}
              />
            </div>
          </Prop>
        {/if}
      </div>

      {#if missing.length > 0}
        <div class="add-facts">
          <button
            class="btn btn-sm"
            data-menu-trigger
            aria-haspopup="menu"
            onclick={(e) => (menu.at ? menu.close() : menu.show(e, addMenu()))}
          >
            <Icon name="plus" size={12} /> Add…
          </button>
        </div>
      {/if}

      {#if files.supported}
        {#if item.files.length > 0}
          <section>
            <div class="head-row">
              <h3 class="eyebrow">Files</h3>
              <button class="btn btn-outline btn-sm" onclick={() => (picking = true)}>
                <Icon name="paperclip" size={12} /> Attach a file…
              </button>
            </div>
            <ul class="held">
              {#each item.files as id, i (id)}
                {@const file = held[id]}
                <li class="held-row" class:gone={heldReady && !file}>
                  <span class="held-icon"><Icon name="file" size={15} /></span>
                  <span class="held-text">
                    {#if file && readableFile(id)}
                      <button class="held-name" title="Read it" onclick={() => read(id)}>
                        {file.name}
                      </button>
                    {:else}
                      <span class="held-name">
                        {file ? file.name : heldReady ? 'No longer in your files' : '…'}
                      </span>
                    {/if}
                    <span class="held-facts">
                      {#if i === 0}<span class="copy"
                          >{playsFirst ? 'Plays first' : 'Opens with Read'}</span
                        >{/if}
                      {file ? factsOf(file) : ''}
                    </span>
                  </span>
                  <span class="held-acts">
                    {#if file && playRequestForFile(file) !== null}
                      {@const playing = player.isPlaying({ type: 'file', id })}
                      <IconButton
                        icon={playing ? 'pause' : 'play'}
                        label="{playing ? 'Pause' : 'Play'} {file.name}"
                        size={phone.on ? 'medium' : 'small'}
                        filled
                        onclick={() => playFile(file)}
                      />
                    {/if}
                    {#if i > 0}
                      <IconButton
                        icon="book"
                        label={playsFirst
                          ? `Play ${file?.name ?? 'this file'} first`
                          : `Open ${file?.name ?? 'this file'} with Read`}
                        size={phone.on ? 'medium' : 'small'}
                        onclick={() => makeReadingCopy(id)}
                      />
                    {/if}
                    <IconButton
                      icon="folder"
                      label="Show {file?.name ?? 'this file'} in Files"
                      size={phone.on ? 'medium' : 'small'}
                      onclick={() => void showInFiles(id)}
                    />
                    <IconButton
                      icon="close"
                      label="Remove {file?.name ?? 'this file'} (it stays in Files)"
                      size={phone.on ? 'medium' : 'small'}
                      onclick={() => void library.detachFile(item.id, id)}
                    />
                  </span>
                </li>
              {/each}
            </ul>
          </section>
        {:else}
          <!-- Nothing attached, so only a way to: most shelves never hold a file,
             and an empty heading on every film would be asking a question that
             does not apply. -->
          <div class="add-lists">
            <button class="btn btn-outline btn-sm" onclick={() => (picking = true)}>
              <Icon name="paperclip" size={12} /> Attach a file…
            </button>
          </div>
        {/if}
      {/if}

      <section>
        <h3 class="eyebrow">About</h3>
        <!-- The blurb, usually in the source's words, and editable because a
           source gets it wrong. What you think still goes in Notes: keeping
           the two apart is what lets a re-fetch replace this and never that. -->
        <textarea
          class="field-quiet summary"
          rows="3"
          placeholder={summaryPlaceholder}
          value={item.summary}
          oninput={(e) => edit(() => (item.summary = e.currentTarget.value))}
        ></textarea>
      </section>

      {#each openLists as field (field.key)}
        <section>
          <h3 class="eyebrow"><label for="list-{field.key}">{field.label}</label></h3>
          <textarea
            id="list-{field.key}"
            class="field-quiet list"
            rows="3"
            placeholder={field.placeholder || 'One per line'}
            value={item.facts[field.key] ?? ''}
            onfocus={() => holdOpen(field)}
            oninput={(e) => setFact(field.key, e.currentTarget.value)}
          ></textarea>
        </section>
      {/each}
      <section>
        <h3 class="eyebrow">Notes</h3>
        <textarea
          class="field-quiet notes"
          rows="4"
          placeholder="What you thought…"
          value={item.notes}
          oninput={(e) => edit(() => (item.notes = e.currentTarget.value))}
        ></textarea>
        <VideoLinks text={item.notes} />
      </section>

      {#if item.links.length > 0}
        <section>
          <h3 class="eyebrow">Links</h3>
          <ul class="links">
            {#each item.links as link (link.url)}
              <li>
                <!-- Opened in the system browser by the shell, never here: the
                   webview has no network permission at all. -->
                <a href={link.url} target="_blank" rel="noreferrer noopener">
                  <Icon name="link" size={13} />{link.label || link.url}
                </a>
              </li>
            {/each}
          </ul>
          <VideoLinks text={item.links.map((link) => link.url).join('\n')} />
        </section>
      {/if}

      <section>
        <div class="head-row">
          <h3 class="eyebrow">History</h3>
          <div class="log-actions">
            <button
              class="btn btn-outline btn-sm"
              onclick={() => void library.addLog(item.id, 'note')}
            >
              <Icon name="plus" size={12} /> Note
            </button>
            <button
              class="btn btn-outline btn-sm"
              onclick={() => void library.addLog(item.id, person ? 'contact' : 'revisited')}
            >
              <Icon name="refresh" size={12} />
              {person ? 'Caught up' : 'Again'}
            </button>
          </div>
        </div>

        {#each proposedCatchUps as p (p.id)}
          <ProposalGhost proposal={p} {color} />
        {/each}

        {#if library.logs.length === 0}
          <p class="empty">
            No history yet. Marking this {kind?.singular.toLowerCase() ?? 'item'} as
            {library.label(kind, 'done').toLowerCase()} starts it.
          </p>
        {:else}
          <ol class="log">
            {#each library.logs as entry (entry.id)}
              <li>
                <span class="when">{friendlyDate(entry.date)}</span>
                <span class="what">
                  {#if person && (entry.event === 'contact' || entry.event === 'revisited')}
                    <select
                      class="field-quiet via"
                      aria-label="How you were in touch"
                      title={catchUpSource(entry.source) || 'How you were in touch'}
                      value={entry.via ?? ''}
                      onchange={(e) => {
                        entry.via = (e.currentTarget.value || null) as CatchUpVia | null
                        void library.saveLogEntry(entry)
                      }}
                    >
                      <option value="">Caught up</option>
                      {#each VIAS as via (via)}
                        <option value={via}>{VIA_LABELS[via]}</option>
                      {/each}
                    </select>
                  {:else}
                    <span class="event">{logLabel(entry.event)}</span>
                  {/if}
                  {#if entry.position !== null && entry.position !== undefined}
                    <!-- `plural`, not the bare unit: "412 page" is a typo the
                     eye trips over every time it reads the column. -->
                    <span class="at">{plural(entry.position, unit || 'step')}</span>
                  {/if}
                  <!-- A box that grows, so a long note wraps and is read
                       whole. It is still one line of writing: Enter ends it. -->
                  <textarea
                    use:fitTitle={entry.note}
                    class="log-note"
                    rows="1"
                    aria-label="Note"
                    placeholder="Add a note"
                    value={entry.note}
                    oninput={(e) => (entry.note = e.currentTarget.value)}
                    onkeydown={(e) => {
                      if (e.key === 'Enter' && !e.isComposing) {
                        e.preventDefault()
                        e.currentTarget.blur()
                      }
                    }}
                    onblur={() => void library.saveLogEntry(entry)}
                  ></textarea>
                </span>
                <IconButton
                  icon="close"
                  label="Remove this entry"
                  size={phone.on ? 'medium' : 'small'}
                  class="unlog"
                  onclick={() => void library.removeLog(entry.id)}
                />
              </li>
            {/each}
          </ol>
        {/if}
      </section>

      <!-- Not on a shelf that looks nothing up: a person's card is filled in
         by the person who knows them, not by a search for their name. -->
      {#if !kind || looksThingsUp(kind)}
        <section>
          <div class="head-row">
            <h3 class="eyebrow">Details online</h3>
            <div class="head-actions">
              {#if quick.enabled('library.fields')}
                <button
                  class="btn btn-outline btn-sm ai"
                  disabled={fieldsBusy}
                  onclick={() => void suggestFields()}
                >
                  <Icon name="sparkle" size={12} />
                  Fill in blanks
                </button>
              {/if}
              <button
                class="btn btn-outline btn-sm ai"
                disabled={library.enriching || matching}
                onclick={findMatches}
              >
                <Icon name="sparkle" size={12} />
                {item.source ? 'Look up again' : 'Look this up'}
              </button>
            </div>
          </div>

          <!-- One chip per field, because accepting the author and rejecting the
             year has to be two decisions. Only fields that are empty are ever
             offered: what you typed survives a lookup that disagrees. -->
          <Suggestions
            scope={item.id}
            items={fieldChips}
            busy={fieldsBusy}
            label="Found:"
            onaccept={acceptField}
            ondismiss={() => fieldSlot.dismiss(() => (fieldChips = []))}
          />

          {#if showMatches}
            {#if matching}
              <Loading label="Searching…" />
            {:else if matchError}
              <p class="empty err">{matchError}</p>
            {:else if matches.length === 0}
              <p class="empty">Nothing found for “{item.title}”.</p>
            {:else}
              <p class="empty">
                Picking one replaces the title, author and details. Your rating, notes, history and
                lists stay.
              </p>
              <div class="matches">
                {#each matches as hit, i (hit.url || hit.title + i)}
                  <button
                    class="match"
                    class:picked={suggested === i}
                    onclick={() => void choose(hit)}
                  >
                    <span class="m-title">
                      {hit.title}
                      {#if suggested === i}
                        <span class="hint-tag"><Icon name="sparkle" size={10} /> Best match</span>
                      {/if}
                    </span>
                    {#if hit.creator || hit.year}
                      <span class="m-sub"
                        >{hit.creator}{#if hit.creator && hit.year}&nbsp;·&nbsp;{/if}{hit.year ??
                          ''}</span
                      >
                    {/if}
                  </button>
                {/each}
              </div>
            {/if}
          {:else if item.source}
            <p class="empty">Filled in from {sourceLabel(item.source)}.</p>
          {/if}
        </section>
      {/if}
    </div>
  </DetailShell>
</aside>

{#if picking}
  <FilePicker
    title="Attach a file"
    note="Pick files to attach. Read opens the first one."
    multiple
    confirm="Attach"
    taken={item.files}
    onchoose={attach}
    onclose={() => (picking = false)}
  />
{/if}

{#if confirming}
  <ConfirmDialog
    title={'Delete “' + item.title + '”?'}
    detail="Its notes, rating and history go too. You can restore it from Recently deleted."
    confirmLabel="Delete"
    onconfirm={() => {
      confirming = false
      void library.remove(item.id)
    }}
    oncancel={() => (confirming = false)}
  />
{/if}

<style>
  /* A field with the buttons that write to or call what it holds. */
  .reach {
    display: flex;
    /* In a column too narrow for a number and its two buttons, they go to
       the line under it. */
    flex-wrap: wrap;
    align-items: center;
    justify-content: flex-end;
    gap: var(--sp-1);
  }
  .reach .field-quiet {
    flex: 1 1 10em;
    min-width: 0;
  }
  :global([data-phone]) .reach .field-quiet {
    flex-basis: 8em;
  }
  .calls {
    display: flex;
    gap: var(--sp-1);
  }
  .head-actions {
    display: flex;
    flex: none;
    gap: var(--sp-2);
  }

  /* A hint on one row, not a choice made for anybody: the list is on screen
     and somebody is looking at it, so the most this may do is point. */
  .match.picked {
    background: var(--bg-active);
  }

  .hint-tag {
    display: inline-flex;
    align-items: center;
    gap: 2px;
    margin-left: var(--sp-2);
    color: var(--fg-subtle);
    font-size: var(--text-xs);
  }
  .hint-tag :global(svg),
  .ai :global(svg) {
    color: var(--wing-ink);
  }

  .detail {
    width: var(--detail-w);
    flex: none;
    display: flex;
    flex-direction: column;
    min-height: 0;
    background: var(--bg-panel);
    border-left: 1px solid var(--border);
  }

  .body {
    flex: 1;
    padding: var(--sp-4);
    display: flex;
    flex-direction: column;
    gap: var(--sp-5);
  }

  .hero {
    display: flex;
    gap: var(--sp-3);
  }
  .art {
    width: 116px;
    flex: none;
  }
  .cover-pick.round {
    overflow: hidden;
    aspect-ratio: 1;
    border-radius: 50%;
  }
  .cover-pick {
    display: block;
    width: 100%;
    padding: 0;
    border-radius: var(--radius-sm);
  }
  .cover-pick:hover:not(:disabled) {
    opacity: 0.85;
  }
  .hidden {
    display: none;
  }
  /* One quiet word for the four ways to change it, where there were four
     buttons in a row too narrow to say what any of them did. */
  .cover-change {
    display: block;
    width: 100%;
    height: var(--ctl-sm);
    margin-top: 2px;
    border-radius: var(--radius-sm);
    color: var(--fg-subtle);
    font-size: var(--text-sm);
    font-weight: 500;
  }
  .cover-change:hover:not(:disabled) {
    background: var(--bg-hover);
    color: var(--fg);
  }
  .cover-change:disabled {
    opacity: 0.45;
  }
  .cover-url {
    display: flex;
    gap: var(--sp-2);
    margin-top: calc(var(--sp-3) * -1);
  }
  .cover-url input {
    flex: 1;
    min-width: 0;
    height: var(--ctl-sm);
    font-size: var(--text-sm);
  }
  .cover-fetch {
    width: 100%;
    margin-top: var(--sp-1);
  }

  .head {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  /* Quiet fields: they read as the card's heading until pointed at. Pulled
     out by their padding, so the words keep the column's left edge. */
  .title,
  .creator {
    width: calc(100% + 2 * var(--sp-2));
    margin-left: calc(var(--sp-2) * -1);
  }
  .title {
    font-family: var(--font-read);
    font-size: var(--text-lg);
    font-weight: 600;
  }
  .creator {
    color: var(--fg-muted);
  }
  .subtitle {
    font-size: var(--text-sm);
  }

  .mine {
    margin-top: var(--sp-2);
  }
  .theirs {
    display: flex;
    align-items: center;
    gap: 5px;
    font-size: var(--text-xs);
    color: var(--fg-subtle);
    min-width: 0;
  }
  .theirs span {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .read-at {
    margin-top: var(--sp-2);
    font-size: var(--text-xs);
    color: var(--fg-subtle);
    font-variant-numeric: tabular-nums;
  }

  .add-facts {
    margin-top: calc(var(--sp-4) * -1);
  }
  .props :global(.prop-value select),
  .props input:not(.num):not(.tag-add),
  .props textarea {
    width: 100%;
  }

  section {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
  }
  h3 {
    margin: 0;
  }
  .head-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--sp-2);
  }
  .log-actions {
    display: flex;
    gap: var(--sp-1);
  }
  .progress {
    display: flex;
    align-items: center;
    gap: var(--sp-1);
  }
  .num {
    width: 64px;
    font-variant-numeric: tabular-nums;
  }
  .of {
    font-size: var(--text-sm);
    color: var(--fg-subtle);
  }
  .track {
    height: 3px;
    margin: var(--sp-1) 0;
    border-radius: var(--radius-pill);
    background: var(--bg-active);
    overflow: hidden;
  }
  .track span {
    display: block;
    height: 100%;
    background: var(--tint);
    transition: width var(--med) var(--ease);
  }

  /* The long ones: the same quiet field, as wide as the column's words. */
  .summary,
  .notes,
  .list {
    width: calc(100% + 2 * var(--sp-2));
    margin-inline: calc(var(--sp-2) * -1);
    font-family: var(--font-read);
    line-height: var(--leading-normal);
  }
  .summary {
    color: var(--fg-muted);
  }
  .list {
    min-height: 4.5em;
  }
  .add-lists {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-1);
  }

  /* The files an item holds: one line each, its actions shown when the row is
     pointed at or focused -- as the history's are. */
  .held {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
  }
  .held-row {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    padding: var(--sp-1) 0;
  }
  .held-row + .held-row {
    border-top: 1px solid var(--border);
  }
  .held-icon {
    flex: none;
    display: grid;
    place-items: center;
    color: var(--fg-subtle);
  }
  .held-text {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
  }
  .held-name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    text-align: left;
    font-size: var(--text-sm);
    font-weight: 500;
    color: var(--fg);
  }
  button.held-name:hover {
    text-decoration: underline;
  }
  .held-row.gone .held-name {
    font-style: italic;
    font-weight: 400;
    color: var(--fg-subtle);
  }
  .held-facts {
    font-size: var(--text-xs);
    color: var(--fg-subtle);
  }
  .copy {
    margin-right: var(--sp-1);
    font-weight: 500;
    color: var(--fg-muted);
  }
  .held-acts {
    flex: none;
    display: flex;
    opacity: 0;
    transition: opacity var(--fast) var(--ease);
  }
  .held-row:hover .held-acts,
  .held-row:focus-within .held-acts {
    opacity: 1;
  }
  .tags {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-1);
    align-items: center;
  }
  .tag {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    height: var(--ctl-sm);
    padding: 0 var(--sp-2);
    border-radius: var(--radius-pill);
    font-size: var(--text-sm);
    font-weight: 400;
    color: var(--fg-muted);
    background: var(--bg-hover);
  }
  .tag::before {
    content: '#';
    margin-right: -4px;
  }
  .tag:hover {
    color: var(--danger);
  }
  .tag-add {
    height: var(--ctl-sm);
    min-width: 90px;
    flex: 1;
    padding: 0 var(--sp-2);
    border: 0;
    border-radius: var(--radius-pill);
    background: none;
    font-size: var(--text-sm);
    color: var(--fg);
    user-select: text;
  }
  .tag-add:hover,
  .tag-add:focus {
    background: var(--bg-hover);
  }

  .links {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 3px;
  }
  .links a {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    font-size: var(--text-sm);
    color: var(--accent);
    text-decoration: none;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .links a:hover {
    text-decoration: underline;
  }

  .log {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
  }
  .log li {
    display: flex;
    align-items: flex-start;
    gap: var(--sp-2);
    padding: var(--sp-1) 0;
  }
  .log li + li {
    border-top: 1px solid var(--border);
  }
  /* Taking a line out waits for the pointer, or the keyboard. */
  .log li :global(.unlog) {
    margin-block: -3px;
    opacity: 0;
  }
  .log li:hover :global(.unlog),
  .log li :global(.unlog:focus-visible) {
    opacity: 1;
  }
  .when {
    flex: none;
    width: 84px;
    font-size: var(--text-xs);
    color: var(--fg-subtle);
    font-variant-numeric: tabular-nums;
    padding-top: 3px;
  }
  .what {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 1px;
  }
  .touch {
    margin: var(--sp-2) 0 0;
    font-size: var(--text-sm);
    color: var(--fg-muted);
  }
  .touch .lead {
    color: var(--fg);
    font-weight: 500;
  }
  .touch.late .lead {
    color: var(--danger);
  }
  .via {
    width: max-content;
    max-width: 9rem;
    font-size: var(--text-sm);
  }

  .event {
    font-size: var(--text-sm);
    font-weight: 500;
    color: var(--fg-muted);
  }
  .at {
    font-size: var(--text-xs);
    color: var(--fg-subtle);
  }
  .log-note {
    display: block;
    width: 100%;
    min-height: 0;
    resize: none;
    font-family: inherit;
    line-height: var(--leading-snug);
    border: 0;
    background: none;
    padding: 1px 0;
    font-size: var(--text-sm);
    color: var(--fg);
    user-select: text;
  }
  .log-note:focus {
    outline: none;
  }
  .log-note::placeholder {
    color: var(--fg-faint);
  }

  .empty {
    margin: 0;
    font-size: var(--text-sm);
    line-height: var(--leading-snug);
    color: var(--fg-subtle);
  }
  .empty.err {
    color: var(--danger);
  }

  .matches {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .match {
    display: flex;
    flex-direction: column;
    gap: 1px;
    padding: var(--sp-2);
    border-radius: var(--radius-sm);
    text-align: left;
    background: var(--bg-hover);
  }
  .match:hover {
    background: var(--bg-active);
  }
  .m-title {
    font-size: var(--text-base);
    font-weight: 500;
    color: var(--fg);
  }
  .m-sub {
    font-size: var(--text-sm);
    color: var(--fg-subtle);
  }

  /* ── On a phone ──────────────────────────────────────────────────────── */

  /* A page over the shelf (see `.layered` in `LibraryView`), not a column
     beside it. */
  :global([data-phone]) .detail {
    position: absolute;
    inset: 0;
    z-index: 3;
    width: auto;
    border-left: 0;
    background: var(--stage);
  }
  :global([data-phone]) .body {
    padding: var(--sp-4) var(--sp-4) var(--fab-clear);
  }

  :global([data-phone]) .cover-change {
    height: 40px;
  }
  :global([data-phone]) .cover-url input {
    height: 40px;
  }

  /* The head is the page's heading, not a form: boxed only while typed in. */
  :global([data-phone]) .head :global(.field-quiet:not(:focus)) {
    background: transparent;
  }
  :global([data-phone]) .head .title,
  :global([data-phone]) .head .creator {
    padding-inline: var(--sp-2);
  }
  :global([data-phone]) .head .title {
    font-size: var(--text-lg);
  }
  :global([data-phone]) .add-facts {
    margin-top: calc(var(--sp-3) * -1);
  }

  :global([data-phone]) .body .btn,
  :global([data-phone]) .tag,
  :global([data-phone]) .tag-add {
    height: 40px;
  }
  :global([data-phone]) .held-facts,
  :global([data-phone]) .when,
  :global([data-phone]) .at,
  :global([data-phone]) .theirs,
  :global([data-phone]) .read-at {
    font-size: var(--text-sm);
  }
  :global([data-phone]) .tag {
    padding: 0 var(--sp-3);
  }
  :global([data-phone]) .progress {
    justify-content: flex-end;
  }
  :global([data-phone]) .num {
    width: 48px;
  }
  :global([data-phone]) .tags {
    justify-content: flex-end;
  }

  /* Actions that wait for a pointer to come near are shown. */
  :global([data-phone]) .held-acts {
    opacity: 1;
  }
  :global([data-phone]) .log li :global(.unlog) {
    margin: -6px -8px -6px 0;
    opacity: 0.6;
  }
  :global([data-phone]) .links a {
    min-height: 36px;
  }
  :global([data-phone]) .when {
    padding-top: 10px;
  }
  :global([data-phone]) .log-note {
    min-height: 36px;
  }
  :global([data-phone]) .event {
    padding-top: 6px;
  }
  :global([data-phone]) .via {
    min-height: 36px;
  }
  :global([data-phone]) .match {
    padding: var(--sp-3);
  }

  :global([data-phone]) button.held-name {
    padding: 8px 0;
  }
</style>
