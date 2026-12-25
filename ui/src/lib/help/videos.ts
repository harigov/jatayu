// The videos: two minutes each on one app or one skill, on the page of help
// they belong to and on the last screen of setup.
//
// None comes with the app: together they are bigger than it is. What comes is
// this list, and nothing is asked of the website until somebody presses Play:
// a still would be a request, so the card is drawn here. The list is written
// by `launch/video/scripts/lessons.mjs data`, from the videos themselves. The
// assistant reads the same file (`crates/jatayu-assistant/src/tools/help.rs`).

import type { SymbolName } from '../symbols'
import list from './videos.json'

export interface Video {
  id: string
  /** Its heading in the list of them all. */
  group: string
  title: string
  /** Up to eight words under the title. */
  promise: string
  /** Whose colour it is: `--app-<app>`. */
  app: string
  symbol: SymbolName
  /** The help pages it is shown on. */
  help: string[]
  seconds: number
  /** Where each part begins, in seconds. */
  chapters: { at: number; title: string }[]
}

/** In the order they are best watched. */
export const VIDEOS = list as Video[]

/** The one offered when setup is done. */
export const FIRST_DAY = 'first-day'

/** Where they are. The windows' policies (`tauri.conf.json`,
 *  `jatayu-server/src/web/routes.rs`) let sound and pictures come from this
 *  site and no other. */
export const SITE = 'https://getjatayu.app/'

export const videoOf = (id: string) => VIDEOS.find((v) => v.id === id)
export const videosFor = (page: string) => VIDEOS.filter((v) => v.help.includes(page))

/** The one after it, if there is one. */
export function videoAfter(id: string): Video | undefined {
  const at = VIDEOS.findIndex((v) => v.id === id)
  return at < 0 ? undefined : VIDEOS[at + 1]
}

export const fileOf = (id: string, kind: 'mp4' | 'vtt') => `${SITE}assets/learn/${id}.${kind}`
/** Its page on the website, for a browser. */
export const pageUrlOf = (id: string) => `${SITE}learn/#${id}`

/** `1:55`. */
export function clock(seconds: number): string {
  const s = Math.max(0, Math.round(seconds))
  return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, '0')}`
}
