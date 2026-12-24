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
//
// A change made to the labels or the record, here or elsewhere, makes what is
// held out of date (`screentime.onMoved`). `moved` counts those, and a card on
// screen watches it and asks again, so an open Overview keeps up; with no card
// on screen nothing is read until one mounts.

import { api } from '../api'
import { localZone, rangeOf, type RangeKind } from './screentime'
import { screentime } from './screentime.svelte'
import { app, errorMessage, isLocked, quietly } from '../state.svelte'
import { latest } from '../store/latest'
import { localeWeekStart, todayIso } from '../time'
import type { ScreenReport } from '../types'

/** How long a read is good enough that a card mounting costs nothing. */
const FRESH_MS = 60_000

export interface ScreenHomeData {
  /** What `report` covers: kept beside it, so a card never draws a week as a
   *  day while the next report is on its way. */
  range: RangeKind
  report: ScreenReport
}

/** A window hidden in the tray, or a tab behind another. */
function hidden(): boolean {
  return typeof document !== 'undefined' && document.visibilityState === 'hidden'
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
  /** Goes up when a card on screen should ask again. */
  moved = $state(0)
  /** Changes heard, so a read that set out before one is not taken as fresh. */
  #heard = 0
  /** When time arriving last had the cards ask again. */
  #spansAt = 0

  constructor() {
    screentime.onMoved((why) => {
      this.#heard += 1
      this.#readAt = 0
      this.#flying = null
      // Time arrives twice a minute while anything is in use, for a figure
      // that moved by thirty seconds: once a minute is enough.
      if (why === 'spans') {
        const now = Date.now()
        if (now - this.#spansAt < FRESH_MS || hidden()) return
        this.#spansAt = now
      }
      this.moved += 1
    })
    // What a window hidden in the tray did not read, it reads on being shown.
    if (typeof document !== 'undefined') {
      document.addEventListener('visibilitychange', () => {
        if (!hidden() && this.#readAt === 0) this.moved += 1
      })
    }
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
    const heard = this.#heard
    const range = screentime.range
    const { from, to, over } = this.#days()
    try {
      const [report] = await Promise.all([
        api.screenTimeReport({ from, to, tz: localZone(), devices: [] }),
        screentime.ensureCategories(),
      ])
      if (!this.#gen.isCurrent(token)) return
      this.data = { range, report }
      this.#readAt = heard === this.#heard ? Date.now() : 0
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
