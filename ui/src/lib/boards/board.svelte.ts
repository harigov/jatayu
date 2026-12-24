// A page of cards somebody arranges themselves: the Overview, and the pages
// of cards the apps have of their own -- Health's dashboard, the mail home,
// the Feed's home, Money's overview, Screen time's summary.
//
// One library of cards (`WIDGETS` in `dashboard.ts`), many pages. The
// Overview offers every card; an app's page offers that app's cards (see
// `offeredOn`). Each page is arranged on its own and kept in the vault (see
// `boards.svelte.ts`), so it follows the person to every device and the
// assistant can rearrange it. The arranging is the same pure rules the
// Overview's page has always used -- `addWidget`, `reorderWidget` and the
// rest -- so moving a card means the same thing on every page.
//
// Nothing is drawn until the pages have been read (`boards.ready`): `widgets`
// is empty until then, and the grid waits.
//
// The Overview's store (`overview.svelte.ts`) is a board too: it has every
// member `Board` asks for. The app pages are `AppBoard`s, here.
//
// # Where an app page's cards get their data
//
// Two kinds of card can sit on an app's page:
//
//   - the app's own panels (`panelHost` is the app), which read the app's own
//     store and load it themselves when they mount -- see `SELF_LOADING`;
//   - the Overview's cards of that app ("Who sends you the most" on the mail
//     home), which read the Overview store. Those reads are *borrowed*: while
//     the page is mounted, the board hands the Overview store those cards
//     (`overview.borrow`) so it reads for them, windows and all, and lets go
//     on unmount.

import type { Section } from '../apps'
import { boards, PageCards } from './boards.svelte'
import {
  addWidget,
  defaultBoard,
  moveWidget,
  offeredOn,
  panelHost,
  removeWidget,
  reorderWidget,
  setDays,
  setSize,
  setSubject,
  type BoardApp,
  type Widget,
  type WidgetSize,
  type WidgetType,
} from './dashboard'
import { overview, widgetShown } from '../overview/overview.svelte'

/** What the grid, the card frame and the catalogue need of a page of cards. */
export interface Board {
  /** `'overview'`, or the app's section. Also the key it borrows under. */
  readonly id: string
  /** Whose cards the catalogue offers: `null` is every app's (the Overview). */
  readonly section: Section | null
  /**
   * The page, in the order it is drawn, cards of switched-off apps included.
   * Empty until the pages are read. Setting it arranges the page.
   */
  widgets: Widget[]
  /** The cards drawn: those whose app is on. */
  readonly shownWidgets: Widget[]
  /** Whether the cards are showing their handles. Off on every fresh mount. */
  editing: boolean
  add(type: WidgetType, subject?: string | null, before?: string | null): void
  remove(id: string): void
  move(id: string, by: number): void
  reorder(id: string, before: string | null): void
  resize(id: string, size: WidgetSize): void
  retarget(id: string, subject: string | null): void
  rewindow(id: string, days: number): void
  restoreDefaults(): void
  /**
   * Called by the grid when it mounts; the answer is called when it goes.
   * An app page borrows the Overview store's reads here. Optional: the
   * Overview's own view starts its store itself.
   */
  mount?(): () => void
}

/** An app's own page of cards. */
export class AppBoard implements Board {
  readonly id: BoardApp
  readonly section: BoardApp
  editing = $state(false)
  #cards: PageCards
  #mounted = 0

  constructor(app: BoardApp) {
    this.id = app
    this.section = app
    // Only the cards this page offers: a page written by hand, by the
    // assistant, or by a build whose catalogue said otherwise, does not get
    // to put a Money card on the mail home.
    this.#cards = new PageCards(
      app,
      () => defaultBoard(app),
      (w) => offeredOn(w.type, app),
    )
    // The page changed under us, on another device or by the assistant's
    // hand: what its Overview cards read has to follow.
    boards.onChange((board, why) => {
      if (board === app && why === 'changed') this.#borrow()
    })
  }

  get widgets(): Widget[] {
    return this.#cards.get()
  }

  set widgets(next: Widget[]) {
    this.#cards.save(next)
  }

  get shownWidgets(): Widget[] {
    return this.widgets.filter((w) => widgetShown(w.type))
  }

  mount(): () => void {
    this.#mounted += 1
    this.editing = false
    void boards.ensure().then(() => this.#borrow())
    return () => {
      this.#mounted = Math.max(0, this.#mounted - 1)
      if (this.#mounted === 0) overview.release(this.id)
    }
  }

  add(type: WidgetType, subject: string | null = null, before: string | null = null) {
    this.widgets = addWidget(this.widgets, type, subject, before)
    this.#borrow()
  }

  remove(id: string) {
    this.widgets = removeWidget(this.widgets, id)
    this.#borrow()
  }

  move(id: string, by: number) {
    // Counted among the cards drawn, as on the Overview.
    const shown = this.shownWidgets
    const moved = moveWidget(shown, id, by)
    if (moved === shown) return
    const before = moved[moved.findIndex((w) => w.id === id) + 1]?.id ?? null
    this.widgets = reorderWidget(this.widgets, id, before)
  }

  reorder(id: string, before: string | null) {
    this.widgets = reorderWidget(this.widgets, id, before)
  }

  resize(id: string, size: WidgetSize) {
    this.widgets = setSize(this.widgets, id, size)
  }

  retarget(id: string, subject: string | null) {
    this.widgets = setSubject(this.widgets, id, subject)
  }

  rewindow(id: string, days: number) {
    this.widgets = setDays(this.widgets, id, days)
    this.#borrow()
  }

  restoreDefaults() {
    boards.resetWithUndo(this.id, () => this.#borrow())
    this.#borrow()
  }

  /** Ask the Overview store for what this page's Overview cards read, while mounted. */
  #borrow() {
    if (this.#mounted === 0) return
    overview.borrow(
      this.id,
      this.shownWidgets.filter((w) => panelHost(w.type) === 'overview'),
    )
  }
}

/** Health's dashboard: the Dashboard pane. */
export const healthBoard = new AppBoard('health')
/** The mail home: the reading pane with no thread open. */
export const mailBoard = new AppBoard('mail')
/** The Feed's home: the reading pane with no story open. */
export const feedBoard = new AppBoard('feed')
/** Money's overview. */
export const moneyBoard = new AppBoard('money')
/** Screen time's summary: the Summary pane. */
export const screentimeBoard = new AppBoard('screentime')
