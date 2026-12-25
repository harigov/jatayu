/**
 * The sky the whole window stands on: behind the lock, and the first screen
 * of the welcome. Held here because the window's own buttons are drawn over
 * it by `App.svelte`, and have to be white on it.
 */

import { skyAt, type Sky } from '../boards/scenes'

class WindowSky {
  now = $state<Sky | null>(null)

  /** Under this screen for as long as it is up; answers what takes it down. */
  raise(sky: Sky = skyAt(new Date().getHours())): () => void {
    this.now = sky
    return () => {
      this.now = null
    }
  }
}

export const windowSky = new WindowSky()

/** What to say to somebody arriving at this hour. */
export function greetingAt(hour: number): string {
  if (hour >= 5 && hour < 12) return 'Good morning'
  if (hour >= 12 && hour < 17) return 'Good afternoon'
  return 'Good evening'
}
