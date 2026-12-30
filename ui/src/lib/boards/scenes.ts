/**
 * Which cards are painted, and how.
 *
 * Most cards are paper: a hairline round something to read. A few are scenes
 * -- the one card a page opens on, and the ones that are about a time or a
 * place -- and stand on a picture made of colour alone (`styles/scenes.css`),
 * with their words in white. Few on purpose: a page where every card is
 * painted has nothing to look at first. See "Scenes" in
 * `docs/plans/design-language.md` before adding one.
 */

import type { WidgetType } from './dashboard'

/**
 * `hue` is the card's app's own colour, deep. `night` is a night's sleep.
 * `console` is the dark one the 3D body stands on. `sky` is the sky at the
 * hour, or in the weather there is (`Sky`).
 */
export type Scene = 'hue' | 'night' | 'console' | 'sky'

const SCENES: Partial<Record<WidgetType, Scene>> = {
  brief: 'sky',
  weather: 'sky',
  healthGlance: 'hue',
  healthToday: 'hue',
  healthBody: 'console',
  healthSleep: 'night',
  moneyNetWorth: 'hue',
  moneyMonth: 'hue',
  mailCounts: 'hue',
  feedGlance: 'hue',
  screenGlance: 'hue',
  screenToday: 'hue',
  practice: 'hue',
}

export function sceneOf(type: WidgetType): Scene | null {
  return SCENES[type] ?? null
}

/** The sky a `sky` scene is painted as. The first four go by the hour. */
export type Sky = 'dawn' | 'day' | 'dusk' | 'night' | 'cloud' | 'rain' | 'snow' | 'storm'

/** The sky at an hour of the day, on a clear one. */
export function skyAt(hour: number): Sky {
  if (hour < 5 || hour >= 21) return 'night'
  if (hour < 11) return 'dawn'
  if (hour < 17) return 'day'
  return 'dusk'
}

/** The sky in this weather, by day or by night. `condition` is the forecast's
 *  own words: "Light rain", "Partly cloudy". */
export function skyIn(condition: string | null | undefined, hour: number): Sky {
  const words = (condition ?? '').toLowerCase()
  if (/thunder|storm/.test(words)) return 'storm'
  if (/snow|sleet|ice|hail/.test(words)) return 'snow'
  if (/rain|drizzle|shower/.test(words)) return 'rain'
  if (/overcast|fog|mist|cloudy/.test(words) && !/partly|mainly/.test(words)) return 'cloud'
  return skyAt(hour) === 'night' ? 'night' : 'day'
}
