// The custom cards, as the vault holds them: cards somebody wrote in HTML and
// CSS, or asked Jatayu to write. See docs/plans/custom-cards.md.
//
// A page places one by its id (`boards.svelte.ts` keeps the pages), so this is
// the list those ids are looked up in, by the card, by the picker and wherever
// a card is named. It is read once, when something first asks, and again when a
// card changes on another device or by Jatayu's hand (`live`).
//
// What is held is each card as written, to edit, beside what may be drawn of
// it, which the service has cleaned. Nothing here or in the frame cleans HTML.

import { api } from '../api'
import { app, handle, quietly } from '../state.svelte'
import { notify } from '../ui/notify.svelte'
import {
  VaultError,
  type BoardCard,
  type BoardId,
  type BoardPage,
  type CustomCard,
  type CustomCardDrawn,
  type CustomCardId,
} from '../types'
import { BOARD_IDS, boards } from './boards.svelte'
import { specOf, type Widget } from './dashboard'

/** What a server older than custom cards answers with. */
const TOO_OLD = new Set(['unknown_command', 'unsupported'])

/** What the editor hands back: a card, new when it has no id yet. */
export type CustomCardDraft = Pick<CustomCard, 'name' | 'html' | 'heading'> & {
  id: CustomCardId | null
}

class CustomCardsState {
  /** Oldest first, as the service lists them. */
  cards = $state.raw<CustomCardDrawn[]>([])
  /** Whether they have been read: a card that is not among them is gone. */
  ready = $state(false)
  /** False on a server older than these: they are not offered. */
  supported = $state(true)
  /** The last read failed, and there is nothing older to draw. */
  failed = $state(false)

  /** Counts the locks, so an answer that lands after one is thrown away. */
  #epoch = 0
  /** Counts the reads and the saves, so an older read is not drawn over a newer save. */
  #turn = 0
  /** The reads on their way. One that a save overtakes is asked for again. */
  #reading = 0
  #loading: Promise<void> | null = null
  #look: Promise<boolean> | null = null
  /** The cards looked for and not found. */
  #absent = $state.raw<ReadonlySet<CustomCardId>>(new Set())

  constructor() {
    app.onLock(() => this.clear())
  }

  get(id: CustomCardId | null): CustomCardDrawn | null {
    return this.cards.find((c) => c.card.id === id) ?? null
  }

  /** Read them once. Everything that draws or names one calls this. */
  ensure(): Promise<void> {
    if (this.ready || !this.supported) return Promise.resolve()
    this.#loading ??= this.#read()
      .then(() => {})
      .finally(() => (this.#loading = null))
    return this.#loading
  }

  /**
   * Read them again, if anything has asked for them. The first read may be on
   * its way, asked before whatever this is about: this one is after it.
   */
  async reload() {
    if (this.ready || this.failed || this.#loading) await this.#read()
  }

  /**
   * Whether a card a page names is gone. Not only missing from the list: the
   * page can arrive before the list that has its newest card, so one that is
   * missing is looked for again (`look`) before anybody is told so.
   */
  gone(id: CustomCardId | null): boolean {
    if (!this.ready || this.get(id)) return false
    return id === null || this.#absent.has(id)
  }

  /** Look for a card that is not in the list, by reading it again. */
  async look(id: CustomCardId) {
    this.#look ??= this.#read().finally(() => (this.#look = null))
    // A read something else overtook says nothing. That one changes the list,
    // and whoever draws the card asks again.
    if ((await this.#look) && !this.get(id)) this.#absent = new Set([...this.#absent, id])
  }

  /** Whether the list is now what this read. */
  async #read(): Promise<boolean> {
    const epoch = this.#epoch
    const turn = ++this.#turn
    this.#reading += 1
    try {
      const cards = await api.customCards()
      if (epoch !== this.#epoch || turn !== this.#turn) return false
      this.cards = cards
      this.ready = true
      this.failed = false
      return true
    } catch (e) {
      if (epoch !== this.#epoch || turn !== this.#turn) return false
      if (e instanceof VaultError && TOO_OLD.has(e.code)) {
        this.supported = false
        return false
      }
      this.failed = !this.ready
      await quietly(e)
      return false
    } finally {
      this.#reading -= 1
    }
  }

  /**
   * Put a change made here into the list. Into a list that is whole: with no
   * list yet, or one on its way that this has overtaken, it is read again, or
   * every card not in it would be taken for deleted.
   */
  async #changed(change: (cards: CustomCardDrawn[]) => CustomCardDrawn[]) {
    const overtaken = this.#reading > 0
    this.#turn += 1
    if (this.ready) this.cards = change(this.cards)
    if (!this.ready || overtaken) await this.#read()
  }

  /** Save one, and answer it as kept. Throws what went wrong, for the editor to say. */
  async save(draft: CustomCardDraft): Promise<CustomCardDrawn> {
    const epoch = this.#epoch
    const { id, name, html, heading } = draft
    const saved = await api.saveCustomCard(id, name, html, heading)
    if (epoch === this.#epoch)
      await this.#changed((cards) =>
        cards.some((c) => c.card.id === saved.card.id)
          ? cards.map((c) => (c.card.id === saved.card.id ? saved : c))
          : [...cards, saved],
      )
    return saved
  }

  /**
   * Delete one, which takes it off every page, with an Undo that brings it back
   * where it was. It is in Recently deleted either way.
   */
  async remove(id: CustomCardId): Promise<boolean> {
    const epoch = this.#epoch
    const was = pagesWith(id)
    try {
      await api.deleteCustomCard(id)
    } catch (e) {
      await handle(e)
      return false
    }
    if (epoch !== this.#epoch) return true
    await this.#changed((cards) => cards.filter((c) => c.card.id !== id))
    await boards.reload()
    notify.info('Card deleted', {
      key: 'custom-card-deleted',
      timeout: 10_000,
      action: {
        label: 'Undo',
        run: () => {
          if (epoch === this.#epoch) void this.#undelete(id, was)
        },
      },
    })
    return true
  }

  async #undelete(id: CustomCardId, was: Array<[BoardId, BoardPage]>) {
    try {
      const kept = (await api.listTrash()).find((t) => t.kind === 'customCard' && t.recordId === id)
      if (!kept) return
      await api.restoreTrash(kept.id)
      await this.#read()
      for (const [board, page] of was) {
        const now = boards.page(board)
        boards.save(board, putBack(page.cards, now?.cards ?? [], id), now?.introduced)
      }
    } catch (e) {
      await handle(e)
    }
  }

  /** Drop everything, as a lock does. */
  clear() {
    this.#epoch += 1
    this.#loading = null
    this.#look = null
    this.#absent = new Set()
    this.cards = []
    this.ready = false
    this.supported = true
    this.failed = false
  }
}

export const customCards = new CustomCardsState()

/**
 * `now` with the places `id` had in `was` put back: each after the card it came
 * after, or first. Whatever else was arranged in the meantime stays as it is.
 */
export function putBack(
  was: readonly BoardCard[],
  now: readonly BoardCard[],
  id: CustomCardId,
): BoardCard[] {
  const cards = [...now]
  was.forEach((card, i) => {
    if (card.type !== 'custom' || card.subject !== id) return
    if (cards.some((c) => c.id === card.id)) return
    const before = was.slice(0, i).filter((c) => cards.some((n) => n.id === c.id))
    cards.splice(cards.findIndex((c) => c.id === before.at(-1)?.id) + 1, 0, card)
  })
  return cards
}

/** The pages a card is on, as they are now. */
function pagesWith(id: CustomCardId): Array<[BoardId, BoardPage]> {
  return BOARD_IDS.flatMap((board): Array<[BoardId, BoardPage]> => {
    const page = boards.page(board)
    return page?.cards.some((c) => c.type === 'custom' && c.subject === id)
      ? [[board, $state.snapshot(page)]]
      : []
  })
}

/** What a card is called: a custom card's own name, or the catalogue's. */
export function cardName(card: Pick<Widget, 'type' | 'subject'>): string {
  const own = card.type === 'custom' ? customCards.get(card.subject) : null
  return own?.card.name ?? specOf(card.type).label
}
