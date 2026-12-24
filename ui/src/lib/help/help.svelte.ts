// Whether help is open, and on what. The pages are not here: they load with
// the panel (`pages.ts`), and this is imported by the window's frame.
//
// Opened with nothing named it shows the page for what is on screen, and goes
// on showing that as somebody moves about, until they choose a page or type.

import type { Here } from './pages'
import { app, type Screen } from '../state.svelte'
import { panels } from '../ui/panels.svelte'

/** The page for each screen there is before the window itself. */
const BEFORE: Partial<Record<Screen, string>> = {
  setup: 'getting-started',
  onboarding: 'getting-started',
  recovery: 'privacy',
  locked: 'privacy',
  error: 'troubleshooting',
}

class Help {
  open = $state(false)
  /** A page somebody chose, `''` for the list of topics, or `null` to follow
   *  what is on screen. */
  chosen = $state<string | null>(null)
  /** The heading to scroll to on it. */
  anchor = $state<string | null>(null)
  /** Goes up each time a page is gone to, the one already showing included. */
  visits = $state(0)
  query = $state('')
  /** The pages before this one, for Back. */
  trail = $state<(string | null)[]>([])

  /** What is on screen, as `pageFor` asks it. */
  get here(): Here {
    if (app.screen !== 'main') return { settings: null, app: null, page: BEFORE[app.screen] }
    return { settings: panels.settings, app: app.section }
  }

  /** Open help: on `page`, or on what is on screen. */
  show(page: string | null = null) {
    this.trail = []
    this.query = ''
    this.#goTo(page)
    this.open = true
  }

  toggle() {
    if (this.open) this.close()
    else this.show()
  }

  close() {
    this.open = false
    this.query = ''
  }

  /** Another page, from a link, a result or the list: `mail` or `mail#screener`. */
  follow(to: string) {
    this.trail = [...this.trail, this.chosen]
    this.query = ''
    this.#goTo(to)
  }

  topics() {
    this.trail = [...this.trail, this.chosen]
    this.query = ''
    this.#goTo('')
  }

  back() {
    const last = this.trail.at(-1)
    this.trail = this.trail.slice(0, -1)
    this.query = ''
    this.#goTo(last ?? null)
  }

  #goTo(to: string | null) {
    const [page, anchor] = to === null ? [null, null] : to.split('#')
    this.chosen = page ?? null
    this.anchor = anchor ?? null
    this.visits++
  }
}

export const help = new Help()
