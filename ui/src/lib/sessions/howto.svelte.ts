// How an exercise or a step is done: what the library says of it, and the video
// found for it. Read once and kept for the visit, so that the screens that show
// it (a set and the rest after it, a row in a list, Health's logger) say the
// same thing. Only `find` asks anybody outside, and only on a press.

import { SvelteMap } from 'svelte/reactivity'
import { api } from '../api'
import { errorMessage, isLocked, quietly } from '../errors'
import { app } from '../state.svelte'
import type { ExerciseInfo, LinkCard } from '../types'

const CUES = 'jatayu.sessions.cues'

export interface Known {
  /** The vault has been asked, whatever it answered. */
  read: boolean
  exercise: ExerciseInfo | null
  video: LinkCard | null
  /** A video is being looked for. */
  busy: boolean
  /** Why none came. */
  error: string
  /** What was asked for then, so that trying again asks the same. */
  another: boolean
}

const BLANK: Known = {
  read: false,
  exercise: null,
  video: null,
  busy: false,
  error: '',
  another: false,
}

const keyOf = (what: string, exercise: string | null) => JSON.stringify([exercise, what])

class HowToState {
  #shown = $state(globalThis.localStorage?.getItem(CUES) !== 'off')
  #known = new SvelteMap<string, Known>()
  #reading = new Map<string, Promise<void>>()
  /** Moved on by the lock, so that no answer lands after it. */
  #era = 0

  constructor() {
    app.onLock(() => {
      this.#era++
      this.#known.clear()
      this.#reading.clear()
    })
  }

  /** Whether the short cues are shown. This browser's own. */
  get shown(): boolean {
    return this.#shown
  }
  set shown(on: boolean) {
    this.#shown = on
    localStorage.setItem(CUES, on ? 'on' : 'off')
  }

  /** `exercise` is its id, '' for one with none, null for any other step. */
  of(what: string, exercise: string | null): Known {
    return this.#known.get(keyOf(what, exercise)) ?? BLANK
  }

  /** Ask the vault, once. One that failed is asked again by the next to look. */
  read(what: string, exercise: string | null): Promise<void> {
    const key = keyOf(what, exercise)
    let going = this.#reading.get(key)
    if (!going) {
      going = this.#read(what, exercise)
      this.#reading.set(key, going)
    }
    return going
  }

  async #read(what: string, exercise: string | null): Promise<void> {
    const era = this.#era
    try {
      const got = await api.howTo(what, exercise)
      if (era !== this.#era) return
      // A video found meanwhile is the newer.
      const video = this.of(what, exercise).video ?? got.video
      this.#put(what, exercise, { read: true, exercise: got.exercise, video })
    } catch (e) {
      if (era !== this.#era) return
      this.#reading.delete(keyOf(what, exercise))
      this.#put(what, exercise, { read: true })
      await quietly(e)
    }
  }

  /** Look for a video on YouTube. */
  async find(what: string, exercise: string | null, another = false): Promise<void> {
    if (this.of(what, exercise).busy) return
    const era = this.#era
    this.#put(what, exercise, { busy: true, error: '', another })
    try {
      const video = await api.howToVideo(what, exercise, another)
      if (era === this.#era) this.#put(what, exercise, { busy: false, video })
    } catch (e) {
      if (era !== this.#era) return
      this.#put(what, exercise, { busy: false, error: isLocked(e) ? '' : errorMessage(e) })
      await quietly(e)
    }
  }

  #put(what: string, exercise: string | null, more: Partial<Known>): void {
    this.#known.set(keyOf(what, exercise), { ...this.of(what, exercise), ...more })
  }
}

export const howto = new HowToState()
