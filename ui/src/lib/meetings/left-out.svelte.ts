// The steps left in the notes, by note, read again when a recording or a task
// changes. A store of its own rather than a part of `meetings`: a note that is
// open asks for its own, and nothing else does.

import { api, onChange } from '../api'
import { app } from '../state.svelte'
import { debounce } from '../store/debounce'
import { latest, type Generation } from '../store/latest'
import { Writes } from '../store/writes'
import { todo } from '../todo/todo.svelte'
import type { LeftOutStep, NoteId, Task } from '../types'
import { stillLeft } from './left-out'

/** How long to gather changes: a board reorder writes forty tasks. */
const CHANGE_MS = 250

class LeftOut {
  /** Counts the changes that may have moved a list. What shows one reads it
   *  and loads again. */
  revision = $state(0)
  #byNote = $state<Record<NoteId, LeftOutStep[]>>({})
  /** The steps being made into tasks, as `noteId/id`. */
  #making = $state<string[]>([])
  #loads = new Map<NoteId, Generation>()
  #writes = new Writes()
  #started = false
  #soon = debounce(() => this.revision++, CHANGE_MS)

  constructor() {
    // The steps are the vault's own words, gone with the lock.
    app.onLock(() => this.reset())
  }

  reset() {
    this.#soon.cancel()
    this.#loads.clear()
    this.#byNote = {}
    this.#making = []
  }

  start() {
    if (this.#started) return
    this.#started = true
    onChange((change) => {
      if (change.kind === 'recording' || change.kind === 'task') this.#soon.call()
    })
  }

  of(noteId: NoteId): LeftOutStep[] {
    return this.#byNote[noteId] ?? []
  }

  making(noteId: NoteId, id: number): boolean {
    return this.#making.includes(`${noteId}/${id}`)
  }

  async load(noteId: NoteId) {
    let load = this.#loads.get(noteId)
    if (!load) this.#loads.set(noteId, (load = latest()))
    const token = load.next()
    try {
      const steps = await api.leftOutSteps(noteId)
      if (this.#loads.get(noteId) !== load || !load.isCurrent(token)) return
      this.#byNote[noteId] = stillLeft(steps)
    } catch {
      // Keep what is on screen; the next change asks again. A computer too
      // old to know the question has nothing left out to show.
    }
  }

  /** Make the step a task. Throws when it could not be, for the caller to say. */
  async make(noteId: NoteId, id: number): Promise<Task> {
    const key = `${noteId}/${id}`
    this.#making = [...this.#making, key]
    try {
      const task = await this.#writes.track(api.makeLeftOutTask(noteId, id))
      this.#byNote[noteId] = this.of(noteId).filter((s) => s.id !== id)
      // This window's own write raises no change for it to hear.
      void todo.refresh()
      return task
    } finally {
      this.#making = this.#making.filter((k) => k !== key)
      void this.load(noteId)
    }
  }
}

export const leftOut = new LeftOut()
