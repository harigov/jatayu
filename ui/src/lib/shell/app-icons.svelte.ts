// Which apps have an icon of their own on this computer. The disk is the only
// record, so this is what the shell last answered; the rules and the words are
// `app-icons.ts`.

import { api, isWeb, mobileShell } from '../api'
import { APPS, type Section } from '../apps'
import { errorMessage } from '../errors'
import { app } from '../state.svelte'
import type { AppIcons } from '../types'
import { notify } from '../ui/notify.svelte'
import {
  iconAddedSentence,
  iconFailedSentence,
  iconOffered,
  iconRemovedSentence,
  type IconPlace,
} from './app-icons'

class AppIconsStore {
  /** `null` until the shell has answered, and where there are no such icons. */
  place = $state<IconPlace | null>(null)
  added = $state.raw<readonly Section[]>([])
  /** What the shell said is wrong with them, if anything. */
  problem = $state<string | null>(null)
  /** The shell has answered, so a `null` place means there is none. */
  loaded = $state(false)

  #loading: Promise<void> | null = null
  /** Counts changes, so that a read begun before one is not laid over it. */
  #changes = 0

  has(section: Section): boolean {
    return this.added.includes(section)
  }

  offered(section: Section): boolean {
    return iconOffered(this.place, section, app.canShow(section))
  }

  /**
   * Ask the shell, once. `again` asks anew, for the page that lists them:
   * another window may have added one since. A browser and a phone have none.
   */
  load(again = false): Promise<void> {
    if (isWeb || mobileShell) return Promise.resolve()
    if (again || !this.#loading) this.#loading = this.#read()
    return this.#loading
  }

  async #read() {
    const before = this.#changes
    try {
      const icons = await api.appIcons()
      if (before === this.#changes) this.#take(icons)
    } catch {
      // Nothing is offered, and the next call asks again.
      this.#loading = null
    }
  }

  #take(icons: AppIcons) {
    this.place = icons.place
    this.added = icons.added
    this.problem = icons.problem
    this.loaded = true
  }

  /** Add or remove the icon of `section`, and say what came of it. */
  async set(section: Section, on: boolean): Promise<void> {
    await this.load()
    const place = this.place
    if (place === null) return
    const label = APPS[section].label
    const key = `app-icon:${section}`
    const failed = (problem: string | null) =>
      void notify.error(iconFailedSentence(label, on), { key, body: problem ?? 'Try again.' })

    this.#changes += 1
    let icons: AppIcons
    try {
      icons = await api.setAppIcon(section, on)
    } catch (e) {
      failed(errorMessage(e))
      return
    }
    this.#changes += 1
    this.#take(icons)
    if (this.has(section) !== on) {
      failed(icons.problem)
      return
    }

    notify.success(on ? iconAddedSentence(place, label) : iconRemovedSentence(place, label), {
      key,
      timeout: 10_000,
      action: on
        ? {
            label: 'Open',
            run: () => void api.openAppWindow(section).catch((e) => notify.error(errorMessage(e))),
          }
        : { label: 'Undo', run: () => void this.set(section, true) },
    })
  }
}

export const appIcons = new AppIconsStore()
