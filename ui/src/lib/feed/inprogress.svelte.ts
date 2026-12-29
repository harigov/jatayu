// What somebody is partway through, wherever it lives: an episode or an
// article in the Feed, a recording or a document in Files, a book on a
// shelf. The service gathers it (`in_progress`, see
// `crates/jatayu-service/src/news/progress.rs`); this holds it for the Feed's
// In progress page, its In progress chip, and Up Next's Continue strip.
//
// See docs/plans/feed-in-progress.md.

import { api } from '../api'
import { playEpisode } from '../player/episodes'
import { feed } from './feed.svelte'
import { files } from '../files/files.svelte'
import { library } from '../library/library.svelte'
import { notify } from '../ui/notify.svelte'
import { player } from '../player/player.svelte'
import { app, handle, quietly } from '../state.svelte'
import { debounce } from '../store/debounce'
import { latest } from '../store/latest'
import { upnext } from './upnext.svelte'
import type { ContentRef, InProgress, NewsSourceId, Story } from '../types'
import { handedOver } from '../shell/handed-over'

/** How many entries are asked for: the most the service gives. */
const LIMIT = 200

/** How long a burst of changes -- a player reports every few seconds -- is gathered before one read. */
const SETTLE_MS = 1500

function sameThing(a: ContentRef, b: ContentRef): boolean {
  return a.type === b.type && a.id === b.id
}

class InProgressStore {
  /** Most recently touched first. */
  items = $state<InProgress[]>([])
  loading = $state(false)
  /** Whether `items` has been read at least once since the vault opened. */
  loaded = $state(false)

  /** Loads on their way: only the newest may land. */
  #generation = latest()
  #pending = 0
  /** Things showing the list, so it is kept current. */
  #watchers = 0
  #unhear: (() => void) | null = null
  #settle = debounce(() => void this.load(), SETTLE_MS)

  constructor() {
    // Registered once, here, for the reason the Feed gives.
    app.onLock(() => this.reset())
  }

  /** Read the list again. Quiet on failure: what was there stays. */
  async load(): Promise<void> {
    if (!app.supportsNews) return
    const token = this.#generation.next()
    this.#pending++
    this.loading = true
    try {
      const list = await api.inProgress(LIMIT)
      if (!this.#generation.isCurrent(token)) return
      this.items = list
      this.loaded = true
    } catch (e) {
      await quietly(e)
    } finally {
      this.#pending--
      if (this.#pending === 0) this.loading = false
    }
  }

  /**
   * Keep the list current while something showing it is on screen: a
   * `consumption` or `story` change reads it again. Counted, so two watchers
   * do not stop each other.
   *
   * A library item's own progress is an `item` change, which `live.svelte.ts`
   * routes to the Library; it calls `changed()` for that.
   */
  watch(on: boolean): void {
    if (on) {
      this.#watchers++
      if (this.#watchers === 1) this.#unhear = upnext.onProgressChange(() => this.changed())
    } else {
      this.#watchers = Math.max(0, this.#watchers - 1)
      if (this.#watchers === 0) {
        this.#unhear?.()
        this.#unhear = null
        this.#settle.cancel()
      }
    }
  }

  /** Something that may have moved what is partway through changed: read it again, soon. */
  changed(): void {
    if (this.#watchers > 0) this.#settle.call()
  }

  /**
   * The Feed's stories in progress whose source is among `sources` (`null`:
   * any source), most recently touched first. For the In progress chip.
   */
  storiesIn(sources: readonly NewsSourceId[] | null): Story[] {
    const wanted = sources ? new Set(sources) : null
    const out: Story[] = []
    for (const entry of this.items) {
      const story = entry.story
      if (entry.what.type !== 'story' || !story) continue
      if (wanted && !wanted.has(story.sourceId)) continue
      out.push(story)
    }
    return out
  }

  /** The `n` most recently touched, leaving out `except` (what is playing). For Up Next's Continue. */
  recent(n: number, except?: ContentRef | null): InProgress[] {
    const rest = except ? this.items.filter((e) => !sameThing(e.what, except)) : this.items
    return rest.slice(0, Math.max(0, n))
  }

  /**
   * Pick it up where it was left: play an episode or a recording from its
   * place, open an article or a document at its place, open a book on its
   * shelf.
   */
  async resume(entry: InProgress): Promise<void> {
    const what = entry.what
    if (what.type === 'story') {
      const story = entry.story
      // An episode plays from where the record says; an article is opened in
      // its source, and the reader restores how far down it was.
      // An episode that is not downloaded cannot start from here, so it opens
      // in its source, where the download button is.
      if (story?.media && entry.mode !== 'read' && playEpisode(story)) return
      if (!(await feed.openInSource(what.id))) this.#gone(entry)
      return
    }
    if (what.type === 'item') {
      if (handedOver('library', `item:${what.id}`)) return
      if (await app.goTo('library')) await library.open(what.id)
      return
    }
    // A document opens at its saved page; a recording or a film plays.
    if (entry.mode === 'read') {
      await files.read(what.id)
      return
    }
    try {
      const detail = await api.getFile(what.id)
      const at = entry.consumption?.positionMs ?? 0
      if (await player.playFileAt(detail.file, at)) return
      if (handedOver('files', `open:${what.id}`)) return
      if (await app.goTo('files')) files.open(what.id)
    } catch (e) {
      await handle(e)
    }
  }

  /** Say it is finished: it leaves the list. */
  async markFinished(entry: InProgress): Promise<void> {
    const before = this.items
    this.items = before.filter((e) => !sameThing(e.what, entry.what))
    try {
      if (!entry.consumption && entry.what.type === 'item') {
        // Only on its shelf: the shelf is where it is done.
        await library.setStatus(entry.what.id, 'done')
      } else {
        // `report` keeps quiet about a refusal (a player sends one every
        // few seconds) and answers `null`; for somebody's own click that
        // would be a row that vanishes and comes back unexplained, so say it.
        const stored = await upnext.report({ what: entry.what, mode: entry.mode, finished: true })
        if (!stored) {
          this.items = before
          notify.error(`Couldn’t mark “${entry.title.trim() || 'it'}” as finished.`)
          return
        }
      }
    } catch (e) {
      this.items = before
      await handle(e)
      return
    }
    void this.load()
  }

  /** Nothing to open: its source was unfollowed or it aged out. It stays in the list; the record is what is left. */
  #gone(entry: InProgress): void {
    notify.info(`“${entry.title.trim() || 'That story'}” is no longer in the Feed.`)
  }

  /** Drop everything: the vault locked. */
  reset(): void {
    this.#generation.next()
    this.#settle.cancel()
    this.#unhear?.()
    this.#unhear = null
    this.#watchers = 0
    this.#pending = 0
    this.items = []
    this.loading = false
    this.loaded = false
  }
}

export const inProgress = new InProgressStore()
