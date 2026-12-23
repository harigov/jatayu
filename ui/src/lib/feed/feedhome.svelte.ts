// The Feed home's state: what its cards draw, read from the sources, the
// record of reading and listening, Up Next and In progress. The rules that
// turn those into figures are `feedhome.ts`; the cards are `FeedPanel.svelte`.
//
// Read straight from the service rather than through `feed.svelte.ts`, so a
// card on the Overview has its figures with the Feed never opened -- and a
// Feed that has opened pays nothing extra: these are small reads.

import { api } from '../api'
import { CardRead } from '../store/card-read.svelte'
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
import { app, quietly } from '../state.svelte'
import { upnext } from './upnext.svelte'

/** The most records one read asks for: the service's own ceiling. */
const RECORDS = 500

class FeedHomeState {
  #card = new CardRead<FeedHomeData>({
    supported: () => app.supportsNews,
    read: () => this.#gather(),
  })

  constructor() {
    app.onLock(() => this.#card.reset())
  }

  get data() {
    return this.#card.data
  }
  get loading() {
    return this.#card.loading
  }
  get error() {
    return this.#card.error
  }
  refreshSoon(delay?: number) {
    this.#card.refreshSoon(delay)
  }
  refresh(opts?: { quiet?: boolean }): Promise<void> {
    return this.#card.refresh(opts)
  }
  ensureFresh(): Promise<void> {
    return this.#card.ensureFresh()
  }

  async #gather(): Promise<FeedHomeData> {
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
    return {
      unread: sources.reduce((n, s) => n + s.unread, 0),
      upNext: upnext.items.length,
      inProgress: inProgress.items.length,
      readThisWeek: countBetween(records, now, 7),
      readLastWeek: countBetween(records, now, 7, 7),
      days: activityDays(records, now, ACTIVITY_DAYS),
      top: topSources(records, sources, now),
      backlog,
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
