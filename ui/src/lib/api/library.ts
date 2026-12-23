import { call } from './transport'
import type {
  Item,
  ItemId,
  ItemQuery,
  ItemStatus,
  KeepInTouchSettings,
  Kind,
  KindId,
  LogEntry,
  LogEvent,
  LogId,
  LogQuery,
} from '../types'

export const libraryApi = {
  // ── The library domain ─────────────────────────────────────────────
  //
  // Shelves, the things on them, and the log of what you did with them.
  // Available only when `status.capabilities.library` is true.

  /**
   * Every shelf, with its counts.
   *
   * Also what seeds the built-in shelves into an empty library, which is why
   * the library store calls this before anything else — see `list_kinds` in
   * the Rust shell for why the seeding hangs off a read.
   */
  kinds: () => call('listKinds', {}),
  /** Mints an unsaved shelf, with a slug derived from the name. */
  newKind: (name: string, singular: string) => call('newKind', { name, singular }),
  saveKind: (kind: Kind) => call('saveKind', { kind }),
  /** Deletes the shelf, everything on it, and those items' log rows. */
  deleteKind: (id: KindId) => call('deleteKind', { id }),

  items: (query: ItemQuery) => call('listItems', { query }),
  item: (id: ItemId) => call('getItem', { id }),

  /**
   * Add something to a shelf, and optionally go and find out what it is.
   *
   * One call rather than create-then-enrich: what the interface wants back is
   * the finished card. The lookup is best-effort — a network that is off
   * never stops something being added — and `lookedUp` says whether anything
   * was found, so the interface can offer to search again rather than
   * silently implying it tried.
   */
  addItem: (kindId: KindId, title: string, lookup: boolean) =>
    call('addItem', { kindId, title, lookup }),
  saveItem: (item: Item) => call('saveItem', { item }),
  /** One write for many items: what a re-ordered shelf is. */
  saveItems: (items: Item[]) => call('saveItems', { items }),
  /** Deletes the item and its whole log. */
  deleteItem: (id: ItemId) => call('deleteItem', { id }),

  /**
   * Move an item to a status, dating it and logging it in one act.
   *
   * The dates and the log row are coupled in the backend on purpose: marking
   * a book read is the moment "finished on" is known *and* the moment the
   * log gains the row that makes "what did I read this year" answerable.
   */
  setItemStatus: (id: ItemId, status: ItemStatus, log: boolean) =>
    call('setItemStatus', { id, status, log }),
  /** Record where you have got to. Starts the item if it was only wished for. */
  setItemProgress: (id: ItemId, position: number, total: number | null, log: boolean) =>
    call('setItemProgress', { id, position, total, log }),

  logs: (query: LogQuery) => call('listLogs', { query }),
  /** Mints an unsaved log row dated today on the machine's own calendar. */
  newLog: (itemId: ItemId, event: LogEvent) => call('newLog', { itemId, event }),
  saveLog: (log: LogEntry) => call('saveLog', { log }),
  deleteLog: (id: LogId) => call('deleteLog', { id }),

  libraryStats: () => call('libraryStats', {}),
  keepInTouch: () => call('keepInTouchStatus', {}),
  saveKeepInTouch: (settings: KeepInTouchSettings) => call('saveKeepInTouchSettings', { settings }),
  peopleDue: () => call('listPeopleDue', {}),
  runKeepInTouch: () => call('runKeepInTouch', {}),
}
