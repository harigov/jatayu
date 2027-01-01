// How an exercise or a step is done: what the library or the Fast model says of
// it, and the video found for it. Read once and kept for the visit, so that the
// screens that show it (a set and the rest after it, a row in a list, Health's
// logger) say the same thing. The vault looks up a session's steps by itself as
// it is started (`how_to/ahead.rs`): while it does, this reads again. Only
// `find` asks for anything, on a press.

import { untrack } from 'svelte'
import { SvelteMap } from 'svelte/reactivity'
import { api } from '../api'
import { errorMessage, isLocked, quietly } from '../errors'
import { app } from '../state.svelte'
import type { ExerciseInfo, LinkCard } from '../types'

const CUES = 'jatayu.sessions.cues'
/** How often, and how many times, what is being looked up is read again. */
const AGAIN_MS = 3000
const AGAIN = 60

export interface Known {
  /** The vault has been asked, whatever it answered. */
  read: boolean
  exercise: ExerciseInfo | null
  lines: string[]
  video: LinkCard | null
  search: string
  /** The vault is looking it up by itself. */
  looking: boolean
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
  lines: [],
  video: null,
  search: '',
  looking: false,
  busy: false,
  error: '',
  another: false,
}

const keyOf = (what: string, exercise: string | null) => JSON.stringify([exercise, what])

class HowToState {
  #shown = $state(globalThis.localStorage?.getItem(CUES) !== 'off')
  #known = new SvelteMap<string, Known>()
  #reading = new Map<string, Promise<void>>()
  /** Moved on by `stale`, for what is on screen to be read again. */
  #turn = $state(0)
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

  /** `read`, for the effect of what shows it: again after `stale`, and not
   *  because of what comes back, or one that fails would be asked for ever. */
  watch(what: string, exercise: string | null): void {
    void this.#turn
    untrack(() => void this.read(what, exercise))
  }

  /** What had no video may have one now, or be looked up at this moment: a
   *  session was started or changed, or the vault is within reach again. */
  stale(): void {
    for (const [key, known] of this.#known) {
      if (!known.video && !known.looking) this.#reading.delete(key)
    }
    this.#turn++
  }

  async #read(what: string, exercise: string | null, left = AGAIN): Promise<void> {
    const era = this.#era
    try {
      const got = await api.howTo(what, exercise)
      if (era !== this.#era) return
      // A video found meanwhile is the newer.
      const video = this.of(what, exercise).video ?? got.video
      const looking = !!got.looking && left > 0
      this.#put(what, exercise, {
        read: true,
        exercise: got.exercise,
        // A computer with an older Jatayu leaves these out.
        lines: got.lines ?? [],
        search: got.search ?? '',
        video,
        looking,
      })
      if (looking) {
        setTimeout(() => {
          if (era === this.#era) void this.#read(what, exercise, left - 1)
        }, AGAIN_MS)
      }
    } catch (e) {
      if (era !== this.#era) return
      this.#reading.delete(keyOf(what, exercise))
      this.#put(what, exercise, { read: true, looking: false })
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
