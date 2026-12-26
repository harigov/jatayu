// What Jatayu has learned, for Memory's page of it: one `LearnedView` a
// prompt, read when the page opens and again when a pass, a telling or another
// window changes one.

import { api } from '../api'
import { errorMessage, isLocked } from '../errors'
import { app, handle } from '../state.svelte'
import { Freshness } from '../store/freshness'
import { latest } from '../store/latest'
import { notify } from '../ui/notify.svelte'
import { learnNowSaid, withView } from './learned'
import type { Learnable, LearnedView, LessonId } from '../types'

class LearnedState {
  views = $state<LearnedView[]>([])
  loaded = $state(false)
  /** Why they could not be read. */
  error = $state<string | null>(null)
  /** The prompts a pass is running for, asked for by hand. */
  learning = $state<Learnable[]>([])

  #fresh = new Freshness()
  #generation = latest()

  constructor() {
    app.onLock(() => this.reset())
  }

  reset() {
    this.#generation.next()
    this.#fresh.reset()
    this.views = []
    this.loaded = false
    this.error = null
    this.learning = []
  }

  /** The page has been put on screen. */
  start(): Promise<void> {
    return this.#fresh.current() ? Promise.resolve() : this.refresh()
  }

  async refresh(): Promise<void> {
    const token = this.#generation.next()
    const asked = Date.now()
    this.#fresh.stale = false
    try {
      const views = await api.learned()
      if (!this.#generation.isCurrent(token)) return
      this.views = views
      this.loaded = true
      this.error = null
      this.#fresh.landed(asked)
    } catch (e) {
      if (!this.#generation.isCurrent(token)) return
      if (isLocked(e)) await handle(e)
      else this.error = errorMessage(e)
    }
  }

  /** A `learned` change. Read again only once something has drawn them. */
  changed(): Promise<void> {
    this.#fresh.markStale()
    return this.loaded ? this.refresh() : Promise.resolve()
  }

  /** One write, its answer put in place. Answers why it was refused, or `null`. */
  async #write(ask: () => Promise<LearnedView>): Promise<string | null> {
    try {
      const view = await ask()
      // A read in the air may have left before this write: its answer is dropped.
      this.#generation.next()
      this.views = withView(this.views, view)
      return null
    } catch (e) {
      if (isLocked(e)) await handle(e)
      return errorMessage(e)
    }
  }

  /** The same for a press with nowhere of its own to say why. */
  async #act(title: string, ask: () => Promise<LearnedView>): Promise<boolean> {
    const refused = await this.#write(ask)
    if (refused !== null) notify.error(title, { body: refused })
    return refused === null
  }

  switch(prompt: Learnable, on: boolean) {
    return this.#act('Couldn’t change that', () => api.switchLearning(prompt, on))
  }

  addOwn(prompt: Learnable, text: string) {
    return this.#write(() => api.saveOwnLine(prompt, text))
  }

  changeOwn(prompt: Learnable, id: LessonId, text: string) {
    return this.#write(() => api.saveOwnLine(prompt, text, id))
  }

  /** Taken out, with an Undo that writes it again. */
  async removeOwn(prompt: Learnable, id: LessonId, text: string) {
    if (!(await this.#act('Couldn’t remove the line', () => api.removeOwnLine(prompt, id)))) return
    notify.info('Line removed', {
      key: `learned-removed-${id}`,
      timeout: 10_000,
      action: {
        label: 'Undo',
        run: () => void this.#act('Couldn’t bring it back', () => api.saveOwnLine(prompt, text)),
      },
    })
  }

  change(prompt: Learnable, id: LessonId, text: string) {
    return this.#write(() => api.changeLesson(prompt, id, text))
  }

  /** Struck out, with an Undo. */
  async strike(prompt: Learnable, id: LessonId) {
    if (!(await this.#act('Couldn’t strike it out', () => api.strikeLesson(prompt, id)))) return
    notify.info('Line struck out', {
      key: `learned-struck-${id}`,
      timeout: 10_000,
      action: { label: 'Undo', run: () => void this.unstrike(prompt, id) },
    })
  }

  unstrike(prompt: Learnable, id: LessonId) {
    return this.#act('Couldn’t bring it back', () => api.unstrikeLesson(prompt, id))
  }

  undo(prompt: Learnable, version: number, change?: number) {
    return this.#act('Couldn’t undo that', () => api.undoLesson(prompt, version, change))
  }

  forget(prompt: Learnable) {
    return this.#act('Couldn’t forget it', () => api.forgetLearned(prompt))
  }

  async learnNow(prompt: Learnable) {
    if (this.learning.includes(prompt)) return
    this.learning.push(prompt)
    try {
      if (await this.#act('Couldn’t learn just now', () => api.learnNow(prompt))) {
        const view = this.views.find((v) => v.prompt === prompt)
        if (view) notify.info(learnNowSaid(view), { key: `learned-now-${prompt}` })
      }
    } finally {
      this.learning = this.learning.filter((p) => p !== prompt)
    }
  }
}

export const learned = new LearnedState()
