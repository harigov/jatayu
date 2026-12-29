// What happened, as the Activity page reads it, and the two things the bell
// says from anywhere: how much waits on an answer, and whether anything is
// new. The rules are `activity.ts`'s; the design is
// `docs/plans/activity.md`.
//
// The record raises no change of its own: a row is written beside the things
// that are announced. So while the page is up its first page is read again a
// second after any change, and every `POLL_MS` for what is written without
// one (the router's log).

import { untrack } from 'svelte'
import { api, onChange } from '../api'
import type { AppSearch } from '../apps'
import { agent } from '../assistant/agent.svelte'
import { assistant } from '../assistant/assistant.svelte'
import { jobs } from '../assistant/jobs.svelte'
import { proposals } from '../assistant/proposals.svelte'
import { errorMessage, quietly } from '../errors'
import { mayEscalate } from '../notices/notices'
import { notices, POLL_MS } from '../notices/notices.svelte'
import { app, handle, isLocked } from '../state.svelte'
import { latest } from '../store/latest'
import { VaultError, type ActivityRow, type ActivityCursor, type ActivityQuery } from '../types'
import { KINDS, mergeFirst, type ListView } from './activity'

/** Rows asked for at a time: more than a screenful. */
const PAGE = 60

/** How long changes are gathered before the list is read again. */
const AFTER_CHANGE_MS = 1_000

/** How long typing rests before it is searched for. */
const SEARCH_MS = 300

/** What a computer older than the record answers with. */
const TOO_OLD = new Set(['unknown_command', 'unsupported'])

class ActivityState {
  /** Which list `rows` are. */
  view = $state<ListView>('recent')
  rows = $state.raw<ActivityRow[]>([])
  /** Where to go on from; set while there is more to look through. */
  next = $state.raw<ActivityCursor | null>(null)
  loaded = $state(false)
  /** An earlier page is on its way. */
  older = $state(false)
  /** False once the computer with the vault turns out to have no record. */
  supported = $state(true)
  problem = $state<string | null>(null)

  words = $state('')
  appFilter = $state<string | null>(null)
  failedOnly = $state(false)

  /** The row open beside the list. */
  openId = $state<string | null>(null)
  /** It, when it is not among the rows read. */
  #fetched = $state.raw<ActivityRow | null>(null)
  /** The open row was asked for and is not kept. */
  missing = $state(false)

  #generation = latest()
  /** Moves when the list asked for does: an earlier page of the one before
   *  must not be added to it. */
  #asked = 0
  #mounted = 0
  #listening = false
  #afterChange: ReturnType<typeof setTimeout> | null = null
  #afterTyping: ReturnType<typeof setTimeout> | null = null

  /** Things needing an answer: questions, and suggestions not yet answered. */
  waiting = $derived(notices.needsYouCount + (app.supportsProposals ? proposals.pending.length : 0))

  /** Something waits, or has not been looked at. */
  fresh = $derived(
    this.waiting > 0 ||
      notices.notices.some((n) => !n.seen) ||
      (app.supportsRoutines && assistant.unseen > 0) ||
      (app.supportsJobs && jobs.unseen > 0) ||
      (app.supportsProposals && proposals.unseen > 0),
  )

  constructor() {
    app.onLock(() => this.reset())
    // The bell is always on screen, so what it counts is kept current for as
    // long as the vault is open.
    $effect.root(() => {
      $effect(() => {
        if (app.screen !== 'main' || !agent.supported) return
        return untrack(() => {
          void proposals.refresh()
          return notices.use()
        })
      })
    })
  }

  get filtered(): boolean {
    return this.words.trim() !== '' || this.appFilter !== null || this.failedOnly
  }

  get opened(): ActivityRow | null {
    const id = this.openId
    if (!id) return null
    return this.rows.find((r) => r.id === id) ?? (this.#fetched?.id === id ? this.#fetched : null)
  }

  /** What the bar at the top of the window searches while the page is open. */
  get search(): AppSearch {
    return {
      placeholder: 'Search activity',
      query: this.words,
      set: (words: string) => this.setWords(words),
    }
  }

  /**
   * The page is up: read, and go on reading while it is. Answers the release,
   * so `$effect(() => activity.mount())` lets go when it unmounts.
   */
  mount(): () => void {
    if (!this.#listening) {
      this.#listening = true
      onChange(() => this.#changed())
    }
    this.#mounted += 1
    const timer = setInterval(() => {
      if (app.screen !== 'main' || document.visibilityState === 'hidden') return
      void this.read()
    }, POLL_MS)
    return () => {
      clearInterval(timer)
      this.#mounted = Math.max(0, this.#mounted - 1)
    }
  }

  #changed() {
    if (this.#mounted === 0) return
    if (this.#afterChange) clearTimeout(this.#afterChange)
    this.#afterChange = setTimeout(() => void this.read(), AFTER_CHANGE_MS)
  }

  /** Show `view`'s list. */
  show(view: ListView) {
    if (view !== this.view) {
      this.view = view
      this.#again()
    } else void this.read()
  }

  setWords(words: string) {
    this.words = words
    if (this.#afterTyping) clearTimeout(this.#afterTyping)
    this.#afterTyping = setTimeout(() => this.#again(), SEARCH_MS)
  }

  setApp(section: string | null) {
    this.appFilter = section
    this.#again()
  }

  setFailedOnly(on: boolean) {
    this.failedOnly = on
    this.#again()
  }

  clearFilters() {
    this.words = ''
    this.appFilter = null
    this.failedOnly = false
    this.#again()
  }

  /** A different list: what was read is no part of it. */
  #again() {
    this.#forget()
    void this.read()
  }

  #forget() {
    this.#generation.next()
    this.#asked += 1
    this.rows = []
    this.next = null
    this.loaded = false
    this.older = false
    this.problem = null
  }

  #query(): ActivityQuery {
    return {
      kinds: KINDS[this.view],
      main: this.view === 'recent',
      app: this.appFilter,
      failed: this.failedOnly,
      words: this.words.trim(),
      limit: PAGE,
    }
  }

  /** Read the first page again, keeping what was read beyond it. */
  async read(): Promise<void> {
    if (app.screen !== 'main' || !this.supported) return
    const token = this.#generation.next()
    try {
      const page = await api.listActivity(this.#query())
      if (!this.#generation.isCurrent(token)) return
      const merged = this.loaded
        ? mergeFirst(this.rows, this.next, page, PAGE)
        : { rows: page.rows, next: page.next ?? null }
      this.rows = merged.rows
      this.next = merged.next
      this.loaded = true
      this.problem = null
      const id = this.openId
      if (id && !page.rows.some((r) => r.id === id)) await this.#fetch(id)
    } catch (e) {
      if (!this.#generation.isCurrent(token)) return
      if (isLocked(e)) return quietly(e)
      this.#failed(e)
    }
  }

  /** Look further back. */
  async earlier(): Promise<void> {
    const cursor = this.next
    if (!cursor || this.older) return
    this.older = true
    const asked = this.#asked
    try {
      const page = await api.listActivity({ ...this.#query(), cursor })
      if (asked !== this.#asked) return
      const had = new Set(this.rows.map((r) => r.id))
      this.rows = [...this.rows, ...page.rows.filter((r) => !had.has(r.id))]
      this.next = page.next ?? null
    } catch (e) {
      if (!isLocked(e)) await handle(e)
    } finally {
      if (asked === this.#asked) this.older = false
    }
  }

  #failed(e: unknown) {
    if (e instanceof VaultError && TOO_OLD.has(e.code)) {
      this.supported = false
      this.loaded = true
    } else if (!this.loaded) {
      this.problem = errorMessage(e)
      this.loaded = true
    }
  }

  /** Open a row beside the list. */
  async open(id: string): Promise<void> {
    this.openId = id
    this.missing = false
    if (!this.rows.some((r) => r.id === id)) await this.#fetch(id)
  }

  async #fetch(id: string): Promise<void> {
    if (!this.supported) return
    try {
      const row = await api.getActivity(id)
      if (this.openId === id) this.#fetched = row
    } catch (e) {
      if (this.openId !== id || isLocked(e)) return
      if (e instanceof VaultError && e.code === 'not_found') {
        this.#fetched = null
        this.missing = true
      } else if (e instanceof VaultError && TOO_OLD.has(e.code)) this.supported = false
      else await quietly(e)
    }
  }

  close() {
    this.openId = null
    this.#fetched = null
    this.missing = false
  }

  /** "Mark all as seen". One that may still be on its way to a phone or a
   *  call stays: its own row says "Got it". */
  async markAllSeen(): Promise<void> {
    const settings = notices.settings
    const ids = notices.notices.filter((n) => !n.seen && !mayEscalate(n, settings)).map((n) => n.id)
    await Promise.all([
      ids.length > 0 ? notices.markSeen(ids) : undefined,
      app.supportsRoutines ? assistant.markSeen() : undefined,
      app.supportsJobs ? jobs.markSeen() : undefined,
      app.supportsProposals ? proposals.markSeen(proposals.pending) : undefined,
    ])
  }

  reset() {
    if (this.#afterChange) clearTimeout(this.#afterChange)
    if (this.#afterTyping) clearTimeout(this.#afterTyping)
    this.#forget()
    this.supported = true
    this.words = ''
    this.appFilter = null
    this.failedOnly = false
    this.close()
  }
}

export const activity = new ActivityState()
