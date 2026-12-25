// The pages of cards, as the vault holds them: the Overview, Health's
// dashboard, the mail home, the Feed's home, Money's overview and Screen
// time's summary.
//
// A page is arranged by its owner or by the assistant, and follows the person
// to every device -- so it is a record in the vault, not something each
// window remembers for itself. This store is the one place that reads and
// writes those records. `overview.svelte.ts` and `board.svelte.ts` keep the
// arranging rules (`dashboard.ts`) and the drawing; they ask this store for
// the cards and hand it back the arranged list.
//
// A page nobody arranged is not stored, and follows the catalogue's default.
// `page` says which it is: `null` is "never arranged".
//
// # Nothing is drawn before the pages are here
//
// `ready` is false until the first read has answered, so a window opened on a
// rearranged page does not flash the default one first. The views draw
// nothing until it is true, and nothing is saved: a change made to the empty
// list drawn meanwhile would put that over the real page. A read that fails
// is tried again, quietly after the first, until one answers.
//
// # Saving
//
// One board is saved at a time. A change made while a save is on its way
// waits, and only the latest waiting one is sent after it: dragging a card
// across a page is a dozen changes, and the vault needs the last of them,
// not an ordered replay. What is drawn is the change at once, before the
// vault has answered.
//
// # Reloading
//
// Another device (or the assistant) saving a page raises a `board` change,
// and `live` calls `reload` -- as it does when the event stream comes back
// and when the window is looked at again, since a change may have gone by
// unheard. A board with a save in flight or queued, or sent while the read
// was on its way, is left as it is: what this window said is newer than what
// it read.
//
// # Cards this build does not know
//
// A page is shared by every device, and a newer build (or the assistant on a
// newer server) may put a card there that this one cannot draw. `PageCards`
// leaves it out of what is drawn and puts it back, where it was, in what is
// saved -- it is not this window's to remove.
//
// # Pages from before
//
// Pages used to be kept per window, in `localStorage`. The first time a
// window opens a vault that has no page for a board, and the window has an
// arranged one under the old key, it saves it to the vault and forgets the
// key -- the first device to open the vault wins. A window that finds the
// vault already has a page drops its own old one. A save that fails keeps the
// key and uses the old page for the session, to be carried over next time --
// unless a page of the vault's own turns up first, which wins.
//
// A server older than all this answers `boards` with `unknown_command`. Then
// each window keeps its own pages under the old keys, as it did before.

import { api } from '../api'
import { LAYOUT_KEY, offeredOn, parseCards, parseLayout, type Widget } from './dashboard'
import type { PrefKey } from '../prefs'
import { app, handle, quietly } from '../state.svelte'
import { latest } from '../store/latest'
import { notify } from '../ui/notify.svelte'
import { VaultError, type BoardCard, type BoardId, type BoardPage, type Boards } from '../types'

export const BOARD_IDS: readonly BoardId[] = [
  'overview',
  'health',
  'mail',
  'feed',
  'money',
  'screentime',
]

/** Where a window kept each page before the vault did. */
export const OLD_KEYS: Record<BoardId, PrefKey[]> = {
  overview: ['jatayu.overview.layout', 'jatayu.overview.introduced'],
  health: ['jatayu.board.health'],
  mail: ['jatayu.board.mail'],
  feed: ['jatayu.board.feed'],
  // Money's page was only ever kept in the vault.
  money: [],
  // Screen time's page came after the vault kept them: this is only for a
  // server too old to (`#keepLocally`).
  screentime: ['jatayu.board.screentime'],
}

// ── carrying old pages over: the pure half ──────────────────────────────

/** A page found under an old key, ready to be saved to the vault. */
export interface Carry {
  board: BoardId
  cards: Widget[]
  /** The Overview's list of cards already shown; absent for an app's page. */
  introduced?: string[]
}

/**
 * The page a window had under the old key, or `null` when it had none worth
 * keeping: nothing stored, nothing that parses, or -- for an app's page --
 * nothing that page offers. `read` is `localStorage.getItem`, so a test can
 * hand in a plain object.
 */
export function oldPage(board: BoardId, read: (key: string) => string | null): Carry | null {
  if (board === 'overview') {
    const cards = parseLayout(read(LAYOUT_KEY))
    if (!cards) return null
    return { board, cards, introduced: oldIntroduced(read('jatayu.overview.introduced')) }
  }
  const cards = parseLayout(read(`jatayu.board.${board}`))?.filter((w) => offeredOn(w.type, board))
  return cards && cards.length > 0 ? { board, cards } : null
}

function oldIntroduced(raw: string | null): string[] {
  try {
    const parsed: unknown = raw ? JSON.parse(raw) : []
    return Array.isArray(parsed) ? parsed.filter((t): t is string => typeof t === 'string') : []
  } catch {
    return []
  }
}

/**
 * What to do about the old keys given what the vault holds: the pages to save
 * (a board the vault has no page for, and this window has), and the boards
 * whose old keys are simply dropped (the vault already has the page, and it
 * wins).
 */
export function carryOver(
  have: Boards,
  read: (key: string) => string | null,
): { carry: Carry[]; drop: BoardId[] } {
  const carry: Carry[] = []
  const drop: BoardId[] = []
  for (const board of BOARD_IDS) {
    if (have[board]) {
      drop.push(board)
      continue
    }
    const old = oldPage(board, read)
    if (old) carry.push(old)
  }
  return { carry, drop }
}

function readLocal(key: string): string | null {
  try {
    return localStorage.getItem(key)
  } catch {
    return null
  }
}

function forget(board: BoardId): void {
  for (const key of OLD_KEYS[board]) {
    try {
      localStorage.removeItem(key)
    } catch {
      // Storage that refuses a removal has nothing worth keeping here.
    }
  }
}

/** The pages under the old keys, for a server that keeps none. */
function localPages(): Boards {
  const pages: Boards = {}
  for (const board of BOARD_IDS) {
    const old = oldPage(board, readLocal)
    if (old) {
      const cards = old.cards.map((w) => ({ ...w }))
      pages[board] = { cards, introduced: old.introduced ?? [], updatedAt: '' }
    }
  }
  return pages
}

/** Keep a page under its old keys, for a server that keeps none; `null` forgets it. */
function keepLocal(board: BoardId, page: BoardPage | null): void {
  const [cardsKey, introducedKey] = OLD_KEYS[board]
  if (!page || !cardsKey) return forget(board)
  try {
    localStorage.setItem(cardsKey, JSON.stringify(page.cards))
    if (introducedKey) localStorage.setItem(introducedKey, JSON.stringify(page.introduced))
  } catch {
    // Storage that refuses a write leaves the page as drawn, for this session.
  }
}

/** What a server older than the pages of cards answers `boards` with. */
const TOO_OLD = new Set(['unknown_command', 'unsupported'])

/** The wait before reading the pages again after `failures` failed reads: doubling, to a minute. */
function retryDelay(failures: number): number {
  return Math.min(60_000, 2_000 * 2 ** Math.max(0, failures - 1))
}

/** Whether two answers for a page are the same page. */
function samePage(a: BoardPage | undefined, b: BoardPage | undefined): boolean {
  if (!a || !b) return !a && !b
  return JSON.stringify($state.snapshot(a)) === JSON.stringify($state.snapshot(b))
}

/** What waits behind a save on its way: a new arrangement, or going back to the default. */
type Pending = { cards: BoardCard[]; introduced?: string[] } | 'reset'

/** Why a board's page is new to the people listening. */
export type BoardWhy = 'loaded' | 'changed'

class BoardsState {
  /** The pages as loaded, keyed by board. A board never arranged has no key. */
  pages = $state<Boards>({})
  /** Whether the vault has been read: nothing is drawn on a page until it is. */
  ready = $state(false)

  #generation = latest()
  /** Counts the locks, so an answer that lands after one is thrown away. */
  #epoch = 0
  #loading: Promise<void> | null = null
  /** Somebody has asked for the pages since the last lock, so a failed read is tried again. */
  #wanted = false
  /** A reload was asked for while the first read was on its way. */
  #reloadAfterLoad = false
  /** Failed reads in a row, for the wait before the next one. */
  #failures = 0
  #retry: ReturnType<typeof setTimeout> | null = null
  /** The server keeps no pages: this window keeps its own, under the old keys. */
  #local = false
  /** A save is on its way for this board. */
  #saving = new Set<BoardId>()
  /** The latest change made while one was. */
  #pending = new Map<BoardId, Pending>()
  /** Changes sent, per board, so a read that set out before one is not drawn over it. */
  #writes = new Map<BoardId, number>()
  /** Boards whose page exists only in this window, because its carry-over failed. */
  #unsaved = new Set<BoardId>()
  #listeners: Array<(board: BoardId, why: BoardWhy) => void> = []

  constructor() {
    app.onLock(() => this.clear())
  }

  /** The page somebody arranged, or `null` when the board follows the default. */
  page(board: BoardId): BoardPage | null {
    return this.pages[board] ?? null
  }

  /** Told when a board's page is read for the first time or changed by a reload. */
  onChange(listener: (board: BoardId, why: BoardWhy) => void) {
    this.#listeners.push(listener)
  }

  #notify(board: BoardId, why: BoardWhy) {
    for (const listen of this.#listeners) listen(board, why)
  }

  /**
   * Read the pages once; every view that draws one calls this and shares the
   * answer. A failed read is tried again, by itself and by the next call.
   */
  ensure(): Promise<void> {
    if (this.ready) return Promise.resolve()
    this.#wanted = true
    if (this.#loading) return this.#loading
    const loading = this.load().finally(() => {
      if (this.#loading === loading) this.#loading = null
    })
    this.#loading = loading
    return loading
  }

  /**
   * Read the pages and carry old ones over. Called through `ensure` once the
   * vault is open.
   */
  async load(): Promise<void> {
    const token = this.#generation.next()
    const epoch = this.#epoch
    let have: Boards
    try {
      have = await api.boards()
    } catch (e) {
      if (!this.#generation.isCurrent(token)) return
      if (e instanceof VaultError && TOO_OLD.has(e.code)) return this.#keepLocally()
      this.#failures += 1
      // Said once; the reads after it are tried quietly until one answers.
      await (this.#failures === 1 ? handle(e) : quietly(e))
      if (epoch === this.#epoch) this.#tryAgainLater()
      return
    }
    if (!this.#generation.isCurrent(token)) return
    this.#failures = 0
    if (this.#retry !== null) clearTimeout(this.#retry)
    this.#retry = null
    const { carry, drop } = carryOver(have, readLocal)
    this.pages = { ...have }
    for (const board of drop) forget(board)
    for (const page of carry) {
      await this.#carry(page, token)
      if (!this.#generation.isCurrent(token)) return
    }
    this.ready = true
    for (const board of BOARD_IDS) this.#notify(board, 'loaded')
    // A change heard while this read was on its way may be newer than it.
    if (this.#reloadAfterLoad) {
      this.#reloadAfterLoad = false
      void this.reload()
    }
  }

  #tryAgainLater() {
    if (this.#retry !== null) return
    this.#retry = setTimeout(() => {
      this.#retry = null
      if (!this.ready) void this.ensure()
    }, retryDelay(this.#failures))
  }

  /** A server older than the pages of cards: each window keeps its own, as before. */
  #keepLocally() {
    this.#local = true
    this.pages = localPages()
    this.ready = true
    for (const board of BOARD_IDS) this.#notify(board, 'loaded')
  }

  /** Save one page found under an old key, and forget the key once it is safe. */
  async #carry({ board, cards, introduced }: Carry, token: number) {
    const local: BoardPage = {
      cards: cards.map((w) => ({ ...w })),
      introduced: introduced ?? [],
      updatedAt: '',
    }
    try {
      const saved = await api.saveBoard(board, local.cards, introduced)
      if (!this.#generation.isCurrent(token)) return
      this.pages[board] = saved
      forget(board)
    } catch (e) {
      if (!this.#generation.isCurrent(token)) return
      // The old page stays on screen for this session and the key stays for
      // the next one.
      this.pages[board] = local
      this.#unsaved.add(board)
      await handle(e)
    }
  }

  /**
   * Arrange a board. What is drawn changes now; the vault hears of it as soon
   * as the board's last save is done. `introduced` is left out to keep what
   * the page already holds. Nothing happens before the pages are read.
   */
  save(board: BoardId, widgets: readonly (Widget | BoardCard)[], introduced?: string[]) {
    if (!this.ready) return
    const cards = $state.snapshot(widgets).map((w) => ({ ...w })) as BoardCard[]
    const was = this.pages[board]
    const page: BoardPage = {
      cards,
      introduced: introduced ?? (was ? [...was.introduced] : []),
      updatedAt: was?.updatedAt ?? '',
    }
    this.pages[board] = page
    if (this.#local) return keepLocal(board, page)
    const queued = this.#pending.get(board)
    // A later change that does not mention the introduced list must not undo
    // the one that did, which is still waiting to be sent.
    const kept =
      introduced === undefined && queued && queued !== 'reset' ? queued.introduced : introduced
    this.#send(board, { cards, introduced: kept })
  }

  /** The first page with this custom card on it. */
  showing(id: string): BoardId | null {
    const has = (board: BoardId) =>
      this.pages[board]?.cards.some((c) => c.type === 'custom' && c.subject === id)
    return BOARD_IDS.find(has) ?? null
  }

  /** Put a board back to the catalogue's default, which the vault stores as no page at all. */
  reset(board: BoardId) {
    if (!this.ready) return
    delete this.pages[board]
    if (this.#local) return keepLocal(board, null)
    this.#send(board, 'reset')
  }

  /** `reset`, with an Undo that brings the arranged page back; `after` follows it. */
  resetWithUndo(board: BoardId, after: () => void) {
    const was = this.ready ? this.page(board) : null
    if (!was) return this.reset(board)
    const { cards, introduced } = $state.snapshot(was)
    const epoch = this.#epoch
    this.reset(board)
    notify.info('Default cards restored', {
      key: 'board-reset',
      timeout: 10_000,
      action: {
        label: 'Undo',
        run: () => {
          if (epoch !== this.#epoch) return
          this.save(board, cards, introduced)
          after()
        },
      },
    })
  }

  #send(board: BoardId, change: Pending) {
    this.#writes.set(board, (this.#writes.get(board) ?? 0) + 1)
    this.#pending.set(board, change)
    if (!this.#saving.has(board)) void this.#drain(board)
  }

  /**
   * Send a board's changes one at a time, the latest of those that piled up
   * first. One that outlives a lock stops: what was queued after it belongs
   * to the drain the next unlock starts.
   */
  async #drain(board: BoardId) {
    this.#saving.add(board)
    const epoch = this.#epoch
    try {
      for (
        let next = this.#pending.get(board);
        next && epoch === this.#epoch;
        next = this.#pending.get(board)
      ) {
        this.#pending.delete(board)
        try {
          if (next === 'reset') {
            await api.resetBoard(board)
          } else {
            const saved = await api.saveBoard(board, next.cards, next.introduced)
            // Not over what the person has done since: that page is newer.
            if (epoch === this.#epoch && !this.#pending.has(board)) this.pages[board] = saved
          }
          if (epoch === this.#epoch) this.#unsaved.delete(board)
        } catch (e) {
          if (epoch !== this.#epoch) return
          await handle(e)
        }
      }
    } finally {
      // After a lock the set is the next drain's.
      if (epoch === this.#epoch) this.#saving.delete(board)
    }
  }

  /**
   * Read the pages again, because another device or the assistant changed
   * one, or a change may have gone by unheard. Boards this window has a
   * change waiting, on its way, or sent since the read set out keep what
   * they have.
   */
  async reload() {
    if (this.#local) return
    if (!this.ready) {
      // The first read is on its way, and may have been answered before this
      // change: read again once it is in. Or it failed: try it now.
      if (this.#loading) this.#reloadAfterLoad = true
      else if (this.#wanted) void this.ensure()
      return
    }
    const epoch = this.#epoch
    const writes = new Map(this.#writes)
    let have: Boards
    try {
      have = await api.boards()
    } catch (e) {
      await quietly(e)
      return
    }
    if (epoch !== this.#epoch || !this.ready) return
    const changed: BoardId[] = []
    for (const board of BOARD_IDS) {
      if (
        this.#saving.has(board) ||
        this.#pending.has(board) ||
        this.#writes.get(board) !== writes.get(board)
      ) {
        continue
      }
      const theirs = have[board]
      if (this.#unsaved.has(board)) {
        // A page carried from before that the vault never took stays until
        // the vault has one of its own -- which wins, as on a first read.
        if (!theirs) continue
        this.#unsaved.delete(board)
        forget(board)
      }
      if (samePage(this.pages[board], theirs)) continue
      if (theirs) this.pages[board] = theirs
      else delete this.pages[board]
      changed.push(board)
    }
    for (const board of changed) this.#notify(board, 'changed')
  }

  /** Drop everything, as a lock does. Registered with `app.onLock` in the constructor. */
  clear() {
    this.#epoch += 1
    this.#generation.next()
    this.#loading = null
    this.#wanted = false
    this.#reloadAfterLoad = false
    this.#failures = 0
    if (this.#retry !== null) clearTimeout(this.#retry)
    this.#retry = null
    this.#local = false
    this.#saving.clear()
    this.#pending.clear()
    this.#writes.clear()
    this.#unsaved.clear()
    this.pages = {}
    this.ready = false
  }
}

export const boards = new BoardsState()

/**
 * One board's cards as the store that draws them reads them: the stored page
 * read forgivingly, or the default for a page nobody arranged, and nothing at
 * all until the vault has been read. Read again only when the page object is
 * a new one, so a card keeps its identity from one render to the next.
 */
export class PageCards {
  #seen: BoardPage | null = null
  #fresh = false
  #cards: Widget[] = []
  /** The stored cards left out of `#cards`, and where each was on the page. */
  #hidden: Array<{ card: BoardCard; at: number }> = []
  #board: BoardId
  #fallback: () => Widget[]
  #keep: (w: Widget) => boolean

  /**
   * `fallback` is the catalogue's default page; `keep` the cards this page may
   * hold (an app's page keeps only its own app's, whoever wrote the page).
   */
  constructor(board: BoardId, fallback: () => Widget[], keep: (w: Widget) => boolean = () => true) {
    this.#board = board
    this.#fallback = fallback
    this.#keep = keep
  }

  get(): Widget[] {
    if (!boards.ready) return []
    const page = boards.page(this.#board)
    if (this.#fresh && page === this.#seen) return this.#cards
    this.#fresh = true
    this.#seen = page
    this.#cards = this.#read(page)
    return this.#cards
  }

  /**
   * Arrange the page: `widgets` as drawn, with the stored cards this build
   * leaves out put back where they were. A card from a newer build, or one a
   * newer build offers on this page, is not this window's to remove.
   */
  save(widgets: readonly Widget[], introduced?: string[]) {
    this.get()
    const cards: Array<Widget | BoardCard> = [...widgets]
    const taken = new Set(widgets.map((w) => w.id))
    for (const { card, at } of this.#hidden) {
      if (taken.has(card.id)) continue
      cards.splice(Math.min(at, cards.length), 0, card)
      taken.add(card.id)
    }
    boards.save(this.#board, cards, introduced)
  }

  #read(page: BoardPage | null): Widget[] {
    this.#hidden = []
    if (!page) return this.#fallback()
    // A page somebody emptied stays empty; one with cards, none of which
    // this build knows, is not a page worth keeping.
    if (page.cards.length === 0) return []
    const read = parseCards(page.cards)?.filter(this.#keep) ?? []
    const drawn = new Set(read.map((w) => w.id))
    this.#hidden = page.cards.flatMap((card, at) =>
      drawn.has(card.id) ? [] : [{ card: $state.snapshot(card), at }],
    )
    return read.length > 0 ? read : this.#fallback()
  }
}
