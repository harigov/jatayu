// The Feed home's state: what its cards draw, read from the sources, the
// record of reading and listening, Up Next and In progress. The rules that
// turn those into figures are `feedhome.ts`; the cards are `FeedPanel.svelte`.
//
// Read straight from the service rather than through `feed.svelte.ts`, so a
// card on the Overview has its figures with the Feed never opened -- and a
// Feed that has opened pays nothing extra: these are small reads.

import { api } from '../api'
import { sourceLabel } from './feed'
import {
  ACTIVITY_DAYS,
  TOP_DAYS,
  activityDays,
  backlogSources,
  countBetween,
  topSources,
  type BacklogRow,
  type FeedHomeData,
  type HomeSource,
} from './feedhome'
import { inProgress } from './inprogress.svelte'
import { app, errorMessage, handle, isLocked, quietly } from '../state.svelte'
import { upnext } from './upnext.svelte'

/** The most records one read asks for: the service's own ceiling. */
const RECORDS = 500

class FeedHomeState {
  data = $state.raw<FeedHomeData | null>(null)
  loading = $state(false)
  error = $state<string | null>(null)
  #generation = 0
  #soon: ReturnType<typeof setTimeout> | null = null

  constructor() {
    app.onLock(() => {
      this.data = null
      this.loading = false
      this.error = null
      this.#readAt = 0
      this.#generation += 1
      if (this.#soon) clearTimeout(this.#soon)
      this.#soon = null
    })
  }

  /** A quiet reload once what is read settles: a run of stories marked read
   *  costs one set of reads, not one each. */
  refreshSoon(delay = 1500) {
    if (this.#soon) clearTimeout(this.#soon)
    this.#soon = setTimeout(() => {
      this.#soon = null
      void this.refresh({ quiet: true })
    }, delay)
  }

  /** The first quiet read in flight, which another quiet ask shares while
   *  nothing has been read yet: every card on a page asks as it mounts, and
   *  that is one read, not one a card. Once something is here, a read after
   *  a write is a read of its own, so it cannot hand back an answer from
   *  before the write. */
  #quietRead: Promise<void> | null = null

  refresh(opts: { quiet?: boolean } = {}): Promise<void> {
    if (!opts.quiet || this.data) return this.#read(opts)
    this.#quietRead ??= this.#read(opts).finally(() => (this.#quietRead = null))
    return this.#quietRead
  }

  /** When the last read succeeded, for `ensureFresh`. */
  #readAt = 0

  /** What a card asks for as it mounts: nothing within a minute of the last
   *  read, a quiet read otherwise. Every card on a page asks at once, and
   *  they share one read, data or no data, so an Overview that is left
   *  open and come back to does not show figures from hours ago. */
  #fresh: Promise<void> | null = null

  ensureFresh(): Promise<void> {
    if (Date.now() - this.#readAt < 60_000) return Promise.resolve()
    this.#fresh ??= this.#read({ quiet: true }).finally(() => (this.#fresh = null))
    return this.#fresh
  }

  async #read(opts: { quiet?: boolean }) {
    if (!app.supportsNews) return
    const generation = ++this.#generation
    if (!opts.quiet && !this.data) this.loading = true
    try {
      const now = new Date()
      const since = new Date(now.getFullYear(), now.getMonth(), now.getDate() - (TOP_DAYS - 1))
      const [summaries, records] = await Promise.all([
        api.newsSources(),
        api.listConsumed({ since: since.toISOString(), limit: RECORDS }),
        upnext.loaded ? undefined : upnext.load(),
        inProgress.loaded ? undefined : inProgress.load(),
      ])
      const sources: HomeSource[] = summaries.map((s) => ({
        id: s.source.id,
        title: sourceLabel(s.source),
        unread: s.unread,
      }))
      const backlog = await this.#backlog(sources)
      if (generation !== this.#generation) return
      this.data = {
        unread: sources.reduce((n, s) => n + s.unread, 0),
        upNext: upnext.items.length,
        inProgress: inProgress.items.length,
        readThisWeek: countBetween(records, now, 7),
        readLastWeek: countBetween(records, now, 7, 7),
        days: activityDays(records, now, ACTIVITY_DAYS),
        top: topSources(records, sources, now),
        backlog,
      }
      this.#readAt = Date.now()
      this.error = null
    } catch (e) {
      if (generation !== this.#generation) return
      if (!isLocked(e)) {
        this.error = errorMessage(e)
        if (!opts.quiet) await handle(e)
      } else {
        await quietly(e)
      }
    } finally {
      if (generation === this.#generation) this.loading = false
    }
  }

  /** The sources with the most unread, each with when its oldest unread story
   *  came out: the oldest of its newest few hundred, which is as far as one
   *  read goes. A failed read leaves the age out rather than the row. */
  async #backlog(sources: HomeSource[]): Promise<BacklogRow[]> {
    return Promise.all(
      backlogSources(sources).map(async (s): Promise<BacklogRow> => {
        try {
          const page = await api.stories({ sources: [s.id], unreadOnly: true, limit: RECORDS })
          return {
            id: s.id,
            title: s.title,
            unread: s.unread,
            oldestAt: page.stories.at(-1)?.publishedAt ?? null,
            more: !!page.next,
          }
        } catch (e) {
          await quietly(e)
          return { id: s.id, title: s.title, unread: s.unread, oldestAt: null, more: false }
        }
      }),
    )
  }
}

export const feedHome = new FeedHomeState()
