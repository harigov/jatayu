// The apps along the bottom of a phone's screen: four of them, chosen by the
// person, with "More" beside them for the rest. Kept on this device rather
// than in the vault, as the sidebar's folds are: what goes in a phone's
// thumb's reach is a fact about the phone.

import { APP_ORDER, type Section } from '../apps'
import { pref } from '../prefs'

/** How many apps the bar holds beside "More". Five tabs is what a 360 px
 *  screen fits at a finger's width each. */
export const BAR_SIZE = 4

/** Home, the inbox, the day and what is to be done: what a phone is reached
 *  for. Not the assistant, whose round button stands beside the bar. */
export const DEFAULT_BAR: Section[] = ['overview', 'mail', 'calendar', 'todo']

const barPref = pref<Section[]>(
  'jatayu.phone.bar',
  (raw) => {
    if (raw === null) return DEFAULT_BAR
    const list: unknown = JSON.parse(raw)
    if (!Array.isArray(list)) return DEFAULT_BAR
    const known = list.filter((s): s is Section => (APP_ORDER as readonly unknown[]).includes(s))
    return [...new Set(known)].slice(0, BAR_SIZE)
  },
  DEFAULT_BAR,
  (list) => JSON.stringify(list),
)

class PhoneBar {
  apps = $state<Section[]>(barPref.get())

  has(section: Section): boolean {
    return this.apps.includes(section)
  }

  /** On the bar if it is off, off if it is on. A full bar refuses another:
   *  the person takes one off first, which is a choice we should not make
   *  for them by dropping the oldest. Only apps still `shown` count towards
   *  full: one pinned and since switched off is not on the bar, and keeps
   *  its place for when it is back on unless the bar has no room without
   *  it, when it gives that place up to the app being added. */
  toggle(section: Section, shown: (s: Section) => boolean = () => true): boolean {
    const live = this.apps.filter(shown)
    if (this.has(section)) {
      this.apps = this.apps.filter((s) => s !== section)
    } else if (this.apps.length < BAR_SIZE) {
      this.apps = [...this.apps, section]
    } else if (live.length < BAR_SIZE) {
      const gone = this.apps.find((s) => !shown(s))
      this.apps = [...this.apps.filter((s) => s !== gone), section]
    } else {
      return false
    }
    barPref.set(this.apps)
    return true
  }

  /** Put `section` before another that is on the bar, or last. */
  move(section: Section, before: Section | null) {
    if (!this.has(section) || section === before) return
    const rest = this.apps.filter((s) => s !== section)
    const at = before === null ? -1 : rest.indexOf(before)
    rest.splice(at < 0 ? rest.length : at, 0, section)
    this.apps = rest
    barPref.set(this.apps)
  }

  reset() {
    this.apps = [...DEFAULT_BAR]
    barPref.set(this.apps)
  }
}

export const phoneBar = new PhoneBar()
