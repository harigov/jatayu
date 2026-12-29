// The catalogue of what can be measured, held once, and the few things every
// view of a measured number does with the backend.
//
// The catalogue is asked for once after each unlock and kept: it changes only
// with the build that answers. `revision` moves whenever something measured
// may have changed, for the cards that read their own points.

import { api } from '../api'
import { readCatalogueFrom } from './measures'
import { notes } from '../notes/notes.svelte'
import { notify } from '../ui/notify.svelte'
import { quietly } from '../errors'
import { app } from '../state.svelte'
import { latest } from '../store/latest'
import type { MeasureEntry, Origin, Point } from '../types'
import { handedOver } from '../shell/handed-over'

const DAY_MS = 86_400_000

class Measures {
  entries = $state<MeasureEntry[]>([])
  /** The catalogue has been read: empty is then an answer, not a wait. */
  loaded = $state(false)
  /** Moves on every change that can move a point: see `live.svelte.ts`. */
  revision = $state(0)

  #loading: Promise<void> | null = null
  #reading = false
  #generation = latest()
  #byKey = $derived(new Map(this.entries.map((e) => [e.key, e])))

  constructor() {
    readCatalogueFrom((key) => this.#byKey.get(key))
    app.onLock(() => {
      this.#generation.next()
      this.#loading = null
      this.#reading = false
      this.entries = []
      this.loaded = false
    })
  }

  /** Read the catalogue, once for each time the vault is open. */
  load(): Promise<void> {
    this.#loading ??= this.#read()
    return this.#loading
  }

  /**
   * Read it again, keeping what is held until the answer lands. Which scores
   * are on offer changes when they are trusted, which is done elsewhere.
   */
  refresh(): Promise<void> {
    if (!this.#reading) this.#loading = this.#read()
    return this.load()
  }

  async #read() {
    const mine = this.#generation.next()
    this.#reading = true
    try {
      const entries = await api.measures()
      if (!this.#generation.isCurrent(mine)) return
      this.entries = entries
      this.loaded = true
    } catch (e) {
      // Asked again by whoever next wants it.
      if (this.#generation.isCurrent(mine)) this.#loading = null
      await quietly(e)
    } finally {
      if (this.#generation.isCurrent(mine)) this.#reading = false
    }
  }

  changed() {
    this.revision++
  }

  /**
   * The titles of the recurring meetings among `points`, which carry only an
   * id for each: read from the recordings of the same days. One whose
   * recordings have all gone stays untitled.
   */
  async seriesNames(points: readonly Point[]): Promise<Map<string, string>> {
    const names = new Map<string, string>()
    const held = points.filter((p) => p.context?.series?.type === 'text')
    if (held.length === 0) return names
    const dates = held.map((p) => p.date).sort()
    try {
      const recordings = await api.listRecordings({
        from: new Date(Date.parse(`${dates[0]}T00:00:00Z`) - DAY_MS).toISOString(),
        to: new Date(Date.parse(`${dates.at(-1)}T00:00:00Z`) + 2 * DAY_MS).toISOString(),
      })
      // Newest first, so a meeting renamed goes by its latest name.
      for (const { event } of recordings) {
        if (!event) continue
        for (const id of [event.series, event.uid]) {
          if (id && !names.has(id)) names.set(id, event.title)
        }
      }
    } catch (e) {
      await quietly(e)
    }
    return names
  }

  /**
   * Open the note of the meeting a point came from. Says so, and does nothing
   * else, where there is no note to be had: an imported number has no
   * transcript behind it, and a deleted meeting's is gone.
   */
  async openOrigin(origin: Origin | null | undefined) {
    const nothing = (why: string) => notify.info(why, { key: 'measure:open' })
    if (!origin || origin.kind !== 'transcript') {
      nothing('There’s nothing to open for this one.')
      return
    }
    try {
      const note = await api.transcriptNote(origin.id)
      if (!note) nothing('Its note is gone.')
      else if (handedOver('notes', `note:${note}`)) return
      else if (await app.goTo('notes')) await notes.openNote(note)
    } catch (e) {
      await quietly(e)
    }
  }
}

export const measures = new Measures()
