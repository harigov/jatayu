// The sky over the two cards that have one. The brief's is the time of day it
// is about, so a morning brief read at noon still opens on a sunrise; the
// weather's is what it is doing outside.

import { briefs } from '../brief/brief.svelte'
import { overview } from '../overview/overview.svelte'
import type { BriefKind } from '../types'
import type { WidgetType } from './dashboard'
import { sceneOf, skyAt, skyIn, type Scene, type Sky } from './scenes'

const BRIEF: Record<BriefKind, Sky> = {
  morning: 'dawn',
  evening: 'dusk',
  weekly: 'day',
  podcast: 'dusk',
}

/** How a card is painted now. A brief open to be read is a page of words, so
 *  the card goes back to paper until it is closed. */
export function sceneNow(type: WidgetType): Scene | null {
  return type === 'brief' && overview.briefOpen ? null : sceneOf(type)
}

export function skyOf(type: WidgetType): Sky {
  const hour = new Date().getHours()
  if (type === 'brief') {
    const kind = briefs.latest?.brief?.kind
    return kind ? BRIEF[kind] : skyAt(hour)
  }
  const now = overview.weather?.current
  // The hour where the weather is, which need not be this machine's.
  const there = now?.time ? Number(now.time.slice(11, 13)) : hour
  return now ? skyIn(now.condition, there) : skyAt(hour)
}
