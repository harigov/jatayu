// What Screen time's cards draw off its own page -- on the Overview: one
// report over the day, week or month so far. On Screen time's page the cards
// draw `screentime.report`, which follows the bar's range and its arrows; see
// `ScreenTimePanel.svelte`.
//
// Its own read, for two reasons. The page's report is wherever somebody left
// it -- a week in October, one laptop, only News -- and a card on the Overview
// that quietly meant that would be misread. And Screen time may never have
// been opened. How long the cards cover is the one choice shared with the
// page (Day, Week or Month), and always the current one, on every device.

import { api } from './api'
import { localZone, rangeOf, type RangeKind } from './screentime'
import { screentime } from './screentime.svelte'
import { app, errorMessage, isLocked, quietly } from './state.svelte'
import { latest } from './store/latest'
import { localeWeekStart, todayIso } from './time'
import type { ScreenReport } from './types'

/** How long a read is good enough that a card mounting costs nothing. */
const FRESH_MS = 60_000

export interface ScreenHomeData {
  /** What `report` covers: kept beside it, so a card never draws a week as a
   *  day while the next report is on its way. */
  range: RangeKind
  report: ScreenReport
}

class ScreenTimeHomeState {
  data = $state.raw<ScreenHomeData | null>(null)
  error = $state<string | null>(null)
  #gen = latest()
  /** When the last read succeeded, and over which days. */
  #readAt = 0
  #readOver = ''
  #weekStart = localeWeekStart()
  /** The read cards mounting together share, and the days it is over. */
  #flying: { over: string; read: Promise<void> } | null = null

  constructor() {
    app.onLock(() => {
      this.#gen.next()
      this.#flying = null
      this.#readAt = 0
      this.#readOver = ''
      this.data = null
      this.error = null
    })
  }

  /** The days to cover now. */
  #days(): { from: string; to: string; over: string } {
    const { from, to } = rangeOf(screentime.range, todayIso(), this.#weekStart)
    return { from, to, over: `${from}/${to}` }
  }

  /** What a card asks for as it mounts: nothing within a minute of a read of
   *  the same days, and one read however many cards ask at once. */
  ensureFresh(): Promise<void> {
    const { over } = this.#days()
    if (this.#readOver === over && Date.now() - this.#readAt < FRESH_MS) return Promise.resolve()
    if (this.#flying?.over === over) return this.#flying.read
    return this.refresh()
  }

  /** Read now, whatever is held. */
  refresh(): Promise<void> {
    const { over } = this.#days()
    const read = this.#read().finally(() => {
      if (this.#flying?.read === read) this.#flying = null
    })
    this.#flying = { over, read }
    return read
  }

  async #read(): Promise<void> {
    if (!app.supportsScreenTime || app.screen !== 'main') return
    const token = this.#gen.next()
    const range = screentime.range
    const { from, to, over } = this.#days()
    try {
      const [report] = await Promise.all([
        api.screenTimeReport({ from, to, tz: localZone(), devices: [] }),
        screentime.ensureCategories(),
      ])
      if (!this.#gen.isCurrent(token)) return
      this.data = { range, report }
      this.#readAt = Date.now()
      this.#readOver = over
      this.error = null
    } catch (e) {
      if (!this.#gen.isCurrent(token)) return
      if (isLocked(e)) await quietly(e)
      else this.error = errorMessage(e)
    }
  }
}

export const screentimeHome = new ScreenTimeHomeState()
